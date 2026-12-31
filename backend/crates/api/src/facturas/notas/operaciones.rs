use coral_infra::facturas::notas::TipoNota;

pub(super) struct OperacionesNota {
    pub listar: &'static str,
    pub crear: &'static str,
    pub obtener: &'static str,
    pub actualizar: &'static str,
    pub emitir: &'static str,
    pub conciliar: &'static str,
    pub liberar: &'static str,
}

const OPERACIONES_CREDITO: OperacionesNota = OperacionesNota {
    listar: "listar_notas_credito",
    crear: "crear_nota_credito",
    obtener: "obtener_nota_credito",
    actualizar: "actualizar_nota_credito",
    emitir: "emitir_nota_credito",
    conciliar: "conciliar_nota_credito",
    liberar: "liberar_nota_credito",
};

const OPERACIONES_DEBITO: OperacionesNota = OperacionesNota {
    listar: "listar_notas_debito",
    crear: "crear_nota_debito",
    obtener: "obtener_nota_debito",
    actualizar: "actualizar_nota_debito",
    emitir: "emitir_nota_debito",
    conciliar: "conciliar_nota_debito",
    liberar: "liberar_nota_debito",
};

impl OperacionesNota {
    pub(super) const fn para(tipo: TipoNota) -> &'static Self {
        match tipo {
            TipoNota::Credito => &OPERACIONES_CREDITO,
            TipoNota::Debito => &OPERACIONES_DEBITO,
        }
    }
}
