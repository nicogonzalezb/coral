mod common;

use std::sync::Arc;

use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, Borrador, ClienteBorrador, EstadoFactura,
    FormaPago, ItemBorrador, MetodoPago, TipoOrganizacion, Totales,
};
use coral_domain::{Ambiente, ContextoTenant, DomainError, RolEmpresa};
use coral_infra::configuracion_emision::cargar_configuracion_emision;
use coral_infra::db::{crear_pool, iniciar_tx_tenant};
use coral_infra::error::InfraError;
use coral_infra::facturas::{
    ActualizacionEmision, RepositorioFacturas, RepositorioFacturasPostgres, ResultadoActualizacion,
    ResultadoEdicion, ResultadoReserva,
};
use coral_infra::membresias::{PostgresRepositorioMembresias, RepositorioMembresias};
use futures_util::future::join_all;
use sqlx::PgPool;
use uuid::Uuid;

struct Escenario {
    app_pool: PgPool,
    empresa_a: Uuid,
    empresa_b: Uuid,
    usuario_a: Uuid,
    usuario_b: Uuid,
    usuario_externo: Uuid,
}

async fn preparar_escenario() -> Option<Escenario> {
    let database_url = common::url_base_de_pruebas()?;
    let admin_pool = crear_pool(&database_url).await.expect("pool admin");
    let app_pool = common::preparar_pool_app(&admin_pool, &database_url).await;
    Some(Escenario {
        app_pool,
        empresa_a: Uuid::new_v4(),
        empresa_b: Uuid::new_v4(),
        usuario_a: Uuid::new_v4(),
        usuario_b: Uuid::new_v4(),
        usuario_externo: Uuid::new_v4(),
    })
}

fn nit_aleatorio() -> String {
    format!("{:09}", Uuid::new_v4().as_u128() % 1_000_000_000)
}

fn borrador_minimo() -> Borrador {
    Borrador {
        issue_date: "2026-10-27".to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "NIT".to_owned(),
            document_number: "900111222".to_owned(),
            name: "Cliente".to_owned(),
            email: "c@example.com".to_owned(),
            address: "Calle".to_owned(),
            city: "149".to_owned(),
            phone: "300".to_owned(),
            dv: "7".to_owned(),
            type_organization: TipoOrganizacion::Company,
        },
        items: vec![ItemBorrador {
            description: "Item".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "100.00".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: "19".to_owned(),
        }],
        notes: String::new(),
    }
}

fn totales_de(borrador: &Borrador) -> Totales {
    let v = validar_borrador(borrador).expect("valido");
    calcular_totales_documento(&v)
}

async fn insertar_empresa(pool: &PgPool, empresa_id: Uuid, nit: &str, usuario_id: Uuid, rol: &str) {
    let mut tx = iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx");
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
    .expect("empresa");
    sqlx::query("INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol) VALUES ($1, $2, $3)")
        .bind(empresa_id)
        .bind(usuario_id)
        .bind(rol)
        .execute(&mut *tx)
        .await
        .expect("membresia");
    tx.commit().await.expect("commit");
}

async fn contar_eventos(pool: &PgPool, empresa_id: Uuid, factura_id: Uuid, evento: &str) -> i64 {
    let mut tx = iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx");
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM facturas_eventos WHERE factura_id = $1 AND evento = $2",
    )
    .bind(factura_id)
    .bind(evento)
    .fetch_one(&mut *tx)
    .await
    .expect("contar");
    tx.commit().await.expect("commit");
    n
}

fn repo(pool: &PgPool) -> RepositorioFacturasPostgres {
    RepositorioFacturasPostgres::nuevo(pool.clone())
}

#[tokio::test]
async fn repositorio_crear_listar_obtener() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let creada = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    assert_eq!(creada.estado, EstadoFactura::Draft);
    let lista = r
        .listar(e.empresa_a, e.usuario_a, 10, 0)
        .await
        .expect("listar");
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].id, creada.id);
    let una = r
        .obtener(e.empresa_a, e.usuario_a, creada.id)
        .await
        .expect("get")
        .expect("existe");
    assert_eq!(una.id, creada.id);
}

#[tokio::test]
async fn repositorio_aislamiento_entre_empresas() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    insertar_empresa(
        &e.app_pool,
        e.empresa_b,
        &nit_aleatorio(),
        e.usuario_b,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let fa = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear a");
    let lista_b = r
        .listar(e.empresa_b, e.usuario_b, 10, 0)
        .await
        .expect("listar b");
    assert!(lista_b.is_empty());
    assert!(r
        .obtener(e.empresa_b, e.usuario_b, fa.id)
        .await
        .expect("get b")
        .is_none());
    assert!(matches!(
        r.reemplazar_borrador(e.empresa_b, e.usuario_b, fa.id, &b, &t)
            .await
            .expect("patch b"),
        ResultadoEdicion::NoEncontrada
    ));
    assert!(matches!(
        r.reservar_emision(e.empresa_b, e.usuario_b, fa.id, "clave-x", fa.updated_at)
            .await
            .expect("issue b"),
        ResultadoReserva::NoEncontrada
    ));
}

#[tokio::test]
async fn repositorio_reemplazar_no_editable() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    r.reservar_emision(e.empresa_a, e.usuario_a, f.id, "k-reserva", f.updated_at)
        .await
        .expect("reservar");
    assert!(matches!(
        r.reemplazar_borrador(e.empresa_a, e.usuario_a, f.id, &b, &t)
            .await
            .expect("patch"),
        ResultadoEdicion::NoEditable
    ));
}

#[tokio::test]
async fn repositorio_reserva_idempotente_y_conflicto_clave() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    let clave = "idempotency-1";
    assert!(matches!(
        r.reservar_emision(e.empresa_a, e.usuario_a, f.id, clave, f.updated_at)
            .await
            .expect("r1"),
        ResultadoReserva::Reservada(_)
    ));
    assert_eq!(
        contar_eventos(&e.app_pool, e.empresa_a, f.id, "emision_iniciada").await,
        1
    );
    assert!(matches!(
        r.reservar_emision(e.empresa_a, e.usuario_a, f.id, clave, f.updated_at)
            .await
            .expect("r2"),
        ResultadoReserva::YaSolicitada(_)
    ));
    assert_eq!(
        contar_eventos(&e.app_pool, e.empresa_a, f.id, "emision_iniciada").await,
        1
    );
    assert!(matches!(
        r.reservar_emision(e.empresa_a, e.usuario_a, f.id, "otra-clave", f.updated_at)
            .await
            .expect("r3"),
        ResultadoReserva::Conflicto
    ));
    let f2 = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear2");
    assert!(matches!(
        r.reservar_emision(e.empresa_a, e.usuario_a, f2.id, clave, f2.updated_at)
            .await
            .expect("r4"),
        ResultadoReserva::ClaveEnOtraFactura
    ));
}

#[tokio::test]
async fn repositorio_reserva_rechaza_updated_at_desactualizado() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    let viejo = f.updated_at - chrono::Duration::seconds(30);
    assert!(matches!(
        r.reservar_emision(e.empresa_a, e.usuario_a, f.id, "clave-ts", viejo)
            .await
            .expect("reservar"),
        ResultadoReserva::Desactualizada
    ));
}

#[tokio::test]
async fn repositorio_reserva_concurrente_misma_clave() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let pool = Arc::new(e.app_pool.clone());
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = repo(&e.app_pool)
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    let clave = "concurrent-same";
    let empresa = e.empresa_a;
    let usuario = e.usuario_a;
    let factura_id = f.id;
    let updated_at = f.updated_at;
    let tareas: Vec<_> = (0..10)
        .map(|_| {
            let pool = pool.clone();
            tokio::spawn(async move {
                let r = RepositorioFacturasPostgres::nuevo((*pool).clone());
                r.reservar_emision(empresa, usuario, factura_id, clave, updated_at)
                    .await
                    .expect("reservar")
            })
        })
        .collect();
    let resultados = join_all(tareas).await;
    let mut reservadas = 0;
    let mut ya = 0;
    for r in resultados {
        match r.expect("join") {
            ResultadoReserva::Reservada(_) => reservadas += 1,
            ResultadoReserva::YaSolicitada(_) => ya += 1,
            otro => panic!("resultado inesperado: {otro:?}"),
        }
    }
    assert_eq!(reservadas, 1);
    assert_eq!(ya, 9);
}

#[tokio::test]
async fn repositorio_reserva_concurrente_claves_distintas() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let pool = Arc::new(e.app_pool.clone());
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = repo(&e.app_pool)
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    let empresa = e.empresa_a;
    let usuario = e.usuario_a;
    let factura_id = f.id;
    let updated_at = f.updated_at;
    let tareas: Vec<_> = (0..10)
        .map(|i| {
            let pool = pool.clone();
            let clave = format!("clave-distinta-{i}");
            tokio::spawn(async move {
                let r = RepositorioFacturasPostgres::nuevo((*pool).clone());
                r.reservar_emision(empresa, usuario, factura_id, &clave, updated_at)
                    .await
                    .expect("reservar")
            })
        })
        .collect();
    let mut reservadas = 0;
    let mut conflictos = 0;
    for r in join_all(tareas).await {
        match r.expect("join") {
            ResultadoReserva::Reservada(_) => reservadas += 1,
            ResultadoReserva::Conflicto => conflictos += 1,
            otro => panic!("resultado inesperado: {otro:?}"),
        }
    }
    assert_eq!(reservadas, 1);
    assert_eq!(conflictos, 9);
}

#[tokio::test]
async fn repositorio_resultado_emision_estado_destino_no_admitido() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    r.reservar_emision(
        e.empresa_a,
        e.usuario_a,
        f.id,
        "k-estado-dest",
        f.updated_at,
    )
    .await
    .expect("reservar");
    let antes = r
        .obtener(e.empresa_a, e.usuario_a, f.id)
        .await
        .expect("get")
        .expect("existe");
    assert_eq!(antes.estado, EstadoFactura::Submitting);
    for estado in [EstadoFactura::Draft, EstadoFactura::Submitting] {
        let act = ActualizacionEmision {
            estado,
            numero: None,
            cufe: None,
            referencia_proveedor: None,
            mensaje_proveedor: None,
            tiene_pdf: None,
            tiene_xml: None,
            evento: "intento_invalido".to_owned(),
            detalle: "prueba estado destino".to_owned(),
        };
        assert!(matches!(
            r.registrar_resultado_emision(e.empresa_a, e.usuario_a, f.id, &act)
                .await
                .expect("resultado"),
            ResultadoActualizacion::EstadoNoAdmitido
        ));
        let despues = r
            .obtener(e.empresa_a, e.usuario_a, f.id)
            .await
            .expect("get2")
            .expect("existe2");
        assert_eq!(despues.estado, EstadoFactura::Submitting);
        assert_eq!(despues.updated_at, antes.updated_at);
    }
}

#[tokio::test]
async fn repositorio_autorizada_bloquea_cambios() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear");
    r.reservar_emision(e.empresa_a, e.usuario_a, f.id, "k-auth", f.updated_at)
        .await
        .expect("reservar");
    let act = ActualizacionEmision {
        estado: EstadoFactura::Authorized,
        numero: Some("FAC-1".to_owned()),
        cufe: Some("cufe-demo".to_owned()),
        referencia_proveedor: Some(Uuid::new_v4().to_string()),
        mensaje_proveedor: None,
        tiene_pdf: Some(true),
        tiene_xml: Some(true),
        evento: "emision_autorizada".to_owned(),
        detalle: "autorizada en prueba".to_owned(),
    };
    assert!(matches!(
        r.registrar_resultado_emision(e.empresa_a, e.usuario_a, f.id, &act)
            .await
            .expect("resultado"),
        ResultadoActualizacion::Actualizada(_)
    ));
    assert!(matches!(
        r.reemplazar_borrador(e.empresa_a, e.usuario_a, f.id, &b, &t)
            .await
            .expect("patch"),
        ResultadoEdicion::NoEditable
    ));
    assert!(matches!(
        r.registrar_resultado_emision(e.empresa_a, e.usuario_a, f.id, &act)
            .await
            .expect("resultado2"),
        ResultadoActualizacion::EstadoNoAdmitido
    ));
    assert!(matches!(
        r.reservar_emision(
            e.empresa_a,
            e.usuario_a,
            f.id,
            "clave-distinta-post-auth",
            f.updated_at,
        )
        .await
        .expect("reservar2"),
        ResultadoReserva::Conflicto
    ));
}

#[tokio::test]
async fn membresia_rol_en_empresa() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "facturador",
    )
    .await;
    insertar_empresa(
        &e.app_pool,
        e.empresa_b,
        &nit_aleatorio(),
        e.usuario_b,
        "admin",
    )
    .await;
    let mem = PostgresRepositorioMembresias::nuevo(e.app_pool.clone());
    assert_eq!(
        mem.rol_en_empresa(e.usuario_a, e.empresa_a)
            .await
            .expect("rol a"),
        Some(RolEmpresa::Facturador)
    );
    assert_eq!(
        mem.rol_en_empresa(e.usuario_externo, e.empresa_a)
            .await
            .expect("rol externo"),
        None
    );
    assert_eq!(
        mem.rol_en_empresa(e.usuario_a, e.empresa_b)
            .await
            .expect("rol otra empresa"),
        None
    );
}

#[tokio::test]
async fn configuracion_emision_resolucion_y_token() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    let nit = nit_aleatorio();
    insertar_empresa(&e.app_pool, e.empresa_a, &nit, e.usuario_a, "admin").await;
    let sin = cargar_configuracion_emision(&e.app_pool, e.empresa_a, e.usuario_a)
        .await
        .expect("cargar")
        .expect("empresa");
    assert!(sin.resolucion.is_none());
    assert!(!sin.tiene_token_matias);

    let mut tx = iniciar_tx_tenant(&e.app_pool, ContextoTenant::solo_empresa(e.empresa_a))
        .await
        .expect("tx");
    sqlx::query(
        "UPDATE empresas SET resolucion_numero = $2, resolucion_prefijo = $3,
         resolucion_rango_desde = 1, resolucion_rango_hasta = 1000,
         resolucion_fecha_desde = '2026-01-01', resolucion_fecha_hasta = '2026-12-31'
         WHERE id = $1",
    )
    .bind(e.empresa_a)
    .bind("18760000001")
    .bind("SETT")
    .execute(&mut *tx)
    .await
    .expect("resolucion");
    sqlx::query(
        "INSERT INTO secretos_empresa (empresa_id, tipo, valor_cifrado, nonce)
         VALUES ($1, 'matias_token', $2, $3)",
    )
    .bind(e.empresa_a)
    .bind([0u8; 16])
    .bind([0u8; 12])
    .execute(&mut *tx)
    .await
    .expect("secreto");
    tx.commit().await.expect("commit");

    let con = cargar_configuracion_emision(&e.app_pool, e.empresa_a, e.usuario_a)
        .await
        .expect("cargar2")
        .expect("empresa2");
    assert!(con.tiene_token_matias);
    let res = con.resolucion.expect("resolucion");
    assert_eq!(res.numero, "18760000001");
    assert_eq!(res.prefijo, "SETT");
    assert_eq!(res.rango_desde, 1);
    assert_eq!(res.rango_hasta, 1000);
    assert_eq!(con.nit, nit);
    assert_eq!(con.ambiente, Ambiente::Habilitacion);
}

#[tokio::test]
async fn repositorio_listar_rechaza_paginacion_invalida() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let err = r
        .listar(e.empresa_a, e.usuario_a, 0, 0)
        .await
        .expect_err("limit cero");
    assert!(matches!(
        err,
        InfraError::Dominio(DomainError::PaginacionInvalida)
    ));
    let err = r
        .listar(e.empresa_a, e.usuario_a, 101, 0)
        .await
        .expect_err("limit alto");
    assert!(matches!(
        err,
        InfraError::Dominio(DomainError::PaginacionInvalida)
    ));
    let err = r
        .listar(e.empresa_a, e.usuario_a, 10, -1)
        .await
        .expect_err("offset negativo");
    assert!(matches!(
        err,
        InfraError::Dominio(DomainError::PaginacionInvalida)
    ));
}

#[tokio::test]
async fn repositorio_numero_duplicado_no_autoriza() {
    let Some(e) = preparar_escenario().await else {
        return;
    };
    insertar_empresa(
        &e.app_pool,
        e.empresa_a,
        &nit_aleatorio(),
        e.usuario_a,
        "admin",
    )
    .await;
    let r = repo(&e.app_pool);
    let b = borrador_minimo();
    let t = totales_de(&b);
    let f1 = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear1");
    let f2 = r
        .crear_borrador(e.empresa_a, e.usuario_a, &b, &t)
        .await
        .expect("crear2");
    r.reservar_emision(e.empresa_a, e.usuario_a, f1.id, "k-dup-1", f1.updated_at)
        .await
        .expect("reservar1");
    r.reservar_emision(e.empresa_a, e.usuario_a, f2.id, "k-dup-2", f2.updated_at)
        .await
        .expect("reservar2");
    let numero = "FAC-NUM-DUP".to_owned();
    let act = ActualizacionEmision {
        estado: EstadoFactura::Authorized,
        numero: Some(numero.clone()),
        cufe: Some("cufe-a".to_owned()),
        referencia_proveedor: Some(Uuid::new_v4().to_string()),
        mensaje_proveedor: None,
        tiene_pdf: Some(true),
        tiene_xml: Some(true),
        evento: "emision_autorizada".to_owned(),
        detalle: "primera".to_owned(),
    };
    r.registrar_resultado_emision(e.empresa_a, e.usuario_a, f1.id, &act)
        .await
        .expect("autoriza1");
    let act2 = ActualizacionEmision {
        numero: Some(numero),
        cufe: Some("cufe-b".to_owned()),
        ..act.clone()
    };
    let err = r
        .registrar_resultado_emision(e.empresa_a, e.usuario_a, f2.id, &act2)
        .await
        .expect_err("numero duplicado");
    assert!(matches!(err, InfraError::BaseDeDatos(_)));
    let f2desp = r
        .obtener(e.empresa_a, e.usuario_a, f2.id)
        .await
        .expect("get2")
        .expect("existe2");
    assert_eq!(f2desp.estado, EstadoFactura::Submitting);
}
