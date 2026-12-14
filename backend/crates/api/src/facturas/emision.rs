use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use coral_domain::facturas::{motivo_no_emitible, EstadoFactura};
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::{ConfiguracionEmision, ResolucionEmpresa};
use coral_infra::facturacion::{EmisionPreparada, ProveedorFacturacion, SolicitudEmision};
use coral_infra::facturas::{FacturaRegistro, ResultadoActualizacion, ResultadoReserva};
use std::sync::Arc;
use tracing::Instrument;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::titular::verificar_titular;

use super::acceso::{contexto_factura, membresia_escritura, parsear_uuid_segmento};
use super::conciliacion::DETALLE_ESTADO_CAMBIADO;
use super::config_emision::exigir_config_emision;
use super::errores::ErrorApi;
use super::evento_pendiente::registrar_evento_pendiente;
use super::idempotencia::leer_clave_idempotencia;
use super::proveedor_api::{error_proveedor_emision, error_titular_emision};
use super::respuesta_factura::respuesta_factura;
use super::resultado_emision::mapear_resultado_emision;
use super::solicitud::responder_resultado_ctx;

const DETALLE_ESTADO_EMISION: &str = "La factura no se puede emitir en su estado actual.";
const DETALLE_CLAVE_DISTINTA: &str = "La factura ya tiene una emisión con otra clave.";
const DETALLE_CLAVE_OTRA_FACTURA: &str =
    "La clave de idempotencia ya se usó en otra factura de la empresa.";
const DETALLE_FACTURA_DESACTUALIZADA: &str =
    "La factura cambió desde la última lectura; actualice y reintente.";

pub async fn emitir_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
    cabeceras: HeaderMap,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "emitir_factura",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return super::consulta::responder_error(
            "emitir_factura",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        emitir_factura_interno(
            estado,
            usuario.usuario_id,
            &company_id,
            &invoice_id,
            &cabeceras,
        )
        .await,
    )
}

async fn emitir_factura_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    invoice_id: &str,
    cabeceras: &HeaderMap,
) -> Result<(StatusCode, Response), ErrorApi> {
    let clave = leer_clave_idempotencia(cabeceras)?;
    let (empresa_id, factura_id) = parsear_ids(company_id, invoice_id)?;
    ejecutar_emision(estado, empresa_id, usuario_id, factura_id, clave).await
}

fn parsear_ids(company_id: &str, invoice_id: &str) -> Result<(Uuid, Uuid), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let factura_id = parsear_uuid_segmento(invoice_id)?;
    Ok((empresa_id, factura_id))
}

async fn ejecutar_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    clave: String,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let factura = cargar_factura(&estado, empresa_id, usuario_id, factura_id).await?;
    if let Some(resp) = respuesta_idempotente(&estado, usuario_id, &factura, &clave).await? {
        return Ok(resp);
    }
    continuar_emision(estado, empresa_id, usuario_id, factura_id, &clave, &factura).await
}

async fn continuar_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    factura: &FacturaRegistro,
) -> Result<(StatusCode, Response), ErrorApi> {
    validar_borrador_emitible(factura)?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    let resolucion = exigir_config_emision(&config)?;
    validar_datos_para_emitir(factura, &resolucion)?;
    let proveedor = proveedor_para(&estado, empresa_id, usuario_id).await?;
    exigir_titular_en_produccion(&proveedor, &config).await?;
    let preparada = preparar_emision_proveedor(&proveedor, factura, empresa_id, resolucion).await?;
    emitir_sin_cancelacion(SolicitudReserva {
        paso: paso_emision(estado, empresa_id, usuario_id, factura_id),
        proveedor,
        preparada,
        totales: factura.totales.clone(),
        clave: clave.to_owned(),
        updated_at: factura.updated_at,
    })
    .await
}

async fn exigir_titular_en_produccion(
    proveedor: &Arc<dyn ProveedorFacturacion>,
    config: &ConfiguracionEmision,
) -> Result<(), ErrorApi> {
    if config.ambiente != Ambiente::Produccion {
        return Ok(());
    }
    verificar_titular(proveedor, config.empresa_id, &config.nit)
        .await
        .map(|_| ())
        .map_err(error_titular_emision)
}

struct SolicitudReserva {
    paso: PasoEmision,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: coral_domain::facturas::Totales,
    clave: String,
    updated_at: DateTime<Utc>,
}

async fn emitir_sin_cancelacion(
    solicitud: SolicitudReserva,
) -> Result<(StatusCode, Response), ErrorApi> {
    let tarea = tokio::spawn(reservar_y_emitir(solicitud).instrument(tracing::Span::current()));
    tarea.await.map_err(|err| {
        tracing::error!(operacion = "tarea_emision", error = %err, "tarea de emision interrumpida");
        ErrorApi::Interno
    })?
}

async fn reservar_y_emitir(
    solicitud: SolicitudReserva,
) -> Result<(StatusCode, Response), ErrorApi> {
    let reserva = reservar(&solicitud).await?;
    interpretar_reserva(
        solicitud.paso,
        solicitud.proveedor,
        solicitud.preparada,
        solicitud.totales,
        reserva,
    )
    .await
}

fn validar_datos_para_emitir(
    factura: &FacturaRegistro,
    resolucion: &ResolucionEmpresa,
) -> Result<(), ErrorApi> {
    let motivo = motivo_no_emitible(
        &factura.payload,
        &factura.totales,
        resolucion.fecha_desde,
        resolucion.fecha_hasta,
    );
    let Some(motivo) = motivo else {
        return Ok(());
    };
    tracing::warn!(
        operacion = "validar_emision",
        empresa_id = %factura.empresa_id,
        factura_id = %factura.id,
        motivo = ?motivo,
        "factura no cumple los requisitos de emision"
    );
    Err(ErrorApi::ConCodigo(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invoice_not_issuable",
        motivo.detalle(),
    ))
}

fn paso_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> PasoEmision {
    PasoEmision {
        estado,
        empresa_id,
        usuario_id,
        factura_id,
    }
}

async fn respuesta_idempotente(
    estado: &AppState,
    usuario_id: Uuid,
    factura: &FacturaRegistro,
    clave: &str,
) -> Result<Option<(StatusCode, Response)>, ErrorApi> {
    let usada = factura.clave_idempotencia.as_deref() == Some(clave)
        || estado
            .facturas
            .clave_ya_usada(factura.empresa_id, usuario_id, factura.id, clave)
            .await
            .map_err(|_| ErrorApi::Interno)?;
    if !usada {
        return Ok(None);
    }
    advertir_replay_emision(factura);
    Ok(Some((
        StatusCode::ACCEPTED,
        respuesta_factura(StatusCode::ACCEPTED, factura),
    )))
}

fn advertir_replay_emision(factura: &FacturaRegistro) {
    if !matches!(
        factura.estado,
        EstadoFactura::Submitting | EstadoFactura::Unknown
    ) {
        return;
    }
    tracing::warn!(
        operacion = "replay_emision",
        empresa_id = %factura.empresa_id,
        factura_id = %factura.id,
        estado = factura.estado.as_str(),
        "reintento con misma clave sin nueva emision al proveedor"
    );
}

async fn reservar(solicitud: &SolicitudReserva) -> Result<ResultadoReserva, ErrorApi> {
    let paso = &solicitud.paso;
    paso.estado
        .facturas
        .reservar_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.factura_id,
            &solicitud.clave,
            solicitud.updated_at,
        )
        .await
        .map_err(|_| ErrorApi::Interno)
}

struct PasoEmision {
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
}

fn validar_borrador_emitible(factura: &FacturaRegistro) -> Result<(), ErrorApi> {
    if factura.estado.admite_emision() {
        return Ok(());
    }
    Err(ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "invalid_state",
        DETALLE_ESTADO_EMISION,
    ))
}

async fn cargar_factura(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<FacturaRegistro, ErrorApi> {
    match estado
        .facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
    {
        Ok(Some(f)) => Ok(f),
        Ok(None) => Err(ErrorApi::no_encontrado()),
        Err(_) => Err(ErrorApi::Interno),
    }
}

async fn cargar_config(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<ConfiguracionEmision, ErrorApi> {
    let config = estado
        .configuracion_emision
        .cargar(empresa_id, usuario_id)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    config.ok_or_else(ErrorApi::no_encontrado)
}

async fn proveedor_para(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Arc<dyn ProveedorFacturacion>, ErrorApi> {
    estado
        .fabrica_proveedor
        .para_empresa(empresa_id, usuario_id)
        .await
        .map_err(error_proveedor_emision)
}

async fn preparar_emision_proveedor(
    proveedor: &Arc<dyn ProveedorFacturacion>,
    factura: &FacturaRegistro,
    empresa_id: Uuid,
    resolucion: ResolucionEmpresa,
) -> Result<EmisionPreparada, ErrorApi> {
    let solicitud = SolicitudEmision {
        factura_id: factura.id,
        empresa_id,
        borrador: factura.payload.clone(),
        totales: factura.totales.clone(),
        resolucion,
        envio_anterior: factura.referencia_proveedor.clone(),
    };
    proveedor
        .preparar_emision(&solicitud)
        .await
        .map_err(error_proveedor_emision)
}

async fn interpretar_reserva(
    paso: PasoEmision,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: coral_domain::facturas::Totales,
    reserva: ResultadoReserva,
) -> Result<(StatusCode, Response), ErrorApi> {
    match reserva {
        ResultadoReserva::YaSolicitada(registro) => {
            advertir_replay_emision(&registro);
            Ok((
                StatusCode::ACCEPTED,
                respuesta_factura(StatusCode::ACCEPTED, &registro),
            ))
        }
        ResultadoReserva::Conflicto => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invalid_state",
            DETALLE_CLAVE_DISTINTA,
        )),
        ResultadoReserva::ClaveEnOtraFactura => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "idempotency_key_reused",
            DETALLE_CLAVE_OTRA_FACTURA,
        )),
        ResultadoReserva::Desactualizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_outdated",
            DETALLE_FACTURA_DESACTUALIZADA,
        )),
        ResultadoReserva::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoReserva::Reservada(registro) => {
            let clave = registro.clave_idempotencia.clone();
            emitir_y_registrar(paso, proveedor, preparada, totales, clave).await
        }
    }
}

async fn emitir_y_registrar(
    paso: PasoEmision,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: coral_domain::facturas::Totales,
    clave: Option<String>,
) -> Result<(StatusCode, Response), ErrorApi> {
    tracing::info!(
        operacion = "emitir_proveedor",
        empresa_id = %paso.empresa_id,
        factura_id = %paso.factura_id,
        "llamando emitir al proveedor"
    );
    let resultado = proveedor.emitir(&preparada).await;
    let mut actualizacion =
        mapear_resultado_emision(paso.empresa_id, paso.factura_id, &resultado, &totales);
    actualizacion.clave_intento = clave;
    tracing::info!(
        operacion = "resultado_emision",
        empresa_id = %paso.empresa_id,
        factura_id = %paso.factura_id,
        evento = actualizacion.evento.as_str(),
        codigo = ?actualizacion.codigo,
        "respuesta del proveedor clasificada"
    );
    persistir_resultado_emision(paso, actualizacion).await
}

async fn persistir_resultado_emision(
    paso: PasoEmision,
    actualizacion: coral_infra::facturas::ActualizacionEmision,
) -> Result<(StatusCode, Response), ErrorApi> {
    let resultado = paso
        .estado
        .facturas
        .registrar_resultado_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.factura_id,
            &actualizacion,
        )
        .await;
    interpretar_registro_emision(paso, actualizacion, resultado).await
}

async fn interpretar_registro_emision(
    paso: PasoEmision,
    actualizacion: coral_infra::facturas::ActualizacionEmision,
    resultado: Result<ResultadoActualizacion, coral_infra::error::InfraError>,
) -> Result<(StatusCode, Response), ErrorApi> {
    match resultado {
        Ok(ResultadoActualizacion::Actualizada(registro)) => Ok((
            StatusCode::ACCEPTED,
            respuesta_factura(StatusCode::ACCEPTED, &registro),
        )),
        Ok(ResultadoActualizacion::NoEncontrada) => Err(ErrorApi::no_encontrado()),
        Ok(ResultadoActualizacion::EstadoNoAdmitido) => {
            registrar_evento_pendiente(
                &paso.estado,
                paso.empresa_id,
                paso.usuario_id,
                paso.factura_id,
                &actualizacion,
            )
            .await?;
            Err(ErrorApi::ConCodigo(
                StatusCode::CONFLICT,
                "invoice_state_changed",
                DETALLE_ESTADO_CAMBIADO,
            ))
        }
        Err(err) => {
            log_fallo_registro(paso.empresa_id, paso.factura_id, &err);
            Err(ErrorApi::Interno)
        }
    }
}

fn log_fallo_registro(empresa_id: Uuid, factura_id: Uuid, err: &coral_infra::error::InfraError) {
    tracing::error!(
        operacion = "registrar_resultado_emision",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        error = %err,
        "fallo al registrar resultado de emision"
    );
}
