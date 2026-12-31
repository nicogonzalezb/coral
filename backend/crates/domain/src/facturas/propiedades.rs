use proptest::prelude::*;
use rust_decimal::Decimal;

use super::iva::{IvaSolicitado, TarifaIva};
use super::totales::{calcular_totales_documento, redondear_a_centavos, totales_a_front, Totales};
use super::validacion::{BorradorValidado, ItemValidado};

#[derive(Debug, Clone, Copy)]
struct Linea {
    millonesimas: i64,
    precio_en_centavos: i64,
    descuento_en_centesimas: i64,
    tarifa: TarifaIva,
}

impl Linea {
    fn item(self) -> ItemValidado {
        ItemValidado {
            description: "Servicio".to_owned(),
            quantity: Decimal::new(self.millonesimas, 6),
            unit_price: Decimal::new(self.precio_en_centavos, 2),
            discount_percent: Decimal::new(self.descuento_en_centesimas, 2),
            tax_percent: self.tarifa,
        }
    }

    fn centavos_esperados(self) -> (i128, i128, i128) {
        let base = dividir_redondeando(
            i128::from(self.millonesimas) * i128::from(self.precio_en_centavos),
            1_000_000,
        );
        let descuento =
            dividir_redondeando(base * i128::from(self.descuento_en_centesimas), 10_000);
        let porcentaje = match self.tarifa {
            TarifaIva::Cero => 0,
            TarifaIva::Cinco => 5,
            TarifaIva::Diecinueve => 19,
        };
        let impuesto = dividir_redondeando((base - descuento) * porcentaje, 100);
        (base, descuento, impuesto)
    }
}

fn dividir_redondeando(numerador: i128, divisor: i128) -> i128 {
    (numerador + divisor / 2) / divisor
}

fn en_pesos(centavos: i128) -> Decimal {
    Decimal::from_i128_with_scale(centavos, 2)
}

fn tarifa() -> impl Strategy<Value = TarifaIva> {
    prop::sample::select(TarifaIva::TODAS.to_vec())
}

fn linea() -> impl Strategy<Value = Linea> {
    (
        1..=1_000_000_000_000_i64,
        0..=100_000_000_000_i64,
        prop_oneof![Just(0_i64), Just(10_000_i64), 0..=10_000_i64],
        tarifa(),
    )
        .prop_map(
            |(millonesimas, precio_en_centavos, descuento_en_centesimas, tarifa)| Linea {
                millonesimas,
                precio_en_centavos,
                descuento_en_centesimas,
                tarifa,
            },
        )
}

fn lineas() -> impl Strategy<Value = Vec<Linea>> {
    prop::collection::vec(linea(), 1..20)
}

fn totales_de(lineas: &[Linea]) -> Totales {
    calcular_totales_documento(&BorradorValidado {
        items: lineas.iter().map(|linea| linea.item()).collect(),
    })
}

proptest! {
    #[test]
    fn totales_coinciden_con_aritmetica_entera(lineas in lineas()) {
        let (base, descuento, impuesto) = lineas
            .iter()
            .map(|linea| linea.centavos_esperados())
            .fold((0, 0, 0), |suma, linea| {
                (suma.0 + linea.0, suma.1 + linea.1, suma.2 + linea.2)
            });
        let totales = totales_de(&lineas);
        prop_assert_eq!(totales.subtotal, en_pesos(base));
        prop_assert_eq!(totales.descuento, en_pesos(descuento));
        prop_assert_eq!(totales.impuesto, en_pesos(impuesto));
        prop_assert_eq!(totales.total, en_pesos(base - descuento + impuesto));
    }

    #[test]
    fn totales_respetan_cotas_y_dos_decimales(lineas in lineas()) {
        let totales = totales_de(&lineas);
        prop_assert!(totales.subtotal >= Decimal::ZERO);
        prop_assert!(totales.descuento >= Decimal::ZERO);
        prop_assert!(totales.descuento <= totales.subtotal);
        prop_assert!(totales.impuesto >= Decimal::ZERO);
        prop_assert!(totales.total >= Decimal::ZERO);
        prop_assert_eq!(
            totales.total,
            totales.subtotal - totales.descuento + totales.impuesto
        );
        for valor in [
            totales.subtotal,
            totales.descuento,
            totales.impuesto,
            totales.total,
        ] {
            prop_assert_eq!(valor, redondear_a_centavos(valor));
        }
    }

    #[test]
    fn totales_no_dependen_del_orden_de_las_lineas(lineas in lineas()) {
        let mut invertidas = lineas.clone();
        invertidas.reverse();
        prop_assert_eq!(totales_de(&lineas), totales_de(&invertidas));
    }

    #[test]
    fn descuento_total_deja_el_documento_en_cero(mut lineas in lineas()) {
        for linea in &mut lineas {
            linea.descuento_en_centesimas = 10_000;
        }
        let totales = totales_de(&lineas);
        prop_assert_eq!(totales.descuento, totales.subtotal);
        prop_assert_eq!(totales.impuesto, Decimal::ZERO);
        prop_assert_eq!(totales.total, Decimal::ZERO);
    }

    #[test]
    fn texto_del_front_tiene_dos_decimales_y_el_mismo_valor(lineas in lineas()) {
        let totales = totales_de(&lineas);
        let front = totales_a_front(&totales);
        for (texto, valor) in [
            (front.subtotal, totales.subtotal),
            (front.discount, totales.descuento),
            (front.tax, totales.impuesto),
            (front.total, totales.total),
        ] {
            prop_assert_eq!(texto.split_once('.').map(|(_, fraccion)| fraccion.len()), Some(2));
            prop_assert_eq!(Decimal::from_str_exact(&texto), Ok(valor));
        }
    }

    #[test]
    fn redondeo_es_cercano_idempotente_y_simetrico(
        mantisa in -1_000_000_000_000_000_i64..=1_000_000_000_000_000,
        escala in 0_u32..=10,
    ) {
        let valor = Decimal::new(mantisa, escala);
        let redondeado = redondear_a_centavos(valor);
        prop_assert!(redondeado.scale() <= 2);
        prop_assert!((redondeado - valor).abs() <= Decimal::new(5, 3));
        prop_assert_eq!(redondear_a_centavos(redondeado), redondeado);
        prop_assert_eq!(redondear_a_centavos(-valor), -redondeado);
    }

    #[test]
    fn redondeo_de_medio_centavo_se_aleja_de_cero(centavos in 0_i64..=1_000_000_000_000) {
        let medio = Decimal::new(centavos * 10 + 5, 3);
        prop_assert_eq!(redondear_a_centavos(medio), Decimal::new(centavos + 1, 2));
        prop_assert_eq!(redondear_a_centavos(-medio), Decimal::new(-centavos - 1, 2));
    }

    #[test]
    fn tarifa_se_reconoce_con_ceros_a_la_derecha(tarifa in tarifa(), ceros in 1_usize..=10) {
        let texto = format!("{}.{}", tarifa.como_str(), "0".repeat(ceros));
        prop_assert_eq!(IvaSolicitado::from(texto.as_str()), IvaSolicitado::Permitido(tarifa));
    }

    #[test]
    fn solo_las_tarifas_permitidas_se_reconocen(numero in 0_u32..100_000) {
        let permitido = [0, 5, 19].contains(&numero);
        let solicitado = IvaSolicitado::from(numero.to_string().as_str());
        prop_assert_eq!(solicitado.tarifa().is_some(), permitido);
    }
}
