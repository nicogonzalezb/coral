pub const PNG: &[u8] = include_bytes!("logo.png");
pub const PNG_CON_PALETA: &[u8] = include_bytes!("logo-paleta.png");
pub const JPEG: &[u8] = include_bytes!("logo.jpg");
pub const JPEG_PROGRESIVO: &[u8] = include_bytes!("logo-progresivo.jpg");

pub const JPEG_MAXIMO: &[u8] = include_bytes!("logo-maximo.jpg");
pub const JPEG_ANCHO_EXCEDIDO: &[u8] = include_bytes!("logo-ancho-excedido.jpg");
pub const JPEG_ALTO_EXCEDIDO: &[u8] = include_bytes!("logo-alto-excedido.jpg");

pub const FIRMA_PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
pub const FIN_DE_CABECERA_PNG: usize = 33;
pub const PIXEL_NEGRO_COMPRIMIDO: &[u8] =
    b"\x78\x01\x01\x04\x00\xfb\xff\x00\x00\x00\x00\x00\x04\x00\x01";
const FIN_DE_INICIO_JPEG: usize = 2;
const ENVOLTURA_FRAGMENTO_PNG: usize = 12;
const ENVOLTURA_COMENTARIO_JPEG: usize = 4;
const TAMANO_MAXIMO_COMENTARIO_JPEG: usize = 65_537;

pub fn crc32(datos: &[u8]) -> u32 {
    !datos.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |valor, _| {
            (valor >> 1) ^ (0xEDB8_8320 * (valor & 1))
        })
    })
}

pub fn fragmento_png(tipo: &[u8; 4], datos: &[u8]) -> Vec<u8> {
    let longitud = u32::try_from(datos.len()).expect("longitud del fragmento");
    let protegido = [tipo.as_slice(), datos].concat();
    [
        longitud.to_be_bytes().as_slice(),
        &protegido,
        &crc32(&protegido).to_be_bytes(),
    ]
    .concat()
}

pub fn segmento_jpeg(marcador: u8, datos: &[u8]) -> Vec<u8> {
    let longitud = u16::try_from(datos.len() + 2).expect("longitud del segmento");
    [&[0xFF, marcador], longitud.to_be_bytes().as_slice(), datos].concat()
}

pub fn insertar(contenido: &[u8], posicion: usize, nuevo: &[u8]) -> Vec<u8> {
    let (antes, despues) = contenido.split_at(posicion);
    [antes, nuevo, despues].concat()
}

pub fn png_con_texto(texto: &str) -> Vec<u8> {
    let datos = [b"Comment\0", texto.as_bytes()].concat();
    insertar(PNG, FIN_DE_CABECERA_PNG, &fragmento_png(b"tEXt", &datos))
}

pub fn png_de_tamano(tamano: usize) -> Vec<u8> {
    let relleno = vec![0; tamano - PNG.len() - ENVOLTURA_FRAGMENTO_PNG];
    insertar(PNG, FIN_DE_CABECERA_PNG, &fragmento_png(b"raNd", &relleno))
}

pub fn jpeg_de_tamano(tamano: usize) -> Vec<u8> {
    let mut comentarios = Vec::new();
    let mut faltante = tamano - JPEG.len();
    while faltante > 0 {
        let mut parte = faltante.min(TAMANO_MAXIMO_COMENTARIO_JPEG);
        if (1..ENVOLTURA_COMENTARIO_JPEG).contains(&(faltante - parte)) {
            parte -= ENVOLTURA_COMENTARIO_JPEG;
        }
        let relleno = vec![b' '; parte - ENVOLTURA_COMENTARIO_JPEG];
        comentarios.extend(segmento_jpeg(0xFE, &relleno));
        faltante -= parte;
    }
    insertar(JPEG, FIN_DE_INICIO_JPEG, &comentarios)
}

pub fn posicion(contenido: &[u8], patron: &[u8]) -> usize {
    contenido
        .windows(patron.len())
        .position(|ventana| ventana == patron)
        .expect("patron en la imagen")
}

pub fn cabecera_png(ancho: u32, alto: u32, opciones: [u8; 5]) -> Vec<u8> {
    let datos = [
        ancho.to_be_bytes().as_slice(),
        &alto.to_be_bytes(),
        &opciones,
    ]
    .concat();
    fragmento_png(b"IHDR", &datos)
}

pub fn png(fragmentos: &[&[u8]]) -> Vec<u8> {
    [FIRMA_PNG, &fragmentos.concat()].concat()
}

pub fn jpeg_con_dimensiones(alto: u16, ancho: u16) -> Vec<u8> {
    let mut contenido = JPEG.to_vec();
    let inicio = posicion(JPEG, &[0xFF, 0xC0]) + 5;
    contenido[inicio..inicio + 2].copy_from_slice(&alto.to_be_bytes());
    contenido[inicio + 2..inicio + 4].copy_from_slice(&ancho.to_be_bytes());
    contenido
}

fn png_con_idat(datos: &[u8]) -> Vec<u8> {
    png(&[
        &cabecera_png(1, 1, [8, 2, 0, 0, 0]),
        &fragmento_png(b"IDAT", datos),
        &fragmento_png(b"IEND", b""),
    ])
}

fn jpeg_con_segmentos(contenido: &[u8], marcador: u8, datos: &[u8]) -> Vec<u8> {
    let mut resultado = contenido[..FIN_DE_INICIO_JPEG].to_vec();
    let mut inicio = FIN_DE_INICIO_JPEG;
    while contenido[inicio + 1] != 0xDA {
        let fin = fin_de_segmento_jpeg(contenido, inicio);
        if contenido[inicio + 1] == marcador {
            resultado.extend(segmento_jpeg(marcador, datos));
        } else {
            resultado.extend_from_slice(&contenido[inicio..fin]);
        }
        inicio = fin;
    }
    resultado.extend_from_slice(&contenido[inicio..]);
    resultado
}

fn fin_de_segmento_jpeg(contenido: &[u8], inicio: usize) -> usize {
    let longitud = u16::from_be_bytes([contenido[inicio + 2], contenido[inicio + 3]]);
    inicio + 2 + usize::from(longitud)
}

fn jpeg_con_primer_barrido(contenido: &[u8], barrido: &[u8]) -> Vec<u8> {
    let inicio = fin_de_segmento_jpeg(contenido, posicion(contenido, &[0xFF, 0xDA]));
    let longitud = contenido[inicio..]
        .windows(2)
        .position(|par| par[0] == 0xFF && par[1] != 0)
        .expect("fin del barrido");
    [
        &contenido[..inicio],
        barrido,
        &contenido[inicio + longitud..],
    ]
    .concat()
}

fn jpeg_sintetico() -> Vec<u8> {
    [
        vec![0xFF, 0xD8],
        segmento_jpeg(0xC0, &[8, 0, 1, 0, 1, 1, 1, 0x11, 0]),
        segmento_jpeg(0xDB, &[0; 65]),
        segmento_jpeg(0xC4, &[0; 17]),
        segmento_jpeg(0xDA, &[1, 1, 0, 0, 63, 0]),
        vec![0x12, 0xFF, 0x00, 0xFF, 0xD0, 0x34, 0xFF, 0xD9],
    ]
    .concat()
}

pub fn ilegibles() -> Vec<(&'static str, Vec<u8>)> {
    let mut adler_alterado = PIXEL_NEGRO_COMPRIMIDO.to_vec();
    *adler_alterado.last_mut().expect("adler") ^= 1;
    vec![
        ("PNG con IDAT arbitrario", png_con_idat(b"datos")),
        ("PNG con suma Adler alterada", png_con_idat(&adler_alterado)),
        (
            "PNG con menos filas que las declaradas",
            [
                FIRMA_PNG,
                &cabecera_png(4096, 4096, [8, 2, 0, 0, 0]),
                &PNG[FIN_DE_CABECERA_PNG..],
            ]
            .concat(),
        ),
        (
            "JPEG con dimensiones ajenas a sus datos",
            jpeg_con_dimensiones(4096, 4096),
        ),
        ("JPEG sintetico con tablas en cero", jpeg_sintetico()),
        (
            "JPEG con cuantizacion vacia",
            jpeg_con_segmentos(JPEG, 0xDB, b""),
        ),
        (
            "JPEG con cuantizacion en cero",
            jpeg_con_segmentos(JPEG, 0xDB, &[0; 65]),
        ),
        (
            "JPEG con Huffman vacio",
            jpeg_con_segmentos(JPEG, 0xC4, b""),
        ),
        (
            "JPEG con Huffman sin codigos",
            jpeg_con_segmentos(JPEG, 0xC4, &[0; 17]),
        ),
        (
            "JPEG con barrido arbitrario",
            jpeg_con_primer_barrido(JPEG, b"datos"),
        ),
        (
            "JPEG progresivo con barrido arbitrario",
            jpeg_con_primer_barrido(JPEG_PROGRESIVO, b"datos"),
        ),
        (
            "JPEG progresivo con barrido de un byte",
            jpeg_con_primer_barrido(JPEG_PROGRESIVO, &[0]),
        ),
    ]
}
