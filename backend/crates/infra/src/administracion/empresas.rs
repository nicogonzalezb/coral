use coral_domain::administracion::{
    AmbientePublico, CambiosEmpresa, DatosEmpresa, DatosResolucion, EmpresaDetalle,
};
use coral_domain::{Ambiente, ContextoTenant};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::db::iniciar_tx_tenant;
use crate::error::InfraError;

use super::aprovisionamiento::correo_subcuenta;
use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::emisiones::invalidar_emisiones_en_preparacion;
use super::token::tiene_token_propio;
use super::{ErrorAdministracion, RepositorioAdministracion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidacionRegimen {
    Pendiente,
    EnCatalogo,
}

impl RepositorioAdministracion {
    pub async fn existe_empresa_instalada(&self) -> Result<bool, ErrorAdministracion> {
        let mut tx = iniciar_tx_tenant(&self.pool, ContextoTenant::vacio()).await?;
        let existe = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM instalacion)")
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(existe)
    }

    pub async fn crear_empresa(
        &self,
        actor_id: Uuid,
        email: Option<&str>,
        datos: DatosEmpresa,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        let empresa_id = Uuid::new_v4();
        let contexto = ContextoTenant::empresa_y_usuario(empresa_id, actor_id);
        let mut tx = iniciar_tx_tenant(&self.pool, contexto).await?;
        insertar_empresa(&mut tx, empresa_id, &datos).await?;
        if self.casa_software.para(Ambiente::from(datos.environment)) {
            marcar_pendiente(&mut tx, empresa_id, &datos, email).await?;
        }
        sqlx::query("INSERT INTO instalacion (empresa_id) VALUES ($1)")
            .bind(empresa_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol, email)
             VALUES ($1, $2, 'admin', $3)",
        )
        .bind(empresa_id)
        .bind(actor_id)
        .bind(email)
        .execute(&mut *tx)
        .await?;
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion: AccionAuditada::EmpresaCreada,
            detalle: json!({ "nit": datos.nit, "environment": datos.environment }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        tracing::info!(operacion = "crear_empresa", empresa_id = %empresa_id, "empresa creada");
        Ok(EmpresaDetalle {
            id: empresa_id,
            datos,
        })
    }

    pub async fn obtener_empresa(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        let mut tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        let empresa = leer_empresa(&mut tx, empresa_id).await?;
        tx.commit().await?;
        Ok(empresa)
    }

    pub async fn actualizar_empresa(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        cambios: CambiosEmpresa,
        validacion_regimen: ValidacionRegimen,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let anterior = leer_empresa(&mut tx, empresa_id).await?.datos;
        let mut datos = cambios.aplicar_a(&anterior);
        exigir_identidad_editable(&mut tx, empresa_id, &anterior, &datos).await?;
        if validacion_regimen == ValidacionRegimen::Pendiente && datos.regime.is_some() {
            if !conserva_regimen_y_ambiente(&anterior, &datos) {
                tx.rollback().await?;
                return Err(ErrorAdministracion::RegimenSinValidar);
            }
            datos.regime.clone_from(&anterior.regime);
        }
        reemplazar_empresa(&mut tx, empresa_id, &datos).await?;
        reiniciar_conexion_si_cambia_identidad(&mut tx, empresa_id, &anterior, &datos).await?;
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion: AccionAuditada::EmpresaActualizada,
            detalle: json!({ "campos": campos_cambiados(&anterior, &datos) }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        tracing::info!(operacion = "actualizar_empresa", empresa_id = %empresa_id, "empresa actualizada");
        Ok(EmpresaDetalle {
            id: empresa_id,
            datos,
        })
    }
}

fn conserva_regimen_y_ambiente(anterior: &DatosEmpresa, nuevo: &DatosEmpresa) -> bool {
    anterior.environment == nuevo.environment
        && anterior.regime.as_deref().map(str::trim) == nuevo.regime.as_deref().map(str::trim)
}

fn campos_cambiados(anterior: &DatosEmpresa, nuevo: &DatosEmpresa) -> Vec<String> {
    let anterior = serde_json::to_value(anterior).unwrap_or_default();
    let nuevo = serde_json::to_value(nuevo).unwrap_or_default();
    nuevo
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(campo, valor)| anterior.get(campo.as_str()) != Some(*valor))
        .map(|(campo, _)| campo.clone())
        .collect()
}

async fn exigir_identidad_editable(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    anterior: &DatosEmpresa,
    nuevo: &DatosEmpresa,
) -> Result<(), ErrorAdministracion> {
    let cambia_nit = anterior.nit != nuevo.nit || anterior.dv != nuevo.dv;
    let cambia_ambiente = anterior.environment != nuevo.environment;
    if cambia_ambiente && tiene_token_propio(tx, empresa_id).await? {
        return Err(ErrorAdministracion::TokenPresente);
    }
    if !cambia_nit && !cambia_ambiente {
        return Ok(());
    }
    invalidar_emisiones_en_preparacion(tx, empresa_id).await?;
    let hay_emisiones: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM facturas WHERE empresa_id = $1
         AND (estado NOT IN ('draft', 'validation_error')
              OR referencia_proveedor IS NOT NULL OR contenido_bloqueado))",
    )
    .bind(empresa_id)
    .fetch_one(&mut **tx)
    .await?;
    if hay_emisiones && cambia_nit {
        return Err(ErrorAdministracion::NitBloqueado);
    }
    if hay_emisiones {
        return Err(ErrorAdministracion::AmbienteBloqueado);
    }
    let nit_ligado_al_token =
        anterior.nit != nuevo.nit && anterior.environment == AmbientePublico::Production;
    if nit_ligado_al_token && tiene_token_propio(tx, empresa_id).await? {
        return Err(ErrorAdministracion::TokenPresente);
    }
    Ok(())
}

async fn marcar_pendiente(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    datos: &DatosEmpresa,
    email: Option<&str>,
) -> Result<(), ErrorAdministracion> {
    sqlx::query(
        "UPDATE empresas SET matias_conexion_modo = 'casa_software',
             matias_aprovisionamiento_estado = 'pendiente',
             matias_aprovisionamiento_correo = $2,
             matias_aprovisionamiento_actualizado_en = now()
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind(correo_subcuenta(datos.contact_email.as_deref(), email))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn reiniciar_conexion_si_cambia_identidad(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    anterior: &DatosEmpresa,
    nuevo: &DatosEmpresa,
) -> Result<(), ErrorAdministracion> {
    let cambia_nit = anterior.nit != nuevo.nit;
    let cambia_ambiente = anterior.environment != nuevo.environment;
    if !cambia_nit && !cambia_ambiente {
        return Ok(());
    }
    sqlx::query(
        "UPDATE empresas SET matias_client_uuid = NULL,
             matias_aprovisionamiento_estado =
                 CASE matias_conexion_modo WHEN 'casa_software' THEN 'pendiente'
                 ELSE 'no_aplica' END,
             matias_aprovisionamiento_codigo_error = NULL,
             matias_aprovisionamiento_correo = NULL,
             matias_aprovisionamiento_alta_enviada_en = NULL,
             matias_aprovisionamiento_alta_nit = NULL,
             matias_aprovisionamiento_alta_ambiente = NULL,
             matias_aprovisionamiento_alta_correo = NULL,
             matias_aprovisionamiento_actualizado_en = now()
         WHERE id = $1",
    )
    .bind(empresa_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insertar_empresa(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    datos: &DatosEmpresa,
) -> Result<(), ErrorAdministracion> {
    sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(empresa_id)
    .bind(&datos.nit)
    .bind(&datos.dv)
    .bind(&datos.legal_name)
    .bind(Ambiente::from(datos.environment).como_db())
    .execute(&mut **tx)
    .await?;
    reemplazar_empresa(tx, empresa_id, datos).await
}

async fn reemplazar_empresa(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    datos: &DatosEmpresa,
) -> Result<(), ErrorAdministracion> {
    let resolucion = datos.resolution.as_ref();
    let resolucion_nc = datos.credit_note_resolution.as_ref();
    let resolucion_nd = datos.debit_note_resolution.as_ref();
    sqlx::query(
        "UPDATE empresas SET
             nit = $2, dv = $3, razon_social = $4, ambiente = $5, regimen = $6,
             logo_url = $7, contacto_email = $8, contacto_telefono = $9,
             contacto_direccion = $10, maticerts_cuenta_id = $11,
             resolucion_numero = $12, resolucion_prefijo = $13,
             resolucion_rango_desde = $14, resolucion_rango_hasta = $15,
             resolucion_fecha_desde = $16, resolucion_fecha_hasta = $17,
             resolucion_nc_numero = $18, resolucion_nc_prefijo = $19,
             resolucion_nc_rango_desde = $20, resolucion_nc_rango_hasta = $21,
             resolucion_nc_fecha_desde = $22, resolucion_nc_fecha_hasta = $23,
             resolucion_nd_numero = $24, resolucion_nd_prefijo = $25,
             resolucion_nd_rango_desde = $26, resolucion_nd_rango_hasta = $27,
             resolucion_nd_fecha_desde = $28, resolucion_nd_fecha_hasta = $29
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind(&datos.nit)
    .bind(&datos.dv)
    .bind(&datos.legal_name)
    .bind(Ambiente::from(datos.environment).como_db())
    .bind(&datos.regime)
    .bind(&datos.logo_url)
    .bind(&datos.contact_email)
    .bind(&datos.contact_phone)
    .bind(&datos.contact_address)
    .bind(datos.maticerts_account_id)
    .bind(resolucion.map(|r| r.number.as_str()))
    .bind(resolucion.map(|r| r.prefix.as_str()))
    .bind(resolucion.map(|r| r.range_from))
    .bind(resolucion.map(|r| r.range_to))
    .bind(resolucion.map(|r| r.valid_from))
    .bind(resolucion.map(|r| r.valid_to))
    .bind(resolucion_nc.map(|r| r.number.as_str()))
    .bind(resolucion_nc.map(|r| r.prefix.as_str()))
    .bind(resolucion_nc.map(|r| r.range_from))
    .bind(resolucion_nc.map(|r| r.range_to))
    .bind(resolucion_nc.map(|r| r.valid_from))
    .bind(resolucion_nc.map(|r| r.valid_to))
    .bind(resolucion_nd.map(|r| r.number.as_str()))
    .bind(resolucion_nd.map(|r| r.prefix.as_str()))
    .bind(resolucion_nd.map(|r| r.range_from))
    .bind(resolucion_nd.map(|r| r.range_to))
    .bind(resolucion_nd.map(|r| r.valid_from))
    .bind(resolucion_nd.map(|r| r.valid_to))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(super) async fn leer_empresa(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<EmpresaDetalle, ErrorAdministracion> {
    let fila = sqlx::query(
        "SELECT nit, dv, razon_social, ambiente, regimen, logo_url, contacto_email,
                contacto_telefono, contacto_direccion, maticerts_cuenta_id,
                resolucion_numero, resolucion_prefijo, resolucion_rango_desde,
                resolucion_rango_hasta, resolucion_fecha_desde, resolucion_fecha_hasta,
                resolucion_nc_numero, resolucion_nc_prefijo, resolucion_nc_rango_desde,
                resolucion_nc_rango_hasta, resolucion_nc_fecha_desde, resolucion_nc_fecha_hasta,
                resolucion_nd_numero, resolucion_nd_prefijo, resolucion_nd_rango_desde,
                resolucion_nd_rango_hasta, resolucion_nd_fecha_desde, resolucion_nd_fecha_hasta
         FROM empresas WHERE id = $1",
    )
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ErrorAdministracion::NoEncontrado)?;
    let ambiente: String = fila.try_get("ambiente")?;
    let ambiente = Ambiente::desde_db(&ambiente).map_err(InfraError::Dominio)?;
    Ok(EmpresaDetalle {
        id: empresa_id,
        datos: DatosEmpresa {
            nit: fila.try_get("nit")?,
            dv: fila.try_get("dv")?,
            legal_name: fila.try_get("razon_social")?,
            environment: AmbientePublico::from(ambiente),
            regime: fila.try_get("regimen")?,
            logo_url: fila.try_get("logo_url")?,
            contact_email: fila.try_get("contacto_email")?,
            contact_phone: fila.try_get("contacto_telefono")?,
            contact_address: fila.try_get("contacto_direccion")?,
            maticerts_account_id: fila.try_get("maticerts_cuenta_id")?,
            resolution: leer_resolucion(&fila, "resolucion")?,
            credit_note_resolution: leer_resolucion(&fila, "resolucion_nc")?,
            debit_note_resolution: leer_resolucion(&fila, "resolucion_nd")?,
        },
    })
}

fn leer_resolucion(
    fila: &PgRow,
    prefijo_columna: &str,
) -> Result<Option<DatosResolucion>, ErrorAdministracion> {
    let numero = format!("{prefijo_columna}_numero");
    let prefijo = format!("{prefijo_columna}_prefijo");
    let rango_desde = format!("{prefijo_columna}_rango_desde");
    let rango_hasta = format!("{prefijo_columna}_rango_hasta");
    let fecha_desde = format!("{prefijo_columna}_fecha_desde");
    let fecha_hasta = format!("{prefijo_columna}_fecha_hasta");
    let campos = (
        fila.try_get(numero.as_str())?,
        fila.try_get(prefijo.as_str())?,
        fila.try_get(rango_desde.as_str())?,
        fila.try_get(rango_hasta.as_str())?,
        fila.try_get(fecha_desde.as_str())?,
        fila.try_get(fecha_hasta.as_str())?,
    );
    Ok(match campos {
        (
            Some(number),
            Some(prefix),
            Some(range_from),
            Some(range_to),
            Some(valid_from),
            Some(valid_to),
        ) => Some(DatosResolucion {
            number,
            prefix,
            range_from,
            range_to,
            valid_from,
            valid_to,
        }),
        _ => None,
    })
}
