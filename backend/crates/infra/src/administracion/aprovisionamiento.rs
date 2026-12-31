use coral_domain::administracion::{EstadoAprovisionamiento, EstadoToken, ModoConexion};
use coral_domain::Ambiente;
use serde_json::json;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::empresas::leer_empresa;
use super::token::{leer_conexion, leer_estado_token, tiene_token_propio, ConexionEmpresa};
use super::{ErrorAdministracion, RepositorioAdministracion};

const CODIGO_CORREO_FALTANTE: &str = "matias_correo_subcuenta_faltante";

const CODIGOS_QUE_PERMITEN_OTRO_CORREO: [&str; 3] = [
    "matias_datos_invalidos",
    "matias_datos_duplicados",
    CODIGO_CORREO_FALTANTE,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intento {
    pub empresa_id: Uuid,
    pub numero: i32,
    pub ambiente: Ambiente,
    pub nit: String,
    pub razon_social: String,
    pub correo: String,
    pub alta_propia_previa: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InicioAprovisionamiento {
    SinLlamada(EstadoToken),
    Llamar(Intento),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultadoAprovisionamiento {
    Conectado(Uuid),
    Reintentable(&'static str),
    RequiereRevision(&'static str),
}

impl ResultadoAprovisionamiento {
    fn estado(self) -> EstadoAprovisionamiento {
        match self {
            Self::Conectado(_) => EstadoAprovisionamiento::Conectado,
            Self::Reintentable(_) => EstadoAprovisionamiento::ErrorReintentable,
            Self::RequiereRevision(_) => EstadoAprovisionamiento::ErrorRequiereRevision,
        }
    }

    fn codigo(self) -> Option<&'static str> {
        match self {
            Self::Conectado(_) => None,
            Self::Reintentable(codigo) | Self::RequiereRevision(codigo) => Some(codigo),
        }
    }

    fn client_uuid(self) -> Option<Uuid> {
        match self {
            Self::Conectado(uuid) => Some(uuid),
            _ => None,
        }
    }
}

fn es_correo_respaldo_antiguo(correo: &str, nit: &str) -> bool {
    correo.eq_ignore_ascii_case(&format!("facturacion-{nit}@example.com"))
}

pub(super) fn correo_subcuenta(
    contacto: Option<&str>,
    administrador: Option<&str>,
) -> Option<String> {
    [contacto, administrador]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|correo| correo.contains('@'))
        .map(str::to_lowercase)
}

impl RepositorioAdministracion {
    pub async fn iniciar_aprovisionamiento(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        email: Option<&str>,
    ) -> Result<InicioAprovisionamiento, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let conexion = leer_conexion(&mut tx, empresa_id).await?;
        if tiene_token_propio(&mut tx, empresa_id).await? {
            return self.sin_cambios(tx, empresa_id).await;
        }
        if !self.casa_software.para(conexion.ambiente) {
            return Err(ErrorAdministracion::CasaSoftwareNoDisponible);
        }
        if esta_conectada(&conexion) {
            return self.sin_cambios(tx, empresa_id).await;
        }
        let Some(intento) = reservar_intento(&mut tx, empresa_id, conexion, email).await? else {
            return self.detener_sin_correo(tx, empresa_id, actor_id).await;
        };
        tx.commit().await?;
        tracing::info!(
            operacion = "aprovisionar_matias",
            empresa_id = %empresa_id,
            intento = intento.numero,
            ambiente = intento.ambiente.como_db(),
            "intento de aprovisionamiento registrado"
        );
        Ok(InicioAprovisionamiento::Llamar(intento))
    }

    async fn sin_cambios(
        &self,
        mut tx: Transaction<'_, Postgres>,
        empresa_id: Uuid,
    ) -> Result<InicioAprovisionamiento, ErrorAdministracion> {
        let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
        tx.commit().await?;
        Ok(InicioAprovisionamiento::SinLlamada(estado))
    }

    async fn detener_sin_correo(
        &self,
        mut tx: Transaction<'_, Postgres>,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<InicioAprovisionamiento, ErrorAdministracion> {
        let resultado = ResultadoAprovisionamiento::Reintentable(CODIGO_CORREO_FALTANTE);
        marcar_correo_faltante(&mut tx, empresa_id).await?;
        registrar_resultado_auditado(&mut tx, empresa_id, actor_id, resultado).await?;
        let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
        tx.commit().await?;
        tracing::warn!(
            operacion = "aprovisionar_matias",
            empresa_id = %empresa_id,
            estado = resultado.estado().como_db(),
            codigo = resultado.codigo(),
            "sin correo para la subcuenta: no se llama a Matias"
        );
        Ok(InicioAprovisionamiento::SinLlamada(estado))
    }

    pub async fn registrar_alta_propia(
        &self,
        actor_id: Uuid,
        intento: &Intento,
    ) -> Result<bool, ErrorAdministracion> {
        let mut tx = self
            .iniciar_cambio_como_admin(intento.empresa_id, actor_id)
            .await?;
        let filas = sqlx::query(
            "UPDATE empresas SET
                 matias_aprovisionamiento_alta_enviada_en = now(),
                 matias_aprovisionamiento_alta_nit = $2,
                 matias_aprovisionamiento_alta_ambiente = $3,
                 matias_aprovisionamiento_alta_correo = $4,
                 matias_aprovisionamiento_actualizado_en = now()
             WHERE id = $1 AND matias_conexion_modo = 'casa_software'
               AND matias_aprovisionamiento_intentos = $5
               AND nit = $2 AND ambiente = $3",
        )
        .bind(intento.empresa_id)
        .bind(&intento.nit)
        .bind(intento.ambiente.como_db())
        .bind(&intento.correo)
        .bind(intento.numero)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok(filas == 1)
    }

    pub async fn registrar_aprovisionamiento(
        &self,
        actor_id: Uuid,
        intento: &Intento,
        resultado: ResultadoAprovisionamiento,
        conservar_alta_propia: bool,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let empresa_id = intento.empresa_id;
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        if guardar_resultado(&mut tx, intento, resultado, conservar_alta_propia).await? {
            registrar_resultado_auditado(&mut tx, empresa_id, actor_id, resultado).await?;
            tracing::info!(
                operacion = "aprovisionar_matias",
                empresa_id = %empresa_id,
                intento = intento.numero,
                estado = resultado.estado().como_db(),
                codigo = resultado.codigo(),
                "resultado de aprovisionamiento guardado"
            );
        } else {
            tracing::warn!(
                operacion = "aprovisionar_matias",
                empresa_id = %empresa_id,
                intento = intento.numero,
                "resultado descartado: la empresa cambio durante el intento"
            );
        }
        let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
        tx.commit().await?;
        Ok(estado)
    }
}

fn esta_conectada(conexion: &ConexionEmpresa) -> bool {
    conexion.modo == ModoConexion::CasaSoftware
        && conexion.estado == EstadoAprovisionamiento::Conectado
        && conexion.client_uuid.is_some()
}

async fn reservar_intento(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    conexion: ConexionEmpresa,
    email: Option<&str>,
) -> Result<Option<Intento>, ErrorAdministracion> {
    let datos = leer_empresa(tx, empresa_id).await?.datos;
    let admite_otro_correo = conexion
        .codigo_error
        .as_deref()
        .is_some_and(|codigo| CODIGOS_QUE_PERMITEN_OTRO_CORREO.contains(&codigo));
    let tiene_alta_propia = conexion
        .alta_propia
        .as_ref()
        .is_some_and(|alta| alta.nit == datos.nit && alta.ambiente == conexion.ambiente);
    let conservar_correo = tiene_alta_propia && !admite_otro_correo;
    let Some(correo) = conexion
        .correo
        .filter(|correo| conservar_correo && !es_correo_respaldo_antiguo(correo, &datos.nit))
        .or_else(|| correo_subcuenta(datos.contact_email.as_deref(), email))
    else {
        return Ok(None);
    };
    let alta_propia_previa = conexion
        .alta_propia
        .as_ref()
        .is_some_and(|alta| alta.coincide(&datos.nit, conexion.ambiente, &correo));
    let numero = sqlx::query(
        "UPDATE empresas SET matias_conexion_modo = 'casa_software', matias_client_uuid = NULL,
             matias_aprovisionamiento_estado = 'pendiente',
             matias_aprovisionamiento_codigo_error = NULL,
             matias_aprovisionamiento_correo = $2,
             matias_aprovisionamiento_intentos = matias_aprovisionamiento_intentos + 1,
             matias_aprovisionamiento_actualizado_en = now()
         WHERE id = $1
         RETURNING matias_aprovisionamiento_intentos",
    )
    .bind(empresa_id)
    .bind(&correo)
    .fetch_one(&mut **tx)
    .await?
    .try_get("matias_aprovisionamiento_intentos")?;
    Ok(Some(Intento {
        empresa_id,
        numero,
        ambiente: conexion.ambiente,
        nit: datos.nit,
        razon_social: datos.legal_name,
        correo,
        alta_propia_previa,
    }))
}

async fn marcar_correo_faltante(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<(), ErrorAdministracion> {
    sqlx::query(
        "UPDATE empresas SET matias_conexion_modo = 'casa_software', matias_client_uuid = NULL,
             matias_aprovisionamiento_estado = 'error_reintentable',
             matias_aprovisionamiento_codigo_error = $2,
             matias_aprovisionamiento_correo = NULL,
             matias_aprovisionamiento_actualizado_en = now()
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind(CODIGO_CORREO_FALTANTE)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn registrar_resultado_auditado(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    actor_id: Uuid,
    resultado: ResultadoAprovisionamiento,
) -> Result<(), ErrorAdministracion> {
    let registro = Registro {
        empresa_id,
        actor_id,
        actor: TipoActor::Usuario,
        accion: AccionAuditada::AprovisionamientoMatias,
        detalle: json!({
            "status": resultado.estado().como_db(),
            "code": resultado.codigo(),
        }),
    };
    registrar(tx, registro).await?;
    Ok(())
}

async fn guardar_resultado(
    tx: &mut Transaction<'_, Postgres>,
    intento: &Intento,
    resultado: ResultadoAprovisionamiento,
    conservar_alta_propia: bool,
) -> Result<bool, ErrorAdministracion> {
    let filas = sqlx::query(
        "UPDATE empresas SET matias_client_uuid = $2,
             matias_aprovisionamiento_estado = $3,
             matias_aprovisionamiento_codigo_error = $4,
             matias_aprovisionamiento_alta_enviada_en =
                 CASE WHEN $8 THEN matias_aprovisionamiento_alta_enviada_en ELSE NULL END,
             matias_aprovisionamiento_alta_nit =
                 CASE WHEN $8 THEN matias_aprovisionamiento_alta_nit ELSE NULL END,
             matias_aprovisionamiento_alta_ambiente =
                 CASE WHEN $8 THEN matias_aprovisionamiento_alta_ambiente ELSE NULL END,
             matias_aprovisionamiento_alta_correo =
                 CASE WHEN $8 THEN matias_aprovisionamiento_alta_correo ELSE NULL END,
             matias_aprovisionamiento_actualizado_en = now()
         WHERE id = $1 AND matias_conexion_modo = 'casa_software'
           AND matias_aprovisionamiento_intentos = $5 AND nit = $6 AND ambiente = $7",
    )
    .bind(intento.empresa_id)
    .bind(resultado.client_uuid())
    .bind(resultado.estado().como_db())
    .bind(resultado.codigo())
    .bind(intento.numero)
    .bind(&intento.nit)
    .bind(intento.ambiente.como_db())
    .bind(conservar_alta_propia)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    Ok(filas == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_correo_prefiere_el_de_contacto_sobre_el_del_administrador() {
        assert_eq!(
            correo_subcuenta(Some(" Conta@Ejemplo.test "), Some("a@ejemplo.test")),
            Some("conta@ejemplo.test".to_owned())
        );
    }

    #[test]
    fn sin_correo_de_contacto_se_usa_el_del_administrador() {
        for contacto in [None, Some(""), Some("sin-arroba")] {
            assert_eq!(
                correo_subcuenta(contacto, Some("A@Ejemplo.test")),
                Some("a@ejemplo.test".to_owned())
            );
        }
    }

    #[test]
    fn sin_ningun_correo_no_se_inventa_uno() {
        assert_eq!(correo_subcuenta(None, None), None);
        assert_eq!(correo_subcuenta(Some("  "), Some("sin-arroba")), None);
    }
}
