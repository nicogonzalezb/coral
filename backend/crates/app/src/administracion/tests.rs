use coral_domain::administracion::AmbientePublico;
use coral_domain::{Ambiente, RolEmpresa};
use coral_infra::administracion::{ErrorAdministracion, ResultadoAprovisionamiento};
use coral_infra::facturacion::{ErrorCasaSoftware, ErrorProveedor, SolicitudSubcuenta};
use uuid::Uuid;

use super::pruebas::{
    cambios_empresa, estado_token, nueva_empresa, nuevo_token, subcuenta, Busqueda, CandidatoVisto,
    EscenarioAdmin, Registro, RespuestaCatalogo, CORREO, REGIMEN, SECRETO,
};
use super::{
    actualizar_empresa, consultar_regimenes_contables, crear_empresa, guardar_token,
    puede_crear_empresa, reintentar_conexion, ErrorCasoAdministracion,
};
use crate::pruebas::{RespuestaTitular, NIT};
use crate::pruebas_logs::{Captura, FILTRO_OPERATIVO};
use crate::titular::FalloTitular;

const CONFLICTO_NIT: ResultadoAprovisionamiento =
    ResultadoAprovisionamiento::RequiereRevision("matias_subcuenta_conflicto_nit");
const SUBCUENTA_INACTIVA: ResultadoAprovisionamiento =
    ResultadoAprovisionamiento::RequiereRevision("matias_subcuenta_inactiva");
const APROVISIONAMIENTO: &str = "coral_api::administracion::aprovisionamiento";
const CORREO_AJENO: &str = "otra@ejemplo.test";

async fn aprovisionar(escenario: EscenarioAdmin) -> std::sync::Arc<EscenarioAdmin> {
    let (e, deps) = escenario.activar();
    let estado = reintentar_conexion(&deps, e.empresa_id, e.actor.clone())
        .await
        .expect("aprovisionamiento");
    assert_eq!(estado, estado_token());
    e
}

fn con_alta_previa(busquedas: impl IntoIterator<Item = Busqueda>) -> EscenarioAdmin {
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.alta_propia_previa = true;
    escenario.con_busquedas(busquedas)
}

#[tokio::test]
async fn aprovisionar_crea_la_subcuenta_con_los_datos_de_la_empresa() {
    let e = aprovisionar(EscenarioAdmin::nuevo()).await;

    assert_eq!(
        e.registro(),
        Registro {
            resultado: ResultadoAprovisionamiento::Conectado(e.creacion.expect("creada")),
            conservar_alta_propia: true,
        }
    );
    assert_eq!(
        *e.solicitudes.lock().expect("solicitudes"),
        [SolicitudSubcuenta {
            nit: NIT.to_owned(),
            razon_social: "Empresa Demo SAS".to_owned(),
            correo: CORREO.to_owned(),
        }]
    );
    assert_eq!(
        e.llamadas(),
        [
            "estado_token",
            "iniciar",
            "buscar",
            "alta_propia",
            "crear_subcuenta",
            "registrar"
        ]
    );
}

#[tokio::test]
async fn aprovisionar_sin_llamada_pendiente_no_consulta_al_proveedor() {
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.requiere_llamada = false;
    let e = aprovisionar(escenario).await;
    assert_eq!(e.llamadas(), ["estado_token", "iniciar"]);
}

#[tokio::test]
async fn una_subcuenta_del_mismo_nit_sin_alta_propia_no_se_adopta() {
    for activa in [true, false] {
        let escenario =
            EscenarioAdmin::nuevo().con_busquedas([Ok(vec![subcuenta(CORREO, activa)])]);
        let e = aprovisionar(escenario).await;
        assert_eq!(
            e.registro(),
            Registro {
                resultado: CONFLICTO_NIT,
                conservar_alta_propia: false,
            }
        );
        assert!(!e.llamadas().contains(&"crear_subcuenta"));
    }
}

#[tokio::test]
async fn con_alta_propia_solo_se_adopta_la_subcuenta_unica_activa_y_del_mismo_correo() {
    let propia = subcuenta(&CORREO.to_uppercase(), true);
    let casos = [
        (
            vec![propia.clone()],
            ResultadoAprovisionamiento::Conectado(propia.uuid),
        ),
        (vec![subcuenta(CORREO_AJENO, true)], CONFLICTO_NIT),
        (vec![subcuenta(CORREO, false)], SUBCUENTA_INACTIVA),
        (vec![propia, subcuenta(CORREO, true)], CONFLICTO_NIT),
    ];
    for (subcuentas, resultado) in casos {
        let e = aprovisionar(con_alta_previa([Ok(subcuentas)])).await;
        assert_eq!(
            e.registro(),
            Registro {
                resultado,
                conservar_alta_propia: true,
            }
        );
        assert!(!e.llamadas().contains(&"crear_subcuenta"));
    }
}

#[tokio::test]
async fn un_fallo_al_buscar_no_crea_ni_olvida_el_alta_previa() {
    for alta_propia_previa in [true, false] {
        let mut escenario =
            EscenarioAdmin::nuevo().con_busquedas([Err(ErrorCasaSoftware::NoDisponible)]);
        escenario.alta_propia_previa = alta_propia_previa;
        let e = aprovisionar(escenario).await;
        assert_eq!(
            e.registro(),
            Registro {
                resultado: ResultadoAprovisionamiento::Reintentable(
                    "matias_proveedor_no_disponible"
                ),
                conservar_alta_propia: alta_propia_previa,
            }
        );
        assert!(!e.llamadas().contains(&"crear_subcuenta"));
    }
}

#[tokio::test]
async fn un_alta_que_dejo_de_ser_vigente_no_llama_al_proveedor() {
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.alta_vigente = false;
    let e = aprovisionar(escenario).await;
    assert_eq!(
        e.llamadas(),
        [
            "estado_token",
            "iniciar",
            "buscar",
            "alta_propia",
            "estado_token"
        ]
    );
}

#[tokio::test]
async fn un_duplicado_sin_alta_propia_es_conflicto_y_no_se_reconcilia() {
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.creacion = Err(ErrorCasaSoftware::Duplicado);
    let e = aprovisionar(escenario).await;
    assert_eq!(
        e.registro(),
        Registro {
            resultado: CONFLICTO_NIT,
            conservar_alta_propia: false,
        }
    );
    assert_eq!(cuantas(&e, "buscar"), 1);
}

#[tokio::test]
async fn un_duplicado_con_alta_propia_se_reconcilia() {
    let propia = subcuenta(CORREO, true);
    let casos = [
        (
            Ok(vec![propia.clone()]),
            ResultadoAprovisionamiento::Conectado(propia.uuid),
        ),
        (Ok(vec![subcuenta(CORREO_AJENO, true)]), CONFLICTO_NIT),
        (
            Ok(Vec::new()),
            ResultadoAprovisionamiento::Reintentable("matias_datos_duplicados"),
        ),
    ];
    for (reconciliacion, resultado) in casos {
        let mut escenario = con_alta_previa([Ok(Vec::new()), reconciliacion]);
        escenario.creacion = Err(ErrorCasaSoftware::Duplicado);
        let e = aprovisionar(escenario).await;
        assert_eq!(
            e.registro(),
            Registro {
                resultado,
                conservar_alta_propia: true,
            }
        );
    }
}

#[tokio::test]
async fn un_resultado_incierto_se_consulta_y_nunca_repite_el_alta() {
    for error in [
        ErrorCasaSoftware::Limite,
        ErrorCasaSoftware::NoDisponible,
        ErrorCasaSoftware::RespuestaInvalida,
    ] {
        let propia = subcuenta(CORREO, true);
        let casos = [
            (
                Ok(vec![propia.clone()]),
                ResultadoAprovisionamiento::Conectado(propia.uuid),
            ),
            (Ok(vec![subcuenta(CORREO_AJENO, true)]), CONFLICTO_NIT),
            (
                Ok(Vec::new()),
                ResultadoAprovisionamiento::Reintentable(error.codigo()),
            ),
            (
                Err(ErrorCasaSoftware::NoAutenticado),
                ResultadoAprovisionamiento::Reintentable(error.codigo()),
            ),
        ];
        for (reconciliacion, resultado) in casos {
            let mut escenario =
                EscenarioAdmin::nuevo().con_busquedas([Ok(Vec::new()), reconciliacion]);
            escenario.creacion = Err(error);
            let e = aprovisionar(escenario).await;
            assert_eq!(
                e.registro(),
                Registro {
                    resultado,
                    conservar_alta_propia: true,
                }
            );
            assert_eq!(cuantas(&e, "crear_subcuenta"), 1);
            assert_eq!(cuantas(&e, "buscar"), 2);
        }
    }
}

#[tokio::test]
async fn un_rechazo_definitivo_no_habilita_adoptar_despues() {
    for error in [
        ErrorCasaSoftware::NoConfigurada,
        ErrorCasaSoftware::NoAutenticado,
        ErrorCasaSoftware::NoAutorizado,
        ErrorCasaSoftware::EmpresaPrincipalNoEncontrada,
        ErrorCasaSoftware::DatosInvalidos,
    ] {
        let mut escenario = EscenarioAdmin::nuevo();
        escenario.creacion = Err(error);
        let e = aprovisionar(escenario).await;
        assert_eq!(
            e.registro(),
            Registro {
                resultado: ResultadoAprovisionamiento::Reintentable(error.codigo()),
                conservar_alta_propia: false,
            }
        );
        assert_eq!(cuantas(&e, "buscar"), 1);
    }
}

#[tokio::test]
async fn una_tarea_interrumpida_se_informa_sin_registrar_resultado() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.creacion_interrumpida = true;
    let (e, deps) = escenario.activar();

    let error = reintentar_conexion(&deps, e.empresa_id, e.actor.clone())
        .await
        .expect_err("interrumpida");

    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::TareaInterrumpida)
    ));
    assert!(e.registros.lock().expect("registros").is_empty());
    captura.exigir("ERROR", APROVISIONAMIENTO, "aprovisionar_matias");
}

#[tokio::test]
async fn reintentar_exige_acceso_a_la_empresa_antes_de_aprovisionar() {
    let mut facturador = EscenarioAdmin::nuevo();
    facturador.rol = Some(RolEmpresa::Facturador);
    let (e, mut deps) = facturador.activar();
    deps.casa_software = None;
    let error = reintentar_conexion(&deps, e.empresa_id, e.actor.clone())
        .await
        .expect_err("facturador");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::RolInsuficiente)
    ));

    let (e, deps) = EscenarioAdmin::nuevo().activar();
    let error = reintentar_conexion(&deps, Uuid::new_v4(), e.actor.clone())
        .await
        .expect_err("empresa ajena");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::NoEncontrado)
    ));
    assert_eq!(e.llamadas(), ["estado_token"]);
}

#[tokio::test]
async fn reintentar_sin_servicio_informa_que_no_esta_disponible() {
    let (e, mut deps) = EscenarioAdmin::nuevo().activar();
    deps.casa_software = None;
    let error = reintentar_conexion(&deps, e.empresa_id, e.actor.clone())
        .await
        .expect_err("sin servicio");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::CasaSoftwareNoDisponible)
    ));
}

#[tokio::test]
async fn en_sandbox_el_token_se_guarda_sin_consultar_al_titular() {
    let (e, deps) = EscenarioAdmin::nuevo().activar();
    let nuevo = nuevo_token(SECRETO, AmbientePublico::Sandbox);
    guardar_token(&deps, e.empresa_id, e.actor.usuario_id, nuevo)
        .await
        .expect("guardado");
    assert_eq!(
        e.llamadas(),
        ["estado_token", "configuracion", "guardar_token"]
    );
    assert_eq!(*e.titulares_guardados.lock().expect("titulares"), [None]);
}

#[tokio::test]
async fn en_produccion_el_token_se_guarda_con_el_titular_verificado() {
    for (modo_casa_software, client_uuid) in [(false, Some("cliente-1".to_owned())), (true, None)] {
        let mut escenario = EscenarioAdmin::en_produccion();
        escenario.config_mut().matias_client_uuid = Some("cliente-1".to_owned());
        escenario.config_mut().modo_casa_software = modo_casa_software;
        let (e, deps) = escenario.activar();
        let nuevo = nuevo_token(SECRETO, AmbientePublico::Production);
        guardar_token(&deps, e.empresa_id, e.actor.usuario_id, nuevo)
            .await
            .expect("guardado");
        assert_eq!(
            e.llamadas(),
            ["estado_token", "configuracion", "titular", "guardar_token"]
        );
        assert_eq!(
            *e.titulares_guardados.lock().expect("titulares"),
            [Some(NIT.to_owned())]
        );
        assert_eq!(
            *e.candidatos.lock().expect("candidatos"),
            [CandidatoVisto {
                empresa_id: e.empresa_id,
                ambiente: Ambiente::Produccion,
                client_uuid,
                token: SECRETO.as_bytes().to_vec(),
            }]
        );
    }
}

#[tokio::test]
async fn un_titular_no_confiable_impide_guardar_y_no_expone_el_token() {
    let casos: [(RespuestaTitular, FalloTitular); 3] = [
        (|| Ok("800999888".to_owned()), FalloTitular::NitDistinto),
        (
            || Err(ErrorProveedor::TokenInvalido),
            FalloTitular::TokenInvalido,
        ),
        (
            || Err(ErrorProveedor::NoDisponible),
            FalloTitular::SinVerificar,
        ),
    ];
    for (titular, esperado) in casos {
        let captura = Captura::iniciar("trace");
        let mut escenario = EscenarioAdmin::en_produccion();
        escenario.titular = titular;
        let (e, deps) = escenario.activar();
        let nuevo = nuevo_token(SECRETO, AmbientePublico::Production);
        let error = guardar_token(&deps, e.empresa_id, e.actor.usuario_id, nuevo)
            .await
            .expect_err("titular rechazado");

        assert!(!format!("{error} {error:?}").contains(SECRETO));
        assert!(
            matches!(error, ErrorCasoAdministracion::Titular(fallo) if fallo == esperado),
            "{error:?}"
        );
        assert!(!e.llamadas().contains(&"guardar_token"));
        captura.exigir("WARN", "coral_api::titular", "verificar_titular_token");
        assert!(!captura.texto().contains(SECRETO));
    }
}

#[tokio::test]
async fn guardar_un_token_valido_no_lo_expone_en_logs_ni_en_la_respuesta() {
    let captura = Captura::iniciar("trace");
    for (escenario, ambiente) in [
        (EscenarioAdmin::nuevo(), AmbientePublico::Sandbox),
        (EscenarioAdmin::en_produccion(), AmbientePublico::Production),
    ] {
        let (e, deps) = escenario.activar();
        let nuevo = nuevo_token(SECRETO, ambiente);
        let estado = guardar_token(&deps, e.empresa_id, e.actor.usuario_id, nuevo)
            .await
            .expect("guardado");
        let respuesta = serde_json::to_string(&estado).expect("json");
        assert!(!respuesta.contains(SECRETO));
    }
    captura.exigir(
        "INFO",
        "coral_api::administracion::token",
        "verificar_titular_token",
    );
    captura.exigir("INFO", "coral_api::titular", "verificar_titular_token");
    assert!(!captura.texto().contains(SECRETO));
}

#[tokio::test]
async fn guardar_token_valida_en_orden_formato_acceso_y_ambiente() {
    let (e, deps) = EscenarioAdmin::nuevo().activar();
    let invalido = format!("{SECRETO} con espacios");
    let error = guardar_token(
        &deps,
        Uuid::new_v4(),
        e.actor.usuario_id,
        nuevo_token(&invalido, AmbientePublico::Sandbox),
    )
    .await
    .expect_err("formato");
    assert!(matches!(error, ErrorCasoAdministracion::Validacion(_)));
    assert!(!format!("{error:?}").contains(SECRETO));
    assert!(e.llamadas().is_empty());

    let error = guardar_token(
        &deps,
        Uuid::new_v4(),
        e.actor.usuario_id,
        nuevo_token(SECRETO, AmbientePublico::Production),
    )
    .await
    .expect_err("empresa ajena");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::NoEncontrado)
    ));
    assert_eq!(e.llamadas(), ["estado_token"]);

    let error = guardar_token(
        &deps,
        e.empresa_id,
        e.actor.usuario_id,
        nuevo_token(SECRETO, AmbientePublico::Production),
    )
    .await
    .expect_err("ambiente");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::AmbienteTokenDistinto)
    ));
    assert!(e.candidatos.lock().expect("candidatos").is_empty());
}

#[tokio::test]
async fn solo_el_usuario_inicial_puede_crear_y_mientras_no_haya_empresa() {
    let (e, deps) = EscenarioAdmin::nuevo().activar();
    assert!(puede_crear_empresa(&deps, e.actor.usuario_id)
        .await
        .expect("inicial"));
    assert!(!puede_crear_empresa(&deps, Uuid::new_v4())
        .await
        .expect("otro"));

    let mut instalada = EscenarioAdmin::nuevo();
    instalada.empresa_instalada = true;
    let (e, deps) = instalada.activar();
    assert!(!puede_crear_empresa(&deps, e.actor.usuario_id)
        .await
        .expect("instalada"));
}

#[tokio::test]
async fn crear_empresa_valida_el_regimen_y_conecta_la_subcuenta() {
    let (e, deps) = EscenarioAdmin::nuevo().activar();
    let empresa = crear_empresa(&deps, &e.actor, nueva_empresa())
        .await
        .expect("creada");
    assert_eq!(empresa.id, e.empresa_id);
    assert_eq!(
        e.llamadas(),
        [
            "instalada",
            "catalogo",
            "crear_empresa",
            "iniciar",
            "buscar",
            "alta_propia",
            "crear_subcuenta",
            "registrar"
        ]
    );
}

#[tokio::test]
async fn crear_empresa_se_conserva_aunque_falle_la_conexion() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);
    let mut sin_disponibilidad = EscenarioAdmin::nuevo();
    sin_disponibilidad.casa_software_disponible = false;
    let (e, deps) = sin_disponibilidad.activar();
    crear_empresa(&deps, &e.actor, nueva_empresa())
        .await
        .expect("creada sin Casa de Software");
    assert!(!captura.texto().contains("ERROR"));

    let mut interrumpida = EscenarioAdmin::nuevo();
    interrumpida.creacion_interrumpida = true;
    let (e, deps) = interrumpida.activar();
    crear_empresa(&deps, &e.actor, nueva_empresa())
        .await
        .expect("creada con conexion pendiente");
    captura.exigir(
        "ERROR",
        "coral_api::administracion::empresas",
        "aprovisionar_matias",
    );
}

#[tokio::test]
async fn crear_empresa_rechaza_en_orden_usuario_datos_e_instalacion() {
    let mut instalada = EscenarioAdmin::nuevo();
    instalada.empresa_instalada = true;
    let (e, mut deps) = instalada.activar();
    let mut invalida = nueva_empresa();
    invalida.nit = "no-es-nit".to_owned();

    let error = crear_empresa(&deps, &e.actor, invalida.clone())
        .await
        .expect_err("datos");
    assert!(matches!(error, ErrorCasoAdministracion::Validacion(_)));
    assert!(e.llamadas().is_empty());

    let error = crear_empresa(&deps, &e.actor, nueva_empresa())
        .await
        .expect_err("instalada");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::EmpresaYaExiste)
    ));

    deps.bootstrap_admin_id = None;
    let error = crear_empresa(&deps, &e.actor, invalida)
        .await
        .expect_err("usuario");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::CreacionNoAutorizada
    ));
    assert_eq!(e.llamadas(), ["instalada"]);
}

#[tokio::test]
async fn actualizar_empresa_solo_consulta_el_catalogo_si_el_regimen_cambia() {
    for (regimen_sin_validar, esperadas) in [
        (false, vec!["actualizar_pendiente"]),
        (
            true,
            vec!["actualizar_pendiente", "catalogo", "actualizar_en_catalogo"],
        ),
    ] {
        let mut escenario = EscenarioAdmin::nuevo();
        escenario.regimen_sin_validar = regimen_sin_validar;
        let (e, deps) = escenario.activar();
        let cambios = cambios_empresa(AmbientePublico::Production);
        actualizar_empresa(&deps, e.empresa_id, e.actor.usuario_id, cambios)
            .await
            .expect("actualizada");
        assert_eq!(e.llamadas(), esperadas);
        let ambientes_esperados: &[Ambiente] = if regimen_sin_validar {
            &[Ambiente::Produccion]
        } else {
            &[]
        };
        assert_eq!(e.ambientes_de_catalogo(), ambientes_esperados);
    }
}

#[tokio::test]
async fn un_regimen_fuera_del_catalogo_no_se_guarda() {
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.regimen_sin_validar = true;
    escenario.catalogo = || Ok(Vec::new());
    let (e, deps) = escenario.activar();
    let cambios = cambios_empresa(AmbientePublico::Sandbox);
    let error = actualizar_empresa(&deps, e.empresa_id, e.actor.usuario_id, cambios)
        .await
        .expect_err("fuera de catalogo");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::RegimenSinValidar)
    ));
    assert_eq!(e.llamadas(), ["actualizar_pendiente", "catalogo"]);
}

#[tokio::test]
async fn el_catalogo_usa_el_ambiente_del_administrador_o_el_de_instalacion() {
    let (e, deps) = EscenarioAdmin::en_produccion().activar();
    let regimenes = consultar_regimenes_contables(&deps, e.actor.usuario_id, None)
        .await
        .expect("administrador");
    assert_eq!(regimenes[0].code, REGIMEN);
    assert_eq!(e.ambientes_de_catalogo(), [Ambiente::Produccion]);

    let mut inicial = EscenarioAdmin::nuevo();
    inicial.rol = None;
    let (e, deps) = inicial.activar();
    consultar_regimenes_contables(&deps, e.actor.usuario_id, None)
        .await
        .expect("usuario inicial");
    assert_eq!(e.ambientes_de_catalogo(), [Ambiente::Habilitacion]);
}

#[tokio::test]
async fn el_catalogo_usa_el_ambiente_solicitado_antes_que_el_guardado() {
    let (e, deps) = EscenarioAdmin::nuevo().activar();
    for ambiente in [Ambiente::Produccion, Ambiente::Habilitacion] {
        consultar_regimenes_contables(&deps, e.actor.usuario_id, Some(ambiente))
            .await
            .expect("administrador");
    }
    assert_eq!(
        e.ambientes_de_catalogo(),
        [Ambiente::Produccion, Ambiente::Habilitacion]
    );
}

#[tokio::test]
async fn el_catalogo_se_niega_a_quien_no_administra() {
    let mut facturador = EscenarioAdmin::nuevo();
    facturador.rol = Some(RolEmpresa::Facturador);
    facturador.empresa_instalada = true;
    let (e, deps) = facturador.activar();
    let error = consultar_regimenes_contables(&deps, e.actor.usuario_id, None)
        .await
        .expect_err("facturador");
    assert!(matches!(
        error,
        ErrorCasoAdministracion::Administracion(ErrorAdministracion::RolInsuficiente)
    ));
    assert!(e.ambientes_de_catalogo().is_empty());
}

#[tokio::test]
async fn el_catalogo_distingue_limite_de_indisponibilidad() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);
    let limite: RespuestaCatalogo = || {
        Err(ErrorProveedor::Limite {
            retry_after_secs: Some(7),
        })
    };
    for (catalogo, segundos) in [
        (limite, Some(7)),
        (|| Err(ErrorProveedor::NoDisponible), None),
    ] {
        let mut escenario = EscenarioAdmin::nuevo();
        escenario.catalogo = catalogo;
        let (e, deps) = escenario.activar();
        let error = consultar_regimenes_contables(&deps, e.actor.usuario_id, None)
            .await
            .expect_err("catalogo");
        match segundos {
            Some(_) => assert!(matches!(
                error,
                ErrorCasoAdministracion::LimiteProveedor { retry_after_secs } if retry_after_secs == segundos
            )),
            None => assert!(matches!(
                error,
                ErrorCasoAdministracion::CatalogoNoDisponible
            )),
        }
    }
    captura.exigir(
        "WARN",
        "coral_api::administracion::catalogos",
        "consultar_regimenes_contables",
    );
}

#[tokio::test]
async fn el_filtro_operativo_recibe_los_avisos_de_aprovisionamiento() {
    let captura = Captura::iniciar(FILTRO_OPERATIVO);
    let mut escenario = EscenarioAdmin::nuevo();
    escenario.creacion = Err(ErrorCasaSoftware::NoDisponible);
    aprovisionar(escenario).await;
    captura.exigir("WARN", APROVISIONAMIENTO, "aprovisionar_matias");
    assert!(captura.texto().contains("resultado incierto"));
    assert!(captura.texto().contains("aprovisionamiento sin completar"));
}

fn cuantas(escenario: &EscenarioAdmin, llamada: &str) -> usize {
    escenario
        .llamadas()
        .iter()
        .filter(|hecha| **hecha == llamada)
        .count()
}
