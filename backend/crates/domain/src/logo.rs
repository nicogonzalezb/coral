mod jpeg;
mod png;

use std::fmt;

use thiserror::Error;

pub const TAMANO_MAXIMO_LOGO: usize = 1024 * 1024;
pub const DIMENSION_MAXIMA_LOGO: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoLogo {
    Png,
    Jpeg,
}

impl TipoLogo {
    pub fn como_mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    fn detectar(contenido: &[u8]) -> Option<Self> {
        if png::tiene_firma(contenido) {
            png::tiene_estructura_valida(contenido).then_some(Self::Png)
        } else if jpeg::tiene_firma(contenido) {
            jpeg::tiene_estructura_valida(contenido).then_some(Self::Jpeg)
        } else {
            None
        }
    }

    fn se_decodifica(self, contenido: &[u8]) -> bool {
        match self {
            Self::Png => png::se_decodifica(contenido),
            Self::Jpeg => jpeg::se_decodifica(contenido),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LogoInvalido {
    #[error("el logo esta vacio")]
    Vacio,
    #[error("el logo supera el tamano maximo")]
    DemasiadoGrande,
    #[error("el logo no es un PNG o JPEG valido")]
    FormatoNoPermitido,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Logo {
    tipo: TipoLogo,
    contenido: Vec<u8>,
}

impl Logo {
    pub fn validar(contenido: Vec<u8>) -> Result<Self, LogoInvalido> {
        let logo = Self::desde_almacen(contenido)?;
        if !logo.tipo.se_decodifica(&logo.contenido) {
            return Err(LogoInvalido::FormatoNoPermitido);
        }
        Ok(logo)
    }

    pub fn desde_almacen(contenido: Vec<u8>) -> Result<Self, LogoInvalido> {
        if contenido.is_empty() {
            return Err(LogoInvalido::Vacio);
        }
        if contenido.len() > TAMANO_MAXIMO_LOGO {
            return Err(LogoInvalido::DemasiadoGrande);
        }
        let tipo = TipoLogo::detectar(&contenido).ok_or(LogoInvalido::FormatoNoPermitido)?;
        Ok(Self { tipo, contenido })
    }

    pub fn tipo(&self) -> TipoLogo {
        self.tipo
    }

    pub fn contenido(&self) -> &[u8] {
        &self.contenido
    }

    pub fn tamano(&self) -> usize {
        self.contenido.len()
    }

    pub fn en_bytes(self) -> Vec<u8> {
        self.contenido
    }
}

impl fmt::Debug for Logo {
    fn fmt(&self, formato: &mut fmt::Formatter<'_>) -> fmt::Result {
        formato
            .debug_struct("Logo")
            .field("tipo", &self.tipo)
            .field("tamano", &self.tamano())
            .finish()
    }
}

fn dimension_permitida(dimension: u32) -> bool {
    (1..=DIMENSION_MAXIMA_LOGO).contains(&dimension)
}
