pub mod acceso;
pub mod administracion;
pub mod config_emision;
mod dependencias;
mod errores;
pub mod facturas;
mod maquina_estados;
pub mod notas;
pub mod proveedor;
#[cfg(test)]
mod pruebas;
#[cfg(test)]
mod pruebas_logs;
mod resultado_emision;
mod titular;

pub use dependencias::{Dependencias, ESPERA_LIBERACION};
pub use errores::{CodigoError, ErrorApp};
pub use titular::{verificar_titular, FalloTitular};
