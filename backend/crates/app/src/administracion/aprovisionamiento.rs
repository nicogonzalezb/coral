use std::sync::Arc;

use coral_domain::administracion::EstadoToken;
use coral_infra::administracion::{
    ErrorAdministracion, InicioAprovisionamiento, Intento, OperacionesAdministracion,
    ResultadoAprovisionamiento,
};
use coral_infra::facturacion::{
    AprovisionadorProveedor, ErrorCasaSoftware, SolicitudSubcuenta, Subcuenta,
};
use tracing::Instrument;
use uuid::Uuid;

const CODIGO_CONFLICTO_NIT: &str = "matias_subcuenta_conflicto_nit";
const CODIGO_SUBCUENTA_INACTIVA: &str = "matias_subcuenta_inactiva";

#[derive(Clone)]
pub struct ServicioCasaSoftware {
    aprovisionador: Arc<dyn AprovisionadorProveedor>,
    turno: Arc<tokio::sync::Mutex<()>>,
}

struct Resolucion {
    resultado: ResultadoAprovisionamiento,
    conservar_alta_propia: bool,
}

impl ServicioCasaSoftware {
    pub fn nuevo(aprovisionador: Arc<dyn AprovisionadorProveedor>) -> Self {
        Self {
            aprovisionador,
            turno: Arc::default(),
        }
    }

    pub async fn aprovisionar(
        &self,
        repositorio: Arc<dyn OperacionesAdministracion>,
        empresa_id: Uuid,
        actor_id: Uuid,
        email: Option<String>,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let servicio = self.clone();
        let tarea = async move {
            let _turno = servicio.turno.lock().await;
            let inicio = repositorio
                .iniciar_aprovisionamiento(empresa_id, actor_id, email.as_deref())
                .await?;
            let intento = match inicio {
                InicioAprovisionamiento::SinLlamada(estado) => return Ok(estado),
                InicioAprovisionamiento::Llamar(intento) => intento,
            };
            match servicio
                .resolver(repositorio.as_ref(), actor_id, &intento)
                .await?
            {
                Some(resolucion) => {
                    repositorio
                        .registrar_aprovisionamiento(
                            actor_id,
                            &intento,
                            resolucion.resultado,
                            resolucion.conservar_alta_propia,
                        )
                        .await
                }
                None => repositorio.estado_token(empresa_id, actor_id).await,
            }
        };
        tokio::spawn(tarea.in_current_span())
            .await
            .unwrap_or_else(|error| {
                tracing::error!(
                    target: "coral_api::administracion::aprovisionamiento",
                    operacion = "aprovisionar_matias",
                    empresa_id = %empresa_id,
                    error = %error,
                    "la tarea de aprovisionamiento no termino"
                );
                Err(ErrorAdministracion::TareaInterrumpida)
            })
    }

    async fn resolver(
        &self,
        repositorio: &dyn OperacionesAdministracion,
        actor_id: Uuid,
        intento: &Intento,
    ) -> Result<Option<Resolucion>, ErrorAdministracion> {
        match self.reconciliar(intento, intento.alta_propia_previa).await {
            Ok(Some(resultado)) => Ok(Some(Resolucion {
                resultado,
                conservar_alta_propia: intento.alta_propia_previa,
            })),
            Ok(None) => self.crear(repositorio, actor_id, intento).await,
            Err(error) => Ok(Some(Resolucion {
                resultado: fallo(intento, error),
                conservar_alta_propia: intento.alta_propia_previa,
            })),
        }
    }

    async fn reconciliar(
        &self,
        intento: &Intento,
        puede_adoptar: bool,
    ) -> Result<Option<ResultadoAprovisionamiento>, ErrorCasaSoftware> {
        let subcuentas = self
            .aprovisionador
            .buscar_subcuentas(intento.ambiente, intento.empresa_id, &intento.nit)
            .await?;
        Ok(decidir(&subcuentas, &intento.correo, puede_adoptar))
    }

    async fn crear(
        &self,
        repositorio: &dyn OperacionesAdministracion,
        actor_id: Uuid,
        intento: &Intento,
    ) -> Result<Option<Resolucion>, ErrorAdministracion> {
        if !repositorio.registrar_alta_propia(actor_id, intento).await? {
            tracing::warn!(
                target: "coral_api::administracion::aprovisionamiento",
                operacion = "aprovisionar_matias",
                empresa_id = %intento.empresa_id,
                intento = intento.numero,
                "alta cancelada: la empresa cambio antes de llamar a Matias"
            );
            return Ok(None);
        }
        let solicitud = SolicitudSubcuenta {
            nit: intento.nit.clone(),
            razon_social: intento.razon_social.clone(),
            correo: intento.correo.clone(),
        };
        let creada = self
            .aprovisionador
            .crear_subcuenta(intento.ambiente, intento.empresa_id, &solicitud)
            .await;
        let resolucion = match creada {
            Ok(uuid) => Resolucion {
                resultado: ResultadoAprovisionamiento::Conectado(uuid),
                conservar_alta_propia: true,
            },
            Err(ErrorCasaSoftware::Duplicado) if !intento.alta_propia_previa => {
                tracing::warn!(
                    target: "coral_api::administracion::aprovisionamiento",
                    operacion = "aprovisionar_matias",
                    empresa_id = %intento.empresa_id,
                    codigo = CODIGO_CONFLICTO_NIT,
                    "Matias reporto duplicado sin alta previa propia"
                );
                Resolucion {
                    resultado: ResultadoAprovisionamiento::RequiereRevision(CODIGO_CONFLICTO_NIT),
                    conservar_alta_propia: false,
                }
            }
            Err(ErrorCasaSoftware::Duplicado) => {
                tracing::warn!(
                    target: "coral_api::administracion::aprovisionamiento",
                    operacion = "aprovisionar_matias",
                    empresa_id = %intento.empresa_id,
                    codigo = ErrorCasaSoftware::Duplicado.codigo(),
                    "duplicado tras alta previa propia: se reconcilia con Matias"
                );
                let resultado = match self.reconciliar(intento, true).await {
                    Ok(Some(resultado)) => resultado,
                    Ok(None) | Err(_) => fallo(intento, ErrorCasaSoftware::Duplicado),
                };
                Resolucion {
                    resultado,
                    conservar_alta_propia: true,
                }
            }
            Err(error) if error.puede_haber_creado_la_subcuenta() => {
                tracing::warn!(
                    target: "coral_api::administracion::aprovisionamiento",
                    operacion = "aprovisionar_matias",
                    empresa_id = %intento.empresa_id,
                    codigo = error.codigo(),
                    "resultado incierto: se reconcilia con Matias"
                );
                let resultado = match self.reconciliar(intento, true).await {
                    Ok(Some(resultado)) => resultado,
                    Ok(None) | Err(_) => fallo(intento, error),
                };
                Resolucion {
                    resultado,
                    conservar_alta_propia: true,
                }
            }
            Err(error) => Resolucion {
                resultado: fallo(intento, error),
                conservar_alta_propia: intento.alta_propia_previa,
            },
        };
        Ok(Some(resolucion))
    }
}

fn fallo(intento: &Intento, error: ErrorCasaSoftware) -> ResultadoAprovisionamiento {
    tracing::warn!(
        target: "coral_api::administracion::aprovisionamiento",
        operacion = "aprovisionar_matias",
        empresa_id = %intento.empresa_id,
        codigo = error.codigo(),
        "aprovisionamiento sin completar"
    );
    ResultadoAprovisionamiento::Reintentable(error.codigo())
}

fn decidir(
    subcuentas: &[Subcuenta],
    correo: &str,
    puede_adoptar: bool,
) -> Option<ResultadoAprovisionamiento> {
    if subcuentas.is_empty() {
        return None;
    }
    if !puede_adoptar {
        return Some(ResultadoAprovisionamiento::RequiereRevision(
            CODIGO_CONFLICTO_NIT,
        ));
    }
    let resultado = match subcuentas {
        [unica] if !unica.correo.eq_ignore_ascii_case(correo) => {
            ResultadoAprovisionamiento::RequiereRevision(CODIGO_CONFLICTO_NIT)
        }
        [unica] if !unica.activa => {
            ResultadoAprovisionamiento::RequiereRevision(CODIGO_SUBCUENTA_INACTIVA)
        }
        [unica] => ResultadoAprovisionamiento::Conectado(unica.uuid),
        _ => ResultadoAprovisionamiento::RequiereRevision(CODIGO_CONFLICTO_NIT),
    };
    Some(resultado)
}
