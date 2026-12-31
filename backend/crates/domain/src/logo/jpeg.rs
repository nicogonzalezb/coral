use zune_core::bytestream::ZCursor;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

use super::{dimension_permitida, DIMENSION_MAXIMA_LOGO};

const FIRMA: &[u8] = b"\xff\xd8\xff";
const INICIO_DE_IMAGEN: &[u8] = b"\xff\xd8";
const PREFIJO_DE_MARCADOR: u8 = 0xFF;
const FIN_DE_IMAGEN: u8 = 0xD9;
const INICIO_DE_BARRIDO: u8 = 0xDA;
const TABLA_DE_CUANTIZACION: u8 = 0xDB;
const TABLA_DE_HUFFMAN: u8 = 0xC4;
const INTERVALO_DE_REINICIO: u8 = 0xDD;
const COMENTARIO: u8 = 0xFE;
const PRECISION_EN_BITS: u8 = 8;
const BYTES_DE_LONGITUD: usize = 2;
const BYTES_POR_COMPONENTE_DE_CUADRO: usize = 3;
const BYTES_POR_COMPONENTE_DE_BARRIDO: usize = 2;
const BYTES_FINALES_DE_BARRIDO: usize = 3;
const BARRIDOS_MAXIMOS: usize = 32;
const COMPONENTES_MAXIMOS: usize = 4;
const MUESTRAS_MAXIMAS: usize =
    DIMENSION_MAXIMA_LOGO as usize * DIMENSION_MAXIMA_LOGO as usize * COMPONENTES_MAXIMOS;
const VALORES_DE_CUANTIZACION: usize = 64;
const LONGITUDES_DE_HUFFMAN: usize = 16;

pub(super) fn tiene_firma(contenido: &[u8]) -> bool {
    contenido.starts_with(FIRMA)
}

pub(super) fn tiene_estructura_valida(contenido: &[u8]) -> bool {
    recorrer(contenido).is_some()
}

pub(super) fn se_decodifica(contenido: &[u8]) -> bool {
    decodificar(contenido).is_some()
}

fn decodificar(contenido: &[u8]) -> Option<()> {
    let opciones = DecoderOptions::new_safe()
        .set_strict_mode(true)
        .set_max_width(DIMENSION_MAXIMA_LOGO as usize)
        .set_max_height(DIMENSION_MAXIMA_LOGO as usize)
        .jpeg_set_max_scans(BARRIDOS_MAXIMOS);
    let mut decodificador = JpegDecoder::new_with_options(ZCursor::new(contenido), opciones);
    decodificador.decode_headers().ok()?;
    let mut sesion = decodificador.raw_output();
    let planos = sesion.layout()?;
    let planos = planos.get(..sesion.num_components()?)?;
    if planos.iter().map(|plano| plano.byte_size).sum::<usize>() > MUESTRAS_MAXIMAS {
        return None;
    }
    let mut muestras: Vec<Vec<u8>> = planos
        .iter()
        .map(|plano| vec![0; plano.byte_size])
        .collect();
    let mut destinos: Vec<&mut [u8]> = muestras.iter_mut().map(Vec::as_mut_slice).collect();
    sesion.decode_into_planes(&mut destinos).ok()
}

fn recorrer(contenido: &[u8]) -> Option<()> {
    let mut resto = contenido.strip_prefix(INICIO_DE_IMAGEN)?;
    let mut componentes = None;
    let mut tiene_cuantizacion = false;
    let mut tiene_huffman = false;
    let mut tiene_barrido = false;
    loop {
        let (marcador, siguiente) = leer_marcador(resto)?;
        if marcador == FIN_DE_IMAGEN {
            return (tiene_barrido && siguiente.is_empty()).then_some(());
        }
        let (datos, siguiente) = leer_segmento(siguiente)?;
        resto = siguiente;
        match marcador {
            0xC0..=0xC2 if componentes.is_none() => {
                componentes = Some(leer_componentes_de_cuadro(datos)?);
            }
            INICIO_DE_BARRIDO if tiene_cuantizacion && tiene_huffman => {
                if !barrido_valido(datos, componentes?) {
                    return None;
                }
                resto = saltar_datos_de_imagen(resto)?;
                tiene_barrido = true;
            }
            TABLA_DE_CUANTIZACION if son_tablas(datos, saltar_cuantizacion) => {
                tiene_cuantizacion = true;
            }
            TABLA_DE_HUFFMAN if son_tablas(datos, saltar_huffman) => tiene_huffman = true,
            INTERVALO_DE_REINICIO | COMENTARIO | 0xE0..=0xEF => {}
            _ => return None,
        }
    }
}

fn leer_marcador(contenido: &[u8]) -> Option<(u8, &[u8])> {
    let posicion = contenido
        .iter()
        .position(|byte| *byte != PREFIJO_DE_MARCADOR)?;
    if posicion == 0 {
        return None;
    }
    Some((contenido[posicion], &contenido[posicion + 1..]))
}

fn leer_segmento(contenido: &[u8]) -> Option<(&[u8], &[u8])> {
    let (longitud, _) = contenido.split_first_chunk::<BYTES_DE_LONGITUD>()?;
    let longitud = usize::from(u16::from_be_bytes(*longitud));
    let (segmento, resto) = contenido.split_at_checked(longitud)?;
    Some((segmento.get(BYTES_DE_LONGITUD..)?, resto))
}

fn son_tablas(datos: &[u8], saltar_tabla: fn(&[u8]) -> Option<&[u8]>) -> bool {
    let mut resto = datos;
    while !resto.is_empty() {
        match saltar_tabla(resto) {
            Some(siguiente) => resto = siguiente,
            None => return false,
        }
    }
    !datos.is_empty()
}

fn saltar_cuantizacion(datos: &[u8]) -> Option<&[u8]> {
    let (identificador, resto) = datos.split_first()?;
    let bytes_por_valor = match identificador >> 4 {
        0 => 1,
        1 => 2,
        _ => return None,
    };
    let (valores, resto) = resto.split_at_checked(VALORES_DE_CUANTIZACION * bytes_por_valor)?;
    valores
        .chunks(bytes_por_valor)
        .all(|valor| valor.iter().any(|byte| *byte != 0))
        .then_some(resto)
}

fn saltar_huffman(datos: &[u8]) -> Option<&[u8]> {
    let (_, resto) = datos.split_first()?;
    let (cantidades, resto) = resto.split_first_chunk::<LONGITUDES_DE_HUFFMAN>()?;
    let codigos: usize = cantidades.iter().copied().map(usize::from).sum();
    let (_, resto) = resto.split_at_checked(codigos)?;
    (codigos > 0).then_some(resto)
}

fn leer_componentes_de_cuadro(datos: &[u8]) -> Option<u8> {
    let (&[precision, alto_1, alto_2, ancho_1, ancho_2, componentes], detalle) =
        datos.split_first_chunk::<6>()?;
    let valido = precision == PRECISION_EN_BITS
        && dimension_permitida(u16::from_be_bytes([alto_1, alto_2]).into())
        && dimension_permitida(u16::from_be_bytes([ancho_1, ancho_2]).into())
        && matches!(componentes, 1 | 3 | 4)
        && detalle.len() == usize::from(componentes) * BYTES_POR_COMPONENTE_DE_CUADRO;
    valido.then_some(componentes)
}

fn barrido_valido(datos: &[u8], componentes_del_cuadro: u8) -> bool {
    datos.split_first().is_some_and(|(componentes, detalle)| {
        let esperado =
            usize::from(*componentes) * BYTES_POR_COMPONENTE_DE_BARRIDO + BYTES_FINALES_DE_BARRIDO;
        (1..=componentes_del_cuadro).contains(componentes) && detalle.len() == esperado
    })
}

fn saltar_datos_de_imagen(contenido: &[u8]) -> Option<&[u8]> {
    let fin = contenido
        .windows(2)
        .position(|par| par[0] == PREFIJO_DE_MARCADOR && termina_los_datos(par[1]))?;
    (fin > 0).then(|| &contenido[fin..])
}

fn termina_los_datos(byte: u8) -> bool {
    !matches!(byte, 0x00 | 0xD0..=0xD7 | PREFIJO_DE_MARCADOR)
}
