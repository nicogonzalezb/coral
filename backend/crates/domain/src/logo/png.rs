use std::io::Cursor;

use png::{DecodeOptions, Decoder, DecodingError, Limits};

use super::dimension_permitida;

const FIRMA: &[u8] = b"\x89PNG\r\n\x1a\n";
const COLOR_GRIS: u8 = 0;
const COLOR_RGB: u8 = 2;
const COLOR_INDEXADO: u8 = 3;
const COLOR_GRIS_CON_ALFA: u8 = 4;
const COLOR_RGB_CON_ALFA: u8 = 6;
const BYTES_POR_COLOR_DE_PALETA: usize = 3;
const COLORES_MAXIMOS_DE_PALETA: usize = 256;
const MEMORIA_MAXIMA: usize = 1024 * 1024;
const FRAGMENTOS_DE_ANIMACION: [&[u8; 4]; 3] = [b"acTL", b"fcTL", b"fdAT"];
const POLINOMIO_CRC: u32 = 0xEDB8_8320;
const TABLA_CRC: [u32; 256] = crear_tabla_crc();

struct Fragmento<'a> {
    tipo: &'a [u8; 4],
    datos: &'a [u8],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Etapa {
    Antes,
    Dentro,
    Despues,
}

pub(super) fn tiene_firma(contenido: &[u8]) -> bool {
    contenido.starts_with(FIRMA)
}

pub(super) fn tiene_estructura_valida(contenido: &[u8]) -> bool {
    recorrer(contenido).is_some()
}

pub(super) fn se_decodifica(contenido: &[u8]) -> bool {
    decodificar(contenido).is_ok()
}

fn decodificar(contenido: &[u8]) -> Result<(), DecodingError> {
    let mut opciones = DecodeOptions::default();
    opciones.set_ignore_checksums(false);
    opciones.set_skip_ancillary_crc_failures(false);
    opciones.set_ignore_text_chunk(true);
    opciones.set_ignore_iccp_chunk(true);
    let mut decodificador = Decoder::new_with_options(Cursor::new(contenido), opciones);
    decodificador.set_limits(Limits {
        bytes: MEMORIA_MAXIMA,
    });
    let mut lector = decodificador.read_info()?;
    while lector.next_row()?.is_some() {}
    lector.finish()
}

fn recorrer(contenido: &[u8]) -> Option<()> {
    let (cabecera, mut resto) = leer_fragmento(contenido.strip_prefix(FIRMA)?)?;
    let color = leer_color_de_cabecera(&cabecera)?;
    let mut etapa = Etapa::Antes;
    let mut tiene_paleta = false;
    let mut bytes_de_imagen = 0;
    loop {
        let (fragmento, siguiente) = leer_fragmento(resto)?;
        resto = siguiente;
        match (fragmento.tipo, etapa) {
            (b"PLTE", Etapa::Antes) if !tiene_paleta && paleta_valida(color, fragmento.datos) => {
                tiene_paleta = true;
            }
            (b"IDAT", Etapa::Antes | Etapa::Dentro) if tiene_paleta || color != COLOR_INDEXADO => {
                bytes_de_imagen += fragmento.datos.len();
                etapa = Etapa::Dentro;
            }
            (b"IEND", _) => {
                let termina_bien =
                    bytes_de_imagen > 0 && fragmento.datos.is_empty() && resto.is_empty();
                return termina_bien.then_some(());
            }
            (tipo, _) if es_auxiliar(tipo) => {
                if etapa == Etapa::Dentro {
                    etapa = Etapa::Despues;
                }
            }
            _ => return None,
        }
    }
}

fn leer_fragmento(contenido: &[u8]) -> Option<(Fragmento<'_>, &[u8])> {
    let (longitud, resto) = contenido.split_first_chunk::<4>()?;
    let longitud = usize::try_from(u32::from_be_bytes(*longitud)).ok()?;
    let (tipo_y_datos, resto) = resto.split_at_checked(longitud.checked_add(4)?)?;
    let (crc, resto) = resto.split_first_chunk::<4>()?;
    if calcular_crc(tipo_y_datos) != u32::from_be_bytes(*crc) {
        return None;
    }
    let (tipo, datos) = tipo_y_datos.split_first_chunk::<4>()?;
    Some((Fragmento { tipo, datos }, resto))
}

fn leer_color_de_cabecera(cabecera: &Fragmento<'_>) -> Option<u8> {
    if cabecera.tipo != b"IHDR" {
        return None;
    }
    let (ancho, resto) = cabecera.datos.split_first_chunk::<4>()?;
    let (alto, resto) = resto.split_first_chunk::<4>()?;
    let &[profundidad, color, compresion, filtro, entrelazado] = resto else {
        return None;
    };
    let valida = dimension_permitida(u32::from_be_bytes(*ancho))
        && dimension_permitida(u32::from_be_bytes(*alto))
        && profundidad_valida(color, profundidad)
        && compresion == 0
        && filtro == 0
        && entrelazado <= 1;
    valida.then_some(color)
}

fn profundidad_valida(color: u8, profundidad: u8) -> bool {
    match color {
        COLOR_GRIS => matches!(profundidad, 1 | 2 | 4 | 8 | 16),
        COLOR_INDEXADO => matches!(profundidad, 1 | 2 | 4 | 8),
        COLOR_RGB | COLOR_GRIS_CON_ALFA | COLOR_RGB_CON_ALFA => matches!(profundidad, 8 | 16),
        _ => false,
    }
}

fn paleta_valida(color: u8, datos: &[u8]) -> bool {
    let colores = datos.len() / BYTES_POR_COLOR_DE_PALETA;
    !matches!(color, COLOR_GRIS | COLOR_GRIS_CON_ALFA)
        && datos.len() % BYTES_POR_COLOR_DE_PALETA == 0
        && (1..=COLORES_MAXIMOS_DE_PALETA).contains(&colores)
}

fn es_auxiliar(tipo: &[u8; 4]) -> bool {
    tipo.iter().all(u8::is_ascii_alphabetic)
        && tipo[0].is_ascii_lowercase()
        && !FRAGMENTOS_DE_ANIMACION.contains(&tipo)
}

fn calcular_crc(datos: &[u8]) -> u32 {
    !datos.iter().fold(u32::MAX, |crc, byte| {
        let [ultimo, ..] = crc.to_le_bytes();
        TABLA_CRC[usize::from(ultimo ^ byte)] ^ (crc >> 8)
    })
}

const fn crear_tabla_crc() -> [u32; 256] {
    let mut tabla = [0; 256];
    let mut indice = 0;
    while indice < tabla.len() {
        let mut valor = indice as u32;
        let mut bit = 0;
        while bit < 8 {
            valor = (valor >> 1) ^ (POLINOMIO_CRC * (valor & 1));
            bit += 1;
        }
        tabla[indice] = valor;
        indice += 1;
    }
    tabla
}
