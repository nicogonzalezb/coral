use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_infra::facturacion::{EstadoRemoto, ProveedorFacturacion};
use coral_infra::facturas::{FacturaRegistro, ResultadoActualizacion};
use std::sync::Arc;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_factura, membresia_escritura, parsear_uuid_segmento};
use super::errores::ErrorApi;
use super::evento_pendiente::registrar_evento_pendiente;
use super::proveedor_api::{error_proveedor_consulta, referencia_desde_factura};
use super::respuesta_factura::respuesta_factura;
use super::resultado_emision::{mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion};
use super::solicitud::responder_resultado_ctx;

const DETALLE_ESTADO_CONCILIACION: &str = "La factura no se puede conciliar en su estado actual.";
const DETALLE_ESTADO_CAMBIADO: &str =
    "La factura cambió de estado; concilie antes de volver a intentar.";

pub async fn conciliar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "conciliar_factura",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return super::consulta::responder_error(
            "conciliar_factura",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        conciliar_factura_interno(estado, usuario.usuario_id, &company_id, &invoice_id).await,
    )
}

async fn conciliar_factura_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    invoice_id: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    let (empresa_id, factura_id) = parsear_par(company_id, invoice_id)?;
    ejecutar_conciliacion(estado, empresa_id, usuario_id, factura_id).await
}

fn parsear_par(company_id: &str, invoice_id: &str) -> Result<(Uuid, Uuid), ErrorApi> {
    Ok((
        parsear_uuid_segmento(company_id)?,
        parsear_uuid_segmento(invoice_id)?,
    ))
}

async fn ejecutar_conciliacion(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let factura = obtener_factura(&estado, empresa_id, usuario_id, factura_id).await?;
    if !factura.estado.admite_conciliacion() {
        return Err(ErrorApi::Detalle(
            StatusCode::CONFLICT,
            DETALLE_ESTADO_CONCILIACION,
        ));
    }
    let proveedor = obtener_proveedor(&estado, empresa_id, usuario_id).await?;
    let referencia = referencia_desde_factura(&factura);
    let remoto = proveedor
        .consultar_estado(&referencia)
        .await
        .map_err(error_proveedor_consulta)?;
    aplicar_estado_remoto(estado, empresa_id, usuario_id, &factura, remoto).await
}

async fn obtener_factura(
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

async fn obtener_proveedor(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Arc<dyn ProveedorFacturacion>, ErrorApi> {
    estado
        .fabrica_proveedor
        .para_empresa(empresa_id, usuario_id)
        .await
        .map_err(error_proveedor_consulta)
}

async fn aplicar_estado_remoto(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura: &FacturaRegistro,
    remoto: EstadoRemoto,
) -> Result<(StatusCode, Response), ErrorApi> {
    match remoto {
        EstadoRemoto::NoEncontrada => {
            conciliar_evento(estado, empresa_id, usuario_id, factura, SIN_REGISTRO).await
        }
        EstadoRemoto::EnProceso => {
            advertir_conciliacion_en_proceso(factura);
            conciliar_evento(estado, empresa_id, usuario_id, factura, EN_PROCESO).await
        }
        EstadoRemoto::Autorizada(datos) => {
            conciliar_autorizada(estado, empresa_id, usuario_id, factura, datos).await
        }
        EstadoRemoto::Rechazada { mensaje } => {
            conciliar_rechazada(estado, empresa_id, usuario_id, factura.id, mensaje).await
        }
    }
}

fn advertir_conciliacion_en_proceso(factura: &FacturaRegistro) {
    if factura.estado != coral_domain::facturas::EstadoFactura::Submitting {
        return;
    }
    tracing::warn!(
        operacion = "conciliar_factura",
        empresa_id = %factura.empresa_id,
        factura_id = %factura.id,
        estado = factura.estado.as_str(),
        "conciliacion con emision aun en submitting"
    );
}

struct EventoConciliacion {
    evento: &'static str,
    detalle: &'static str,
}

const SIN_REGISTRO: EventoConciliacion = EventoConciliacion {
    evento: "conciliacion_sin_registro",
    detalle: "sin registro remoto",
};

const EN_PROCESO: EventoConciliacion = EventoConciliacion {
    evento: "conciliacion_en_proceso",
    detalle: "emision en proceso",
};

async fn conciliar_evento(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura: &FacturaRegistro,
    meta: EventoConciliacion,
) -> Result<(StatusCode, Response), ErrorApi> {
    evento_y_respuesta(
        &estado,
        empresa_id,
        usuario_id,
        factura,
        meta.evento,
        meta.detalle,
    )
    .await
}

async fn conciliar_autorizada(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura: &FacturaRegistro,
    datos: coral_infra::facturacion::DatosAutorizacion,
) -> Result<(StatusCode, Response), ErrorApi> {
    let act = mapear_autorizacion_conciliacion(empresa_id, factura.id, &datos, &factura.totales);
    registrar_y_responder(estado, empresa_id, usuario_id, factura.id, act).await
}

async fn conciliar_rechazada(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    mensaje: String,
) -> Result<(StatusCode, Response), ErrorApi> {
    let act = mapear_rechazo_conciliacion(mensaje);
    registrar_y_responder(estado, empresa_id, usuario_id, factura_id, act).await
}

async fn evento_y_respuesta(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura: &FacturaRegistro,
    evento: &str,
    detalle: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    estado
        .facturas
        .registrar_evento(empresa_id, usuario_id, factura.id, evento, detalle)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    Ok((StatusCode::OK, respuesta_factura(StatusCode::OK, factura)))
}

async fn registrar_y_responder(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    actualizacion: coral_infra::facturas::ActualizacionEmision,
) -> Result<(StatusCode, Response), ErrorApi> {
    match estado
        .facturas
        .registrar_resultado_emision(empresa_id, usuario_id, factura_id, &actualizacion)
        .await
    {
        Ok(ResultadoActualizacion::Actualizada(registro)) => {
            Ok((StatusCode::OK, respuesta_factura(StatusCode::OK, &registro)))
        }
        Ok(ResultadoActualizacion::NoEncontrada) => Err(ErrorApi::no_encontrado()),
        Ok(ResultadoActualizacion::EstadoNoAdmitido) => {
            registrar_evento_pendiente(&estado, empresa_id, usuario_id, factura_id, &actualizacion)
                .await?;
            Err(ErrorApi::Detalle(
                StatusCode::CONFLICT,
                DETALLE_ESTADO_CAMBIADO,
            ))
        }
        Err(_) => Err(ErrorApi::Interno),
    }
}
