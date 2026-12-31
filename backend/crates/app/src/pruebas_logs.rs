use std::io::Write;
use std::sync::{Arc, Mutex};

use coral_domain::facturas::EstadoFactura;
use coral_domain::RolEmpresa;
use coral_infra::facturacion::EstadoRemoto;
use coral_infra::facturas::notas::TipoNota;
use tracing::subscriber::DefaultGuard;

use crate::notas::config::ConfigNota;
use crate::pruebas::{autorizacion, Escenario, MOTIVO, NOTAS};
use crate::{facturas, notas};

pub const FILTRO_OPERATIVO: &str = "coral_api=info,coral_infra=info";
const EMISION_FACTURA: &str = "coral_api::facturas::emision";
const EMISION_NOTA: &str = "coral_api::facturas::notas::emision";
const EVENTO_FACTURA: &str = "coral_api::facturas::evento_pendiente";
const CONCILIACION_NOTA: &str = "coral_api::facturas::notas::conciliacion";
const MAQUINA_ESTADOS: &str = "coral_api::facturas::maquina_estados";

pub struct Captura {
    contenido: Arc<Mutex<Vec<u8>>>,
    _suscriptor: DefaultGuard,
}

struct Escritor(Arc<Mutex<Vec<u8>>>);

impl Write for Escritor {
    fn write(&mut self, datos: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("captura").extend_from_slice(datos);
        Ok(datos.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captura {
    pub fn iniciar(filtro: &str) -> Self {
        fijar_suscriptor_de_fondo();
        let contenido = Arc::new(Mutex::new(Vec::new()));
        let destino = contenido.clone();
        let suscriptor = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || Escritor(destino.clone()))
            .with_env_filter(filtro)
            .finish();
        Self {
            contenido,
            _suscriptor: tracing::subscriber::set_default(suscriptor),
        }
    }

    pub fn texto(&self) -> String {
        String::from_utf8(self.contenido.lock().expect("captura").clone()).expect("utf8")
    }

    pub fn exigir(&self, nivel: &str, destino: &str, operacion: &str) {
        let texto = self.texto();
        assert!(
            texto.lines().any(|linea| {
                linea.contains(&format!("{nivel} {destino}: "))
                    && linea.contains(&format!("operacion=\"{operacion}\""))
            }),
            "falta {nivel} {destino} {operacion} en:\n{texto}"
        );
    }
}

fn fijar_suscriptor_de_fondo() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter("trace")
        .try_init();
}

fn factura_pendiente(rol: RolEmpresa) -> Escenario {
    let mut escenario = Escenario::nuevo(rol);
    escenario.factura.estado = EstadoFactura::Unknown;
    escenario.factura.clave_idempotencia = Some("clave-1".to_owned());
    escenario
}

fn nota_pendiente(rol: RolEmpresa) -> Escenario {
    let mut escenario = Escenario::nuevo(rol);
    escenario.nota.estado = EstadoFactura::Unknown;
    escenario.nota.clave_idempotencia = Some("clave-1".to_owned());
    escenario
}

fn nota_emitible() -> Escenario {
    let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
    escenario.factura.estado = EstadoFactura::Authorized;
    escenario.factura.numero = Some("SETT100".to_owned());
    escenario.factura.cufe = Some("CUFE-FACTURA".to_owned());
    escenario
}

fn autorizada_sin_aplicar(mut escenario: Escenario) -> Escenario {
    escenario.admite_resultado = false;
    escenario.proveedor_mut().remoto = Some(EstadoRemoto::Autorizada(autorizacion()));
    escenario
}

async fn emitir_factura(escenario: Escenario) {
    let (e, deps) = escenario.activar();
    let clave = "clave-1".to_owned();
    facturas::emitir(&deps, e.empresa_id, e.usuario_id, e.factura.id, clave)
        .await
        .expect("factura emitida");
}

async fn emitir_nota(tipo: TipoNota) {
    let (e, deps) = nota_emitible().activar();
    let clave = "clave-1".to_owned();
    notas::emitir(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id, clave)
        .await
        .expect("nota emitida");
}

#[tokio::test]
async fn filtro_operativo_recibe_emision_de_factura() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);

    emitir_factura(Escenario::nuevo(RolEmpresa::Facturador)).await;
    emitir_factura(factura_pendiente(RolEmpresa::Facturador)).await;

    captura.exigir("INFO", EMISION_FACTURA, "emitir_proveedor");
    captura.exigir("INFO", EMISION_FACTURA, "resultado_emision");
    captura.exigir("WARN", EMISION_FACTURA, "replay_emision");
}

#[tokio::test]
async fn filtro_operativo_recibe_conciliacion_de_factura() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);
    let mut escenario = factura_pendiente(RolEmpresa::Facturador);
    escenario.proveedor_mut().remoto = None;
    let (e, deps) = escenario.activar();

    facturas::conciliar(&deps, e.empresa_id, e.usuario_id, e.factura.id)
        .await
        .expect_err("proveedor sin respuesta");

    captura.exigir("INFO", MAQUINA_ESTADOS, "conciliar_factura");
    captura.exigir("WARN", MAQUINA_ESTADOS, "conciliar_factura");
}

#[tokio::test]
async fn filtro_operativo_recibe_liberacion_de_factura() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);
    let escenario = autorizada_sin_aplicar(factura_pendiente(RolEmpresa::Admin));
    let (e, deps) = escenario.activar();

    facturas::liberar(&deps, e.empresa_id, e.usuario_id, e.factura.id, MOTIVO)
        .await
        .expect_err("factura cambiada");

    captura.exigir("ERROR", EVENTO_FACTURA, "autorizacion_no_aplicada");
    captura.exigir("WARN", EVENTO_FACTURA, "resultado_emision_pendiente");
}

#[tokio::test]
async fn filtro_operativo_recibe_emision_conciliacion_y_liberacion_de_notas() {
    for tipo in NOTAS {
        let config = ConfigNota::para(tipo);
        let captura = Captura::iniciar(FILTRO_OPERATIVO);
        emitir_nota(tipo).await;
        captura.exigir("INFO", EMISION_NOTA, config.operacion_emitir_proveedor);
        captura.exigir("INFO", EMISION_NOTA, config.operacion_resultado_emision);

        let mut sin_respuesta = nota_pendiente(RolEmpresa::Facturador);
        sin_respuesta.proveedor_mut().remoto = None;
        let (e, deps) = sin_respuesta.activar();
        notas::conciliar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id)
            .await
            .expect_err("proveedor sin respuesta");
        captura.exigir("INFO", MAQUINA_ESTADOS, config.operacion_conciliar);
        captura.exigir("WARN", MAQUINA_ESTADOS, config.operacion_conciliar);

        let (e, deps) = autorizada_sin_aplicar(nota_pendiente(RolEmpresa::Admin)).activar();
        notas::liberar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id, MOTIVO)
            .await
            .expect_err("nota cambiada");
        captura.exigir(
            "ERROR",
            CONCILIACION_NOTA,
            config.operacion_autorizacion_no_aplicada,
        );
        captura.exigir(
            "WARN",
            CONCILIACION_NOTA,
            config.operacion_resultado_pendiente,
        );
    }
}
