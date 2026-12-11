use std::io;
use std::sync::{Arc, Mutex, OnceLock};

use tracing::{Level, Subscriber};
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone, Default)]
pub struct CapturaLogs(Arc<Mutex<Vec<u8>>>);

impl CapturaLogs {
    pub fn suscriptor(&self) -> impl Subscriber + Send + Sync + 'static {
        tracing_subscriber::fmt()
            .with_writer(self.clone())
            .with_max_level(Level::TRACE)
            .with_ansi(false)
            .finish()
    }

    pub fn texto(&self) -> String {
        let bytes = self.0.lock().expect("bloqueo de logs");
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

static CAPTURA_GLOBAL: OnceLock<CapturaLogs> = OnceLock::new();

pub fn captura_global() -> &'static CapturaLogs {
    CAPTURA_GLOBAL.get_or_init(|| {
        let captura = CapturaLogs::default();
        tracing::subscriber::set_global_default(captura.suscriptor())
            .expect("suscriptor global de pruebas");
        captura
    })
}

impl io::Write for CapturaLogs {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .expect("bloqueo de logs")
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for CapturaLogs {
    type Writer = CapturaLogs;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}
