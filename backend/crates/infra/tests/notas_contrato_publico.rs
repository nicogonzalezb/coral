use std::any::TypeId;

use coral_infra::facturas::notas::{
    NotaRegistro, NuevaNota, ResultadoActualizacionNota, ResultadoCrearNota, ResultadoEdicionNota,
    ResultadoReservaNota,
};
use coral_infra::facturas::notas_credito::ResultadoActualizacionNotaCredito::Actualizada as ActualizadaCreditoModulo;
use coral_infra::facturas::notas_credito::ResultadoCrearNotaCredito::Creada as CreadaCreditoModulo;
use coral_infra::facturas::notas_debito::ResultadoActualizacionNotaDebito::Actualizada as ActualizadaDebitoModulo;
use coral_infra::facturas::notas_debito::ResultadoCrearNotaDebito::Creada as CreadaDebitoModulo;
use coral_infra::facturas::ResultadoActualizacionNotaCredito::NoEncontrada as ActualizacionCreditoNoEncontrada;
use coral_infra::facturas::ResultadoActualizacionNotaDebito::NoEncontrada as ActualizacionDebitoNoEncontrada;
use coral_infra::facturas::ResultadoCrearNotaCredito::Creada as CreadaCredito;
use coral_infra::facturas::ResultadoCrearNotaDebito::Creada as CreadaDebito;
use coral_infra::facturas::ResultadoEdicionNotaCredito::NoEditable as EdicionCreditoNoEditable;
use coral_infra::facturas::ResultadoEdicionNotaDebito::NoEditable as EdicionDebitoNoEditable;
use coral_infra::facturas::ResultadoReservaNotaCredito::Conflicto as ReservaCreditoConflicto;
use coral_infra::facturas::ResultadoReservaNotaDebito::Conflicto as ReservaDebitoConflicto;
use coral_infra::facturas::{
    NotaCreditoRegistro, NotaDebitoRegistro, NuevaNotaCredito, NuevaNotaDebito,
    ResultadoActualizacionNotaCredito, ResultadoActualizacionNotaDebito, ResultadoCrearNotaCredito,
    ResultadoCrearNotaDebito, ResultadoEdicionNotaCredito, ResultadoEdicionNotaDebito,
    ResultadoReservaNotaCredito, ResultadoReservaNotaDebito, ResumenNotasCreditoFactura,
    ResumenNotasDebitoFactura,
};

trait EtiquetaTipoNota {
    fn etiqueta() -> &'static str;
}

impl EtiquetaTipoNota for NotaCreditoRegistro {
    fn etiqueta() -> &'static str {
        "nota_credito_registro"
    }
}

impl EtiquetaTipoNota for NotaDebitoRegistro {
    fn etiqueta() -> &'static str {
        "nota_debito_registro"
    }
}

impl EtiquetaTipoNota for NuevaNotaCredito {
    fn etiqueta() -> &'static str {
        "nueva_nota_credito"
    }
}

impl EtiquetaTipoNota for NuevaNotaDebito {
    fn etiqueta() -> &'static str {
        "nueva_nota_debito"
    }
}

impl EtiquetaTipoNota for ResumenNotasCreditoFactura {
    fn etiqueta() -> &'static str {
        "resumen_notas_credito"
    }
}

impl EtiquetaTipoNota for ResumenNotasDebitoFactura {
    fn etiqueta() -> &'static str {
        "resumen_notas_debito"
    }
}

impl EtiquetaTipoNota for ResultadoCrearNotaCredito {
    fn etiqueta() -> &'static str {
        "resultado_crear_nota_credito"
    }
}

impl EtiquetaTipoNota for ResultadoCrearNotaDebito {
    fn etiqueta() -> &'static str {
        "resultado_crear_nota_debito"
    }
}

impl EtiquetaTipoNota for ResultadoEdicionNotaCredito {
    fn etiqueta() -> &'static str {
        "resultado_edicion_nota_credito"
    }
}

impl EtiquetaTipoNota for ResultadoEdicionNotaDebito {
    fn etiqueta() -> &'static str {
        "resultado_edicion_nota_debito"
    }
}

impl EtiquetaTipoNota for ResultadoReservaNotaCredito {
    fn etiqueta() -> &'static str {
        "resultado_reserva_nota_credito"
    }
}

impl EtiquetaTipoNota for ResultadoReservaNotaDebito {
    fn etiqueta() -> &'static str {
        "resultado_reserva_nota_debito"
    }
}

impl EtiquetaTipoNota for ResultadoActualizacionNotaCredito {
    fn etiqueta() -> &'static str {
        "resultado_actualizacion_nota_credito"
    }
}

impl EtiquetaTipoNota for ResultadoActualizacionNotaDebito {
    fn etiqueta() -> &'static str {
        "resultado_actualizacion_nota_debito"
    }
}

#[test]
fn variantes_de_enums_publicos_son_importables_directamente() {
    let _ = CreadaCredito as fn(Box<NotaCreditoRegistro>) -> ResultadoCrearNotaCredito;
    let _ = CreadaCreditoModulo as fn(Box<NotaCreditoRegistro>) -> ResultadoCrearNotaCredito;
    let _ = CreadaDebito as fn(Box<NotaDebitoRegistro>) -> ResultadoCrearNotaDebito;
    let _ = CreadaDebitoModulo as fn(Box<NotaDebitoRegistro>) -> ResultadoCrearNotaDebito;
    let _ = ActualizadaCreditoModulo
        as fn(Box<NotaCreditoRegistro>) -> ResultadoActualizacionNotaCredito;
    let _ =
        ActualizadaDebitoModulo as fn(Box<NotaDebitoRegistro>) -> ResultadoActualizacionNotaDebito;

    assert!(matches!(
        ActualizacionCreditoNoEncontrada,
        ResultadoActualizacionNotaCredito::NoEncontrada
    ));
    assert!(matches!(
        ActualizacionDebitoNoEncontrada,
        ResultadoActualizacionNotaDebito::NoEncontrada
    ));
    assert!(matches!(
        EdicionCreditoNoEditable,
        ResultadoEdicionNotaCredito::NoEditable
    ));
    assert!(matches!(
        EdicionDebitoNoEditable,
        ResultadoEdicionNotaDebito::NoEditable
    ));
    assert!(matches!(
        ReservaCreditoConflicto,
        ResultadoReservaNotaCredito::Conflicto
    ));
    assert!(matches!(
        ReservaDebitoConflicto,
        ResultadoReservaNotaDebito::Conflicto
    ));
}

#[test]
fn tipos_publicos_de_credito_y_debito_son_nominalmente_distintos() {
    assert_eq!(NotaCreditoRegistro::etiqueta(), "nota_credito_registro");
    assert_eq!(NotaDebitoRegistro::etiqueta(), "nota_debito_registro");
    assert_eq!(NuevaNotaCredito::etiqueta(), "nueva_nota_credito");
    assert_eq!(NuevaNotaDebito::etiqueta(), "nueva_nota_debito");
    assert_eq!(
        ResumenNotasCreditoFactura::etiqueta(),
        "resumen_notas_credito"
    );
    assert_eq!(
        ResumenNotasDebitoFactura::etiqueta(),
        "resumen_notas_debito"
    );
    assert_eq!(
        ResultadoCrearNotaCredito::etiqueta(),
        "resultado_crear_nota_credito"
    );
    assert_eq!(
        ResultadoCrearNotaDebito::etiqueta(),
        "resultado_crear_nota_debito"
    );
    assert_eq!(
        ResultadoEdicionNotaCredito::etiqueta(),
        "resultado_edicion_nota_credito"
    );
    assert_eq!(
        ResultadoEdicionNotaDebito::etiqueta(),
        "resultado_edicion_nota_debito"
    );
    assert_eq!(
        ResultadoReservaNotaCredito::etiqueta(),
        "resultado_reserva_nota_credito"
    );
    assert_eq!(
        ResultadoReservaNotaDebito::etiqueta(),
        "resultado_reserva_nota_debito"
    );
    assert_eq!(
        ResultadoActualizacionNotaCredito::etiqueta(),
        "resultado_actualizacion_nota_credito"
    );
    assert_eq!(
        ResultadoActualizacionNotaDebito::etiqueta(),
        "resultado_actualizacion_nota_debito"
    );

    assert_ne!(
        TypeId::of::<NotaCreditoRegistro>(),
        TypeId::of::<NotaDebitoRegistro>()
    );
    assert_ne!(
        TypeId::of::<NotaCreditoRegistro>(),
        TypeId::of::<NotaRegistro>()
    );
    assert_ne!(
        TypeId::of::<NotaDebitoRegistro>(),
        TypeId::of::<NotaRegistro>()
    );
    assert_ne!(
        TypeId::of::<NuevaNotaCredito>(),
        TypeId::of::<NuevaNotaDebito>()
    );
    assert_ne!(TypeId::of::<NuevaNotaCredito>(), TypeId::of::<NuevaNota>());
    assert_ne!(TypeId::of::<NuevaNotaDebito>(), TypeId::of::<NuevaNota>());
    assert_ne!(
        TypeId::of::<ResultadoCrearNotaCredito>(),
        TypeId::of::<ResultadoCrearNota>()
    );
    assert_ne!(
        TypeId::of::<ResultadoEdicionNotaCredito>(),
        TypeId::of::<ResultadoEdicionNota>()
    );
    assert_ne!(
        TypeId::of::<ResultadoReservaNotaCredito>(),
        TypeId::of::<ResultadoReservaNota>()
    );
    assert_ne!(
        TypeId::of::<ResultadoActualizacionNotaCredito>(),
        TypeId::of::<ResultadoActualizacionNotaDebito>()
    );
    assert_ne!(
        TypeId::of::<ResultadoActualizacionNotaCredito>(),
        TypeId::of::<ResultadoActualizacionNota>()
    );
    assert_ne!(
        TypeId::of::<ResultadoActualizacionNotaDebito>(),
        TypeId::of::<ResultadoActualizacionNota>()
    );
}
