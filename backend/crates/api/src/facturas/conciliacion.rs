use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::EstadoFactura;
use coral_domain::Ambiente;
use coral_infra::facturacion::{ErrorProveedor, EstadoRemoto, ProveedorFacturacion};
use coral_infra::facturas::{
    ActualizacionEmision, FacturaRegistro, IntentoVigente, ModoResultado, ResultadoActualizacion,
};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::titular::verificar_titular;

use super::acceso::{contexto_factura, membresia_escritura, parsear_uuid_segmento};
use super::errores::ErrorApi;
use super::evento_pendiente::registrar_evento_pendiente;
use super::proveedor_api::{error_proveedor_consulta, referencia_desde_factura};
use super::respuesta_factura::respuesta_factura;
use super::resultado_emision::{mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion};
use super::solicitud::responder_resultado_ctx;

const DETALLE_ESTADO_CONCILIACION: &str = "La factura no se puede conciliar en su estado actual.";
pub const DETALLE_ESTADO_CAMBIADO: &str =
    "La factura cambió de estado; concilie antes de volver a intentar.";
const MENSAJE_SIN_CONFIRMAR: &str =
    "Matías todavía no confirma el envío. Vuelve a conciliar en unos minutos.";
const MENSAJE_EN_PROCESO: &str =
    "Matías aún no tiene un resultado definitivo de la DIAN. Vuelve a conciliar más tarde.";
const MENSAJE_SIN_CONSULTA: &str =
    "No fue posible consultar a Matías. La factura sigue sin confirmar; vuelve a conciliar.";
const MENSAJE_REGISTRO_ESPERADO: &str =
    "Matías había informado un envío de esta factura y ahora no lo encuentra. Revísalo en Matías; un administrador puede liberarla.";
const MENSAJE_NO_REGISTRADA: &str =
    "Matías confirmó que no registró la factura. Puedes corregirla y enviarla de nuevo.";
const MENSAJE_NO_REGISTRADA_BLOQUEADA: &str =
    "Matías no tiene registro de la factura. Reenvíala sin cambios.";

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
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let factura_id = parsear_uuid_segmento(invoice_id)?;
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let caso = CasoPendiente::cargar(estado, empresa_id, usuario_id, factura_id).await?;
    conciliar(caso).await
}

pub struct CasoPendiente {
    pub estado: AppState,
    pub empresa_id: Uuid,
    pub usuario_id: Uuid,
    pub factura: FacturaRegistro,
    pub intento: IntentoVigente,
}

impl CasoPendiente {
    pub async fn cargar(
        estado: AppState,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Self, ErrorApi> {
        let factura = estado
            .facturas
            .obtener(empresa_id, usuario_id, factura_id)
            .await
            .map_err(|_| ErrorApi::Interno)?
            .ok_or_else(ErrorApi::no_encontrado)?;
        if !factura.admite_conciliacion() {
            return Err(ErrorApi::ConCodigo(
                StatusCode::CONFLICT,
                "invalid_state",
                DETALLE_ESTADO_CONCILIACION,
            ));
        }
        let intento = estado
            .facturas
            .intento_vigente(empresa_id, usuario_id, factura_id)
            .await
            .map_err(|_| ErrorApi::Interno)?
            .ok_or_else(ErrorApi::no_encontrado)?;
        Ok(Self {
            estado,
            empresa_id,
            usuario_id,
            factura,
            intento,
        })
    }

    pub fn espera_cumplida(&self) -> bool {
        self.intento.antiguedad >= self.estado.espera_liberacion
    }

    pub async fn consultar_proveedor(
        &self,
    ) -> Result<(Arc<dyn ProveedorFacturacion>, EstadoRemoto), ErrorProveedor> {
        let proveedor = self
            .estado
            .fabrica_proveedor
            .para_empresa(self.empresa_id, self.usuario_id)
            .await?;
        let remoto = proveedor
            .consultar_estado(&referencia_desde_factura(&self.factura))
            .await?;
        Ok((proveedor, remoto))
    }

    pub async fn aplicar(
        &self,
        mut actualizacion: ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        actualizacion.clave_intento = self.factura.clave_idempotencia.clone();
        let resultado = self
            .estado
            .facturas
            .registrar_resultado_emision(
                self.empresa_id,
                self.usuario_id,
                self.factura.id,
                &actualizacion,
            )
            .await
            .map_err(|_| ErrorApi::Interno)?;
        self.responder(resultado, &actualizacion).await
    }

    pub async fn responder(
        &self,
        resultado: ResultadoActualizacion,
        actualizacion: &ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        match resultado {
            ResultadoActualizacion::Actualizada(registro) => {
                Ok((StatusCode::OK, respuesta_factura(StatusCode::OK, &registro)))
            }
            ResultadoActualizacion::NoEncontrada => Err(ErrorApi::no_encontrado()),
            ResultadoActualizacion::EstadoNoAdmitido => {
                registrar_evento_pendiente(
                    &self.estado,
                    self.empresa_id,
                    self.usuario_id,
                    self.factura.id,
                    actualizacion,
                )
                .await?;
                Err(ErrorApi::ConCodigo(
                    StatusCode::CONFLICT,
                    "invoice_state_changed",
                    DETALLE_ESTADO_CAMBIADO,
                ))
            }
        }
    }

    async fn anotar(&self, evento: &str, detalle: &str) -> Result<(), ErrorApi> {
        self.estado
            .facturas
            .registrar_evento(
                self.empresa_id,
                self.usuario_id,
                self.factura.id,
                evento,
                detalle,
            )
            .await
            .map_err(|_| ErrorApi::Interno)
    }

    async fn sin_cambios(
        &self,
        evento: &str,
        detalle: &str,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        self.anotar(evento, detalle).await?;
        Ok((
            StatusCode::OK,
            respuesta_factura(StatusCode::OK, &self.factura),
        ))
    }

    fn hay_indicio_de_registro(&self) -> bool {
        !self.intento.es_reenvio && self.factura.referencia_proveedor.is_some()
    }

    fn debe_quedar_por_confirmar(&self) -> bool {
        match self.factura.estado {
            EstadoFactura::Unknown => true,
            EstadoFactura::Submitting => self.espera_cumplida(),
            _ => false,
        }
    }

    async fn dejar_por_confirmar(
        &self,
        evento: &str,
        codigo: &'static str,
        mensaje: &str,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        if !self.debe_quedar_por_confirmar() {
            return self.sin_cambios(evento, codigo).await;
        }
        self.aplicar(ActualizacionEmision {
            mensaje_proveedor: Some(mensaje.to_owned()),
            codigo: Some(codigo),
            ..ActualizacionEmision::nueva(EstadoFactura::Unknown, evento, codigo)
        })
        .await
    }
}

async fn conciliar(caso: CasoPendiente) -> Result<(StatusCode, Response), ErrorApi> {
    tracing::info!(
        operacion = "conciliar_factura",
        empresa_id = %caso.empresa_id,
        factura_id = %caso.factura.id,
        estado = caso.factura.estado.as_str(),
        antiguedad_segundos = caso.intento.antiguedad.as_secs(),
        "consultando al proveedor"
    );
    let (proveedor, remoto) = match caso.consultar_proveedor().await {
        Ok(consulta) => consulta,
        Err(error) => return Err(sin_determinar(&caso, error).await?),
    };
    match remoto {
        EstadoRemoto::Autorizada(datos) => {
            let actualizacion = mapear_autorizacion_conciliacion(
                caso.empresa_id,
                caso.factura.id,
                &datos,
                &caso.factura.totales,
            );
            caso.aplicar(actualizacion).await
        }
        EstadoRemoto::Rechazada {
            mensaje,
            referencia_proveedor,
        } => {
            if caso.intento.es_reenvio && !caso.espera_cumplida() {
                return esperar_confirmacion(&caso).await;
            }
            caso.aplicar(mapear_rechazo_conciliacion(&mensaje, referencia_proveedor))
                .await
        }
        EstadoRemoto::EnProceso => {
            caso.dejar_por_confirmar(
                "conciliacion_en_proceso",
                "provider_processing",
                MENSAJE_EN_PROCESO,
            )
            .await
        }
        EstadoRemoto::NoEncontrada => sin_registro(&caso, proveedor).await,
    }
}

async fn esperar_confirmacion(caso: &CasoPendiente) -> Result<(StatusCode, Response), ErrorApi> {
    if caso.factura.estado != EstadoFactura::Unknown {
        return caso
            .sin_cambios("conciliacion_sin_registro", "awaiting_confirmation")
            .await;
    }
    caso.aplicar(ActualizacionEmision {
        mensaje_proveedor: Some(MENSAJE_SIN_CONFIRMAR.to_owned()),
        codigo: Some("awaiting_confirmation"),
        ..ActualizacionEmision::nueva(
            EstadoFactura::Unknown,
            "conciliacion_sin_registro",
            "awaiting_confirmation",
        )
    })
    .await
}

async fn sin_registro(
    caso: &CasoPendiente,
    proveedor: Arc<dyn ProveedorFacturacion>,
) -> Result<(StatusCode, Response), ErrorApi> {
    if caso.factura.esta_liberada() {
        return caso
            .sin_cambios("conciliacion_sin_registro", "sin registro remoto")
            .await;
    }
    if !caso.espera_cumplida() {
        return esperar_confirmacion(caso).await;
    }
    if caso.hay_indicio_de_registro() {
        return caso
            .dejar_por_confirmar(
                "conciliacion_contradictoria",
                "record_expected",
                MENSAJE_REGISTRO_ESPERADO,
            )
            .await;
    }
    if !emisor_confiable(caso, &proveedor).await? {
        return Err(sin_determinar(caso, ErrorProveedor::NoDisponible).await?);
    }
    let mensaje = if caso.factura.contenido_bloqueado {
        MENSAJE_NO_REGISTRADA_BLOQUEADA
    } else {
        MENSAJE_NO_REGISTRADA
    };
    caso.aplicar(ActualizacionEmision {
        mensaje_proveedor: Some(mensaje.to_owned()),
        codigo: Some("not_registered"),
        modo: ModoResultado::Liberar,
        ..ActualizacionEmision::nueva(
            EstadoFactura::Draft,
            "conciliacion_no_registrada",
            "el proveedor confirma que no registro el documento; vuelve a borrador",
        )
    })
    .await
}

async fn emisor_confiable(
    caso: &CasoPendiente,
    proveedor: &Arc<dyn ProveedorFacturacion>,
) -> Result<bool, ErrorApi> {
    let config = caso
        .estado
        .configuracion_emision
        .cargar(caso.empresa_id, caso.usuario_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
        .ok_or_else(ErrorApi::no_encontrado)?;
    if config.ambiente != Ambiente::Produccion {
        return Ok(true);
    }
    Ok(verificar_titular(proveedor, config.empresa_id, &config.nit)
        .await
        .is_ok())
}

async fn sin_determinar(caso: &CasoPendiente, error: ErrorProveedor) -> Result<ErrorApi, ErrorApi> {
    tracing::warn!(
        operacion = "conciliar_factura",
        empresa_id = %caso.empresa_id,
        factura_id = %caso.factura.id,
        error = %error,
        "no fue posible determinar el estado en el proveedor"
    );
    caso.dejar_por_confirmar(
        "conciliacion_sin_respuesta",
        "provider_unavailable",
        MENSAJE_SIN_CONSULTA,
    )
    .await?;
    Ok(error_proveedor_consulta(error))
}
