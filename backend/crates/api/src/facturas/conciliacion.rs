use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{EstadoFactura, Totales};
use coral_infra::facturacion::{ErrorProveedor, EstadoRemoto, ProveedorFacturacion};
use coral_infra::facturas::{
    ActualizacionEmision, FacturaRegistro, IntentoVigente, ResultadoActualizacion,
};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;

use super::acceso::membresia_escritura;
use super::errores::{CodigoError, ErrorApi};
use super::evento_pendiente::registrar_evento_pendiente;
use super::maquina_estados::{
    conciliar, verificar_emisor_confiable, DocumentoEmitible, TextosCicloEmision,
};
use super::proveedor_api::referencia_desde_factura;
use super::respuesta_factura::respuesta_factura;
use super::solicitud::{responder_resultado_ctx, ContextoSolicitud};

const DETALLE_ESTADO_CONCILIACION: &str = "La factura no se puede conciliar en su estado actual.";
pub const DETALLE_ESTADO_CAMBIADO: &str =
    "La factura cambió de estado; concilie antes de volver a intentar.";

const TEXTOS_FACTURA: TextosCicloEmision = TextosCicloEmision {
    operacion_conciliar: "conciliar_factura",
    tipo_nota: None,
    mensaje_sin_consulta:
        "No fue posible consultar a Matías. La factura sigue sin confirmar; vuelve a conciliar.",
    mensaje_registro_esperado:
        "Matías había informado un envío de esta factura y ahora no lo encuentra. Revísalo en Matías; un administrador puede liberarla.",
    mensaje_no_registrada:
        "Matías confirmó que no registró la factura. Puedes corregirla y enviarla de nuevo.",
    mensaje_no_registrada_bloqueada:
        "Matías no tiene registro de la factura. Reenvíala sin cambios.",
    detalle_evento_no_registrada:
        "el proveedor confirma que no registro el documento; vuelve a borrador",
    detalle_estado_liberacion: "Solo se liberan facturas en envío o por confirmar.",
    detalle_liberacion_no_aplicada: "la factura cambio antes de liberarla",
};

pub async fn conciliar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("conciliar_factura", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        conciliar_factura_interno(estado, usuario.usuario_id, ruta).await,
    )
}

async fn conciliar_factura_interno(
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, ruta.empresa_id).await?;
    let caso =
        CasoPendiente::cargar(estado, ruta.empresa_id, usuario_id, ruta.documento_id).await?;
    conciliar(&caso).await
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
                CodigoError::InvalidState,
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

    async fn responder(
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
                    CodigoError::InvoiceStateChanged,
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
}

#[async_trait]
impl DocumentoEmitible for CasoPendiente {
    type Proveedor = Arc<dyn ProveedorFacturacion>;

    fn empresa_id(&self) -> Uuid {
        self.empresa_id
    }

    fn documento_id(&self) -> Uuid {
        self.factura.id
    }

    fn estado(&self) -> EstadoFactura {
        self.factura.estado
    }

    fn totales(&self) -> &Totales {
        &self.factura.totales
    }

    fn intento(&self) -> IntentoVigente {
        self.intento
    }

    fn espera_liberacion(&self) -> Duration {
        self.estado.espera_liberacion
    }

    fn esta_liberada(&self) -> bool {
        self.factura.esta_liberada()
    }

    fn contenido_bloqueado(&self) -> bool {
        self.factura.contenido_bloqueado
    }

    fn tiene_referencia_envio(&self) -> bool {
        self.factura.referencia_proveedor.is_some()
    }

    fn textos(&self) -> &'static TextosCicloEmision {
        &TEXTOS_FACTURA
    }

    async fn consultar_proveedor(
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

    async fn emisor_confiable(
        &self,
        proveedor: &Arc<dyn ProveedorFacturacion>,
    ) -> Result<bool, ErrorApi> {
        verificar_emisor_confiable(
            &self.estado,
            self.empresa_id,
            self.usuario_id,
            proveedor.as_ref(),
        )
        .await
    }

    async fn aplicar(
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

    async fn liberar_por_administrador(
        &self,
        motivo: &str,
        intentada: &ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        let resultado = self
            .estado
            .facturas
            .liberar_por_administrador(
                self.empresa_id,
                self.usuario_id,
                self.factura.id,
                self.factura.clave_idempotencia.as_deref(),
                motivo,
            )
            .await
            .map_err(|_| ErrorApi::Interno)?;
        self.responder(resultado, intentada).await
    }
}
