use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::EstadoFactura;
use coral_domain::Ambiente;
use coral_infra::facturacion::{
    ErrorProveedor, EstadoRemoto, ProveedorFacturacion, ReferenciaDocumento,
};
use coral_infra::facturas::{
    ActualizacionEmision, IntentoVigente, ModoResultado, NotaDebitoRegistro,
    ResultadoActualizacionNotaDebito,
};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::titular::verificar_titular;

use super::super::acceso::{contexto_factura, membresia_escritura, parsear_uuid_segmento};
use super::super::consulta::responder_error;
use super::super::errores::ErrorApi;
use super::super::proveedor_api::error_proveedor_consulta;
use super::super::resultado_emision::{
    mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion,
};
use super::super::solicitud::responder_resultado_ctx;
use super::respuestas::respuesta_nota_debito;

const DETALLE_ESTADO_CONCILIACION: &str =
    "La nota débito no se puede conciliar en su estado actual.";
pub const DETALLE_ESTADO_CAMBIADO_NOTA_DEBITO: &str =
    "La nota débito cambió de estado; concilie antes de volver a intentar.";
const MENSAJE_SIN_CONFIRMAR: &str =
    "Matías todavía no confirma el envío. Vuelve a conciliar en unos minutos.";
const MENSAJE_EN_PROCESO: &str =
    "Matías aún no tiene un resultado definitivo de la DIAN. Vuelve a conciliar más tarde.";
const MENSAJE_SIN_CONSULTA: &str =
    "No fue posible consultar a Matías. La nota débito sigue sin confirmar; vuelve a conciliar.";
const MENSAJE_REGISTRO_ESPERADO: &str =
    "Matías había informado un envío de esta nota débito y ahora no lo encuentra. Revísalo en Matías; un administrador puede liberarla.";
const MENSAJE_NO_REGISTRADA: &str =
    "Matías confirmó que no registró la nota débito. Puedes corregirla y enviarla de nuevo.";
const MENSAJE_NO_REGISTRADA_BLOQUEADA: &str =
    "Matías no tiene registro de la nota débito. Reenvíala sin cambios.";

pub async fn conciliar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, debit_note_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "conciliar_nota_debito",
        &company_id,
        &debit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "conciliar_nota_debito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    responder_resultado_ctx(
        &ctx,
        conciliar_interno(estado, usuario.usuario_id, &company_id, &debit_note_id).await,
    )
}

async fn conciliar_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    debit_note_id: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let nota_debito_id = parsear_uuid_segmento(debit_note_id)?;
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let caso =
        CasoPendienteNotaDebito::cargar(estado, empresa_id, usuario_id, nota_debito_id).await?;
    conciliar(caso).await
}

pub struct CasoPendienteNotaDebito {
    pub estado: AppState,
    pub empresa_id: Uuid,
    pub usuario_id: Uuid,
    pub nota: NotaDebitoRegistro,
    pub intento: IntentoVigente,
}

impl CasoPendienteNotaDebito {
    pub async fn cargar(
        estado: AppState,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Self, ErrorApi> {
        let nota = estado
            .notas_debito
            .obtener(empresa_id, usuario_id, nota_debito_id)
            .await
            .map_err(|_| ErrorApi::Interno)?
            .ok_or_else(ErrorApi::no_encontrado)?;
        if !nota.admite_conciliacion() {
            return Err(ErrorApi::ConCodigo(
                StatusCode::CONFLICT,
                "invalid_state",
                DETALLE_ESTADO_CONCILIACION,
            ));
        }
        let intento = estado
            .notas_debito
            .intento_vigente(empresa_id, usuario_id, nota_debito_id)
            .await
            .map_err(|_| ErrorApi::Interno)?
            .ok_or_else(ErrorApi::no_encontrado)?;
        Ok(Self {
            estado,
            empresa_id,
            usuario_id,
            nota,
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
        let referencia = ReferenciaDocumento {
            factura_id: self.nota.id,
            cufe: self.nota.referencia_proveedor.clone(),
            referencia_proveedor: self.nota.envio_proveedor_uuid.clone(),
            numero: self.nota.numero_proveedor.clone(),
        };
        let remoto = proveedor.consultar_estado(&referencia).await?;
        Ok((proveedor, remoto))
    }

    pub async fn aplicar(
        &self,
        mut actualizacion: ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        actualizacion.clave_intento = self.nota.clave_idempotencia.clone();
        let resultado = self
            .estado
            .notas_debito
            .registrar_resultado_emision(
                self.empresa_id,
                self.usuario_id,
                self.nota.id,
                &actualizacion,
            )
            .await
            .map_err(|_| ErrorApi::Interno)?;
        self.responder(resultado, &actualizacion).await
    }

    pub async fn responder(
        &self,
        resultado: ResultadoActualizacionNotaDebito,
        actualizacion: &ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        match resultado {
            ResultadoActualizacionNotaDebito::Actualizada(registro) => Ok((
                StatusCode::OK,
                respuesta_nota_debito(StatusCode::OK, &registro),
            )),
            ResultadoActualizacionNotaDebito::NoEncontrada => Err(ErrorApi::no_encontrado()),
            ResultadoActualizacionNotaDebito::EstadoNoAdmitido => {
                registrar_evento_pendiente_nota_debito(
                    &self.estado,
                    self.empresa_id,
                    self.usuario_id,
                    self.nota.id,
                    actualizacion,
                )
                .await?;
                Err(ErrorApi::ConCodigo(
                    StatusCode::CONFLICT,
                    "debit_note_state_changed",
                    DETALLE_ESTADO_CAMBIADO_NOTA_DEBITO,
                ))
            }
        }
    }

    async fn anotar(&self, evento: &str, detalle: &str) -> Result<(), ErrorApi> {
        self.estado
            .notas_debito
            .registrar_evento(
                self.empresa_id,
                self.usuario_id,
                self.nota.id,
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
            respuesta_nota_debito(StatusCode::OK, &self.nota),
        ))
    }

    fn hay_indicio_de_registro(&self) -> bool {
        !self.intento.es_reenvio && self.nota.envio_proveedor_uuid.is_some()
    }

    fn debe_quedar_por_confirmar(&self) -> bool {
        match self.nota.estado {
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

fn detalle_evento_pendiente_nota_debito(actualizacion: &ActualizacionEmision) -> String {
    let mut partes = vec![actualizacion.detalle.clone()];
    if let Some(cude) = actualizacion.clave_documento_dian.as_deref() {
        partes.push(format!("cude={cude}"));
    }
    if let Some(numero) = actualizacion.numero.as_deref() {
        partes.push(format!("numero={numero}"));
    }
    partes.join("; ")
}

pub async fn registrar_evento_pendiente_nota_debito(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<(), ErrorApi> {
    let detalle = detalle_evento_pendiente_nota_debito(actualizacion);
    estado
        .notas_debito
        .registrar_evento(
            empresa_id,
            usuario_id,
            nota_debito_id,
            &actualizacion.evento,
            &detalle,
        )
        .await
        .map_err(|_| ErrorApi::Interno)?;
    if actualizacion.estado == EstadoFactura::Authorized {
        tracing::error!(
            operacion = "autorizacion_nota_debito_no_aplicada",
            empresa_id = %empresa_id,
            nota_debito_id = %nota_debito_id,
            "el proveedor autorizo un envio que la nota debito ya no admite; revisar a mano"
        );
    }
    tracing::warn!(
        operacion = "resultado_emision_nota_debito_pendiente",
        empresa_id = %empresa_id,
        nota_debito_id = %nota_debito_id,
        evento = actualizacion.evento.as_str(),
        "resultado del proveedor no aplicado por estado de nota debito"
    );
    Ok(())
}

async fn conciliar(caso: CasoPendienteNotaDebito) -> Result<(StatusCode, Response), ErrorApi> {
    tracing::info!(
        operacion = "conciliar_nota_debito",
        empresa_id = %caso.empresa_id,
        nota_debito_id = %caso.nota.id,
        estado = caso.nota.estado.as_str(),
        antiguedad_segundos = caso.intento.antiguedad.as_secs(),
        "consultando estado de nota debito al proveedor"
    );
    let (proveedor, remoto) = match caso.consultar_proveedor().await {
        Ok(consulta) => consulta,
        Err(error) => return Err(sin_determinar(&caso, error).await?),
    };
    match remoto {
        EstadoRemoto::Autorizada(datos) => {
            let actualizacion = mapear_autorizacion_conciliacion(
                caso.empresa_id,
                caso.nota.id,
                &datos,
                &caso.nota.totales,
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

async fn esperar_confirmacion(
    caso: &CasoPendienteNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    if caso.nota.estado != EstadoFactura::Unknown {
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
    caso: &CasoPendienteNotaDebito,
    proveedor: Arc<dyn ProveedorFacturacion>,
) -> Result<(StatusCode, Response), ErrorApi> {
    if caso.nota.esta_liberada() {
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
    let mensaje = if caso.nota.contenido_bloqueado {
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
            "el proveedor confirma que no registro la nota debito; vuelve a borrador",
        )
    })
    .await
}

async fn emisor_confiable(
    caso: &CasoPendienteNotaDebito,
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

async fn sin_determinar(
    caso: &CasoPendienteNotaDebito,
    error: ErrorProveedor,
) -> Result<ErrorApi, ErrorApi> {
    tracing::warn!(
        operacion = "conciliar_nota_debito",
        empresa_id = %caso.empresa_id,
        nota_debito_id = %caso.nota.id,
        error = %error,
        "no fue posible determinar el estado de la nota debito en el proveedor"
    );
    caso.dejar_por_confirmar(
        "conciliacion_sin_respuesta",
        "provider_unavailable",
        MENSAJE_SIN_CONSULTA,
    )
    .await?;
    Ok(error_proveedor_consulta(error))
}

#[cfg(test)]
mod tests {
    use coral_domain::facturas::EstadoFactura;
    use coral_infra::facturas::ActualizacionEmision;

    use super::detalle_evento_pendiente_nota_debito;

    #[test]
    fn detalle_evento_pendiente_nota_debito_lee_clave_documento_dian_como_cude_y_no_envio_uuid() {
        let actualizacion = ActualizacionEmision {
            numero: Some("ND-10".to_owned()),
            clave_documento_dian: Some("CUDE-ND-1".to_owned()),
            envio_proveedor_uuid: Some("ENVIO-ND-2".to_owned()),
            ..ActualizacionEmision::nueva(
                EstadoFactura::Authorized,
                "conciliacion_autorizada",
                "conciliacion autorizada",
            )
        };
        let detalle = detalle_evento_pendiente_nota_debito(&actualizacion);
        assert_eq!(
            detalle,
            "conciliacion autorizada; cude=CUDE-ND-1; numero=ND-10"
        );
        assert!(!detalle.contains("ENVIO-ND-2"));
    }
}
