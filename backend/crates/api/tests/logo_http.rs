#![allow(dead_code)]

#[path = "../../../tests/imagenes/mod.rs"]
mod imagenes;
mod support;

use std::convert::Infallible;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::HttpBody;
use axum::http::{HeaderValue, StatusCode};
use coral_api::administracion::{Administracion, DecodificadorLogo};
use coral_domain::logo::TAMANO_MAXIMO_LOGO;
use coral_infra::administracion::RepositorioAdministracion;
use coral_infra::pruebas::{preparar_base_aislada, BaseAislada};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use futures_util::{stream, StreamExt};
use imagenes::{ilegibles, insertar, jpeg_de_tamano, png_con_texto, png_de_tamano, JPEG, PNG};
use jsonwebtoken::EncodingKey;
use reqwest::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_REQUEST_HEADERS, ACCESS_CONTROL_REQUEST_METHOD, CACHE_CONTROL,
    CONTENT_DISPOSITION, CONTENT_TYPE, ORIGIN, X_CONTENT_TYPE_OPTIONS,
};
use reqwest::{Method, RequestBuilder, Response};
use serde_json::{json, Value};
use support::{
    ahora_unix, crear_verificador_y_clave, estado_con_postgres, firmar_token, insertar_empresa,
    servir, url_base_de_pruebas, FabricaProveedorFalsa, ORIGEN_PERMITIDO,
};
use tokio::task::JoinHandle;
use uuid::Uuid;

const MARCA: &str = "MARCA-PRIVADA-DEL-LOGO";
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;

fn corruptos() -> Vec<(&'static str, Vec<u8>)> {
    let mut png_alterado = PNG.to_vec();
    png_alterado[PNG.len() / 2] ^= 0xFF;
    let mut casos = vec![
        ("solo la firma JPEG", b"\xff\xd8\xff".to_vec()),
        (
            "firma JPEG con texto",
            [b"\xff\xd8\xff\xe0\x00\x10JFIF\x00", MARCA.as_bytes()].concat(),
        ),
        ("JPEG truncado", JPEG[..JPEG.len() / 2].to_vec()),
        ("JPEG sin marcador final", JPEG[..JPEG.len() - 2].to_vec()),
        ("JPEG con datos sobrantes", [JPEG, b"x"].concat()),
        (
            "cabecera PNG con texto",
            [&PNG[..33], MARCA.as_bytes()].concat(),
        ),
        ("PNG truncado", PNG[..PNG.len() / 2].to_vec()),
        ("PNG sin fragmento final", PNG[..PNG.len() - 12].to_vec()),
        ("PNG con un byte alterado", png_alterado),
        ("PNG con datos intercalados", insertar(PNG, 33, b"x")),
        ("PNG con datos sobrantes", [PNG, b"x"].concat()),
    ];
    casos.extend(ilegibles());
    casos
}

fn cuerpo_sin_longitud(contenido: &[u8]) -> reqwest::Body {
    let partes: Vec<_> = contenido
        .chunks(64 * 1024)
        .map(|parte| Ok::<_, Infallible>(parte.to_vec()))
        .collect();
    let cuerpo = reqwest::Body::wrap_stream(stream::iter(partes));
    assert_eq!(cuerpo.size_hint().exact(), None);
    cuerpo
}

fn cuerpo_que_no_termina() -> reqwest::Body {
    let inicio = stream::iter([Ok::<_, Infallible>(PNG[..8].to_vec())]);
    reqwest::Body::wrap_stream(inicio.chain(stream::pending()))
}

type CrearImagen = fn(usize) -> Vec<u8>;

struct Escenario {
    base: String,
    servidor: JoinHandle<()>,
    cliente: reqwest::Client,
    clave: EncodingKey,
    admin: Uuid,
    facturador: Uuid,
    empresa_id: Uuid,
    bases: BaseAislada,
    decodificador: DecodificadorLogo,
}

async fn levantar(
    bases: &BaseAislada,
    bootstrap_admin_id: Option<Uuid>,
    decodificador_logo: DecodificadorLogo,
) -> (String, JoinHandle<()>, EncodingKey) {
    let (verificador, clave) = crear_verificador_y_clave();
    let mut estado = estado_con_postgres(
        verificador,
        bases.app.clone(),
        FabricaProveedorFalsa::nueva(),
    );
    let almacen =
        AlmacenSecretosPostgres::nuevo(bases.app.clone(), CifradorSecretos::desde_bytes([7; 32]));
    estado.administracion = Some(Administracion {
        repositorio: Arc::new(RepositorioAdministracion::nuevo(bases.app.clone(), almacen)),
        bootstrap_admin_id,
        decodificador_logo,
        casa_software: None,
    });
    let origenes = vec![HeaderValue::from_static(ORIGEN_PERMITIDO)];
    let (base, servidor) = servir(estado, origenes).await;
    (base, servidor, clave)
}

impl Escenario {
    async fn nuevo() -> Option<Self> {
        Self::con_decodificador(DecodificadorLogo::default()).await
    }

    async fn con_decodificador(decodificador: DecodificadorLogo) -> Option<Self> {
        let bases = preparar_base_aislada(&url_base_de_pruebas()?).await;
        let (admin, facturador, empresa_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        insertar_empresa(&bases.app, empresa_id, "900123456", admin, "admin").await;
        sqlx::query(
            "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol)
             VALUES ($1, $2, 'facturador')",
        )
        .bind(empresa_id)
        .bind(facturador)
        .execute(&bases.admin)
        .await
        .expect("facturador");
        let (base, servidor, clave) = levantar(&bases, None, decodificador.clone()).await;
        Some(Self {
            base,
            servidor,
            cliente: reqwest::Client::new(),
            clave,
            admin,
            facturador,
            empresa_id,
            bases,
            decodificador,
        })
    }

    async fn reiniciar_backend(&mut self) {
        self.servidor.abort();
        (self.base, self.servidor, self.clave) =
            levantar(&self.bases, None, self.decodificador.clone()).await;
    }

    fn solicitud(&self, usuario: Uuid, metodo: Method, ruta: &str) -> RequestBuilder {
        let token = firmar_token(&self.clave, usuario, None, ahora_unix() + 600);
        self.cliente
            .request(metodo, format!("{}{ruta}", self.base))
            .bearer_auth(token)
    }

    fn ruta_empresa(&self) -> String {
        format!("/companies/{}", self.empresa_id)
    }

    fn ruta_logo(&self) -> String {
        format!("{}/logo", self.ruta_empresa())
    }

    async fn subir(&self, contenido: impl Into<reqwest::Body>, mime: &str) -> (StatusCode, Value) {
        let respuesta = self
            .solicitud(self.admin, Method::PUT, &self.ruta_logo())
            .header(CONTENT_TYPE, mime)
            .body(contenido)
            .send()
            .await
            .expect("subir logo");
        estado_y_json(respuesta).await
    }

    async fn leer(&self) -> Response {
        self.solicitud(self.admin, Method::GET, &self.ruta_logo())
            .send()
            .await
            .expect("leer logo")
    }

    async fn borrar(&self) -> StatusCode {
        self.solicitud(self.admin, Method::DELETE, &self.ruta_logo())
            .send()
            .await
            .expect("borrar logo")
            .status()
    }

    async fn exigir_logo(&self, contenido: &[u8], mime: &str) {
        let respuesta = self.leer().await;
        assert_eq!(respuesta.status(), StatusCode::OK);
        assert_eq!(respuesta.headers()[CONTENT_TYPE], mime);
        assert_eq!(respuesta.headers()[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(respuesta.headers()[CACHE_CONTROL], "private, no-store");
        assert!(respuesta.bytes().await.expect("contenido") == contenido);
    }

    async fn exigir_sin_logo(&self) {
        let (estado, cuerpo) = estado_y_json(self.leer().await).await;
        assert_eq!(estado, StatusCode::NOT_FOUND);
        assert_eq!(cuerpo["code"], "logo_not_found");
    }

    async fn auditoria(&self) -> Vec<(String, Value)> {
        let filas: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
            "SELECT empresa_id, actor_id, actor_tipo, accion, detalle::text
             FROM auditoria ORDER BY created_at",
        )
        .fetch_all(&self.bases.admin)
        .await
        .expect("auditoria");
        filas
            .into_iter()
            .map(|(empresa_id, actor_id, actor_tipo, accion, detalle)| {
                assert_eq!(empresa_id, self.empresa_id);
                assert_eq!(actor_id, self.admin);
                assert_eq!(actor_tipo, "usuario");
                (accion, serde_json::from_str(&detalle).expect("detalle"))
            })
            .collect()
    }

    async fn acciones_auditadas(&self) -> Vec<String> {
        self.auditoria()
            .await
            .into_iter()
            .map(|(accion, _)| accion)
            .collect()
    }

    async fn terminar(self) {
        self.servidor.abort();
        self.bases.eliminar().await;
    }
}

async fn estado_y_json(respuesta: Response) -> (StatusCode, Value) {
    let estado = respuesta.status();
    (estado, respuesta.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn subir_leer_reemplazar_y_borrar_persiste_y_queda_auditado() {
    let Some(mut escenario) = Escenario::nuevo().await else {
        return;
    };
    escenario.exigir_sin_logo().await;

    let png = PNG.to_vec();
    let (estado, cuerpo) = escenario.subir(png.clone(), "image/png").await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    assert_eq!(cuerpo["mime_type"], "image/png");
    assert_eq!(cuerpo["size_bytes"], png.len());
    assert!(cuerpo["updated_at"].is_string());
    escenario.exigir_logo(&png, "image/png").await;
    escenario.reiniciar_backend().await;
    escenario.exigir_logo(&png, "image/png").await;

    let jpeg = JPEG.to_vec();
    let (estado, cuerpo) = escenario.subir(jpeg.clone(), "image/jpeg").await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    escenario.reiniciar_backend().await;
    escenario.exigir_logo(&jpeg, "image/jpeg").await;

    assert_eq!(escenario.borrar().await, StatusCode::NO_CONTENT);
    escenario.exigir_sin_logo().await;
    assert_eq!(escenario.borrar().await, StatusCode::NO_CONTENT);
    escenario.reiniciar_backend().await;
    escenario.exigir_sin_logo().await;

    let detalle_png = json!({ "mime_type": "image/png", "size_bytes": png.len() });
    let detalle_jpeg = json!({ "mime_type": "image/jpeg", "size_bytes": jpeg.len() });
    assert_eq!(
        escenario.auditoria().await,
        [
            ("logo.guardado".to_owned(), detalle_png.clone()),
            ("logo.consultado".to_owned(), detalle_png.clone()),
            ("logo.consultado".to_owned(), detalle_png),
            ("logo.reemplazado".to_owned(), detalle_jpeg.clone()),
            ("logo.consultado".to_owned(), detalle_jpeg.clone()),
            ("logo.eliminado".to_owned(), detalle_jpeg),
        ]
    );
    escenario.terminar().await;
}

#[tokio::test]
async fn el_mime_sale_del_contenido_y_no_del_declarado() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let jpeg = JPEG.to_vec();
    let (estado, cuerpo) = escenario.subir(jpeg.clone(), "image/svg+xml").await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    escenario.exigir_logo(&jpeg, "image/jpeg").await;
    escenario.terminar().await;
}

#[tokio::test]
async fn el_tamano_exacto_se_acepta_y_el_excedido_responde_413_sin_reemplazar() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let casos: [(CrearImagen, &str); 2] =
        [(jpeg_de_tamano, "image/jpeg"), (png_de_tamano, "image/png")];
    for (crear, mime) in casos {
        let exacto = crear(TAMANO_MAXIMO_LOGO);
        assert_eq!(exacto.len(), TAMANO_MAXIMO_LOGO);
        let (estado, cuerpo) = escenario.subir(exacto.clone(), mime).await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        escenario.exigir_logo(&exacto, mime).await;

        for tamano in [TAMANO_MAXIMO_LOGO + 1, 8 * TAMANO_MAXIMO_LOGO] {
            let excedido = crear(tamano);
            let (estado, cuerpo) = escenario.subir(excedido, mime).await;
            assert_eq!(estado, StatusCode::PAYLOAD_TOO_LARGE);
            assert_eq!(cuerpo["code"], "logo_too_large");
            assert!(cuerpo["detail"].is_string());
            escenario.exigir_logo(&exacto, mime).await;
        }
    }
    escenario.terminar().await;
}

#[tokio::test]
async fn el_limite_se_aplica_aunque_no_se_declare_la_longitud() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let exacto = png_de_tamano(TAMANO_MAXIMO_LOGO);
    let (estado, cuerpo) = escenario
        .subir(cuerpo_sin_longitud(&exacto), "image/png")
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    let excedido = png_de_tamano(TAMANO_MAXIMO_LOGO + 1);
    let (estado, cuerpo) = escenario
        .subir(cuerpo_sin_longitud(&excedido), "image/png")
        .await;
    assert_eq!(estado, StatusCode::PAYLOAD_TOO_LARGE, "{cuerpo}");
    assert_eq!(cuerpo["code"], "logo_too_large");
    escenario.exigir_logo(&exacto, "image/png").await;
    assert_eq!(
        escenario.acciones_auditadas().await,
        ["logo.guardado", "logo.consultado"]
    );
    escenario.terminar().await;
}

#[tokio::test]
async fn un_archivo_corrupto_no_reemplaza_el_logo_ni_se_audita() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    for (caso, contenido) in corruptos() {
        let (estado, cuerpo) = escenario.subir(contenido, "image/png").await;
        assert_eq!(estado, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{caso}");
        assert_eq!(cuerpo["code"], "logo_format_not_allowed", "{caso}");
    }
    escenario.exigir_sin_logo().await;
    assert!(escenario.auditoria().await.is_empty());

    escenario.subir(PNG, "image/png").await;
    let mut esperadas = vec!["logo.guardado"];
    for (caso, contenido) in corruptos() {
        let (estado, cuerpo) = escenario.subir(contenido, "image/png").await;
        assert_eq!(estado, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{caso}");
        assert_eq!(cuerpo["code"], "logo_format_not_allowed", "{caso}");
        escenario.exigir_logo(PNG, "image/png").await;
        esperadas.push("logo.consultado");
        assert_eq!(escenario.acciones_auditadas().await, esperadas, "{caso}");
    }
    escenario.terminar().await;
}

#[tokio::test]
async fn una_subida_invalida_no_reemplaza_el_logo_anterior() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let vigente = PNG.to_vec();
    escenario.subir(vigente.clone(), "image/png").await;
    let casos: [(&[u8], &str, StatusCode, &str); 5] = [
        (
            b"",
            "image/png",
            StatusCode::UNPROCESSABLE_ENTITY,
            "logo_empty",
        ),
        (
            b"esto no es una imagen",
            "image/png",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "logo_format_not_allowed",
        ),
        (
            SVG.as_bytes(),
            "image/svg+xml",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "logo_format_not_allowed",
        ),
        (
            SVG.as_bytes(),
            "image/png",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "logo_format_not_allowed",
        ),
        (
            b"GIF89a",
            "image/gif",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "logo_format_not_allowed",
        ),
    ];
    for (contenido, mime, esperado, codigo) in casos {
        let respuesta = escenario
            .solicitud(escenario.admin, Method::PUT, &escenario.ruta_logo())
            .header(CONTENT_TYPE, mime)
            .header(CONTENT_DISPOSITION, "attachment; filename=\"logo.png\"")
            .body(contenido.to_vec())
            .send()
            .await
            .expect("subir invalido");
        let (estado, cuerpo) = estado_y_json(respuesta).await;
        assert_eq!(estado, esperado, "{mime}: {cuerpo}");
        assert_eq!(cuerpo["code"], codigo);
        escenario.exigir_logo(&vigente, "image/png").await;
    }
    let acciones = escenario.acciones_auditadas().await;
    assert_eq!(acciones[0], "logo.guardado");
    assert!(acciones[1..]
        .iter()
        .all(|accion| accion == "logo.consultado"));
    escenario.terminar().await;
}

#[tokio::test]
async fn solo_el_admin_de_la_empresa_accede_al_logo() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let vigente = PNG.to_vec();
    escenario.subir(vigente.clone(), "image/png").await;
    let admin_ajeno = Uuid::new_v4();
    let otra_empresa = Uuid::new_v4();
    insertar_empresa(
        &escenario.bases.app,
        otra_empresa,
        "900654321",
        admin_ajeno,
        "admin",
    )
    .await;

    let super_admin = Uuid::new_v4();
    sqlx::query("INSERT INTO administradores_plataforma (usuario_id) VALUES ($1)")
        .bind(super_admin)
        .execute(&escenario.bases.admin)
        .await
        .expect("super-admin sin membresia");
    let admin_desactivado = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol, activo)
         VALUES ($1, $2, 'admin', false)",
    )
    .bind(escenario.empresa_id)
    .bind(admin_desactivado)
    .execute(&escenario.bases.admin)
    .await
    .expect("admin desactivado");

    for metodo in [Method::GET, Method::PUT, Method::DELETE] {
        for (usuario, esperado, codigo) in [
            (escenario.facturador, StatusCode::FORBIDDEN, "forbidden"),
            (admin_ajeno, StatusCode::NOT_FOUND, "not_found"),
            (super_admin, StatusCode::NOT_FOUND, "not_found"),
            (admin_desactivado, StatusCode::NOT_FOUND, "not_found"),
            (Uuid::new_v4(), StatusCode::NOT_FOUND, "not_found"),
        ] {
            let respuesta = escenario
                .solicitud(usuario, metodo.clone(), &escenario.ruta_logo())
                .body(JPEG)
                .send()
                .await
                .expect("acceso ajeno");
            let (estado, cuerpo) = estado_y_json(respuesta).await;
            assert_eq!(estado, esperado, "{metodo}: {cuerpo}");
            assert_eq!(cuerpo["code"], codigo);
        }
        let sin_sesion = escenario
            .cliente
            .request(
                metodo.clone(),
                format!("{}{}", escenario.base, escenario.ruta_logo()),
            )
            .body(JPEG)
            .send()
            .await
            .expect("sin sesion");
        let (estado, cuerpo) = estado_y_json(sin_sesion).await;
        assert_eq!(estado, StatusCode::UNAUTHORIZED, "{metodo}: {cuerpo}");
        assert_eq!(cuerpo["code"], "unauthenticated");
    }

    escenario.exigir_logo(&vigente, "image/png").await;
    let respuesta = escenario
        .solicitud(
            admin_ajeno,
            Method::GET,
            &format!("/companies/{otra_empresa}/logo"),
        )
        .send()
        .await
        .expect("logo de la otra empresa");
    let (estado, cuerpo) = estado_y_json(respuesta).await;
    assert_eq!(estado, StatusCode::NOT_FOUND);
    assert_eq!(cuerpo["code"], "logo_not_found");
    assert_eq!(
        escenario.acciones_auditadas().await,
        ["logo.guardado", "logo.consultado"]
    );
    escenario.terminar().await;
}

impl Escenario {
    async fn subir_sin_terminar(&self, usuario: Uuid, ruta: &str) -> (StatusCode, Value) {
        let solicitud = self
            .solicitud(usuario, Method::PUT, ruta)
            .body(cuerpo_que_no_termina())
            .send();
        let respuesta = tokio::time::timeout(Duration::from_secs(10), solicitud)
            .await
            .expect("la respuesta no debe esperar el cuerpo")
            .expect("subida sin terminar");
        estado_y_json(respuesta).await
    }
}

#[tokio::test]
async fn la_empresa_y_el_permiso_se_validan_sin_leer_el_cuerpo_ni_pedir_turno() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let turno = escenario.decodificador.reservar().expect("turno libre");
    let ruta = escenario.ruta_logo();
    for (usuario, ruta, esperado, codigo) in [
        (
            escenario.admin,
            "/companies/no-es-uuid/logo",
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            escenario.facturador,
            ruta.as_str(),
            StatusCode::FORBIDDEN,
            "forbidden",
        ),
        (
            Uuid::new_v4(),
            ruta.as_str(),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
    ] {
        let (estado, cuerpo) = escenario.subir_sin_terminar(usuario, ruta).await;
        assert_eq!(estado, esperado, "{cuerpo}");
        assert_eq!(cuerpo["code"], codigo);
    }
    drop(turno);
    escenario.exigir_sin_logo().await;
    assert!(escenario.auditoria().await.is_empty());
    escenario.terminar().await;
}

#[tokio::test]
async fn con_el_decodificador_ocupado_responde_429_sin_leer_el_cuerpo() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let turno = escenario.decodificador.reservar().expect("turno libre");
    let (estado, cuerpo) = escenario
        .subir_sin_terminar(escenario.admin, &escenario.ruta_logo())
        .await;
    assert_eq!(estado, StatusCode::TOO_MANY_REQUESTS, "{cuerpo}");
    assert_eq!(cuerpo["code"], "logo_busy");
    escenario.exigir_sin_logo().await;
    drop(turno);

    let (estado, cuerpo) = escenario.subir(PNG, "image/png").await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    escenario.exigir_logo(PNG, "image/png").await;
    escenario.terminar().await;
}

#[tokio::test]
async fn una_subida_que_no_termina_libera_el_turno() {
    let decodificador = DecodificadorLogo::con_limite_de_lectura(Duration::from_millis(300));
    let Some(escenario) = Escenario::con_decodificador(decodificador).await else {
        return;
    };
    let (estado, cuerpo) = escenario
        .subir_sin_terminar(escenario.admin, &escenario.ruta_logo())
        .await;
    assert_eq!(estado, StatusCode::REQUEST_TIMEOUT, "{cuerpo}");
    assert_eq!(cuerpo["code"], "logo_upload_timeout");
    assert!(escenario.decodificador.reservar().is_some());
    escenario.exigir_sin_logo().await;
    escenario.terminar().await;
}

#[tokio::test]
async fn editar_la_empresa_conserva_el_logo_y_el_logo_no_toca_logo_url() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let url = "https://logos.ejemplo.test/anterior.png";
    sqlx::query("UPDATE empresas SET logo_url = $1")
        .bind(url)
        .execute(&escenario.bases.admin)
        .await
        .expect("logo_url anterior");
    let png = PNG.to_vec();
    escenario.subir(png.clone(), "image/png").await;

    let respuesta = escenario
        .solicitud(escenario.admin, Method::GET, &escenario.ruta_empresa())
        .send()
        .await
        .expect("consultar empresa");
    let (_, mut empresa) = estado_y_json(respuesta).await;
    assert_eq!(empresa["logo_url"], url);
    empresa.as_object_mut().expect("empresa").remove("id");
    empresa["legal_name"] = json!("Nombre Nuevo SAS");
    empresa["dv"] = json!("8");
    let respuesta = escenario
        .solicitud(escenario.admin, Method::PUT, &escenario.ruta_empresa())
        .json(&empresa)
        .send()
        .await
        .expect("editar empresa");
    let (estado, cuerpo) = estado_y_json(respuesta).await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    assert_eq!(cuerpo["legal_name"], "Nombre Nuevo SAS");
    assert_eq!(cuerpo["logo_url"], url);
    escenario.exigir_logo(&png, "image/png").await;

    assert_eq!(escenario.borrar().await, StatusCode::NO_CONTENT);
    let guardada: Option<String> = sqlx::query_scalar("SELECT logo_url FROM empresas")
        .fetch_one(&escenario.bases.admin)
        .await
        .expect("logo_url");
    assert_eq!(guardada.as_deref(), Some(url));
    escenario.terminar().await;
}

#[tokio::test]
async fn el_preflight_del_logo_solo_autoriza_el_origen_configurado() {
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let url = format!("{}{}", escenario.base, escenario.ruta_logo());
    for (origen, esperado) in [
        (ORIGEN_PERMITIDO, Some(ORIGEN_PERMITIDO)),
        ("https://ajeno.ejemplo.test", None),
    ] {
        for metodo in ["GET", "PUT", "DELETE"] {
            let respuesta = escenario
                .cliente
                .request(Method::OPTIONS, &url)
                .header(ORIGIN, origen)
                .header(ACCESS_CONTROL_REQUEST_METHOD, metodo)
                .header(
                    ACCESS_CONTROL_REQUEST_HEADERS,
                    "authorization, content-type",
                )
                .send()
                .await
                .expect("preflight");
            let cabecera = |nombre| {
                respuesta
                    .headers()
                    .get(nombre)
                    .map(|valor: &HeaderValue| valor.to_str().expect("cabecera").to_lowercase())
            };
            assert_eq!(
                cabecera(ACCESS_CONTROL_ALLOW_ORIGIN).as_deref(),
                esperado,
                "{origen} {metodo}"
            );
            if esperado.is_some() {
                let metodos = cabecera(ACCESS_CONTROL_ALLOW_METHODS).expect("metodos");
                assert!(metodos.contains(&metodo.to_lowercase()));
                let permitidas = cabecera(ACCESS_CONTROL_ALLOW_HEADERS).expect("cabeceras");
                assert!(permitidas.contains("authorization"));
                assert!(permitidas.contains("content-type"));
            }
        }
    }
    escenario.terminar().await;
}

async fn exigir_cors(respuesta: Response, esperado: StatusCode) -> Response {
    assert_eq!(respuesta.status(), esperado);
    assert_eq!(
        respuesta.headers()[ACCESS_CONTROL_ALLOW_ORIGIN],
        ORIGEN_PERMITIDO
    );
    respuesta
}

#[tokio::test]
async fn crear_la_empresa_y_luego_subir_el_logo_funciona_desde_otro_origen() {
    let Some(url_base) = url_base_de_pruebas() else {
        return;
    };
    let bases = preparar_base_aislada(&url_base).await;
    let admin = Uuid::new_v4();
    let (base, servidor, clave) = levantar(&bases, Some(admin), DecodificadorLogo::default()).await;
    let cliente = reqwest::Client::new();
    let token = firmar_token(&clave, admin, None, ahora_unix() + 600);
    let solicitud = |metodo: Method, ruta: &str| {
        cliente
            .request(metodo, format!("{base}{ruta}"))
            .bearer_auth(&token)
            .header(ORIGIN, ORIGEN_PERMITIDO)
    };

    let creada = solicitud(Method::POST, "/companies")
        .json(&json!({
            "nit": "900123456",
            "dv": "8",
            "legal_name": "Empresa Ficticia SAS"
        }))
        .send()
        .await
        .expect("crear empresa");
    let creada = exigir_cors(creada, StatusCode::CREATED).await;
    let empresa: Value = creada.json().await.expect("empresa");
    let ruta_logo = format!("/companies/{}/logo", empresa["id"].as_str().expect("id"));

    let subir = |contenido: Vec<u8>| {
        solicitud(Method::PUT, &ruta_logo)
            .header(CONTENT_TYPE, "image/png")
            .body(contenido)
            .send()
    };
    let leer = || solicitud(Method::GET, &ruta_logo).send();

    let ausente = leer().await.expect("logo ausente");
    exigir_cors(ausente, StatusCode::NOT_FOUND).await;
    let rechazado = subir(b"no es una imagen".to_vec())
        .await
        .expect("logo rechazado");
    exigir_cors(rechazado, StatusCode::UNSUPPORTED_MEDIA_TYPE).await;
    let excedido = subir(png_de_tamano(TAMANO_MAXIMO_LOGO + 1))
        .await
        .expect("logo excedido");
    exigir_cors(excedido, StatusCode::PAYLOAD_TOO_LARGE).await;

    let subido = subir(PNG.to_vec()).await.expect("subir logo");
    exigir_cors(subido, StatusCode::OK).await;
    let leido = exigir_cors(leer().await.expect("leer logo"), StatusCode::OK).await;
    assert_eq!(leido.headers()[CONTENT_TYPE], "image/png");
    assert_eq!(leido.bytes().await.expect("contenido"), PNG);

    let borrado = solicitud(Method::DELETE, &ruta_logo)
        .send()
        .await
        .expect("borrar logo");
    exigir_cors(borrado, StatusCode::NO_CONTENT).await;
    let empresas: i64 = sqlx::query_scalar("SELECT count(*) FROM empresas")
        .fetch_one(&bases.admin)
        .await
        .expect("conteo");
    assert_eq!(empresas, 1);
    servidor.abort();
    bases.eliminar().await;
}

#[derive(Clone, Default)]
struct Registros(Arc<Mutex<Vec<u8>>>);

impl Write for Registros {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("registros").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn los_logs_y_la_auditoria_no_contienen_la_imagen() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter("trace")
        .try_init();
    let registros = Registros::default();
    let escritor = registros.clone();
    let suscriptor = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || escritor.clone())
        .with_env_filter("trace")
        .finish();
    let _guarda = tracing::subscriber::set_default(suscriptor);
    let Some(escenario) = Escenario::nuevo().await else {
        return;
    };
    let invalida = format!("texto {MARCA}").into_bytes();
    let marcada = png_con_texto(MARCA);
    let (estado, cuerpo) = escenario.subir(marcada.clone(), "image/png").await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    escenario.subir(invalida, "image/png").await;
    escenario.exigir_logo(&marcada, "image/png").await;
    escenario.borrar().await;

    let logs = String::from_utf8_lossy(&registros.0.lock().expect("registros")).into_owned();
    for operacion in ["guardar_logo", "consultar_logo", "eliminar_logo"] {
        let completo = logs.lines().any(|linea| {
            linea.contains(&format!("operacion=\"{operacion}\""))
                && linea.contains("tipo_mime=\"image/png\"")
                && linea.contains(&format!("tamano_bytes={}", marcada.len()))
        });
        assert!(completo, "falta el log con tipo y tamano de {operacion}");
    }
    let auditoria = format!("{:?}", escenario.auditoria().await);
    let en_decimal = MARCA
        .bytes()
        .map(|byte| byte.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let en_hexadecimal = MARCA
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .concat();
    for texto in [&logs, &auditoria] {
        assert!(!texto.contains(MARCA));
        assert!(!texto.contains(&en_decimal));
        assert!(!texto.to_lowercase().contains(&en_hexadecimal));
    }
    escenario.terminar().await;
}
