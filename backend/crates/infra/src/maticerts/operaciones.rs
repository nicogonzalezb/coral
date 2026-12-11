use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

use super::cliente::ClienteMaticerts;
use super::error::MaticertsError;
use super::respuestas::{
    ConData, ConRegistros, CotizacionDatos, CuentaRegistrada, OrdenCreadaDatos, OrdenDatos,
};
use super::tipos::{Cotizacion, Orden, OrdenCreada, PagoAceptadoPorProveedor, TokenPagoWompi};
use super::transporte::Peticion;
use super::validacion::{validar_cantidad_y_anios, validar_total_autorizado};

const ESTADO_PENDIENTE: &str = "PENDING";

#[derive(Serialize)]
struct CuerpoOrden {
    quantity: u32,
    vigencia: u8,
}

#[derive(Serialize)]
struct CuerpoPago<'a> {
    payment_token: &'a str,
}

impl ClienteMaticerts {
    pub async fn cotizar(&self, cantidad: u32, anios: u8) -> Result<Cotizacion, MaticertsError> {
        self.validar_cantidad("cotizar", cantidad, anios)?;
        self.verificar_cuenta("cotizar").await?;
        let ruta = format!("/pricing?quantity={cantidad}&vigencia={anios}");
        let mut peticion = Peticion::consulta("cotizar", "/pricing", ruta);
        let respuesta: ConRegistros<CotizacionDatos> = self.ejecutar(&mut peticion).await?;
        respuesta.registros.data.a_cotizacion(cantidad, anios)
    }

    pub async fn crear_orden(
        &self,
        cantidad: u32,
        anios: u8,
    ) -> Result<OrdenCreada, MaticertsError> {
        self.validar_cantidad("crear_orden", cantidad, anios)?;
        self.verificar_cuenta("crear_orden").await?;
        let cuerpo = CuerpoOrden {
            quantity: cantidad,
            vigencia: anios,
        };
        let mut peticion = Peticion::mutacion("crear_orden", "/orders", "/orders", &cuerpo)?;
        let respuesta: ConData<OrdenCreadaDatos> = self.ejecutar(&mut peticion).await?;
        respuesta
            .data
            .a_orden_creada()
            .map_err(|_| self.fallo_de_contenido(&peticion))
    }

    pub async fn consultar_orden(&self, orden_id: Uuid) -> Result<Orden, MaticertsError> {
        let ruta = format!("/orders/{orden_id}");
        let mut peticion = Peticion::consulta("consultar_orden", "/orders/{uuid}", ruta);
        let cuerpo = self.enviar(&mut peticion).await?;
        self.decodificar::<ConRegistros<OrdenDatos>>(&peticion, &cuerpo)
            .map_err(|_| MaticertsError::OrdenInvalida)
            .and_then(|respuesta| respuesta.registros.data.a_orden(orden_id, self.cuenta_id))
            .map_err(|err| self.rechazo("consultar_orden", Some(orden_id), err))
    }

    pub async fn pagar_orden(
        &self,
        orden_id: Uuid,
        token_pago: &TokenPagoWompi,
        total_autorizado: Decimal,
    ) -> Result<PagoAceptadoPorProveedor, MaticertsError> {
        validar_total_autorizado(total_autorizado)
            .map_err(|err| self.rechazo("pagar_orden", Some(orden_id), err))?;
        self.verificar_cuenta("pagar_orden").await?;
        let orden = self.consultar_orden(orden_id).await?;
        validar_orden_pagable(&orden, total_autorizado)
            .map_err(|err| self.rechazo("pagar_orden", Some(orden_id), err))?;
        let cuerpo = CuerpoPago {
            payment_token: token_pago.valor(),
        };
        let ruta = format!("/orders/{orden_id}/pay");
        let mut peticion = Peticion::mutacion("pagar_orden", "/orders/{uuid}/pay", ruta, &cuerpo)?;
        self.enviar(&mut peticion).await?;
        tracing::info!(
            operacion = "pagar_orden",
            orden_id = %orden_id,
            cuenta_id = self.cuenta_id,
            "MATICERTS acepto la solicitud de pago; falta consultar la orden para confirmar el cobro"
        );
        Ok(PagoAceptadoPorProveedor { orden_id })
    }

    fn validar_cantidad(
        &self,
        operacion: &'static str,
        cantidad: u32,
        anios: u8,
    ) -> Result<(), MaticertsError> {
        validar_cantidad_y_anios(cantidad, anios).map_err(|err| self.rechazo(operacion, None, err))
    }

    async fn verificar_cuenta(&self, operacion: &'static str) -> Result<(), MaticertsError> {
        let mut peticion = Peticion::consulta("verificar_cuenta", "/company", "/company");
        let respuesta: ConRegistros<Vec<CuentaRegistrada>> = self
            .ejecutar(&mut peticion)
            .await
            .map_err(|err| match err {
                MaticertsError::RespuestaInvalida => {
                    self.rechazo(operacion, None, MaticertsError::CuentaNoVerificada)
                }
                otro => otro,
            })?;
        validar_cuenta_unica(&respuesta.registros.data, self.cuenta_id)
            .map_err(|err| self.rechazo(operacion, None, err))
    }

    fn rechazo(
        &self,
        operacion: &'static str,
        orden_id: Option<Uuid>,
        error: MaticertsError,
    ) -> MaticertsError {
        tracing::warn!(
            operacion,
            orden_id = ?orden_id,
            cuenta_id = self.cuenta_id,
            motivo = %error,
            "MATICERTS rechazo la operacion"
        );
        error
    }
}

fn validar_cuenta_unica(
    cuentas: &[CuentaRegistrada],
    cuenta_id: i64,
) -> Result<(), MaticertsError> {
    match cuentas {
        [unica] if unica.id == cuenta_id => Ok(()),
        _ => Err(MaticertsError::CuentaAjena),
    }
}

fn validar_orden_pagable(orden: &Orden, total_autorizado: Decimal) -> Result<(), MaticertsError> {
    if orden.estado != ESTADO_PENDIENTE {
        return Err(MaticertsError::OrdenNoPagable("la orden no esta pendiente"));
    }
    if orden.total_cop != total_autorizado {
        return Err(MaticertsError::OrdenNoPagable(
            "el total de la orden no coincide con el autorizado",
        ));
    }
    Ok(())
}
