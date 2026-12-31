use std::sync::Arc;

use chrono::{DateTime, Utc};
use coral_domain::facturas::{
    motivo_no_emitible, validar_referencia_factura, EstadoFactura, ReferenciaFacturaAutorizada,
    Totales,
};
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::{ConfiguracionEmision, ResolucionEmpresa};
use coral_infra::facturacion::{
    EmisionPreparada, EmisorDocumentos, ProveedorFacturacion, SolicitudEmisionNotaCredito,
    SolicitudEmisionNotaDebito,
};
use coral_infra::facturas::notas::{
    NotaRegistro, ResultadoActualizacionNota, ResultadoReservaNota, TipoNota,
};
use coral_infra::facturas::ActualizacionEmision;
use tracing::Instrument;
use uuid::Uuid;

use crate::acceso::membresia_escritura;
use crate::config_emision::{
    exigir_config_emision_nota_credito, exigir_config_emision_nota_debito,
};
use crate::dependencias::Dependencias;
use crate::errores::{CodigoError, ErrorApp};
use crate::proveedor::{error_proveedor_emision, error_titular_emision};
use crate::resultado_emision::mapear_resultado_emision;

use super::conciliacion::registrar_evento_pendiente_nota;
use super::config::ConfigNota;
use super::repositorio::RepositorioNota;

const DETALLE_EXCEDE_SALDO: &str =
    "El valor de la nota crédito excede el saldo disponible de la factura.";

pub async fn emitir(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    clave: String,
) -> Result<NotaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let nota = cargar_nota(tipo, deps, empresa_id, usuario_id, nota_id).await?;
    if let Some(resp) = respuesta_idempotente(tipo, deps, usuario_id, &nota, &clave).await? {
        return Ok(resp);
    }
    continuar_emision(
        tipo,
        deps.clone(),
        empresa_id,
        usuario_id,
        nota_id,
        &clave,
        &nota,
    )
    .await
}

async fn continuar_emision(
    tipo: TipoNota,
    deps: Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    clave: &str,
    nota: &NotaRegistro,
) -> Result<NotaRegistro, ErrorApp> {
    validar_nota_emitible(tipo, nota)?;
    let referencia_factura =
        cargar_referencia_factura(tipo, &deps, empresa_id, usuario_id, nota.factura_id).await?;
    let config = cargar_config(&deps, empresa_id, usuario_id).await?;
    let resolucion = exigir_config_emision_segun_tipo(tipo, &config)?;
    validar_datos_para_emitir(tipo, nota, &resolucion)?;
    let proveedor = proveedor_para(&deps, empresa_id, usuario_id).await?;
    exigir_titular_en_produccion(&deps, proveedor.as_ref(), &config).await?;
    let preparada = preparar_emision_proveedor(
        tipo,
        proveedor.as_ref(),
        nota,
        empresa_id,
        referencia_factura,
        resolucion,
    )
    .await?;
    emitir_sin_cancelacion(SolicitudReservaNota {
        paso: PasoEmisionNota {
            tipo,
            deps,
            empresa_id,
            usuario_id,
            nota_id,
        },
        proveedor,
        preparada,
        totales: nota.totales.clone(),
        clave: clave.to_owned(),
        updated_at: nota.updated_at,
    })
    .await
}

struct PasoEmisionNota {
    tipo: TipoNota,
    deps: Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
}

struct SolicitudReservaNota {
    paso: PasoEmisionNota,
    proveedor: Arc<dyn ProveedorFacturacion>,
    preparada: EmisionPreparada,
    totales: Totales,
    clave: String,
    updated_at: DateTime<Utc>,
}

async fn emitir_sin_cancelacion(solicitud: SolicitudReservaNota) -> Result<NotaRegistro, ErrorApp> {
    let tipo = solicitud.paso.tipo;
    let tarea = tokio::spawn(reservar_y_emitir(solicitud).instrument(tracing::Span::current()));
    tarea.await.map_err(|err| {
        let config = ConfigNota::para(tipo);
        tracing::error!(
            target: "coral_api::facturas::notas::emision",
            operacion = config.operacion_tarea_emision,
            tipo_nota = tipo.sufijo_operacion(),
            error = %err,
            "tarea de emision de nota interrumpida"
        );
        ErrorApp::Interno
    })?
}

async fn reservar_y_emitir(solicitud: SolicitudReservaNota) -> Result<NotaRegistro, ErrorApp> {
    let reserva = RepositorioNota::nuevo(&solicitud.paso.deps, solicitud.paso.tipo)
        .reservar_emision(
            solicitud.paso.empresa_id,
            solicitud.paso.usuario_id,
            solicitud.paso.nota_id,
            &solicitud.clave,
            solicitud.updated_at,
        )
        .await
        .map_err(|_| ErrorApp::Interno)?;
    interpretar_reserva(
        solicitud.paso,
        solicitud.proveedor,
        solicitud.preparada,
        solicitud.totales,
        reserva,
    )
    .await
}

async fn cargar_nota(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
) -> Result<NotaRegistro, ErrorApp> {
    match RepositorioNota::nuevo(deps, tipo)
        .obtener(empresa_id, usuario_id, nota_id)
        .await
    {
        Ok(Some(n)) => Ok(n),
        Ok(None) => Err(ErrorApp::no_encontrado()),
        Err(_) => Err(ErrorApp::Interno),
    }
}

async fn cargar_referencia_factura(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<ReferenciaFacturaAutorizada, ErrorApp> {
    let config = ConfigNota::para(tipo);
    let factura = match deps
        .facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
    {
        Ok(Some(f)) => f,
        Ok(None) => return Err(ErrorApp::no_encontrado()),
        Err(_) => return Err(ErrorApp::Interno),
    };
    if factura.estado != EstadoFactura::Authorized {
        return Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceNotAuthorized,
            config.detalle_factura_no_autorizada_emision,
        ));
    }
    let referencia = ReferenciaFacturaAutorizada {
        numero: factura.numero.unwrap_or_default(),
        fecha: factura.payload.issue_date,
        cufe: factura.cufe.unwrap_or_default(),
    };
    if validar_referencia_factura(&referencia).is_err() {
        return Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceReferenceIncomplete,
            config.detalle_referencia_incompleta,
        ));
    }
    Ok(referencia)
}

async fn respuesta_idempotente(
    tipo: TipoNota,
    deps: &Dependencias,
    usuario_id: Uuid,
    nota: &NotaRegistro,
    clave: &str,
) -> Result<Option<NotaRegistro>, ErrorApp> {
    let usada = nota.clave_idempotencia.as_deref() == Some(clave)
        || RepositorioNota::nuevo(deps, tipo)
            .clave_ya_usada(nota.empresa_id, usuario_id, nota.id, clave)
            .await
            .map_err(|_| ErrorApp::Interno)?;
    if !usada {
        return Ok(None);
    }
    advertir_replay_emision(tipo, nota);
    Ok(Some(nota.clone()))
}

fn advertir_replay_emision(tipo: TipoNota, nota: &NotaRegistro) {
    if !matches!(
        nota.estado,
        EstadoFactura::Submitting | EstadoFactura::Unknown
    ) {
        return;
    }
    let config = ConfigNota::para(tipo);
    tracing::warn!(
        target: "coral_api::facturas::notas::emision",
        operacion = config.operacion_replay_emision,
        tipo_nota = tipo.sufijo_operacion(),
        empresa_id = %nota.empresa_id,
        nota_id = %nota.id,
        estado = nota.estado.as_str(),
        "reintento de nota con misma clave sin nueva emision al proveedor"
    );
}

fn validar_nota_emitible(tipo: TipoNota, nota: &NotaRegistro) -> Result<(), ErrorApp> {
    if nota.estado.admite_emision() {
        return Ok(());
    }
    Err(ErrorApp::ConCodigo(
        CodigoError::InvalidState,
        ConfigNota::para(tipo).detalle_estado_emision,
    ))
}

fn validar_datos_para_emitir(
    tipo: TipoNota,
    nota: &NotaRegistro,
    resolucion: &ResolucionEmpresa,
) -> Result<(), ErrorApp> {
    let motivo = motivo_no_emitible(
        &nota.borrador,
        &nota.totales,
        resolucion.fecha_desde,
        resolucion.fecha_hasta,
    );
    let Some(motivo) = motivo else {
        return Ok(());
    };
    let config = ConfigNota::para(tipo);
    tracing::warn!(
        target: "coral_api::facturas::notas::emision",
        operacion = config.operacion_validar_emision,
        tipo_nota = tipo.sufijo_operacion(),
        empresa_id = %nota.empresa_id,
        nota_id = %nota.id,
        motivo = ?motivo,
        "nota no cumple los requisitos de emision"
    );
    Err(ErrorApp::ConCodigo(
        config.codigo_no_emitible,
        motivo.detalle(),
    ))
}

fn exigir_config_emision_segun_tipo(
    tipo: TipoNota,
    config: &ConfiguracionEmision,
) -> Result<ResolucionEmpresa, ErrorApp> {
    match tipo {
        TipoNota::Credito => exigir_config_emision_nota_credito(config),
        TipoNota::Debito => exigir_config_emision_nota_debito(config),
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

async fn preparar_emision_proveedor(
    tipo: TipoNota,
    proveedor: &(impl EmisorDocumentos + ?Sized),
    nota: &NotaRegistro,
    empresa_id: Uuid,
    referencia_factura: ReferenciaFacturaAutorizada,
    resolucion: ResolucionEmpresa,
) -> Result<EmisionPreparada, ErrorApp> {
    match tipo {
        TipoNota::Credito => {
            let solicitud = SolicitudEmisionNotaCredito {
                nota_credito_id: nota.id,
                empresa_id,
                motivo_correccion_id: nota.motivo_correccion_id.clone(),
                observaciones: nota.observaciones.clone(),
                referencia_factura,
                borrador: nota.borrador.clone(),
                totales: nota.totales.clone(),
                resolucion,
                envio_anterior: nota.envio_proveedor_uuid.clone(),
            };
            proveedor
                .preparar_emision_nota_credito(&solicitud)
                .await
                .map_err(error_proveedor_emision)
        }
        TipoNota::Debito => {
            let solicitud = SolicitudEmisionNotaDebito {
                nota_debito_id: nota.id,
                empresa_id,
                motivo_correccion_id: nota.motivo_correccion_id.clone(),
                observaciones: nota.observaciones.clone(),
                referencia_factura,
                borrador: nota.borrador.clone(),
                totales: nota.totales.clone(),
                resolucion,
                envio_anterior: nota.envio_proveedor_uuid.clone(),
            };
            proveedor
                .preparar_emision_nota_debito(&solicitud)
                .await
                .map_err(error_proveedor_emision)
        }
    }
}

async fn interpretar_reserva<P: EmisorDocumentos + ?Sized>(
    paso: PasoEmisionNota,
    proveedor: Arc<P>,
    preparada: EmisionPreparada,
    totales: Totales,
    reserva: ResultadoReservaNota,
) -> Result<NotaRegistro, ErrorApp> {
    let config = ConfigNota::para(paso.tipo);
    match reserva {
        ResultadoReservaNota::YaSolicitada(registro) => {
            advertir_replay_emision(paso.tipo, &registro);
            Ok(*registro)
        }
        ResultadoReservaNota::Conflicto => Err(ErrorApp::ConCodigo(
            CodigoError::InvalidState,
            config.detalle_clave_distinta,
        )),
        ResultadoReservaNota::ClaveEnOtraNota => Err(ErrorApp::ConCodigo(
            CodigoError::IdempotencyKeyReused,
            config.detalle_clave_otra_nota,
        )),
        ResultadoReservaNota::Desactualizada => Err(ErrorApp::ConCodigo(
            config.codigo_desactualizada,
            config.detalle_nota_desactualizada,
        )),
        ResultadoReservaNota::FacturaNoAutorizada => Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceNotAuthorized,
            config.detalle_factura_no_autorizada_emision,
        )),
        ResultadoReservaNota::ReferenciaFacturaIncompleta => Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceReferenceIncomplete,
            config.detalle_referencia_incompleta,
        )),
        ResultadoReservaNota::ExcedeSaldoDisponible { .. } => match paso.tipo {
            TipoNota::Credito => Err(ErrorApp::ConCodigo(
                CodigoError::CreditNoteExceedsBalance,
                DETALLE_EXCEDE_SALDO,
            )),
            TipoNota::Debito => Err(ErrorApp::Interno),
        },
        ResultadoReservaNota::NoEncontrada => Err(ErrorApp::no_encontrado()),
        ResultadoReservaNota::Reservada { nota, .. } => {
            let clave = nota.clave_idempotencia.clone();
            emitir_y_registrar(paso, proveedor, preparada, totales, clave).await
        }
    }
}

async fn emitir_y_registrar<P: EmisorDocumentos + ?Sized>(
    paso: PasoEmisionNota,
    proveedor: Arc<P>,
    preparada: EmisionPreparada,
    totales: Totales,
    clave: Option<String>,
) -> Result<NotaRegistro, ErrorApp> {
    let config = ConfigNota::para(paso.tipo);
    tracing::info!(
        target: "coral_api::facturas::notas::emision",
        operacion = config.operacion_emitir_proveedor,
        tipo_nota = paso.tipo.sufijo_operacion(),
        empresa_id = %paso.empresa_id,
        nota_id = %paso.nota_id,
        "llamando emitir nota al proveedor"
    );
    let resultado = proveedor.emitir(&preparada).await;
    let mut actualizacion =
        mapear_resultado_emision(paso.empresa_id, paso.nota_id, &resultado, &totales);
    actualizacion.clave_intento = clave;
    tracing::info!(
        target: "coral_api::facturas::notas::emision",
        operacion = config.operacion_resultado_emision,
        tipo_nota = paso.tipo.sufijo_operacion(),
        empresa_id = %paso.empresa_id,
        nota_id = %paso.nota_id,
        evento = actualizacion.evento.as_str(),
        codigo = ?actualizacion.codigo,
        "respuesta del proveedor clasificada para nota"
    );
    persistir_resultado_emision(paso, actualizacion).await
}

async fn persistir_resultado_emision(
    paso: PasoEmisionNota,
    actualizacion: ActualizacionEmision,
) -> Result<NotaRegistro, ErrorApp> {
    let config = ConfigNota::para(paso.tipo);
    let resultado = RepositorioNota::nuevo(&paso.deps, paso.tipo)
        .registrar_resultado_emision(
            paso.empresa_id,
            paso.usuario_id,
            paso.nota_id,
            &actualizacion,
        )
        .await;
    match resultado {
        Ok(ResultadoActualizacionNota::Actualizada(registro)) => Ok(*registro),
        Ok(ResultadoActualizacionNota::NoEncontrada) => Err(ErrorApp::no_encontrado()),
        Ok(ResultadoActualizacionNota::EstadoNoAdmitido) => {
            registrar_evento_pendiente_nota(
                paso.tipo,
                &paso.deps,
                paso.empresa_id,
                paso.usuario_id,
                paso.nota_id,
                &actualizacion,
            )
            .await?;
            Err(ErrorApp::ConCodigo(
                config.codigo_estado_cambiado,
                config.detalle_estado_cambiado,
            ))
        }
        Err(err) => {
            tracing::error!(
                target: "coral_api::facturas::notas::emision",
                operacion = config.operacion_registrar_resultado,
                tipo_nota = paso.tipo.sufijo_operacion(),
                empresa_id = %paso.empresa_id,
                nota_id = %paso.nota_id,
                error = %err,
                "fallo al registrar resultado de emision de nota"
            );
            Err(ErrorApp::Interno)
        }
    }
}
