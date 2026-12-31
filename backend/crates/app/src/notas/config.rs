use coral_infra::facturas::notas::TipoNota;

use crate::errores::CodigoError;

pub(crate) struct ConfigNota {
    pub operacion_conciliar: &'static str,
    pub operacion_tarea_emision: &'static str,
    pub operacion_replay_emision: &'static str,
    pub operacion_validar_emision: &'static str,
    pub operacion_emitir_proveedor: &'static str,
    pub operacion_resultado_emision: &'static str,
    pub operacion_registrar_resultado: &'static str,
    pub operacion_autorizacion_no_aplicada: &'static str,
    pub operacion_resultado_pendiente: &'static str,
    pub detalle_factura_no_autorizada_edicion: &'static str,
    pub detalle_total_no_positivo: &'static str,
    pub detalle_contenido_bloqueado: &'static str,
    pub detalle_estado_emision: &'static str,
    pub detalle_clave_distinta: &'static str,
    pub detalle_clave_otra_nota: &'static str,
    pub detalle_nota_desactualizada: &'static str,
    pub detalle_factura_no_autorizada_emision: &'static str,
    pub detalle_referencia_incompleta: &'static str,
    pub detalle_estado_conciliacion: &'static str,
    pub detalle_estado_cambiado: &'static str,
    pub detalle_estado_liberacion: &'static str,
    pub detalle_liberacion_no_aplicada: &'static str,
    pub detalle_evento_no_registrada: &'static str,
    pub mensaje_sin_consulta: &'static str,
    pub mensaje_registro_esperado: &'static str,
    pub mensaje_no_registrada: &'static str,
    pub mensaje_no_registrada_bloqueada: &'static str,
    pub codigo_no_emitible: CodigoError,
    pub codigo_desactualizada: CodigoError,
    pub codigo_estado_cambiado: CodigoError,
}

const CONFIG_CREDITO: ConfigNota = ConfigNota {
    operacion_conciliar: "conciliar_nota_credito",
    operacion_tarea_emision: "tarea_emision_nota_credito",
    operacion_replay_emision: "replay_emision_nota_credito",
    operacion_validar_emision: "validar_emision_nota_credito",
    operacion_emitir_proveedor: "emitir_nota_credito_proveedor",
    operacion_resultado_emision: "resultado_emision_nota_credito",
    operacion_registrar_resultado: "registrar_resultado_emision_nota_credito",
    operacion_autorizacion_no_aplicada: "autorizacion_nota_credito_no_aplicada",
    operacion_resultado_pendiente: "resultado_emision_nota_credito_pendiente",
    detalle_factura_no_autorizada_edicion:
        "Solo se pueden crear o editar notas crédito sobre facturas autorizadas.",
    detalle_total_no_positivo: "El total de la nota crédito debe ser mayor que cero.",
    detalle_contenido_bloqueado:
        "La nota crédito fue liberada sin confirmación de Matías: reenvíala sin cambios o concíliala.",
    detalle_estado_emision: "La nota crédito no se puede emitir en su estado actual.",
    detalle_clave_distinta: "La nota crédito ya tiene una emisión con otra clave.",
    detalle_clave_otra_nota:
        "La clave de idempotencia ya se usó en otra nota crédito de la empresa.",
    detalle_nota_desactualizada:
        "La nota crédito cambió desde la última lectura; actualice y reintente.",
    detalle_factura_no_autorizada_emision:
        "Solo se pueden emitir notas crédito sobre facturas autorizadas.",
    detalle_referencia_incompleta:
        "La factura autorizada no tiene número, fecha o CUFE completos para emitir la nota crédito.",
    detalle_estado_conciliacion: "La nota crédito no se puede conciliar en su estado actual.",
    detalle_estado_cambiado:
        "La nota crédito cambió de estado; concilie antes de volver a intentar.",
    detalle_estado_liberacion: "Solo se liberan notas crédito en envío o por confirmar.",
    detalle_liberacion_no_aplicada: "la nota credito cambio antes de liberarla",
    detalle_evento_no_registrada:
        "el proveedor confirma que no registro la nota credito; vuelve a borrador",
    mensaje_sin_consulta:
        "No fue posible consultar a Matías. La nota crédito sigue sin confirmar; vuelve a conciliar.",
    mensaje_registro_esperado:
        "Matías había informado un envío de esta nota crédito y ahora no lo encuentra. Revísalo en Matías; un administrador puede liberarla.",
    mensaje_no_registrada:
        "Matías confirmó que no registró la nota crédito. Puedes corregirla y enviarla de nuevo.",
    mensaje_no_registrada_bloqueada:
        "Matías no tiene registro de la nota crédito. Reenvíala sin cambios.",
    codigo_no_emitible: CodigoError::CreditNoteNotIssuable,
    codigo_desactualizada: CodigoError::CreditNoteOutdated,
    codigo_estado_cambiado: CodigoError::CreditNoteStateChanged,
};

const CONFIG_DEBITO: ConfigNota = ConfigNota {
    operacion_conciliar: "conciliar_nota_debito",
    operacion_tarea_emision: "tarea_emision_nota_debito",
    operacion_replay_emision: "replay_emision_nota_debito",
    operacion_validar_emision: "validar_emision_nota_debito",
    operacion_emitir_proveedor: "emitir_nota_debito_proveedor",
    operacion_resultado_emision: "resultado_emision_nota_debito",
    operacion_registrar_resultado: "registrar_resultado_emision_nota_debito",
    operacion_autorizacion_no_aplicada: "autorizacion_nota_debito_no_aplicada",
    operacion_resultado_pendiente: "resultado_emision_nota_debito_pendiente",
    detalle_factura_no_autorizada_edicion:
        "Solo se pueden crear o editar notas débito sobre facturas autorizadas.",
    detalle_total_no_positivo: "El total de la nota débito debe ser mayor que cero.",
    detalle_contenido_bloqueado:
        "La nota débito fue liberada sin confirmación de Matías: reenvíala sin cambios o concíliala.",
    detalle_estado_emision: "La nota débito no se puede emitir en su estado actual.",
    detalle_clave_distinta: "La nota débito ya tiene una emisión con otra clave.",
    detalle_clave_otra_nota:
        "La clave de idempotencia ya se usó en otra nota débito de la empresa.",
    detalle_nota_desactualizada:
        "La nota débito cambió desde la última lectura; actualice y reintente.",
    detalle_factura_no_autorizada_emision:
        "Solo se pueden emitir notas débito sobre facturas autorizadas.",
    detalle_referencia_incompleta:
        "La factura autorizada no tiene número, fecha o CUFE completos para emitir la nota débito.",
    detalle_estado_conciliacion: "La nota débito no se puede conciliar en su estado actual.",
    detalle_estado_cambiado:
        "La nota débito cambió de estado; concilie antes de volver a intentar.",
    detalle_estado_liberacion: "Solo se liberan notas débito en envío o por confirmar.",
    detalle_liberacion_no_aplicada: "la nota debito cambio antes de liberarla",
    detalle_evento_no_registrada:
        "el proveedor confirma que no registro la nota debito; vuelve a borrador",
    mensaje_sin_consulta:
        "No fue posible consultar a Matías. La nota débito sigue sin confirmar; vuelve a conciliar.",
    mensaje_registro_esperado:
        "Matías había informado un envío de esta nota débito y ahora no lo encuentra. Revísalo en Matías; un administrador puede liberarla.",
    mensaje_no_registrada:
        "Matías confirmó que no registró la nota débito. Puedes corregirla y enviarla de nuevo.",
    mensaje_no_registrada_bloqueada:
        "Matías no tiene registro de la nota débito. Reenvíala sin cambios.",
    codigo_no_emitible: CodigoError::DebitNoteNotIssuable,
    codigo_desactualizada: CodigoError::DebitNoteOutdated,
    codigo_estado_cambiado: CodigoError::DebitNoteStateChanged,
};

impl ConfigNota {
    pub(crate) const fn para(tipo: TipoNota) -> &'static Self {
        match tipo {
            TipoNota::Credito => &CONFIG_CREDITO,
            TipoNota::Debito => &CONFIG_DEBITO,
        }
    }
}
