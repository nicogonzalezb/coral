use coral_domain::ContextoTenant;
use coral_infra::db::iniciar_tx_tenant;
use coral_infra::pruebas::{preparar_base_aislada, url_base_de_pruebas, BaseAislada};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

const PNG: &[u8] = include_bytes!("../../../tests/imagenes/logo.png");
const PERMISO_DENEGADO: &str = "42501";
const RESTRICCION_VIOLADA: &str = "23514";

async fn contexto(pool: &PgPool, empresa_id: Uuid) -> Transaction<'_, Postgres> {
    iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("contexto")
}

async fn insertar_logo(
    pool: &PgPool,
    contexto_id: Uuid,
    empresa_id: Uuid,
    mime: &str,
    contenido: &[u8],
) -> Result<(), sqlx::Error> {
    let mut tx = contexto(pool, contexto_id).await;
    sqlx::query("INSERT INTO logos_empresa (empresa_id, tipo_mime, contenido) VALUES ($1, $2, $3)")
        .bind(empresa_id)
        .bind(mime)
        .bind(contenido)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

fn codigo(resultado: Result<(), sqlx::Error>) -> String {
    resultado
        .expect_err("debe fallar")
        .as_database_error()
        .and_then(|error| error.code())
        .expect("codigo")
        .into_owned()
}

async fn dos_empresas() -> Option<(BaseAislada, Uuid, Uuid)> {
    let bases = preparar_base_aislada(&url_base_de_pruebas()?).await;
    let empresas = [Uuid::new_v4(), Uuid::new_v4()];
    for (empresa_id, nit) in empresas.into_iter().zip(["900000001", "900000002"]) {
        sqlx::query(
            "INSERT INTO empresas (id, nit, dv, razon_social, ambiente)
             VALUES ($1, $2, '7', 'Empresa Ficticia', 'habilitacion')",
        )
        .bind(empresa_id)
        .bind(nit)
        .execute(&bases.admin)
        .await
        .expect("empresa");
    }
    Some((bases, empresas[0], empresas[1]))
}

#[tokio::test]
async fn rls_aisla_el_logo_entre_empresas() {
    let Some((bases, propia, ajena)) = dos_empresas().await else {
        return;
    };
    let protegida: bool = sqlx::query_scalar(
        "SELECT relrowsecurity AND relforcerowsecurity FROM pg_class
         WHERE oid = 'public.logos_empresa'::regclass",
    )
    .fetch_one(&bases.admin)
    .await
    .expect("rls");
    assert!(protegida);
    insertar_logo(&bases.app, propia, propia, "image/png", PNG)
        .await
        .expect("logo propio");
    assert_eq!(
        codigo(insertar_logo(&bases.app, propia, ajena, "image/png", PNG).await),
        PERMISO_DENEGADO
    );

    let sin_contexto: i64 = sqlx::query_scalar("SELECT count(*) FROM logos_empresa")
        .fetch_one(&bases.app)
        .await
        .expect("sin contexto");
    assert_eq!(sin_contexto, 0);

    let mut tx = contexto(&bases.app, ajena).await;
    let visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM logos_empresa")
        .fetch_one(&mut *tx)
        .await
        .expect("visibles");
    assert_eq!(visibles, 0);
    for sentencia in [
        "UPDATE logos_empresa SET actualizado_en = now()",
        "DELETE FROM logos_empresa",
    ] {
        let filas = sqlx::query(sentencia)
            .execute(&mut *tx)
            .await
            .expect("sentencia ajena")
            .rows_affected();
        assert_eq!(filas, 0, "{sentencia}");
    }
    tx.commit().await.expect("commit");

    let mut tx = contexto(&bases.app, propia).await;
    let contenido: Vec<u8> = sqlx::query_scalar("SELECT contenido FROM logos_empresa")
        .fetch_one(&mut *tx)
        .await
        .expect("contenido");
    assert_eq!(contenido, PNG);
    tx.rollback().await.expect("rollback");
    bases.eliminar().await;
}

#[tokio::test]
async fn coral_app_solo_tiene_los_permisos_necesarios() {
    let Some((bases, propia, ajena)) = dos_empresas().await else {
        return;
    };
    insertar_logo(&bases.app, propia, propia, "image/png", PNG)
        .await
        .expect("logo");
    for (permiso, esperado) in [
        ("SELECT", true),
        ("INSERT", true),
        ("DELETE", true),
        ("UPDATE", false),
        ("TRUNCATE", false),
        ("REFERENCES", false),
        ("TRIGGER", false),
    ] {
        let concedido: bool =
            sqlx::query_scalar("SELECT has_table_privilege('coral_app', 'logos_empresa', $1)")
                .bind(permiso)
                .fetch_one(&bases.admin)
                .await
                .expect("permiso");
        assert_eq!(concedido, esperado, "{permiso}");
    }
    let mut tx = contexto(&bases.app, propia).await;
    let cambio = sqlx::query("UPDATE logos_empresa SET empresa_id = $1")
        .bind(ajena)
        .execute(&mut *tx)
        .await
        .map(|_| ());
    assert_eq!(codigo(cambio), PERMISO_DENEGADO);
    tx.rollback().await.expect("rollback");
    bases.eliminar().await;
}

#[tokio::test]
async fn la_base_limita_tipo_y_tamano() {
    let Some((bases, empresa_id, _)) = dos_empresas().await else {
        return;
    };
    let exacto = vec![0; 1_048_576];
    let excedido = vec![0; 1_048_577];
    for (mime, contenido) in [
        ("image/svg+xml", PNG),
        ("image/png", b"".as_slice()),
        ("image/jpeg", &excedido),
    ] {
        let resultado = insertar_logo(&bases.app, empresa_id, empresa_id, mime, contenido).await;
        assert_eq!(codigo(resultado), RESTRICCION_VIOLADA, "{mime}");
    }
    insertar_logo(&bases.app, empresa_id, empresa_id, "image/jpeg", &exacto)
        .await
        .expect("tamano exacto");
    bases.eliminar().await;
}
