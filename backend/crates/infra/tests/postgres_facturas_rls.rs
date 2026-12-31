mod common;

use std::sync::Arc;

use coral_domain::facturas::{
    Borrador, ClienteBorrador, EstadoFactura, FormaPago, ItemBorrador, IvaSolicitado, MetodoPago,
    TarifaIva, TipoOrganizacion, Totales,
};
use coral_domain::{Ambiente, ContextoTenant};
use coral_infra::db::{crear_pool, iniciar_tx_tenant};
use coral_infra::facturas::{
    ActualizacionEmision, NuevaNotaCredito, NuevaNotaDebito, RepositorioNotasCredito,
    RepositorioNotasCreditoPostgres, RepositorioNotasDebito, RepositorioNotasDebitoPostgres,
    ResultadoActualizacionNotaCredito, ResultadoActualizacionNotaDebito, ResultadoCrearNotaCredito,
    ResultadoCrearNotaDebito, ResultadoEdicionNotaDebito, ResultadoReservaNotaCredito,
    ResultadoReservaNotaDebito,
};
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::Barrier;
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

fn borrador_nota_credito_prueba(precio_unitario: &str) -> Borrador {
    Borrador {
        issue_date: "2026-10-27".to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "NIT".to_owned(),
            document_number: "900123456".to_owned(),
            name: "Cliente Prueba".to_owned(),
            email: "cliente@ejemplo.com".to_owned(),
            address: "Calle 1 # 2-3".to_owned(),
            city: "Bogota".to_owned(),
            phone: "3001234567".to_owned(),
            dv: "7".to_owned(),
            type_organization: TipoOrganizacion::Company,
        },
        items: vec![ItemBorrador {
            description: "Servicio de prueba".to_owned(),
            quantity: "1".to_owned(),
            unit_price: precio_unitario.to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: IvaSolicitado::Permitido(TarifaIva::Cero),
        }],
        notes: String::new(),
    }
}

fn totales_sin_impuesto(total: Decimal) -> Totales {
    Totales {
        subtotal: total,
        descuento: Decimal::ZERO,
        impuesto: Decimal::ZERO,
        total,
    }
}

async fn insertar_factura_autorizada_con_total(
    app_pool: &PgPool,
    empresa_id: Uuid,
    factura_id: Uuid,
    usuario_id: Uuid,
    total: Decimal,
    numero: &str,
    cufe: &str,
) {
    let payload = serde_json::to_value(borrador_nota_credito_prueba(&total.to_string()))
        .expect("serializar payload");
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx factura autorizada");
    sqlx::query(
        "INSERT INTO facturas (id, empresa_id, payload, subtotal, descuento, impuesto, total, created_by)
         VALUES ($1, $2, $3, $4, 0, 0, $4, $5)",
    )
    .bind(factura_id)
    .bind(empresa_id)
    .bind(payload)
    .bind(total)
    .bind(usuario_id)
    .execute(&mut *tx)
    .await
    .expect("insert factura");
    sqlx::query("UPDATE facturas SET estado = 'submitting', clave_idempotencia = $2 WHERE id = $1")
        .bind(factura_id)
        .bind(format!("clave-{factura_id}"))
        .execute(&mut *tx)
        .await
        .expect("a submitting");
    sqlx::query("UPDATE facturas SET estado = 'authorized', numero = $2, cufe = $3 WHERE id = $1")
        .bind(factura_id)
        .bind(numero)
        .bind(cufe)
        .execute(&mut *tx)
        .await
        .expect("a authorized");
    tx.commit().await.expect("commit factura autorizada");
}

async fn insertar_nota_credito_directa(
    app_pool: &PgPool,
    empresa_id: Uuid,
    factura_id: Uuid,
    nota_id: Uuid,
    usuario_id: Uuid,
    total: Decimal,
) {
    let borrador = serde_json::to_value(borrador_nota_credito_prueba(&total.to_string()))
        .expect("serializar borrador");
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx nota credito");
    sqlx::query(
        "INSERT INTO notas_credito (
            id, empresa_id, factura_id, estado, motivo_correccion_id, observaciones,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, $3, 'draft', '2', NULL, $4, $5, 0, 0, $5, $6)",
    )
    .bind(nota_id)
    .bind(empresa_id)
    .bind(factura_id)
    .bind(borrador)
    .bind(total)
    .bind(usuario_id)
    .execute(&mut *tx)
    .await
    .expect("insert nota credito");
    tx.commit().await.expect("commit nota credito");
}

async fn assert_update_nota_credito_falla(
    app_pool: &PgPool,
    empresa_id: Uuid,
    nota_id: Uuid,
    sql: &str,
    mensaje_esperado: &str,
) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx assert update nota");
    let err = sqlx::query(sql)
        .bind(nota_id)
        .execute(&mut *tx)
        .await
        .expect_err("update nota debe fallar");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    assert!(
        mensaje_error(&err).contains(mensaje_esperado),
        "mensaje: {}",
        mensaje_error(&err)
    );
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_notas_credito_aislamiento_y_fk_cruzada() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_auth_a = Uuid::new_v4();
    let factura_auth_b = Uuid::new_v4();
    let total_cien = Decimal::new(10000, 2);
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_auth_a,
        e.usuario_a,
        total_cien,
        "FAC-A-1",
        "cufe-a-1",
    )
    .await;
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_b,
        factura_auth_b,
        e.usuario_b,
        total_cien,
        "FAC-B-1",
        "cufe-b-1",
    )
    .await;
    let nota_a = Uuid::new_v4();
    let nota_b = Uuid::new_v4();
    insertar_nota_credito_directa(
        &e.app_pool,
        e.empresa_a,
        factura_auth_a,
        nota_a,
        e.usuario_a,
        Decimal::new(5000, 2),
    )
    .await;
    insertar_nota_credito_directa(
        &e.app_pool,
        e.empresa_b,
        factura_auth_b,
        nota_b,
        e.usuario_b,
        Decimal::new(5000, 2),
    )
    .await;

    let mut tx_a = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx a intento y evento");
    sqlx::query(
        "INSERT INTO notas_credito_intentos (
            empresa_id, nota_credito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'nc-clave-a', 'post', 'draft', '{}', 50, 0, 0, 50, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .bind(e.usuario_a)
    .execute(&mut *tx_a)
    .await
    .expect("insert intento a");
    sqlx::query(
        "INSERT INTO notas_credito_eventos (empresa_id, nota_credito_id, evento, detalle)
         VALUES ($1, $2, 'prueba', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .execute(&mut *tx_a)
    .await
    .expect("insert evento a");
    tx_a.commit().await.expect("commit intento y evento a");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx aislamiento a");
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM notas_credito")
        .fetch_all(&mut *tx)
        .await
        .expect("listar notas a");
    assert_eq!(ids, vec![nota_a]);
    let filas_b = sqlx::query("UPDATE notas_credito SET estado = 'submitting' WHERE id = $1")
        .bind(nota_b)
        .execute(&mut *tx)
        .await
        .expect("update nota b")
        .rows_affected();
    assert_eq!(filas_b, 0);
    let err_insert_cruzado = sqlx::query(
        "INSERT INTO notas_credito (
            id, empresa_id, factura_id, estado, motivo_correccion_id,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, $3, 'draft', '2', '{}', 10, 0, 0, 10, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_b)
    .bind(factura_auth_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("insert cruzado nota credito");
    assert_eq!(codigo_error(&err_insert_cruzado).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx fk cruzada nota");
    let err_fk_factura = sqlx::query(
        "INSERT INTO notas_credito (
            id, empresa_id, factura_id, estado, motivo_correccion_id,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, $3, 'draft', '2', '{}', 10, 0, 0, 10, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_a)
    .bind(factura_auth_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("fk factura otra empresa");
    assert_eq!(codigo_error(&err_fk_factura).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx fk cruzada evento");
    let err_fk_evento = sqlx::query(
        "INSERT INTO notas_credito_eventos (empresa_id, nota_credito_id, evento, detalle)
         VALUES ($1, $2, 'prueba', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_b)
    .execute(&mut *tx)
    .await
    .expect_err("fk evento otra empresa");
    assert_eq!(codigo_error(&err_fk_evento).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx fk cruzada intento");
    let err_fk_intento = sqlx::query(
        "INSERT INTO notas_credito_intentos (
            empresa_id, nota_credito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'clave-cruzada', 'post', 'draft', '{}', 10, 0, 0, 10, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("fk intento otra empresa");
    assert_eq!(codigo_error(&err_fk_intento).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");

    let mut tx_b = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx aislamiento b");
    let intentos_b: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notas_credito_intentos")
        .fetch_one(&mut *tx_b)
        .await
        .expect("contar intentos b");
    assert_eq!(intentos_b, 0);
    let eventos_b: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notas_credito_eventos")
        .fetch_one(&mut *tx_b)
        .await
        .expect("contar eventos b");
    assert_eq!(eventos_b, 0);
    let err_intento_b = sqlx::query(
        "INSERT INTO notas_credito_intentos (
            empresa_id, nota_credito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'clave-ajena', 'post', 'draft', '{}', 10, 0, 0, 10, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .bind(e.usuario_b)
    .execute(&mut *tx_b)
    .await
    .expect_err("insert intento ajeno");
    assert_eq!(codigo_error(&err_intento_b).as_deref(), Some("42501"));
    tx_b.rollback().await.expect("rollback");

    let mut tx_b = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx evento ajeno b");
    let err_evento_b = sqlx::query(
        "INSERT INTO notas_credito_eventos (empresa_id, nota_credito_id, evento, detalle)
         VALUES ($1, $2, 'prueba', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .execute(&mut *tx_b)
    .await
    .expect_err("insert evento ajeno");
    assert_eq!(codigo_error(&err_evento_b).as_deref(), Some("42501"));
    tx_b.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_notas_credito_inmutabilidad_autorizada_bloqueada_intentos_y_eventos() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_auth = Uuid::new_v4();
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_auth,
        e.usuario_a,
        Decimal::new(10000, 2),
        "FAC-INM-1",
        "cufe-inm-1",
    )
    .await;

    let nota_auth = Uuid::new_v4();
    insertar_nota_credito_directa(
        &e.app_pool,
        e.empresa_a,
        factura_auth,
        nota_auth,
        e.usuario_a,
        Decimal::new(3000, 2),
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx autorizar nota");
    sqlx::query(
        "UPDATE notas_credito SET estado = 'submitting', clave_idempotencia = 'clave-nc-auth' WHERE id = $1",
    )
    .bind(nota_auth)
    .execute(&mut *tx)
    .await
    .expect("nota a submitting");
    sqlx::query(
        "UPDATE notas_credito
         SET estado = 'authorized', numero_proveedor = 'NC-1', referencia_proveedor = 'cude-1'
         WHERE id = $1",
    )
    .bind(nota_auth)
    .execute(&mut *tx)
    .await
    .expect("nota a authorized");
    tx.commit().await.expect("commit nota autorizada");

    assert_update_nota_credito_falla(
        &e.app_pool,
        e.empresa_a,
        nota_auth,
        "UPDATE notas_credito SET numero_proveedor = 'NC-OTRO' WHERE id = $1",
        "nota credito autorizada no se puede modificar",
    )
    .await;
    let err_del_auth = sqlx::query("DELETE FROM notas_credito WHERE id = $1")
        .bind(nota_auth)
        .execute(&e.admin_pool)
        .await
        .expect_err("delete nota autorizada");
    assert_eq!(codigo_error(&err_del_auth).as_deref(), Some("23514"));
    assert!(mensaje_error(&err_del_auth).contains("nota credito autorizada no se puede eliminar"));

    let nota_bloqueada = Uuid::new_v4();
    insertar_nota_credito_directa(
        &e.app_pool,
        e.empresa_a,
        factura_auth,
        nota_bloqueada,
        e.usuario_a,
        Decimal::new(2000, 2),
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx bloquear nota");
    sqlx::query(
        "UPDATE notas_credito SET estado = 'submitting', clave_idempotencia = 'clave-nc-bloq' WHERE id = $1",
    )
    .bind(nota_bloqueada)
    .execute(&mut *tx)
    .await
    .expect("nota bloq a submitting");
    sqlx::query(
        "UPDATE notas_credito SET estado = 'draft', contenido_bloqueado = TRUE WHERE id = $1",
    )
    .bind(nota_bloqueada)
    .execute(&mut *tx)
    .await
    .expect("nota bloq a draft bloqueado");
    tx.commit().await.expect("commit nota bloqueada");

    for (sql, msg) in [
        (
            "UPDATE notas_credito SET total = 25 WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_credito SET borrador = '{\"nuevo\":true}'::jsonb WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_credito SET motivo_correccion_id = '3' WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_credito SET observaciones = 'cambio' WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_credito SET contenido_bloqueado = FALSE WHERE id = $1",
            "el contenido bloqueado solo se libera con una respuesta definitiva",
        ),
    ] {
        assert_update_nota_credito_falla(&e.app_pool, e.empresa_a, nota_bloqueada, sql, msg).await;
    }

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx insert intento y evento inmutables");
    sqlx::query(
        "INSERT INTO notas_credito_intentos (
            empresa_id, nota_credito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'clave-inm-intento', 'post', 'draft', '{}', 20, 0, 0, 20, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_bloqueada)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect("insert intento");
    sqlx::query(
        "INSERT INTO notas_credito_eventos (empresa_id, nota_credito_id, evento, detalle)
         VALUES ($1, $2, 'evento_inmutable', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_bloqueada)
    .execute(&mut *tx)
    .await
    .expect("insert evento");
    tx.commit().await.expect("commit intento y evento");

    for sql in [
        "UPDATE notas_credito_intentos SET total = 99 WHERE nota_credito_id = $1",
        "DELETE FROM notas_credito_intentos WHERE nota_credito_id = $1",
        "UPDATE notas_credito_eventos SET detalle = 'otro' WHERE nota_credito_id = $1",
        "DELETE FROM notas_credito_eventos WHERE nota_credito_id = $1",
    ] {
        let mut tx_app = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
            .await
            .expect("tx app inmutable");
        let err_app = sqlx::query(sql)
            .bind(nota_bloqueada)
            .execute(&mut *tx_app)
            .await
            .expect_err("app no puede modificar ni borrar");
        assert_eq!(codigo_error(&err_app).as_deref(), Some("42501"));
        tx_app.rollback().await.expect("rollback");

        let err_admin = sqlx::query(sql)
            .bind(nota_bloqueada)
            .execute(&e.admin_pool)
            .await
            .expect_err("trigger impide modificar o borrar");
        assert_eq!(codigo_error(&err_admin).as_deref(), Some("23514"));
    }
}

#[tokio::test]
async fn concurrencia_notas_credito_no_permite_sobreacreditar_factura() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_id = Uuid::new_v4();
    let total_factura = Decimal::new(10000, 2);
    let total_nota = Decimal::new(7000, 2);
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_id,
        e.usuario_a,
        total_factura,
        "FAC-CONC-1",
        "cufe-conc-1",
    )
    .await;

    let repo = RepositorioNotasCreditoPostgres::nuevo(e.app_pool.clone());
    let nueva = NuevaNotaCredito {
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Devolucion parcial".to_owned()),
        borrador: borrador_nota_credito_prueba("70.00"),
        totales: totales_sin_impuesto(total_nota),
    };

    let nota_1 = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva)
        .await
        .expect("crear borrador 1")
    {
        ResultadoCrearNotaCredito::Creada(n) => *n,
        otro => panic!("esperaba Creada para nota 1, recibio: {otro:?}"),
    };
    let nota_2 = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva)
        .await
        .expect("crear borrador 2")
    {
        ResultadoCrearNotaCredito::Creada(n) => *n,
        otro => panic!("esperaba Creada para nota 2, recibio: {otro:?}"),
    };

    let resumen_inicial = repo
        .listar_por_factura(e.empresa_a, e.usuario_a, factura_id)
        .await
        .expect("listar inicial")
        .expect("factura existe");
    assert_eq!(resumen_inicial.invoice_total, total_factura);
    assert_eq!(resumen_inicial.credited_total, Decimal::ZERO);
    assert_eq!(resumen_inicial.available_balance, total_factura);
    assert_eq!(resumen_inicial.items.len(), 2);

    let barrera = Arc::new(Barrier::new(2));
    let repo_1 = repo.clone();
    let repo_2 = repo.clone();
    let b1 = Arc::clone(&barrera);
    let b2 = Arc::clone(&barrera);
    let empresa_id = e.empresa_a;
    let usuario_id = e.usuario_a;

    let (res_1, res_2) = tokio::join!(
        async move {
            b1.wait().await;
            repo_1
                .reservar_emision(
                    empresa_id,
                    usuario_id,
                    nota_1.id,
                    "clave-conc-1",
                    nota_1.updated_at,
                )
                .await
                .expect("reservar 1")
        },
        async move {
            b2.wait().await;
            repo_2
                .reservar_emision(
                    empresa_id,
                    usuario_id,
                    nota_2.id,
                    "clave-conc-2",
                    nota_2.updated_at,
                )
                .await
                .expect("reservar 2")
        }
    );

    let resultados = [res_1, res_2];
    let reservadas = resultados
        .iter()
        .filter(|r| matches!(r, ResultadoReservaNotaCredito::Reservada { .. }))
        .count();
    let excedidas = resultados
        .iter()
        .filter(|r| {
            matches!(
                r,
                ResultadoReservaNotaCredito::ExcedeSaldoDisponible {
                    total_factura: tf,
                    total_acreditado: ta,
                    saldo_disponible: sd,
                } if *tf == total_factura
                    && *ta == total_nota
                    && *sd == Decimal::new(3000, 2)
            )
        })
        .count();
    assert_eq!(reservadas, 1, "resultados: {resultados:?}");
    assert_eq!(excedidas, 1, "resultados: {resultados:?}");

    let resumen_final = repo
        .listar_por_factura(e.empresa_a, e.usuario_a, factura_id)
        .await
        .expect("listar final")
        .expect("factura existe");
    assert_eq!(resumen_final.credited_total, total_nota);
    assert_eq!(resumen_final.available_balance, Decimal::new(3000, 2));
}

#[tokio::test]
async fn liberacion_nota_credito_incierta_conserva_saldo_comprometido() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_id = Uuid::new_v4();
    let total_factura = Decimal::new(10000, 2);
    let total_a = Decimal::new(7000, 2);
    let total_b_exceso = Decimal::new(10000, 2);
    let total_b_disponible = Decimal::new(3000, 2);
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_id,
        e.usuario_a,
        total_factura,
        "FAC-LIB-1",
        "cufe-lib-1",
    )
    .await;

    let repo = RepositorioNotasCreditoPostgres::nuevo(e.app_pool.clone());
    let nueva_a = NuevaNotaCredito {
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Devolucion parcial A".to_owned()),
        borrador: borrador_nota_credito_prueba("70.00"),
        totales: totales_sin_impuesto(total_a),
    };
    let nueva_b_exceso = NuevaNotaCredito {
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Devolucion total B".to_owned()),
        borrador: borrador_nota_credito_prueba("100.00"),
        totales: totales_sin_impuesto(total_b_exceso),
    };
    let nueva_b_disponible = NuevaNotaCredito {
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Devolucion saldo restante B".to_owned()),
        borrador: borrador_nota_credito_prueba("30.00"),
        totales: totales_sin_impuesto(total_b_disponible),
    };

    let nota_a = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva_a)
        .await
        .expect("crear borrador A")
    {
        ResultadoCrearNotaCredito::Creada(n) => *n,
        otro => panic!("esperaba Creada para A, recibio: {otro:?}"),
    };
    let nota_b_previa = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva_b_exceso)
        .await
        .expect("crear borrador B previo")
    {
        ResultadoCrearNotaCredito::Creada(n) => *n,
        otro => panic!("esperaba Creada para B previa, recibio: {otro:?}"),
    };

    let nota_a_sub = match repo
        .reservar_emision(
            e.empresa_a,
            e.usuario_a,
            nota_a.id,
            "clave-lib-a",
            nota_a.updated_at,
        )
        .await
        .expect("reservar A")
    {
        ResultadoReservaNotaCredito::Reservada { nota, .. } => *nota,
        otro => panic!("esperaba Reservada para A, recibio: {otro:?}"),
    };
    assert_eq!(nota_a_sub.estado, EstadoFactura::Submitting);

    let mut a_unknown = ActualizacionEmision::nueva(
        EstadoFactura::Unknown,
        "emision_desconocida",
        "timeout del proveedor",
    );
    a_unknown.clave_intento = Some("clave-lib-a".to_owned());
    let nota_a_unknown = match repo
        .registrar_resultado_emision(e.empresa_a, e.usuario_a, nota_a.id, &a_unknown)
        .await
        .expect("marcar A como unknown")
    {
        ResultadoActualizacionNotaCredito::Actualizada(n) => *n,
        otro => panic!("esperaba Actualizada para A unknown, recibio: {otro:?}"),
    };
    assert_eq!(nota_a_unknown.estado, EstadoFactura::Unknown);

    let nota_a_liberada = match repo
        .liberar_por_administrador(
            e.empresa_a,
            e.usuario_a,
            nota_a.id,
            Some("clave-lib-a"),
            "liberacion para reintento o conciliacion",
        )
        .await
        .expect("liberar A")
    {
        ResultadoActualizacionNotaCredito::Actualizada(n) => *n,
        otro => panic!("esperaba Actualizada al liberar A, recibio: {otro:?}"),
    };
    assert_eq!(nota_a_liberada.estado, EstadoFactura::Draft);
    assert!(nota_a_liberada.contenido_bloqueado);

    let resumen_tras_liberacion = repo
        .listar_por_factura(e.empresa_a, e.usuario_a, factura_id)
        .await
        .expect("listar tras liberacion")
        .expect("factura existe");
    assert_eq!(resumen_tras_liberacion.credited_total, total_a);
    assert_eq!(
        resumen_tras_liberacion.available_balance,
        total_b_disponible
    );

    let intento_crear_b_100 = repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva_b_exceso)
        .await
        .expect("crear borrador B de 100");
    assert_eq!(
        intento_crear_b_100,
        ResultadoCrearNotaCredito::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado: total_a,
            saldo_disponible: total_b_disponible,
        }
    );

    let intento_reservar_b_100 = repo
        .reservar_emision(
            e.empresa_a,
            e.usuario_a,
            nota_b_previa.id,
            "clave-lib-b-100",
            nota_b_previa.updated_at,
        )
        .await
        .expect("reservar B previa de 100");
    assert_eq!(
        intento_reservar_b_100,
        ResultadoReservaNotaCredito::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado: total_a,
            saldo_disponible: total_b_disponible,
        }
    );

    let nota_b_30 = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva_b_disponible)
        .await
        .expect("crear borrador B de 30")
    {
        ResultadoCrearNotaCredito::Creada(n) => *n,
        otro => panic!("esperaba Creada para B de 30, recibio: {otro:?}"),
    };
    let nota_b_30_sub = match repo
        .reservar_emision(
            e.empresa_a,
            e.usuario_a,
            nota_b_30.id,
            "clave-lib-b-30",
            nota_b_30.updated_at,
        )
        .await
        .expect("reservar B de 30")
    {
        ResultadoReservaNotaCredito::Reservada { nota, .. } => *nota,
        otro => panic!("esperaba Reservada para B de 30, recibio: {otro:?}"),
    };
    assert_eq!(nota_b_30_sub.estado, EstadoFactura::Submitting);

    let mut b_auth = ActualizacionEmision::nueva(
        EstadoFactura::Authorized,
        "emision_autorizada",
        "autorizada por proveedor",
    );
    b_auth.numero = Some("NC-LIB-B".to_owned());
    b_auth.clave_documento_dian = Some("CUDE-LIB-B".to_owned());
    b_auth.clave_intento = Some("clave-lib-b-30".to_owned());
    let nota_b_30_auth = match repo
        .registrar_resultado_emision(e.empresa_a, e.usuario_a, nota_b_30.id, &b_auth)
        .await
        .expect("autorizar B de 30")
    {
        ResultadoActualizacionNotaCredito::Actualizada(n) => *n,
        otro => panic!("esperaba Actualizada para B de 30, recibio: {otro:?}"),
    };
    assert_eq!(nota_b_30_auth.estado, EstadoFactura::Authorized);

    let mut a_auth = ActualizacionEmision::nueva(
        EstadoFactura::Authorized,
        "conciliacion_autorizada",
        "confirmada por proveedor tras liberacion",
    );
    a_auth.numero = Some("NC-LIB-A".to_owned());
    a_auth.clave_documento_dian = Some("CUDE-LIB-A".to_owned());
    a_auth.clave_intento = Some("clave-lib-a".to_owned());
    let nota_a_auth = match repo
        .registrar_resultado_emision(e.empresa_a, e.usuario_a, nota_a.id, &a_auth)
        .await
        .expect("autorizar A tras conciliacion")
    {
        ResultadoActualizacionNotaCredito::Actualizada(n) => *n,
        otro => panic!("esperaba Actualizada para A tras conciliacion, recibio: {otro:?}"),
    };
    assert_eq!(nota_a_auth.estado, EstadoFactura::Authorized);

    let resumen_final = repo
        .listar_por_factura(e.empresa_a, e.usuario_a, factura_id)
        .await
        .expect("listar final tras conciliacion")
        .expect("factura existe");
    assert_eq!(resumen_final.credited_total, total_factura);
    assert_eq!(resumen_final.available_balance, Decimal::ZERO);
    assert!(resumen_final.credited_total <= resumen_final.invoice_total);
}

async fn insertar_nota_debito_directa(
    app_pool: &PgPool,
    empresa_id: Uuid,
    factura_id: Uuid,
    nota_id: Uuid,
    usuario_id: Uuid,
    total: Decimal,
) {
    let borrador = serde_json::to_value(borrador_nota_credito_prueba(&total.to_string()))
        .expect("serializar borrador");
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx nota debito");
    sqlx::query(
        "INSERT INTO notas_debito (
            id, empresa_id, factura_id, estado, motivo_correccion_id, observaciones,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, $3, 'draft', '1', NULL, $4, $5, 0, 0, $5, $6)",
    )
    .bind(nota_id)
    .bind(empresa_id)
    .bind(factura_id)
    .bind(borrador)
    .bind(total)
    .bind(usuario_id)
    .execute(&mut *tx)
    .await
    .expect("insert nota debito");
    tx.commit().await.expect("commit nota debito");
}

async fn assert_update_nota_debito_falla(
    app_pool: &PgPool,
    empresa_id: Uuid,
    nota_id: Uuid,
    sql: &str,
    mensaje_esperado: &str,
) {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx assert update nota debito");
    let err = sqlx::query(sql)
        .bind(nota_id)
        .execute(&mut *tx)
        .await
        .expect_err("update nota debito debe fallar");
    assert_eq!(codigo_error(&err).as_deref(), Some("23514"));
    assert!(
        mensaje_error(&err).contains(mensaje_esperado),
        "mensaje: {}",
        mensaje_error(&err)
    );
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_notas_debito_aislamiento_y_fk_cruzada() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_auth_a = Uuid::new_v4();
    let factura_auth_b = Uuid::new_v4();
    let total_cien = Decimal::new(10000, 2);
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_auth_a,
        e.usuario_a,
        total_cien,
        "FAC-ND-A-1",
        "cufe-nd-a-1",
    )
    .await;
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_b,
        factura_auth_b,
        e.usuario_b,
        total_cien,
        "FAC-ND-B-1",
        "cufe-nd-b-1",
    )
    .await;
    let nota_a = Uuid::new_v4();
    let nota_b = Uuid::new_v4();
    insertar_nota_debito_directa(
        &e.app_pool,
        e.empresa_a,
        factura_auth_a,
        nota_a,
        e.usuario_a,
        Decimal::new(5000, 2),
    )
    .await;
    insertar_nota_debito_directa(
        &e.app_pool,
        e.empresa_b,
        factura_auth_b,
        nota_b,
        e.usuario_b,
        Decimal::new(5000, 2),
    )
    .await;

    let mut tx_a = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx a intento y evento nd");
    sqlx::query(
        "INSERT INTO notas_debito_intentos (
            empresa_id, nota_debito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'nd-clave-a', 'post', 'draft', '{}', 50, 0, 0, 50, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .bind(e.usuario_a)
    .execute(&mut *tx_a)
    .await
    .expect("insert intento nd a");
    sqlx::query(
        "INSERT INTO notas_debito_eventos (empresa_id, nota_debito_id, evento, detalle)
         VALUES ($1, $2, 'prueba', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .execute(&mut *tx_a)
    .await
    .expect("insert evento nd a");
    tx_a.commit().await.expect("commit intento y evento nd a");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx aislamiento nd a");
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM notas_debito")
        .fetch_all(&mut *tx)
        .await
        .expect("listar notas debito a");
    assert_eq!(ids, vec![nota_a]);
    let filas_b = sqlx::query("UPDATE notas_debito SET estado = 'submitting' WHERE id = $1")
        .bind(nota_b)
        .execute(&mut *tx)
        .await
        .expect("update nota debito b")
        .rows_affected();
    assert_eq!(filas_b, 0);
    let err_insert_cruzado = sqlx::query(
        "INSERT INTO notas_debito (
            id, empresa_id, factura_id, estado, motivo_correccion_id,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, $3, 'draft', '1', '{}', 10, 0, 0, 10, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_b)
    .bind(factura_auth_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("insert cruzado nota debito");
    assert_eq!(codigo_error(&err_insert_cruzado).as_deref(), Some("42501"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx fk cruzada nota debito");
    let err_fk_factura = sqlx::query(
        "INSERT INTO notas_debito (
            id, empresa_id, factura_id, estado, motivo_correccion_id,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, $3, 'draft', '1', '{}', 10, 0, 0, 10, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(e.empresa_a)
    .bind(factura_auth_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("fk factura otra empresa nd");
    assert_eq!(codigo_error(&err_fk_factura).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx fk cruzada evento nd");
    let err_fk_evento = sqlx::query(
        "INSERT INTO notas_debito_eventos (empresa_id, nota_debito_id, evento, detalle)
         VALUES ($1, $2, 'prueba', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_b)
    .execute(&mut *tx)
    .await
    .expect_err("fk evento nd otra empresa");
    assert_eq!(codigo_error(&err_fk_evento).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx fk cruzada intento nd");
    let err_fk_intento = sqlx::query(
        "INSERT INTO notas_debito_intentos (
            empresa_id, nota_debito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'clave-nd-cruzada', 'post', 'draft', '{}', 10, 0, 0, 10, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_b)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("fk intento nd otra empresa");
    assert_eq!(codigo_error(&err_fk_intento).as_deref(), Some("23503"));
    tx.rollback().await.expect("rollback");

    let mut tx_b = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx aislamiento nd b");
    let intentos_b: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notas_debito_intentos")
        .fetch_one(&mut *tx_b)
        .await
        .expect("contar intentos nd b");
    assert_eq!(intentos_b, 0);
    let eventos_b: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notas_debito_eventos")
        .fetch_one(&mut *tx_b)
        .await
        .expect("contar eventos nd b");
    assert_eq!(eventos_b, 0);
    let err_intento_b = sqlx::query(
        "INSERT INTO notas_debito_intentos (
            empresa_id, nota_debito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'clave-nd-ajena', 'post', 'draft', '{}', 10, 0, 0, 10, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .bind(e.usuario_b)
    .execute(&mut *tx_b)
    .await
    .expect_err("insert intento nd ajeno");
    assert_eq!(codigo_error(&err_intento_b).as_deref(), Some("42501"));
    tx_b.rollback().await.expect("rollback");

    let mut tx_b = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx evento nd ajeno b");
    let err_evento_b = sqlx::query(
        "INSERT INTO notas_debito_eventos (empresa_id, nota_debito_id, evento, detalle)
         VALUES ($1, $2, 'prueba', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_a)
    .execute(&mut *tx_b)
    .await
    .expect_err("insert evento nd ajeno");
    assert_eq!(codigo_error(&err_evento_b).as_deref(), Some("42501"));
    tx_b.rollback().await.expect("rollback");
}

#[tokio::test]
async fn rls_notas_debito_inmutabilidad_autorizada_bloqueada_intentos_y_eventos() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_auth = Uuid::new_v4();
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_auth,
        e.usuario_a,
        Decimal::new(10000, 2),
        "FAC-ND-INM-1",
        "cufe-nd-inm-1",
    )
    .await;

    let nota_auth = Uuid::new_v4();
    insertar_nota_debito_directa(
        &e.app_pool,
        e.empresa_a,
        factura_auth,
        nota_auth,
        e.usuario_a,
        Decimal::new(3000, 2),
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx autorizar nota debito");
    sqlx::query(
        "UPDATE notas_debito SET estado = 'submitting', clave_idempotencia = 'clave-nd-auth' WHERE id = $1",
    )
    .bind(nota_auth)
    .execute(&mut *tx)
    .await
    .expect("nota debito a submitting");
    sqlx::query(
        "UPDATE notas_debito
         SET estado = 'authorized', numero_proveedor = 'ND-1', referencia_proveedor = 'cude-nd-1'
         WHERE id = $1",
    )
    .bind(nota_auth)
    .execute(&mut *tx)
    .await
    .expect("nota debito a authorized");
    tx.commit().await.expect("commit nota debito autorizada");

    assert_update_nota_debito_falla(
        &e.app_pool,
        e.empresa_a,
        nota_auth,
        "UPDATE notas_debito SET numero_proveedor = 'ND-OTRO' WHERE id = $1",
        "nota debito autorizada no se puede modificar",
    )
    .await;
    let err_del_auth = sqlx::query("DELETE FROM notas_debito WHERE id = $1")
        .bind(nota_auth)
        .execute(&e.admin_pool)
        .await
        .expect_err("delete nota debito autorizada");
    assert_eq!(codigo_error(&err_del_auth).as_deref(), Some("23514"));
    assert!(mensaje_error(&err_del_auth).contains("nota debito autorizada no se puede eliminar"));

    let nota_bloqueada = Uuid::new_v4();
    insertar_nota_debito_directa(
        &e.app_pool,
        e.empresa_a,
        factura_auth,
        nota_bloqueada,
        e.usuario_a,
        Decimal::new(2000, 2),
    )
    .await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx bloquear nota debito");
    sqlx::query(
        "UPDATE notas_debito SET estado = 'submitting', clave_idempotencia = 'clave-nd-bloq' WHERE id = $1",
    )
    .bind(nota_bloqueada)
    .execute(&mut *tx)
    .await
    .expect("nota debito bloq a submitting");
    sqlx::query(
        "UPDATE notas_debito SET estado = 'draft', contenido_bloqueado = TRUE WHERE id = $1",
    )
    .bind(nota_bloqueada)
    .execute(&mut *tx)
    .await
    .expect("nota debito bloq a draft bloqueado");
    tx.commit().await.expect("commit nota debito bloqueada");

    for (sql, msg) in [
        (
            "UPDATE notas_debito SET total = 25 WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_debito SET borrador = '{\"nuevo\":true}'::jsonb WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_debito SET motivo_correccion_id = '3' WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_debito SET observaciones = 'cambio' WHERE id = $1",
            "solo borradores permiten cambiar contenido o totales",
        ),
        (
            "UPDATE notas_debito SET contenido_bloqueado = FALSE WHERE id = $1",
            "el contenido bloqueado solo se libera con una respuesta definitiva",
        ),
    ] {
        assert_update_nota_debito_falla(&e.app_pool, e.empresa_a, nota_bloqueada, sql, msg).await;
    }

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx insert intento y evento nd inmutables");
    sqlx::query(
        "INSERT INTO notas_debito_intentos (
            empresa_id, nota_debito_id, clave_idempotencia, metodo, estado_previo,
            borrador, subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'clave-nd-inm-intento', 'post', 'draft', '{}', 20, 0, 0, 20, $3)",
    )
    .bind(e.empresa_a)
    .bind(nota_bloqueada)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect("insert intento nd");
    sqlx::query(
        "INSERT INTO notas_debito_eventos (empresa_id, nota_debito_id, evento, detalle)
         VALUES ($1, $2, 'evento_inmutable', 'detalle')",
    )
    .bind(e.empresa_a)
    .bind(nota_bloqueada)
    .execute(&mut *tx)
    .await
    .expect("insert evento nd");
    tx.commit().await.expect("commit intento y evento nd");

    for sql in [
        "UPDATE notas_debito_intentos SET total = 99 WHERE nota_debito_id = $1",
        "DELETE FROM notas_debito_intentos WHERE nota_debito_id = $1",
        "UPDATE notas_debito_eventos SET detalle = 'otro' WHERE nota_debito_id = $1",
        "DELETE FROM notas_debito_eventos WHERE nota_debito_id = $1",
    ] {
        let mut tx_app = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
            .await
            .expect("tx app nd inmutable");
        let err_app = sqlx::query(sql)
            .bind(nota_bloqueada)
            .execute(&mut *tx_app)
            .await
            .expect_err("app no puede modificar ni borrar nd");
        assert_eq!(codigo_error(&err_app).as_deref(), Some("42501"));
        tx_app.rollback().await.expect("rollback");

        let err_admin = sqlx::query(sql)
            .bind(nota_bloqueada)
            .execute(&e.admin_pool)
            .await
            .expect_err("trigger impide modificar o borrar nd");
        assert_eq!(codigo_error(&err_admin).as_deref(), Some("23514"));
    }
}

#[tokio::test]
async fn notas_debito_permite_total_mayor_a_factura_liberacion_y_serializa_concurrencia() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let factura_id = Uuid::new_v4();
    let total_factura = Decimal::new(10000, 2);
    let total_nd_mayor = Decimal::new(15000, 2);
    let total_nd_segunda = Decimal::new(8000, 2);
    insertar_factura_autorizada_con_total(
        &e.app_pool,
        e.empresa_a,
        factura_id,
        e.usuario_a,
        total_factura,
        "FAC-ND-CONC-1",
        "cufe-nd-conc-1",
    )
    .await;

    let repo = RepositorioNotasDebitoPostgres::nuevo(e.app_pool.clone());
    let nueva_mayor = NuevaNotaDebito {
        motivo_correccion_id: "1".to_owned(),
        observaciones: Some("Intereses mayores al principal".to_owned()),
        borrador: borrador_nota_credito_prueba("150.00"),
        totales: totales_sin_impuesto(total_nd_mayor),
    };
    let nueva_segunda = NuevaNotaDebito {
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Gastos adicionales".to_owned()),
        borrador: borrador_nota_credito_prueba("80.00"),
        totales: totales_sin_impuesto(total_nd_segunda),
    };

    let nota_1 = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva_mayor)
        .await
        .expect("crear borrador nd mayor a factura")
    {
        ResultadoCrearNotaDebito::Creada(n) => *n,
        otro => panic!("esperaba Creada para nd 1, recibio: {otro:?}"),
    };
    assert_eq!(nota_1.totales.total, total_nd_mayor);

    let barrera = Arc::new(Barrier::new(2));
    let repo_1 = repo.clone();
    let repo_2 = repo.clone();
    let b1 = Arc::clone(&barrera);
    let b2 = Arc::clone(&barrera);
    let empresa_id = e.empresa_a;
    let usuario_id = e.usuario_a;

    let (res_1, res_2) = tokio::join!(
        async move {
            b1.wait().await;
            repo_1
                .reservar_emision(
                    empresa_id,
                    usuario_id,
                    nota_1.id,
                    "clave-nd-conc-1",
                    nota_1.updated_at,
                )
                .await
                .expect("reservar nd 1a")
        },
        async move {
            b2.wait().await;
            repo_2
                .reservar_emision(
                    empresa_id,
                    usuario_id,
                    nota_1.id,
                    "clave-nd-conc-2",
                    nota_1.updated_at,
                )
                .await
                .expect("reservar nd 1b")
        }
    );

    let resultados = [res_1, res_2];
    let reservadas = resultados
        .iter()
        .filter(|r| matches!(r, ResultadoReservaNotaDebito::Reservada { .. }))
        .count();
    let rechazadas_conc = resultados
        .iter()
        .filter(|r| {
            matches!(
                r,
                ResultadoReservaNotaDebito::Conflicto | ResultadoReservaNotaDebito::Desactualizada
            )
        })
        .count();
    assert_eq!(reservadas, 1, "resultados: {resultados:?}");
    assert_eq!(rechazadas_conc, 1, "resultados: {resultados:?}");

    let clave_ganadora = repo
        .obtener(e.empresa_a, e.usuario_a, nota_1.id)
        .await
        .expect("obtener nd 1")
        .expect("nd 1 existe")
        .clave_idempotencia
        .expect("clave ganadora");

    let mut nd_unknown = ActualizacionEmision::nueva(
        EstadoFactura::Unknown,
        "emision_desconocida",
        "timeout proveedor",
    );
    nd_unknown.clave_intento = Some(clave_ganadora.clone());
    assert!(matches!(
        repo.registrar_resultado_emision(e.empresa_a, e.usuario_a, nota_1.id, &nd_unknown)
            .await
            .expect("marcar nd unknown"),
        ResultadoActualizacionNotaDebito::Actualizada(_)
    ));

    let liberada = match repo
        .liberar_por_administrador(
            e.empresa_a,
            e.usuario_a,
            nota_1.id,
            Some(&clave_ganadora),
            "liberacion para conciliacion",
        )
        .await
        .expect("liberar nd 1")
    {
        ResultadoActualizacionNotaDebito::Actualizada(n) => *n,
        otro => panic!("esperaba Actualizada al liberar nd 1, recibio: {otro:?}"),
    };
    assert_eq!(liberada.estado, EstadoFactura::Draft);
    assert!(liberada.contenido_bloqueado);

    let intento_edicion_bloqueada = repo
        .reemplazar_borrador(e.empresa_a, e.usuario_a, nota_1.id, &nueva_segunda)
        .await
        .expect("reemplazar nd bloqueada");
    assert_eq!(
        intento_edicion_bloqueada,
        ResultadoEdicionNotaDebito::ContenidoBloqueado
    );

    let mut nd_auth = ActualizacionEmision::nueva(
        EstadoFactura::Authorized,
        "conciliacion_autorizada",
        "confirmada por proveedor",
    );
    nd_auth.numero = Some("ND-CONC-1".to_owned());
    nd_auth.clave_documento_dian = Some("CUDE-ND-CONC-1".to_owned());
    nd_auth.clave_intento = Some(clave_ganadora);
    let nota_1_auth = match repo
        .registrar_resultado_emision(e.empresa_a, e.usuario_a, nota_1.id, &nd_auth)
        .await
        .expect("autorizar nd 1")
    {
        ResultadoActualizacionNotaDebito::Actualizada(n) => *n,
        otro => panic!("esperaba Actualizada al autorizar nd 1, recibio: {otro:?}"),
    };
    assert_eq!(nota_1_auth.estado, EstadoFactura::Authorized);
    assert!(!nota_1_auth.contenido_bloqueado);

    let nota_2 = match repo
        .crear_borrador(e.empresa_a, e.usuario_a, factura_id, &nueva_segunda)
        .await
        .expect("crear segunda nd sobre misma factura")
    {
        ResultadoCrearNotaDebito::Creada(n) => *n,
        otro => panic!("esperaba Creada para nd 2, recibio: {otro:?}"),
    };
    let nota_2_res = match repo
        .reservar_emision(
            e.empresa_a,
            e.usuario_a,
            nota_2.id,
            "clave-nd-2",
            nota_2.updated_at,
        )
        .await
        .expect("reservar nd 2")
    {
        ResultadoReservaNotaDebito::Reservada { nota, .. } => *nota,
        otro => panic!("esperaba Reservada para nd 2, recibio: {otro:?}"),
    };
    assert_eq!(nota_2_res.estado, EstadoFactura::Submitting);

    let resumen = repo
        .listar_por_factura(e.empresa_a, e.usuario_a, factura_id)
        .await
        .expect("listar nd por factura")
        .expect("factura existe");
    assert_eq!(resumen.invoice_total, total_factura);
    assert_eq!(resumen.debited_total, total_nd_mayor + total_nd_segunda);
    assert_eq!(resumen.items.len(), 2);

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("verificar factura intacta");
    let (estado_f, total_f): (String, Decimal) =
        sqlx::query_as("SELECT estado, total FROM facturas WHERE id = $1 AND empresa_id = $2")
            .bind(factura_id)
            .bind(e.empresa_a)
            .fetch_one(&mut *tx)
            .await
            .expect("leer factura padre");
    assert_eq!(estado_f, "authorized");
    assert_eq!(total_f, total_factura);
    tx.commit().await.expect("commit verificacion");
}
