use std::sync::Arc;

use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, Borrador, ClienteBorrador, FormaPago,
    ItemBorrador, MetodoPago, ReferenciaFacturaAutorizada, TipoOrganizacion,
};
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::ResolucionEmpresa;
use coral_infra::facturacion::matias::{
    CacheCatalogosMatias, ClienteMatias, LimitadorMatias, TokenMatias,
};
use coral_infra::facturacion::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, ConsultasProveedor, DescargaDocumentos,
    EmisorDocumentos, EstadoRemoto, MotivoCorreccion, NumeroConsultaEstado, OpcionesDescarga,
    ReferenciaDocumento, ResultadoEmision, SolicitudEmision, SolicitudEmisionNotaCredito,
    SolicitudEmisionNotaDebito, TipoDocumento,
};
use tokio::sync::Mutex;
use uuid::Uuid;

const ENV_EJECUTAR_SANDBOX: &str = "CORAL_RUN_SANDBOX_TESTS";
const ENV_CLAVE_SANDBOX: &str = "MATIAS_SANDBOX_API_KEY";
const URL_SANDBOX_MATIAS: &str = "https://sandbox-api.matias-api.com/api/ubl2.1";
const NIT_TITULAR_SANDBOX: &str = "901350625";
const RESOLUCION_SANDBOX: &str = "18760000001";
const PREFIJO_FEV: &str = "FEV";
const PREFIJO_NC: &str = "NCFE";
const PREFIJO_ND: &str = "NDFE";
const CORREO_PRUEBA_SANDBOX: &str = "n@condorco.co";
const DOCUMENT_ID_NC: i64 = 5;
const DOCUMENT_ID_ND: i64 = 4;

fn cliente_sandbox() -> Option<(ClienteMatias, Arc<Mutex<CacheCatalogosMatias>>, Uuid)> {
    if std::env::var(ENV_EJECUTAR_SANDBOX).ok().as_deref() != Some("1") {
        eprintln!(
            "[sandbox] omitido: definir {ENV_EJECUTAR_SANDBOX}=1 para ejecutar pruebas sandbox"
        );
        return None;
    }
    let clave = match std::env::var(ENV_CLAVE_SANDBOX) {
        Ok(valor) if !valor.trim().is_empty() => valor,
        _ => {
            eprintln!("[sandbox] omitido: falta variable {ENV_CLAVE_SANDBOX} para pruebas sandbox");
            return None;
        }
    };
    let token = TokenMatias::nuevo(clave.trim()).expect("token sandbox válido");
    let empresa_id = Uuid::new_v4();
    let cache = Arc::new(Mutex::new(CacheCatalogosMatias::default()));
    let cliente = ClienteMatias::nuevo(
        Ambiente::Habilitacion,
        empresa_id,
        token,
        None,
        LimitadorMatias::nuevo(),
        Arc::clone(&cache),
        None,
    )
    .expect("cliente Matías sandbox");
    Some((cliente, cache, empresa_id))
}

fn fecha_colombia_hoy() -> String {
    (Utc::now() - ChronoDuration::hours(5))
        .format("%Y-%m-%d")
        .to_string()
}

fn cliente_receptor_sandbox() -> ClienteBorrador {
    ClienteBorrador {
        document_type: "CC".to_owned(),
        document_number: "1012345678".to_owned(),
        name: "JUAN PEREZ PRUEBA".to_owned(),
        email: CORREO_PRUEBA_SANDBOX.to_owned(),
        address: "Calle 10 # 20-30".to_owned(),
        city: "Bogota".to_owned(),
        phone: "3001234567".to_owned(),
        dv: String::new(),
        type_organization: TipoOrganizacion::Person,
    }
}

fn resolucion_sandbox(prefijo: &str) -> ResolucionEmpresa {
    ResolucionEmpresa {
        numero: RESOLUCION_SANDBOX.to_owned(),
        prefijo: prefijo.to_owned(),
        rango_desde: 1,
        rango_hasta: 1000,
        fecha_desde: NaiveDate::from_ymd_opt(2019, 1, 19).unwrap(),
        fecha_hasta: NaiveDate::from_ymd_opt(2030, 1, 19).unwrap(),
    }
}

fn construir_solicitud_fev(factura_id: Uuid, empresa_id: Uuid, fecha: &str) -> SolicitudEmision {
    let borrador = Borrador {
        issue_date: fecha.to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: cliente_receptor_sandbox(),
        items: vec![ItemBorrador {
            description: "Servicio de prueba sandbox coral".to_owned(),
            quantity: "2".to_owned(),
            unit_price: "50000".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: "19".into(),
        }],
        notes: "Factura de prueba de integracion sandbox".to_owned(),
    };
    let validado = validar_borrador(&borrador).expect("borrador FEV válido");
    let totales = calcular_totales_documento(&validado);
    SolicitudEmision {
        factura_id,
        empresa_id,
        borrador,
        totales,
        resolucion: resolucion_sandbox(PREFIJO_FEV),
        envio_anterior: None,
    }
}

fn construir_solicitud_nc_parcial(
    nota_credito_id: Uuid,
    empresa_id: Uuid,
    fecha: &str,
    motivo_id: &str,
    referencia_factura: ReferenciaFacturaAutorizada,
) -> SolicitudEmisionNotaCredito {
    let borrador = Borrador {
        issue_date: fecha.to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: cliente_receptor_sandbox(),
        items: vec![ItemBorrador {
            description: "Devolucion parcial servicio sandbox coral".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "50000".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: "19".into(),
        }],
        notes: "Nota credito parcial de prueba sandbox".to_owned(),
    };
    let validado = validar_borrador(&borrador).expect("borrador NC válido");
    let totales = calcular_totales_documento(&validado);
    SolicitudEmisionNotaCredito {
        nota_credito_id,
        empresa_id,
        motivo_correccion_id: motivo_id.to_owned(),
        observaciones: Some("Devolucion parcial en prueba sandbox".to_owned()),
        referencia_factura,
        borrador,
        totales,
        resolucion: resolucion_sandbox(PREFIJO_NC),
        envio_anterior: None,
    }
}

fn construir_solicitud_nd(
    nota_debito_id: Uuid,
    empresa_id: Uuid,
    fecha: &str,
    motivo_id: &str,
    referencia_factura: ReferenciaFacturaAutorizada,
) -> SolicitudEmisionNotaDebito {
    let borrador = Borrador {
        issue_date: fecha.to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: cliente_receptor_sandbox(),
        items: vec![ItemBorrador {
            description: "Cargo adicional prueba sandbox coral".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "10000".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: "19".into(),
        }],
        notes: "Nota debito de prueba sandbox".to_owned(),
    };
    let validado = validar_borrador(&borrador).expect("borrador ND válido");
    let totales = calcular_totales_documento(&validado);
    SolicitudEmisionNotaDebito {
        nota_debito_id,
        empresa_id,
        motivo_correccion_id: motivo_id.to_owned(),
        observaciones: Some("Cargo adicional en prueba sandbox".to_owned()),
        referencia_factura,
        borrador,
        totales,
        resolucion: resolucion_sandbox(PREFIJO_ND),
        envio_anterior: None,
    }
}

fn elegir_motivo_nc_parcial(motivos: &[MotivoCorreccion]) -> &MotivoCorreccion {
    motivos
        .iter()
        .find(|m| m.code == "1")
        .or_else(|| {
            motivos
                .iter()
                .find(|m| m.description.to_ascii_lowercase().contains("parcial"))
        })
        .or_else(|| motivos.first())
        .expect("catálogo NC no vacío")
}

fn elegir_motivo_nd(motivos: &[MotivoCorreccion]) -> &MotivoCorreccion {
    motivos
        .iter()
        .find(|m| m.code == "1")
        .or_else(|| motivos.first())
        .expect("catálogo ND no vacío")
}

fn numero_con_prefijo(numero_bruto: &str, prefijo: &str) -> String {
    let limpio = numero_bruto.trim();
    if limpio.starts_with(prefijo) {
        limpio.to_owned()
    } else {
        format!("{prefijo}{limpio}")
    }
}

#[tokio::test]
#[ignore]
async fn sandbox_consulta_titular_empresa() {
    let Some((cliente, _, _)) = cliente_sandbox() else {
        return;
    };
    let nit = cliente
        .nit_titular()
        .await
        .expect("consulta de titular en sandbox");
    println!("[sandbox] titular NIT: {nit}");
    assert_eq!(nit, NIT_TITULAR_SANDBOX);
}

#[tokio::test]
#[ignore]
async fn sandbox_consulta_motivos_correccion() {
    let Some((cliente, cache, _)) = cliente_sandbox() else {
        return;
    };
    assert!(cache
        .lock()
        .await
        .motivos_correccion(Ambiente::Habilitacion, URL_SANDBOX_MATIAS)
        .is_none());

    let motivos_nc = cliente
        .consultar_motivos_correccion(Some(DOCUMENT_ID_NC))
        .await
        .expect("motivos NC sandbox");
    assert!(!motivos_nc.is_empty(), "motivos NC no deben estar vacíos");
    assert!(motivos_nc.iter().all(|m| m.document_id == DOCUMENT_ID_NC));

    assert!(
        cache
            .lock()
            .await
            .motivos_correccion(Ambiente::Habilitacion, URL_SANDBOX_MATIAS)
            .is_some(),
        "catálogo debe quedar cacheado tras la primera consulta"
    );

    let motivos_nd = cliente
        .consultar_motivos_correccion(Some(DOCUMENT_ID_ND))
        .await
        .expect("motivos ND sandbox");
    assert!(!motivos_nd.is_empty(), "motivos ND no deben estar vacíos");
    assert!(motivos_nd.iter().all(|m| m.document_id == DOCUMENT_ID_ND));

    let motivos_nc_cache = cliente
        .consultar_motivos_correccion(Some(DOCUMENT_ID_NC))
        .await
        .expect("motivos NC desde caché");
    assert_eq!(motivos_nc, motivos_nc_cache);

    println!(
        "[sandbox] motivos corrección NC={} ND={}",
        motivos_nc.len(),
        motivos_nd.len()
    );
    for m in &motivos_nc {
        println!("  NC id={} code={} desc={}", m.id, m.code, m.description);
    }
    for m in &motivos_nd {
        println!("  ND id={} code={} desc={}", m.id, m.code, m.description);
    }
}

#[tokio::test]
#[ignore]
async fn sandbox_consulta_ultimo_documento_fev() {
    let Some((cliente, _, _)) = cliente_sandbox() else {
        return;
    };
    let consulta = ConsultaUltimoDocumento {
        resolution: RESOLUCION_SANDBOX.to_owned(),
        prefix: Some(PREFIJO_FEV.to_owned()),
    };
    let ultimo = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect("consulta último documento FEV");
    println!("[sandbox] último documento FEV: {ultimo:?}");
}

#[tokio::test]
#[ignore]
async fn sandbox_flujo_completo_fev_nc_nd_descargas_correo() {
    let Some((cliente, _, empresa_id)) = cliente_sandbox() else {
        return;
    };
    let fecha_hoy = fecha_colombia_hoy();

    let consulta_ultimo_fev = ConsultaUltimoDocumento {
        resolution: RESOLUCION_SANDBOX.to_owned(),
        prefix: Some(PREFIJO_FEV.to_owned()),
    };
    let ultimo_antes = cliente
        .consultar_ultimo_documento(&consulta_ultimo_fev)
        .await
        .expect("ultimo_documento FEV antes de emitir");
    println!("[sandbox] ultimo_documento FEV antes: {ultimo_antes:?}");

    let motivos_nc = cliente
        .consultar_motivos_correccion(Some(DOCUMENT_ID_NC))
        .await
        .expect("motivos corrección NC");
    let motivos_nd = cliente
        .consultar_motivos_correccion(Some(DOCUMENT_ID_ND))
        .await
        .expect("motivos corrección ND");
    assert!(!motivos_nc.is_empty());
    assert!(!motivos_nd.is_empty());
    let motivo_nc = elegir_motivo_nc_parcial(&motivos_nc);
    let motivo_nd = elegir_motivo_nd(&motivos_nd);
    println!(
        "[sandbox] motivo NC elegido: id={} code={} ({})",
        motivo_nc.id, motivo_nc.code, motivo_nc.description
    );
    println!(
        "[sandbox] motivo ND elegido: id={} code={} ({})",
        motivo_nd.id, motivo_nd.code, motivo_nd.description
    );

    let factura_id = Uuid::new_v4();
    let solicitud_fev = construir_solicitud_fev(factura_id, empresa_id, &fecha_hoy);
    let preparada_fev = cliente
        .preparar_emision(&solicitud_fev)
        .await
        .expect("preparar emisión FEV");
    let resultado_fev = cliente.emitir(&preparada_fev).await;
    let datos_fev = match resultado_fev {
        ResultadoEmision::Autorizada(datos) => datos,
        otro => panic!("emisión FEV en sandbox no autorizada: {otro:?}"),
    };
    let numero_fev_bruto = datos_fev
        .numero
        .clone()
        .expect("FEV autorizada debe devolver número");
    let cufe_fev = datos_fev
        .cufe
        .clone()
        .expect("FEV autorizada debe devolver CUFE/track_id");
    let numero_fev_completo = numero_con_prefijo(&numero_fev_bruto, PREFIJO_FEV);
    println!(
        "[sandbox] FEV autorizada: numero_bruto={} numero={} track_id={} ref={:?}",
        numero_fev_bruto, numero_fev_completo, cufe_fev, datos_fev.referencia_proveedor
    );

    let ref_fev = ReferenciaDocumento {
        factura_id,
        cufe: Some(cufe_fev.clone()),
        referencia_proveedor: datos_fev.referencia_proveedor.clone(),
        numero: Some(numero_fev_completo.clone()),
    };

    let estado_doc = cliente
        .consultar_estado(&ref_fev)
        .await
        .expect("consultar_estado FEV");
    println!("[sandbox] consultar_estado FEV: {estado_doc:?}");
    assert!(
        matches!(estado_doc, EstadoRemoto::Autorizada(_)),
        "se esperaba FEV autorizada en consultar_estado, recibido: {estado_doc:?}"
    );

    let estado_interno = cliente
        .consultar_estado_interno(&ConsultaEstadoInterno {
            numero: NumeroConsultaEstado::prefijado(&numero_fev_completo),
            prefix: Some(PREFIJO_FEV.to_owned()),
            resolution: Some(RESOLUCION_SANDBOX.to_owned()),
            order_number: None,
            type_document_id: Some(7),
        })
        .await
        .expect("consultar_estado_interno FEV");
    println!("[sandbox] consultar_estado_interno FEV: {estado_interno:?}");

    let ultimo_despues = cliente
        .consultar_ultimo_documento(&consulta_ultimo_fev)
        .await
        .expect("ultimo_documento FEV después de emitir")
        .expect("ultimo_documento FEV debe existir tras emitir");
    println!("[sandbox] ultimo_documento FEV después: {ultimo_despues:?}");
    let numero_ultimo = ultimo_despues
        .document_number
        .as_deref()
        .expect("ultimo_documento debe tener document_number");
    assert!(
        numero_ultimo == numero_fev_bruto || numero_ultimo == numero_fev_completo,
        "ultimo_documento ({numero_ultimo}) no coincide con FEV emitida \
         ({numero_fev_bruto} / {numero_fev_completo})"
    );

    let pdf_normal = cliente
        .descargar_documento(&ref_fev, TipoDocumento::Pdf, OpcionesDescarga::default())
        .await
        .expect("descarga PDF normal")
        .expect("PDF normal debe existir");
    assert_eq!(pdf_normal.content_type, "application/pdf");
    assert!(pdf_normal.bytes.starts_with(b"%PDF"));
    assert!(!pdf_normal.bytes.is_empty());

    let pdf_regen = cliente
        .descargar_documento(
            &ref_fev,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("descarga PDF regenerado")
        .expect("PDF regenerado debe existir");
    assert_eq!(pdf_regen.content_type, "application/pdf");
    assert!(pdf_regen.bytes.starts_with(b"%PDF"));
    assert!(!pdf_regen.bytes.is_empty());

    let xml_doc = cliente
        .descargar_documento(&ref_fev, TipoDocumento::Xml, OpcionesDescarga::default())
        .await
        .expect("descarga XML")
        .expect("XML debe existir");
    assert_eq!(xml_doc.content_type, "application/xml");
    assert!(!xml_doc.bytes.is_empty());
    assert!(String::from_utf8_lossy(&xml_doc.bytes)
        .trim_start()
        .starts_with('<'));

    let attached_doc = cliente
        .descargar_documento(
            &ref_fev,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("descarga Attached Document")
        .expect("Attached Document debe existir");
    assert!(!attached_doc.bytes.is_empty());
    assert!(
        attached_doc.content_type == "application/xml"
            || attached_doc.content_type == "application/zip",
        "content_type inesperado para Attached: {}",
        attached_doc.content_type
    );

    let referencia_factura = ReferenciaFacturaAutorizada {
        numero: numero_fev_completo.clone(),
        fecha: fecha_hoy.clone(),
        cufe: cufe_fev.clone(),
    };

    let nota_credito_id = Uuid::new_v4();
    let solicitud_nc = construir_solicitud_nc_parcial(
        nota_credito_id,
        empresa_id,
        &fecha_hoy,
        &motivo_nc.code,
        referencia_factura.clone(),
    );
    let preparada_nc = cliente
        .preparar_emision_nota_credito(&solicitud_nc)
        .await
        .expect("preparar emisión NC");
    let resultado_nc = cliente.emitir(&preparada_nc).await;
    let datos_nc = match resultado_nc {
        ResultadoEmision::Autorizada(datos) => datos,
        otro => panic!("emisión NC en sandbox no autorizada: {otro:?}"),
    };
    let numero_nc = datos_nc
        .numero
        .clone()
        .expect("NC autorizada debe devolver número");
    let cufe_nc = datos_nc
        .cufe
        .clone()
        .expect("NC autorizada debe devolver CUDE/track_id");

    let nota_debito_id = Uuid::new_v4();
    let solicitud_nd = construir_solicitud_nd(
        nota_debito_id,
        empresa_id,
        &fecha_hoy,
        &motivo_nd.code,
        referencia_factura,
    );
    let preparada_nd = cliente
        .preparar_emision_nota_debito(&solicitud_nd)
        .await
        .expect("preparar emisión ND");
    let resultado_nd = cliente.emitir(&preparada_nd).await;
    let datos_nd = match resultado_nd {
        ResultadoEmision::Autorizada(datos) => datos,
        otro => panic!("emisión ND en sandbox no autorizada: {otro:?}"),
    };
    let numero_nd = datos_nd
        .numero
        .clone()
        .expect("ND autorizada debe devolver número");
    let cufe_nd = datos_nd
        .cufe
        .clone()
        .expect("ND autorizada debe devolver CUDE/track_id");

    let destinatarios = vec![CORREO_PRUEBA_SANDBOX.to_owned()];
    let resultado_correo = cliente
        .reenviar_correo(&cufe_fev, &destinatarios)
        .await
        .expect("reenviar_correo FEV")
        .expect("reenviar_correo debe encontrar la FEV emitida");
    assert_eq!(resultado_correo.recipients_count, 1);

    println!("=== RESUMEN SANDBOX MATIAS ===");
    println!(
        "FEV: prefijo={} numero={} track_id={}",
        PREFIJO_FEV, numero_fev_completo, cufe_fev
    );
    println!(
        "NC : prefijo={} numero={} track_id={}",
        PREFIJO_NC,
        numero_con_prefijo(&numero_nc, PREFIJO_NC),
        cufe_nc
    );
    println!(
        "ND : prefijo={} numero={} track_id={}",
        PREFIJO_ND,
        numero_con_prefijo(&numero_nd, PREFIJO_ND),
        cufe_nd
    );
    println!(
        "Descargas FEV: pdf={}B pdf_regen={}B xml={}B attached={}B ({})",
        pdf_normal.bytes.len(),
        pdf_regen.bytes.len(),
        xml_doc.bytes.len(),
        attached_doc.bytes.len(),
        attached_doc.content_type
    );
    println!(
        "Correo reenviado a {}: recipients_count={}",
        CORREO_PRUEBA_SANDBOX, resultado_correo.recipients_count
    );
}
