use chrono::{DateTime, Utc};
use coral_domain::facturas::{motivo_no_emitible, EstadoFactura};
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::{ConfiguracionEmision, ResolucionEmpresa};
use coral_infra::facturacion::{
    EmisionPreparada, EmisorDocumentos, ProveedorFacturacion, SolicitudEmision,
};
use coral_infra::facturas::{FacturaRegistro, ResultadoActualizacion, ResultadoReserva};
use std::sync::Arc;
use tracing::Instrument;
use uuid::Uuid;

use crate::acceso::membresia_escritura;
use crate::config_emision::exigir_config_emision;
use crate::dependencias::Dependencias;
use crate::errores::{CodigoError, ErrorApp};
use crate::proveedor::{error_proveedor_emision, error_titular_emision};
use crate::resultado_emision::mapear_resultado_emision;

use super::conciliacion::DETALLE_ESTADO_CAMBIADO;
use super::evento_pendiente::registrar_evento_pendiente;

const DETALLE_ESTADO_EMISION: &str = "La factura no se puede emitir en su estado actual.";
const DETALLE_CLAVE_DISTINTA: &str = "La factura ya tiene una emisión con otra clave.";
const DETALLE_CLAVE_OTRA_FACTURA: &str =
    "La clave de idempotencia ya se usó en otra factura de la empresa.";
const DETALLE_FACTURA_DESACTUALIZADA: &str =
    "La factura cambió desde la última lectura; actualice y reintente.";

pub async fn emitir(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    clave: String,
) -> Result<FacturaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let factura = cargar_factura(deps, empresa_id, usuario_id, factura_id).await?;
    if let Some(resp) = respuesta_idempotente(deps, usuario_id, &factura, &clave).await? {
        return Ok(resp);
    }
    continuar_emision(
        deps.clone(),
        empresa_id,
        usuario_id,
        factura_id,
        &clave,
        &factura,
    )
    .await
}

async fn continuar_emision(
    deps: Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    factura: &FacturaRegistro,
) -> Result<FacturaRegistro, ErrorApp> {
    validar_borrador_emitible(factura)?;
    let config = cargar_config(&deps, empresa_id, usuario_id).await?;
    let resolucion = exigir_config_emision(&config)?;
    validar_datos_para_emitir(factura, &resolucion)?;
    let proveedor = proveedor_para(&deps, empresa_id, usuario_id).await?;
    exigir_titular_en_produccion(&deps, proveedor.as_ref(), &config).await?;
    let preparada =
        preparar_emision_proveedor(proveedor.as_ref(), factura, empresa_id, resolucion).await?;
    emitir_sin_cancelacion(SolicitudReserva {
        paso: PasoEmision {
            deps,
            empresa_id,
            usuario_id,
            factura_id,
        },
        proveedor,
        preparada,
        totales: factura.totales.clone(),
        clave: clave.to_owned(),
        updated_at: factura.updated_at,
    })
    .await
}

async fn exigir_titular_en_produccion(
    deps: &Dependencias,
    proveedor: &dyn ProveedorFacturacion,
    config: &ConfiguracionEmision,
) -> Result<(), ErrorApp> {
    if config.ambiente != Ambiente::Produccion {
        return Ok(());
    }
    deps.verificador_titular
        .verificar(proveedor, config.empresa_id, &config.nit)
        .await
        .map_err(error_titular_emision)
}

struct SolicitudReserva {
    paso: PasoEmision,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: coral_domain::facturas::Totales,
    clave: String,
    updated_at: DateTime<Utc>,
}

async fn emitir_sin_cancelacion(solicitud: SolicitudReserva) -> Result<FacturaRegistro, ErrorApp> {
    let tarea = tokio::spawn(reservar_y_emitir(solicitud).instrument(tracing::Span::current()));
    tarea.await.map_err(|err| {
        tracing::error!(
            target: "coral_api::facturas::emision",
            operacion = "tarea_emision",
            error = %err,
            "tarea de emision interrumpida"
        );
        ErrorApp::Interno
    })?
}

async fn reservar_y_emitir(solicitud: SolicitudReserva) -> Result<FacturaRegistro, ErrorApp> {
    let reserva = reservar(&solicitud).await?;
    interpretar_reserva(
        solicitud.paso,
        solicitud.proveedor,
        solicitud.preparada,
        solicitud.totales,
        reserva,
    )
    .await
}

fn validar_datos_para_emitir(
    factura: &FacturaRegistro,
    resolucion: &ResolucionEmpresa,
) -> Result<(), ErrorApp> {
    let motivo = motivo_no_emitible(
        &factura.payload,
        &factura.totales,
        resolucion.fecha_desde,
        resolucion.fecha_hasta,
    );
    let Some(motivo) = motivo else {
        return Ok(());
    };
    tracing::warn!(
        target: "coral_api::facturas::emision",
        operacion = "validar_emision",
        empresa_id = %factura.empresa_id,
        factura_id = %factura.id,
        motivo = ?motivo,
        "factura no cumple los requisitos de emision"
    );
    Err(ErrorApp::ConCodigo(
        CodigoError::InvoiceNotIssuable,
        motivo.detalle(),
    ))
}

async fn respuesta_idempotente(
    deps: &Dependencias,
    usuario_id: Uuid,
    factura: &FacturaRegistro,
    clave: &str,
) -> Result<Option<FacturaRegistro>, ErrorApp> {
    let usada = factura.clave_idempotencia.as_deref() == Some(clave)
        || deps
            .facturas
            .clave_ya_usada(factura.empresa_id, usuario_id, factura.id, clave)
            .await
            .map_err(|_| ErrorApp::Interno)?;
    if !usada {
        return Ok(None);
    }
    advertir_replay_emision(factura);
    Ok(Some(factura.clone()))
}

fn advertir_replay_emision(factura: &FacturaRegistro) {
    if !matches!(
        factura.estado,
        EstadoFactura::Submitting | EstadoFactura::Unknown
    ) {
        return;
    }
    tracing::warn!(
        target: "coral_api::facturas::emision",
        operacion = "replay_emision",
        empresa_id = %factura.empresa_id,
        factura_id = %factura.id,
        estado = factura.estado.as_str(),
        "reintento con misma clave sin nueva emision al proveedor"
    );
}

async fn reservar(solicitud: &SolicitudReserva) -> Result<ResultadoReserva, ErrorApp> {
    let paso = &solicitud.paso;
    paso.deps
        .facturas
        .reservar_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.factura_id,
            &solicitud.clave,
            solicitud.updated_at,
        )
        .await
        .map_err(|_| ErrorApp::Interno)
}

struct PasoEmision {
    deps: Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
}

fn validar_borrador_emitible(factura: &FacturaRegistro) -> Result<(), ErrorApp> {
    if factura.estado.admite_emision() {
        return Ok(());
    }
    Err(ErrorApp::ConCodigo(
        CodigoError::InvalidState,
        DETALLE_ESTADO_EMISION,
    ))
}

async fn cargar_factura(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<FacturaRegistro, ErrorApp> {
    match deps
        .facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
    {
        Ok(Some(f)) => Ok(f),
        Ok(None) => Err(ErrorApp::no_encontrado()),
        Err(_) => Err(ErrorApp::Interno),
    }
}

async fn cargar_config(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<ConfiguracionEmision, ErrorApp> {
    let config = deps
        .configuracion_emision
        .cargar(empresa_id, usuario_id)
        .await
        .map_err(|_| ErrorApp::Interno)?;
    config.ok_or_else(ErrorApp::no_encontrado)
}

async fn proveedor_para(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Arc<dyn ProveedorFacturacion>, ErrorApp> {
    deps.fabrica_proveedor
        .para_empresa(empresa_id, usuario_id)
        .await
        .map_err(error_proveedor_emision)
}

async fn preparar_emision_proveedor(
    proveedor: &(impl EmisorDocumentos + ?Sized),
    factura: &FacturaRegistro,
    empresa_id: Uuid,
    resolucion: ResolucionEmpresa,
) -> Result<EmisionPreparada, ErrorApp> {
    let solicitud = SolicitudEmision {
        factura_id: factura.id,
        empresa_id,
        borrador: factura.payload.clone(),
        totales: factura.totales.clone(),
        resolucion,
        envio_anterior: factura.referencia_proveedor.clone(),
    };
    proveedor
        .preparar_emision(&solicitud)
        .await
        .map_err(error_proveedor_emision)
}

async fn interpretar_reserva<P: EmisorDocumentos + ?Sized>(
    paso: PasoEmision,
    proveedor: Arc<P>,
    preparada: EmisionPreparada,
    totales: coral_domain::facturas::Totales,
    reserva: ResultadoReserva,
) -> Result<FacturaRegistro, ErrorApp> {
    match reserva {
        ResultadoReserva::YaSolicitada(registro) => {
            advertir_replay_emision(&registro);
            Ok(*registro)
        }
        ResultadoReserva::Conflicto => Err(ErrorApp::ConCodigo(
            CodigoError::InvalidState,
            DETALLE_CLAVE_DISTINTA,
        )),
        ResultadoReserva::ClaveEnOtraFactura => Err(ErrorApp::ConCodigo(
            CodigoError::IdempotencyKeyReused,
            DETALLE_CLAVE_OTRA_FACTURA,
        )),
        ResultadoReserva::Desactualizada => Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceOutdated,
            DETALLE_FACTURA_DESACTUALIZADA,
        )),
        ResultadoReserva::NoEncontrada => Err(ErrorApp::no_encontrado()),
        ResultadoReserva::Reservada(registro) => {
            let clave = registro.clave_idempotencia.clone();
            emitir_y_registrar(paso, proveedor, preparada, totales, clave).await
        }
    }
}

async fn emitir_y_registrar<P: EmisorDocumentos + ?Sized>(
    paso: PasoEmision,
    proveedor: Arc<P>,
    preparada: EmisionPreparada,
    totales: coral_domain::facturas::Totales,
    clave: Option<String>,
) -> Result<FacturaRegistro, ErrorApp> {
    tracing::info!(
        target: "coral_api::facturas::emision",
        operacion = "emitir_proveedor",
        empresa_id = %paso.empresa_id,
        factura_id = %paso.factura_id,
        "llamando emitir al proveedor"
    );
    let resultado = proveedor.emitir(&preparada).await;
    let mut actualizacion =
        mapear_resultado_emision(paso.empresa_id, paso.factura_id, &resultado, &totales);
    actualizacion.clave_intento = clave;
    tracing::info!(
        target: "coral_api::facturas::emision",
        operacion = "resultado_emision",
        empresa_id = %paso.empresa_id,
        factura_id = %paso.factura_id,
        evento = actualizacion.evento.as_str(),
        codigo = ?actualizacion.codigo,
        "respuesta del proveedor clasificada"
    );
    persistir_resultado_emision(paso, actualizacion).await
}

async fn persistir_resultado_emision(
    paso: PasoEmision,
    actualizacion: coral_infra::facturas::ActualizacionEmision,
) -> Result<FacturaRegistro, ErrorApp> {
    let resultado = paso
        .deps
        .facturas
        .registrar_resultado_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.factura_id,
            &actualizacion,
        )
        .await;
    interpretar_registro_emision(paso, actualizacion, resultado).await
}

async fn interpretar_registro_emision(
    paso: PasoEmision,
    actualizacion: coral_infra::facturas::ActualizacionEmision,
    resultado: Result<ResultadoActualizacion, coral_infra::error::InfraError>,
) -> Result<FacturaRegistro, ErrorApp> {
    match resultado {
        Ok(ResultadoActualizacion::Actualizada(registro)) => Ok(*registro),
        Ok(ResultadoActualizacion::NoEncontrada) => Err(ErrorApp::no_encontrado()),
        Ok(ResultadoActualizacion::EstadoNoAdmitido) => {
            registrar_evento_pendiente(
                &paso.deps,
                paso.empresa_id,
                paso.usuario_id,
                paso.factura_id,
                &actualizacion,
            )
            .await?;
            Err(ErrorApp::ConCodigo(
                CodigoError::InvoiceStateChanged,
                DETALLE_ESTADO_CAMBIADO,
            ))
        }
        Err(err) => {
            log_fallo_registro(paso.empresa_id, paso.factura_id, &err);
            Err(ErrorApp::Interno)
        }
    }
}

fn log_fallo_registro(empresa_id: Uuid, factura_id: Uuid, err: &coral_infra::error::InfraError) {
    tracing::error!(
        target: "coral_api::facturas::emision",
        operacion = "registrar_resultado_emision",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        error = %err,
        "fallo al registrar resultado de emision"
    );
}
