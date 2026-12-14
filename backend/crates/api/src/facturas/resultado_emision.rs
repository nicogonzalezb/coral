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
        cufe: datos.cufe.clone(),
        referencia_proveedor: datos.referencia_proveedor.clone(),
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
        operacion = "autorizacion_incompleta",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        tiene_numero = tiene_numero,
        tiene_cufe = tiene_cufe,
        "proveedor autorizo sin numero o cufe"
    );
    ActualizacionEmision {
        referencia_proveedor: datos.referencia_proveedor.clone(),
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
        operacion = "emision_iva_calculado",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        impuesto_calculado = %impuesto,
        "proveedor sin impuestos reportados"
    );
    let nota = format!("El proveedor no reportó impuestos; IVA calculado por coral: {impuesto}.");
    (Some(nota.clone()), nota)
}

fn rechazada(mensaje: &str, referencia_proveedor: Option<String>) -> ActualizacionEmision {
    ActualizacionEmision {
        referencia_proveedor,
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
    referencia_proveedor: Option<String>,
) -> ActualizacionEmision {
    ActualizacionEmision {
        referencia_proveedor,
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
    referencia_proveedor: Option<String>,
) -> ActualizacionEmision {
    let mut act = rechazada(mensaje, referencia_proveedor);
    act.evento = "conciliacion_rechazada".to_owned();
    act.detalle = format!("conciliacion rechazada: {mensaje}");
    act
}
