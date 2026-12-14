use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{ErrorCampo, EstadoFactura};
use coral_domain::RolEmpresa;
use coral_infra::facturacion::{parece_secreto, EstadoRemoto};
use coral_infra::facturas::ActualizacionEmision;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_factura, membresia_lectura, parsear_uuid_segmento};
use super::conciliacion::CasoPendiente;
use super::consulta::responder_error;
use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::resultado_emision::{mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion};
use super::solicitud::responder_resultado_ctx;

const MOTIVO_MINIMO: usize = 10;
const MOTIVO_MAXIMO: usize = 500;
const DETALLE_MOTIVO: &str =
    "Escribe el motivo de la liberación (entre 10 y 500 caracteres, sin claves ni tokens).";
const DETALLE_ENVIO_RECIENTE: &str =
    "El envío es muy reciente y puede seguir en curso. Espera unos minutos antes de liberarla.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudLiberacion {
    reason: String,
}

pub async fn liberar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacion>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "liberar_factura",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "liberar_factura",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        liberar_interno(
            estado,
            usuario.usuario_id,
            &company_id,
            &invoice_id,
            solicitud,
        )
        .await,
    )
}

async fn liberar_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    invoice_id: &str,
    solicitud: SolicitudLiberacion,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let factura_id = parsear_uuid_segmento(invoice_id)?;
    if membresia_lectura(&estado, usuario_id, empresa_id).await? != RolEmpresa::Admin {
        return Err(ErrorApi::Prohibido);
    }
    let motivo = validar_motivo(&solicitud.reason)?;
    let caso = CasoPendiente::cargar(estado, empresa_id, usuario_id, factura_id).await?;
    exigir_envio_liberable(&caso)?;
    liberar_o_aplicar_respuesta(caso, &motivo).await
}

fn validar_motivo(motivo: &str) -> Result<String, ErrorApi> {
    let motivo = motivo.trim();
    let largo = motivo.chars().count();
    if !(MOTIVO_MINIMO..=MOTIVO_MAXIMO).contains(&largo)
        || motivo.chars().any(char::is_control)
        || parece_secreto(motivo)
    {
        return Err(ErrorApi::Validacion(vec![ErrorCampo::nuevo(
            vec![json!("body"), json!("reason")],
            DETALLE_MOTIVO,
        )]));
    }
    Ok(motivo.to_owned())
}

fn exigir_envio_liberable(caso: &CasoPendiente) -> Result<(), ErrorApi> {
    if !caso.factura.estado.admite_conciliacion() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invalid_state",
            "Solo se liberan facturas en envío o por confirmar.",
        ));
    }
    if !caso.espera_cumplida() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "emission_in_progress",
            DETALLE_ENVIO_RECIENTE,
        ));
    }
    Ok(())
}

async fn liberar_o_aplicar_respuesta(
    caso: CasoPendiente,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    match caso.consultar_proveedor().await {
        Ok((_, EstadoRemoto::Autorizada(datos))) => {
            let actualizacion = mapear_autorizacion_conciliacion(
                caso.empresa_id,
                caso.factura.id,
                &datos,
                &caso.factura.totales,
            );
            if actualizacion.estado != EstadoFactura::Authorized {
                return liberar_sin_confirmacion(caso, motivo).await;
            }
            caso.aplicar(actualizacion).await
        }
        Ok((
            _,
            EstadoRemoto::Rechazada {
                mensaje,
                referencia_proveedor,
            },
        )) => {
            caso.aplicar(mapear_rechazo_conciliacion(&mensaje, referencia_proveedor))
                .await
        }
        _ => liberar_sin_confirmacion(caso, motivo).await,
    }
}

async fn liberar_sin_confirmacion(
    caso: CasoPendiente,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    let resultado = caso
        .estado
        .facturas
        .liberar_por_administrador(
            caso.empresa_id,
            caso.usuario_id,
            caso.factura.id,
            caso.factura.clave_idempotencia.as_deref(),
            motivo,
        )
        .await
        .map_err(|_| ErrorApi::Interno)?;
    let intentada = ActualizacionEmision::nueva(
        EstadoFactura::Draft,
        "liberacion_no_aplicada",
        "la factura cambio antes de liberarla",
    );
    caso.responder(resultado, &intentada).await
}
