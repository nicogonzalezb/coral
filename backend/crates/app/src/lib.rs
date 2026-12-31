pub mod acceso;
pub mod config_emision;
mod dependencias;
mod errores;
pub mod facturas;
mod maquina_estados;
pub mod notas;
pub mod proveedor;
#[cfg(test)]
mod pruebas;
mod resultado_emision;
mod titular;

pub use dependencias::{Dependencias, ESPERA_LIBERACION};
pub use errores::{CodigoError, ErrorApp};
pub use titular::{FalloTitular, VerificadorTitular};
