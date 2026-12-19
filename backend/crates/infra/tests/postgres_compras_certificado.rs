mod common;

use coral_domain::{Ambiente, ContextoTenant};
use coral_infra::db::{crear_pool, iniciar_tx_tenant};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const CHECK_VIOLATION: &str = "23514";
const FOREIGN_KEY_VIOLATION: &str = "23503";
const PERMISO_DENEGADO: &str = "42501";

struct Escenario {
    admin_pool: PgPool,
    app_pool: PgPool,
    empresa_a: Uuid,
    empresa_b: Uuid,
    usuario_a: Uuid,
    compra_a: Uuid,
}

async fn preparar_escenario() -> Option<Escenario> {
    let database_url = common::url_base_de_pruebas()?;
    let admin_pool = crear_pool(&database_url).await.expect("pool admin");
    let app_pool = common::preparar_pool_app(&admin_pool, &database_url).await;
    let empresa_a = Uuid::new_v4();
    let empresa_b = Uuid::new_v4();
    let usuario_a = Uuid::new_v4();
    insertar_empresa(&app_pool, empresa_a, usuario_a).await;
    insertar_empresa(&app_pool, empresa_b, Uuid::new_v4()).await;
    let compra_a = insertar_compra(&app_pool, empresa_a, usuario_a).await;
    Some(Escenario {
        admin_pool,
        app_pool,
        empresa_a,
        empresa_b,
        usuario_a,
        compra_a,
    })
}

async fn insertar_empresa(app_pool: &PgPool, empresa_id: Uuid, usuario_id: Uuid) {
    let nit = format!("{:09}", Uuid::new_v4().as_u128() % 1_000_000_000);
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx empresa");
    sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente) VALUES ($1, $2, '7', 'Empresa Prueba', $3)",
    )
    .bind(empresa_id)
    .bind(nit)
    .bind(Ambiente::Habilitacion.como_db())
    .execute(&mut *tx)
    .await
    .expect("insert empresa");
    sqlx::query(
        "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol) VALUES ($1, $2, 'admin')",
    )
    .bind(empresa_id)
    .bind(usuario_id)
    .execute(&mut *tx)
    .await
    .expect("insert membresia");
    tx.commit().await.expect("commit empresa");
}

async fn insertar_compra(app_pool: &PgPool, empresa_id: Uuid, usuario_id: Uuid) -> Uuid {
    insertar_compra_con(
        app_pool,
        empresa_id,
        usuario_id,
        "reventa",
        Some("160000.00"),
    )
    .await
}

async fn insertar_compra_con(
    app_pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
    modalidad: &str,
    precio: Option<&str>,
) -> Uuid {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx compra");
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO compras_certificado
            (empresa_id, modalidad, anios, precio_cliente_cop, datos_titular, terminos_version, terminos_aceptados_at, created_by)
         VALUES ($1, $2, 1, $3::numeric, $4, 'v1.0', now(), $5)
         RETURNING id",
    )
    .bind(empresa_id)
    .bind(modalidad)
    .bind(precio)
    .bind(json!({"dni": "900000001", "company_name": "Titular Ficticio"}))
    .bind(usuario_id)
    .fetch_one(&mut *tx)
    .await
    .expect("insert compra");
    tx.commit().await.expect("commit compra");
    id
}

async fn ejecutar(
    app_pool: &PgPool,
    empresa_id: Uuid,
    compra_id: Uuid,
    sql: &str,
) -> Result<u64, sqlx::Error> {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx ejecutar");
    let resultado = sqlx::query(sql).bind(compra_id).execute(&mut *tx).await;
    match resultado {
        Ok(filas) => {
            tx.commit().await.expect("commit ejecutar");
            Ok(filas.rows_affected())
        }
        Err(err) => {
            tx.rollback().await.expect("rollback ejecutar");
            Err(err)
        }
    }
}

async fn ejecutar_ok(app_pool: &PgPool, empresa_id: Uuid, compra_id: Uuid, sql: &str) {
    let filas = ejecutar(app_pool, empresa_id, compra_id, sql)
        .await
        .unwrap_or_else(|err| panic!("debia funcionar: {sql}: {err}"));
    assert_eq!(filas, 1, "debia cambiar una fila: {sql}");
}

async fn ejecutar_rechazado(
    app_pool: &PgPool,
    empresa_id: Uuid,
    compra_id: Uuid,
    sql: &str,
    mensaje_esperado: &str,
) {
    let err = ejecutar(app_pool, empresa_id, compra_id, sql)
        .await
        .expect_err("debia fallar");
    let detalle = err.as_database_error().expect("error de base");
    assert_eq!(
        detalle.code().as_deref(),
        Some(CHECK_VIOLATION),
        "{detalle}"
    );
    assert!(
        detalle.message().contains(mensaje_esperado),
        "mensaje: {}",
        detalle.message()
    );
}

async fn leer_estado(app_pool: &PgPool, empresa_id: Uuid, compra_id: Uuid) -> String {
    let mut tx = iniciar_tx_tenant(app_pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx leer");
    let estado = sqlx::query_scalar("SELECT estado FROM compras_certificado WHERE id = $1")
        .bind(compra_id)
        .fetch_one(&mut *tx)
        .await
        .expect("leer estado");
    tx.commit().await.expect("commit leer");
    estado
}

const A_PAGADA: &str = "UPDATE compras_certificado SET estado = 'pagada', pasarela_pago_id = 'pago-' || id::text WHERE id = $1";
const A_ORDEN_CREADA: &str = "UPDATE compras_certificado SET estado = 'orden_creada', maticerts_orden_id = gen_random_uuid(), costo_maticerts_cop = 135000.00 WHERE id = $1";
const A_CUPO: &str = "UPDATE compras_certificado SET estado = 'cupo_disponible' WHERE id = $1";
const A_SOLICITADA: &str = "UPDATE compras_certificado SET estado = 'solicitada', maticerts_solicitud_id = 42, maticerts_solicitud_uuid = gen_random_uuid() WHERE id = $1";
const A_KYC: &str = "UPDATE compras_certificado SET estado = 'kyc_pendiente' WHERE id = $1";
const A_EMITIDA: &str = "UPDATE compras_certificado SET estado = 'emitida' WHERE id = $1";
const A_REGISTRADA: &str = "UPDATE compras_certificado SET estado = 'registrada' WHERE id = $1";

#[tokio::test]
async fn compras_certificado_aisladas_por_empresa() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx b");
    let visibles: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM compras_certificado WHERE id = $1")
            .bind(e.compra_a)
            .fetch_one(&mut *tx)
            .await
            .expect("contar");
    assert_eq!(visibles, 0);
    let err = sqlx::query(
        "INSERT INTO compras_certificado
            (empresa_id, modalidad, anios, precio_cliente_cop, datos_titular, terminos_version, terminos_aceptados_at, created_by)
         VALUES ($1, 'reventa', 1, 1.00, '{}', 'v1.0', now(), $2)",
    )
    .bind(e.empresa_a)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("insert cruzado debia fallar por RLS");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(PERMISO_DENEGADO)
    );
    tx.rollback().await.expect("rollback");

    let filas = ejecutar(&e.app_pool, e.empresa_b, e.compra_a, A_CUPO)
        .await
        .expect("update cruzado no falla, solo no ve filas");
    assert_eq!(filas, 0);
}

#[tokio::test]
async fn compra_nueva_siempre_empieza_pendiente_y_sin_referencias() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx a");
    let (estado, preferencia, pago, orden): (String, Option<String>, Option<String>, Option<Uuid>) =
        sqlx::query_as(
            "INSERT INTO compras_certificado
                (empresa_id, modalidad, estado, anios, precio_cliente_cop, datos_titular, terminos_version,
                 terminos_aceptados_at, pasarela_preferencia_id, pasarela_pago_id, maticerts_orden_id, costo_maticerts_cop, created_by)
             VALUES ($1, 'reventa', 'registrada', 2, 250000.00, '{}', 'v1.0', now(), 'pref-al-nacer', 'pago-falso', gen_random_uuid(), 1.00, $2)
             RETURNING estado, pasarela_preferencia_id, pasarela_pago_id, maticerts_orden_id",
        )
        .bind(e.empresa_a)
        .bind(e.usuario_a)
        .fetch_one(&mut *tx)
        .await
        .expect("insert");
    tx.rollback().await.expect("rollback");
    assert_eq!(estado, "pendiente_pago");
    assert_eq!(preferencia, None);
    assert_eq!(pago, None);
    assert_eq!(orden, None);
}

#[tokio::test]
async fn flujo_completo_llega_a_registrada_y_queda_inmutable() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    for paso in [
        A_PAGADA,
        A_ORDEN_CREADA,
        A_CUPO,
        A_SOLICITADA,
        A_KYC,
        A_EMITIDA,
        A_REGISTRADA,
    ] {
        ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, paso).await;
    }
    assert_eq!(
        leer_estado(&e.app_pool, e.empresa_a, e.compra_a).await,
        "registrada"
    );
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'x' WHERE id = $1",
        "finalizada",
    )
    .await;
}

#[tokio::test]
async fn transicion_que_salta_pasos_se_rechaza() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'cupo_disponible', pasarela_pago_id = 'p' WHERE id = $1",
        "no permitida",
    )
    .await;
}

#[tokio::test]
async fn pagada_exige_referencia_de_pago() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'pagada' WHERE id = $1",
    )
    .await
    .expect_err("debia fallar");
    let detalle = err.as_database_error().expect("error de base");
    assert_eq!(
        detalle.constraint(),
        Some("compras_certificado_pagada_requiere_pago")
    );
}

#[tokio::test]
async fn precio_y_titular_quedan_fijos_despues_del_pago() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET precio_cliente_cop = 170000.00 WHERE id = $1",
    )
    .await;
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET precio_cliente_cop = 1.00 WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET datos_titular = '{}' WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_pago_id = 'otro' WHERE id = $1",
        "pago de pasarela ya fijado",
    )
    .await;
}

#[tokio::test]
async fn orden_maticerts_fijada_no_se_reemplaza() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_ORDEN_CREADA).await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET maticerts_orden_id = gen_random_uuid() WHERE id = $1",
        "orden MATICERTS ya fijada",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET costo_maticerts_cop = 1.00 WHERE id = $1",
        "orden MATICERTS ya fijada",
    )
    .await;
}

#[tokio::test]
async fn revision_exige_motivo_y_lo_limpia_al_salir() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision' WHERE id = $1",
    )
    .await
    .expect_err("debia fallar sin motivo");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_revision_requiere_motivo")
    );
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'orden incierta' WHERE id = $1",
    )
    .await;
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_ORDEN_CREADA).await;
    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx leer");
    let motivo: Option<String> =
        sqlx::query_scalar("SELECT motivo_revision FROM compras_certificado WHERE id = $1")
            .bind(e.compra_a)
            .fetch_one(&mut *tx)
            .await
            .expect("leer motivo");
    tx.commit().await.expect("commit");
    assert_eq!(motivo, None);
}

#[tokio::test]
async fn la_aplicacion_no_puede_eliminar_compras() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "DELETE FROM compras_certificado WHERE id = $1",
    )
    .await
    .expect_err("coral_app no tiene DELETE");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(PERMISO_DENEGADO)
    );
}

#[tokio::test]
async fn solo_se_elimina_una_compra_sin_cobro_iniciado() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let sin_cobro = insertar_compra(&e.app_pool, e.empresa_a, e.usuario_a).await;
    let con_preferencia = insertar_compra(&e.app_pool, e.empresa_a, e.usuario_a).await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        con_preferencia,
        "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref-ficticia' WHERE id = $1",
    )
    .await;
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;

    let borrar = "DELETE FROM compras_certificado WHERE id = $1";
    let filas = sqlx::query(borrar)
        .bind(sin_cobro)
        .execute(&e.admin_pool)
        .await
        .expect("borrar compra sin cobro");
    assert_eq!(filas.rows_affected(), 1);
    for compra in [con_preferencia, e.compra_a] {
        let err = sqlx::query(borrar)
            .bind(compra)
            .execute(&e.admin_pool)
            .await
            .expect_err("debia rechazar el borrado");
        let detalle = err.as_database_error().expect("error de base");
        assert_eq!(detalle.code().as_deref(), Some(CHECK_VIOLATION));
        assert!(detalle.message().contains("cobro iniciado"));
    }
}

#[tokio::test]
async fn compra_con_orden_no_vuelve_a_pagada_desde_revision() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_ORDEN_CREADA).await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'kyc vencido' WHERE id = $1",
    )
    .await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'pagada' WHERE id = $1",
    )
    .await
    .expect_err("no debe volver a pagada con orden");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_estado_coherente_con_referencias")
    );
}

#[tokio::test]
async fn estado_avanzado_exige_sus_referencias() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'orden_creada' WHERE id = $1",
    )
    .await
    .expect_err("orden_creada sin orden debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_estado_coherente_con_referencias")
    );
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_ORDEN_CREADA).await;
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_CUPO).await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'solicitada' WHERE id = $1",
    )
    .await
    .expect_err("solicitada sin solicitud debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_estado_coherente_con_referencias")
    );
}

#[tokio::test]
async fn solicitud_exige_orden_tambien_en_revision_y_reembolsada() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado
         SET estado = 'requiere_revision',
             motivo_revision = 'conciliacion',
             maticerts_solicitud_id = 42,
             maticerts_solicitud_uuid = gen_random_uuid()
         WHERE id = $1",
    )
    .await
    .expect_err("solicitud sin orden en revision debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_solicitud_requiere_orden")
    );

    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'conciliacion' WHERE id = $1",
    )
    .await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado
         SET estado = 'reembolsada',
             maticerts_solicitud_id = 42,
             maticerts_solicitud_uuid = gen_random_uuid()
         WHERE id = $1",
    )
    .await
    .expect_err("solicitud sin orden en reembolsada debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_solicitud_requiere_orden")
    );

    let propia = compra_cuenta_propia(&e).await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        propia,
        "UPDATE compras_certificado
         SET estado = 'requiere_revision',
             motivo_revision = 'conciliacion',
             maticerts_solicitud_id = 42,
             maticerts_solicitud_uuid = gen_random_uuid()
         WHERE id = $1",
    )
    .await
    .expect_err("solicitud sin orden en cuenta_propia debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_solicitud_requiere_orden")
    );
}

#[tokio::test]
async fn pago_no_se_puede_fijar_en_pendiente_ni_en_cancelada() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_pago_id = 'pago-pend-' || id::text WHERE id = $1",
    )
    .await
    .expect_err("pago en pendiente_pago debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_pagada_requiere_pago")
    );

    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
    )
    .await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_pago_id = 'pago-canc-' || id::text WHERE id = $1",
    )
    .await
    .expect_err("pago en cancelada debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_pagada_requiere_pago")
    );

    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', pasarela_pago_id = 'pago-tardio-' || id::text, motivo_revision = 'pago tardio', precio_cliente_cop = 1.00 WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', pasarela_pago_id = 'pago-tardio-' || id::text, motivo_revision = 'pago tardio' WHERE id = $1",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET datos_titular = '{}' WHERE id = $1",
        "quedan fijos",
    )
    .await;
    let err = sqlx::query("DELETE FROM compras_certificado WHERE id = $1")
        .bind(e.compra_a)
        .execute(&e.admin_pool)
        .await
        .expect_err("compra con pago tardio no se debe poder eliminar");
    let detalle = err.as_database_error().expect("error de base");
    assert_eq!(detalle.code().as_deref(), Some(CHECK_VIOLATION));
    assert!(detalle.message().contains("cobro iniciado"));
}

#[tokio::test]
async fn pago_tardio_de_compra_cancelada_va_a_revision() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'pagada', pasarela_pago_id = 'tardio-' || id::text WHERE id = $1",
        "no permitida",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'requiere_revision', pasarela_pago_id = 'tardio-' || id::text, motivo_revision = 'pago tardio' WHERE id = $1",
    )
    .await;
}

#[tokio::test]
async fn precio_y_titular_no_cambian_al_iniciar_cobro_ni_al_crear_orden() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref-001', precio_cliente_cop = 1.00 WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref-001', datos_titular = '{\"dni\":\"999\"}' WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref-001' WHERE id = $1",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref-002' WHERE id = $1",
        "preferencia de pasarela",
    )
    .await;

    let sin_pref = insertar_compra(&e.app_pool, e.empresa_a, e.usuario_a).await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        sin_pref,
        "UPDATE compras_certificado SET estado = 'pagada', pasarela_pago_id = 'pago-' || id::text, precio_cliente_cop = 1.00 WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        sin_pref,
        "UPDATE compras_certificado SET estado = 'pagada', pasarela_pago_id = 'pago-' || id::text, datos_titular = '{}' WHERE id = $1",
        "quedan fijos",
    )
    .await;

    let propia = compra_cuenta_propia(&e).await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        propia,
        "UPDATE compras_certificado SET estado = 'orden_creada', maticerts_orden_id = gen_random_uuid(), costo_maticerts_cop = 135000.00, datos_titular = '{}' WHERE id = $1",
        "quedan fijos",
    )
    .await;
    ejecutar_ok(&e.app_pool, e.empresa_a, propia, A_ORDEN_CREADA).await;
}

#[tokio::test]
async fn precio_queda_fijo_desde_la_preferencia_de_pago() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref-ficticia' WHERE id = $1",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET precio_cliente_cop = 1.00 WHERE id = $1",
        "quedan fijos",
    )
    .await;
}

#[tokio::test]
async fn importes_rechazan_nan() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET precio_cliente_cop = 'NaN'::numeric WHERE id = $1",
    )
    .await
    .expect_err("precio NaN debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(CHECK_VIOLATION)
    );

    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET estado = 'orden_creada', maticerts_orden_id = gen_random_uuid(), costo_maticerts_cop = 'NaN'::numeric WHERE id = $1",
    )
    .await
    .expect_err("costo NaN debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(CHECK_VIOLATION)
    );
}

#[tokio::test]
async fn referencias_y_textos_rechazan_valores_en_blanco() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    for sql in [
        "UPDATE compras_certificado SET pasarela_preferencia_id = '' WHERE id = $1",
        "UPDATE compras_certificado SET pasarela_preferencia_id = E' \\t\\n ' WHERE id = $1",
        "UPDATE compras_certificado SET estado = 'pagada', pasarela_pago_id = '' WHERE id = $1",
        "UPDATE compras_certificado SET estado = 'pagada', pasarela_pago_id = E' \\t\\n ' WHERE id = $1",
    ] {
        let err = ejecutar(&e.app_pool, e.empresa_a, e.compra_a, sql)
            .await
            .expect_err("debia fallar con valor en blanco");
        assert_eq!(
            err.as_database_error().and_then(|d| d.code()).as_deref(),
            Some(CHECK_VIOLATION),
            "{sql}"
        );
    }

    ejecutar_ok(&e.app_pool, e.empresa_a, e.compra_a, A_PAGADA).await;
    for sql in [
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = '' WHERE id = $1",
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = '   ' WHERE id = $1",
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = E'\\t\\n' WHERE id = $1",
    ] {
        let err = ejecutar(&e.app_pool, e.empresa_a, e.compra_a, sql)
            .await
            .expect_err("motivo de revision en blanco debia fallar");
        assert_eq!(
            err.as_database_error().and_then(|d| d.code()).as_deref(),
            Some(CHECK_VIOLATION),
            "{sql}"
        );
    }

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx terminos");
    let err = sqlx::query(
        "INSERT INTO compras_certificado
            (empresa_id, modalidad, anios, precio_cliente_cop, datos_titular, terminos_version, terminos_aceptados_at, created_by)
         VALUES ($1, 'reventa', 1, 160000.00, '{}', E'\\t\\n', now(), $2)",
    )
    .bind(e.empresa_a)
    .bind(e.usuario_a)
    .execute(&mut *tx)
    .await
    .expect_err("terminos_version con tabulacion y salto debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(CHECK_VIOLATION)
    );
    tx.rollback().await.expect("rollback terminos");

    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "INSERT INTO compras_certificado_eventos (empresa_id, compra_id, evento, detalle)
         SELECT empresa_id, id, E'\\t\\n', 'detalle' FROM compras_certificado WHERE id = $1",
    )
    .await
    .expect_err("evento con tabulacion y salto debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(CHECK_VIOLATION)
    );
}

#[tokio::test]
async fn datos_del_titular_deben_ser_un_objeto() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET datos_titular = '[]' WHERE id = $1",
    )
    .await
    .expect_err("arreglo debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some(CHECK_VIOLATION)
    );
}

#[tokio::test]
async fn eventos_solo_se_insertan_y_no_cruzan_empresas() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "INSERT INTO compras_certificado_eventos (empresa_id, compra_id, evento, detalle)
         SELECT empresa_id, id, 'creada', 'compra creada' FROM compras_certificado WHERE id = $1",
    )
    .await;

    let mut tx_b = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx lectura b");
    let visibles: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM compras_certificado_eventos WHERE compra_id = $1")
            .bind(e.compra_a)
            .fetch_one(&mut *tx_b)
            .await
            .expect("contar eventos cruzados");
    assert_eq!(visibles, 0);
    tx_b.rollback().await.expect("rollback lectura b");

    for sql in [
        "UPDATE compras_certificado_eventos SET detalle = 'x' WHERE compra_id = $1",
        "DELETE FROM compras_certificado_eventos WHERE compra_id = $1",
    ] {
        let err = ejecutar(&e.app_pool, e.empresa_a, e.compra_a, sql)
            .await
            .expect_err("coral_app no tiene UPDATE ni DELETE en eventos");
        assert_eq!(
            err.as_database_error().and_then(|d| d.code()).as_deref(),
            Some(PERMISO_DENEGADO),
            "{sql}"
        );
    }

    for sql in [
        "UPDATE compras_certificado_eventos SET detalle = 'x' WHERE compra_id = $1",
        "DELETE FROM compras_certificado_eventos WHERE compra_id = $1",
    ] {
        let err = sqlx::query(sql)
            .bind(e.compra_a)
            .execute(&e.admin_pool)
            .await
            .expect_err("trigger debia impedir modificar o eliminar evento como admin");
        let detalle = err.as_database_error().expect("error de base");
        assert_eq!(detalle.code().as_deref(), Some(CHECK_VIOLATION), "{sql}");
        assert!(
            detalle
                .message()
                .contains("no se puede modificar ni eliminar"),
            "{}",
            detalle.message()
        );
    }

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_b))
        .await
        .expect("tx b");
    let err = sqlx::query(
        "INSERT INTO compras_certificado_eventos (empresa_id, compra_id, evento, detalle)
         VALUES ($1, $2, 'falso', 'evento cruzado')",
    )
    .bind(e.empresa_b)
    .bind(e.compra_a)
    .execute(&mut *tx)
    .await
    .expect_err("evento hacia compra de otra empresa debia fallar por FK compuesta");
    let detalle = err.as_database_error().expect("error de base");
    assert_eq!(detalle.code().as_deref(), Some(FOREIGN_KEY_VIOLATION));
    assert_eq!(
        detalle.constraint(),
        Some("compras_certificado_eventos_compra_fk")
    );
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn privilegios_efectivos_y_rls_de_compras_certificado() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let (sel_c, ins_c, upd_c, del_c, trunc_c): (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT
            has_table_privilege('coral_app', 'public.compras_certificado', 'SELECT'),
            has_table_privilege('coral_app', 'public.compras_certificado', 'INSERT'),
            has_table_privilege('coral_app', 'public.compras_certificado', 'UPDATE'),
            has_table_privilege('coral_app', 'public.compras_certificado', 'DELETE'),
            has_table_privilege('coral_app', 'public.compras_certificado', 'TRUNCATE')",
    )
    .fetch_one(&e.admin_pool)
    .await
    .expect("privilegios compras_certificado");
    assert!(sel_c && ins_c && upd_c);
    assert!(!del_c && !trunc_c);

    let (sel_e, ins_e, upd_e, del_e, trunc_e): (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT
            has_table_privilege('coral_app', 'public.compras_certificado_eventos', 'SELECT'),
            has_table_privilege('coral_app', 'public.compras_certificado_eventos', 'INSERT'),
            has_table_privilege('coral_app', 'public.compras_certificado_eventos', 'UPDATE'),
            has_table_privilege('coral_app', 'public.compras_certificado_eventos', 'DELETE'),
            has_table_privilege('coral_app', 'public.compras_certificado_eventos', 'TRUNCATE')",
    )
    .fetch_one(&e.admin_pool)
    .await
    .expect("privilegios compras_certificado_eventos");
    assert!(sel_e && ins_e);
    assert!(!upd_e && !del_e && !trunc_e);

    for tabla in ["compras_certificado", "compras_certificado_eventos"] {
        let (rls, force_rls): (bool, bool) = sqlx::query_as(
            "SELECT c.relrowsecurity, c.relforcerowsecurity
             FROM pg_class c
             JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = 'public' AND c.relname = $1",
        )
        .bind(tabla)
        .fetch_one(&e.admin_pool)
        .await
        .expect("estado RLS");
        assert!(rls, "RLS debe estar habilitada en {tabla}");
        assert!(force_rls, "RLS debe estar forzada en {tabla}");
    }
}

async fn compra_cuenta_propia(e: &Escenario) -> Uuid {
    insertar_compra_con(&e.app_pool, e.empresa_a, e.usuario_a, "cuenta_propia", None).await
}

#[tokio::test]
async fn cuenta_propia_llega_a_registrada_sin_cobro_al_cliente() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    for paso in [
        A_ORDEN_CREADA,
        A_CUPO,
        A_SOLICITADA,
        A_KYC,
        A_EMITIDA,
        A_REGISTRADA,
    ] {
        ejecutar_ok(&e.app_pool, e.empresa_a, compra, paso).await;
    }
    assert_eq!(
        leer_estado(&e.app_pool, e.empresa_a, compra).await,
        "registrada"
    );
}

#[tokio::test]
async fn cuenta_propia_no_admite_cobro_ni_pasarela() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    ejecutar_rechazado(&e.app_pool, e.empresa_a, compra, A_PAGADA, "no permitida").await;
    for (sql, restriccion) in [
        (
            "UPDATE compras_certificado SET precio_cliente_cop = 1.00 WHERE id = $1",
            "compras_certificado_precio_solo_en_reventa",
        ),
        (
            "UPDATE compras_certificado SET pasarela_preferencia_id = 'pref' WHERE id = $1",
            "compras_certificado_pasarela_solo_en_reventa",
        ),
    ] {
        let err = ejecutar(&e.app_pool, e.empresa_a, compra, sql)
            .await
            .expect_err("debia fallar en cuenta propia");
        assert_eq!(
            err.as_database_error().and_then(|d| d.constraint()),
            Some(restriccion)
        );
    }
}

#[tokio::test]
async fn reventa_exige_precio_y_cuenta_propia_lo_prohibe_al_crear() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    for (modalidad, precio) in [("reventa", None), ("cuenta_propia", Some("1.00"))] {
        let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
            .await
            .expect("tx");
        let err = sqlx::query(
            "INSERT INTO compras_certificado
                (empresa_id, modalidad, anios, precio_cliente_cop, datos_titular, terminos_version, terminos_aceptados_at, created_by)
             VALUES ($1, $2, 1, $3::numeric, '{}', 'v1.0', now(), $4)",
        )
        .bind(e.empresa_a)
        .bind(modalidad)
        .bind(precio)
        .bind(e.usuario_a)
        .execute(&mut *tx)
        .await
        .expect_err("debia fallar");
        assert_eq!(
            err.as_database_error().and_then(|d| d.constraint()),
            Some("compras_certificado_precio_solo_en_reventa")
        );
        tx.rollback().await.expect("rollback");
    }
}

#[tokio::test]
async fn cuenta_propia_cancela_orden_sin_pagar_solo_desde_revision() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    ejecutar_ok(&e.app_pool, e.empresa_a, compra, A_ORDEN_CREADA).await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
        "no permitida",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'orden sin pagar' WHERE id = $1",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
    )
    .await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'x' WHERE id = $1",
        "finalizada",
    )
    .await;
}

#[tokio::test]
async fn cuenta_propia_no_cancela_orden_ya_pagada_desde_revision() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    ejecutar_ok(&e.app_pool, e.empresa_a, compra, A_ORDEN_CREADA).await;
    ejecutar_ok(&e.app_pool, e.empresa_a, compra, A_CUPO).await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'incidencia posterior al pago' WHERE id = $1",
    )
    .await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
    )
    .await
    .expect_err("orden ya pagada no se debe poder cancelar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_estado_coherente_con_referencias")
    );
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'orden_creada' WHERE id = $1",
    )
    .await
    .expect_err("orden ya pagada no debe volver a orden_creada");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_estado_coherente_con_referencias")
    );
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada', maticerts_pagada_at = NULL WHERE id = $1",
        "solo lo registra el sistema",
    )
    .await;
}

#[tokio::test]
async fn cuenta_propia_no_introduce_orden_al_cancelar_desde_pendiente() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada', maticerts_orden_id = gen_random_uuid(), costo_maticerts_cop = 135000.00 WHERE id = $1",
        "no se puede registrar orden MATICERTS al cancelar desde pendiente",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
    )
    .await;
}

#[tokio::test]
async fn cuenta_propia_orden_incierta_pasa_a_revision_y_concilia_a_orden_creada() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'resultado incierto al crear la orden' WHERE id = $1",
    )
    .await;
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'orden_creada' WHERE id = $1",
    )
    .await
    .expect_err("orden_creada sin orden debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_estado_coherente_con_referencias")
    );
    let err = ejecutar(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'orden_creada', maticerts_orden_id = gen_random_uuid() WHERE id = $1",
    )
    .await
    .expect_err("orden_creada sin costo debia fallar");
    assert_eq!(
        err.as_database_error().and_then(|d| d.constraint()),
        Some("compras_certificado_orden_requiere_costo")
    );
    ejecutar_ok(&e.app_pool, e.empresa_a, compra, A_ORDEN_CREADA).await;
    assert_eq!(
        leer_estado(&e.app_pool, e.empresa_a, compra).await,
        "orden_creada"
    );
}

#[tokio::test]
async fn cuenta_propia_orden_incierta_se_cancela_si_nunca_existio() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let compra = compra_cuenta_propia(&e).await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'resultado incierto al crear la orden' WHERE id = $1",
    )
    .await;
    ejecutar_ok(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'cancelada' WHERE id = $1",
    )
    .await;
    assert_eq!(
        leer_estado(&e.app_pool, e.empresa_a, compra).await,
        "cancelada"
    );
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        compra,
        "UPDATE compras_certificado SET estado = 'requiere_revision', motivo_revision = 'x' WHERE id = $1",
        "finalizada",
    )
    .await;
}

#[tokio::test]
async fn modalidad_no_se_puede_cambiar() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    ejecutar_rechazado(
        &e.app_pool,
        e.empresa_a,
        e.compra_a,
        "UPDATE compras_certificado SET modalidad = 'cuenta_propia', precio_cliente_cop = NULL WHERE id = $1",
        "campos inmutables",
    )
    .await;
}
