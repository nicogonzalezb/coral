#![allow(dead_code)]

mod support;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use coral_api::administracion::Administracion;
use coral_domain::{ContextoTenant, TipoSecreto};
use coral_infra::administracion::{ErrorAdministracion, RepositorioAdministracion};
use coral_infra::db::iniciar_tx_tenant;
use coral_infra::facturacion::ErrorProveedor;
use coral_infra::facturas::{RepositorioFacturas, RepositorioFacturasPostgres, ResultadoReserva};
use coral_infra::pruebas::{preparar_base_aislada, BaseAislada};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use jsonwebtoken::EncodingKey;
use reqwest::Method;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::{
    ahora_unix, borrador_ejemplo, crear_verificador_y_clave, firmar_token, servir,
    url_base_de_pruebas, FabricaProveedorFalsa,
};
use uuid::Uuid;

#[derive(Clone, Default)]
struct Registros(Arc<Mutex<Vec<u8>>>);

impl Registros {
    fn texto(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().expect("registros")).into_owned()
    }
}

impl std::io::Write for Registros {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("registros").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct CapturaLogs {
    registros: Registros,
    _guarda: tracing::subscriber::DefaultGuard,
}

impl CapturaLogs {
    fn texto(&self) -> String {
        self.registros.texto()
    }
}

fn capturar_logs() -> CapturaLogs {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter("trace")
        .try_init();
    let registros = Registros::default();
    let escritor = registros.clone();
    let suscriptor = tracing_subscriber::fmt()
        .with_writer(move || escritor.clone())
        .with_env_filter("trace")
        .finish();
    CapturaLogs {
        _guarda: tracing::subscriber::set_default(suscriptor),
        registros,
    }
}

fn almacen_pruebas(bases: &BaseAislada) -> AlmacenSecretosPostgres {
    AlmacenSecretosPostgres::nuevo(bases.app.clone(), CifradorSecretos::desde_bytes([7; 32]))
}

struct Instalacion {
    base: String,
    cliente: reqwest::Client,
    clave: EncodingKey,
    inicial: Uuid,
    bases: BaseAislada,
    proveedor: Arc<FabricaProveedorFalsa>,
}

impl Instalacion {
    async fn nueva() -> Option<Self> {
        Self::nueva_con_espera(coral_api::app::ESPERA_LIBERACION).await
    }

    async fn nueva_con_espera(espera: Duration) -> Option<Self> {
        let database_url = url_base_de_pruebas()?;
        let bases = preparar_base_aislada(&database_url).await;
        let (verificador, clave) = crear_verificador_y_clave();
        let inicial = Uuid::new_v4();
        let proveedor = FabricaProveedorFalsa::nueva();
        let mut estado =
            support::estado_con_postgres(verificador, bases.app.clone(), Arc::clone(&proveedor));
        estado.administracion = Some(Administracion {
            repositorio: Arc::new(RepositorioAdministracion::nuevo(
                bases.app.clone(),
                almacen_pruebas(&bases),
            )),
            bootstrap_admin_id: Some(inicial),
            casa_software: None,
        });
        estado.espera_liberacion = espera;
        let (base, _servidor) = servir(estado, Vec::new()).await;
        Some(Self {
            base,
            cliente: reqwest::Client::new(),
            clave,
            inicial,
            bases,
            proveedor,
        })
    }

    async fn pedir(
        &self,
        usuario: Uuid,
        metodo: Method,
        ruta: &str,
        cuerpo: Option<Value>,
    ) -> (StatusCode, Value) {
        let token = firmar_token(
            &self.clave,
            usuario,
            Some("persona@ejemplo.test"),
            ahora_unix() + 600,
        );
        let mut solicitud = self
            .cliente
            .request(metodo, format!("{}{ruta}", self.base))
            .bearer_auth(token);
        if let Some(cuerpo) = cuerpo {
            solicitud = solicitud.json(&cuerpo);
        }
        let respuesta = solicitud.send().await.expect("respuesta");
        let estado = respuesta.status();
        (estado, respuesta.json().await.unwrap_or(Value::Null))
    }

    async fn crear_empresa(&self) -> String {
        let (estado, cuerpo) = self
            .pedir(self.inicial, Method::POST, "/companies", Some(empresa()))
            .await;
        assert_eq!(estado, StatusCode::CREATED, "{cuerpo}");
        format!("/companies/{}", cuerpo["id"].as_str().expect("id"))
    }

    async fn agregar(&self, empresa: &str, rol: &str) -> Uuid {
        let usuario = Uuid::new_v4();
        let (estado, cuerpo) = self
            .pedir(
                self.inicial,
                Method::POST,
                &format!("{empresa}/users"),
                Some(json!({ "user_id": usuario, "role": rol })),
            )
            .await;
        assert_eq!(estado, StatusCode::CREATED, "{cuerpo}");
        usuario
    }

    async fn acciones_auditadas(&self) -> Vec<String> {
        sqlx::query_scalar("SELECT accion FROM auditoria ORDER BY created_at, accion")
            .fetch_all(&self.bases.admin)
            .await
            .expect("auditoria")
    }
}

fn empresa() -> Value {
    json!({
        "nit": "900123456",
        "dv": "8",
        "legal_name": "Empresa Ficticia SAS",
        "environment": "sandbox"
    })
}

#[tokio::test]
async fn solo_el_usuario_inicial_crea_la_unica_empresa() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let extrano = Uuid::new_v4();
    let (_, setup) = instalacion
        .pedir(extrano, Method::GET, "/setup", None)
        .await;
    assert_eq!(setup, json!({ "can_create_company": false }));
    let (_, setup) = instalacion
        .pedir(instalacion.inicial, Method::GET, "/setup", None)
        .await;
    assert_eq!(setup, json!({ "can_create_company": true }));

    let (estado, cuerpo) = instalacion
        .pedir(extrano, Method::POST, "/companies", Some(empresa()))
        .await;
    assert_eq!(estado, StatusCode::FORBIDDEN);
    assert_eq!(cuerpo["code"], "bootstrap_not_allowed");

    let mut invalida = empresa();
    invalida["nit"] = json!("900.123.456-8");
    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            "/companies",
            Some(invalida),
        )
        .await;
    assert_eq!(estado, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(cuerpo["code"], "validation_failed");
    assert_eq!(cuerpo["detail"][0]["loc"], json!(["body", "nit"]));

    let (primera, segunda) = tokio::join!(
        instalacion.pedir(
            instalacion.inicial,
            Method::POST,
            "/companies",
            Some(empresa())
        ),
        instalacion.pedir(instalacion.inicial, Method::POST, "/companies", {
            let mut otra = empresa();
            otra["nit"] = json!("900654321");
            Some(otra)
        }),
    );
    let mut estados = [primera.0, segunda.0];
    estados.sort();
    assert_eq!(estados, [StatusCode::CREATED, StatusCode::CONFLICT]);
    let perdedora = if primera.0 == StatusCode::CONFLICT {
        primera.1
    } else {
        segunda.1
    };
    assert_eq!(perdedora["code"], "company_already_exists");

    let (_, me) = instalacion
        .pedir(instalacion.inicial, Method::GET, "/me", None)
        .await;
    assert_eq!(me["companies"].as_array().map(Vec::len), Some(1));
    assert_eq!(me["companies"][0]["role"], "admin");
    let (_, setup) = instalacion
        .pedir(instalacion.inicial, Method::GET, "/setup", None)
        .await;
    assert_eq!(setup, json!({ "can_create_company": false }));
    assert_eq!(instalacion.acciones_auditadas().await, ["empresa.creada"]);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn facturador_y_externos_no_administran() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let facturador = instalacion.agregar(&empresa_ruta, "facturador").await;
    let usuarios = format!("{empresa_ruta}/users");
    let intentos = [
        (Method::GET, empresa_ruta.clone(), None),
        (Method::PUT, empresa_ruta.clone(), Some(empresa())),
        (Method::GET, usuarios.clone(), None),
        (
            Method::POST,
            usuarios.clone(),
            Some(json!({ "user_id": Uuid::new_v4(), "role": "admin" })),
        ),
        (
            Method::PATCH,
            format!("{usuarios}/{facturador}"),
            Some(json!({ "role": "admin" })),
        ),
    ];
    for (metodo, ruta, cuerpo) in intentos {
        let (estado, error) = instalacion
            .pedir(facturador, metodo.clone(), &ruta, cuerpo.clone())
            .await;
        assert_eq!(estado, StatusCode::FORBIDDEN, "{metodo} {ruta}");
        assert_eq!(error["code"], "forbidden");
        let (estado, error) = instalacion
            .pedir(Uuid::new_v4(), metodo.clone(), &ruta, cuerpo)
            .await;
        assert_eq!(estado, StatusCode::NOT_FOUND, "{metodo} {ruta}");
        assert_eq!(error["code"], "not_found");
    }
    let sin_token = instalacion
        .cliente
        .get(format!("{}{usuarios}", instalacion.base))
        .send()
        .await
        .expect("respuesta");
    assert_eq!(sin_token.status(), StatusCode::UNAUTHORIZED);
    let cuerpo: Value = sin_token.json().await.expect("json");
    assert_eq!(cuerpo["code"], "unauthenticated");
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn siempre_queda_un_administrador_activo() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let usuarios = format!("{empresa_ruta}/users");
    let inicial = instalacion.inicial;
    for cambio in [json!({ "role": "facturador" }), json!({ "active": false })] {
        let (estado, cuerpo) = instalacion
            .pedir(
                inicial,
                Method::PATCH,
                &format!("{usuarios}/{inicial}"),
                Some(cambio),
            )
            .await;
        assert_eq!(estado, StatusCode::CONFLICT);
        assert_eq!(cuerpo["code"], "last_active_admin");
    }

    let segundo = instalacion.agregar(&empresa_ruta, "admin").await;
    let ruta_segundo = format!("{usuarios}/{segundo}");
    let ruta_inicial = format!("{usuarios}/{inicial}");
    let (a, b) = tokio::join!(
        instalacion.pedir(
            inicial,
            Method::PATCH,
            &ruta_segundo,
            Some(json!({ "active": false }))
        ),
        instalacion.pedir(
            segundo,
            Method::PATCH,
            &ruta_inicial,
            Some(json!({ "active": false }))
        ),
    );
    let exitos = [a.0, b.0]
        .iter()
        .filter(|estado| **estado == StatusCode::OK)
        .count();
    assert_eq!(exitos, 1, "{} {}", a.1, b.1);
    let activos: i64 =
        sqlx::query_scalar("SELECT count(*) FROM usuarios_empresa WHERE rol = 'admin' AND activo")
            .fetch_one(&instalacion.bases.admin)
            .await
            .expect("conteo");
    assert_eq!(activos, 1);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn un_usuario_desactivado_pierde_el_acceso_y_no_se_duplica() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let usuarios = format!("{empresa_ruta}/users");
    let facturador = instalacion.agregar(&empresa_ruta, "facturador").await;
    let facturas = format!("{empresa_ruta}/invoices");
    let (estado, _) = instalacion
        .pedir(facturador, Method::GET, &facturas, None)
        .await;
    assert_eq!(estado, StatusCode::OK);

    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::PATCH,
            &format!("{usuarios}/{facturador}"),
            Some(json!({ "active": false })),
        )
        .await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(cuerpo["active"], false);
    let (estado, _) = instalacion
        .pedir(facturador, Method::GET, &facturas, None)
        .await;
    assert_eq!(estado, StatusCode::NOT_FOUND);
    let (_, me) = instalacion
        .pedir(facturador, Method::GET, "/me", None)
        .await;
    assert_eq!(me["companies"], json!([]));

    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            &usuarios,
            Some(json!({ "user_id": facturador, "role": "admin" })),
        )
        .await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "user_already_member");
    let (_, lista) = instalacion
        .pedir(instalacion.inicial, Method::GET, &usuarios, None)
        .await;
    assert_eq!(lista["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        instalacion.acciones_auditadas().await,
        ["empresa.creada", "usuario.agregado", "usuario.actualizado"]
    );
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn nit_y_ambiente_se_congelan_con_la_primera_emision() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let inicial = instalacion.inicial;
    let mut completa = empresa();
    completa["environment"] = json!("production");
    completa["resolution"] = json!({
        "number": "18760000001",
        "prefix": "EJ",
        "range_from": 1,
        "range_to": 100,
        "valid_from": "2026-01-01",
        "valid_to": "2027-12-31"
    });
    let (estado, cuerpo) = instalacion
        .pedir(inicial, Method::PUT, &empresa_ruta, Some(completa.clone()))
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    let (_, leida) = instalacion
        .pedir(inicial, Method::GET, &empresa_ruta, None)
        .await;
    assert_eq!(leida["resolution"]["prefix"], "EJ");
    assert_eq!(leida["environment"], "production");

    let (estado, factura) = instalacion
        .pedir(
            inicial,
            Method::POST,
            &format!("{empresa_ruta}/invoices"),
            Some(borrador_ejemplo("1", "100", "19")),
        )
        .await;
    assert_eq!(estado, StatusCode::CREATED);
    let empresa_id: Uuid = leida["id"].as_str().expect("id").parse().expect("uuid");
    let mut tx = iniciar_tx_tenant(
        &instalacion.bases.app,
        ContextoTenant::solo_empresa(empresa_id),
    )
    .await
    .expect("tx");
    sqlx::query("UPDATE facturas SET estado = 'submitting' WHERE id = $1::uuid")
        .bind(factura["id"].as_str())
        .execute(&mut *tx)
        .await
        .expect("marcar en emision");
    tx.commit().await.expect("commit");

    let mut otro_ambiente = completa.clone();
    otro_ambiente["environment"] = json!("sandbox");
    let mut otro_nit = completa.clone();
    otro_nit["nit"] = json!("900654321");
    for (cambio, codigo) in [
        (otro_ambiente, "environment_locked"),
        (otro_nit, "nit_locked"),
    ] {
        let (estado, cuerpo) = instalacion
            .pedir(inicial, Method::PUT, &empresa_ruta, Some(cambio))
            .await;
        assert_eq!(estado, StatusCode::CONFLICT);
        assert_eq!(cuerpo["code"], codigo);
    }
    completa["legal_name"] = json!("Nueva Razón Social SAS");
    let (estado, _) = instalacion
        .pedir(inicial, Method::PUT, &empresa_ruta, Some(completa))
        .await;
    assert_eq!(estado, StatusCode::OK);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn la_base_protege_ultimo_admin_y_auditoria() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let empresa_id: Uuid = empresa_ruta
        .rsplit('/')
        .next()
        .expect("id")
        .parse()
        .expect("uuid");
    for sentencia in [
        "UPDATE usuarios_empresa SET activo = false",
        "UPDATE usuarios_empresa SET rol = 'facturador'",
        "DELETE FROM usuarios_empresa",
    ] {
        let mut tx = iniciar_tx_tenant(
            &instalacion.bases.app,
            ContextoTenant::solo_empresa(empresa_id),
        )
        .await
        .expect("tx");
        sqlx::query(sentencia)
            .execute(&mut *tx)
            .await
            .expect_err(sentencia);
    }
    for sentencia in ["UPDATE auditoria SET accion = 'x'", "DELETE FROM auditoria"] {
        sqlx::query(sentencia)
            .execute(&instalacion.bases.admin)
            .await
            .expect_err(sentencia);
    }
    let mut ajena = iniciar_tx_tenant(
        &instalacion.bases.app,
        ContextoTenant::solo_empresa(Uuid::new_v4()),
    )
    .await
    .expect("tx");
    let visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM auditoria")
        .fetch_one(&mut *ajena)
        .await
        .expect("conteo");
    assert_eq!(visibles, 0);
    drop(ajena);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn el_token_se_guarda_cifrado_y_nunca_se_devuelve_ni_se_registra() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let registros = capturar_logs();
    let empresa_ruta = instalacion.crear_empresa().await;
    let ruta = format!("{empresa_ruta}/matias-token");
    let inicial = instalacion.inicial;
    let (_, vacio) = instalacion.pedir(inicial, Method::GET, &ruta, None).await;
    assert_eq!(
        vacio,
        json!({
            "configured": false,
            "environment": null,
            "updated_at": null,
            "connection_mode": "manual",
            "casa_software_available": false,
            "provisioning_status": "no_aplica",
            "provisioning_error_code": null,
            "has_client_uuid": false
        })
    );

    let (estado, cuerpo) = instalacion
        .pedir(
            inicial,
            Method::PUT,
            &ruta,
            Some(json!({ "token": "ficticio-uno", "environment": "production" })),
        )
        .await;
    assert_eq!(estado, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(cuerpo["code"], "token_environment_mismatch");
    let (estado, cuerpo) = instalacion
        .pedir(
            inicial,
            Method::PUT,
            &ruta,
            Some(json!({ "token": "ficticio con espacio", "environment": "sandbox" })),
        )
        .await;
    assert_eq!(estado, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(cuerpo["detail"][0]["loc"], json!(["body", "token"]));
    assert!(!cuerpo.to_string().contains("ficticio"));

    for token in ["ficticio-uno", "ficticio-dos"] {
        let (estado, cuerpo) = instalacion
            .pedir(
                inicial,
                Method::PUT,
                &ruta,
                Some(json!({ "token": token, "environment": "sandbox" })),
            )
            .await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        assert_eq!(cuerpo["configured"], true);
        assert_eq!(cuerpo["environment"], "sandbox");
        assert!(cuerpo["updated_at"].is_string());
        assert!(!cuerpo.to_string().contains("ficticio"));
    }

    let empresa_id: Uuid = empresa_ruta
        .rsplit('/')
        .next()
        .expect("id")
        .parse()
        .expect("uuid");
    let cifrado: Vec<u8> = sqlx::query_scalar("SELECT valor_cifrado FROM secretos_empresa")
        .fetch_one(&instalacion.bases.admin)
        .await
        .expect("cifrado");
    assert!(!cifrado.windows(8).any(|ventana| ventana == b"ficticio"));
    let claro = almacen_pruebas(&instalacion.bases)
        .obtener(empresa_id, TipoSecreto::MatiasToken)
        .await
        .expect("descifrar");
    assert_eq!(claro.as_deref(), Some(b"ficticio-dos".as_slice()));

    let mut produccion = empresa();
    produccion["environment"] = json!("production");
    let (estado, cuerpo) = instalacion
        .pedir(
            inicial,
            Method::PUT,
            &empresa_ruta,
            Some(produccion.clone()),
        )
        .await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "token_must_be_removed");

    let facturador = instalacion.agregar(&empresa_ruta, "facturador").await;
    for (metodo, cuerpo) in [
        (Method::GET, None),
        (
            Method::PUT,
            Some(json!({ "token": "ficticio-tres", "environment": "sandbox" })),
        ),
        (Method::DELETE, None),
    ] {
        let (estado, _) = instalacion.pedir(facturador, metodo, &ruta, cuerpo).await;
        assert_eq!(estado, StatusCode::FORBIDDEN);
    }

    for _ in 0..2 {
        let (estado, cuerpo) = instalacion
            .pedir(inicial, Method::DELETE, &ruta, None)
            .await;
        assert_eq!(estado, StatusCode::OK);
        assert_eq!(cuerpo["configured"], false);
    }
    let (estado, _) = instalacion
        .pedir(inicial, Method::PUT, &empresa_ruta, Some(produccion))
        .await;
    assert_eq!(estado, StatusCode::OK);

    let acciones = instalacion.acciones_auditadas().await;
    for accion in ["token.guardado", "token.reemplazado", "token.eliminado"] {
        assert_eq!(acciones.iter().filter(|a| *a == accion).count(), 1);
    }
    let detalles: String =
        sqlx::query_scalar("SELECT string_agg(detalle::text, ' ') FROM auditoria")
            .fetch_one(&instalacion.bases.admin)
            .await
            .expect("detalles");
    assert!(!detalles.contains("ficticio"));
    let logs = registros.texto();
    assert!(logs.contains("token.guardado"));
    assert!(!logs.contains("ficticio"));
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn el_super_admin_solo_lee_y_cada_acceso_queda_auditado() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let id = empresa_ruta.rsplit('/').next().expect("id").to_owned();
    let super_admin = Uuid::new_v4();
    sqlx::query("INSERT INTO administradores_plataforma (usuario_id) VALUES ($1)")
        .bind(super_admin)
        .execute(&instalacion.bases.admin)
        .await
        .expect("super admin");
    let detalle = format!("/platform/companies/{id}");

    for ruta in ["/platform/companies", detalle.as_str()] {
        let (estado, cuerpo) = instalacion
            .pedir(instalacion.inicial, Method::GET, ruta, None)
            .await;
        assert_eq!(estado, StatusCode::FORBIDDEN, "{ruta}");
        assert_eq!(cuerpo["code"], "forbidden");
    }
    assert_eq!(instalacion.acciones_auditadas().await, ["empresa.creada"]);

    let (estado, lista) = instalacion
        .pedir(super_admin, Method::GET, "/platform/companies", None)
        .await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(lista["items"][0]["id"], id.as_str());
    let (estado, vista) = instalacion
        .pedir(super_admin, Method::GET, &detalle, None)
        .await;
    assert_eq!(estado, StatusCode::OK, "{vista}");
    assert_eq!(vista["company"]["nit"], "900123456");
    assert_eq!(vista["matias_token"]["configured"], false);
    assert_eq!(vista["users"].as_array().map(Vec::len), Some(1));
    assert_eq!(vista["audit"][0]["action"], "plataforma.empresa_consultada");
    assert_eq!(vista["audit"][0]["actor_id"], super_admin.to_string());
    assert_eq!(vista["audit"][0]["actor_type"], "super_admin");

    for (metodo, ruta) in [
        (Method::GET, empresa_ruta.clone()),
        (Method::PUT, empresa_ruta.clone()),
        (Method::DELETE, format!("{empresa_ruta}/matias-token")),
        (Method::GET, format!("{empresa_ruta}/invoices")),
    ] {
        let cuerpo = (metodo == Method::PUT).then(empresa);
        let (estado, _) = instalacion
            .pedir(super_admin, metodo.clone(), &ruta, cuerpo)
            .await;
        assert_eq!(estado, StatusCode::NOT_FOUND, "{metodo} {ruta}");
    }
    assert_eq!(
        instalacion.acciones_auditadas().await,
        [
            "empresa.creada",
            "plataforma.empresas_listadas",
            "plataforma.empresa_consultada"
        ]
    );
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn cambiar_de_ambiente_invalida_una_emision_que_ya_leyo_el_borrador() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let empresa_ruta = instalacion.crear_empresa().await;
    let inicial = instalacion.inicial;
    let (estado, factura) = instalacion
        .pedir(
            inicial,
            Method::POST,
            &format!("{empresa_ruta}/invoices"),
            Some(borrador_ejemplo("1", "100", "19")),
        )
        .await;
    assert_eq!(estado, StatusCode::CREATED);
    let factura_id: Uuid = factura["id"].as_str().expect("id").parse().expect("uuid");
    let empresa_id: Uuid = empresa_ruta
        .rsplit('/')
        .next()
        .expect("id")
        .parse()
        .expect("uuid");
    let facturas = RepositorioFacturasPostgres::nuevo(instalacion.bases.app.clone());
    let leida = facturas
        .obtener(empresa_id, inicial, factura_id)
        .await
        .expect("consulta")
        .expect("borrador");

    let mut produccion = empresa();
    produccion["environment"] = json!("production");
    let (estado, _) = instalacion
        .pedir(inicial, Method::PUT, &empresa_ruta, Some(produccion))
        .await;
    assert_eq!(estado, StatusCode::OK);

    let reserva = facturas
        .reservar_emision(
            empresa_id,
            inicial,
            factura_id,
            "clave-anterior",
            leida.updated_at,
        )
        .await
        .expect("reserva");
    assert!(matches!(reserva, ResultadoReserva::Desactualizada));
    drop(facturas);
    instalacion.bases.eliminar().await;
}

impl Instalacion {
    async fn con_token_y_borrador(&self) -> (String, Uuid, Uuid) {
        let empresa_ruta = self.crear_empresa().await;
        let (estado, cuerpo) = self
            .pedir(
                self.inicial,
                Method::PUT,
                &format!("{empresa_ruta}/matias-token"),
                Some(json!({ "token": "ficticio-uno", "environment": "sandbox" })),
            )
            .await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        let empresa_id = empresa_ruta
            .rsplit('/')
            .next()
            .expect("id")
            .parse()
            .expect("uuid");
        let factura_id = self.crear_borrador(&empresa_ruta).await;
        (empresa_ruta, empresa_id, factura_id)
    }

    async fn crear_borrador(&self, empresa_ruta: &str) -> Uuid {
        let (estado, factura) = self
            .pedir(
                self.inicial,
                Method::POST,
                &format!("{empresa_ruta}/invoices"),
                Some(borrador_ejemplo("1", "100", "19")),
            )
            .await;
        assert_eq!(estado, StatusCode::CREATED);
        factura["id"].as_str().expect("id").parse().expect("uuid")
    }

    async fn borrar_token(&self, empresa_ruta: &str) -> (StatusCode, Value) {
        let ruta = format!("{empresa_ruta}/matias-token");
        self.pedir(self.inicial, Method::DELETE, &ruta, None).await
    }

    async fn marcar_estado(&self, factura_id: Uuid, estado: &str) {
        sqlx::query("UPDATE facturas SET estado = $2 WHERE id = $1")
            .bind(factura_id)
            .bind(estado)
            .execute(&self.bases.admin)
            .await
            .expect("cambiar estado");
    }

    async fn reservar(
        &self,
        empresa_id: Uuid,
        factura_id: Uuid,
        leida_en: DateTime<Utc>,
    ) -> ResultadoReserva {
        RepositorioFacturasPostgres::nuevo(self.bases.app.clone())
            .reservar_emision(
                empresa_id,
                self.inicial,
                factura_id,
                &factura_id.to_string(),
                leida_en,
            )
            .await
            .expect("reserva")
    }

    async fn leida_en(&self, factura_id: Uuid) -> DateTime<Utc> {
        sqlx::query_scalar("SELECT updated_at FROM facturas WHERE id = $1")
            .bind(factura_id)
            .fetch_one(&self.bases.admin)
            .await
            .expect("updated_at")
    }

    async fn tokens_guardados(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM secretos_empresa")
            .fetch_one(&self.bases.admin)
            .await
            .expect("secretos")
    }
}

#[tokio::test]
async fn no_se_borra_el_token_con_facturas_en_envio_o_por_confirmar() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let registros = capturar_logs();
    let (empresa_ruta, _, factura_id) = instalacion.con_token_y_borrador().await;

    for estado_factura in ["submitting", "unknown"] {
        instalacion.marcar_estado(factura_id, estado_factura).await;
        let (estado, cuerpo) = instalacion.borrar_token(&empresa_ruta).await;
        assert_eq!(estado, StatusCode::CONFLICT, "{estado_factura}");
        assert_eq!(cuerpo["code"], "invoices_in_flight");
        assert!(cuerpo["detail"]
            .as_str()
            .expect("detalle")
            .contains("Concíli"));
        assert_eq!(instalacion.tokens_guardados().await, 1);
    }

    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::PUT,
            &format!("{empresa_ruta}/matias-token"),
            Some(json!({ "token": "ficticio-dos", "environment": "sandbox" })),
        )
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");

    instalacion.marcar_estado(factura_id, "rejected").await;
    let (estado, cuerpo) = instalacion.borrar_token(&empresa_ruta).await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    assert_eq!(instalacion.tokens_guardados().await, 0);

    let acciones = instalacion.acciones_auditadas().await;
    let bloqueadas = acciones
        .iter()
        .filter(|a| *a == "token.eliminacion_bloqueada")
        .count();
    assert_eq!(bloqueadas, 2);
    let en_curso: String = sqlx::query_scalar(
        "SELECT detalle->>'invoices_in_flight' FROM auditoria
         WHERE accion = 'token.eliminacion_bloqueada' LIMIT 1",
    )
    .fetch_one(&instalacion.bases.admin)
    .await
    .expect("detalle");
    assert_eq!(en_curso, "1");
    assert!(!registros.texto().contains("ficticio"));
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn liberar_la_factura_atascada_desbloquea_el_borrado_del_token() {
    let Some(instalacion) = Instalacion::nueva_con_espera(Duration::ZERO).await else {
        return;
    };
    let (empresa_ruta, empresa_id, factura_id) = instalacion.con_token_y_borrador().await;
    let leida_en = instalacion.leida_en(factura_id).await;
    let reserva = instalacion.reservar(empresa_id, factura_id, leida_en).await;
    assert!(matches!(reserva, ResultadoReserva::Reservada(_)));
    let (estado, cuerpo) = instalacion.borrar_token(&empresa_ruta).await;
    assert_eq!(estado, StatusCode::CONFLICT, "{cuerpo}");

    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            &format!("{empresa_ruta}/invoices/{factura_id}/release"),
            Some(json!({ "reason": "El envío quedó atascado tras una caída" })),
        )
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    let (estado, cuerpo) = instalacion.borrar_token(&empresa_ruta).await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn borrar_o_reemplazar_el_token_invalida_una_emision_en_preparacion() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let (empresa_ruta, empresa_id, factura_id) = instalacion.con_token_y_borrador().await;

    let leida_en = instalacion.leida_en(factura_id).await;
    let (estado, _) = instalacion
        .pedir(
            instalacion.inicial,
            Method::PUT,
            &format!("{empresa_ruta}/matias-token"),
            Some(json!({ "token": "ficticio-dos", "environment": "sandbox" })),
        )
        .await;
    assert_eq!(estado, StatusCode::OK);
    let reserva = instalacion.reservar(empresa_id, factura_id, leida_en).await;
    assert!(matches!(reserva, ResultadoReserva::Desactualizada));

    let leida_en = instalacion.leida_en(factura_id).await;
    let (estado, _) = instalacion.borrar_token(&empresa_ruta).await;
    assert_eq!(estado, StatusCode::OK);
    let reserva = instalacion.reservar(empresa_id, factura_id, leida_en).await;
    assert!(matches!(reserva, ResultadoReserva::Desactualizada));
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn el_borrado_espera_a_la_reserva_en_curso_y_la_respeta() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let (empresa_ruta, empresa_id, factura_id) = instalacion.con_token_y_borrador().await;
    let leida_en = instalacion.leida_en(factura_id).await;

    let mut candado = instalacion.bases.admin.begin().await.expect("tx");
    sqlx::query("SELECT id FROM facturas WHERE id = $1 FOR UPDATE")
        .bind(factura_id)
        .execute(&mut *candado)
        .await
        .expect("bloquear fila");

    let reserva = instalacion.reservar(empresa_id, factura_id, leida_en);
    let borrado = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        instalacion.borrar_token(&empresa_ruta).await
    };
    let liberar = async {
        tokio::time::sleep(Duration::from_millis(800)).await;
        candado.commit().await.expect("liberar fila");
    };
    let (reserva, (estado, cuerpo), ()) = tokio::join!(reserva, borrado, liberar);

    assert!(matches!(reserva, ResultadoReserva::Reservada(_)));
    assert_eq!(estado, StatusCode::CONFLICT, "{cuerpo}");
    assert_eq!(cuerpo["code"], "invoices_in_flight");
    assert_eq!(instalacion.tokens_guardados().await, 1);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn reservar_y_borrar_a_la_vez_nunca_deja_una_factura_en_envio_sin_token() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let (empresa_ruta, empresa_id, _) = instalacion.con_token_y_borrador().await;
    for intento in 0..12 {
        let (estado, cuerpo) = instalacion
            .pedir(
                instalacion.inicial,
                Method::PUT,
                &format!("{empresa_ruta}/matias-token"),
                Some(json!({ "token": "ficticio-uno", "environment": "sandbox" })),
            )
            .await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        let factura_id = instalacion.crear_borrador(&empresa_ruta).await;
        let leida_en = instalacion.leida_en(factura_id).await;
        let reserva = instalacion.reservar(empresa_id, factura_id, leida_en);
        let borrado = async {
            tokio::time::sleep(Duration::from_micros(intento * 700)).await;
            instalacion.borrar_token(&empresa_ruta).await
        };
        let (reserva, (estado, cuerpo)) = tokio::join!(reserva, borrado);
        match reserva {
            ResultadoReserva::Reservada(_) => {
                assert_eq!(estado, StatusCode::CONFLICT, "{cuerpo}");
                assert_eq!(instalacion.tokens_guardados().await, 1);
                instalacion.marcar_estado(factura_id, "rejected").await;
            }
            ResultadoReserva::Desactualizada => {
                assert_eq!(estado, StatusCode::OK, "{cuerpo}");
                assert_eq!(instalacion.tokens_guardados().await, 0);
            }
            otro => panic!("reserva inesperada: {otro:?}"),
        }
    }
    instalacion.bases.eliminar().await;
}

impl Instalacion {
    async fn en_produccion(&self) -> (String, String) {
        let empresa_ruta = self.crear_empresa().await;
        let mut produccion = empresa();
        produccion["environment"] = json!("production");
        let (estado, cuerpo) = self
            .pedir(self.inicial, Method::PUT, &empresa_ruta, Some(produccion))
            .await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        let ruta_token = format!("{empresa_ruta}/matias-token");
        (empresa_ruta, ruta_token)
    }

    async fn guardar_de_produccion(&self, ruta: &str, token: &str) -> (StatusCode, Value) {
        let cuerpo = json!({ "token": token, "environment": "production" });
        self.pedir(self.inicial, Method::PUT, ruta, Some(cuerpo))
            .await
    }

    async fn secreto_cifrado(&self) -> Option<Vec<u8>> {
        sqlx::query_scalar("SELECT valor_cifrado FROM secretos_empresa")
            .fetch_optional(&self.bases.admin)
            .await
            .expect("secreto")
    }

    fn consultas_al_titular(&self) -> usize {
        self.proveedor
            .estado
            .contadores
            .nit_titular
            .load(Ordering::SeqCst)
    }
}

#[tokio::test]
async fn en_produccion_solo_se_guarda_un_token_verificado_del_mismo_nit() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let registros = capturar_logs();
    let (empresa_ruta, ruta) = instalacion.en_produccion().await;
    let proveedor = &instalacion.proveedor.estado;

    *proveedor.titular.lock().unwrap() = "800999888".to_owned();
    let (estado, cuerpo) = instalacion
        .guardar_de_produccion(&ruta, "ficticio-ajeno")
        .await;
    assert_eq!(estado, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(cuerpo["code"], "token_nit_mismatch");
    assert!(!cuerpo.to_string().contains("ficticio"));
    assert_eq!(instalacion.secreto_cifrado().await, None);

    *proveedor.titular.lock().unwrap() = "900123456".to_owned();
    let (estado, cuerpo) = instalacion
        .guardar_de_produccion(&ruta, "ficticio-propio")
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    let guardado = instalacion.secreto_cifrado().await;
    assert!(guardado.is_some());
    assert_eq!(
        proveedor.tokens_candidatos.lock().unwrap().last(),
        Some(&b"ficticio-propio".to_vec())
    );

    for (error, esperado, codigo) in [
        (
            ErrorProveedor::TokenInvalido,
            StatusCode::UNPROCESSABLE_ENTITY,
            "token_invalid",
        ),
        (
            ErrorProveedor::NoDisponible,
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
        ),
        (
            ErrorProveedor::RespuestaInvalida,
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
        ),
        (
            ErrorProveedor::Limite {
                retry_after_secs: Some(30),
            },
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
        ),
        (
            ErrorProveedor::ConfiguracionIncompleta("sin url"),
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
        ),
    ] {
        proveedor.fijar_titular_error(error);
        let (estado, cuerpo) = instalacion
            .guardar_de_produccion(&ruta, "ficticio-nuevo")
            .await;
        assert_eq!(estado, esperado, "{codigo}");
        assert_eq!(cuerpo["code"], codigo);
        assert_eq!(instalacion.secreto_cifrado().await, guardado);
    }

    let consultas = instalacion.consultas_al_titular();
    let facturador = instalacion.agregar(&empresa_ruta, "facturador").await;
    for (usuario, esperado) in [
        (facturador, StatusCode::FORBIDDEN),
        (Uuid::new_v4(), StatusCode::NOT_FOUND),
    ] {
        let cuerpo = json!({ "token": "ficticio-otro", "environment": "production" });
        let (estado, _) = instalacion
            .pedir(usuario, Method::PUT, &ruta, Some(cuerpo))
            .await;
        assert_eq!(estado, esperado);
    }
    assert_eq!(instalacion.consultas_al_titular(), consultas);

    let detalles: String =
        sqlx::query_scalar("SELECT string_agg(detalle::text, ' ') FROM auditoria")
            .fetch_one(&instalacion.bases.admin)
            .await
            .expect("detalles");
    assert!(!detalles.contains("ficticio"));
    assert!(registros.texto().contains("NIT distinto"));
    assert!(!registros.texto().contains("ficticio"));
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn en_produccion_el_nit_no_cambia_con_un_token_guardado() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let (empresa_ruta, ruta) = instalacion.en_produccion().await;
    let (estado, _) = instalacion
        .guardar_de_produccion(&ruta, "ficticio-propio")
        .await;
    assert_eq!(estado, StatusCode::OK);

    let mut otro_nit = empresa();
    otro_nit["environment"] = json!("production");
    otro_nit["nit"] = json!("900654321");
    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::PUT,
            &empresa_ruta,
            Some(otro_nit.clone()),
        )
        .await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "token_must_be_removed");

    let (estado, _) = instalacion.borrar_token(&empresa_ruta).await;
    assert_eq!(estado, StatusCode::OK);
    let (estado, _) = instalacion
        .pedir(
            instalacion.inicial,
            Method::PUT,
            &empresa_ruta,
            Some(otro_nit),
        )
        .await;
    assert_eq!(estado, StatusCode::OK);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn una_verificacion_de_otro_nit_no_sirve_al_guardar() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let (empresa_ruta, _) = instalacion.en_produccion().await;
    let empresa_id: Uuid = empresa_ruta
        .rsplit('/')
        .next()
        .expect("id")
        .parse()
        .expect("uuid");
    let repositorio = RepositorioAdministracion::nuevo(
        instalacion.bases.app.clone(),
        almacen_pruebas(&instalacion.bases),
    );
    for titular in [Some("800999888".to_owned()), None] {
        let nuevo =
            serde_json::from_value(json!({ "token": "ficticio", "environment": "production" }))
                .expect("token");
        let error = repositorio
            .guardar_token(empresa_id, instalacion.inicial, nuevo, titular)
            .await
            .expect_err("sin verificacion vigente");
        assert!(matches!(error, ErrorAdministracion::NitTokenDistinto));
    }
    assert_eq!(instalacion.secreto_cifrado().await, None);
    drop(repositorio);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn en_sandbox_el_token_se_guarda_sin_consultar_al_proveedor() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.con_token_y_borrador().await;
    assert_eq!(instalacion.consultas_al_titular(), 0);
    assert!(instalacion
        .proveedor
        .estado
        .tokens_candidatos
        .lock()
        .unwrap()
        .is_empty());
    instalacion.bases.eliminar().await;
}
