use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoFactura {
    Draft,
    Queued,
    Submitting,
    Authorized,
    Rejected,
    Unknown,
}

impl EstadoFactura {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Queued => "queued",
            Self::Submitting => "submitting",
            Self::Authorized => "authorized",
            Self::Rejected => "rejected",
            Self::Unknown => "unknown",
        }
    }

    pub fn admite_edicion(&self) -> bool {
        matches!(self, Self::Draft)
    }

    pub fn admite_emision(&self) -> bool {
        matches!(self, Self::Draft)
    }

    pub fn admite_conciliacion(&self) -> bool {
        matches!(self, Self::Unknown | Self::Submitting)
    }
}

impl FromStr for EstadoFactura {
    type Err = DomainError;

    fn from_str(valor: &str) -> Result<Self, Self::Err> {
        match valor {
            "draft" => Ok(Self::Draft),
            "queued" => Ok(Self::Queued),
            "submitting" => Ok(Self::Submitting),
            "authorized" => Ok(Self::Authorized),
            "rejected" => Ok(Self::Rejected),
            "unknown" => Ok(Self::Unknown),
            _ => Err(DomainError::EstadoFacturaInvalido(valor.to_owned())),
        }
    }
}
