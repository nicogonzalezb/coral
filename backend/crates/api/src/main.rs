use std::process::ExitCode;
use std::sync::Arc;

use coral_api::app::{construir_router, AppState};
use coral_api::auth::{ProveedorJwksHttp, VerificadorJwt};
use coral_api::config::Configuracion;
use coral_infra::db::crear_pool;
use coral_infra::membresias::PostgresRepositorioMembresias;
use tokio::net::TcpListener;
use tokio::signal;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    inicializar_logs();

    if let Err(err) = ejecutar().await {
        tracing::error!(error = %err, "fallo critico en el servidor coral-api");
        return ExitCode::FAILURE;
    }

    tracing::info!("servidor coral-api detenido correctamente");
    ExitCode::SUCCESS
}

fn inicializar_logs() {
    let filtro = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filtro)
        .init();
}

async fn ejecutar() -> Result<(), Box<dyn std::error::Error>> {
    let config = Configuracion::desde_entorno()?;
    let pool = crear_pool(&config.database_url).await?;
    let proveedor_jwks = Arc::new(ProveedorJwksHttp::nuevo(config.jwks_url.clone())?);
    let verificador_jwt = VerificadorJwt::nuevo(
        proveedor_jwks,
        config.jwt_issuer.clone(),
        config.jwt_audience.clone(),
    );
    let membresias = Arc::new(PostgresRepositorioMembresias::nuevo(pool));

    let estado = AppState {
        verificador_jwt,
        membresias,
    };
    let router = construir_router(estado, config.cors_origins.clone());
    let listener = TcpListener::bind(config.bind_addr).await?;

    tracing::info!(
        bind_addr = %config.bind_addr,
        cors_origenes = config.cors_origins.len(),
        "servidor coral-api escuchando"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(esperar_senal_apagado())
        .await?;

    Ok(())
}

async fn esperar_senal_apagado() {
    let ctrl_c = async {
        if let Err(err) = signal::ctrl_c().await {
            tracing::error!(error = %err, "error al escuchar senal ctrl_c");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "error al escuchar senal SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            tracing::info!("senal ctrl_c recibida, iniciando apagado ordenado");
        }
        _ = terminate => {
            tracing::info!("senal SIGTERM recibida, iniciando apagado ordenado");
        }
    }
}
