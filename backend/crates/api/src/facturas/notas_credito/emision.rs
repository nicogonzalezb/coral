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
    EmisionPreparada, ProveedorFacturacion, SolicitudEmisionNotaCredito,
};
use coral_infra::facturas::{
    ActualizacionEmision, NotaCreditoRegistro, ResultadoActualizacionNotaCredito,
    ResultadoReservaNotaCredito,
};
use tracing::Instrument;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::titular::verificar_titular;

use super::super::acceso::{contexto_factura, membresia_escritura, parsear_uuid_segmento};
use super::super::config_emision::exigir_config_emision_nota_credito;
use super::super::consulta::responder_error;
use super::super::errores::ErrorApi;
use super::super::idempotencia::leer_clave_idempotencia;
use super::super::proveedor_api::{error_proveedor_emision, error_titular_emision};
use super::super::resultado_emision::mapear_resultado_emision;
use super::super::solicitud::responder_resultado_ctx;
use super::conciliacion::{registrar_evento_pendiente_nota, DETALLE_ESTADO_CAMBIADO_NOTA};
use super::respuestas::respuesta_nota_credito;

const DETALLE_ESTADO_EMISION: &str = "La nota crédito no se puede emitir en su estado actual.";
const DETALLE_CLAVE_DISTINTA: &str = "La nota crédito ya tiene una emisión con otra clave.";
const DETALLE_CLAVE_OTRA_NOTA: &str =
    "La clave de idempotencia ya se usó en otra nota crédito de la empresa.";
const DETALLE_NOTA_DESACTUALIZADA: &str =
    "La nota crédito cambió desde la última lectura; actualice y reintente.";
const DETALLE_FACTURA_NO_AUTORIZADA: &str =
    "Solo se pueden emitir notas crédito sobre facturas autorizadas.";
const DETALLE_REFERENCIA_INCOMPLETA: &str =
    "La factura autorizada no tiene número, fecha o CUFE completos para emitir la nota crédito.";
const DETALLE_EXCEDE_SALDO: &str =
    "El valor de la nota crédito excede el saldo disponible de la factura.";

pub async fn emitir_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, credit_note_id)): Path<(String, String)>,
    cabeceras: HeaderMap,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "emitir_nota_credito",
        &company_id,
        &credit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "emitir_nota_credito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    responder_resultado_ctx(
        &ctx,
        emitir_nota_credito_interno(
            estado,
            usuario.usuario_id,
            &company_id,
            &credit_note_id,
            &cabeceras,
        )
        .await,
    )
}

async fn emitir_nota_credito_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    credit_note_id: &str,
    cabeceras: &HeaderMap,
) -> Result<(StatusCode, Response), ErrorApi> {
    let clave = leer_clave_idempotencia(cabeceras)?;
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let nota_credito_id = parsear_uuid_segmento(credit_note_id)?;
    ejecutar_emision(estado, empresa_id, usuario_id, nota_credito_id, clave).await
}

async fn ejecutar_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_credito_id: Uuid,
    clave: String,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nota = cargar_nota_credito(&estado, empresa_id, usuario_id, nota_credito_id).await?;
    if let Some(resp) = respuesta_idempotente(&estado, usuario_id, &nota, &clave).await? {
        return Ok(resp);
    }
    continuar_emision(
        estado,
        empresa_id,
        usuario_id,
        nota_credito_id,
        &clave,
        &nota,
    )
    .await
}

async fn continuar_emision(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_credito_id: Uuid,
    clave: &str,
    nota: &NotaCreditoRegistro,
) -> Result<(StatusCode, Response), ErrorApi> {
    validar_nota_emitible(nota)?;
    let referencia_factura =
        cargar_referencia_factura(&estado, empresa_id, usuario_id, nota.factura_id).await?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    let resolucion = exigir_config_emision_nota_credito(&config)?;
    validar_datos_para_emitir(nota, &resolucion)?;
    let proveedor = proveedor_para(&estado, empresa_id, usuario_id).await?;
    exigir_titular_en_produccion(&proveedor, &config).await?;
    let preparada =
        preparar_emision_proveedor(&proveedor, nota, empresa_id, referencia_factura, resolucion)
            .await?;
    emitir_sin_cancelacion(SolicitudReservaNota {
        paso: PasoEmisionNota {
            estado,
            empresa_id,
            usuario_id,
            nota_credito_id,
        },
        proveedor,
        preparada,
        totales: nota.totales.clone(),
        clave: clave.to_owned(),
        updated_at: nota.updated_at,
    })
    .await
}

struct PasoEmisionNota {
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_credito_id: Uuid,
}

struct SolicitudReservaNota {
    paso: PasoEmisionNota,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    clave: String,
    updated_at: DateTime<Utc>,
}

async fn emitir_sin_cancelacion(
    solicitud: SolicitudReservaNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    let tarea = tokio::spawn(reservar_y_emitir(solicitud).instrument(tracing::Span::current()));
    tarea.await.map_err(|err| {
        tracing::error!(
            operacion = "tarea_emision_nota_credito",
            error = %err,
            "tarea de emision de nota credito interrumpida"
        );
        ErrorApi::Interno
    })?
}

async fn reservar_y_emitir(
    solicitud: SolicitudReservaNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    let reserva = solicitud
        .paso
        .estado
        .notas_credito
        .reservar_emision(
            solicitud.paso.empresa_id,
            solicitud.paso.usuario_id,
            solicitud.paso.nota_credito_id,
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

async fn cargar_nota_credito(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_credito_id: Uuid,
) -> Result<NotaCreditoRegistro, ErrorApi> {
    match estado
        .notas_credito
        .obtener(empresa_id, usuario_id, nota_credito_id)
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
    nota: &NotaCreditoRegistro,
    clave: &str,
) -> Result<Option<(StatusCode, Response)>, ErrorApi> {
    let usada = nota.clave_idempotencia.as_deref() == Some(clave)
        || estado
            .notas_credito
            .clave_ya_usada(nota.empresa_id, usuario_id, nota.id, clave)
            .await
            .map_err(|_| ErrorApi::Interno)?;
    if !usada {
        return Ok(None);
    }
    advertir_replay_emision(nota);
    Ok(Some((
        StatusCode::ACCEPTED,
        respuesta_nota_credito(StatusCode::ACCEPTED, nota),
    )))
}

fn advertir_replay_emision(nota: &NotaCreditoRegistro) {
    if !matches!(
        nota.estado,
        EstadoFactura::Submitting | EstadoFactura::Unknown
    ) {
        return;
    }
    tracing::warn!(
        operacion = "replay_emision_nota_credito",
        empresa_id = %nota.empresa_id,
        nota_credito_id = %nota.id,
        estado = nota.estado.as_str(),
        "reintento de nota credito con misma clave sin nueva emision al proveedor"
    );
}

fn validar_nota_emitible(nota: &NotaCreditoRegistro) -> Result<(), ErrorApi> {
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
    nota: &NotaCreditoRegistro,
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
        operacion = "validar_emision_nota_credito",
        empresa_id = %nota.empresa_id,
        nota_credito_id = %nota.id,
        motivo = ?motivo,
        "nota credito no cumple los requisitos de emision"
    );
    Err(ErrorApi::ConCodigo(
        StatusCode::UNPROCESSABLE_ENTITY,
        "credit_note_not_issuable",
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
    nota: &NotaCreditoRegistro,
    empresa_id: Uuid,
    referencia_factura: ReferenciaFacturaAutorizada,
    resolucion: ResolucionEmpresa,
) -> Result<EmisionPreparada, ErrorApi> {
    let solicitud = SolicitudEmisionNotaCredito {
        nota_credito_id: nota.id,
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
        .preparar_emision_nota_credito(&solicitud)
        .await
        .map_err(error_proveedor_emision)
}

async fn interpretar_reserva(
    paso: PasoEmisionNota,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    reserva: ResultadoReservaNotaCredito,
) -> Result<(StatusCode, Response), ErrorApi> {
    match reserva {
        ResultadoReservaNotaCredito::YaSolicitada(registro) => {
            advertir_replay_emision(&registro);
            Ok((
                StatusCode::ACCEPTED,
                respuesta_nota_credito(StatusCode::ACCEPTED, &registro),
            ))
        }
        ResultadoReservaNotaCredito::Conflicto => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invalid_state",
            DETALLE_CLAVE_DISTINTA,
        )),
        ResultadoReservaNotaCredito::ClaveEnOtraNota => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "idempotency_key_reused",
            DETALLE_CLAVE_OTRA_NOTA,
        )),
        ResultadoReservaNotaCredito::Desactualizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "credit_note_outdated",
            DETALLE_NOTA_DESACTUALIZADA,
        )),
        ResultadoReservaNotaCredito::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        )),
        ResultadoReservaNotaCredito::ReferenciaFacturaIncompleta => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_reference_incomplete",
            DETALLE_REFERENCIA_INCOMPLETA,
        )),
        ResultadoReservaNotaCredito::ExcedeSaldoDisponible { .. } => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "credit_note_exceeds_balance",
            DETALLE_EXCEDE_SALDO,
        )),
        ResultadoReservaNotaCredito::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoReservaNotaCredito::Reservada { nota, .. } => {
            let clave = nota.clave_idempotencia.clone();
            emitir_y_registrar(paso, proveedor, preparada, totales, clave).await
        }
    }
}

async fn emitir_y_registrar(
    paso: PasoEmisionNota,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    clave: Option<String>,
) -> Result<(StatusCode, Response), ErrorApi> {
    tracing::info!(
        operacion = "emitir_nota_credito_proveedor",
        empresa_id = %paso.empresa_id,
        nota_credito_id = %paso.nota_credito_id,
        "llamando emitir nota credito al proveedor"
    );
    let resultado = proveedor.emitir(&preparada).await;
    let mut actualizacion =
        mapear_resultado_emision(paso.empresa_id, paso.nota_credito_id, &resultado, &totales);
    actualizacion.clave_intento = clave;
    tracing::info!(
        operacion = "resultado_emision_nota_credito",
        empresa_id = %paso.empresa_id,
        nota_credito_id = %paso.nota_credito_id,
        evento = actualizacion.evento.as_str(),
        codigo = ?actualizacion.codigo,
        "respuesta del proveedor clasificada para nota credito"
    );
    persistir_resultado_emision(paso, actualizacion).await
}

async fn persistir_resultado_emision(
    paso: PasoEmisionNota,
    actualizacion: ActualizacionEmision,
) -> Result<(StatusCode, Response), ErrorApi> {
    let resultado = paso
        .estado
        .notas_credito
        .registrar_resultado_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.nota_credito_id,
            &actualizacion,
        )
        .await;
    match resultado {
        Ok(ResultadoActualizacionNotaCredito::Actualizada(registro)) => Ok((
            StatusCode::ACCEPTED,
            respuesta_nota_credito(StatusCode::ACCEPTED, &registro),
        )),
        Ok(ResultadoActualizacionNotaCredito::NoEncontrada) => Err(ErrorApi::no_encontrado()),
        Ok(ResultadoActualizacionNotaCredito::EstadoNoAdmitido) => {
            registrar_evento_pendiente_nota(
                &paso.estado,
                paso.empresa_id,
                paso.usuario_id,
                paso.nota_credito_id,
                &actualizacion,
            )
            .await?;
            Err(ErrorApi::ConCodigo(
                StatusCode::CONFLICT,
                "credit_note_state_changed",
                DETALLE_ESTADO_CAMBIADO_NOTA,
            ))
        }
        Err(err) => {
            tracing::error!(
                operacion = "registrar_resultado_emision_nota_credito",
                empresa_id = %paso.empresa_id,
                nota_credito_id = %paso.nota_credito_id,
                error = %err,
                "fallo al registrar resultado de emision de nota credito"
            );
            Err(ErrorApi::Interno)
        }
    }
}
