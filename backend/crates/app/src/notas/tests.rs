use std::sync::Arc;
use std::time::Duration;

use coral_domain::facturas::EstadoFactura;
use coral_domain::{Ambiente, RolEmpresa};
use coral_infra::facturacion::EstadoRemoto;
use coral_infra::facturas::notas::{ResultadoCrearNota, ResultadoEdicionNota, TipoNota};
use coral_infra::facturas::ActualizacionEmision;
use rust_decimal::Decimal;
use tokio::sync::Notify;

use crate::dependencias::ESPERA_LIBERACION;
use crate::errores::{CodigoError, ErrorApp};
use crate::pruebas::{
    autorizacion, borrador, borrador_invalido, Edicion, Escenario, Pausa, Reserva, MOTIVO, NOTAS,
};
use crate::titular::FalloTitular;

use super::borradores::{mapear_creacion, mapear_edicion};
use super::conciliacion::detalle_evento_pendiente_nota;
use super::config::ConfigNota;
use super::{actualizar, conciliar, crear, emitir, liberar, listar, obtener, SolicitudNota};

fn emitible() -> Escenario {
    let mut escenario = Escenario::nuevo(RolEmpresa::Facturador);
    escenario.factura.estado = EstadoFactura::Authorized;
    escenario.factura.numero = Some("SETT100".to_owned());
    escenario.factura.cufe = Some("CUFE-FACTURA".to_owned());
    escenario
}

fn pendiente(rol: RolEmpresa) -> Escenario {
    let mut escenario = Escenario::nuevo(rol);
    escenario.nota.estado = EstadoFactura::Unknown;
    escenario.nota.clave_idempotencia = Some("clave-1".to_owned());
    escenario
}

fn solicitud() -> SolicitudNota {
    SolicitudNota {
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Ajuste parcial".to_owned()),
        borrador: borrador(),
    }
}

fn codigo(error: ErrorApp) -> CodigoError {
    match error {
        ErrorApp::ConCodigo(codigo, _) => codigo,
        otro => panic!("error inesperado: {otro:?}"),
    }
}

#[test]
fn config_nota_distingue_operaciones_codigos_y_mensajes_entre_credito_y_debito() {
    let nc = ConfigNota::para(TipoNota::Credito);
    let nd = ConfigNota::para(TipoNota::Debito);

    assert_eq!(nc.operacion_conciliar, "conciliar_nota_credito");
    assert_eq!(nd.operacion_conciliar, "conciliar_nota_debito");
    assert_eq!(nc.codigo_no_emitible, CodigoError::CreditNoteNotIssuable);
    assert_eq!(nd.codigo_no_emitible, CodigoError::DebitNoteNotIssuable);
    assert_eq!(nc.codigo_desactualizada, CodigoError::CreditNoteOutdated);
    assert_eq!(nd.codigo_desactualizada, CodigoError::DebitNoteOutdated);
    assert_eq!(
        nc.codigo_estado_cambiado,
        CodigoError::CreditNoteStateChanged
    );
    assert_eq!(
        nd.codigo_estado_cambiado,
        CodigoError::DebitNoteStateChanged
    );
    for (config, nombre) in [(nc, "nota crédito"), (nd, "nota débito")] {
        assert!(config.detalle_total_no_positivo.contains(nombre));
        assert!(config.detalle_contenido_bloqueado.contains(nombre));
        assert!(config.detalle_nota_desactualizada.contains(nombre));
        assert!(config.detalle_estado_cambiado.contains(nombre));
        assert!(config.mensaje_no_registrada.contains(nombre));
    }
}

#[test]
fn detalle_evento_pendiente_nota_usa_clave_dian_como_cude_y_no_filtra_envio_uuid() {
    let mut actualizacion = ActualizacionEmision::nueva(
        EstadoFactura::Authorized,
        "emision_autorizada",
        "autorizada fuera de ventana",
    );
    actualizacion.clave_documento_dian = Some("cude-real-987654".to_owned());
    actualizacion.envio_proveedor_uuid = Some("uuid-envio-interno-secreto".to_owned());
    actualizacion.numero = Some("NC-42".to_owned());
    assert_eq!(
        detalle_evento_pendiente_nota(&actualizacion),
        "autorizada fuera de ventana; cude=cude-real-987654; numero=NC-42"
    );

    let mut solo_envio = ActualizacionEmision::nueva(
        EstadoFactura::Unknown,
        "emision_desconocida",
        "sin clave dian",
    );
    solo_envio.envio_proveedor_uuid = Some("uuid-envio-solo".to_owned());
    assert_eq!(detalle_evento_pendiente_nota(&solo_envio), "sin clave dian");
}

#[test]
fn mapear_creacion_y_edicion_diferencian_credito_y_debito() {
    let monto = Decimal::from(100_000);
    for tipo in NOTAS {
        let config = ConfigNota::para(tipo);
        let excesos = [
            mapear_creacion(
                tipo,
                ResultadoCrearNota::ExcedeSaldoDisponible {
                    total_factura: monto,
                    total_acreditado: monto,
                    saldo_disponible: monto,
                },
            ),
            mapear_edicion(
                tipo,
                ResultadoEdicionNota::ExcedeSaldoDisponible {
                    total_factura: monto,
                    total_acreditado: monto,
                    saldo_disponible: monto,
                },
            ),
        ];
        for exceso in excesos {
            let error = exceso.expect_err("excede saldo");
            match tipo {
                TipoNota::Credito => {
                    assert_eq!(codigo(error), CodigoError::CreditNoteExceedsBalance);
                }
                TipoNota::Debito => assert_eq!(error, ErrorApp::Interno),
            }
        }
        assert_eq!(
            mapear_creacion(tipo, ResultadoCrearNota::FacturaNoAutorizada),
            Err(ErrorApp::ConCodigo(
                CodigoError::InvoiceNotAuthorized,
                config.detalle_factura_no_autorizada_edicion
            ))
        );
        match mapear_creacion(tipo, ResultadoCrearNota::TotalNoPositivo) {
            Err(ErrorApp::Validacion(errores)) => {
                assert_eq!(errores[0].msg, config.detalle_total_no_positivo);
            }
            otro => panic!("resultado inesperado: {otro:?}"),
        }
        assert_eq!(
            mapear_edicion(tipo, ResultadoEdicionNota::ContenidoBloqueado),
            Err(ErrorApp::ConCodigo(
                CodigoError::ContentLocked,
                config.detalle_contenido_bloqueado
            ))
        );
        assert_eq!(
            mapear_edicion(tipo, ResultadoEdicionNota::NoEditable),
            Err(ErrorApp::ConflictoEditable)
        );
    }
}

#[tokio::test]
async fn sin_membresia_ningun_caso_de_uso_toca_la_nota() {
    for tipo in NOTAS {
        let mut escenario = Escenario::nuevo(RolEmpresa::Admin);
        escenario.rol = None;
        let (e, deps) = escenario.activar();
        let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.nota.id);
        let clave = "clave-1".to_owned();

        let resultados = [
            crear(tipo, &deps, empresa, usuario, e.factura.id, solicitud())
                .await
                .err(),
            obtener(tipo, &deps, empresa, usuario, id).await.err(),
            actualizar(tipo, &deps, empresa, usuario, id, solicitud())
                .await
                .err(),
            listar(tipo, &deps, empresa, usuario, e.factura.id)
                .await
                .err(),
            emitir(tipo, &deps, empresa, usuario, id, clave).await.err(),
            conciliar(tipo, &deps, empresa, usuario, id).await.err(),
            liberar(tipo, &deps, empresa, usuario, id, MOTIVO)
                .await
                .err(),
        ];

        for resultado in &resultados {
            assert_eq!(resultado, &Some(ErrorApp::NoEncontrado));
        }
        assert_eq!(e.llamadas(), vec!["rol"; resultados.len()]);
    }
}

#[tokio::test]
async fn borradores_de_nota_se_crean_editan_y_consultan() {
    for tipo in NOTAS {
        let (e, deps) = Escenario::nuevo(RolEmpresa::Facturador).activar();
        let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.nota.id);

        let creada = crear(tipo, &deps, empresa, usuario, e.factura.id, solicitud()).await;
        let editada = actualizar(tipo, &deps, empresa, usuario, id, solicitud()).await;
        let obtenida = obtener(tipo, &deps, empresa, usuario, id).await;
        let resumen = listar(tipo, &deps, empresa, usuario, e.factura.id)
            .await
            .expect("resumen");

        for nota in [creada, editada, obtenida] {
            assert_eq!(nota.expect("nota"), e.nota);
        }
        assert_eq!(resumen.items, vec![e.nota.clone()]);
        let saldo = match tipo {
            TipoNota::Credito => Some(Decimal::from(381_000)),
            TipoNota::Debito => None,
        };
        assert_eq!(resumen.available_balance, saldo);
    }
}

#[tokio::test]
async fn nota_invalida_acumula_errores_sin_llegar_al_repositorio() {
    for tipo in NOTAS {
        let (e, deps) = Escenario::nuevo(RolEmpresa::Facturador).activar();
        let invalida = SolicitudNota {
            motivo_correccion_id: String::new(),
            observaciones: None,
            borrador: borrador_invalido(),
        };
        let error = crear(
            tipo,
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.factura.id,
            invalida,
        )
        .await
        .expect_err("invalida");
        match error {
            ErrorApp::Validacion(errores) => assert!(errores.len() >= 2),
            otro => panic!("error inesperado: {otro:?}"),
        }
        assert_eq!(e.llamadas(), ["rol"]);
    }
}

#[tokio::test]
async fn nota_credito_que_excede_el_saldo_se_rechaza_al_crear_editar_y_emitir() {
    let mut escenario = emitible();
    escenario.edicion = Edicion::ExcedeSaldo;
    escenario.reserva = Reserva::ExcedeSaldo;
    let (e, deps) = escenario.activar();
    let (tipo, empresa, usuario, id) = (TipoNota::Credito, e.empresa_id, e.usuario_id, e.nota.id);

    let resultados = [
        crear(tipo, &deps, empresa, usuario, e.factura.id, solicitud()).await,
        actualizar(tipo, &deps, empresa, usuario, id, solicitud()).await,
        emitir(tipo, &deps, empresa, usuario, id, "clave-1".to_owned()).await,
    ];

    for resultado in resultados {
        let error = resultado.expect_err("excede saldo");
        assert_eq!(codigo(error), CodigoError::CreditNoteExceedsBalance);
    }
    assert!(!e.llamadas().contains(&"emitir"));
}

#[tokio::test]
async fn emitir_nota_reserva_antes_de_enviar_y_registra_despues() {
    for tipo in NOTAS {
        let (e, deps) = emitible().activar();
        let registro = emitir(
            tipo,
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.nota.id,
            "clave-1".to_owned(),
        )
        .await
        .expect("emitida");

        assert_eq!(registro.estado, EstadoFactura::Authorized);
        assert_eq!(
            registro.referencia_proveedor.as_deref(),
            Some("CLAVE-DIAN-1")
        );
        assert_eq!(registro.envio_proveedor_uuid.as_deref(), Some("ENVIO-1"));
        assert_eq!(e.actualizacion().clave_intento.as_deref(), Some("clave-1"));
        assert_eq!(
            e.llamadas(),
            [
                "rol",
                "obtener_nota",
                "clave_usada",
                "obtener_factura",
                "configuracion",
                "proveedor",
                "preparar",
                "reservar",
                "emitir",
                "registrar",
            ]
        );
    }
}

#[tokio::test]
async fn emitir_nota_exige_factura_autorizada_y_referencia_completa() {
    for tipo in NOTAS {
        let mut sin_autorizar = emitible();
        sin_autorizar.factura.estado = EstadoFactura::Unknown;
        let mut sin_cufe = emitible();
        sin_cufe.factura.cufe = None;
        for (escenario, esperado) in [
            (sin_autorizar, CodigoError::InvoiceNotAuthorized),
            (sin_cufe, CodigoError::InvoiceReferenceIncomplete),
        ] {
            let (e, deps) = escenario.activar();
            let error = emitir(
                tipo,
                &deps,
                e.empresa_id,
                e.usuario_id,
                e.nota.id,
                "clave-1".to_owned(),
            )
            .await
            .expect_err("factura no apta");
            assert_eq!(codigo(error), esperado);
            assert_eq!(e.llamadas().last(), Some(&"obtener_factura"));
        }
    }
}

#[tokio::test]
async fn emitir_nota_con_clave_ya_usada_no_reenvia() {
    for tipo in NOTAS {
        let mut escenario = emitible();
        escenario.clave_usada = true;
        let (e, deps) = escenario.activar();
        let registro = emitir(
            tipo,
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.nota.id,
            "clave-1".to_owned(),
        )
        .await
        .expect("repeticion");
        assert_eq!(registro, e.nota);
        assert_eq!(e.llamadas(), ["rol", "obtener_nota", "clave_usada"]);
    }
}

#[tokio::test]
async fn emitir_nota_no_envia_si_la_reserva_no_se_concede() {
    for tipo in NOTAS {
        for (reserva, esperado) in [
            (Reserva::ClaveDistinta, CodigoError::InvalidState),
            (
                Reserva::ClaveEnOtroDocumento,
                CodigoError::IdempotencyKeyReused,
            ),
            (
                Reserva::Desactualizada,
                ConfigNota::para(tipo).codigo_desactualizada,
            ),
        ] {
            let mut escenario = emitible();
            escenario.reserva = reserva;
            let (e, deps) = escenario.activar();
            let error = emitir(
                tipo,
                &deps,
                e.empresa_id,
                e.usuario_id,
                e.nota.id,
                "clave-1".to_owned(),
            )
            .await
            .expect_err("reserva rechazada");
            assert_eq!(codigo(error), esperado);
            assert_eq!(e.llamadas().last(), Some(&"reservar"));
        }
    }
}

#[tokio::test]
async fn emitir_nota_en_produccion_sin_resolucion_dedicada_no_consulta_proveedor() {
    for (tipo, esperado) in [
        (TipoNota::Credito, CodigoError::CreditNoteResolutionMissing),
        (TipoNota::Debito, CodigoError::DebitNoteResolutionMissing),
    ] {
        let mut escenario = emitible();
        escenario.config.ambiente = Ambiente::Produccion;
        let (e, deps) = escenario.activar();
        let error = emitir(
            tipo,
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.nota.id,
            "clave-1".to_owned(),
        )
        .await
        .expect_err("sin resolucion");
        assert_eq!(codigo(error), esperado);
        assert_eq!(e.llamadas().last(), Some(&"configuracion"));
    }
}

#[tokio::test]
async fn emitir_nota_en_produccion_exige_titular_antes_de_reservar() {
    for tipo in NOTAS {
        let mut escenario = emitible();
        escenario.config.ambiente = Ambiente::Produccion;
        escenario.config.resolucion_nota_credito = escenario.config.resolucion.clone();
        escenario.config.resolucion_nota_debito = escenario.config.resolucion.clone();
        escenario.titular = Err(FalloTitular::NitDistinto);
        let (e, deps) = escenario.activar();
        let error = emitir(
            tipo,
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.nota.id,
            "clave-1".to_owned(),
        )
        .await
        .expect_err("titular rechazado");
        assert_eq!(codigo(error), CodigoError::TokenNitMismatch);
        assert_eq!(e.llamadas().last(), Some(&"titular"));
    }
}

#[tokio::test]
async fn emitir_nota_termina_y_registra_aunque_se_cancele_a_quien_espera() {
    for tipo in NOTAS {
        let pausa = Arc::new(Pausa {
            emision_iniciada: Notify::new(),
            continuar: Notify::new(),
        });
        let mut escenario = emitible();
        escenario.proveedor_mut().pausa = Some(pausa.clone());
        let (e, deps) = escenario.activar();
        let (empresa, usuario, id) = (e.empresa_id, e.usuario_id, e.nota.id);

        let solicitud = tokio::spawn(async move {
            emitir(tipo, &deps, empresa, usuario, id, "clave-1".to_owned()).await
        });
        pausa.emision_iniciada.notified().await;
        solicitud.abort();
        assert!(solicitud.await.expect_err("cancelada").is_cancelled());
        pausa.continuar.notify_one();

        tokio::time::timeout(Duration::from_secs(5), e.resultado_registrado.notified())
            .await
            .expect("resultado registrado tras cancelar");
        assert_eq!(e.actualizacion().estado, EstadoFactura::Authorized);
    }
}

#[tokio::test]
async fn emitir_nota_deja_evento_si_ya_no_admite_el_resultado() {
    for tipo in NOTAS {
        let mut escenario = emitible();
        escenario.admite_resultado = false;
        let (e, deps) = escenario.activar();
        let error = emitir(
            tipo,
            &deps,
            e.empresa_id,
            e.usuario_id,
            e.nota.id,
            "clave-1".to_owned(),
        )
        .await
        .expect_err("estado cambiado");
        assert_eq!(codigo(error), ConfigNota::para(tipo).codigo_estado_cambiado);
        assert_eq!(
            e.detalles_de_eventos(),
            ["factura autorizada; cude=CLAVE-DIAN-1; numero=DOC-1"]
        );
    }
}

#[tokio::test]
async fn conciliar_nota_consulta_con_cude_y_envio_sin_cruzarlos() {
    for tipo in NOTAS {
        let mut escenario = pendiente(RolEmpresa::Facturador);
        escenario.nota.referencia_proveedor = Some("CUDE-PREVIO".to_owned());
        escenario.nota.envio_proveedor_uuid = Some("ENVIO-PREVIO".to_owned());
        escenario.proveedor_mut().remoto = Some(EstadoRemoto::Autorizada(autorizacion()));
        let (e, deps) = escenario.activar();

        let registro = conciliar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id)
            .await
            .expect("conciliada");

        assert_eq!(registro.estado, EstadoFactura::Authorized);
        assert_eq!(e.actualizacion().clave_intento.as_deref(), Some("clave-1"));
        let referencia = e.proveedor.referencia_consultada.lock().expect("lock");
        let referencia = referencia.as_ref().expect("referencia");
        assert_eq!(referencia.cufe.as_deref(), Some("CUDE-PREVIO"));
        assert_eq!(
            referencia.referencia_proveedor.as_deref(),
            Some("ENVIO-PREVIO")
        );
    }
}

#[tokio::test]
async fn conciliar_nota_sin_respuesta_queda_por_confirmar() {
    for tipo in NOTAS {
        let mut escenario = pendiente(RolEmpresa::Facturador);
        escenario.proveedor_mut().remoto = None;
        let (e, deps) = escenario.activar();
        let resultado = conciliar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id).await;
        assert_eq!(resultado, Err(ErrorApp::Proveedor));
        assert_eq!(e.actualizacion().estado, EstadoFactura::Unknown);
        assert_eq!(
            e.actualizacion().mensaje_proveedor.as_deref(),
            Some(ConfigNota::para(tipo).mensaje_sin_consulta)
        );
    }
}

#[tokio::test]
async fn liberar_nota_exige_admin_y_espera_cumplida() {
    for tipo in NOTAS {
        let (e, deps) = pendiente(RolEmpresa::Facturador).activar();
        let resultado = liberar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id, "corto").await;
        assert_eq!(resultado, Err(ErrorApp::Prohibido));
        assert_eq!(e.llamadas(), ["rol"]);

        let mut reciente = pendiente(RolEmpresa::Admin);
        reciente.antiguedad = ESPERA_LIBERACION - Duration::from_secs(1);
        let (e, deps) = reciente.activar();
        let error = liberar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id, MOTIVO)
            .await
            .expect_err("reciente");
        assert_eq!(codigo(error), CodigoError::EmissionInProgress);

        let (e, deps) = pendiente(RolEmpresa::Admin).activar();
        let registro = liberar(tipo, &deps, e.empresa_id, e.usuario_id, e.nota.id, MOTIVO)
            .await
            .expect("liberada");
        assert!(registro.esta_liberada());
        assert_eq!(e.llamadas().last(), Some(&"liberar"));
    }
}
