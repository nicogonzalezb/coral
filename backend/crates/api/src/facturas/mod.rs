mod acceso;
mod borradores;
mod calculo;
mod conciliacion;
mod config_emision;
mod consulta;
mod correo;
pub(crate) mod cuerpo;
mod documentos;
mod emision;
mod errores;
mod estado_dian;
mod estado_proveedor;
mod evento_pendiente;
mod historial;
mod idempotencia;
mod liberacion;
mod motivos_correccion;
mod notas_credito;
mod notas_debito;
mod proveedor_api;
mod respuesta_factura;
mod respuestas;
mod resultado_emision;
mod solicitud;
mod ultimo_documento;

use axum::routing::{get, post};
use axum::Router;

use crate::app::AppState;
use borradores::{actualizar_factura, crear_factura, listar_facturas, obtener_factura};
use calculo::calcular_totales;
use conciliacion::conciliar_factura;
use correo::reenviar_correo;
use documentos::descargar_documento;
use emision::emitir_factura;
use estado_dian::estado_dian;
use estado_proveedor::estado_proveedor;
use historial::historial_proveedor;
use liberacion::liberar_factura;
use motivos_correccion::motivos_correccion;
use notas_credito::{
    actualizar_nota_credito, conciliar_nota_credito, crear_nota_credito, emitir_nota_credito,
    liberar_nota_credito, listar_notas_credito, obtener_nota_credito,
};
use notas_debito::{
    actualizar_nota_debito, conciliar_nota_debito, crear_nota_debito, emitir_nota_debito,
    liberar_nota_debito, listar_notas_debito, obtener_nota_debito,
};
use ultimo_documento::ultimo_documento_proveedor;

pub fn rutas_facturas() -> Router<AppState> {
    Router::new()
        .route(
            "/companies/{company_id}/invoices",
            get(listar_facturas).post(crear_factura),
        )
        .route(
            "/companies/{company_id}/invoices/provider-history",
            get(historial_proveedor),
        )
        .route(
            "/companies/{company_id}/invoices/provider-status",
            get(estado_proveedor),
        )
        .route(
            "/companies/{company_id}/invoices/provider-last",
            get(ultimo_documento_proveedor),
        )
        .route(
            "/companies/{company_id}/invoices/dian-status/{track_id}",
            get(estado_dian),
        )
        .route(
            "/companies/{company_id}/catalogs/correction-notes",
            get(motivos_correccion),
        )
        .route(
            "/companies/{company_id}/invoices/calculate",
            post(calcular_totales),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/issue",
            post(emitir_factura),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/reconcile",
            post(conciliar_factura),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/release",
            post(liberar_factura),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/send-email",
            post(reenviar_correo),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/documents/{kind}",
            get(descargar_documento),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/credit-notes",
            get(listar_notas_credito).post(crear_nota_credito),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}/debit-notes",
            get(listar_notas_debito).post(crear_nota_debito),
        )
        .route(
            "/companies/{company_id}/invoices/{invoice_id}",
            get(obtener_factura).patch(actualizar_factura),
        )
        .route(
            "/companies/{company_id}/credit-notes/{credit_note_id}/issue",
            post(emitir_nota_credito),
        )
        .route(
            "/companies/{company_id}/credit-notes/{credit_note_id}/reconcile",
            post(conciliar_nota_credito),
        )
        .route(
            "/companies/{company_id}/credit-notes/{credit_note_id}/release",
            post(liberar_nota_credito),
        )
        .route(
            "/companies/{company_id}/credit-notes/{credit_note_id}",
            get(obtener_nota_credito).patch(actualizar_nota_credito),
        )
        .route(
            "/companies/{company_id}/debit-notes/{debit_note_id}/issue",
            post(emitir_nota_debito),
        )
        .route(
            "/companies/{company_id}/debit-notes/{debit_note_id}/reconcile",
            post(conciliar_nota_debito),
        )
        .route(
            "/companies/{company_id}/debit-notes/{debit_note_id}/release",
            post(liberar_nota_debito),
        )
        .route(
            "/companies/{company_id}/debit-notes/{debit_note_id}",
            get(obtener_nota_debito).patch(actualizar_nota_debito),
        )
}
