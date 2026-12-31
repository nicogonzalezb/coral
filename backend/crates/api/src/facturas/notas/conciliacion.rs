use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{EstadoFactura, Totales};
use coral_infra::facturacion::{
    ErrorProveedor, EstadoRemoto, ProveedorFacturacion, ReferenciaDocumento,
};
use coral_infra::facturas::notas::{NotaRegistro, ResultadoActualizacionNota, TipoNota};
use coral_infra::facturas::{ActualizacionEmision, IntentoVigente};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;

use super::super::acceso::membresia_escritura;
use super::super::errores::{CodigoError, ErrorApi};
use super::super::maquina_estados::{
    conciliar, verificar_emisor_confiable, DocumentoEmitible, TextosCicloEmision,
};
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::repositorio::RepositorioNota;
use super::respuestas::respuesta_nota;
use super::ConfigNota;

const fn textos_nota(tipo: TipoNota) -> TextosCicloEmision {
    let config = ConfigNota::para(tipo);
    TextosCicloEmision {
        operacion_conciliar: config.operacion_conciliar,
        tipo_nota: Some(tipo.sufijo_operacion()),
        mensaje_sin_consulta: config.mensaje_sin_consulta,
        mensaje_registro_esperado: config.mensaje_registro_esperado,
        mensaje_no_registrada: config.mensaje_no_registrada,
        mensaje_no_registrada_bloqueada: config.mensaje_no_registrada_bloqueada,
        detalle_evento_no_registrada: config.detalle_evento_no_registrada,
        detalle_estado_liberacion: config.detalle_estado_liberacion,
        detalle_liberacion_no_aplicada: config.detalle_liberacion_no_aplicada,
    }
}

const TEXTOS_CREDITO: TextosCicloEmision = textos_nota(TipoNota::Credito);
const TEXTOS_DEBITO: TextosCicloEmision = textos_nota(TipoNota::Debito);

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
    conciliar(&caso).await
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

    async fn responder(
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
}

#[async_trait]
impl DocumentoEmitible for CasoPendienteNota {
    type Proveedor = Arc<dyn ProveedorFacturacion>;

    fn empresa_id(&self) -> Uuid {
        self.empresa_id
    }

    fn documento_id(&self) -> Uuid {
        self.nota.id
    }

    fn estado(&self) -> EstadoFactura {
        self.nota.estado
    }

    fn totales(&self) -> &Totales {
        &self.nota.totales
    }

    fn intento(&self) -> IntentoVigente {
        self.intento
    }

    fn espera_liberacion(&self) -> Duration {
        self.estado.espera_liberacion
    }

    fn esta_liberada(&self) -> bool {
        self.nota.esta_liberada()
    }

    fn contenido_bloqueado(&self) -> bool {
        self.nota.contenido_bloqueado
    }

    fn tiene_referencia_envio(&self) -> bool {
        self.nota.envio_proveedor_uuid.is_some()
    }

    fn textos(&self) -> &'static TextosCicloEmision {
        match self.tipo {
            TipoNota::Credito => &TEXTOS_CREDITO,
            TipoNota::Debito => &TEXTOS_DEBITO,
        }
    }

    async fn consultar_proveedor(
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

    async fn sin_cambios(
        &self,
        evento: &str,
        detalle: &str,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        self.anotar(evento, detalle).await?;
        Ok((StatusCode::OK, respuesta_nota(StatusCode::OK, &self.nota)))
    }

    async fn liberar_por_administrador(
        &self,
        motivo: &str,
        intentada: &ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi> {
        let resultado = RepositorioNota::nuevo(&self.estado, self.tipo)
            .liberar_por_administrador(
                self.empresa_id,
                self.usuario_id,
                self.nota.id,
                self.nota.clave_idempotencia.as_deref(),
                motivo,
            )
            .await
            .map_err(|_| ErrorApi::Interno)?;
        self.responder(resultado, intentada).await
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
