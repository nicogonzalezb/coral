mod common;

use coral_domain::{Ambiente, ContextoTenant, RolEmpresa, TipoSecreto};
use coral_infra::db::{crear_pool, iniciar_tx_tenant};
use coral_infra::membresias::{PostgresRepositorioMembresias, RepositorioMembresias};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use sqlx::{Acquire, PgPool, Row};
use uuid::Uuid;

const ROL_APP: &str = "coral_app";

async fn verificar_privilegios_rol_app(admin_pool: &PgPool) {
    let fila_rol = sqlx::query("SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = $1")
        .bind(ROL_APP)
        .fetch_one(admin_pool)
        .await
        .expect("consultar pg_roles");

    let es_super: bool = fila_rol.try_get("rolsuper").expect("rolsuper");
    let tiene_bypass: bool = fila_rol.try_get("rolbypassrls").expect("rolbypassrls");
    assert!(!es_super);
    assert!(!tiene_bypass);

    let tablas = sqlx::query(
        "SELECT tablename, tableowner
         FROM pg_tables
         WHERE schemaname = 'public'
           AND tablename IN ('empresas', 'usuarios_empresa', 'secretos_empresa')
         ORDER BY tablename",
    )
    .fetch_all(admin_pool)
    .await
    .expect("consultar pg_tables");

    assert_eq!(tablas.len(), 3);
    for fila in tablas {
        let dueno: String = fila.try_get("tableowner").expect("tableowner");
        assert_ne!(dueno, ROL_APP);
    }

    let tablas_con_rls = sqlx::query(
        "SELECT relname, relrowsecurity, relforcerowsecurity
         FROM pg_class
         WHERE relnamespace = 'public'::regnamespace
           AND relname IN ('empresas', 'usuarios_empresa', 'secretos_empresa', 'administradores_plataforma')",
    )
    .fetch_all(admin_pool)
    .await
    .expect("consultar pg_class");

    assert_eq!(tablas_con_rls.len(), 4);
    for fila in tablas_con_rls {
        let tabla: String = fila.try_get("relname").expect("relname");
        let rls: bool = fila.try_get("relrowsecurity").expect("relrowsecurity");
        let rls_forzada: bool = fila
            .try_get("relforcerowsecurity")
            .expect("relforcerowsecurity");
        assert!(rls, "RLS deshabilitada en {tabla}");
        assert!(rls_forzada, "RLS no forzada en {tabla}");
    }
}

async fn insertar_empresa_y_membresia(
    app_pool: &PgPool,
    empresa_id: Uuid,
    nit: &str,
    razon_social: &str,
    ambiente: Ambiente,
    usuario_id: Uuid,
    rol: &str,
) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("iniciar tx insert empresa");

    sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(empresa_id)
    .bind(nit)
    .bind("7")
    .bind(razon_social)
    .bind(ambiente.como_db())
    .execute(&mut *tx)
    .await
    .expect("insertar empresa");

    sqlx::query(
        "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol)
         VALUES ($1, $2, $3)",
    )
    .bind(empresa_id)
    .bind(usuario_id)
    .bind(rol)
    .execute(&mut *tx)
    .await
    .expect("insertar usuario_empresa");

    tx.commit()
        .await
        .expect("commit insert empresa y membresia");
}

async fn pasar_a_produccion(app_pool: &PgPool, empresa_id: Uuid) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("iniciar tx paso a produccion");
    let actualizadas = sqlx::query("UPDATE empresas SET ambiente = $1 WHERE id = $2")
        .bind(Ambiente::Produccion.como_db())
        .bind(empresa_id)
        .execute(&mut *tx)
        .await
        .expect("pasar empresa a produccion")
        .rows_affected();
    assert_eq!(actualizadas, 1);
    tx.commit().await.expect("commit paso a produccion");
}

fn nit_aleatorio() -> String {
    format!("{:09}", Uuid::new_v4().as_u128() % 1_000_000_000)
}

fn codigo_error_db(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(|db_err| db_err.code())
        .map(|codigo| codigo.into_owned())
}

async fn verificar_rol_invalido_rechazado(app_pool: &PgPool, empresa_id: Uuid) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("iniciar tx para probar rol invalido");

    let err = sqlx::query(
        "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol)
         VALUES ($1, $2, $3)",
    )
    .bind(empresa_id)
    .bind(Uuid::new_v4())
    .bind("operador")
    .execute(&mut *tx)
    .await
    .expect_err("rol operador debe ser rechazado");
    assert_eq!(codigo_error_db(&err).as_deref(), Some("23514"));
    tx.rollback().await.expect("rollback tras rol invalido");
}

async fn verificar_nit_duplicado_rechazado(app_pool: &PgPool, nit_existente: &str) {
    let empresa_duplicada = Uuid::new_v4();
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_duplicada))
        .await
        .expect("iniciar tx para probar nit duplicado");

    let err = sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(empresa_duplicada)
    .bind(nit_existente)
    .bind("7")
    .bind("Empresa Duplicada SAS")
    .bind(Ambiente::Habilitacion.como_db())
    .execute(&mut *tx)
    .await
    .expect_err("nit duplicado debe ser rechazado");
    assert_eq!(codigo_error_db(&err).as_deref(), Some("23505"));
    tx.rollback().await.expect("rollback tras nit duplicado");
}

async fn verificar_visibilidad_solo_empresa(
    app_pool: &PgPool,
    empresa_propia: Uuid,
    empresa_ajena: Uuid,
) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_propia))
        .await
        .expect("iniciar tx solo_empresa");

    let ids_empresas: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM empresas")
        .fetch_all(&mut *tx)
        .await
        .expect("consultar empresas");
    assert_eq!(ids_empresas, vec![empresa_propia]);

    let conteo_ajena_empresas: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM empresas WHERE id = $1")
            .bind(empresa_ajena)
            .fetch_one(&mut *tx)
            .await
            .expect("contar empresa ajena en empresas");
    assert_eq!(conteo_ajena_empresas, 0);

    let ids_membresias: Vec<Uuid> = sqlx::query_scalar("SELECT empresa_id FROM usuarios_empresa")
        .fetch_all(&mut *tx)
        .await
        .expect("consultar usuarios_empresa");
    assert_eq!(ids_membresias, vec![empresa_propia]);

    let conteo_ajena_membresias: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM usuarios_empresa WHERE empresa_id = $1")
            .bind(empresa_ajena)
            .fetch_one(&mut *tx)
            .await
            .expect("contar empresa ajena en usuarios_empresa");
    assert_eq!(conteo_ajena_membresias, 0);

    let ids_secretos: Vec<Uuid> = sqlx::query_scalar("SELECT empresa_id FROM secretos_empresa")
        .fetch_all(&mut *tx)
        .await
        .expect("consultar secretos_empresa");
    assert_eq!(ids_secretos, vec![empresa_propia]);

    let conteo_ajena_secretos: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM secretos_empresa WHERE empresa_id = $1")
            .bind(empresa_ajena)
            .fetch_one(&mut *tx)
            .await
            .expect("contar empresa ajena en secretos_empresa");
    assert_eq!(conteo_ajena_secretos, 0);

    tx.commit().await.expect("commit visibilidad solo_empresa");
}

async fn verificar_cero_filas_sin_contexto(app_pool: &PgPool, empresa_a: Uuid) {
    let mut tx_vacio = iniciar_tx_tenant(app_pool, ContextoTenant::vacio())
        .await
        .expect("iniciar tx vacio");

    let c_empresas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM empresas")
        .fetch_one(&mut *tx_vacio)
        .await
        .expect("contar empresas con contexto vacio");
    let c_usuarios: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM usuarios_empresa")
        .fetch_one(&mut *tx_vacio)
        .await
        .expect("contar usuarios_empresa con contexto vacio");
    let c_secretos: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM secretos_empresa")
        .fetch_one(&mut *tx_vacio)
        .await
        .expect("contar secretos_empresa con contexto vacio");

    assert_eq!(c_empresas, 0);
    assert_eq!(c_usuarios, 0);
    assert_eq!(c_secretos, 0);
    tx_vacio.commit().await.expect("commit tx vacio");

    let mut conn = app_pool.acquire().await.expect("adquirir conexion");
    {
        let mut tx_a = conn.begin().await.expect("begin en conexion reutilizada");
        sqlx::query("SELECT set_config('app.empresa_id', $1, true)")
            .bind(empresa_a.to_string())
            .execute(&mut *tx_a)
            .await
            .expect("set_config empresa_a");
        let vistas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM empresas")
            .fetch_one(&mut *tx_a)
            .await
            .expect("contar empresas dentro de tx_a");
        assert_eq!(vistas, 1);
        tx_a.commit().await.expect("commit tx_a");
    }

    let c_empresas_reuso: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM empresas")
        .fetch_one(&mut *conn)
        .await
        .expect("contar empresas tras commit en conexion reutilizada");
    let c_usuarios_reuso: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM usuarios_empresa")
        .fetch_one(&mut *conn)
        .await
        .expect("contar usuarios_empresa tras commit en conexion reutilizada");
    let c_secretos_reuso: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM secretos_empresa")
        .fetch_one(&mut *conn)
        .await
        .expect("contar secretos_empresa tras commit en conexion reutilizada");

    assert_eq!(c_empresas_reuso, 0);
    assert_eq!(c_usuarios_reuso, 0);
    assert_eq!(c_secretos_reuso, 0);
}

#[tokio::test]
async fn rls_postgres_aisla_tenants_y_falla_cerrado() {
    let Some(database_url) = common::url_base_de_pruebas() else {
        return;
    };

    let admin_pool = crear_pool(&database_url)
        .await
        .expect("conectar pool admin");
    let app_pool = common::preparar_pool_app(&admin_pool, &database_url).await;
    verificar_privilegios_rol_app(&admin_pool).await;

    let empresa_a = Uuid::new_v4();
    let empresa_b = Uuid::new_v4();
    let usuario_a = Uuid::new_v4();
    let usuario_b = Uuid::new_v4();
    let nit_a = nit_aleatorio();
    let nit_b = nit_aleatorio();

    insertar_empresa_y_membresia(
        &app_pool,
        empresa_a,
        &nit_a,
        "Empresa Alfa SAS",
        Ambiente::Habilitacion,
        usuario_a,
        "admin",
    )
    .await;

    insertar_empresa_y_membresia(
        &app_pool,
        empresa_b,
        &nit_b,
        "Empresa Beta SAS",
        Ambiente::Habilitacion,
        usuario_b,
        "facturador",
    )
    .await;
    pasar_a_produccion(&app_pool, empresa_b).await;

    verificar_rol_invalido_rechazado(&app_pool, empresa_a).await;
    verificar_nit_duplicado_rechazado(&app_pool, &nit_a).await;

    {
        let mut tx = iniciar_tx_tenant(&app_pool, ContextoTenant::solo_empresa(empresa_a))
            .await
            .expect("iniciar tx para probar reasignacion de membresia");

        let err_reasignacion =
            sqlx::query("UPDATE usuarios_empresa SET usuario_id = $1 WHERE empresa_id = $2")
                .bind(usuario_b)
                .bind(empresa_a)
                .execute(&mut *tx)
                .await
                .expect_err("reasignar el usuario de una membresia debe fallar");
        let codigo = err_reasignacion
            .as_database_error()
            .and_then(|err| err.code())
            .map(|codigo| codigo.into_owned());
        assert_eq!(codigo.as_deref(), Some("23514"));
        tx.rollback().await.expect("rollback tras reasignacion");
    }

    {
        let mut tx = iniciar_tx_tenant(&app_pool, ContextoTenant::solo_empresa(empresa_a))
            .await
            .expect("iniciar tx para probar update cruzado");

        let filas_afectadas =
            sqlx::query("UPDATE usuarios_empresa SET rol = 'admin' WHERE empresa_id = $1")
                .bind(empresa_b)
                .execute(&mut *tx)
                .await
                .expect("update cruzado no debe fallar sino no afectar filas")
                .rows_affected();
        assert_eq!(filas_afectadas, 0);

        let borradas = sqlx::query("DELETE FROM empresas WHERE id = $1")
            .bind(empresa_b)
            .execute(&mut *tx)
            .await
            .expect("delete cruzado no debe fallar sino no afectar filas")
            .rows_affected();
        assert_eq!(borradas, 0);
        tx.rollback().await.expect("rollback tras update cruzado");
    }

    let cifrador = CifradorSecretos::desde_bytes([0x42; 32]);
    let almacen = AlmacenSecretosPostgres::nuevo(app_pool.clone(), cifrador);
    let secreto_a = b"token-matias-alfa-secreto";
    let secreto_b = b"token-matias-beta-secreto";

    almacen
        .guardar(empresa_a, TipoSecreto::MatiasToken, secreto_a)
        .await
        .expect("guardar secreto empresa_a");
    almacen
        .guardar(empresa_b, TipoSecreto::MatiasToken, secreto_b)
        .await
        .expect("guardar secreto empresa_b");

    {
        let mut tx = iniciar_tx_tenant(&app_pool, ContextoTenant::solo_empresa(empresa_a))
            .await
            .expect("iniciar tx para probar rechazo insert cruzado");

        let err_membresia = sqlx::query(
            "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol)
             VALUES ($1, $2, $3)",
        )
        .bind(empresa_b)
        .bind(Uuid::new_v4())
        .bind("admin")
        .execute(&mut *tx)
        .await
        .expect_err("insert cruzado en usuarios_empresa debe fallar por RLS");
        assert!(err_membresia.as_database_error().is_some());
        tx.rollback().await.expect("rollback tras error membresia");
    }

    {
        let mut tx = iniciar_tx_tenant(&app_pool, ContextoTenant::solo_empresa(empresa_a))
            .await
            .expect("iniciar tx para probar rechazo insert secreto cruzado");

        let err_secreto = sqlx::query(
            "INSERT INTO secretos_empresa (empresa_id, tipo, valor_cifrado, nonce)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(empresa_b)
        .bind(TipoSecreto::ClaveP12.como_str())
        .bind(vec![1u8, 2, 3, 4])
        .bind(vec![9u8; 12])
        .execute(&mut *tx)
        .await
        .expect_err("insert cruzado en secretos_empresa debe fallar por RLS");
        assert!(err_secreto.as_database_error().is_some());
        tx.rollback().await.expect("rollback tras error secreto");
    }

    verificar_visibilidad_solo_empresa(&app_pool, empresa_a, empresa_b).await;
    verificar_visibilidad_solo_empresa(&app_pool, empresa_b, empresa_a).await;

    let obtenido_a = almacen
        .obtener(empresa_a, TipoSecreto::MatiasToken)
        .await
        .expect("obtener secreto_a")
        .expect("secreto_a presente");
    assert_eq!(obtenido_a, secreto_a);

    let obtenido_b = almacen
        .obtener(empresa_b, TipoSecreto::MatiasToken)
        .await
        .expect("obtener secreto_b")
        .expect("secreto_b presente");
    assert_eq!(obtenido_b, secreto_b);

    let ausente_a = almacen
        .obtener(empresa_a, TipoSecreto::CertificadoP12)
        .await
        .expect("consultar tipo ausente");
    assert_eq!(ausente_a, None);

    verificar_cero_filas_sin_contexto(&app_pool, empresa_a).await;

    let repo_membresias = PostgresRepositorioMembresias::nuevo(app_pool.clone());
    let mem_a = repo_membresias
        .listar_por_usuario(usuario_a)
        .await
        .expect("listar membresias usuario_a");
    assert_eq!(mem_a.len(), 1);
    assert_eq!(mem_a[0].empresa.id, empresa_a);
    assert_eq!(mem_a[0].empresa.ambiente, Ambiente::Habilitacion);
    assert_eq!(mem_a[0].rol, RolEmpresa::Admin);

    let mem_b = repo_membresias
        .listar_por_usuario(usuario_b)
        .await
        .expect("listar membresias usuario_b");
    assert_eq!(mem_b.len(), 1);
    assert_eq!(mem_b[0].empresa.id, empresa_b);
    assert_eq!(mem_b[0].empresa.ambiente, Ambiente::Produccion);
    assert_eq!(mem_b[0].rol, RolEmpresa::Facturador);

    let mem_desconocido = repo_membresias
        .listar_por_usuario(Uuid::new_v4())
        .await
        .expect("listar membresias usuario desconocido");
    assert!(mem_desconocido.is_empty());

    let mut tx_usuario = iniciar_tx_tenant(&app_pool, ContextoTenant::solo_usuario(usuario_a))
        .await
        .expect("iniciar tx solo_usuario");

    let empresas_usuario: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM empresas")
        .fetch_all(&mut *tx_usuario)
        .await
        .expect("consultar empresas solo_usuario");
    assert_eq!(empresas_usuario, vec![empresa_a]);

    let membresias_usuario: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT empresa_id, usuario_id FROM usuarios_empresa")
            .fetch_all(&mut *tx_usuario)
            .await
            .expect("consultar usuarios_empresa solo_usuario");
    assert_eq!(membresias_usuario, vec![(empresa_a, usuario_a)]);

    let secretos_usuario: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM secretos_empresa")
        .fetch_one(&mut *tx_usuario)
        .await
        .expect("consultar secretos_empresa solo_usuario");
    assert_eq!(secretos_usuario, 0);

    tx_usuario.commit().await.expect("commit tx solo_usuario");
}
