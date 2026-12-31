use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coral_domain::facturas::{EstadoFactura, Totales};
use coral_infra::facturacion::{ErrorProveedor, EstadoRemoto, ProveedorFacturacion};
use coral_infra::facturas::{
    ActualizacionEmision, FacturaRegistro, IntentoVigente, ResultadoActualizacion,
};
use uuid::Uuid;

use crate::acceso::membresia_escritura;
use crate::dependencias::Dependencias;
use crate::errores::{CodigoError, ErrorApp};
use crate::maquina_estados::{
    self, verificar_emisor_confiable, DocumentoEmitible, TextosCicloEmision,
};
use crate::proveedor::referencia_desde_factura;

use super::evento_pendiente::registrar_evento_pendiente;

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

pub async fn conciliar(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<FacturaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let caso = CasoPendiente::cargar(deps.clone(), empresa_id, usuario_id, factura_id).await?;
    maquina_estados::conciliar(&caso).await
}

pub struct CasoPendiente {
    pub deps: Dependencias,
    pub empresa_id: Uuid,
    pub usuario_id: Uuid,
    pub factura: FacturaRegistro,
    pub intento: IntentoVigente,
}

impl CasoPendiente {
    pub async fn cargar(
        deps: Dependencias,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Self, ErrorApp> {
        let factura = deps
            .facturas
            .obtener(empresa_id, usuario_id, factura_id)
            .await
            .map_err(|_| ErrorApp::Interno)?
            .ok_or_else(ErrorApp::no_encontrado)?;
        if !factura.admite_conciliacion() {
            return Err(ErrorApp::ConCodigo(
                CodigoError::InvalidState,
                DETALLE_ESTADO_CONCILIACION,
            ));
        }
        let intento = deps
            .facturas
            .intento_vigente(empresa_id, usuario_id, factura_id)
            .await
            .map_err(|_| ErrorApp::Interno)?
            .ok_or_else(ErrorApp::no_encontrado)?;
        Ok(Self {
            deps,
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
    ) -> Result<FacturaRegistro, ErrorApp> {
        match resultado {
            ResultadoActualizacion::Actualizada(registro) => Ok(*registro),
            ResultadoActualizacion::NoEncontrada => Err(ErrorApp::no_encontrado()),
            ResultadoActualizacion::EstadoNoAdmitido => {
                registrar_evento_pendiente(
                    &self.deps,
                    self.empresa_id,
                    self.usuario_id,
                    self.factura.id,
                    actualizacion,
                )
                .await?;
                Err(ErrorApp::ConCodigo(
                    CodigoError::InvoiceStateChanged,
                    DETALLE_ESTADO_CAMBIADO,
                ))
            }
        }
    }

    async fn anotar(&self, evento: &str, detalle: &str) -> Result<(), ErrorApp> {
        self.deps
            .facturas
            .registrar_evento(
                self.empresa_id,
                self.usuario_id,
                self.factura.id,
                evento,
                detalle,
            )
            .await
            .map_err(|_| ErrorApp::Interno)
    }
}

#[async_trait]
impl DocumentoEmitible for CasoPendiente {
    type Proveedor = Arc<dyn ProveedorFacturacion>;
    type Registro = FacturaRegistro;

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
        self.deps.espera_liberacion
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
            .deps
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
    ) -> Result<FacturaRegistro, ErrorApp> {
        actualizacion.clave_intento = self.factura.clave_idempotencia.clone();
        let resultado = self
            .deps
            .facturas
            .registrar_resultado_emision(
                self.empresa_id,
                self.usuario_id,
                self.factura.id,
                &actualizacion,
            )
            .await
            .map_err(|_| ErrorApp::Interno)?;
        self.responder(resultado, &actualizacion).await
    }

    async fn sin_cambios(&self, evento: &str, detalle: &str) -> Result<FacturaRegistro, ErrorApp> {
        self.anotar(evento, detalle).await?;
        Ok(self.factura.clone())
    }

    async fn liberar_por_administrador(
        &self,
        motivo: &str,
        intentada: &ActualizacionEmision,
    ) -> Result<FacturaRegistro, ErrorApp> {
        let resultado = self
            .deps
            .facturas
            .liberar_por_administrador(
                self.empresa_id,
                self.usuario_id,
                self.factura.id,
                self.factura.clave_idempotencia.as_deref(),
                motivo,
            )
            .await
            .map_err(|_| ErrorApp::Interno)?;
        self.responder(resultado, intentada).await
    }
}
