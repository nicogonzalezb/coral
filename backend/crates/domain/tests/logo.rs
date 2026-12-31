#[path = "../../../tests/imagenes/mod.rs"]
mod imagenes;

use coral_domain::logo::{Logo, LogoInvalido, TipoLogo, DIMENSION_MAXIMA_LOGO, TAMANO_MAXIMO_LOGO};
use imagenes::{
    cabecera_png, fragmento_png, ilegibles, insertar, jpeg_con_dimensiones, jpeg_de_tamano, png,
    png_con_texto, png_de_tamano, posicion, segmento_jpeg, FIN_DE_CABECERA_PNG, FIRMA_PNG, JPEG,
    JPEG_ALTO_EXCEDIDO, JPEG_ANCHO_EXCEDIDO, JPEG_MAXIMO, JPEG_PROGRESIVO, PIXEL_NEGRO_COMPRIMIDO,
    PNG, PNG_CON_PALETA,
};
use png::{BitDepth, ColorType, Encoder};

const INDICE_CERO_COMPRIMIDO: &[u8] = b"\x78\x01\x01\x02\x00\xfd\xff\x00\x00\x00\x02\x00\x01";
const IMAGENES: [(&[u8], TipoLogo); 4] = [
    (PNG, TipoLogo::Png),
    (PNG_CON_PALETA, TipoLogo::Png),
    (JPEG, TipoLogo::Jpeg),
    (JPEG_PROGRESIVO, TipoLogo::Jpeg),
];

fn exigir_rechazo(contenido: Vec<u8>, caso: &str) {
    assert_eq!(
        Logo::validar(contenido),
        Err(LogoInvalido::FormatoNoPermitido),
        "{caso}"
    );
}

fn png_codificado(ancho: u32, alto: u32, color: ColorType, profundidad: BitDepth) -> Vec<u8> {
    let mut contenido = Vec::new();
    let mut codificador = Encoder::new(&mut contenido, ancho, alto);
    codificador.set_color(color);
    codificador.set_depth(profundidad);
    if color == ColorType::Indexed {
        codificador.set_palette(vec![0; 3]);
    }
    let bits_por_fila = ancho as usize * color.samples() * profundidad as usize;
    let pixeles = vec![0; bits_por_fila.div_ceil(8) * alto as usize];
    let mut escritor = codificador.write_header().expect("cabecera");
    escritor.write_image_data(&pixeles).expect("pixeles");
    escritor.finish().expect("final");
    contenido
}

fn sin_segmentos(contenido: &[u8], marcador: u8) -> Vec<u8> {
    let mut resultado = contenido.to_vec();
    while let Some(inicio) = resultado.windows(2).position(|par| par == [0xFF, marcador]) {
        let longitud = u16::from_be_bytes([resultado[inicio + 2], resultado[inicio + 3]]);
        resultado.drain(inicio..inicio + 2 + usize::from(longitud));
    }
    resultado
}

#[test]
fn acepta_imagenes_reales_y_detecta_su_tipo() {
    for (contenido, tipo) in IMAGENES {
        let logo = Logo::validar(contenido.to_vec()).expect("logo valido");
        assert_eq!(logo.tipo(), tipo);
        assert_eq!(logo.tamano(), contenido.len());
        assert_eq!(logo.contenido(), contenido);
    }
    assert!(Logo::validar(png_con_texto("Empresa Ficticia")).is_ok());
}

#[test]
fn acepta_todos_los_colores_y_profundidades_de_png() {
    use BitDepth::{Eight, Four, One, Sixteen, Two};
    let combinaciones: [(ColorType, &[BitDepth]); 5] = [
        (ColorType::Grayscale, &[One, Two, Four, Eight, Sixteen]),
        (ColorType::Rgb, &[Eight, Sixteen]),
        (ColorType::Indexed, &[One, Two, Four, Eight]),
        (ColorType::GrayscaleAlpha, &[Eight, Sixteen]),
        (ColorType::Rgba, &[Eight, Sixteen]),
    ];
    for (color, profundidades) in combinaciones {
        for profundidad in profundidades {
            let contenido = png_codificado(17, 9, color, *profundidad);
            assert!(
                Logo::validar(contenido).is_ok(),
                "{color:?} {profundidad:?}"
            );
        }
    }
}

#[test]
fn rechaza_imagenes_con_estructura_correcta_que_no_se_decodifican() {
    for (caso, contenido) in ilegibles() {
        exigir_rechazo(contenido, caso);
    }
}

#[test]
fn acepta_el_tamano_exacto_y_rechaza_un_byte_mas() {
    for crear in [png_de_tamano, jpeg_de_tamano] {
        let exacto = Logo::validar(crear(TAMANO_MAXIMO_LOGO)).expect("tamano exacto");
        assert_eq!(exacto.tamano(), TAMANO_MAXIMO_LOGO);
        assert_eq!(
            Logo::validar(crear(TAMANO_MAXIMO_LOGO + 1)),
            Err(LogoInvalido::DemasiadoGrande)
        );
    }
}

#[test]
fn rechaza_vacios_y_otros_formatos() {
    assert_eq!(Logo::validar(Vec::new()), Err(LogoInvalido::Vacio));
    for contenido in [
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".as_slice(),
        b"GIF89a",
        b"RIFF\x00\x00\x00\x00WEBP",
        b"texto",
        FIRMA_PNG,
        b"\xff\xd8",
        b"\xff\xd8\xff",
        b"\xff\xd8\xff\xd9",
        b" \xff\xd8\xff",
    ] {
        exigir_rechazo(contenido.to_vec(), &format!("{contenido:?}"));
    }
}

#[test]
fn rechaza_cualquier_truncamiento_y_datos_sobrantes() {
    for (contenido, tipo) in IMAGENES {
        for fin in 1..contenido.len() {
            exigir_rechazo(contenido[..fin].to_vec(), &format!("{tipo:?} hasta {fin}"));
        }
        exigir_rechazo([contenido, b"\0"].concat(), "byte sobrante");
        exigir_rechazo([contenido, contenido].concat(), "imagen duplicada");
    }
}

#[test]
fn rechaza_un_png_con_cualquier_byte_alterado() {
    for contenido in [PNG, PNG_CON_PALETA] {
        for indice in 0..contenido.len() {
            let mut alterado = contenido.to_vec();
            alterado[indice] ^= 0x01;
            exigir_rechazo(alterado, &format!("byte {indice}"));
        }
    }
}

#[test]
fn exige_el_orden_de_los_fragmentos_png() {
    let ihdr = &*cabecera_png(1, 1, [8, 2, 0, 0, 0]);
    let indexada = &*cabecera_png(1, 1, [8, 3, 0, 0, 0]);
    let gris = &*cabecera_png(1, 1, [8, 0, 0, 0, 0]);
    let paleta = &*fragmento_png(b"PLTE", &[0; 3]);
    let paleta_incompleta = &*fragmento_png(b"PLTE", &[0; 4]);
    let paleta_excesiva = &*fragmento_png(b"PLTE", &[0; 257 * 3]);
    let idat = &*fragmento_png(b"IDAT", PIXEL_NEGRO_COMPRIMIDO);
    let (inicio, resto) = PIXEL_NEGRO_COMPRIMIDO.split_at(6);
    let idat_inicial = &*fragmento_png(b"IDAT", inicio);
    let idat_restante = &*fragmento_png(b"IDAT", resto);
    let idat_indexado = &*fragmento_png(b"IDAT", INDICE_CERO_COMPRIMIDO);
    let animacion = &*fragmento_png(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]);
    let idat_vacio = &*fragmento_png(b"IDAT", b"");
    let texto = &*fragmento_png(b"tEXt", b"Comment\0x");
    let critico = &*fragmento_png(b"ABCD", b"");
    let iend = &*fragmento_png(b"IEND", b"");
    let iend_con_datos = &*fragmento_png(b"IEND", b"x");

    let validos: [&[&[u8]]; 4] = [
        &[ihdr, idat, iend],
        &[ihdr, idat_inicial, idat_restante, iend],
        &[ihdr, texto, idat, texto, iend],
        &[indexada, paleta, idat_indexado, iend],
    ];
    for fragmentos in validos {
        assert!(Logo::validar(png(fragmentos)).is_ok(), "{fragmentos:?}");
    }

    let invalidos: [(&str, &[&[u8]]); 15] = [
        ("cabecera tardia", &[texto, ihdr, idat, iend]),
        ("cabecera repetida", &[ihdr, ihdr, idat, iend]),
        ("sin imagen", &[ihdr, iend]),
        ("imagen vacia", &[ihdr, idat_vacio, iend]),
        (
            "imagen partida",
            &[ihdr, idat_inicial, texto, idat_restante, iend],
        ),
        ("imagen incompleta", &[ihdr, idat_inicial, iend]),
        ("animacion", &[ihdr, animacion, idat, iend]),
        ("sin final", &[ihdr, idat]),
        ("final con datos", &[ihdr, idat, iend_con_datos]),
        ("indexada sin paleta", &[indexada, idat_indexado, iend]),
        (
            "paleta incompleta",
            &[indexada, paleta_incompleta, idat_indexado, iend],
        ),
        (
            "paleta excesiva",
            &[indexada, paleta_excesiva, idat_indexado, iend],
        ),
        (
            "paleta repetida",
            &[indexada, paleta, paleta, idat_indexado, iend],
        ),
        ("paleta en grises", &[gris, paleta, idat, iend]),
        ("critico desconocido", &[ihdr, critico, idat, iend]),
    ];
    for (caso, fragmentos) in invalidos {
        exigir_rechazo(png(fragmentos), caso);
    }
}

#[test]
fn exige_una_cabecera_png_valida() {
    let maxima = DIMENSION_MAXIMA_LOGO;
    let con_dimensiones =
        |ancho, alto| png_codificado(ancho, alto, ColorType::Rgb, BitDepth::Eight);
    assert!(Logo::validar(con_dimensiones(maxima, maxima)).is_ok());
    for (ancho, alto) in [(maxima + 1, 1), (1, maxima + 1)] {
        exigir_rechazo(con_dimensiones(ancho, alto), &format!("{ancho}x{alto}"));
    }
    let con_cabecera = |ancho, alto, opciones| {
        png(&[
            &cabecera_png(ancho, alto, opciones),
            &fragmento_png(b"IDAT", PIXEL_NEGRO_COMPRIMIDO),
            &fragmento_png(b"IEND", b""),
        ])
    };
    let rgb = [8, 2, 0, 0, 0];
    assert!(Logo::validar(con_cabecera(1, 1, rgb)).is_ok());
    for (ancho, alto) in [(0, 1), (1, 0)] {
        exigir_rechazo(con_cabecera(ancho, alto, rgb), &format!("{ancho}x{alto}"));
    }
    for opciones in [
        [3, 0, 0, 0, 0],
        [4, 2, 0, 0, 0],
        [16, 3, 0, 0, 0],
        [8, 5, 0, 0, 0],
        [8, 2, 1, 0, 0],
        [8, 2, 0, 1, 0],
        [8, 2, 0, 0, 2],
    ] {
        exigir_rechazo(con_cabecera(1, 1, opciones), &format!("{opciones:?}"));
    }
    let corta = png(&[
        &fragmento_png(b"IHDR", &[0; 12]),
        &PNG[FIN_DE_CABECERA_PNG..],
    ]);
    exigir_rechazo(corta, "cabecera corta");
}

#[test]
fn exige_dimensiones_validas_en_jpeg() {
    assert!(Logo::validar(JPEG_MAXIMO.to_vec()).is_ok());
    exigir_rechazo(JPEG_ANCHO_EXCEDIDO.to_vec(), "ancho excedido");
    exigir_rechazo(JPEG_ALTO_EXCEDIDO.to_vec(), "alto excedido");
    for (alto, ancho) in [(0, 120), (40, 0)] {
        exigir_rechazo(
            jpeg_con_dimensiones(alto, ancho),
            &format!("{ancho}x{alto}"),
        );
    }
}

#[test]
fn exige_los_segmentos_de_jpeg() {
    assert!(Logo::validar(insertar(JPEG, 2, &[0xFF, 0xFF])).is_ok());
    for (nombre, marcador) in [
        ("cuadro", 0xC0),
        ("cuantizacion", 0xDB),
        ("huffman", 0xC4),
        ("barrido", 0xDA),
    ] {
        exigir_rechazo(sin_segmentos(JPEG, marcador), &format!("sin {nombre}"));
    }

    let inicio_del_cuadro = posicion(JPEG, &[0xFF, 0xC0]);
    let cuadro = &JPEG[inicio_del_cuadro..inicio_del_cuadro + 19];
    let barrido_incoherente = segmento_jpeg(0xDA, &[2, 1, 0, 2, 0, 0, 63, 0]);
    let antes_del_barrido = posicion(JPEG, &[0xFF, 0xDA]);
    let inserciones: [(&str, usize, &[u8]); 8] = [
        ("cuadro repetido", 2, cuadro),
        ("cuadro sin perdida", 2, &segmento_jpeg(0xC3, &[0; 9])),
        ("inicio repetido", 2, &[0xFF, 0xD8]),
        ("longitud cero", 2, &[0xFF, 0xFE, 0, 0]),
        ("longitud uno", 2, &[0xFF, 0xFE, 0, 1]),
        ("longitud excesiva", 2, &[0xFF, 0xFE, 0xFF, 0xFF]),
        ("bytes entre segmentos", antes_del_barrido, b"x"),
        (
            "barrido incoherente",
            antes_del_barrido,
            &barrido_incoherente,
        ),
    ];
    for (caso, lugar, bytes) in inserciones {
        exigir_rechazo(insertar(JPEG, lugar, bytes), caso);
    }
    let arbitrario = [b"\xff\xd8\xff\xe0".as_slice(), &[b'x'; 200], b"\xff\xd9"].concat();
    exigir_rechazo(arbitrario, "contenido arbitrario tras la firma");
}

#[test]
fn la_depuracion_no_muestra_el_contenido() {
    let logo = Logo::validar(PNG.to_vec()).expect("logo valido");
    assert_eq!(
        format!("{logo:?}"),
        format!("Logo {{ tipo: Png, tamano: {} }}", PNG.len())
    );
}
