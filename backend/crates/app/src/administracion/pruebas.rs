use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use coral_domain::administracion::{
    AmbientePublico, CambiosEmpresa, DatosEmpresa, EmpresaDetalle, EstadoAprovisionamiento,
    EstadoToken, ModoConexion, NuevaEmpresa, NuevoToken,
};
use coral_domain::{Ambiente, Empresa, MembresiaEmpresa, RolEmpresa, UsuarioAutenticado};
use coral_infra::administracion::{
    ErrorAdministracion, InicioAprovisionamiento, Intento, OperacionesAdministracion,
    ResultadoAprovisionamiento, ValidacionRegimen,
};
use coral_infra::configuracion_emision::{ConfiguracionEmision, RepositorioConfiguracionEmision};
use coral_infra::error::InfraError;
use coral_infra::facturacion::{
    AprovisionadorProveedor, ErrorCasaSoftware, ErrorProveedor, FabricaProveedor,
    ProveedorFacturacion, RegimenContable, SolicitudSubcuenta, Subcuenta, TokenCandidato,
};
use coral_infra::membresias::RepositorioMembresias;
use serde_json::json;
use uuid::Uuid;

use super::{DependenciasAdministracion, ServicioCasaSoftware};
use crate::pruebas::{configuracion, Bitacora, ProveedorFalso, RespuestaTitular, NIT};

pub const CORREO: &str = "facturacion@ejemplo.test";
pub const SECRETO: &str = "secreto-ficticio-de-matias";
pub const REGIMEN: &str = "48";

pub type Busqueda = Result<Vec<Subcuenta>, ErrorCasaSoftware>;
pub type RespuestaCatalogo = fn() -> Result<Vec<RegimenContable>, ErrorProveedor>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registro {
    pub resultado: ResultadoAprovisionamiento,
    pub conservar_alta_propia: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidatoVisto {
    pub empresa_id: Uuid,
    pub ambiente: Ambiente,
    pub client_uuid: Option<String>,
    pub token: Vec<u8>,
}

pub struct EscenarioAdmin {
    pub empresa_id: Uuid,
    pub actor: UsuarioAutenticado,
    pub rol: Option<RolEmpresa>,
    pub config: Option<ConfiguracionEmision>,
    pub empresa_instalada: bool,
    pub regimen_sin_validar: bool,
    pub requiere_llamada: bool,
    pub alta_propia_previa: bool,
    pub alta_vigente: bool,
    pub casa_software_disponible: bool,
    pub creacion_interrumpida: bool,
    pub busquedas: Mutex<VecDeque<Busqueda>>,
    pub creacion: Result<Uuid, ErrorCasaSoftware>,
    pub catalogo: RespuestaCatalogo,
    pub titular: RespuestaTitular,
    pub bitacora: Bitacora,
    pub registros: Mutex<Vec<Registro>>,
    pub solicitudes: Mutex<Vec<SolicitudSubcuenta>>,
    pub candidatos: Mutex<Vec<CandidatoVisto>>,
    pub titulares_guardados: Mutex<Vec<Option<String>>>,
    pub ambientes_de_catalogo: Mutex<Vec<Ambiente>>,
}

impl EscenarioAdmin {
    pub fn nuevo() -> Self {
        let empresa_id = Uuid::new_v4();
        Self {
            empresa_id,
            actor: UsuarioAutenticado {
                usuario_id: Uuid::new_v4(),
                email: Some(CORREO.to_owned()),
            },
            rol: Some(RolEmpresa::Admin),
            config: Some(configuracion(empresa_id)),
            empresa_instalada: false,
            regimen_sin_validar: false,
            requiere_llamada: true,
            alta_propia_previa: false,
            alta_vigente: true,
            casa_software_disponible: true,
            creacion_interrumpida: false,
            busquedas: Mutex::default(),
            creacion: Ok(Uuid::new_v4()),
            catalogo: || {
                Ok(vec![RegimenContable {
                    code: REGIMEN.to_owned(),
                    description: "Responsable de IVA".to_owned(),
                }])
            },
            titular: || Ok(NIT.to_owned()),
            bitacora: Bitacora::default(),
            registros: Mutex::default(),
            solicitudes: Mutex::default(),
            candidatos: Mutex::default(),
            titulares_guardados: Mutex::default(),
            ambientes_de_catalogo: Mutex::default(),
        }
    }

    pub fn en_produccion() -> Self {
        let mut escenario = Self::nuevo();
        escenario.config_mut().ambiente = Ambiente::Produccion;
        escenario
    }

    pub fn config_mut(&mut self) -> &mut ConfiguracionEmision {
        self.config.as_mut().expect("configuracion")
    }

    pub fn con_busquedas(self, busquedas: impl IntoIterator<Item = Busqueda>) -> Self {
        *self.busquedas.lock().expect("busquedas") = busquedas.into_iter().collect();
        self
    }

    pub fn activar(self) -> (Arc<Self>, DependenciasAdministracion) {
        let escenario = Arc::new(self);
        let deps = DependenciasAdministracion {
            repositorio: escenario.clone(),
            membresias: escenario.clone(),
            fabrica_proveedor: escenario.clone(),
            configuracion_emision: escenario.clone(),
            casa_software: Some(ServicioCasaSoftware::nuevo(escenario.clone())),
            bootstrap_admin_id: Some(escenario.actor.usuario_id),
        };
        (escenario, deps)
    }

    pub fn llamadas(&self) -> Vec<&'static str> {
        self.bitacora.lock().expect("bitacora").clone()
    }

    pub fn registro(&self) -> Registro {
        let registros = self.registros.lock().expect("registros");
        assert_eq!(registros.len(), 1);
        registros[0].clone()
    }

    pub fn ambientes_de_catalogo(&self) -> Vec<Ambiente> {
        self.ambientes_de_catalogo
            .lock()
            .expect("ambientes")
            .clone()
    }

    fn anotar(&self, llamada: &'static str) {
        self.bitacora.lock().expect("bitacora").push(llamada);
    }

    fn exigir_acceso(&self, empresa_id: Uuid, actor_id: Uuid) -> Result<(), ErrorAdministracion> {
        if empresa_id != self.empresa_id || actor_id != self.actor.usuario_id {
            return Err(ErrorAdministracion::NoEncontrado);
        }
        match self.rol {
            Some(RolEmpresa::Admin) => Ok(()),
            Some(RolEmpresa::Facturador) => Err(ErrorAdministracion::RolInsuficiente),
            None => Err(ErrorAdministracion::NoEncontrado),
        }
    }

    fn intento(&self) -> Intento {
        Intento {
            empresa_id: self.empresa_id,
            numero: 1,
            ambiente: Ambiente::Habilitacion,
            nit: NIT.to_owned(),
            razon_social: "Empresa Demo SAS".to_owned(),
            correo: CORREO.to_owned(),
            alta_propia_previa: self.alta_propia_previa,
        }
    }

    fn detalle(&self, datos: DatosEmpresa) -> EmpresaDetalle {
        EmpresaDetalle {
            id: self.empresa_id,
            datos,
        }
    }
}

pub fn estado_token() -> EstadoToken {
    EstadoToken {
        configured: true,
        environment: Some(AmbientePublico::Sandbox),
        updated_at: None,
        connection_mode: ModoConexion::CasaSoftware,
        casa_software_available: true,
        provisioning_status: EstadoAprovisionamiento::Pendiente,
        provisioning_error_code: None,
        has_client_uuid: false,
    }
}

pub fn subcuenta(correo: &str, activa: bool) -> Subcuenta {
    Subcuenta {
        uuid: Uuid::new_v4(),
        correo: correo.to_owned(),
        activa,
    }
}

pub fn nuevo_token(token: &str, ambiente: AmbientePublico) -> NuevoToken {
    serde_json::from_value(json!({ "token": token, "environment": ambiente })).expect("token")
}

pub fn nueva_empresa() -> NuevaEmpresa {
    serde_json::from_value(json!({
        "nit": NIT,
        "dv": "8",
        "legal_name": "Empresa Demo SAS",
        "regime": REGIMEN,
    }))
    .expect("empresa")
}

pub fn cambios_empresa(ambiente: AmbientePublico) -> CambiosEmpresa {
    serde_json::from_value(json!({
        "nit": NIT,
        "dv": "8",
        "legal_name": "Empresa Demo SAS",
        "environment": ambiente,
        "regime": REGIMEN,
    }))
    .expect("cambios")
}

#[async_trait]
impl OperacionesAdministracion for EscenarioAdmin {
    async fn existe_empresa_instalada(&self) -> Result<bool, ErrorAdministracion> {
        self.anotar("instalada");
        Ok(self.empresa_instalada)
    }

    async fn crear_empresa(
        &self,
        actor_id: Uuid,
        email: Option<&str>,
        datos: DatosEmpresa,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        assert_eq!(actor_id, self.actor.usuario_id);
        assert_eq!(email, self.actor.email.as_deref());
        self.anotar("crear_empresa");
        Ok(self.detalle(datos))
    }

    async fn actualizar_empresa(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        cambios: CambiosEmpresa,
        validacion_regimen: ValidacionRegimen,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        self.exigir_acceso(empresa_id, actor_id)?;
        match validacion_regimen {
            ValidacionRegimen::Pendiente => {
                self.anotar("actualizar_pendiente");
                if self.regimen_sin_validar {
                    return Err(ErrorAdministracion::RegimenSinValidar);
                }
            }
            ValidacionRegimen::EnCatalogo => self.anotar("actualizar_en_catalogo"),
        }
        Ok(self.detalle(cambios.datos))
    }

    async fn estado_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        self.anotar("estado_token");
        self.exigir_acceso(empresa_id, actor_id)?;
        Ok(estado_token())
    }

    async fn guardar_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        _: NuevoToken,
        titular_verificado: Option<String>,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        self.exigir_acceso(empresa_id, actor_id)?;
        self.anotar("guardar_token");
        self.titulares_guardados
            .lock()
            .expect("titulares")
            .push(titular_verificado);
        Ok(estado_token())
    }

    async fn iniciar_aprovisionamiento(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        email: Option<&str>,
    ) -> Result<InicioAprovisionamiento, ErrorAdministracion> {
        self.anotar("iniciar");
        self.exigir_acceso(empresa_id, actor_id)?;
        assert_eq!(email, self.actor.email.as_deref());
        if !self.casa_software_disponible {
            return Err(ErrorAdministracion::CasaSoftwareNoDisponible);
        }
        if !self.requiere_llamada {
            return Ok(InicioAprovisionamiento::SinLlamada(estado_token()));
        }
        Ok(InicioAprovisionamiento::Llamar(self.intento()))
    }

    async fn registrar_alta_propia(
        &self,
        actor_id: Uuid,
        intento: &Intento,
    ) -> Result<bool, ErrorAdministracion> {
        self.exigir_acceso(intento.empresa_id, actor_id)?;
        self.anotar("alta_propia");
        Ok(self.alta_vigente)
    }

    async fn registrar_aprovisionamiento(
        &self,
        actor_id: Uuid,
        intento: &Intento,
        resultado: ResultadoAprovisionamiento,
        conservar_alta_propia: bool,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        self.exigir_acceso(intento.empresa_id, actor_id)?;
        self.anotar("registrar");
        self.registros.lock().expect("registros").push(Registro {
            resultado,
            conservar_alta_propia,
        });
        Ok(estado_token())
    }
}

#[async_trait]
impl AprovisionadorProveedor for EscenarioAdmin {
    async fn buscar_subcuentas(&self, _: Ambiente, empresa_id: Uuid, nit: &str) -> Busqueda {
        assert_eq!(empresa_id, self.empresa_id);
        assert_eq!(nit, NIT);
        self.anotar("buscar");
        let siguiente = self.busquedas.lock().expect("busquedas").pop_front();
        siguiente.unwrap_or_else(|| Ok(Vec::new()))
    }

    async fn crear_subcuenta(
        &self,
        _: Ambiente,
        empresa_id: Uuid,
        solicitud: &SolicitudSubcuenta,
    ) -> Result<Uuid, ErrorCasaSoftware> {
        assert_eq!(empresa_id, self.empresa_id);
        assert!(!self.creacion_interrumpida, "creacion interrumpida");
        self.anotar("crear_subcuenta");
        self.solicitudes
            .lock()
            .expect("solicitudes")
            .push(solicitud.clone());
        self.creacion
    }
}

#[async_trait]
impl RepositorioMembresias for EscenarioAdmin {
    async fn listar_por_usuario(&self, _: Uuid) -> Result<Vec<MembresiaEmpresa>, InfraError> {
        let membresia = self.rol.zip(self.config.as_ref()).map(|(rol, config)| {
            let empresa = Empresa {
                id: self.empresa_id,
                nit: config.nit.clone(),
                dv: config.dv.clone(),
                razon_social: config.razon_social.clone(),
                ambiente: config.ambiente,
            };
            MembresiaEmpresa { empresa, rol }
        });
        Ok(membresia.into_iter().collect())
    }

    async fn rol_en_empresa(&self, _: Uuid, _: Uuid) -> Result<Option<RolEmpresa>, InfraError> {
        Ok(self.rol)
    }
}

#[async_trait]
impl RepositorioConfiguracionEmision for EscenarioAdmin {
    async fn cargar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Option<ConfiguracionEmision>, InfraError> {
        assert_eq!(empresa_id, self.empresa_id);
        assert_eq!(usuario_id, self.actor.usuario_id);
        self.anotar("configuracion");
        Ok(self.config.clone())
    }
}

#[async_trait]
impl FabricaProveedor for EscenarioAdmin {
    async fn para_empresa(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        Err(ErrorProveedor::NoDisponible)
    }

    async fn para_token(
        &self,
        candidato: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        self.candidatos
            .lock()
            .expect("candidatos")
            .push(CandidatoVisto {
                empresa_id: candidato.empresa_id,
                ambiente: candidato.ambiente,
                client_uuid: candidato.client_uuid,
                token: candidato.token.to_vec(),
            });
        Ok(Arc::new(ProveedorFalso {
            bitacora: self.bitacora.clone(),
            titular: self.titular,
            ..ProveedorFalso::default()
        }))
    }

    async fn consultar_regimenes_contables(
        &self,
        ambiente: Ambiente,
    ) -> Result<Vec<RegimenContable>, ErrorProveedor> {
        self.anotar("catalogo");
        self.ambientes_de_catalogo
            .lock()
            .expect("ambientes")
            .push(ambiente);
        (self.catalogo)()
    }
}
