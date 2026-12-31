use chrono::{DateTime, Utc};
use coral_domain::facturas::{Borrador, EstadoFactura, ReferenciaFacturaAutorizada, Totales};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::error::InfraError;

use super::super::notas::{
    NotaRegistro, NuevaNota, ResultadoActualizacionNota, ResultadoCrearNota, ResultadoEdicionNota,
    ResultadoReservaNota, ResumenNotasFactura,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotaDebitoRegistro {
    pub id: Uuid,
    pub empresa_id: Uuid,
    pub factura_id: Uuid,
    pub estado: EstadoFactura,
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub borrador: Borrador,
    pub totales: Totales,
    pub clave_idempotencia: Option<String>,
    pub contenido_bloqueado: bool,
    pub intento_actual: i32,
    pub referencia_proveedor: Option<String>,
    pub numero_proveedor: Option<String>,
    pub envio_proveedor_uuid: Option<String>,
    pub mensaje_proveedor: Option<String>,
    pub codigo_resultado: Option<String>,
    pub errores_validacion: Vec<String>,
    pub tiene_pdf: bool,
    pub tiene_xml: bool,
    pub emitida_en: Option<DateTime<Utc>>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl NotaDebitoRegistro {
    pub fn admite_conciliacion(&self) -> bool {
        self.estado.admite_conciliacion() || self.esta_liberada()
    }

    pub fn esta_liberada(&self) -> bool {
        self.estado == EstadoFactura::Draft && self.contenido_bloqueado
    }
}

impl From<NotaRegistro> for NotaDebitoRegistro {
    fn from(nota: NotaRegistro) -> Self {
        Self {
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenNotasDebitoFactura {
    pub invoice_total: Decimal,
    pub debited_total: Decimal,
    pub items: Vec<NotaDebitoRegistro>,
}

impl From<ResumenNotasFactura> for ResumenNotasDebitoFactura {
    fn from(resumen: ResumenNotasFactura) -> Self {
        Self {
            invoice_total: resumen.invoice_total,
            debited_total: resumen.acumulado_total,
            items: resumen
                .items
                .into_iter()
                .map(NotaDebitoRegistro::from)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NuevaNotaDebito {
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub borrador: Borrador,
    pub totales: Totales,
}

impl From<&NuevaNotaDebito> for NuevaNota {
    fn from(nueva: &NuevaNotaDebito) -> Self {
        Self {
            motivo_correccion_id: nueva.motivo_correccion_id.clone(),
            observaciones: nueva.observaciones.clone(),
            borrador: nueva.borrador.clone(),
            totales: nueva.totales.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoCrearNotaDebito {
    Creada(Box<NotaDebitoRegistro>),
    FacturaNoEncontrada,
    FacturaNoAutorizada,
    TotalNoPositivo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEdicionNotaDebito {
    Actualizada(Box<NotaDebitoRegistro>),
    NoEncontrada,
    NoEditable,
    ContenidoBloqueado,
    FacturaNoAutorizada,
    TotalNoPositivo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoReservaNotaDebito {
    Reservada {
        nota: Box<NotaDebitoRegistro>,
        referencia_factura: ReferenciaFacturaAutorizada,
    },
    YaSolicitada(Box<NotaDebitoRegistro>),
    NoEncontrada,
    FacturaNoAutorizada,
    ReferenciaFacturaIncompleta,
    Conflicto,
    ClaveEnOtraNota,
    Desactualizada,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoActualizacionNotaDebito {
    Actualizada(Box<NotaDebitoRegistro>),
    NoEncontrada,
    EstadoNoAdmitido,
}

impl From<ResultadoActualizacionNota> for ResultadoActualizacionNotaDebito {
    fn from(resultado: ResultadoActualizacionNota) -> Self {
        match resultado {
            ResultadoActualizacionNota::Actualizada(nota) => {
                Self::Actualizada(Box::new((*nota).into()))
            }
            ResultadoActualizacionNota::NoEncontrada => Self::NoEncontrada,
            ResultadoActualizacionNota::EstadoNoAdmitido => Self::EstadoNoAdmitido,
        }
    }
}

pub(super) fn convertir_resultado_crear(
    resultado: ResultadoCrearNota,
) -> Result<ResultadoCrearNotaDebito, InfraError> {
    match resultado {
        ResultadoCrearNota::Creada(nota) => {
            Ok(ResultadoCrearNotaDebito::Creada(Box::new((*nota).into())))
        }
        ResultadoCrearNota::FacturaNoEncontrada => {
            Ok(ResultadoCrearNotaDebito::FacturaNoEncontrada)
        }
        ResultadoCrearNota::FacturaNoAutorizada => {
            Ok(ResultadoCrearNotaDebito::FacturaNoAutorizada)
        }
        ResultadoCrearNota::TotalNoPositivo => Ok(ResultadoCrearNotaDebito::TotalNoPositivo),
        ResultadoCrearNota::ExcedeSaldoDisponible { .. } => {
            Err(InfraError::SaldoNotaCreditoExcedido)
        }
    }
}

pub(super) fn convertir_resultado_edicion(
    resultado: ResultadoEdicionNota,
) -> Result<ResultadoEdicionNotaDebito, InfraError> {
    match resultado {
        ResultadoEdicionNota::Actualizada(nota) => Ok(ResultadoEdicionNotaDebito::Actualizada(
            Box::new((*nota).into()),
        )),
        ResultadoEdicionNota::NoEncontrada => Ok(ResultadoEdicionNotaDebito::NoEncontrada),
        ResultadoEdicionNota::NoEditable => Ok(ResultadoEdicionNotaDebito::NoEditable),
        ResultadoEdicionNota::ContenidoBloqueado => {
            Ok(ResultadoEdicionNotaDebito::ContenidoBloqueado)
        }
        ResultadoEdicionNota::FacturaNoAutorizada => {
            Ok(ResultadoEdicionNotaDebito::FacturaNoAutorizada)
        }
        ResultadoEdicionNota::TotalNoPositivo => Ok(ResultadoEdicionNotaDebito::TotalNoPositivo),
        ResultadoEdicionNota::ExcedeSaldoDisponible { .. } => {
            Err(InfraError::SaldoNotaCreditoExcedido)
        }
    }
}

pub(super) fn convertir_resultado_reserva(
    resultado: ResultadoReservaNota,
) -> Result<ResultadoReservaNotaDebito, InfraError> {
    match resultado {
        ResultadoReservaNota::Reservada {
            nota,
            referencia_factura,
        } => Ok(ResultadoReservaNotaDebito::Reservada {
            nota: Box::new((*nota).into()),
            referencia_factura,
        }),
        ResultadoReservaNota::YaSolicitada(nota) => Ok(ResultadoReservaNotaDebito::YaSolicitada(
            Box::new((*nota).into()),
        )),
        ResultadoReservaNota::NoEncontrada => Ok(ResultadoReservaNotaDebito::NoEncontrada),
        ResultadoReservaNota::FacturaNoAutorizada => {
            Ok(ResultadoReservaNotaDebito::FacturaNoAutorizada)
        }
        ResultadoReservaNota::ReferenciaFacturaIncompleta => {
            Ok(ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta)
        }
        ResultadoReservaNota::Conflicto => Ok(ResultadoReservaNotaDebito::Conflicto),
        ResultadoReservaNota::ClaveEnOtraNota => Ok(ResultadoReservaNotaDebito::ClaveEnOtraNota),
        ResultadoReservaNota::Desactualizada => Ok(ResultadoReservaNotaDebito::Desactualizada),
        ResultadoReservaNota::ExcedeSaldoDisponible { .. } => {
            Err(InfraError::SaldoNotaCreditoExcedido)
        }
    }
}

#[cfg(test)]
mod tests {
    use coral_domain::facturas::{ClienteBorrador, FormaPago, MetodoPago, TipoOrganizacion};

    use super::*;

    fn borrador_base() -> Borrador {
        Borrador {
            issue_date: "2026-04-01".to_owned(),
            due_date: None,
            currency: "COP".to_owned(),
            payment_form: FormaPago::Cash,
            payment_method: MetodoPago::Cash,
            customer: ClienteBorrador {
                document_type: "CC".to_owned(),
                document_number: "123456789".to_owned(),
                name: "Cliente Prueba".to_owned(),
                email: "cliente@ejemplo.test".to_owned(),
                address: "Calle 1".to_owned(),
                city: "Bogota".to_owned(),
                phone: "3000000000".to_owned(),
                dv: String::new(),
                type_organization: TipoOrganizacion::Person,
            },
            items: Vec::new(),
            notes: String::new(),
        }
    }

    fn nota_registro_base(estado: EstadoFactura, contenido_bloqueado: bool) -> NotaRegistro {
        let ahora = Utc::now();
        NotaRegistro {
            id: Uuid::new_v4(),
            empresa_id: Uuid::new_v4(),
            factura_id: Uuid::new_v4(),
            estado,
            motivo_correccion_id: "1".to_owned(),
            observaciones: Some("intereses".to_owned()),
            borrador: borrador_base(),
            totales: Totales {
                subtotal: Decimal::new(10000, 2),
                descuento: Decimal::ZERO,
                impuesto: Decimal::new(1900, 2),
                total: Decimal::new(11900, 2),
            },
            clave_idempotencia: Some("clave-nd-1".to_owned()),
            contenido_bloqueado,
            intento_actual: 1,
            referencia_proveedor: Some("cude-nd-1".to_owned()),
            numero_proveedor: Some("ND1".to_owned()),
            envio_proveedor_uuid: Some("uuid-envio-nd".to_owned()),
            mensaje_proveedor: None,
            codigo_resultado: None,
            errores_validacion: Vec::new(),
            tiene_pdf: true,
            tiene_xml: true,
            emitida_en: Some(ahora),
            created_by: Uuid::new_v4(),
            created_at: ahora,
            updated_at: ahora,
        }
    }

    #[test]
    fn convierte_registro_resumen_y_nueva_nota_debito() {
        let base = nota_registro_base(EstadoFactura::Draft, true);
        let id = base.id;
        let registro = NotaDebitoRegistro::from(base.clone());
        assert_eq!(registro.id, id);
        assert!(registro.esta_liberada());
        assert!(registro.admite_conciliacion());

        let resumen = ResumenNotasDebitoFactura::from(ResumenNotasFactura {
            invoice_total: Decimal::new(20000, 2),
            acumulado_total: Decimal::new(11900, 2),
            available_balance: None,
            items: vec![base],
        });
        assert_eq!(resumen.invoice_total, Decimal::new(20000, 2));
        assert_eq!(resumen.debited_total, Decimal::new(11900, 2));
        assert_eq!(resumen.items.len(), 1);
        assert_eq!(resumen.items[0].id, id);

        let nueva_debito = NuevaNotaDebito {
            motivo_correccion_id: "3".to_owned(),
            observaciones: Some("gasto adicional".to_owned()),
            borrador: borrador_base(),
            totales: Totales {
                subtotal: Decimal::new(5000, 2),
                descuento: Decimal::ZERO,
                impuesto: Decimal::ZERO,
                total: Decimal::new(5000, 2),
            },
        };
        let nueva = NuevaNota::from(&nueva_debito);
        assert_eq!(nueva.motivo_correccion_id, "3");
        assert_eq!(nueva.observaciones.as_deref(), Some("gasto adicional"));
        assert_eq!(nueva.totales.total, Decimal::new(5000, 2));
    }

    #[test]
    fn convierte_resultados_de_nota_debito_y_rechaza_exceso_de_saldo() {
        let base = nota_registro_base(EstadoFactura::Authorized, false);
        let id = base.id;

        let creada = convertir_resultado_crear(ResultadoCrearNota::Creada(Box::new(base.clone())))
            .expect("creacion valida");
        assert!(matches!(creada, ResultadoCrearNotaDebito::Creada(n) if n.id == id));

        let error_saldo = convertir_resultado_crear(ResultadoCrearNota::ExcedeSaldoDisponible {
            total_factura: Decimal::new(10000, 2),
            total_acreditado: Decimal::new(8000, 2),
            saldo_disponible: Decimal::new(2000, 2),
        });
        assert!(matches!(
            error_saldo,
            Err(InfraError::SaldoNotaCreditoExcedido)
        ));

        let editada =
            convertir_resultado_edicion(ResultadoEdicionNota::Actualizada(Box::new(base.clone())))
                .expect("edicion valida");
        assert!(matches!(editada, ResultadoEdicionNotaDebito::Actualizada(n) if n.id == id));

        let actualizada = ResultadoActualizacionNotaDebito::from(
            ResultadoActualizacionNota::Actualizada(Box::new(base)),
        );
        assert!(matches!(
            actualizada,
            ResultadoActualizacionNotaDebito::Actualizada(n) if n.id == id
        ));
    }
}
