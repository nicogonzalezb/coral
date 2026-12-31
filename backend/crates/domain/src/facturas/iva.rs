use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TarifaIva {
    #[serde(rename = "0")]
    Cero,
    #[serde(rename = "5")]
    Cinco,
    #[serde(rename = "19")]
    Diecinueve,
}

impl TarifaIva {
    pub const TODAS: [Self; 3] = [Self::Cero, Self::Cinco, Self::Diecinueve];

    pub fn como_str(self) -> &'static str {
        match self {
            Self::Cero => "0",
            Self::Cinco => "5",
            Self::Diecinueve => "19",
        }
    }

    pub fn porcentaje(self) -> Decimal {
        match self {
            Self::Cero => Decimal::ZERO,
            Self::Cinco => Decimal::from(5),
            Self::Diecinueve => Decimal::from(19),
        }
    }

    pub fn valores_permitidos() -> Vec<&'static str> {
        Self::TODAS.iter().map(|tarifa| tarifa.como_str()).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IvaSolicitado {
    Permitido(TarifaIva),
    NoPermitido(String),
}

impl IvaSolicitado {
    pub fn tarifa(&self) -> Option<TarifaIva> {
        match self {
            Self::Permitido(tarifa) => Some(*tarifa),
            Self::NoPermitido(_) => None,
        }
    }
}

impl From<&str> for IvaSolicitado {
    fn from(valor: &str) -> Self {
        tarifa_equivalente(valor)
            .map(Self::Permitido)
            .unwrap_or_else(|| Self::NoPermitido(valor.to_owned()))
    }
}

fn tarifa_equivalente(valor: &str) -> Option<TarifaIva> {
    let solo_digitos_y_punto = valor.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !solo_digitos_y_punto {
        return None;
    }
    let numero = Decimal::from_str(valor).ok()?;
    TarifaIva::TODAS
        .into_iter()
        .find(|tarifa| tarifa.porcentaje() == numero)
}

impl Serialize for IvaSolicitado {
    fn serialize<S: Serializer>(&self, serializador: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Permitido(tarifa) => serializador.serialize_str(tarifa.como_str()),
            Self::NoPermitido(valor) => serializador.serialize_str(valor),
        }
    }
}

impl<'de> Deserialize<'de> for IvaSolicitado {
    fn deserialize<D: Deserializer<'de>>(deserializador: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(deserializador)? {
            Value::String(texto) => Self::from(texto.as_str()),
            otro => Self::NoPermitido(otro.to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_cero_cinco_y_diecinueve_son_permitidos() {
        for (texto, tarifa) in [
            ("0", TarifaIva::Cero),
            ("5", TarifaIva::Cinco),
            ("19", TarifaIva::Diecinueve),
            ("19.00", TarifaIva::Diecinueve),
        ] {
            assert_eq!(IvaSolicitado::from(texto), IvaSolicitado::Permitido(tarifa));
        }
        for texto in ["", "1", "10", "19.01", "-5", "+5", "1e1", " 19", "cinco"] {
            assert_eq!(IvaSolicitado::from(texto).tarifa(), None, "{texto}");
        }
    }

    #[test]
    fn un_numero_json_no_se_acepta_como_tarifa() {
        let valor: IvaSolicitado = serde_json::from_str("19").expect("deserializa");
        assert_eq!(valor.tarifa(), None);
    }

    #[test]
    fn cada_tarifa_expone_su_texto_y_porcentaje() {
        for (tarifa, texto, porcentaje) in [
            (TarifaIva::Cero, "0", 0),
            (TarifaIva::Cinco, "5", 5),
            (TarifaIva::Diecinueve, "19", 19),
        ] {
            assert_eq!(tarifa.como_str(), texto);
            assert_eq!(tarifa.porcentaje(), Decimal::from(porcentaje));
        }
        assert_eq!(TarifaIva::valores_permitidos(), vec!["0", "5", "19"]);
    }
}
