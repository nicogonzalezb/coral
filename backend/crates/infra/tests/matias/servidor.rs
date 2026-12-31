use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::{Request, State};
use axum::http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use axum::response::Response;
use axum::Router;
use coral_infra::facturacion::matias::{
    CacheCatalogosMatias, ClienteCatalogosPublicosMatias, ClienteMatias, LimitadorMatias,
    TokenMatias,
};
use futures_util::stream;
use tokio::net::TcpListener;

use super::logs::captura_global;
use super::TOKEN_FALSO;

const LIMITE_CUERPO: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeticionRegistrada {
    pub metodo: String,
    pub ruta: String,
    pub consulta: Option<String>,
    pub autorizacion: Option<String>,
    pub accept: Option<String>,
    pub content_type: Option<String>,
    pub cuerpo: String,
}

#[derive(Clone)]
pub struct Respuesta {
    estado: u16,
    cuerpo: String,
    cabeceras: Vec<(String, String)>,
    cortada: bool,
    chunks: Option<Vec<Vec<u8>>>,
    retraso: Option<Duration>,
}

impl Respuesta {
    pub fn ok(cuerpo: &str) -> Self {
        Self::estado(200, cuerpo)
    }

    pub fn estado(estado: u16, cuerpo: &str) -> Self {
        Self {
            estado,
            cuerpo: cuerpo.to_owned(),
            cabeceras: Vec::new(),
            cortada: false,
            chunks: None,
            retraso: None,
        }
    }

    pub fn con_retraso(mut self, retraso: Duration) -> Self {
        self.retraso = Some(retraso);
        self
    }

    pub fn con_corte(mut self) -> Self {
        self.cortada = true;
        self
    }

    pub fn con_chunked(mut self, chunks: Vec<Vec<u8>>) -> Self {
        self.chunks = Some(chunks);
        self
    }

    pub fn con_cabecera(mut self, nombre: &str, valor: &str) -> Self {
        self.cabeceras.push((nombre.to_owned(), valor.to_owned()));
        self
    }

    fn a_respuesta_http(self) -> Response {
        let cuerpo = if self.cortada {
            Body::from_stream(stream::once(async {
                Err::<Bytes, io::Error>(io::Error::other("corte simulado"))
            }))
        } else if let Some(chunks) = self.chunks {
            Body::from_stream(stream::iter(
                chunks
                    .into_iter()
                    .map(|bloque| Ok::<Bytes, io::Error>(Bytes::from(bloque))),
            ))
        } else {
            Body::from(self.cuerpo)
        };
        let mut constructor = Response::builder()
            .status(self.estado)
            .header(CONTENT_TYPE, "application/json");
        for (nombre, valor) in self.cabeceras {
            constructor = constructor.header(nombre, valor);
        }
        constructor.body(cuerpo).expect("respuesta de mock válida")
    }
}

#[derive(Default)]
struct Interior {
    colas: HashMap<String, VecDeque<Respuesta>>,
    registro: Vec<PeticionRegistrada>,
}

type Compartido = Arc<Mutex<Interior>>;

pub struct MockMatias {
    url_base: String,
    compartido: Compartido,
}

fn clave(metodo: &str, ruta: &str) -> String {
    format!("{metodo} {ruta}")
}

impl MockMatias {
    pub async fn iniciar() -> Self {
        captura_global();
        let escucha = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind del mock Matias");
        let direccion = escucha.local_addr().expect("dirección del mock");
        let compartido: Compartido = Arc::default();
        let app = Router::new()
            .fallback(atender)
            .with_state(compartido.clone());
        tokio::spawn(async move {
            axum::serve(escucha, app).await.expect("servir mock Matias");
        });
        Self {
            url_base: format!("http://{direccion}"),
            compartido,
        }
    }

    pub fn cliente(&self, empresa_id: uuid::Uuid) -> ClienteMatias {
        self.cliente_config(empresa_id, None)
    }

    pub fn cliente_config(
        &self,
        empresa_id: uuid::Uuid,
        client_uuid: Option<String>,
    ) -> ClienteMatias {
        let token = TokenMatias::nuevo(TOKEN_FALSO).expect("token falso válido");
        let limitador = LimitadorMatias::nuevo();
        let catalogos = Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default()));
        ClienteMatias::con_url_para_pruebas_config(
            &self.url_base,
            empresa_id,
            token,
            limitador,
            catalogos,
            client_uuid,
            Duration::from_millis(300),
        )
        .expect("cliente contra mock")
    }

    pub fn cliente_con_timeout(&self, empresa_id: uuid::Uuid, timeout: Duration) -> ClienteMatias {
        self.cliente(empresa_id)
            .con_timeout_para_pruebas(timeout)
            .expect("cliente con timeout")
    }

    pub fn cliente_con_ambiente(
        &self,
        empresa_id: uuid::Uuid,
        ambiente: coral_domain::Ambiente,
    ) -> ClienteMatias {
        self.cliente(empresa_id).con_ambiente_para_pruebas(ambiente)
    }

    pub fn cliente_con_cache(
        &self,
        empresa_id: uuid::Uuid,
        ambiente: coral_domain::Ambiente,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
    ) -> ClienteMatias {
        let token = TokenMatias::nuevo(TOKEN_FALSO).expect("token falso válido");
        let limitador = LimitadorMatias::nuevo();
        ClienteMatias::con_url_para_pruebas_config(
            &self.url_base,
            empresa_id,
            token,
            limitador,
            catalogos,
            None,
            Duration::from_millis(300),
        )
        .expect("cliente contra mock")
        .con_ambiente_para_pruebas(ambiente)
    }

    pub fn cliente_catalogos_publicos(
        &self,
        ambiente: coral_domain::Ambiente,
    ) -> ClienteCatalogosPublicosMatias {
        let catalogos = Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default()));
        self.cliente_catalogos_publicos_con_cache(ambiente, catalogos)
    }

    pub fn cliente_catalogos_publicos_con_cache(
        &self,
        ambiente: coral_domain::Ambiente,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
    ) -> ClienteCatalogosPublicosMatias {
        let limitador = LimitadorMatias::nuevo();
        ClienteCatalogosPublicosMatias::con_url_para_pruebas(
            &self.url_base,
            ambiente,
            limitador,
            catalogos,
            Duration::from_millis(300),
        )
        .expect("cliente de catálogos públicos contra mock")
    }

    #[allow(dead_code)]
    pub fn url_base(&self) -> String {
        self.url_base.clone()
    }

    pub fn responder(&self, metodo: &str, ruta: &str, respuesta: Respuesta) {
        let mut interior = self.compartido.lock().expect("bloqueo del mock");
        interior
            .colas
            .entry(clave(metodo, ruta))
            .or_default()
            .push_back(respuesta);
    }

    pub fn peticiones(&self) -> Vec<PeticionRegistrada> {
        self.compartido
            .lock()
            .expect("bloqueo del mock")
            .registro
            .clone()
    }

    pub fn peticiones_de(&self, metodo: &str, ruta: &str) -> Vec<PeticionRegistrada> {
        self.peticiones()
            .into_iter()
            .filter(|p| p.metodo == metodo && p.ruta == ruta)
            .collect()
    }

    pub fn llamadas(&self, metodo: &str, ruta: &str) -> usize {
        self.peticiones_de(metodo, ruta).len()
    }

    pub fn cuantas(&self, metodo: &str) -> usize {
        self.peticiones()
            .iter()
            .filter(|p| p.metodo == metodo)
            .count()
    }
}

pub async fn contador_secundario() -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_tarea = hits.clone();
    let escucha = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind servidor secundario");
    let direccion = escucha.local_addr().expect("dirección secundaria");
    let app = Router::new().fallback(move |_req: Request| {
        let contador = hits_tarea.clone();
        async move {
            contador.fetch_add(1, Ordering::SeqCst);
            Response::builder()
                .status(200)
                .body(Body::from("ok"))
                .expect("respuesta secundaria")
        }
    });
    tokio::spawn(async move {
        axum::serve(escucha, app).await.expect("servir secundario");
    });
    (format!("http://{direccion}"), hits)
}

async fn atender(State(compartido): State<Compartido>, peticion: Request) -> Response {
    let (partes, cuerpo) = peticion.into_parts();
    let bytes = to_bytes(cuerpo, LIMITE_CUERPO).await.unwrap_or_default();
    let registrada = PeticionRegistrada {
        metodo: partes.method.to_string(),
        ruta: partes.uri.path().to_owned(),
        consulta: partes.uri.query().map(str::to_owned),
        autorizacion: partes
            .headers
            .get(AUTHORIZATION)
            .and_then(|valor| valor.to_str().ok())
            .map(str::to_owned),
        accept: partes
            .headers
            .get(ACCEPT)
            .and_then(|valor| valor.to_str().ok())
            .map(str::to_owned),
        content_type: partes
            .headers
            .get(CONTENT_TYPE)
            .and_then(|valor| valor.to_str().ok())
            .map(str::to_owned),
        cuerpo: String::from_utf8_lossy(&bytes).into_owned(),
    };
    let respuesta = sacar_respuesta(&compartido, &registrada);
    if let Some(retraso) = respuesta.retraso {
        tokio::time::sleep(retraso).await;
    }
    respuesta.a_respuesta_http()
}

fn sacar_respuesta(compartido: &Compartido, registrada: &PeticionRegistrada) -> Respuesta {
    let mut interior = compartido.lock().expect("bloqueo del mock");
    let clave_req = clave(&registrada.metodo, &registrada.ruta);
    let siguiente = interior
        .colas
        .get_mut(&clave_req)
        .and_then(VecDeque::pop_front)
        .unwrap_or_else(|| Respuesta::estado(500, r#"{"sin_respuesta":true}"#));
    interior.registro.push(registrada.clone());
    siguiente
}
