use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use coral_domain::facturas::{
    motivo_no_emitible, validar_referencia_factura, EstadoFactura, ReferenciaFacturaAutorizada,
    Totales,
};
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::{ConfiguracionEmision, ResolucionEmpresa};
use coral_infra::facturacion::{
    EmisionPreparada, ProveedorFacturacion, SolicitudEmisionNotaDebito,
};
use coral_infra::facturas::{
    ActualizacionEmision, NotaDebitoRegistro, ResultadoActualizacionNotaDebito,
    ResultadoReservaNotaDebito,
};
use tracing::Instrument;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::titular::verificar_titular;

use super::super::acceso::{contexto_factura, membresia_escritura, parsear_uuid_segmento};
use super::super::config_emision::exigir_config_emision_nota_debito;
use super::super::consulta::responder_error;
use super::super::errores::ErrorApi;
use super::super::idempotencia::leer_clave_idempotencia;
use super::super::proveedor_api::{error_proveedor_emision, error_titular_emision};
use super::super::resultado_emision::mapear_resultado_emision;
use super::super::solicitud::responder_resultado_ctx;
use super::conciliacion::{
    registrar_evento_pendiente_nota_debito, DETALLE_ESTADO_CAMBIADO_NOTA_DEBITO,
};
use super::respuestas::respuesta_nota_debito;

const DETALLE_ESTADO_EMISION: &str = "La nota débito no se puede emitir en su estado actual.";
const DETALLE_CLAVE_DISTINTA: &str = "La nota débito ya tiene una emisión con otra clave.";
const DETALLE_CLAVE_OTRA_NOTA: &str =
    "La clave de idempotencia ya se usó en otra nota débito de la empresa.";
const DETALLE_NOTA_DESACTUALIZADA: &str =
    "La nota débito cambió desde la última lectura; actualice y reintente.";
const DETALLE_FACTURA_NO_AUTORIZADA: &str =
    "Solo se pueden emitir notas débito sobre facturas autorizadas.";
const DETALLE_REFERENCIA_INCOMPLETA: &str =
    "La factura autorizada no tiene número, fecha o CUFE completos para emitir la nota débito.";

pub async fn emitir_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, debit_note_id)): Path<(String, String)>,
    cabeceras: HeaderMap,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "emitir_nota_debito",
        &company_id,
        &debit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "emitir_nota_debito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    responder_resultado_ctx(
        &ctx,
        emitir_nota_debito_interno(
            estado,
            usuario.usuario_id,
            &company_id,
            &debit_note_id,
            &cabeceras,
        )
        .await,
    )
}

async fn emitir_nota_debito_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    debit_note_id: &str,
    cabeceras: &HeaderMap,
) -> Result<(StatusCode, Response), ErrorApi> {
    let clave = leer_clave_idempotencia(cabeceras)?;
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let nota_debito_id = parsear_uuid_segmento(debit_note_id)?;
    ejecutar_emision(estado, empresa_id, usuario_id, nota_debito_id, clave).await
}

async fn ejecutar_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
    clave: String,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nota = cargar_nota_debito(&estado, empresa_id, usuario_id, nota_debito_id).await?;
    if let Some(resp) = respuesta_idempotente(&estado, usuario_id, &nota, &clave).await? {
        return Ok(resp);
    }
    continuar_emision(
        estado,
        empresa_id,
        usuario_id,
        nota_debito_id,
        &clave,
        &nota,
    )
    .await
}

async fn continuar_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
    clave: &str,
    nota: &NotaDebitoRegistro,
) -> Result<(StatusCode, Response), ErrorApi> {
    validar_nota_emitible(nota)?;
    let referencia_factura =
        cargar_referencia_factura(&estado, empresa_id, usuario_id, nota.factura_id).await?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    let resolucion = exigir_config_emision_nota_debito(&config)?;
    validar_datos_para_emitir(nota, &resolucion)?;
    let proveedor = proveedor_para(&estado, empresa_id, usuario_id).await?;
    exigir_titular_en_produccion(&proveedor, &config).await?;
    let preparada =
        preparar_emision_proveedor(&proveedor, nota, empresa_id, referencia_factura, resolucion)
            .await?;
    emitir_sin_cancelacion(SolicitudReservaNotaDebito {
        paso: PasoEmisionNotaDebito {
            estado,
            empresa_id,
            usuario_id,
            nota_debito_id,
        },
        proveedor,
        preparada,
        totales: nota.totales.clone(),
        clave: clave.to_owned(),
        updated_at: nota.updated_at,
    })
    .await
}

struct PasoEmisionNotaDebito {
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
}

struct SolicitudReservaNotaDebito {
    paso: PasoEmisionNotaDebito,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    clave: String,
    updated_at: DateTime<Utc>,
}

async fn emitir_sin_cancelacion(
    solicitud: SolicitudReservaNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    let tarea = tokio::spawn(reservar_y_emitir(solicitud).instrument(tracing::Span::current()));
    tarea.await.map_err(|err| {
        tracing::error!(
            operacion = "tarea_emision_nota_debito",
            error = %err,
            "tarea de emision de nota debito interrumpida"
        );
        ErrorApi::Interno
    })?
}

async fn reservar_y_emitir(
    solicitud: SolicitudReservaNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    let reserva = solicitud
        .paso
        .estado
        .notas_debito
        .reservar_emision(
            solicitud.paso.empresa_id,
            solicitud.paso.usuario_id,
            solicitud.paso.nota_debito_id,
            &solicitud.clave,
            solicitud.updated_at,
        )
        .await
        .map_err(|_| ErrorApi::Interno)?;
    interpretar_reserva(
        solicitud.paso,
        solicitud.proveedor,
        solicitud.preparada,
        solicitud.totales,
        reserva,
    )
    .await
}

async fn cargar_nota_debito(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
) -> Result<NotaDebitoRegistro, ErrorApi> {
    match estado
        .notas_debito
        .obtener(empresa_id, usuario_id, nota_debito_id)
        .await
    {
        Ok(Some(n)) => Ok(n),
        Ok(None) => Err(ErrorApi::no_encontrado()),
        Err(_) => Err(ErrorApi::Interno),
    }
}

async fn cargar_referencia_factura(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<ReferenciaFacturaAutorizada, ErrorApi> {
    let factura = match estado
        .facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
    {
        Ok(Some(f)) => f,
        Ok(None) => return Err(ErrorApi::no_encontrado()),
        Err(_) => return Err(ErrorApi::Interno),
    };
    if factura.estado != EstadoFactura::Authorized {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        ));
    }
    let referencia = ReferenciaFacturaAutorizada {
        numero: factura.numero.unwrap_or_default(),
        fecha: factura.payload.issue_date,
        cufe: factura.cufe.unwrap_or_default(),
    };
    if validar_referencia_factura(&referencia).is_err() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_reference_incomplete",
            DETALLE_REFERENCIA_INCOMPLETA,
        ));
    }
    Ok(referencia)
}

async fn respuesta_idempotente(
    estado: &AppState,
    usuario_id: Uuid,
    nota: &NotaDebitoRegistro,
    clave: &str,
) -> Result<Option<(StatusCode, Response)>, ErrorApi> {
    let usada = nota.clave_idempotencia.as_deref() == Some(clave)
        || estado
            .notas_debito
            .clave_ya_usada(nota.empresa_id, usuario_id, nota.id, clave)
            .await
            .map_err(|_| ErrorApi::Interno)?;
    if !usada {
        return Ok(None);
    }
    advertir_replay_emision(nota);
    Ok(Some((
        StatusCode::ACCEPTED,
        respuesta_nota_debito(StatusCode::ACCEPTED, nota),
    )))
}

fn advertir_replay_emision(nota: &NotaDebitoRegistro) {
    if !matches!(
        nota.estado,
        EstadoFactura::Submitting | EstadoFactura::Unknown
    ) {
        return;
    }
    tracing::warn!(
        operacion = "replay_emision_nota_debito",
        empresa_id = %nota.empresa_id,
        nota_debito_id = %nota.id,
        estado = nota.estado.as_str(),
        "reintento de nota debito con misma clave sin nueva emision al proveedor"
    );
}

fn validar_nota_emitible(nota: &NotaDebitoRegistro) -> Result<(), ErrorApi> {
    if nota.estado.admite_emision() {
        return Ok(());
    }
    Err(ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "invalid_state",
        DETALLE_ESTADO_EMISION,
    ))
}

fn validar_datos_para_emitir(
    nota: &NotaDebitoRegistro,
    resolucion: &ResolucionEmpresa,
) -> Result<(), ErrorApi> {
    let motivo = motivo_no_emitible(
        &nota.borrador,
        &nota.totales,
        resolucion.fecha_desde,
        resolucion.fecha_hasta,
    );
    let Some(motivo) = motivo else {
        return Ok(());
    };
    tracing::warn!(
        operacion = "validar_emision_nota_debito",
        empresa_id = %nota.empresa_id,
        nota_debito_id = %nota.id,
        motivo = ?motivo,
        "nota debito no cumple los requisitos de emision"
    );
    Err(ErrorApi::ConCodigo(
        StatusCode::UNPROCESSABLE_ENTITY,
        "debit_note_not_issuable",
        motivo.detalle(),
    ))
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

async fn preparar_emision_proveedor(
    proveedor: &Arc<dyn ProveedorFacturacion>,
    nota: &NotaDebitoRegistro,
    empresa_id: Uuid,
    referencia_factura: ReferenciaFacturaAutorizada,
    resolucion: ResolucionEmpresa,
) -> Result<EmisionPreparada, ErrorApi> {
    let solicitud = SolicitudEmisionNotaDebito {
        nota_debito_id: nota.id,
        empresa_id,
        motivo_correccion_id: nota.motivo_correccion_id.clone(),
        observaciones: nota.observaciones.clone(),
        referencia_factura,
        borrador: nota.borrador.clone(),
        totales: nota.totales.clone(),
        resolucion,
        envio_anterior: nota.envio_proveedor_uuid.clone(),
    };
    proveedor
        .preparar_emision_nota_debito(&solicitud)
        .await
        .map_err(error_proveedor_emision)
}

async fn interpretar_reserva(
    paso: PasoEmisionNotaDebito,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    reserva: ResultadoReservaNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    match reserva {
        ResultadoReservaNotaDebito::YaSolicitada(registro) => {
            advertir_replay_emision(&registro);
            Ok((
                StatusCode::ACCEPTED,
                respuesta_nota_debito(StatusCode::ACCEPTED, &registro),
            ))
        }
        ResultadoReservaNotaDebito::Conflicto => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invalid_state",
            DETALLE_CLAVE_DISTINTA,
        )),
        ResultadoReservaNotaDebito::ClaveEnOtraNota => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "idempotency_key_reused",
            DETALLE_CLAVE_OTRA_NOTA,
        )),
        ResultadoReservaNotaDebito::Desactualizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "debit_note_outdated",
            DETALLE_NOTA_DESACTUALIZADA,
        )),
        ResultadoReservaNotaDebito::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        )),
        ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_reference_incomplete",
            DETALLE_REFERENCIA_INCOMPLETA,
        )),
        ResultadoReservaNotaDebito::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoReservaNotaDebito::Reservada { nota, .. } => {
            let clave = nota.clave_idempotencia.clone();
            emitir_y_registrar(paso, proveedor, preparada, totales, clave).await
        }
    }
}

async fn emitir_y_registrar(
    paso: PasoEmisionNotaDebito,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    clave: Option<String>,
) -> Result<(StatusCode, Response), ErrorApi> {
    tracing::info!(
        operacion = "emitir_nota_debito_proveedor",
        empresa_id = %paso.empresa_id,
        nota_debito_id = %paso.nota_debito_id,
        "llamando emitir nota debito al proveedor"
    );
    let resultado = proveedor.emitir(&preparada).await;
    let mut actualizacion =
        mapear_resultado_emision(paso.empresa_id, paso.nota_debito_id, &resultado, &totales);
    actualizacion.clave_intento = clave;
    tracing::info!(
        operacion = "resultado_emision_nota_debito",
        empresa_id = %paso.empresa_id,
        nota_debito_id = %paso.nota_debito_id,
        evento = actualizacion.evento.as_str(),
        codigo = ?actualizacion.codigo,
        "respuesta del proveedor clasificada para nota debito"
    );
    persistir_resultado_emision(paso, actualizacion).await
}

async fn persistir_resultado_emision(
    paso: PasoEmisionNotaDebito,
    actualizacion: ActualizacionEmision,
) -> Result<(StatusCode, Response), ErrorApi> {
    let resultado = paso
        .estado
        .notas_debito
        .registrar_resultado_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.nota_debito_id,
            &actualizacion,
        )
        .await;
    match resultado {
        Ok(ResultadoActualizacionNotaDebito::Actualizada(registro)) => Ok((
            StatusCode::ACCEPTED,
            respuesta_nota_debito(StatusCode::ACCEPTED, &registro),
        )),
        Ok(ResultadoActualizacionNotaDebito::NoEncontrada) => Err(ErrorApi::no_encontrado()),
        Ok(ResultadoActualizacionNotaDebito::EstadoNoAdmitido) => {
            registrar_evento_pendiente_nota_debito(
                &paso.estado,
                paso.empresa_id,
                paso.usuario_id,
                paso.nota_debito_id,
                &actualizacion,
            )
            .await?;
            Err(ErrorApi::ConCodigo(
                StatusCode::CONFLICT,
                "debit_note_state_changed",
                DETALLE_ESTADO_CAMBIADO_NOTA_DEBITO,
            ))
        }
        Err(err) => {
            tracing::error!(
                operacion = "registrar_resultado_emision_nota_debito",
                empresa_id = %paso.empresa_id,
                nota_debito_id = %paso.nota_debito_id,
                error = %err,
                "fallo al registrar resultado de emision de nota debito"
            );
            Err(ErrorApi::Interno)
        }
    }
}
