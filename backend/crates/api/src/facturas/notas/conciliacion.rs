use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::EstadoFactura;
use coral_domain::Ambiente;
use coral_infra::facturacion::{
    ConsultasProveedor, ErrorProveedor, EstadoRemoto, ProveedorFacturacion, ReferenciaDocumento,
};
use coral_infra::facturas::notas::{NotaRegistro, ResultadoActualizacionNota, TipoNota};
use coral_infra::facturas::{ActualizacionEmision, IntentoVigente, ModoResultado};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;
use crate::titular::verificar_titular;

use super::super::acceso::membresia_escritura;
use super::super::errores::{CodigoError, ErrorApi};
use super::super::proveedor_api::error_proveedor_consulta;
use super::super::resultado_emision::{
    mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion,
};
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::repositorio::RepositorioNota;
use super::respuestas::respuesta_nota;
use super::ConfigNota;

const MENSAJE_SIN_CONFIRMAR: &str =
    "Matías todavía no confirma el envío. Vuelve a conciliar en unos minutos.";
const MENSAJE_EN_PROCESO: &str =
    "Matías aún no tiene un resultado definitivo de la DIAN. Vuelve a conciliar más tarde.";

pub async fn conciliar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    conciliar_nota(TipoNota::Credito, estado, usuario.usuario_id, ruta).await
}

pub async fn conciliar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    conciliar_nota(TipoNota::Debito, estado, usuario.usuario_id, ruta).await
}

async fn conciliar_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Response {
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_conciliar, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        conciliar_interno(tipo, estado, usuario_id, ruta.empresa_id, ruta.documento_id).await,
    )
}

async fn conciliar_interno(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
    nota_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let caso = CasoPendienteNota::cargar(tipo, estado, empresa_id, usuario_id, nota_id).await?;
    conciliar(caso).await
}

pub(super) struct CasoPendienteNota {
    pub tipo: TipoNota,
    pub estado: AppState,
    pub empresa_id: Uuid,
    pub usuario_id: Uuid,
    pub nota: NotaRegistro,
    pub intento: IntentoVigente,
}

impl CasoPendienteNota {
    pub(super) async fn cargar(
        tipo: TipoNota,
        estado: AppState,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Self, ErrorApi> {
        let config = ConfigNota::para(tipo);
        let repositorio = RepositorioNota::nuevo(&estado, tipo);
        let nota = repositorio
            .obtener(empresa_id, usuario_id, nota_id)
            .await
            .map_err(|_| ErrorApi::Interno)?
            .ok_or_else(ErrorApi::no_encontrado)?;
        if !nota.admite_conciliacion() {
            return Err(ErrorApi::ConCodigo(
                CodigoError::InvalidState,
                config.detalle_estado_conciliacion,
            ));
        }
        let intento = repositorio
            .intento_vigente(empresa_id, usuario_id, nota_id)
            .await
            .map_err(|_| ErrorApi::Interno)?
            .ok_or_else(ErrorApi::no_encontrado)?;
        Ok(Self {
            tipo,
            estado,
            empresa_id,
            usuario_id,
            nota,
            intento,
        })
    }

    pub(super) fn espera_cumplida(&self) -> bool {
        self.intento.antiguedad >= self.estado.espera_liberacion
    }

    pub(super) async fn consultar_proveedor(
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

    pub(super) async fn aplicar(
        &self,
        mut actualizacion: ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        actualizacion.clave_intento = self.nota.clave_idempotencia.clone();
        let resultado = RepositorioNota::nuevo(&self.estado, self.tipo)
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

    pub(super) async fn responder(
        &self,
        resultado: ResultadoActualizacionNota,
        actualizacion: &ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        let config = ConfigNota::para(self.tipo);
        match resultado {
            ResultadoActualizacionNota::Actualizada(registro) => {
                Ok((StatusCode::OK, respuesta_nota(StatusCode::OK, &registro)))
            }
            ResultadoActualizacionNota::NoEncontrada => Err(ErrorApi::no_encontrado()),
            ResultadoActualizacionNota::EstadoNoAdmitido => {
                registrar_evento_pendiente_nota(
                    self.tipo,
                    &self.estado,
                    self.empresa_id,
                    self.usuario_id,
                    self.nota.id,
                    actualizacion,
                )
                .await?;
                Err(ErrorApi::ConCodigo(
                    config.codigo_estado_cambiado,
                    config.detalle_estado_cambiado,
                ))
            }
        }
    }

    async fn anotar(&self, evento: &str, detalle: &str) -> Result<(), ErrorApi> {
        RepositorioNota::nuevo(&self.estado, self.tipo)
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
        Ok((StatusCode::OK, respuesta_nota(StatusCode::OK, &self.nota)))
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

pub(super) fn detalle_evento_pendiente_nota(actualizacion: &ActualizacionEmision) -> String {
    let mut partes = vec![actualizacion.detalle.clone()];
    if let Some(cude) = actualizacion.clave_documento_dian.as_deref() {
        partes.push(format!("cude={cude}"));
    }
    if let Some(numero) = actualizacion.numero.as_deref() {
        partes.push(format!("numero={numero}"));
    }
    partes.join("; ")
}

pub(super) async fn registrar_evento_pendiente_nota(
    tipo: TipoNota,
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<(), ErrorApi> {
    let config = ConfigNota::para(tipo);
    let detalle = detalle_evento_pendiente_nota(actualizacion);
    RepositorioNota::nuevo(estado, tipo)
        .registrar_evento(
            empresa_id,
            usuario_id,
            nota_id,
            &actualizacion.evento,
            &detalle,
        )
        .await
        .map_err(|_| ErrorApi::Interno)?;
    if actualizacion.estado == EstadoFactura::Authorized {
        tracing::error!(
            operacion = config.operacion_autorizacion_no_aplicada,
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = %nota_id,
            "el proveedor autorizo un envio que la nota ya no admite; revisar a mano"
        );
    }
    tracing::warn!(
        operacion = config.operacion_resultado_pendiente,
        tipo_nota = tipo.sufijo_operacion(),
        empresa_id = %empresa_id,
        nota_id = %nota_id,
        evento = actualizacion.evento.as_str(),
        "resultado del proveedor no aplicado por estado de nota"
    );
    Ok(())
}

async fn conciliar(caso: CasoPendienteNota) -> Result<(StatusCode, Response), ErrorApi> {
    let config = ConfigNota::para(caso.tipo);
    tracing::info!(
        operacion = config.operacion_conciliar,
        tipo_nota = caso.tipo.sufijo_operacion(),
        empresa_id = %caso.empresa_id,
        nota_id = %caso.nota.id,
        estado = caso.nota.estado.as_str(),
        antiguedad_segundos = caso.intento.antiguedad.as_secs(),
        "consultando estado de nota al proveedor"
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
    caso: &CasoPendienteNota,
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

async fn sin_registro<P: ConsultasProveedor + ?Sized>(
    caso: &CasoPendienteNota,
    proveedor: Arc<P>,
) -> Result<(StatusCode, Response), ErrorApi> {
    let config = ConfigNota::para(caso.tipo);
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
                config.mensaje_registro_esperado,
            )
            .await;
    }
    if !emisor_confiable(caso, proveedor.as_ref()).await? {
        return Err(sin_determinar(caso, ErrorProveedor::NoDisponible).await?);
    }
    let mensaje = if caso.nota.contenido_bloqueado {
        config.mensaje_no_registrada_bloqueada
    } else {
        config.mensaje_no_registrada
    };
    caso.aplicar(ActualizacionEmision {
        mensaje_proveedor: Some(mensaje.to_owned()),
        codigo: Some("not_registered"),
        modo: ModoResultado::Liberar,
        ..ActualizacionEmision::nueva(
            EstadoFactura::Draft,
            "conciliacion_no_registrada",
            config.detalle_evento_no_registrada,
        )
    })
    .await
}

async fn emisor_confiable(
    caso: &CasoPendienteNota,
    proveedor: &(impl ConsultasProveedor + ?Sized),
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
    caso: &CasoPendienteNota,
    error: ErrorProveedor,
) -> Result<ErrorApi, ErrorApi> {
    let config = ConfigNota::para(caso.tipo);
    tracing::warn!(
        operacion = config.operacion_conciliar,
        tipo_nota = caso.tipo.sufijo_operacion(),
        empresa_id = %caso.empresa_id,
        nota_id = %caso.nota.id,
        error = %error,
        "no fue posible determinar el estado de la nota en el proveedor"
    );
    caso.dejar_por_confirmar(
        "conciliacion_sin_respuesta",
        "provider_unavailable",
        config.mensaje_sin_consulta,
    )
    .await?;
    Ok(error_proveedor_consulta(error))
}
