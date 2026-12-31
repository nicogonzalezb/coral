use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coral_domain::facturas::{EstadoFactura, Totales};
use coral_infra::facturacion::{
    ErrorProveedor, EstadoRemoto, ProveedorFacturacion, ReferenciaDocumento,
};
use coral_infra::facturas::notas::{NotaRegistro, ResultadoActualizacionNota, TipoNota};
use coral_infra::facturas::{ActualizacionEmision, IntentoVigente};
use uuid::Uuid;

use crate::acceso::membresia_escritura;
use crate::dependencias::Dependencias;
use crate::errores::{CodigoError, ErrorApp};
use crate::maquina_estados::{
    self, verificar_emisor_confiable, DocumentoEmitible, TextosCicloEmision,
};

use super::config::ConfigNota;
use super::repositorio::RepositorioNota;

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

pub async fn conciliar(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
) -> Result<NotaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let caso =
        CasoPendienteNota::cargar(tipo, deps.clone(), empresa_id, usuario_id, nota_id).await?;
    maquina_estados::conciliar(&caso).await
}

pub(super) struct CasoPendienteNota {
    pub tipo: TipoNota,
    pub deps: Dependencias,
    pub empresa_id: Uuid,
    pub usuario_id: Uuid,
    pub nota: NotaRegistro,
    pub intento: IntentoVigente,
}

impl CasoPendienteNota {
    pub(super) async fn cargar(
        tipo: TipoNota,
        deps: Dependencias,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Self, ErrorApp> {
        let config = ConfigNota::para(tipo);
        let repositorio = RepositorioNota::nuevo(&deps, tipo);
        let nota = repositorio
            .obtener(empresa_id, usuario_id, nota_id)
            .await
            .map_err(|_| ErrorApp::Interno)?
            .ok_or_else(ErrorApp::no_encontrado)?;
        if !nota.admite_conciliacion() {
            return Err(ErrorApp::ConCodigo(
                CodigoError::InvalidState,
                config.detalle_estado_conciliacion,
            ));
        }
        let intento = repositorio
            .intento_vigente(empresa_id, usuario_id, nota_id)
            .await
            .map_err(|_| ErrorApp::Interno)?
            .ok_or_else(ErrorApp::no_encontrado)?;
        Ok(Self {
            tipo,
            deps,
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
    ) -> Result<NotaRegistro, ErrorApp> {
        let config = ConfigNota::para(self.tipo);
        match resultado {
            ResultadoActualizacionNota::Actualizada(registro) => Ok(*registro),
            ResultadoActualizacionNota::NoEncontrada => Err(ErrorApp::no_encontrado()),
            ResultadoActualizacionNota::EstadoNoAdmitido => {
                registrar_evento_pendiente_nota(
                    self.tipo,
                    &self.deps,
                    self.empresa_id,
                    self.usuario_id,
                    self.nota.id,
                    actualizacion,
                )
                .await?;
                Err(ErrorApp::ConCodigo(
                    config.codigo_estado_cambiado,
                    config.detalle_estado_cambiado,
                ))
            }
        }
    }

    async fn anotar(&self, evento: &str, detalle: &str) -> Result<(), ErrorApp> {
        RepositorioNota::nuevo(&self.deps, self.tipo)
            .registrar_evento(
                self.empresa_id,
                self.usuario_id,
                self.nota.id,
                evento,
                detalle,
            )
            .await
            .map_err(|_| ErrorApp::Interno)
    }
}

#[async_trait]
impl DocumentoEmitible for CasoPendienteNota {
    type Proveedor = Arc<dyn ProveedorFacturacion>;
    type Registro = NotaRegistro;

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
        self.deps.espera_liberacion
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
            .deps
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
    ) -> Result<bool, ErrorApp> {
        verificar_emisor_confiable(
            &self.deps,
            self.empresa_id,
            self.usuario_id,
            proveedor.as_ref(),
        )
        .await
    }

    async fn aplicar(
        &self,
        mut actualizacion: ActualizacionEmision,
    ) -> Result<NotaRegistro, ErrorApp> {
        actualizacion.clave_intento = self.nota.clave_idempotencia.clone();
        let resultado = RepositorioNota::nuevo(&self.deps, self.tipo)
            .registrar_resultado_emision(
                self.empresa_id,
                self.usuario_id,
                self.nota.id,
                &actualizacion,
            )
            .await
            .map_err(|_| ErrorApp::Interno)?;
        self.responder(resultado, &actualizacion).await
    }

    async fn sin_cambios(&self, evento: &str, detalle: &str) -> Result<NotaRegistro, ErrorApp> {
        self.anotar(evento, detalle).await?;
        Ok(self.nota.clone())
    }

    async fn liberar_por_administrador(
        &self,
        motivo: &str,
        intentada: &ActualizacionEmision,
    ) -> Result<NotaRegistro, ErrorApp> {
        let resultado = RepositorioNota::nuevo(&self.deps, self.tipo)
            .liberar_por_administrador(
                self.empresa_id,
                self.usuario_id,
                self.nota.id,
                self.nota.clave_idempotencia.as_deref(),
                motivo,
            )
            .await
            .map_err(|_| ErrorApp::Interno)?;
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
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<(), ErrorApp> {
    let config = ConfigNota::para(tipo);
    let detalle = detalle_evento_pendiente_nota(actualizacion);
    RepositorioNota::nuevo(deps, tipo)
        .registrar_evento(
            empresa_id,
            usuario_id,
            nota_id,
            &actualizacion.evento,
            &detalle,
        )
        .await
        .map_err(|_| ErrorApp::Interno)?;
    if actualizacion.estado == EstadoFactura::Authorized {
        tracing::error!(
            target: "coral_api::facturas::notas::conciliacion",
            operacion = config.operacion_autorizacion_no_aplicada,
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = %nota_id,
            "el proveedor autorizo un envio que la nota ya no admite; revisar a mano"
        );
    }
    tracing::warn!(
        target: "coral_api::facturas::notas::conciliacion",
        operacion = config.operacion_resultado_pendiente,
        tipo_nota = tipo.sufijo_operacion(),
        empresa_id = %empresa_id,
        nota_id = %nota_id,
        evento = actualizacion.evento.as_str(),
        "resultado del proveedor no aplicado por estado de nota"
    );
    Ok(())
}
