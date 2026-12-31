use coral_domain::facturas::Totales;
use coral_domain::facturas::{totales_a_front, EstadoFactura};
use coral_infra::facturacion::{DatosAutorizacion, MotivoNoEnvio, ResultadoEmision};
use coral_infra::facturas::{ActualizacionEmision, ModoResultado};
use uuid::Uuid;

const MENSAJE_INCIERTO: &str =
    "Resultado de emisión incierto; use Conciliar para consultar el estado.";
const MENSAJE_AUTORIZACION_INCOMPLETA: &str =
    "El proveedor autorizó sin número o CUFE; use Conciliar más tarde.";
const MENSAJE_VALIDACION: &str =
    "Matías no aceptó los datos de la factura. Corrígelos y vuelve a enviarla.";

pub fn mapear_resultado_emision(
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoEmision,
    totales: &Totales,
) -> ActualizacionEmision {
    match resultado {
        ResultadoEmision::Autorizada(datos) => autorizada(empresa_id, factura_id, datos, totales),
        ResultadoEmision::Rechazada {
            mensaje,
            referencia_proveedor,
        } => rechazada(mensaje, referencia_proveedor.clone()),
        ResultadoEmision::ErrorValidacion { errores } => error_de_validacion(errores),
        ResultadoEmision::NoEnviada(motivo) => no_enviada(*motivo),
        ResultadoEmision::Desconocida {
            codigo,
            motivo,
            referencia_proveedor,
        } => desconocida(codigo, motivo, referencia_proveedor.clone()),
    }
}

fn autorizada(
    empresa_id: Uuid,
    factura_id: Uuid,
    datos: &DatosAutorizacion,
    totales: &Totales,
) -> ActualizacionEmision {
    if !identidad_autorizacion_completa(datos) {
        return autorizacion_incompleta(empresa_id, factura_id, datos);
    }
    let (mensaje, detalle) = nota_iva_si_aplica(empresa_id, factura_id, datos, totales);
    ActualizacionEmision {
        numero: datos.numero.clone(),
        clave_documento_dian: datos.cufe.clone(),
        envio_proveedor_uuid: datos.referencia_proveedor.clone(),
        mensaje_proveedor: mensaje,
        tiene_pdf: Some(datos.tiene_pdf),
        tiene_xml: Some(datos.tiene_xml),
        ..ActualizacionEmision::nueva(EstadoFactura::Authorized, "emision_autorizada", &detalle)
    }
}

fn identidad_autorizacion_completa(datos: &DatosAutorizacion) -> bool {
    datos.numero.as_ref().is_some_and(|s| !s.is_empty())
        && datos.cufe.as_ref().is_some_and(|s| !s.is_empty())
}

fn autorizacion_incompleta(
    empresa_id: Uuid,
    factura_id: Uuid,
    datos: &DatosAutorizacion,
) -> ActualizacionEmision {
    let tiene_numero = datos.numero.as_ref().is_some_and(|s| !s.is_empty());
    let tiene_cufe = datos.cufe.as_ref().is_some_and(|s| !s.is_empty());
    tracing::warn!(
        target: "coral_api::facturas::resultado_emision",
        operacion = "autorizacion_incompleta",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        tiene_numero = tiene_numero,
        tiene_cufe = tiene_cufe,
        "proveedor autorizo sin numero o cufe"
    );
    ActualizacionEmision {
        envio_proveedor_uuid: datos.referencia_proveedor.clone(),
        mensaje_proveedor: Some(MENSAJE_AUTORIZACION_INCOMPLETA.to_owned()),
        codigo: Some("incomplete_authorization"),
        ..ActualizacionEmision::nueva(
            EstadoFactura::Unknown,
            "autorizacion_incompleta",
            "autorizacion incompleta sin numero o cufe",
        )
    }
}

fn nota_iva_si_aplica(
    empresa_id: Uuid,
    factura_id: Uuid,
    datos: &DatosAutorizacion,
    totales: &Totales,
) -> (Option<String>, String) {
    if !datos.impuestos_reportados_vacios || totales.impuesto.is_zero() {
        return (None, "factura autorizada".to_owned());
    }
    let impuesto = totales_a_front(totales).tax;
    tracing::warn!(
        target: "coral_api::facturas::resultado_emision",
        operacion = "emision_iva_calculado",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        impuesto_calculado = %impuesto,
        "proveedor sin impuestos reportados"
    );
    let nota = format!("El proveedor no reportó impuestos; IVA calculado por coral: {impuesto}.");
    (Some(nota.clone()), nota)
}

fn rechazada(mensaje: &str, envio_proveedor_uuid: Option<String>) -> ActualizacionEmision {
    ActualizacionEmision {
        envio_proveedor_uuid,
        mensaje_proveedor: Some(mensaje.to_owned()),
        codigo: Some("dian_rejected"),
        ..ActualizacionEmision::nueva(
            EstadoFactura::Rejected,
            "emision_rechazada",
            &format!("emision rechazada: {mensaje}"),
        )
    }
}

fn error_de_validacion(errores: &[String]) -> ActualizacionEmision {
    ActualizacionEmision {
        mensaje_proveedor: Some(MENSAJE_VALIDACION.to_owned()),
        codigo: Some("provider_validation_failed"),
        errores_validacion: errores.to_vec(),
        ..ActualizacionEmision::nueva(
            EstadoFactura::ValidationError,
            "emision_error_validacion",
            &format!("error de validacion: {}", errores.join("; ")),
        )
    }
}

fn no_enviada(motivo: MotivoNoEnvio) -> ActualizacionEmision {
    ActualizacionEmision {
        mensaje_proveedor: Some(motivo.mensaje().to_owned()),
        codigo: Some(motivo.codigo()),
        modo: ModoResultado::RestaurarEstadoPrevio,
        ..ActualizacionEmision::nueva(
            EstadoFactura::Draft,
            "emision_no_enviada",
            &format!("documento no enviado: {}", motivo.codigo()),
        )
    }
}

fn desconocida(
    codigo: &'static str,
    motivo: &str,
    envio_proveedor_uuid: Option<String>,
) -> ActualizacionEmision {
    ActualizacionEmision {
        envio_proveedor_uuid,
        mensaje_proveedor: Some(MENSAJE_INCIERTO.to_owned()),
        codigo: Some(codigo),
        ..ActualizacionEmision::nueva(
            EstadoFactura::Unknown,
            "emision_desconocida",
            &format!("{codigo}: {motivo}"),
        )
    }
}

pub fn mapear_autorizacion_conciliacion(
    empresa_id: Uuid,
    factura_id: Uuid,
    datos: &DatosAutorizacion,
    totales: &Totales,
) -> ActualizacionEmision {
    let mut act = autorizada(empresa_id, factura_id, datos, totales);
    if act.estado == EstadoFactura::Authorized {
        act.evento = "conciliacion_autorizada".to_owned();
        act.detalle = "conciliacion autorizada".to_owned();
    } else {
        act.evento = "autorizacion_incompleta".to_owned();
        act.detalle = "conciliacion con autorizacion incompleta".to_owned();
    }
    act
}

pub fn mapear_rechazo_conciliacion(
    mensaje: &str,
    envio_proveedor_uuid: Option<String>,
) -> ActualizacionEmision {
    let mut act = rechazada(mensaje, envio_proveedor_uuid);
    act.evento = "conciliacion_rechazada".to_owned();
    act.detalle = format!("conciliacion rechazada: {mensaje}");
    act
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::*;

    fn totales_prueba() -> Totales {
        Totales {
            subtotal: Decimal::new(10000, 2),
            descuento: Decimal::ZERO,
            impuesto: Decimal::new(1900, 2),
            total: Decimal::new(11900, 2),
        }
    }

    #[test]
    fn mapear_resultado_emision_autorizada_asigna_clave_dian_y_envio_sin_cruzar() {
        let datos = DatosAutorizacion {
            numero: Some("FE-100".to_owned()),
            cufe: Some("CUFE-DISTINTO-123".to_owned()),
            referencia_proveedor: Some("ENVIO-UUID-456".to_owned()),
            tiene_pdf: true,
            tiene_xml: true,
            impuestos_reportados_vacios: false,
        };
        let actualizacion = mapear_resultado_emision(
            Uuid::new_v4(),
            Uuid::new_v4(),
            &ResultadoEmision::Autorizada(datos),
            &totales_prueba(),
        );
        assert_eq!(actualizacion.estado, EstadoFactura::Authorized);
        assert_eq!(actualizacion.numero.as_deref(), Some("FE-100"));
        assert_eq!(
            actualizacion.clave_documento_dian.as_deref(),
            Some("CUFE-DISTINTO-123")
        );
        assert_eq!(
            actualizacion.envio_proveedor_uuid.as_deref(),
            Some("ENVIO-UUID-456")
        );
    }

    #[test]
    fn mapear_resultado_emision_autorizacion_incompleta_solo_conserva_envio_uuid() {
        let datos = DatosAutorizacion {
            numero: Some("FE-100".to_owned()),
            cufe: None,
            referencia_proveedor: Some("ENVIO-UUID-INCOMPLETO".to_owned()),
            tiene_pdf: false,
            tiene_xml: false,
            impuestos_reportados_vacios: false,
        };
        let actualizacion = mapear_resultado_emision(
            Uuid::new_v4(),
            Uuid::new_v4(),
            &ResultadoEmision::Autorizada(datos),
            &totales_prueba(),
        );
        assert_eq!(actualizacion.estado, EstadoFactura::Unknown);
        assert!(actualizacion.clave_documento_dian.is_none());
        assert_eq!(
            actualizacion.envio_proveedor_uuid.as_deref(),
            Some("ENVIO-UUID-INCOMPLETO")
        );
    }

    #[test]
    fn mapear_resultado_emision_rechazada_asigna_envio_uuid_y_no_clave_dian() {
        let actualizacion = mapear_resultado_emision(
            Uuid::new_v4(),
            Uuid::new_v4(),
            &ResultadoEmision::Rechazada {
                mensaje: "rechazo dian".to_owned(),
                referencia_proveedor: Some("ENVIO-RECHAZO-1".to_owned()),
            },
            &totales_prueba(),
        );
        assert_eq!(actualizacion.estado, EstadoFactura::Rejected);
        assert!(actualizacion.clave_documento_dian.is_none());
        assert_eq!(
            actualizacion.envio_proveedor_uuid.as_deref(),
            Some("ENVIO-RECHAZO-1")
        );
    }

    #[test]
    fn mapear_resultado_emision_desconocida_asigna_envio_uuid_y_no_clave_dian() {
        let actualizacion = mapear_resultado_emision(
            Uuid::new_v4(),
            Uuid::new_v4(),
            &ResultadoEmision::Desconocida {
                codigo: "timeout",
                motivo: "sin respuesta",
                referencia_proveedor: Some("ENVIO-DESC-1".to_owned()),
            },
            &totales_prueba(),
        );
        assert_eq!(actualizacion.estado, EstadoFactura::Unknown);
        assert!(actualizacion.clave_documento_dian.is_none());
        assert_eq!(
            actualizacion.envio_proveedor_uuid.as_deref(),
            Some("ENVIO-DESC-1")
        );
    }

    #[test]
    fn mapear_autorizacion_conciliacion_asigna_clave_dian_y_envio_sin_cruzar() {
        let datos = DatosAutorizacion {
            numero: Some("NC-20".to_owned()),
            cufe: Some("CUDE-CONCILIACION-789".to_owned()),
            referencia_proveedor: Some("ENVIO-CONCILIACION-012".to_owned()),
            tiene_pdf: true,
            tiene_xml: true,
            impuestos_reportados_vacios: false,
        };
        let actualizacion = mapear_autorizacion_conciliacion(
            Uuid::new_v4(),
            Uuid::new_v4(),
            &datos,
            &totales_prueba(),
        );
        assert_eq!(actualizacion.estado, EstadoFactura::Authorized);
        assert_eq!(actualizacion.evento, "conciliacion_autorizada");
        assert_eq!(
            actualizacion.clave_documento_dian.as_deref(),
            Some("CUDE-CONCILIACION-789")
        );
        assert_eq!(
            actualizacion.envio_proveedor_uuid.as_deref(),
            Some("ENVIO-CONCILIACION-012")
        );
    }

    #[test]
    fn mapear_rechazo_conciliacion_asigna_envio_uuid_y_no_clave_dian() {
        let actualizacion =
            mapear_rechazo_conciliacion("rechazo remoto", Some("ENVIO-RECHAZO-CONC-1".to_owned()));
        assert_eq!(actualizacion.estado, EstadoFactura::Rejected);
        assert_eq!(actualizacion.evento, "conciliacion_rechazada");
        assert!(actualizacion.clave_documento_dian.is_none());
        assert_eq!(
            actualizacion.envio_proveedor_uuid.as_deref(),
            Some("ENVIO-RECHAZO-CONC-1")
        );
    }
}
