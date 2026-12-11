use serde::Deserialize;
use serde_json::value::RawValue;
use uuid::Uuid;

use super::dinero::monto_desde_json;
use super::error::MaticertsError;
use super::tipos::{Cotizacion, Orden, OrdenCreada};
use super::validacion::validar_cantidad_y_anios;

const MONEDA_COP: &str = "COP";

#[derive(Deserialize)]
pub(super) struct ConRegistros<T> {
    #[serde(rename = "dataRecords")]
    pub(super) registros: Contenedor<T>,
}

#[derive(Deserialize)]
pub(super) struct Contenedor<T> {
    pub(super) data: T,
}

#[derive(Deserialize)]
pub(super) struct ConData<T> {
    pub(super) data: T,
}

#[derive(Deserialize)]
pub(super) struct CuentaRegistrada {
    pub(super) id: i64,
}

#[derive(Deserialize)]
pub(super) struct CotizacionDatos {
    currency: String,
    quantity: u32,
    vigencia: u8,
    total: Box<RawValue>,
}

impl CotizacionDatos {
    pub(super) fn a_cotizacion(
        self,
        cantidad: u32,
        anios: u8,
    ) -> Result<Cotizacion, MaticertsError> {
        if self.currency != MONEDA_COP || self.quantity != cantidad || self.vigencia != anios {
            return Err(MaticertsError::RespuestaInvalida);
        }
        let total_cop =
            monto_desde_json(&self.total).map_err(|_| MaticertsError::RespuestaInvalida)?;
        Ok(Cotizacion {
            cantidad,
            anios,
            total_cop,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct OrdenDatos {
    uuid: Uuid,
    company_id: i64,
    quantity: u32,
    vigencia: u8,
    currency: String,
    status: String,
    total_amount: Box<RawValue>,
}

impl OrdenDatos {
    pub(super) fn a_orden(self, orden_id: Uuid, cuenta_id: i64) -> Result<Orden, MaticertsError> {
        if self.uuid != orden_id || self.company_id != cuenta_id {
            return Err(MaticertsError::OrdenInvalida);
        }
        validar_cantidad_y_anios(self.quantity, self.vigencia)
            .map_err(|_| MaticertsError::OrdenInvalida)?;
        if self.currency != MONEDA_COP || self.status.trim().is_empty() {
            return Err(MaticertsError::OrdenInvalida);
        }
        let total_cop =
            monto_desde_json(&self.total_amount).map_err(|_| MaticertsError::OrdenInvalida)?;
        Ok(Orden {
            orden_id,
            cuenta_id,
            cantidad: self.quantity,
            anios: self.vigencia,
            total_cop,
            estado: self.status,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct OrdenCreadaDatos {
    order_id: Uuid,
    total_amount: Box<RawValue>,
}

impl OrdenCreadaDatos {
    pub(super) fn a_orden_creada(self) -> Result<OrdenCreada, MaticertsError> {
        let total_cop = monto_desde_json(&self.total_amount)?;
        Ok(OrdenCreada {
            orden_id: self.order_id,
            total_cop,
        })
    }
}
