use coral_domain::facturas::Totales;
use coral_domain::facturas::{totales_a_front, EstadoFactura};
use coral_infra::facturacion::{DatosAutorizacion, ResultadoEmision};
use coral_infra::facturas::ActualizacionEmision;
use uuid::Uuid;

pub fn mapear_resultado_emision(
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoEmision,
    totales: &Totales,
) -> ActualizacionEmision {
    match resultado {
        ResultadoEmision::Autorizada(datos) => autorizada(empresa_id, factura_id, datos, totales),
        ResultadoEmision::Rechazada(mensaje) => rechazada(mensaje.clone()),
        ResultadoEmision::Desconocida { motivo } => desconocida(motivo),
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
    let (mensaje, detalle_evento) = nota_iva_si_aplica(empresa_id, factura_id, datos, totales);
    ActualizacionEmision {
        estado: EstadoFactura::Authorized,
        numero: datos.numero.clone(),
        cufe: datos.cufe.clone(),
        referencia_proveedor: datos.referencia_proveedor.clone(),
        mensaje_proveedor: mensaje,
        tiene_pdf: Some(datos.tiene_pdf),
        tiene_xml: Some(datos.tiene_xml),
        evento: "emision_autorizada".to_owned(),
        detalle: detalle_evento,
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
        estado: EstadoFactura::Unknown,
        numero: None,
        cufe: None,
        referencia_proveedor: datos.referencia_proveedor.clone(),
        mensaje_proveedor: Some(
            "El proveedor autorizó sin número o CUFE; use Conciliar más tarde.".to_owned(),
        ),
        tiene_pdf: None,
        tiene_xml: None,
        evento: "autorizacion_incompleta".to_owned(),
        detalle: "autorizacion incompleta sin numero o cufe".to_owned(),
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

fn rechazada(mensaje: String) -> ActualizacionEmision {
    ActualizacionEmision {
        estado: EstadoFactura::Rejected,
        numero: None,
        cufe: None,
        referencia_proveedor: None,
        mensaje_proveedor: Some(mensaje),
        tiene_pdf: None,
        tiene_xml: None,
        evento: "emision_rechazada".to_owned(),
        detalle: "emision rechazada".to_owned(),
    }
}

fn desconocida(motivo: &'static str) -> ActualizacionEmision {
    ActualizacionEmision {
        estado: EstadoFactura::Unknown,
        numero: None,
        cufe: None,
        referencia_proveedor: None,
        mensaje_proveedor: Some(
            "Resultado de emisión incierto; use Conciliar para consultar el estado.".to_owned(),
        ),
        tiene_pdf: None,
        tiene_xml: None,
        evento: "emision_desconocida".to_owned(),
        detalle: motivo.to_owned(),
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

pub fn mapear_rechazo_conciliacion(mensaje: String) -> ActualizacionEmision {
    let mut act = rechazada(mensaje);
    act.evento = "conciliacion_rechazada".to_owned();
    act.detalle = "conciliacion rechazada".to_owned();
    act
}
