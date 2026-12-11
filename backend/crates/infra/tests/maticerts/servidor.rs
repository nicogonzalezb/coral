use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::response::Response;
use axum::Router;
use coral_infra::maticerts::{ClienteMaticerts, TokenMaticerts};
use futures_util::stream;
use tokio::net::TcpListener;

use super::logs::captura_global;
use super::TOKEN_FALSO;

pub const PREFIJO: &str = "/api/v1";
const LIMITE_CUERPO: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeticionRegistrada {
    pub metodo: String,
    pub ruta: String,
    pub consulta: Option<String>,
    pub autorizacion: Option<String>,
    pub cuerpo: String,
}

#[derive(Clone)]
pub struct Respuesta {
    estado: u16,
    cuerpo: String,
    cabeceras: Vec<(String, String)>,
    cortada: bool,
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
            retraso: None,
        }
    }

    pub fn cortada() -> Self {
        Self {
            cortada: true,
            ..Self::estado(200, "")
        }
    }

    pub fn con_retraso(mut self, retraso: Duration) -> Self {
        self.retraso = Some(retraso);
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
        } else {
            Body::from(self.cuerpo)
        };
        let mut constructor = Response::builder()
            .status(self.estado)
            .header(CONTENT_TYPE, "application/json");
        for (nombre, valor) in self.cabeceras {
            constructor = constructor.header(nombre, valor);
        }
        constructor.body(cuerpo).expect("respuesta de mock valida")
    }
}

#[derive(Default)]
struct Interior {
    colas: HashMap<String, VecDeque<Respuesta>>,
    registro: Vec<PeticionRegistrada>,
}

type Compartido = Arc<Mutex<Interior>>;

pub struct MockMaticerts {
    url_base: String,
    compartido: Compartido,
}

fn clave(metodo: &str, ruta: &str) -> String {
    format!("{metodo} {ruta}")
}

impl MockMaticerts {
    pub async fn iniciar() -> Self {
        captura_global();
        let escucha = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind del mock MATICERTS");
        let direccion = escucha.local_addr().expect("direccion del mock");
        let compartido: Compartido = Arc::default();
        let app = Router::new()
            .fallback(atender)
            .with_state(compartido.clone());
        tokio::spawn(async move {
            axum::serve(escucha, app)
                .await
                .expect("servir mock MATICERTS");
        });
        Self {
            url_base: format!("http://{direccion}{PREFIJO}"),
            compartido,
        }
    }

    pub fn url(&self, ruta: &str) -> String {
        format!("{}{ruta}", self.url_base)
    }

    pub fn cliente(&self, cuenta_id: i64) -> ClienteMaticerts {
        let token = TokenMaticerts::nuevo(TOKEN_FALSO).expect("token falso valido");
        ClienteMaticerts::con_url_base_para_pruebas(&self.url_base, cuenta_id, token)
            .expect("cliente contra mock")
    }

    pub fn cliente_con_timeout(&self, cuenta_id: i64, timeout: Duration) -> ClienteMaticerts {
        self.cliente(cuenta_id)
            .con_timeout_para_pruebas(timeout)
            .expect("cliente con timeout contra mock")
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
            .filter(|peticion| peticion.metodo == metodo && peticion.ruta == ruta)
            .collect()
    }

    pub fn llamadas(&self, metodo: &str, ruta: &str) -> usize {
        self.peticiones_de(metodo, ruta).len()
    }

    pub fn cuantas(&self, metodo: &str) -> usize {
        self.peticiones()
            .iter()
            .filter(|peticion| peticion.metodo == metodo)
            .count()
    }

    pub fn total(&self) -> usize {
        self.peticiones().len()
    }
}

async fn atender(State(compartido): State<Compartido>, peticion: Request) -> Response {
    let (partes, cuerpo) = peticion.into_parts();
    let bytes = to_bytes(cuerpo, LIMITE_CUERPO).await.unwrap_or_default();
    let ruta_completa = partes.uri.path();
    let ruta = ruta_completa
        .strip_prefix(PREFIJO)
        .unwrap_or(ruta_completa)
        .to_owned();
    let registrada = PeticionRegistrada {
        metodo: partes.method.to_string(),
        ruta,
        consulta: partes.uri.query().map(str::to_owned),
        autorizacion: partes
            .headers
            .get(AUTHORIZATION)
            .and_then(|valor| valor.to_str().ok())
            .map(str::to_owned),
        cuerpo: String::from_utf8_lossy(&bytes).into_owned(),
    };
    let respuesta = {
        let mut interior = compartido.lock().expect("bloqueo del mock");
        let siguiente = interior
            .colas
            .get_mut(&clave(&registrada.metodo, &registrada.ruta))
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| Respuesta::estado(500, r#"{"sin_respuesta_configurada":true}"#));
        interior.registro.push(registrada);
        siguiente
    };
    if let Some(retraso) = respuesta.retraso {
        tokio::time::sleep(retraso).await;
    }
    respuesta.a_respuesta_http()
}
