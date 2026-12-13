use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use tokio::sync::Mutex;

const MAX_PETICIONES: usize = 90;
const VENTANA: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct LimitadorMatias {
    interior: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
}

impl LimitadorMatias {
    pub fn nuevo() -> Self {
        Self {
            interior: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn esperar_cupo(&self, base_url: &str) {
        loop {
            match reservar_o_espera(self, base_url).await {
                CupoListo::Adquirido => return,
                CupoListo::Reintentar => continue,
                CupoListo::Dormir(duracion) => dormir_cupo(base_url, duracion).await,
            }
        }
    }
}

enum CupoListo {
    Adquirido,
    Reintentar,
    Dormir(Duration),
}

async fn reservar_o_espera(lim: &LimitadorMatias, base_url: &str) -> CupoListo {
    let mut mapa = lim.interior.lock().await;
    let cola = mapa.entry(base_url.to_owned()).or_default();
    podar(cola);
    if cola.len() < MAX_PETICIONES {
        cola.push_back(Instant::now());
        return CupoListo::Adquirido;
    }
    let Some(mas_antiguo) = cola.front() else {
        return CupoListo::Reintentar;
    };
    let duracion = VENTANA.saturating_sub(mas_antiguo.elapsed());
    if duracion.is_zero() {
        CupoListo::Reintentar
    } else {
        CupoListo::Dormir(duracion)
    }
}

async fn dormir_cupo(base_url: &str, duracion: Duration) {
    tracing::warn!(
        operacion = "limitador_matias",
        base_url,
        espera_ms = duracion.as_millis() as u64,
        "esperando cupo en límite del proveedor"
    );
    tokio::time::sleep(duracion).await;
}

fn podar(instantes: &mut VecDeque<Instant>) {
    let ahora = Instant::now();
    while instantes
        .front()
        .is_some_and(|t| ahora.duration_since(*t) >= VENTANA)
    {
        instantes.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn permite_noventa_luego_espera() {
        let lim = LimitadorMatias::nuevo();
        let url = "http://test-a";
        for _ in 0..MAX_PETICIONES {
            lim.esperar_cupo(url).await;
        }
        let limite = lim.clone();
        let mut bloqueada = tokio::spawn(async move {
            limite.esperar_cupo(url).await;
        });
        tokio::task::yield_now().await;
        assert!(!bloqueada.is_finished());
        assert!(
            tokio::time::timeout(Duration::from_millis(10), &mut bloqueada)
                .await
                .is_err()
        );
        tokio::time::advance(VENTANA).await;
        tokio::task::yield_now().await;
        tokio::time::timeout(Duration::from_secs(1), bloqueada)
            .await
            .expect("completa tras avanzar ventana")
            .expect("join ok");
    }

    #[tokio::test(start_paused = true)]
    async fn otra_base_url_no_bloqueada() {
        let lim = LimitadorMatias::nuevo();
        for _ in 0..MAX_PETICIONES {
            lim.esperar_cupo("http://test-a").await;
        }
        let otro = tokio::spawn({
            let lim = lim.clone();
            async move {
                lim.esperar_cupo("http://test-b").await;
            }
        });
        tokio::time::timeout(Duration::from_millis(100), otro)
            .await
            .expect("url distinta no comparte cupo")
            .expect("join ok");
    }
}
