use chrono::{DateTime, Utc};
use coral_infra::error::InfraError;
use coral_infra::facturas::notas::{
    NotaRegistro, NuevaNota, ResultadoActualizacionNota, ResultadoCrearNota, ResultadoEdicionNota,
    ResultadoReservaNota, ResumenNotasFactura, TipoNota,
};
use coral_infra::facturas::{
    ActualizacionEmision, IntentoVigente, NotaCreditoRegistro, NotaDebitoRegistro,
    NuevaNotaCredito, NuevaNotaDebito, ResultadoActualizacionNotaCredito,
    ResultadoActualizacionNotaDebito, ResultadoCrearNotaCredito, ResultadoCrearNotaDebito,
    ResultadoEdicionNotaCredito, ResultadoEdicionNotaDebito, ResultadoReservaNotaCredito,
    ResultadoReservaNotaDebito, ResumenNotasCreditoFactura, ResumenNotasDebitoFactura,
};
use uuid::Uuid;

use crate::app::AppState;

pub(super) struct RepositorioNota<'a> {
    estado: &'a AppState,
    tipo: TipoNota,
}

impl<'a> RepositorioNota<'a> {
    pub(super) fn nuevo(estado: &'a AppState, tipo: TipoNota) -> Self {
        Self { estado, tipo }
    }

    pub(super) async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasFactura>, InfraError> {
        match self.tipo {
            TipoNota::Credito => Ok(self
                .estado
                .notas_credito
                .listar_por_factura(empresa_id, usuario_id, factura_id)
                .await?
                .map(resumen_desde_credito)),
            TipoNota::Debito => Ok(self
                .estado
                .notas_debito
                .listar_por_factura(empresa_id, usuario_id, factura_id)
                .await?
                .map(resumen_desde_debito)),
        }
    }

    pub(super) async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNota,
    ) -> Result<ResultadoCrearNota, InfraError> {
        match self.tipo {
            TipoNota::Credito => {
                let solicitud = nueva_a_credito(nueva);
                Ok(resultado_crear_desde_credito(
                    self.estado
                        .notas_credito
                        .crear_borrador(empresa_id, usuario_id, factura_id, &solicitud)
                        .await?,
                ))
            }
            TipoNota::Debito => {
                let solicitud = nueva_a_debito(nueva);
                Ok(resultado_crear_desde_debito(
                    self.estado
                        .notas_debito
                        .crear_borrador(empresa_id, usuario_id, factura_id, &solicitud)
                        .await?,
                ))
            }
        }
    }

    pub(super) async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Option<NotaRegistro>, InfraError> {
        match self.tipo {
            TipoNota::Credito => Ok(self
                .estado
                .notas_credito
                .obtener(empresa_id, usuario_id, nota_id)
                .await?
                .map(registro_desde_credito)),
            TipoNota::Debito => Ok(self
                .estado
                .notas_debito
                .obtener(empresa_id, usuario_id, nota_id)
                .await?
                .map(registro_desde_debito)),
        }
    }

    pub(super) async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        nueva: &NuevaNota,
    ) -> Result<ResultadoEdicionNota, InfraError> {
        match self.tipo {
            TipoNota::Credito => {
                let solicitud = nueva_a_credito(nueva);
                Ok(resultado_edicion_desde_credito(
                    self.estado
                        .notas_credito
                        .reemplazar_borrador(empresa_id, usuario_id, nota_id, &solicitud)
                        .await?,
                ))
            }
            TipoNota::Debito => {
                let solicitud = nueva_a_debito(nueva);
                Ok(resultado_edicion_desde_debito(
                    self.estado
                        .notas_debito
                        .reemplazar_borrador(empresa_id, usuario_id, nota_id, &solicitud)
                        .await?,
                ))
            }
        }
    }

    pub(super) async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<ResultadoReservaNota, InfraError> {
        match self.tipo {
            TipoNota::Credito => Ok(resultado_reserva_desde_credito(
                self.estado
                    .notas_credito
                    .reservar_emision(empresa_id, usuario_id, nota_id, clave, updated_at)
                    .await?,
            )),
            TipoNota::Debito => Ok(resultado_reserva_desde_debito(
                self.estado
                    .notas_debito
                    .reservar_emision(empresa_id, usuario_id, nota_id, clave, updated_at)
                    .await?,
            )),
        }
    }

    pub(super) async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNota, InfraError> {
        match self.tipo {
            TipoNota::Credito => Ok(resultado_actualizacion_desde_credito(
                self.estado
                    .notas_credito
                    .registrar_resultado_emision(empresa_id, usuario_id, nota_id, actualizacion)
                    .await?,
            )),
            TipoNota::Debito => Ok(resultado_actualizacion_desde_debito(
                self.estado
                    .notas_debito
                    .registrar_resultado_emision(empresa_id, usuario_id, nota_id, actualizacion)
                    .await?,
            )),
        }
    }

    pub(super) async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        match self.tipo {
            TipoNota::Credito => {
                self.estado
                    .notas_credito
                    .registrar_evento(empresa_id, usuario_id, nota_id, evento, detalle)
                    .await
            }
            TipoNota::Debito => {
                self.estado
                    .notas_debito
                    .registrar_evento(empresa_id, usuario_id, nota_id, evento, detalle)
                    .await
            }
        }
    }

    pub(super) async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        match self.tipo {
            TipoNota::Credito => {
                self.estado
                    .notas_credito
                    .clave_ya_usada(empresa_id, usuario_id, nota_id, clave)
                    .await
            }
            TipoNota::Debito => {
                self.estado
                    .notas_debito
                    .clave_ya_usada(empresa_id, usuario_id, nota_id, clave)
                    .await
            }
        }
    }

    pub(super) async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        match self.tipo {
            TipoNota::Credito => {
                self.estado
                    .notas_credito
                    .intento_vigente(empresa_id, usuario_id, nota_id)
                    .await
            }
            TipoNota::Debito => {
                self.estado
                    .notas_debito
                    .intento_vigente(empresa_id, usuario_id, nota_id)
                    .await
            }
        }
    }

    pub(super) async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNota, InfraError> {
        match self.tipo {
            TipoNota::Credito => Ok(resultado_actualizacion_desde_credito(
                self.estado
                    .notas_credito
                    .liberar_por_administrador(
                        empresa_id,
                        usuario_id,
                        nota_id,
                        clave_esperada,
                        motivo,
                    )
                    .await?,
            )),
            TipoNota::Debito => Ok(resultado_actualizacion_desde_debito(
                self.estado
                    .notas_debito
                    .liberar_por_administrador(
                        empresa_id,
                        usuario_id,
                        nota_id,
                        clave_esperada,
                        motivo,
                    )
                    .await?,
            )),
        }
    }
}

fn nueva_a_credito(nueva: &NuevaNota) -> NuevaNotaCredito {
    NuevaNotaCredito {
        motivo_correccion_id: nueva.motivo_correccion_id.clone(),
        observaciones: nueva.observaciones.clone(),
        borrador: nueva.borrador.clone(),
        totales: nueva.totales.clone(),
    }
}

fn nueva_a_debito(nueva: &NuevaNota) -> NuevaNotaDebito {
    NuevaNotaDebito {
        motivo_correccion_id: nueva.motivo_correccion_id.clone(),
        observaciones: nueva.observaciones.clone(),
        borrador: nueva.borrador.clone(),
        totales: nueva.totales.clone(),
    }
}

fn registro_desde_credito(nota: NotaCreditoRegistro) -> NotaRegistro {
    NotaRegistro {
        id: nota.id,
        empresa_id: nota.empresa_id,
        factura_id: nota.factura_id,
        estado: nota.estado,
        motivo_correccion_id: nota.motivo_correccion_id,
        observaciones: nota.observaciones,
        borrador: nota.borrador,
        totales: nota.totales,
        clave_idempotencia: nota.clave_idempotencia,
        contenido_bloqueado: nota.contenido_bloqueado,
        intento_actual: nota.intento_actual,
        referencia_proveedor: nota.referencia_proveedor,
        numero_proveedor: nota.numero_proveedor,
        envio_proveedor_uuid: nota.envio_proveedor_uuid,
        mensaje_proveedor: nota.mensaje_proveedor,
        codigo_resultado: nota.codigo_resultado,
        errores_validacion: nota.errores_validacion,
        tiene_pdf: nota.tiene_pdf,
        tiene_xml: nota.tiene_xml,
        emitida_en: nota.emitida_en,
        created_by: nota.created_by,
        created_at: nota.created_at,
        updated_at: nota.updated_at,
    }
}

fn registro_desde_debito(nota: NotaDebitoRegistro) -> NotaRegistro {
    NotaRegistro {
        id: nota.id,
        empresa_id: nota.empresa_id,
        factura_id: nota.factura_id,
        estado: nota.estado,
        motivo_correccion_id: nota.motivo_correccion_id,
        observaciones: nota.observaciones,
        borrador: nota.borrador,
        totales: nota.totales,
        clave_idempotencia: nota.clave_idempotencia,
        contenido_bloqueado: nota.contenido_bloqueado,
        intento_actual: nota.intento_actual,
        referencia_proveedor: nota.referencia_proveedor,
        numero_proveedor: nota.numero_proveedor,
        envio_proveedor_uuid: nota.envio_proveedor_uuid,
        mensaje_proveedor: nota.mensaje_proveedor,
        codigo_resultado: nota.codigo_resultado,
        errores_validacion: nota.errores_validacion,
        tiene_pdf: nota.tiene_pdf,
        tiene_xml: nota.tiene_xml,
        emitida_en: nota.emitida_en,
        created_by: nota.created_by,
        created_at: nota.created_at,
        updated_at: nota.updated_at,
    }
}

fn resumen_desde_credito(resumen: ResumenNotasCreditoFactura) -> ResumenNotasFactura {
    ResumenNotasFactura {
        invoice_total: resumen.invoice_total,
        acumulado_total: resumen.credited_total,
        available_balance: Some(resumen.available_balance),
        items: resumen
            .items
            .into_iter()
            .map(registro_desde_credito)
            .collect(),
    }
}

fn resumen_desde_debito(resumen: ResumenNotasDebitoFactura) -> ResumenNotasFactura {
    ResumenNotasFactura {
        invoice_total: resumen.invoice_total,
        acumulado_total: resumen.debited_total,
        available_balance: None,
        items: resumen
            .items
            .into_iter()
            .map(registro_desde_debito)
            .collect(),
    }
}

fn resultado_crear_desde_credito(resultado: ResultadoCrearNotaCredito) -> ResultadoCrearNota {
    match resultado {
        ResultadoCrearNotaCredito::Creada(nota) => {
            ResultadoCrearNota::Creada(Box::new(registro_desde_credito(*nota)))
        }
        ResultadoCrearNotaCredito::FacturaNoEncontrada => ResultadoCrearNota::FacturaNoEncontrada,
        ResultadoCrearNotaCredito::FacturaNoAutorizada => ResultadoCrearNota::FacturaNoAutorizada,
        ResultadoCrearNotaCredito::TotalNoPositivo => ResultadoCrearNota::TotalNoPositivo,
        ResultadoCrearNotaCredito::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        } => ResultadoCrearNota::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        },
    }
}

fn resultado_crear_desde_debito(resultado: ResultadoCrearNotaDebito) -> ResultadoCrearNota {
    match resultado {
        ResultadoCrearNotaDebito::Creada(nota) => {
            ResultadoCrearNota::Creada(Box::new(registro_desde_debito(*nota)))
        }
        ResultadoCrearNotaDebito::FacturaNoEncontrada => ResultadoCrearNota::FacturaNoEncontrada,
        ResultadoCrearNotaDebito::FacturaNoAutorizada => ResultadoCrearNota::FacturaNoAutorizada,
        ResultadoCrearNotaDebito::TotalNoPositivo => ResultadoCrearNota::TotalNoPositivo,
    }
}

fn resultado_edicion_desde_credito(resultado: ResultadoEdicionNotaCredito) -> ResultadoEdicionNota {
    match resultado {
        ResultadoEdicionNotaCredito::Actualizada(nota) => {
            ResultadoEdicionNota::Actualizada(Box::new(registro_desde_credito(*nota)))
        }
        ResultadoEdicionNotaCredito::NoEncontrada => ResultadoEdicionNota::NoEncontrada,
        ResultadoEdicionNotaCredito::NoEditable => ResultadoEdicionNota::NoEditable,
        ResultadoEdicionNotaCredito::ContenidoBloqueado => ResultadoEdicionNota::ContenidoBloqueado,
        ResultadoEdicionNotaCredito::FacturaNoAutorizada => {
            ResultadoEdicionNota::FacturaNoAutorizada
        }
        ResultadoEdicionNotaCredito::TotalNoPositivo => ResultadoEdicionNota::TotalNoPositivo,
        ResultadoEdicionNotaCredito::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        } => ResultadoEdicionNota::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        },
    }
}

fn resultado_edicion_desde_debito(resultado: ResultadoEdicionNotaDebito) -> ResultadoEdicionNota {
    match resultado {
        ResultadoEdicionNotaDebito::Actualizada(nota) => {
            ResultadoEdicionNota::Actualizada(Box::new(registro_desde_debito(*nota)))
        }
        ResultadoEdicionNotaDebito::NoEncontrada => ResultadoEdicionNota::NoEncontrada,
        ResultadoEdicionNotaDebito::NoEditable => ResultadoEdicionNota::NoEditable,
        ResultadoEdicionNotaDebito::ContenidoBloqueado => ResultadoEdicionNota::ContenidoBloqueado,
        ResultadoEdicionNotaDebito::FacturaNoAutorizada => {
            ResultadoEdicionNota::FacturaNoAutorizada
        }
        ResultadoEdicionNotaDebito::TotalNoPositivo => ResultadoEdicionNota::TotalNoPositivo,
    }
}

fn resultado_reserva_desde_credito(resultado: ResultadoReservaNotaCredito) -> ResultadoReservaNota {
    match resultado {
        ResultadoReservaNotaCredito::Reservada {
            nota,
            referencia_factura,
        } => ResultadoReservaNota::Reservada {
            nota: Box::new(registro_desde_credito(*nota)),
            referencia_factura,
        },
        ResultadoReservaNotaCredito::YaSolicitada(nota) => {
            ResultadoReservaNota::YaSolicitada(Box::new(registro_desde_credito(*nota)))
        }
        ResultadoReservaNotaCredito::NoEncontrada => ResultadoReservaNota::NoEncontrada,
        ResultadoReservaNotaCredito::FacturaNoAutorizada => {
            ResultadoReservaNota::FacturaNoAutorizada
        }
        ResultadoReservaNotaCredito::ReferenciaFacturaIncompleta => {
            ResultadoReservaNota::ReferenciaFacturaIncompleta
        }
        ResultadoReservaNotaCredito::Conflicto => ResultadoReservaNota::Conflicto,
        ResultadoReservaNotaCredito::ClaveEnOtraNota => ResultadoReservaNota::ClaveEnOtraNota,
        ResultadoReservaNotaCredito::Desactualizada => ResultadoReservaNota::Desactualizada,
        ResultadoReservaNotaCredito::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        } => ResultadoReservaNota::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        },
    }
}

fn resultado_reserva_desde_debito(resultado: ResultadoReservaNotaDebito) -> ResultadoReservaNota {
    match resultado {
        ResultadoReservaNotaDebito::Reservada {
            nota,
            referencia_factura,
        } => ResultadoReservaNota::Reservada {
            nota: Box::new(registro_desde_debito(*nota)),
            referencia_factura,
        },
        ResultadoReservaNotaDebito::YaSolicitada(nota) => {
            ResultadoReservaNota::YaSolicitada(Box::new(registro_desde_debito(*nota)))
        }
        ResultadoReservaNotaDebito::NoEncontrada => ResultadoReservaNota::NoEncontrada,
        ResultadoReservaNotaDebito::FacturaNoAutorizada => {
            ResultadoReservaNota::FacturaNoAutorizada
        }
        ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta => {
            ResultadoReservaNota::ReferenciaFacturaIncompleta
        }
        ResultadoReservaNotaDebito::Conflicto => ResultadoReservaNota::Conflicto,
        ResultadoReservaNotaDebito::ClaveEnOtraNota => ResultadoReservaNota::ClaveEnOtraNota,
        ResultadoReservaNotaDebito::Desactualizada => ResultadoReservaNota::Desactualizada,
    }
}

fn resultado_actualizacion_desde_credito(
    resultado: ResultadoActualizacionNotaCredito,
) -> ResultadoActualizacionNota {
    match resultado {
        ResultadoActualizacionNotaCredito::Actualizada(nota) => {
            ResultadoActualizacionNota::Actualizada(Box::new(registro_desde_credito(*nota)))
        }
        ResultadoActualizacionNotaCredito::NoEncontrada => ResultadoActualizacionNota::NoEncontrada,
        ResultadoActualizacionNotaCredito::EstadoNoAdmitido => {
            ResultadoActualizacionNota::EstadoNoAdmitido
        }
    }
}

fn resultado_actualizacion_desde_debito(
    resultado: ResultadoActualizacionNotaDebito,
) -> ResultadoActualizacionNota {
    match resultado {
        ResultadoActualizacionNotaDebito::Actualizada(nota) => {
            ResultadoActualizacionNota::Actualizada(Box::new(registro_desde_debito(*nota)))
        }
        ResultadoActualizacionNotaDebito::NoEncontrada => ResultadoActualizacionNota::NoEncontrada,
        ResultadoActualizacionNotaDebito::EstadoNoAdmitido => {
            ResultadoActualizacionNota::EstadoNoAdmitido
        }
    }
}
