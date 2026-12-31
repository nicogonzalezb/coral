use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{ErrorCampo, EstadoFactura};
use coral_domain::RolEmpresa;
use coral_infra::facturacion::{parece_secreto, EstadoRemoto};
use coral_infra::facturas::notas::TipoNota;
use coral_infra::facturas::ActualizacionEmision;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::super::acceso::membresia_lectura;
use super::super::cuerpo::JsonCuerpo;
use super::super::errores::{CodigoError, ErrorApi};
use super::super::resultado_emision::{
    mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion,
};
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::conciliacion::CasoPendienteNota;
use super::repositorio::RepositorioNota;
use super::ConfigNota;

const MOTIVO_MINIMO: usize = 10;
const MOTIVO_MAXIMO: usize = 500;
const DETALLE_MOTIVO: &str =
    "Escribe el motivo de la liberación (entre 10 y 500 caracteres, sin claves ni tokens).";
const DETALLE_ENVIO_RECIENTE: &str =
    "El envío es muy reciente y puede seguir en curso. Espera unos minutos antes de liberarla.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudLiberacionNota {
    reason: String,
}

pub async fn liberar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacionNota>,
) -> impl IntoResponse {
    liberar_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn liberar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacionNota>,
) -> impl IntoResponse {
    liberar_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

async fn liberar_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: Result<DocumentoEnEmpresa, impl IntoResponse>,
    solicitud: SolicitudLiberacionNota,
) -> Response {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_liberar, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        liberar_interno(
            tipo,
            estado,
            usuario_id,
            ruta.empresa_id,
            ruta.documento_id,
            solicitud,
        )
        .await,
    )
}

async fn liberar_interno(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
    nota_id: Uuid,
    solicitud: SolicitudLiberacionNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    if membresia_lectura(&estado, usuario_id, empresa_id).await? != RolEmpresa::Admin {
        return Err(ErrorApi::Prohibido);
    }
    let motivo = validar_motivo(&solicitud.reason)?;
    let caso = CasoPendienteNota::cargar(tipo, estado, empresa_id, usuario_id, nota_id).await?;
    exigir_envio_liberable(&caso)?;
    liberar_o_aplicar_respuesta(caso, &motivo).await
}

pub(super) fn validar_motivo(motivo: &str) -> Result<String, ErrorApi> {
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

fn exigir_envio_liberable(caso: &CasoPendienteNota) -> Result<(), ErrorApi> {
    let config = ConfigNota::para(caso.tipo);
    if !caso.nota.estado.admite_conciliacion() {
        return Err(ErrorApi::ConCodigo(
            CodigoError::InvalidState,
            config.detalle_estado_liberacion,
        ));
    }
    if !caso.espera_cumplida() {
        return Err(ErrorApi::ConCodigo(
            CodigoError::EmissionInProgress,
            DETALLE_ENVIO_RECIENTE,
        ));
    }
    Ok(())
}

async fn liberar_o_aplicar_respuesta(
    caso: CasoPendienteNota,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    match caso.consultar_proveedor().await {
        Ok((_, EstadoRemoto::Autorizada(datos))) => {
            let actualizacion = mapear_autorizacion_conciliacion(
                caso.empresa_id,
                caso.nota.id,
                &datos,
                &caso.nota.totales,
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
    caso: CasoPendienteNota,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    let config = ConfigNota::para(caso.tipo);
    let resultado = RepositorioNota::nuevo(&caso.estado, caso.tipo)
        .liberar_por_administrador(
            caso.empresa_id,
            caso.usuario_id,
            caso.nota.id,
            caso.nota.clave_idempotencia.as_deref(),
            motivo,
        )
        .await
        .map_err(|_| ErrorApi::Interno)?;
    let intentada = ActualizacionEmision::nueva(
        EstadoFactura::Draft,
        "liberacion_no_aplicada",
        config.detalle_liberacion_no_aplicada,
    );
    caso.responder(resultado, &intentada).await
}
