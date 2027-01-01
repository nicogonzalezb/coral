use std::process::ExitCode;
use std::sync::Arc;

use coral_api::administracion::{Administracion, DecodificadorLogo, ServicioCasaSoftware};
use coral_api::app::{construir_router_con_estaticos, AppState, ESPERA_LIBERACION};
use coral_api::auth::VerificadorJwt;
use coral_api::config::Configuracion;
use coral_infra::administracion::RepositorioAdministracion;
use coral_infra::configuracion_emision::PostgresRepositorioConfiguracionEmision;
use coral_infra::db::crear_pool;
use coral_infra::facturacion::{CredencialesCasaSoftware, FabricaProveedorMatias};
use coral_infra::facturas::{
    RepositorioFacturasPostgres, RepositorioNotasCreditoPostgres, RepositorioNotasDebitoPostgres,
};
use coral_infra::jwks::ClienteJwks;
use coral_infra::membresias::PostgresRepositorioMembresias;
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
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
    let cifrador = CifradorSecretos::desde_entorno().map_err(|_| {
        "CORAL_SECRETS_KEY es obligatoria para el servidor API (cifrado de secretos)"
    })?;
    let almacen = AlmacenSecretosPostgres::nuevo(pool.clone(), cifrador);
    let almacen_administracion = almacen.clone();
    let proveedor_jwks = Arc::new(ClienteJwks::nuevo(config.jwks_url.clone())?);
    let verificador_jwt = VerificadorJwt::nuevo(
        proveedor_jwks,
        config.jwt_issuer.clone(),
        config.jwt_audience.clone(),
    );
    let membresias = Arc::new(PostgresRepositorioMembresias::nuevo(pool.clone()));
    let facturas = Arc::new(RepositorioFacturasPostgres::nuevo(pool.clone()));
    let notas_credito = Arc::new(RepositorioNotasCreditoPostgres::nuevo(pool.clone()));
    let notas_debito = Arc::new(RepositorioNotasDebitoPostgres::nuevo(pool.clone()));
    let credenciales = CredencialesCasaSoftware::desde_entorno();
    let casa_software = credenciales.disponibilidad();
    let fabrica =
        FabricaProveedorMatias::nuevo(pool.clone(), almacen).con_casa_software(credenciales);
    let servicio_casa_software = ServicioCasaSoftware::nuevo(Arc::new(fabrica.aprovisionador()));
    let fabrica_proveedor = Arc::new(fabrica);
    let configuracion_emision = Arc::new(
        PostgresRepositorioConfiguracionEmision::nuevo(pool.clone())
            .con_casa_software(casa_software),
    );
    let administracion = Administracion {
        repositorio: Arc::new(
            RepositorioAdministracion::nuevo(pool, almacen_administracion)
                .con_casa_software(casa_software),
        ),
        bootstrap_admin_id: config.bootstrap_admin_id,
        casa_software: Some(servicio_casa_software),
        decodificador_logo: DecodificadorLogo::default(),
    };

    let estado = AppState {
        verificador_jwt,
        membresias,
        facturas,
        notas_credito,
        notas_debito,
        fabrica_proveedor,
        configuracion_emision,
        administracion: Some(administracion),
        espera_liberacion: ESPERA_LIBERACION,
    };
    let router = construir_router_con_estaticos(
        estado,
        config.cors_origins.clone(),
        config.static_dir.clone(),
    );
    let listener = TcpListener::bind(config.bind_addr).await?;

    tracing::info!(
        bind_addr = %config.bind_addr,
        cors_origenes = config.cors_origins.len(),
        static_dir = ?config.static_dir,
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
