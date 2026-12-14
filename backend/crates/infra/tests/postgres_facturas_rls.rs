mod common;

use coral_domain::{Ambiente, ContextoTenant};
use coral_infra::db::{crear_pool, iniciar_tx_tenant};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

struct EscenarioFacturas {
    admin_pool: PgPool,
    app_pool: PgPool,
    empresa_a: Uuid,
    empresa_b: Uuid,
    usuario_a: Uuid,
    usuario_b: Uuid,
    factura_a: Uuid,
    factura_b: Uuid,
}

async fn preparar_escenario() -> Option<EscenarioFacturas> {
    let database_url = common::url_base_de_pruebas()?;
    let admin_pool = crear_pool(&database_url).await.expect("pool admin");
    let app_pool = common::preparar_pool_app(&admin_pool, &database_url).await;
    let empresa_a = Uuid::new_v4();
    let empresa_b = Uuid::new_v4();
    let usuario_a = Uuid::new_v4();
    let usuario_b = Uuid::new_v4();
    let factura_a = Uuid::new_v4();
    let factura_b = Uuid::new_v4();
    let nit_a = nit_aleatorio();
    let nit_b = nit_aleatorio();
    insertar_empresa_minima(&app_pool, empresa_a, &nit_a, usuario_a).await;
    insertar_empresa_minima(&app_pool, empresa_b, &nit_b, usuario_b).await;
    insertar_factura(&app_pool, empresa_a, factura_a, usuario_a, "draft", None).await;
    insertar_factura(&app_pool, empresa_b, factura_b, usuario_b, "draft", None).await;
    Some(EscenarioFacturas {
        admin_pool,
        app_pool,
        empresa_a,
        empresa_b,
        usuario_a,
        usuario_b,
        factura_a,
        factura_b,
    })
}

fn nit_aleatorio() -> String {
    format!("{:09}", Uuid::new_v4().as_u128() % 1_000_000_000)
}

async fn insertar_empresa_minima(app_pool: &PgPool, empresa_id: Uuid, nit: &str, usuario_id: Uuid) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx empresa");
    sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(empresa_id)
    .bind(nit)
    .bind("7")
    .bind("Empresa Prueba")
    .bind(Ambiente::Habilitacion.como_db())
    .execute(&mut *tx)
    .await
    .expect("insert empresa");
    sqlx::query("INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol) VALUES ($1, $2, $3)")
        .bind(empresa_id)
        .bind(usuario_id)
        .bind("admin")
        .execute(&mut *tx)
        .await
        .expect("insert membresia");
    tx.commit().await.expect("commit empresa");
}

async fn insertar_factura(
    app_pool: &PgPool,
    empresa_id: Uuid,
    factura_id: Uuid,
    usuario_id: Uuid,
    estado: &str,
    clave: Option<&str>,
) {
    let payload = json!({"items": []});
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx factura");
    sqlx::query(
        "INSERT INTO facturas (id, empresa_id, payload, subtotal, descuento, impuesto, total, clave_idempotencia, created_by)
         VALUES ($1, $2, $3, 0, 0, 0, 0, $4, $5)",
    )
    .bind(factura_id)
    .bind(empresa_id)
    .bind(payload)
    .bind(if estado == "draft" { clave } else { None })
    .bind(usuario_id)
    .execute(&mut *tx)
    .await
    .expect("insert factura");
    tx.commit().await.expect("commit factura");
    if estado != "draft" {
        avanzar_estado_factura(app_pool, empresa_id, factura_id, estado, clave).await;
    }
}

async fn avanzar_estado_factura(
    app_pool: &PgPool,
    empresa_id: Uuid,
    factura_id: Uuid,
    estado: &str,
    clave: Option<&str>,
) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx avanzar");
    match estado {
        "submitting" => {
            sqlx::query(
                "UPDATE facturas SET estado = 'submitting', clave_idempotencia = $2 WHERE id = $1",
            )
            .bind(factura_id)
            .bind(clave.unwrap_or("clave-prueba"))
            .execute(&mut *tx)
            .await
            .expect("a submitting");
        }
        "authorized" => {
            sqlx::query(
                "UPDATE facturas SET estado = 'submitting', clave_idempotencia = $2 WHERE id = $1",
            )
            .bind(factura_id)
            .bind(clave.unwrap_or("clave-auth"))
            .execute(&mut *tx)
            .await
            .expect("a submitting auth");
            sqlx::query(
                "UPDATE facturas SET estado = 'authorized', numero = 'FAC-1', cufe = 'cufe-auth' WHERE id = $1",
            )
            .bind(factura_id)
            .execute(&mut *tx)
            .await
            .expect("a authorized");
        }
        other => panic!("estado de prueba no soportado: {other}"),
    }
    tx.commit().await.expect("commit avanzar");
}

fn codigo_error(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned())
}

fn mensaje_error(err: &sqlx::Error) -> String {
    err.as_database_error()
        .map(|e| e.message().to_string())
        .unwrap_or_default()
}

async fn assert_update_factura_falla(
    app_pool: &PgPool,
    empresa_id: Uuid,
    factura_id: Uuid,
    sql: &str,
    mensaje_esperado: &str,
) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx assert update");
    let err = sqlx::query(sql)
        .bind(factura_id)
        .execute(&mut *tx)
        .await
        .expect_err("update debe fallar");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    assert!(
        mensaje_error(&err).contains(mensaje_esperado),
        "mensaje: {}",
        mensaje_error(&err)
    );
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_facturas_aislamiento_select_y_update() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx a");
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM facturas")
        .fetch_all(&mut *tx)
        .await
        .expect("listar");
    assert_eq!(ids, vec![e.factura_a]);
    let c: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM facturas WHERE id = $1")
        .bind(e.factura_b)
        .fetch_one(&mut *tx)
        .await
        .expect("contar b");
    assert_eq!(c, 0);
    let filas = sqlx::query("UPDATE facturas SET estado = 'submitting' WHERE id = $1")
        .bind(e.factura_b)
        .execute(&mut *tx)
        .await
        .expect("update b")
        .rows_affected();
    assert_eq!(filas, 0);
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_facturas_insert_cruzado_rechazado() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx insert cruzado");
    let err = sqlx::query(
        "INSERT INTO facturas (id, empresa_id, estado, payload, subtotal, descuento, impuesto, total, created_by)
         VALUES ($1, $2, 'draft', '{}', 0, 0, 0, 0, $3)",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("insert cruzado");
    assert_eq!(codigo_error(&err).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_facturas_evento_referencia_otra_empresa_fallido() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx evento cruzado");
    let err = sqlx::query(
        "INSERT INTO facturas_eventos (id, empresa_id, factura_id, evento, detalle)
         VALUES ($1, $2, $3, 'prueba', 'detalle')",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_a)
    .bind(e.factura_b)
    .execute(&mut *tx)
    .await
    .expect_err("evento factura otra empresa");
    assert_eq!(codigo_error(&err).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_facturas_autorizada_inmutable() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let autorizada = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        autorizada,
        e.usuario_a,
        "authorized",
        None,
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx update auth");
    let err = sqlx::query("UPDATE facturas SET numero = 'X' WHERE id = $1")
        .bind(autorizada)
        .execute(&mut *tx)
        .await
        .expect_err("update auth");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    tx.rollback().await.expect("rollback");

    let err = sqlx::query("DELETE FROM facturas WHERE id = $1")
        .bind(autorizada)
        .execute(&e.admin_pool)
        .await
        .expect_err("delete auth");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
}

#[tokio::test]
async fn rls_facturas_contenido_inmutable_fuera_de_borrador() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let submitting = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        submitting,
        e.usuario_a,
        "submitting",
        Some("clave-1"),
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx submitting bloqueo");
    let err = sqlx::query("UPDATE facturas SET subtotal = 1 WHERE id = $1")
        .bind(submitting)
        .execute(&mut *tx)
        .await
        .expect_err("cambiar total");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx submitting estado");
    sqlx::query("UPDATE facturas SET estado = 'unknown' WHERE id = $1")
        .bind(submitting)
        .execute(&mut *tx)
        .await
        .expect("cambiar estado");
    tx.commit().await.expect("commit");
}

#[tokio::test]
async fn rls_facturas_clave_idempotencia_unica() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let clave_dup = "idempotencia-shared";
    let f1 = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        f1,
        e.usuario_a,
        "draft",
        Some(clave_dup),
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx dup");
    let err = sqlx::query(
        "INSERT INTO facturas (id, empresa_id, estado, payload, subtotal, descuento, impuesto, total, clave_idempotencia, created_by)
         VALUES ($1, $2, 'draft', '{}', 0, 0, 0, 0, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_a)
    .bind(clave_dup)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("clave duplicada");
    assert_eq!(codigo_error(&err).as_deref(), Some("23505"));
    tx.rollback().await.expect("rollback");

    insertar_factura(
        &e.app_pool,
        e.empresa_b,
        Uuid::new_v4(),
        e.usuario_b,
        "draft",
        Some(clave_dup),
    )
    .await;
}

#[tokio::test]
async fn rls_facturas_eventos_sin_update_ni_delete() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let evento_id = Uuid::new_v4();
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx evento");
    sqlx::query(
        "INSERT INTO facturas_eventos (id, empresa_id, factura_id, evento, detalle)
         VALUES ($1, $2, $3, 'prueba', 'detalle')",
    )
    .bind(evento_id)
    .bind(e.empresa_a)
    .bind(e.factura_a)
    .execute(&mut *tx)
    .await
    .expect("insert evento");
    tx.commit().await.expect("commit evento");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx update evento app");
    let err = sqlx::query("UPDATE facturas_eventos SET detalle = 'otro' WHERE id = $1")
        .bind(evento_id)
        .execute(&mut *tx)
        .await
        .expect_err("update evento");
    assert_eq!(codigo_error(&err).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx delete evento");
    let err = sqlx::query("DELETE FROM facturas_eventos WHERE id = $1")
        .bind(evento_id)
        .execute(&mut *tx)
        .await
        .expect_err("delete evento");
    assert_eq!(codigo_error(&err).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");
    let err = sqlx::query("UPDATE facturas_eventos SET detalle = 'otro' WHERE id = $1")
        .bind(evento_id)
        .execute(&e.admin_pool)
        .await
        .expect_err("update evento admin");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    assert!(mensaje_error(&err).contains("evento de factura no se puede modificar"));
}

#[tokio::test]
async fn rls_facturas_borrador_sin_privilegio_delete() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx delete draft");
    let err = sqlx::query("DELETE FROM facturas WHERE id = $1")
        .bind(e.factura_a)
        .execute(&mut *tx)
        .await
        .expect_err("delete draft");
    assert_eq!(codigo_error(&err).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_facturas_inmutabilidad_contenido_y_campos_en_submitting() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let submitting = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        submitting,
        e.usuario_a,
        "submitting",
        Some("clave-submit"),
    )
    .await;
    for (sql, msg) in [
        (
            "UPDATE facturas SET payload = '{\"items\":[{\"nuevo\":true}]}'::jsonb WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE facturas SET descuento = 1 WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE facturas SET impuesto = 1 WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE facturas SET total = 1 WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
    ] {
        assert_update_factura_falla(&e.app_pool, e.empresa_a, submitting, sql, msg).await;
    }
}

#[tokio::test]
async fn rls_facturas_borrador_permite_cambiar_payload() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx draft payload");
    sqlx::query("UPDATE facturas SET payload = '{\"items\":[{\"x\":1}]}'::jsonb WHERE id = $1")
        .bind(e.factura_a)
        .execute(&mut *tx)
        .await
        .expect("cambiar payload en borrador");
    tx.commit().await.expect("commit");
}

#[tokio::test]
async fn rls_facturas_campos_identidad_inmutables() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let submitting = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        submitting,
        e.usuario_a,
        "submitting",
        Some("clave-idem"),
    )
    .await;
    for (sql, msg) in [
        (
            "UPDATE facturas SET id = gen_random_uuid() WHERE id = $1",
            "campos inmutables de factura no se pueden cambiar",
        ),
        (
            "UPDATE facturas SET empresa_id = gen_random_uuid() WHERE id = $1",
            "campos inmutables de factura no se pueden cambiar",
        ),
        (
            "UPDATE facturas SET created_by = gen_random_uuid() WHERE id = $1",
            "campos inmutables de factura no se pueden cambiar",
        ),
        (
            "UPDATE facturas SET created_at = now() - interval '1 day' WHERE id = $1",
            "campos inmutables de factura no se pueden cambiar",
        ),
        (
            "UPDATE facturas SET clave_idempotencia = 'otra-clave' WHERE id = $1",
            "clave de idempotencia ya fijada no se puede cambiar",
        ),
    ] {
        assert_update_factura_falla(&e.app_pool, e.empresa_a, submitting, sql, msg).await;
    }
}

#[tokio::test]
async fn rls_facturas_maquina_estados_insert_y_transiciones() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let nueva = Uuid::new_v4();
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx insert estado");
    sqlx::query(
        "INSERT INTO facturas (id, empresa_id, estado, payload, subtotal, descuento, impuesto, total, created_by)
         VALUES ($1, $2, 'authorized', '{}', 0, 0, 0, 0, $3)",
    )
    .bind(nueva)
    .bind(e.empresa_a)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect("insert fuerza borrador");
    let estado: String = sqlx::query_scalar("SELECT estado FROM facturas WHERE id = $1")
        .bind(nueva)
        .fetch_one(&mut *tx)
        .await
        .expect("leer estado");
    assert_eq!(estado, "draft");
    tx.rollback().await.expect("rollback");

    assert_update_factura_falla(
        &e.app_pool,
        e.empresa_a,
        e.factura_a,
        "UPDATE facturas SET estado = 'authorized' WHERE id = $1",
        "transicion de estado de factura no permitida",
    )
    .await;
}

async fn ejecutar_como(app_pool: &PgPool, empresa_id: Uuid, factura_id: Uuid, sql: &str) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx ejecutar");
    sqlx::query(sql)
        .bind(factura_id)
        .execute(&mut *tx)
        .await
        .expect("sentencia permitida");
    tx.commit().await.expect("commit ejecutar");
}

#[tokio::test]
async fn una_liberada_no_cambia_contenido_ni_se_desbloquea_sin_respuesta_definitiva() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let id = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        id,
        e.usuario_a,
        "submitting",
        Some("clave-liberada"),
    )
    .await;
    ejecutar_como(
        &e.app_pool,
        e.empresa_a,
        id,
        "UPDATE facturas SET estado = 'draft', contenido_bloqueado = TRUE WHERE id = $1",
    )
    .await;
    for (sql, mensaje) in [
        (
            "UPDATE facturas SET total = 1 WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE facturas SET contenido_bloqueado = FALSE WHERE id = $1",
            "el contenido bloqueado solo se libera con una respuesta definitiva",
        ),
        (
            "UPDATE facturas SET estado = 'validation_error' WHERE id = $1",
            "transicion de estado de factura no permitida",
        ),
    ] {
        assert_update_factura_falla(&e.app_pool, e.empresa_a, id, sql, mensaje).await;
    }
    assert_update_factura_falla(
        &e.app_pool,
        e.empresa_a,
        e.factura_a,
        "UPDATE facturas SET contenido_bloqueado = TRUE WHERE id = $1",
        "el contenido solo se bloquea al liberar un envio sin confirmar",
    )
    .await;
}

#[tokio::test]
async fn una_rechazada_se_edita_y_solo_sale_por_un_nuevo_envio() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let id = Uuid::new_v4();
    insertar_factura(
        &e.app_pool,
        e.empresa_a,
        id,
        e.usuario_a,
        "submitting",
        Some("clave-rechazo"),
    )
    .await;
    ejecutar_como(
        &e.app_pool,
        e.empresa_a,
        id,
        "UPDATE facturas SET estado = 'rejected' WHERE id = $1",
    )
    .await;
    for (sql, mensaje) in [
        (
            "UPDATE facturas SET estado = 'authorized', numero = 'F9', cufe = 'c9' WHERE id = $1",
            "transicion de estado de factura no permitida",
        ),
        (
            "UPDATE facturas SET clave_idempotencia = 'otra' WHERE id = $1",
            "clave de idempotencia ya fijada no se puede cambiar",
        ),
        (
            "UPDATE facturas SET mensaje_proveedor = 'x' WHERE id = $1",
            "datos de proveedor no editables en este estado",
        ),
    ] {
        assert_update_factura_falla(&e.app_pool, e.empresa_a, id, sql, mensaje).await;
    }
    ejecutar_como(
        &e.app_pool,
        e.empresa_a,
        id,
        "UPDATE facturas SET total = 5 WHERE id = $1",
    )
    .await;
    ejecutar_como(
        &e.app_pool,
        e.empresa_a,
        id,
        "UPDATE facturas SET estado = 'submitting', clave_idempotencia = 'nueva' WHERE id = $1",
    )
    .await;
}

#[tokio::test]
async fn los_intentos_son_de_solo_insercion_y_por_empresa() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let insertar = "INSERT INTO facturas_intentos (empresa_id, factura_id, clave_idempotencia,
            metodo, estado_previo, payload, subtotal, descuento, impuesto, total, created_by)
         VALUES ($1, $2, $3, 'post', 'draft', '{}', 0, 0, 0, 0, $4)";
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx intento");
    sqlx::query(insertar)
        .bind(e.empresa_a)
        .bind(e.factura_a)
        .bind("intento-a")
        .bind(e.usuario_a)
        .execute(&mut *tx)
        .await
        .expect("intento propio");
    tx.commit().await.expect("commit intento");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx ajena");
    let visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM facturas_intentos")
        .fetch_one(&mut *tx)
        .await
        .expect("conteo");
    assert_eq!(visibles, 0);
    let err = sqlx::query(insertar)
        .bind(e.empresa_a)
        .bind(e.factura_a)
        .bind("intento-ajeno")
        .bind(e.usuario_b)
        .execute(&mut *tx)
        .await
        .expect_err("insert cruzado");
    assert_eq!(codigo_error(&err).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");

    for sql in [
        "UPDATE facturas_intentos SET total = 1 WHERE factura_id = $1",
        "DELETE FROM facturas_intentos WHERE factura_id = $1",
    ] {
        let err = sqlx::query(sql)
            .bind(e.factura_a)
            .execute(&e.admin_pool)
            .await
            .expect_err("intento inmutable");
        assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    }
}
