use std::sync::Arc;
use std::time::Duration;

use coral_domain::facturas::EstadoFactura;
use coral_domain::{Ambiente, RolEmpresa};
use coral_infra::facturacion::{ErrorProveedor, EstadoRemoto};
use coral_infra::facturas::ModoResultado;
use tokio::sync::Notify;

use crate::dependencias::ESPERA_LIBERACION;
use crate::errores::{CodigoError, ErrorApp};
use crate::pruebas::{
    autorizacion, borrador, borrador_invalido, totales, Edicion, Escenario, Pausa, Reserva,
    RespuestaTitular, MOTIVO,
};

use super::{actualizar, calcular_totales, conciliar, crear, emitir, liberar, listar, obtener};

fn pendiente(rol: RolEmpresa) -> Escenario {
    let mut escenario = Escenario::nuevo(rol);
    escenario.factura.estado = EstadoFactura::Unknown;
    escenario.factura.clave_idempotencia = Some("clave-1".to_owned());
    escenario
}

fn codigo(error: ErrorApp) -> CodigoError {
    match error {
        ErrorApp::ConCodigo(codigo, _) => codigo,
        otro => panic!("error inesperado: {otro:?}"),
    }
}

#[tokio::test]
async fn sin_membresia_ningun_caso_de_uso_toca_la_factura() {
    let mut escenario = Escenario::nuevo(RolEmpresa::Admin);
    escenario.rol = None;
    let (e, deps) = escenario.activar();
    let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.factura.id);
    let clave = "clave-1".to_owned();

    let resultados = [
        crear(&deps, empresa, usuario, borrador()).await.err(),
        obtener(&deps, empresa, usuario, id).await.err(),
        actualizar(&deps, empresa, usuario, id, borrador())
            .await
            .err(),
        listar(&deps, empresa, usuario, 20, 40).await.err(),
        calcular_totales(&deps, empresa, usuario, &borrador())
            .await
            .err(),
        emitir(&deps, empresa, usuario, id, clave).await.err(),
        conciliar(&deps, empresa, usuario, id).await.err(),
        liberar(&deps, empresa, usuario, id, MOTIVO).await.err(),
    ];

    for resultado in &resultados {
        assert_eq!(resultado, &Some(ErrorApp::NoEncontrado));
    }
    assert_eq!(e.llamadas(), vec!["rol"; resultados.len()]);
}

#[tokio::test]
async fn borradores_calculan_totales_exactos_y_se_guardan() {
    let (e, deps) = Escenario::nuevo(RolEmpresa::Facturador).activar();
    let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.factura.id);

    let creada = crear(&deps, empresa, usuario, borrador())
        .await
        .expect("crear");
    let actualizada = actualizar(&deps, empresa, usuario, id, borrador())
        .await
        .expect("actualizar");
    let calculados = calcular_totales(&deps, empresa, usuario, &borrador())
        .await
        .expect("calcular");
    let obtenida = obtener(&deps, empresa, usuario, id).await.expect("obtener");
    let lista = listar(&deps, empresa, usuario, 20, 40)
        .await
        .expect("listar");

    assert_eq!(creada.totales, totales());
    assert_eq!(actualizada.totales, totales());
    assert_eq!(calculados, totales());
    assert_eq!(obtenida, e.factura);
    assert_eq!(lista, vec![e.factura.clone()]);
}

#[tokio::test]
async fn borrador_invalido_no_llega_al_repositorio() {
    let (e, deps) = Escenario::nuevo(RolEmpresa::Facturador).activar();
    let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.factura.id);

    let al_crear = crear(&deps, empresa, usuario, borrador_invalido()).await;
    let al_actualizar = actualizar(&deps, empresa, usuario, id, borrador_invalido()).await;

    assert!(matches!(al_crear, Err(ErrorApp::Validacion(_))));
    assert!(matches!(al_actualizar, Err(ErrorApp::Validacion(_))));
    assert_eq!(e.llamadas(), ["rol", "rol"]);
}

#[tokio::test]
async fn actualizar_distingue_no_editable_y_contenido_bloqueado() {
    for (edicion, bloqueada) in [(Edicion::NoEditable, false), (Edicion::Bloqueada, true)] {
        let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
        escenario.edicion = edicion;
        let (e, deps) = escenario.activar();
        let error = actualizar(&deps, e.empresa_id, e.usuario_id, e.factura.id, borrador())
            .await
            .expect_err("edicion rechazada");
        if bloqueada {
            assert_eq!(codigo(error), CodigoError::ContentLocked);
        } else {
            assert_eq!(error, ErrorApp::ConflictoEditable);
        }
    }
}

#[tokio::test]
async fn emitir_reserva_antes_de_enviar_y_registra_despues() {
    let (e, deps) = Escenario::nuevo(RolEmpresa::Facturador).activar();

    let registro = emitir(
        &deps,
        e.empresa_id,
        e.usuario_id,
        e.factura.id,
        "clave-1".to_owned(),
    )
    .await
    .expect("emitida");

    assert_eq!(registro.estado, EstadoFactura::Authorized);
    assert_eq!(registro.cufe.as_deref(), Some("CLAVE-DIAN-1"));
    assert_eq!(registro.referencia_proveedor.as_deref(), Some("ENVIO-1"));
    assert_eq!(e.actualizacion().clave_intento.as_deref(), Some("clave-1"));
    assert_eq!(
        e.llamadas(),
        [
            "rol",
            "obtener_factura",
            "clave_usada",
            "configuracion",
            "proveedor",
            "preparar",
            "reservar",
            "emitir",
            "registrar",
        ]
    );
}

#[tokio::test]
async fn emitir_con_clave_ya_usada_devuelve_la_factura_sin_reenviar() {
    let mut misma_clave = pendiente(RolEmpresa::Facturador);
    misma_clave.factura.estado = EstadoFactura::Submitting;
    let mut clave_historica = Escenario::nuevo(RolEmpresa::Facturador);
    clave_historica.clave_usada = true;

    for escenario in [misma_clave, clave_historica] {
        let (e, deps) = escenario.activar();
        let registro = emitir(
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.factura.id,
            "clave-1".to_owned(),
        )
        .await
        .expect("repeticion");
        assert_eq!(registro, e.factura);
        assert!(!e.llamadas().contains(&"reservar"));
        assert!(!e.llamadas().contains(&"emitir"));
    }
}

#[tokio::test]
async fn emitir_no_envia_si_la_reserva_no_se_concede() {
    for (reserva, esperado) in [
        (Reserva::ClaveDistinta, CodigoError::InvalidState),
        (
            Reserva::ClaveEnOtroDocumento,
            CodigoError::IdempotencyKeyReused,
        ),
        (Reserva::Desactualizada, CodigoError::InvoiceOutdated),
    ] {
        let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
        escenario.reserva = reserva;
        let (e, deps) = escenario.activar();
        let error = emitir(
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.factura.id,
            "clave-1".to_owned(),
        )
        .await
        .expect_err("reserva rechazada");
        assert_eq!(codigo(error), esperado);
        assert_eq!(e.llamadas().last(), Some(&"reservar"));
    }
}

#[tokio::test]
async fn emitir_no_envia_si_la_reserva_ya_estaba_solicitada() {
    let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
    escenario.reserva = Reserva::YaSolicitada;
    let (e, deps) = escenario.activar();

    let registro = emitir(
        &deps,
        e.empresa_id,
        e.usuario_id,
        e.factura.id,
        "clave-1".to_owned(),
    )
    .await
    .expect("ya solicitada");

    assert_eq!(registro.estado, EstadoFactura::Submitting);
    assert_eq!(e.llamadas().last(), Some(&"reservar"));
}

#[tokio::test]
async fn emitir_en_produccion_exige_titular_antes_de_reservar() {
    let casos: [(RespuestaTitular, CodigoError); 3] = [
        (
            || Err(ErrorProveedor::TokenInvalido),
            CodigoError::TokenInvalid,
        ),
        (|| Ok("800999888".to_owned()), CodigoError::TokenNitMismatch),
        (
            || Err(ErrorProveedor::NoDisponible),
            CodigoError::ProviderVerificationUnavailable,
        ),
    ];
    for (titular, esperado) in casos {
        let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
        escenario.config.ambiente = Ambiente::Produccion;
        escenario.proveedor_mut().titular = titular;
        let (e, deps) = escenario.activar();
        let error = emitir(
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.factura.id,
            "clave-1".to_owned(),
        )
        .await
        .expect_err("titular rechazado");
        assert_eq!(codigo(error), esperado);
        assert_eq!(e.llamadas().last(), Some(&"titular"));
    }
}

#[tokio::test]
async fn emitir_en_produccion_reserva_cuando_el_titular_coincide() {
    let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
    escenario.config.ambiente = Ambiente::Produccion;
    let (e, deps) = escenario.activar();
    let clave = "clave-1".to_owned();
    let registro = emitir(&deps, e.empresa_id, e.usuario_id, e.factura.id, clave)
        .await
        .expect("titular correcto");
    assert_eq!(registro.estado, EstadoFactura::Authorized);
    let llamadas = e.llamadas();
    let posicion = |llamada| llamadas.iter().position(|hecha| *hecha == llamada);
    assert!(posicion("titular").expect("titular") < posicion("reservar").expect("reserva"));
}

#[tokio::test]
async fn emitir_termina_y_registra_aunque_se_cancele_a_quien_espera() {
    let pausa = Arc::new(Pausa {
        emision_iniciada: Notify::new(),
        continuar: Notify::new(),
    });
    let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
    escenario.proveedor_mut().pausa = Some(pausa.clone());
    let (e, deps) = escenario.activar();
    let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.factura.id);

    let solicitud =
        tokio::spawn(
            async move { emitir(&deps, empresa, usuario, id, "clave-1".to_owned()).await },
        );
    pausa.emision_iniciada.notified().await;
    solicitud.abort();
    assert!(solicitud.await.expect_err("cancelada").is_cancelled());
    pausa.continuar.notify_one();

    tokio::time::timeout(Duration::from_secs(5), e.resultado_registrado.notified())
        .await
        .expect("resultado registrado tras cancelar");
    assert_eq!(e.actualizacion().estado, EstadoFactura::Authorized);
}

#[tokio::test]
async fn emitir_deja_evento_si_la_factura_ya_no_admite_el_resultado() {
    let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
    escenario.admite_resultado = false;
    let (e, deps) = escenario.activar();

    let error = emitir(
        &deps,
        e.empresa_id,
        e.usuario_id,
        e.factura.id,
        "clave-1".to_owned(),
    )
    .await
    .expect_err("estado cambiado");

    assert_eq!(codigo(error), CodigoError::InvoiceStateChanged);
    assert_eq!(
        e.detalles_de_eventos(),
        ["factura autorizada; cufe=CLAVE-DIAN-1; numero=DOC-1"]
    );
}

#[tokio::test]
async fn conciliar_aplica_la_autorizacion_con_la_clave_del_intento() {
    let mut escenario = pendiente(RolEmpresa::Facturador);
    escenario.factura.referencia_proveedor = Some("ENVIO-PREVIO".to_owned());
    escenario.proveedor_mut().remoto = Some(EstadoRemoto::Autorizada(autorizacion()));
    let (e, deps) = escenario.activar();

    let registro = conciliar(&deps, e.empresa_id, e.usuario_id, e.factura.id)
        .await
        .expect("conciliada");

    assert_eq!(registro.estado, EstadoFactura::Authorized);
    assert_eq!(registro.cufe.as_deref(), Some("CLAVE-DIAN-1"));
    assert_eq!(e.actualizacion().clave_intento.as_deref(), Some("clave-1"));
    let referencia = e.proveedor.referencia_consultada.lock().expect("lock");
    let referencia = referencia.as_ref().expect("referencia");
    assert_eq!(referencia.factura_id, e.factura.id);
    assert_eq!(
        referencia.referencia_proveedor.as_deref(),
        Some("ENVIO-PREVIO")
    );
}

#[tokio::test]
async fn conciliar_libera_solo_cuando_se_cumple_la_espera() {
    for (antiguedad, estado, modo) in [
        (
            ESPERA_LIBERACION - Duration::from_secs(1),
            EstadoFactura::Unknown,
            ModoResultado::Aplicar,
        ),
        (
            ESPERA_LIBERACION,
            EstadoFactura::Draft,
            ModoResultado::Liberar,
        ),
    ] {
        let mut escenario = pendiente(RolEmpresa::Facturador);
        escenario.antiguedad = antiguedad;
        let (e, deps) = escenario.activar();
        let registro = conciliar(&deps, e.empresa_id, e.usuario_id, e.factura.id)
            .await
            .expect("conciliada");
        assert_eq!(registro.estado, estado);
        assert_eq!(e.actualizacion().modo, modo);
    }
}

#[tokio::test]
async fn conciliar_en_produccion_no_libera_si_el_titular_no_es_confiable() {
    let mut escenario = pendiente(RolEmpresa::Facturador);
    escenario.config.ambiente = Ambiente::Produccion;
    escenario.proveedor_mut().titular = || Ok("800999888".to_owned());
    let (e, deps) = escenario.activar();

    let resultado = conciliar(&deps, e.empresa_id, e.usuario_id, e.factura.id).await;

    assert_eq!(resultado, Err(ErrorApp::Proveedor));
    assert_eq!(e.actualizacion().estado, EstadoFactura::Unknown);
}

#[tokio::test]
async fn conciliar_un_borrador_se_rechaza_sin_consultar() {
    let (e, deps) = Escenario::nuevo(RolEmpresa::Facturador).activar();
    let error = conciliar(&deps, e.empresa_id, e.usuario_id, e.factura.id)
        .await
        .expect_err("borrador");
    assert_eq!(codigo(error), CodigoError::InvalidState);
    assert_eq!(e.llamadas(), ["rol", "obtener_factura"]);
}

#[tokio::test]
async fn liberar_exige_admin_antes_de_validar_motivo_o_cargar() {
    let (e, deps) = pendiente(RolEmpresa::Facturador).activar();
    let resultado = liberar(&deps, e.empresa_id, e.usuario_id, e.factura.id, "corto").await;
    assert_eq!(resultado, Err(ErrorApp::Prohibido));
    assert_eq!(e.llamadas(), ["rol"]);

    let (e, deps) = pendiente(RolEmpresa::Admin).activar();
    let resultado = liberar(&deps, e.empresa_id, e.usuario_id, e.factura.id, "corto").await;
    assert!(matches!(resultado, Err(ErrorApp::Validacion(_))));
    assert_eq!(e.llamadas(), ["rol"]);
}

#[tokio::test]
async fn liberar_respeta_la_espera_y_bloquea_el_contenido() {
    let mut reciente = pendiente(RolEmpresa::Admin);
    reciente.antiguedad = ESPERA_LIBERACION - Duration::from_secs(1);
    let (e, deps) = reciente.activar();
    let error = liberar(&deps, e.empresa_id, e.usuario_id, e.factura.id, MOTIVO)
        .await
        .expect_err("reciente");
    assert_eq!(codigo(error), CodigoError::EmissionInProgress);
    assert!(!e.llamadas().contains(&"consultar"));

    let mut sin_respuesta = pendiente(RolEmpresa::Admin);
    sin_respuesta.proveedor_mut().remoto = None;
    for escenario in [pendiente(RolEmpresa::Admin), sin_respuesta] {
        let (e, deps) = escenario.activar();
        let registro = liberar(&deps, e.empresa_id, e.usuario_id, e.factura.id, MOTIVO)
            .await
            .expect("liberada");
        assert!(registro.esta_liberada());
        assert_eq!(e.llamadas().last(), Some(&"liberar"));
    }
}

#[tokio::test]
async fn liberar_aplica_la_autorizacion_si_el_proveedor_ya_resolvio() {
    let mut escenario = pendiente(RolEmpresa::Admin);
    escenario.proveedor_mut().remoto = Some(EstadoRemoto::Autorizada(autorizacion()));
    let (e, deps) = escenario.activar();
    let registro = liberar(&deps, e.empresa_id, e.usuario_id, e.factura.id, MOTIVO)
        .await
        .expect("autorizada");
    assert_eq!(registro.estado, EstadoFactura::Authorized);
    assert!(!e.llamadas().contains(&"liberar"));
}
