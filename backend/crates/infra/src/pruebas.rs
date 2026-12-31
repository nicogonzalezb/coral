use std::str::FromStr;
use std::sync::OnceLock;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;

use crate::db::ejecutar_migraciones;

const ROL_APP: &str = "coral_app";
static CLAVE_APP: OnceLock<String> = OnceLock::new();
static ROL_APP_ASEGURADO: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

fn clave_app() -> &'static str {
    CLAVE_APP.get_or_init(|| format!("Coral_{}", uuid::Uuid::new_v4().simple()))
}
const CERROJO_ROL_APP: i64 = 7_311_042;
const CODIGO_CLAVE_RECHAZADA: &str = "28P01";
const REINTENTOS_CLAVE_NUEVA: u32 = 20;
const ESPERA_CLAVE_NUEVA: std::time::Duration = std::time::Duration::from_millis(500);

const VARIABLE_URL: &str = "CORAL_TEST_DATABASE_URL";
const VARIABLE_REQUERIR: &str = "CORAL_REQUIRE_DB_TESTS";

pub fn decidir_url_pruebas(
    url: Option<String>,
    requerir: Option<String>,
) -> Result<Option<String>, String> {
    if let Some(url) = url.filter(|valor| !valor.trim().is_empty()) {
        return Ok(Some(url));
    }
    if requerir.as_deref() == Some("1") {
        return Err(format!(
            "{VARIABLE_URL} no esta definida y {VARIABLE_REQUERIR}=1: las pruebas de PostgreSQL son obligatorias"
        ));
    }
    Ok(None)
}

pub fn url_base_de_pruebas() -> Option<String> {
    let decision = decidir_url_pruebas(
        std::env::var(VARIABLE_URL).ok(),
        std::env::var(VARIABLE_REQUERIR).ok(),
    );
    match decision {
        Ok(Some(url)) => Some(url),
        Ok(None) => {
            eprintln!("SKIP: {VARIABLE_URL} no esta definida; omitiendo prueba de PostgreSQL");
            None
        }
        Err(mensaje) => panic!("{mensaje}"),
    }
}

pub struct BaseAislada {
    pub admin: PgPool,
    pub app: PgPool,
    principal: PgPool,
    nombre: String,
}

impl BaseAislada {
    pub async fn eliminar(self) {
        self.app.close().await;
        self.admin.close().await;
        sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", self.nombre))
            .execute(&self.principal)
            .await
            .expect("eliminar base aislada");
    }
}

pub async fn preparar_base_aislada(database_url: &str) -> BaseAislada {
    let principal = PgPool::connect(database_url)
        .await
        .expect("conectar a la base principal de pruebas");
    preparar_pool_app(&principal, database_url)
        .await
        .close()
        .await;
    let nombre = format!("coral_aislada_{}", uuid::Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE {nombre}"))
        .execute(&principal)
        .await
        .expect("crear base aislada");
    let opciones = PgConnectOptions::from_str(database_url)
        .expect("parsear CORAL_TEST_DATABASE_URL")
        .database(&nombre);
    let admin = PgPoolOptions::new()
        .max_connections(3)
        .connect_with(opciones.clone())
        .await
        .expect("conectar a la base aislada");
    ejecutar_migraciones(&admin)
        .await
        .expect("migrar base aislada");
    otorgar_permisos(&admin).await;
    let app = conectar_como_app(opciones).await;
    BaseAislada {
        admin,
        app,
        principal,
        nombre,
    }
}

pub async fn preparar_pool_app(admin_pool: &PgPool, database_url: &str) -> PgPool {
    exigir_admin_que_salte_rls(admin_pool).await;
    ejecutar_migraciones(admin_pool)
        .await
        .expect("ejecutar migraciones");
    ROL_APP_ASEGURADO
        .get_or_init(|| asegurar_rol_app(admin_pool))
        .await;
    otorgar_permisos(admin_pool).await;
    let opciones =
        PgConnectOptions::from_str(database_url).expect("parsear CORAL_TEST_DATABASE_URL");
    conectar_como_app(opciones).await
}

async fn exigir_admin_que_salte_rls(admin_pool: &PgPool) {
    let salta_rls: bool = sqlx::query_scalar(
        "SELECT rolsuper OR rolbypassrls FROM pg_roles WHERE rolname = current_user",
    )
    .fetch_one(admin_pool)
    .await
    .expect("leer atributos del rol de CORAL_TEST_DATABASE_URL");
    assert!(
        salta_rls,
        "el rol de CORAL_TEST_DATABASE_URL debe ser superusuario o tener BYPASSRLS: las pruebas siembran datos saltando RLS"
    );
}

async fn conectar_como_app(opciones: PgConnectOptions) -> PgPool {
    let app_options = opciones.username(ROL_APP).password(clave_app());
    let mut reintentos_restantes = REINTENTOS_CLAVE_NUEVA;
    loop {
        let resultado = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(app_options.clone())
            .await;
        match resultado {
            Ok(pool) => return pool,
            Err(error) if reintentos_restantes > 0 && es_clave_rechazada(&error) => {
                reintentos_restantes -= 1;
                tokio::time::sleep(ESPERA_CLAVE_NUEVA).await;
            }
            Err(error) => panic!("conectar app_pool como coral_app: {error}"),
        }
    }
}

fn es_clave_rechazada(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|detalle| detalle.code())
        .is_some_and(|codigo| codigo == CODIGO_CLAVE_RECHAZADA)
}

async fn asegurar_rol_app(admin_pool: &PgPool) {
    let mut tx = admin_pool.begin().await.expect("iniciar tx de rol app");
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(CERROJO_ROL_APP)
        .execute(&mut *tx)
        .await
        .expect("bloquear creacion de rol app");
    let clave = clave_app();
    sqlx::query(&format!(
        "DO $$
        BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
                CREATE ROLE coral_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD '{clave}';
            ELSE
                ALTER ROLE coral_app WITH LOGIN NOCREATEDB NOCREATEROLE PASSWORD '{clave}';
            END IF;
        END
        $$;"
    ))
    .execute(&mut *tx)
    .await
    .expect("asegurar rol coral_app: el rol de CORAL_TEST_DATABASE_URL debe ser superusuario o haber creado coral_app");
    let privilegiado: bool = sqlx::query_scalar(
        "SELECT r.rolsuper OR r.rolbypassrls OR r.rolcreatedb OR r.rolcreaterole
            OR EXISTS (SELECT 1 FROM pg_auth_members m WHERE m.member = r.oid)
         FROM pg_roles r WHERE r.rolname = 'coral_app'",
    )
    .fetch_one(&mut *tx)
    .await
    .expect("leer atributos de coral_app");
    assert!(
        !privilegiado,
        "coral_app es superusuario, salta RLS, puede crear bases o roles, o pertenece a otro rol: corrigelo con un superusuario antes de probar"
    );
    tx.commit().await.expect("commit rol coral_app");
}

async fn otorgar_permisos(admin_pool: &PgPool) {
    let mut tx = admin_pool.begin().await.expect("iniciar tx de permisos");
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(CERROJO_ROL_APP)
        .execute(&mut *tx)
        .await
        .expect("bloquear permisos de rol app");
    sqlx::query("GRANT USAGE ON SCHEMA public TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant usage schema");
    sqlx::query(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE empresas, usuarios_empresa, secretos_empresa TO coral_app",
    )
    .execute(&mut *tx)
    .await
    .expect("grant tablas base a coral_app");
    sqlx::query("GRANT SELECT, INSERT, UPDATE ON TABLE facturas TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant facturas a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE facturas_eventos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant facturas_eventos a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE facturas_intentos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant facturas_intentos a coral_app");
    sqlx::query("GRANT SELECT, INSERT, UPDATE ON TABLE notas_credito TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant notas_credito a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE notas_credito_intentos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant notas_credito_intentos a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE notas_credito_eventos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant notas_credito_eventos a coral_app");
    sqlx::query("GRANT SELECT, INSERT, UPDATE ON TABLE notas_debito TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant notas_debito a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE notas_debito_intentos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant notas_debito_intentos a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE notas_debito_eventos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant notas_debito_eventos a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE instalacion, auditoria TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant instalacion y auditoria a coral_app");
    sqlx::query("GRANT SELECT, INSERT, UPDATE ON TABLE compras_certificado TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant compras_certificado a coral_app");
    sqlx::query("GRANT SELECT, INSERT ON TABLE compras_certificado_eventos TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant compras_certificado_eventos a coral_app");
    sqlx::query("GRANT SELECT ON TABLE administradores_plataforma TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant administradores_plataforma a coral_app");
    sqlx::query("GRANT SELECT, INSERT, DELETE ON TABLE logos_empresa TO coral_app")
        .execute(&mut *tx)
        .await
        .expect("grant logos_empresa a coral_app");
    sqlx::query(
        "GRANT UPDATE (tipo_mime, contenido, actualizado_en) ON TABLE logos_empresa TO coral_app",
    )
    .execute(&mut *tx)
    .await
    .expect("grant update de logos_empresa a coral_app");
    tx.commit().await.expect("commit permisos coral_app");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn con_url_usa_la_url_aunque_no_se_requiera() {
        let url = Some("postgres://postgres@127.0.0.1:55432/coral_test".to_owned());
        assert_eq!(decidir_url_pruebas(url.clone(), None), Ok(url.clone()));
        assert_eq!(
            decidir_url_pruebas(url.clone(), Some("0".to_owned())),
            Ok(url.clone())
        );
        assert_eq!(
            decidir_url_pruebas(url.clone(), Some("1".to_owned())),
            Ok(url)
        );
    }

    #[test]
    fn sin_url_y_sin_requerir_omite_la_prueba() {
        assert_eq!(decidir_url_pruebas(None, None), Ok(None));
        assert_eq!(decidir_url_pruebas(None, Some("0".to_owned())), Ok(None));
        assert_eq!(decidir_url_pruebas(Some("   ".to_owned()), None), Ok(None));
    }

    #[test]
    fn sin_url_y_con_requerir_falla_con_mensaje_claro() {
        let resultado = decidir_url_pruebas(None, Some("1".to_owned()));
        let mensaje = resultado.expect_err("debe fallar");
        assert!(mensaje.contains("CORAL_TEST_DATABASE_URL"));
        assert!(mensaje.contains("CORAL_REQUIRE_DB_TESTS=1"));

        assert!(decidir_url_pruebas(Some("  ".to_owned()), Some("1".to_owned())).is_err());
    }
}
