use coral_domain::facturas::{
    validar_total_nota_credito, validar_total_nota_debito, ErrorSaldoNotaCredito,
    ErrorTotalNotaDebito, EstadoFactura,
};
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoNota {
    Credito,
    Debito,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoliticaSaldoNota {
    ControlarSaldoAcreditable,
    SinLimiteDeSaldo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorValidacionSaldoNota {
    TotalNoPositivo,
    ExcedeSaldoDisponible {
        total_factura: Decimal,
        total_acreditado: Decimal,
        saldo_disponible: Decimal,
    },
}

impl TipoNota {
    pub const fn politica_saldo(self) -> PoliticaSaldoNota {
        match self {
            Self::Credito => PoliticaSaldoNota::ControlarSaldoAcreditable,
            Self::Debito => PoliticaSaldoNota::SinLimiteDeSaldo,
        }
    }

    pub const fn consume_saldo_acreditable(self) -> bool {
        self.politica_saldo().requiere_control_saldo()
    }

    pub const fn tabla_notas(self) -> &'static str {
        match self {
            Self::Credito => "notas_credito",
            Self::Debito => "notas_debito",
        }
    }

    pub const fn tabla_intentos(self) -> &'static str {
        match self {
            Self::Credito => "notas_credito_intentos",
            Self::Debito => "notas_debito_intentos",
        }
    }

    pub const fn tabla_eventos(self) -> &'static str {
        match self {
            Self::Credito => "notas_credito_eventos",
            Self::Debito => "notas_debito_eventos",
        }
    }

    pub const fn columna_nota_id(self) -> &'static str {
        match self {
            Self::Credito => "nota_credito_id",
            Self::Debito => "nota_debito_id",
        }
    }

    pub const fn constraint_numero_duplicado(self) -> &'static str {
        match self {
            Self::Credito => "ux_notas_credito_empresa_numero",
            Self::Debito => "ux_notas_debito_empresa_numero",
        }
    }

    pub const fn mensaje_liberada(self) -> &'static str {
        match self {
            Self::Credito => {
                "Un administrador liberó esta nota crédito. Reenvíala sin cambios o concíliala de nuevo."
            }
            Self::Debito => {
                "Un administrador liberó esta nota débito. Reenvíala sin cambios o concíliala de nuevo."
            }
        }
    }

    pub const fn etiqueta(self) -> &'static str {
        match self {
            Self::Credito => "nota credito",
            Self::Debito => "nota debito",
        }
    }

    pub const fn sufijo_operacion(self) -> &'static str {
        match self {
            Self::Credito => "nota_credito",
            Self::Debito => "nota_debito",
        }
    }

    pub const fn clave_auditoria_id(self) -> &'static str {
        match self {
            Self::Credito => "nota_credito_id",
            Self::Debito => "nota_debito_id",
        }
    }
}

impl PoliticaSaldoNota {
    pub const fn requiere_control_saldo(self) -> bool {
        match self {
            Self::ControlarSaldoAcreditable => true,
            Self::SinLimiteDeSaldo => false,
        }
    }

    pub fn saldo_disponible(
        self,
        total_factura: Decimal,
        total_acumulado: Decimal,
    ) -> Option<Decimal> {
        match self {
            Self::ControlarSaldoAcreditable => {
                Some((total_factura - total_acumulado).max(Decimal::ZERO))
            }
            Self::SinLimiteDeSaldo => None,
        }
    }

    pub fn validar_total_borrador(
        self,
        total_nota: Decimal,
        total_factura: Decimal,
        total_acreditado: Decimal,
    ) -> Result<(), ErrorValidacionSaldoNota> {
        match self {
            Self::ControlarSaldoAcreditable => {
                let saldo_disponible = (total_factura - total_acreditado).max(Decimal::ZERO);
                match validar_total_nota_credito(total_nota, saldo_disponible) {
                    Ok(()) => Ok(()),
                    Err(ErrorSaldoNotaCredito::TotalNoPositivo) => {
                        Err(ErrorValidacionSaldoNota::TotalNoPositivo)
                    }
                    Err(ErrorSaldoNotaCredito::ExcedeSaldoDisponible { .. }) => {
                        Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
                            total_factura,
                            total_acreditado,
                            saldo_disponible,
                        })
                    }
                }
            }
            Self::SinLimiteDeSaldo => match validar_total_nota_debito(total_nota) {
                Ok(()) => Ok(()),
                Err(ErrorTotalNotaDebito::TotalNoPositivo) => {
                    Err(ErrorValidacionSaldoNota::TotalNoPositivo)
                }
            },
        }
    }

    pub fn validar_total_para_emision(
        self,
        total_nota: Decimal,
        total_factura: Decimal,
        total_acreditado: Decimal,
    ) -> Result<(), ErrorValidacionSaldoNota> {
        match self {
            Self::ControlarSaldoAcreditable => {
                if total_acreditado + total_nota > total_factura {
                    let saldo_disponible = (total_factura - total_acreditado).max(Decimal::ZERO);
                    return Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
                        total_factura,
                        total_acreditado,
                        saldo_disponible,
                    });
                }
                Ok(())
            }
            Self::SinLimiteDeSaldo => Ok(()),
        }
    }

    pub fn permite_autorizar(
        self,
        total_nota: Decimal,
        total_factura: Decimal,
        total_acreditado_otras: Decimal,
    ) -> bool {
        match self {
            Self::ControlarSaldoAcreditable => total_acreditado_otras + total_nota <= total_factura,
            Self::SinLimiteDeSaldo => true,
        }
    }
}

pub fn estado_cuenta_para_acumulado(estado: EstadoFactura, contenido_bloqueado: bool) -> bool {
    matches!(
        estado,
        EstadoFactura::Authorized
            | EstadoFactura::Submitting
            | EstadoFactura::Unknown
            | EstadoFactura::Queued
    ) || (estado == EstadoFactura::Draft && contenido_bloqueado)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tipo_nota_credito_expone_metadatos_y_politica_esperados() {
        let tipo = TipoNota::Credito;
        assert_eq!(
            tipo.politica_saldo(),
            PoliticaSaldoNota::ControlarSaldoAcreditable
        );
        assert!(tipo.consume_saldo_acreditable());
        assert_eq!(tipo.tabla_notas(), "notas_credito");
        assert_eq!(tipo.tabla_intentos(), "notas_credito_intentos");
        assert_eq!(tipo.tabla_eventos(), "notas_credito_eventos");
        assert_eq!(tipo.columna_nota_id(), "nota_credito_id");
        assert_eq!(
            tipo.constraint_numero_duplicado(),
            "ux_notas_credito_empresa_numero"
        );
        assert_eq!(
            tipo.mensaje_liberada(),
            "Un administrador liberó esta nota crédito. Reenvíala sin cambios o concíliala de nuevo."
        );
        assert_eq!(tipo.etiqueta(), "nota credito");
        assert_eq!(tipo.sufijo_operacion(), "nota_credito");
        assert_eq!(tipo.clave_auditoria_id(), "nota_credito_id");
    }

    #[test]
    fn tipo_nota_debito_expone_metadatos_y_politica_esperados() {
        let tipo = TipoNota::Debito;
        assert_eq!(tipo.politica_saldo(), PoliticaSaldoNota::SinLimiteDeSaldo);
        assert!(!tipo.consume_saldo_acreditable());
        assert_eq!(tipo.tabla_notas(), "notas_debito");
        assert_eq!(tipo.tabla_intentos(), "notas_debito_intentos");
        assert_eq!(tipo.tabla_eventos(), "notas_debito_eventos");
        assert_eq!(tipo.columna_nota_id(), "nota_debito_id");
        assert_eq!(
            tipo.constraint_numero_duplicado(),
            "ux_notas_debito_empresa_numero"
        );
        assert_eq!(
            tipo.mensaje_liberada(),
            "Un administrador liberó esta nota débito. Reenvíala sin cambios o concíliala de nuevo."
        );
        assert_eq!(tipo.etiqueta(), "nota debito");
        assert_eq!(tipo.sufijo_operacion(), "nota_debito");
        assert_eq!(tipo.clave_auditoria_id(), "nota_debito_id");
    }

    #[test]
    fn saldo_disponible_calcula_con_precision_decimal_y_no_baja_de_cero() {
        let politica_nc = PoliticaSaldoNota::ControlarSaldoAcreditable;
        let politica_nd = PoliticaSaldoNota::SinLimiteDeSaldo;

        assert!(politica_nc.requiere_control_saldo());
        assert!(!politica_nd.requiere_control_saldo());

        assert_eq!(
            politica_nc.saldo_disponible(Decimal::new(10000, 2), Decimal::new(3455, 2)),
            Some(Decimal::new(6545, 2))
        );
        assert_eq!(
            politica_nc.saldo_disponible(Decimal::new(10000, 2), Decimal::new(10000, 2)),
            Some(Decimal::ZERO)
        );
        assert_eq!(
            politica_nc.saldo_disponible(Decimal::new(10000, 2), Decimal::new(15000, 2)),
            Some(Decimal::ZERO)
        );
        assert_eq!(
            politica_nd.saldo_disponible(Decimal::new(10000, 2), Decimal::new(3455, 2)),
            None
        );
    }

    #[test]
    fn validar_total_borrador_nc_controla_positivos_y_limite_exacto() {
        let politica = PoliticaSaldoNota::ControlarSaldoAcreditable;
        let total_factura = Decimal::new(10000, 2);
        let total_acreditado = Decimal::new(4000, 2);
        let saldo_exacto = Decimal::new(6000, 2);

        assert_eq!(
            politica.validar_total_borrador(Decimal::ZERO, total_factura, total_acreditado),
            Err(ErrorValidacionSaldoNota::TotalNoPositivo)
        );
        assert_eq!(
            politica.validar_total_borrador(Decimal::new(-1, 2), total_factura, total_acreditado),
            Err(ErrorValidacionSaldoNota::TotalNoPositivo)
        );
        assert_eq!(
            politica.validar_total_borrador(saldo_exacto, total_factura, total_acreditado),
            Ok(())
        );
        assert_eq!(
            politica.validar_total_borrador(Decimal::new(6001, 2), total_factura, total_acreditado),
            Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
                total_factura,
                total_acreditado,
                saldo_disponible: saldo_exacto,
            })
        );
    }

    #[test]
    fn validar_total_borrador_nd_permite_cualquier_positivo_sin_limite_de_saldo() {
        let politica = PoliticaSaldoNota::SinLimiteDeSaldo;
        let total_factura = Decimal::new(10000, 2);
        let total_acumulado = Decimal::new(10000, 2);

        assert_eq!(
            politica.validar_total_borrador(Decimal::ZERO, total_factura, total_acumulado),
            Err(ErrorValidacionSaldoNota::TotalNoPositivo)
        );
        assert_eq!(
            politica.validar_total_borrador(Decimal::new(-500, 2), total_factura, total_acumulado),
            Err(ErrorValidacionSaldoNota::TotalNoPositivo)
        );
        assert_eq!(
            politica.validar_total_borrador(
                Decimal::new(999999, 2),
                total_factura,
                total_acumulado
            ),
            Ok(())
        );
    }

    #[test]
    fn validar_total_para_emision_distingue_nc_y_nd() {
        let politica_nc = PoliticaSaldoNota::ControlarSaldoAcreditable;
        let politica_nd = PoliticaSaldoNota::SinLimiteDeSaldo;
        let total_factura = Decimal::new(50000, 2);
        let total_acreditado = Decimal::new(20000, 2);

        assert_eq!(
            politica_nc.validar_total_para_emision(
                Decimal::new(30000, 2),
                total_factura,
                total_acreditado
            ),
            Ok(())
        );
        assert_eq!(
            politica_nc.validar_total_para_emision(
                Decimal::new(30001, 2),
                total_factura,
                total_acreditado
            ),
            Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
                total_factura,
                total_acreditado,
                saldo_disponible: Decimal::new(30000, 2),
            })
        );
        assert_eq!(
            politica_nd.validar_total_para_emision(
                Decimal::new(999999, 2),
                total_factura,
                total_acreditado
            ),
            Ok(())
        );
    }

    #[test]
    fn permite_autorizar_respeta_limite_en_nc_y_siempre_permite_en_nd() {
        let politica_nc = PoliticaSaldoNota::ControlarSaldoAcreditable;
        let politica_nd = PoliticaSaldoNota::SinLimiteDeSaldo;
        let total_factura = Decimal::new(10000, 2);
        let otras = Decimal::new(7500, 2);

        assert!(politica_nc.permite_autorizar(Decimal::new(2500, 2), total_factura, otras));
        assert!(!politica_nc.permite_autorizar(Decimal::new(2501, 2), total_factura, otras));
        assert!(politica_nd.permite_autorizar(Decimal::new(999999, 2), total_factura, otras));
    }

    #[test]
    fn estado_cuenta_para_acumulado_clasifica_todos_los_estados() {
        assert!(estado_cuenta_para_acumulado(
            EstadoFactura::Authorized,
            false
        ));
        assert!(estado_cuenta_para_acumulado(
            EstadoFactura::Submitting,
            false
        ));
        assert!(estado_cuenta_para_acumulado(EstadoFactura::Unknown, false));
        assert!(estado_cuenta_para_acumulado(EstadoFactura::Queued, false));
        assert!(estado_cuenta_para_acumulado(EstadoFactura::Draft, true));
        assert!(!estado_cuenta_para_acumulado(EstadoFactura::Draft, false));
        assert!(!estado_cuenta_para_acumulado(
            EstadoFactura::Rejected,
            false
        ));
        assert!(!estado_cuenta_para_acumulado(EstadoFactura::Rejected, true));
        assert!(!estado_cuenta_para_acumulado(
            EstadoFactura::ValidationError,
            false
        ));
        assert!(!estado_cuenta_para_acumulado(
            EstadoFactura::ValidationError,
            true
        ));
    }
}
