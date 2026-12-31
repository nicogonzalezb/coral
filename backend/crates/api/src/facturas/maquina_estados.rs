use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use axum::response::Response;
use coral_domain::facturas::{ErrorCampo, EstadoFactura, Totales};
use coral_domain::Ambiente;
use coral_infra::facturacion::{parece_secreto, ConsultasProveedor, ErrorProveedor, EstadoRemoto};
use coral_infra::facturas::{ActualizacionEmision, IntentoVigente, ModoResultado};
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::titular::verificar_titular;

use super::errores::{CodigoError, ErrorApi};
use super::proveedor_api::error_proveedor_consulta;
use super::resultado_emision::{mapear_autorizacion_conciliacion, mapear_rechazo_conciliacion};

const MENSAJE_SIN_CONFIRMAR: &str =
    "Matías todavía no confirma el envío. Vuelve a conciliar en unos minutos.";
const MENSAJE_EN_PROCESO: &str =
    "Matías aún no tiene un resultado definitivo de la DIAN. Vuelve a conciliar más tarde.";
const MOTIVO_MINIMO: usize = 10;
const MOTIVO_MAXIMO: usize = 500;
const DETALLE_MOTIVO: &str =
    "Escribe el motivo de la liberación (entre 10 y 500 caracteres, sin claves ni tokens).";
const DETALLE_ENVIO_RECIENTE: &str =
    "El envío es muy reciente y puede seguir en curso. Espera unos minutos antes de liberarla.";

#[derive(Clone, Copy)]
pub struct TextosCicloEmision {
    pub operacion_conciliar: &'static str,
    pub tipo_nota: Option<&'static str>,
    pub mensaje_sin_consulta: &'static str,
    pub mensaje_registro_esperado: &'static str,
    pub mensaje_no_registrada: &'static str,
    pub mensaje_no_registrada_bloqueada: &'static str,
    pub detalle_evento_no_registrada: &'static str,
    pub detalle_estado_liberacion: &'static str,
    pub detalle_liberacion_no_aplicada: &'static str,
}

#[async_trait]
pub trait DocumentoEmitible: Send + Sync {
    type Proveedor: Send + Sync;

    fn empresa_id(&self) -> Uuid;
    fn documento_id(&self) -> Uuid;
    fn estado(&self) -> EstadoFactura;
    fn totales(&self) -> &Totales;
    fn intento(&self) -> IntentoVigente;
    fn espera_liberacion(&self) -> Duration;
    fn esta_liberada(&self) -> bool;
    fn contenido_bloqueado(&self) -> bool;
    fn tiene_referencia_envio(&self) -> bool;
    fn textos(&self) -> &'static TextosCicloEmision;

    async fn consultar_proveedor(&self) -> Result<(Self::Proveedor, EstadoRemoto), ErrorProveedor>;

    async fn emisor_confiable(&self, proveedor: &Self::Proveedor) -> Result<bool, ErrorApi>;

    async fn aplicar(
        &self,
        actualizacion: ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi>;

    async fn sin_cambios(
        &self,
        evento: &str,
        detalle: &str,
    ) -> Result<(StatusCode, Response), ErrorApi>;

    async fn liberar_por_administrador(
        &self,
        motivo: &str,
        intentada: &ActualizacionEmision,
    ) -> Result<(StatusCode, Response), ErrorApi>;
}

pub async fn verificar_emisor_confiable(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    proveedor: &(impl ConsultasProveedor + ?Sized),
) -> Result<bool, ErrorApi> {
    let config = estado
        .configuracion_emision
        .cargar(empresa_id, usuario_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
        .ok_or_else(ErrorApi::no_encontrado)?;
    if config.ambiente != Ambiente::Produccion {
        return Ok(true);
    }
    Ok(verificar_titular(proveedor, config.empresa_id, &config.nit)
        .await
        .is_ok())
}

pub fn validar_motivo_liberacion(motivo: &str) -> Result<String, ErrorApi> {
    let motivo = motivo.trim();
    let largo = motivo.chars().count();
    if !(MOTIVO_MINIMO..=MOTIVO_MAXIMO).contains(&largo)
        || motivo.chars().any(char::is_control)
        || parece_secreto(motivo)
    {
        return Err(ErrorApi::Validacion(vec![ErrorCampo::nuevo(
            vec![json!("body"), json!("reason")],
            DETALLE_MOTIVO,
        )]));
    }
    Ok(motivo.to_owned())
}

pub async fn conciliar<D: DocumentoEmitible>(doc: &D) -> Result<(StatusCode, Response), ErrorApi> {
    let textos = doc.textos();
    registrar_inicio_conciliacion(doc, textos);
    let (proveedor, remoto) = match doc.consultar_proveedor().await {
        Ok(consulta) => consulta,
        Err(error) => return Err(sin_determinar(doc, error).await?),
    };
    match remoto {
        EstadoRemoto::Autorizada(datos) => {
            let actualizacion = mapear_autorizacion_conciliacion(
                doc.empresa_id(),
                doc.documento_id(),
                &datos,
                doc.totales(),
            );
            doc.aplicar(actualizacion).await
        }
        EstadoRemoto::Rechazada {
            mensaje,
            referencia_proveedor,
        } => {
            if doc.intento().es_reenvio && !espera_cumplida(doc) {
                return esperar_confirmacion(doc).await;
            }
            doc.aplicar(mapear_rechazo_conciliacion(&mensaje, referencia_proveedor))
                .await
        }
        EstadoRemoto::EnProceso => {
            dejar_por_confirmar(
                doc,
                "conciliacion_en_proceso",
                "provider_processing",
                MENSAJE_EN_PROCESO,
            )
            .await
        }
        EstadoRemoto::NoEncontrada => sin_registro(doc, &proveedor).await,
    }
}

pub async fn liberar<D: DocumentoEmitible>(
    doc: &D,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    exigir_envio_liberable(doc)?;
    liberar_o_aplicar_respuesta(doc, motivo).await
}

fn espera_cumplida<D: DocumentoEmitible>(doc: &D) -> bool {
    doc.intento().antiguedad >= doc.espera_liberacion()
}

fn hay_indicio_de_registro<D: DocumentoEmitible>(doc: &D) -> bool {
    !doc.intento().es_reenvio && doc.tiene_referencia_envio()
}

fn debe_quedar_por_confirmar<D: DocumentoEmitible>(doc: &D) -> bool {
    match doc.estado() {
        EstadoFactura::Unknown => true,
        EstadoFactura::Submitting => espera_cumplida(doc),
        _ => false,
    }
}

fn registrar_inicio_conciliacion<D: DocumentoEmitible>(doc: &D, textos: &TextosCicloEmision) {
    if let Some(tipo_nota) = textos.tipo_nota {
        tracing::info!(
            operacion = textos.operacion_conciliar,
            tipo_nota,
            empresa_id = %doc.empresa_id(),
            nota_id = %doc.documento_id(),
            estado = doc.estado().as_str(),
            antiguedad_segundos = doc.intento().antiguedad.as_secs(),
            "consultando estado de nota al proveedor"
        );
    } else {
        tracing::info!(
            operacion = textos.operacion_conciliar,
            empresa_id = %doc.empresa_id(),
            factura_id = %doc.documento_id(),
            estado = doc.estado().as_str(),
            antiguedad_segundos = doc.intento().antiguedad.as_secs(),
            "consultando al proveedor"
        );
    }
}

fn registrar_error_consulta<D: DocumentoEmitible>(
    doc: &D,
    textos: &TextosCicloEmision,
    error: &ErrorProveedor,
) {
    if let Some(tipo_nota) = textos.tipo_nota {
        tracing::warn!(
            operacion = textos.operacion_conciliar,
            tipo_nota,
            empresa_id = %doc.empresa_id(),
            nota_id = %doc.documento_id(),
            error = %error,
            "no fue posible determinar el estado de la nota en el proveedor"
        );
    } else {
        tracing::warn!(
            operacion = textos.operacion_conciliar,
            empresa_id = %doc.empresa_id(),
            factura_id = %doc.documento_id(),
            error = %error,
            "no fue posible determinar el estado en el proveedor"
        );
    }
}

async fn dejar_por_confirmar<D: DocumentoEmitible>(
    doc: &D,
    evento: &str,
    codigo: &'static str,
    mensaje: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    if !debe_quedar_por_confirmar(doc) {
        return doc.sin_cambios(evento, codigo).await;
    }
    doc.aplicar(ActualizacionEmision {
        mensaje_proveedor: Some(mensaje.to_owned()),
        codigo: Some(codigo),
        ..ActualizacionEmision::nueva(EstadoFactura::Unknown, evento, codigo)
    })
    .await
}

async fn esperar_confirmacion<D: DocumentoEmitible>(
    doc: &D,
) -> Result<(StatusCode, Response), ErrorApi> {
    if doc.estado() != EstadoFactura::Unknown {
        return doc
            .sin_cambios("conciliacion_sin_registro", "awaiting_confirmation")
            .await;
    }
    doc.aplicar(ActualizacionEmision {
        mensaje_proveedor: Some(MENSAJE_SIN_CONFIRMAR.to_owned()),
        codigo: Some("awaiting_confirmation"),
        ..ActualizacionEmision::nueva(
            EstadoFactura::Unknown,
            "conciliacion_sin_registro",
            "awaiting_confirmation",
        )
    })
    .await
}

async fn sin_registro<D: DocumentoEmitible>(
    doc: &D,
    proveedor: &D::Proveedor,
) -> Result<(StatusCode, Response), ErrorApi> {
    let textos = doc.textos();
    if doc.esta_liberada() {
        return doc
            .sin_cambios("conciliacion_sin_registro", "sin registro remoto")
            .await;
    }
    if !espera_cumplida(doc) {
        return esperar_confirmacion(doc).await;
    }
    if hay_indicio_de_registro(doc) {
        return dejar_por_confirmar(
            doc,
            "conciliacion_contradictoria",
            "record_expected",
            textos.mensaje_registro_esperado,
        )
        .await;
    }
    if !doc.emisor_confiable(proveedor).await? {
        return Err(sin_determinar(doc, ErrorProveedor::NoDisponible).await?);
    }
    let mensaje = if doc.contenido_bloqueado() {
        textos.mensaje_no_registrada_bloqueada
    } else {
        textos.mensaje_no_registrada
    };
    doc.aplicar(ActualizacionEmision {
        mensaje_proveedor: Some(mensaje.to_owned()),
        codigo: Some("not_registered"),
        modo: ModoResultado::Liberar,
        ..ActualizacionEmision::nueva(
            EstadoFactura::Draft,
            "conciliacion_no_registrada",
            textos.detalle_evento_no_registrada,
        )
    })
    .await
}

async fn sin_determinar<D: DocumentoEmitible>(
    doc: &D,
    error: ErrorProveedor,
) -> Result<ErrorApi, ErrorApi> {
    let textos = doc.textos();
    registrar_error_consulta(doc, textos, &error);
    dejar_por_confirmar(
        doc,
        "conciliacion_sin_respuesta",
        "provider_unavailable",
        textos.mensaje_sin_consulta,
    )
    .await?;
    Ok(error_proveedor_consulta(error))
}

fn exigir_envio_liberable<D: DocumentoEmitible>(doc: &D) -> Result<(), ErrorApi> {
    if !doc.estado().admite_conciliacion() {
        return Err(ErrorApi::ConCodigo(
            CodigoError::InvalidState,
            doc.textos().detalle_estado_liberacion,
        ));
    }
    if !espera_cumplida(doc) {
        return Err(ErrorApi::ConCodigo(
            CodigoError::EmissionInProgress,
            DETALLE_ENVIO_RECIENTE,
        ));
    }
    Ok(())
}

async fn liberar_o_aplicar_respuesta<D: DocumentoEmitible>(
    doc: &D,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    match doc.consultar_proveedor().await {
        Ok((_, EstadoRemoto::Autorizada(datos))) => {
            let actualizacion = mapear_autorizacion_conciliacion(
                doc.empresa_id(),
                doc.documento_id(),
                &datos,
                doc.totales(),
            );
            if actualizacion.estado != EstadoFactura::Authorized {
                return liberar_sin_confirmacion(doc, motivo).await;
            }
            doc.aplicar(actualizacion).await
        }
        Ok((
            _,
            EstadoRemoto::Rechazada {
                mensaje,
                referencia_proveedor,
            },
        )) => {
            doc.aplicar(mapear_rechazo_conciliacion(&mensaje, referencia_proveedor))
                .await
        }
        _ => liberar_sin_confirmacion(doc, motivo).await,
    }
}

async fn liberar_sin_confirmacion<D: DocumentoEmitible>(
    doc: &D,
    motivo: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    let intentada = ActualizacionEmision::nueva(
        EstadoFactura::Draft,
        "liberacion_no_aplicada",
        doc.textos().detalle_liberacion_no_aplicada,
    );
    doc.liberar_por_administrador(motivo, &intentada).await
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use async_trait::async_trait;
    use axum::http::StatusCode;
    use axum::response::{IntoResponse, Response};
    use coral_domain::facturas::{EstadoFactura, Totales};
    use coral_infra::facturacion::{DatosAutorizacion, ErrorProveedor, EstadoRemoto};
    use coral_infra::facturas::{ActualizacionEmision, IntentoVigente, ModoResultado};
    use rust_decimal::Decimal;
    use uuid::Uuid;

    use crate::app::ESPERA_LIBERACION;

    use super::super::errores::{CodigoError, ErrorApi};
    use super::{
        conciliar, liberar, validar_motivo_liberacion, DocumentoEmitible, TextosCicloEmision,
        MENSAJE_EN_PROCESO, MENSAJE_SIN_CONFIRMAR,
    };

    const TEXTOS_PRUEBA: TextosCicloEmision = TextosCicloEmision {
        operacion_conciliar: "conciliar_documento_prueba",
        tipo_nota: None,
        mensaje_sin_consulta: "sin consulta prueba",
        mensaje_registro_esperado: "registro esperado prueba",
        mensaje_no_registrada: "no registrada prueba",
        mensaje_no_registrada_bloqueada: "no registrada bloqueada prueba",
        detalle_evento_no_registrada: "detalle no registrada prueba",
        detalle_estado_liberacion: "solo se liberan documentos en envio o por confirmar",
        detalle_liberacion_no_aplicada: "el documento cambio antes de liberarlo",
    };

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum AccionRegistrada {
        Aplicada {
            estado: EstadoFactura,
            evento: String,
            detalle: String,
            codigo: Option<&'static str>,
            mensaje: Option<String>,
            modo: ModoResultado,
            numero: Option<String>,
            clave_dian: Option<String>,
            envio_uuid: Option<String>,
        },
        SinCambios {
            evento: String,
            detalle: String,
        },
        LiberadaAdmin {
            motivo: String,
            evento_intentada: String,
            detalle_intentada: String,
        },
    }

    struct DocumentoPrueba {
        empresa_id: Uuid,
        documento_id: Uuid,
        estado: EstadoFactura,
        totales: Totales,
        intento: IntentoVigente,
        espera: Duration,
        contenido_bloqueado: bool,
        tiene_referencia_envio: bool,
        respuesta_proveedor: Result<EstadoRemoto, ErrorProveedor>,
        emisor_es_confiable: Result<bool, ErrorApi>,
        fallo_al_aplicar: Option<(CodigoError, &'static str)>,
        acciones: Mutex<Vec<AccionRegistrada>>,
    }

    impl DocumentoPrueba {
        fn nuevo(estado: EstadoFactura) -> Self {
            Self {
                empresa_id: Uuid::new_v4(),
                documento_id: Uuid::new_v4(),
                estado,
                totales: Totales {
                    subtotal: Decimal::new(100000, 2),
                    descuento: Decimal::ZERO,
                    impuesto: Decimal::new(19000, 2),
                    total: Decimal::new(119000, 2),
                },
                intento: IntentoVigente {
                    antiguedad: Duration::from_secs(60),
                    es_reenvio: false,
                },
                espera: ESPERA_LIBERACION,
                contenido_bloqueado: false,
                tiene_referencia_envio: false,
                respuesta_proveedor: Ok(EstadoRemoto::NoEncontrada),
                emisor_es_confiable: Ok(true),
                fallo_al_aplicar: None,
                acciones: Mutex::new(Vec::new()),
            }
        }

        fn acciones(&self) -> Vec<AccionRegistrada> {
            self.acciones.lock().expect("lock").clone()
        }
    }

    #[async_trait]
    impl DocumentoEmitible for DocumentoPrueba {
        type Proveedor = ();

        fn empresa_id(&self) -> Uuid {
            self.empresa_id
        }

        fn documento_id(&self) -> Uuid {
            self.documento_id
        }

        fn estado(&self) -> EstadoFactura {
            self.estado
        }

        fn totales(&self) -> &Totales {
            &self.totales
        }

        fn intento(&self) -> IntentoVigente {
            self.intento
        }

        fn espera_liberacion(&self) -> Duration {
            self.espera
        }

        fn esta_liberada(&self) -> bool {
            self.estado == EstadoFactura::Draft && self.contenido_bloqueado
        }

        fn contenido_bloqueado(&self) -> bool {
            self.contenido_bloqueado
        }

        fn tiene_referencia_envio(&self) -> bool {
            self.tiene_referencia_envio
        }

        fn textos(&self) -> &'static TextosCicloEmision {
            &TEXTOS_PRUEBA
        }

        async fn consultar_proveedor(&self) -> Result<((), EstadoRemoto), ErrorProveedor> {
            match &self.respuesta_proveedor {
                Ok(remoto) => Ok(((), remoto.clone())),
                Err(ErrorProveedor::NoDisponible) => Err(ErrorProveedor::NoDisponible),
                Err(ErrorProveedor::RespuestaInvalida) => Err(ErrorProveedor::RespuestaInvalida),
                Err(ErrorProveedor::Limite { retry_after_secs }) => Err(ErrorProveedor::Limite {
                    retry_after_secs: *retry_after_secs,
                }),
                Err(ErrorProveedor::TokenFaltante) => Err(ErrorProveedor::TokenFaltante),
                Err(ErrorProveedor::TokenInvalido) => Err(ErrorProveedor::TokenInvalido),
                Err(ErrorProveedor::ConfiguracionIncompleta(detalle)) => {
                    Err(ErrorProveedor::ConfiguracionIncompleta(detalle))
                }
                Err(ErrorProveedor::SoloProduccion) => Err(ErrorProveedor::SoloProduccion),
                Err(ErrorProveedor::CorreoRechazado) => Err(ErrorProveedor::CorreoRechazado),
                Err(ErrorProveedor::Prohibido) => Err(ErrorProveedor::Prohibido),
            }
        }

        async fn emisor_confiable(&self, _: &()) -> Result<bool, ErrorApi> {
            match &self.emisor_es_confiable {
                Ok(valor) => Ok(*valor),
                Err(_) => Err(ErrorApi::Interno),
            }
        }

        async fn aplicar(
            &self,
            actualizacion: ActualizacionEmision,
        ) -> Result<(StatusCode, Response), ErrorApi> {
            self.acciones
                .lock()
                .expect("lock")
                .push(AccionRegistrada::Aplicada {
                    estado: actualizacion.estado,
                    evento: actualizacion.evento,
                    detalle: actualizacion.detalle,
                    codigo: actualizacion.codigo,
                    mensaje: actualizacion.mensaje_proveedor,
                    modo: actualizacion.modo,
                    numero: actualizacion.numero,
                    clave_dian: actualizacion.clave_documento_dian,
                    envio_uuid: actualizacion.envio_proveedor_uuid,
                });
            if let Some((codigo, detalle)) = self.fallo_al_aplicar {
                return Err(ErrorApi::ConCodigo(codigo, detalle));
            }
            Ok((StatusCode::OK, StatusCode::OK.into_response()))
        }

        async fn sin_cambios(
            &self,
            evento: &str,
            detalle: &str,
        ) -> Result<(StatusCode, Response), ErrorApi> {
            self.acciones
                .lock()
                .expect("lock")
                .push(AccionRegistrada::SinCambios {
                    evento: evento.to_owned(),
                    detalle: detalle.to_owned(),
                });
            Ok((StatusCode::OK, StatusCode::OK.into_response()))
        }

        async fn liberar_por_administrador(
            &self,
            motivo: &str,
            intentada: &ActualizacionEmision,
        ) -> Result<(StatusCode, Response), ErrorApi> {
            self.acciones
                .lock()
                .expect("lock")
                .push(AccionRegistrada::LiberadaAdmin {
                    motivo: motivo.to_owned(),
                    evento_intentada: intentada.evento.clone(),
                    detalle_intentada: intentada.detalle.clone(),
                });
            Ok((StatusCode::OK, StatusCode::OK.into_response()))
        }
    }

    fn autorizacion_completa() -> DatosAutorizacion {
        DatosAutorizacion {
            numero: Some("FE-901".to_owned()),
            cufe: Some("CUFE-901".to_owned()),
            referencia_proveedor: Some("ENVIO-901".to_owned()),
            tiene_pdf: true,
            tiene_xml: true,
            impuestos_reportados_vacios: false,
        }
    }

    #[tokio::test]
    async fn conciliar_autorizada_completa_aplica_estado_authorized() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        doc.respuesta_proveedor = Ok(EstadoRemoto::Autorizada(autorizacion_completa()));

        let (status, _) = conciliar(&doc).await.expect("ok");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            doc.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Authorized,
                evento: "conciliacion_autorizada".to_owned(),
                detalle: "conciliacion autorizada".to_owned(),
                codigo: None,
                mensaje: None,
                modo: ModoResultado::Aplicar,
                numero: Some("FE-901".to_owned()),
                clave_dian: Some("CUFE-901".to_owned()),
                envio_uuid: Some("ENVIO-901".to_owned()),
            }]
        );
    }

    #[tokio::test]
    async fn conciliar_autorizada_incompleta_deja_documento_en_unknown() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        doc.respuesta_proveedor = Ok(EstadoRemoto::Autorizada(DatosAutorizacion {
            numero: Some("FE-901".to_owned()),
            cufe: None,
            referencia_proveedor: Some("ENVIO-INCOMPLETO".to_owned()),
            tiene_pdf: false,
            tiene_xml: false,
            impuestos_reportados_vacios: false,
        }));

        let (status, _) = conciliar(&doc).await.expect("ok");
        assert_eq!(status, StatusCode::OK);
        let acciones = doc.acciones();
        assert_eq!(acciones.len(), 1);
        match &acciones[0] {
            AccionRegistrada::Aplicada {
                estado,
                evento,
                codigo,
                clave_dian,
                envio_uuid,
                ..
            } => {
                assert_eq!(*estado, EstadoFactura::Unknown);
                assert_eq!(evento, "autorizacion_incompleta");
                assert_eq!(*codigo, Some("incomplete_authorization"));
                assert!(clave_dian.is_none());
                assert_eq!(envio_uuid.as_deref(), Some("ENVIO-INCOMPLETO"));
            }
            otro => panic!("accion inesperada: {otro:?}"),
        }
    }

    #[tokio::test]
    async fn conciliar_rechazada_en_reenvio_reciente_espera_confirmacion_sin_rechazar() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        doc.intento = IntentoVigente {
            antiguedad: Duration::from_secs(30),
            es_reenvio: true,
        };
        doc.respuesta_proveedor = Ok(EstadoRemoto::Rechazada {
            mensaje: "rechazo anterior".to_owned(),
            referencia_proveedor: Some("ENVIO-OLD".to_owned()),
        });

        let (status, _) = conciliar(&doc).await.expect("ok");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            doc.acciones(),
            vec![AccionRegistrada::SinCambios {
                evento: "conciliacion_sin_registro".to_owned(),
                detalle: "awaiting_confirmation".to_owned(),
            }]
        );
    }

    #[tokio::test]
    async fn conciliar_rechazada_tras_espera_aplica_estado_rejected() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
        doc.intento = IntentoVigente {
            antiguedad: ESPERA_LIBERACION,
            es_reenvio: true,
        };
        doc.respuesta_proveedor = Ok(EstadoRemoto::Rechazada {
            mensaje: "nit invalido".to_owned(),
            referencia_proveedor: Some("ENVIO-RECH-1".to_owned()),
        });

        let (status, _) = conciliar(&doc).await.expect("ok");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            doc.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Rejected,
                evento: "conciliacion_rechazada".to_owned(),
                detalle: "conciliacion rechazada: nit invalido".to_owned(),
                codigo: Some("dian_rejected"),
                mensaje: Some("nit invalido".to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: Some("ENVIO-RECH-1".to_owned()),
            }]
        );
    }

    #[tokio::test]
    async fn conciliar_en_proceso_respeta_espera_en_submitting_y_marca_unknown_al_cumplirla() {
        let mut reciente = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        reciente.intento.antiguedad = Duration::from_secs(120);
        reciente.respuesta_proveedor = Ok(EstadoRemoto::EnProceso);
        conciliar(&reciente).await.expect("ok");
        assert_eq!(
            reciente.acciones(),
            vec![AccionRegistrada::SinCambios {
                evento: "conciliacion_en_proceso".to_owned(),
                detalle: "provider_processing".to_owned(),
            }]
        );

        let mut vencida = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        vencida.intento.antiguedad = ESPERA_LIBERACION;
        vencida.respuesta_proveedor = Ok(EstadoRemoto::EnProceso);
        conciliar(&vencida).await.expect("ok");
        assert_eq!(
            vencida.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Unknown,
                evento: "conciliacion_en_proceso".to_owned(),
                detalle: "provider_processing".to_owned(),
                codigo: Some("provider_processing"),
                mensaje: Some(MENSAJE_EN_PROCESO.to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );
    }

    #[tokio::test]
    async fn conciliar_no_encontrada_maneja_liberada_espera_indicio_emisor_y_liberacion() {
        let mut liberada = DocumentoPrueba::nuevo(EstadoFactura::Draft);
        liberada.contenido_bloqueado = true;
        liberada.intento.antiguedad = ESPERA_LIBERACION;
        conciliar(&liberada).await.expect("ok");
        assert_eq!(
            liberada.acciones(),
            vec![AccionRegistrada::SinCambios {
                evento: "conciliacion_sin_registro".to_owned(),
                detalle: "sin registro remoto".to_owned(),
            }]
        );

        let mut en_espera_unknown = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
        en_espera_unknown.intento.antiguedad = Duration::from_secs(10);
        conciliar(&en_espera_unknown).await.expect("ok");
        assert_eq!(
            en_espera_unknown.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Unknown,
                evento: "conciliacion_sin_registro".to_owned(),
                detalle: "awaiting_confirmation".to_owned(),
                codigo: Some("awaiting_confirmation"),
                mensaje: Some(MENSAJE_SIN_CONFIRMAR.to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );

        let mut contradictoria = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        contradictoria.intento.antiguedad = ESPERA_LIBERACION;
        contradictoria.tiene_referencia_envio = true;
        conciliar(&contradictoria).await.expect("ok");
        assert_eq!(
            contradictoria.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Unknown,
                evento: "conciliacion_contradictoria".to_owned(),
                detalle: "record_expected".to_owned(),
                codigo: Some("record_expected"),
                mensaje: Some(TEXTOS_PRUEBA.mensaje_registro_esperado.to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );

        let mut emisor_inseguro = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
        emisor_inseguro.intento.antiguedad = ESPERA_LIBERACION;
        emisor_inseguro.emisor_es_confiable = Ok(false);
        let error = conciliar(&emisor_inseguro).await.expect_err("error");
        assert_eq!(error.status_code(), StatusCode::BAD_GATEWAY);
        assert_eq!(
            emisor_inseguro.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Unknown,
                evento: "conciliacion_sin_respuesta".to_owned(),
                detalle: "provider_unavailable".to_owned(),
                codigo: Some("provider_unavailable"),
                mensaje: Some(TEXTOS_PRUEBA.mensaje_sin_consulta.to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );

        let mut liberable = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        liberable.intento.antiguedad = ESPERA_LIBERACION;
        conciliar(&liberable).await.expect("ok");
        assert_eq!(
            liberable.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Draft,
                evento: "conciliacion_no_registrada".to_owned(),
                detalle: TEXTOS_PRUEBA.detalle_evento_no_registrada.to_owned(),
                codigo: Some("not_registered"),
                mensaje: Some(TEXTOS_PRUEBA.mensaje_no_registrada.to_owned()),
                modo: ModoResultado::Liberar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );

        let mut liberable_bloqueado = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
        liberable_bloqueado.intento = IntentoVigente {
            antiguedad: ESPERA_LIBERACION,
            es_reenvio: true,
        };
        liberable_bloqueado.tiene_referencia_envio = true;
        liberable_bloqueado.contenido_bloqueado = true;
        conciliar(&liberable_bloqueado).await.expect("ok");
        assert_eq!(
            liberable_bloqueado.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Draft,
                evento: "conciliacion_no_registrada".to_owned(),
                detalle: TEXTOS_PRUEBA.detalle_evento_no_registrada.to_owned(),
                codigo: Some("not_registered"),
                mensaje: Some(TEXTOS_PRUEBA.mensaje_no_registrada_bloqueada.to_owned()),
                modo: ModoResultado::Liberar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );
    }

    #[tokio::test]
    async fn conciliar_error_proveedor_deja_por_confirmar_y_mapea_error_http() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
        doc.respuesta_proveedor = Err(ErrorProveedor::Limite {
            retry_after_secs: Some(45),
        });

        let error = conciliar(&doc).await.expect_err("error");
        assert_eq!(error.status_code(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            doc.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Unknown,
                evento: "conciliacion_sin_respuesta".to_owned(),
                detalle: "provider_unavailable".to_owned(),
                codigo: Some("provider_unavailable"),
                mensaje: Some(TEXTOS_PRUEBA.mensaje_sin_consulta.to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: None,
            }]
        );
    }

    #[tokio::test]
    async fn conciliar_propaga_conflicto_si_el_estado_cambio_al_aplicar() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        doc.respuesta_proveedor = Ok(EstadoRemoto::Autorizada(autorizacion_completa()));
        doc.fallo_al_aplicar = Some((CodigoError::InvoiceStateChanged, "cambio de estado"));

        let error = conciliar(&doc).await.expect_err("conflicto");
        assert_eq!(error.status_code(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn conciliar_error_en_documento_autorizado_no_muta_el_estado() {
        let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Authorized);
        doc.respuesta_proveedor = Err(ErrorProveedor::TokenInvalido);

        let error = conciliar(&doc).await.expect_err("token invalido");
        assert_eq!(error.status_code(), StatusCode::CONFLICT);
        assert_eq!(
            doc.acciones(),
            vec![AccionRegistrada::SinCambios {
                evento: "conciliacion_sin_respuesta".to_owned(),
                detalle: "provider_unavailable".to_owned(),
            }]
        );
    }

    #[tokio::test]
    async fn liberar_rechaza_estados_no_liberables_y_envios_recientes() {
        for estado in [
            EstadoFactura::Draft,
            EstadoFactura::Authorized,
            EstadoFactura::Rejected,
            EstadoFactura::ValidationError,
        ] {
            let mut doc = DocumentoPrueba::nuevo(estado);
            doc.intento.antiguedad = ESPERA_LIBERACION;
            let error = liberar(&doc, "Verificado en portal sin registro")
                .await
                .expect_err("estado invalido");
            assert_eq!(error.status_code(), StatusCode::CONFLICT);
            assert!(doc.acciones().is_empty());
        }

        let mut reciente = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        reciente.intento.antiguedad = ESPERA_LIBERACION - Duration::from_secs(1);
        let error = liberar(&reciente, "Verificado en portal sin registro")
            .await
            .expect_err("muy reciente");
        assert_eq!(error.status_code(), StatusCode::CONFLICT);
        assert!(reciente.acciones().is_empty());
    }

    #[tokio::test]
    async fn liberar_aplica_autorizacion_o_rechazo_si_el_proveedor_ya_resolvio() {
        let mut autorizada = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
        autorizada.intento.antiguedad = ESPERA_LIBERACION;
        autorizada.respuesta_proveedor = Ok(EstadoRemoto::Autorizada(autorizacion_completa()));
        liberar(&autorizada, "Verificado en portal sin registro")
            .await
            .expect("ok");
        assert_eq!(
            autorizada.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Authorized,
                evento: "conciliacion_autorizada".to_owned(),
                detalle: "conciliacion autorizada".to_owned(),
                codigo: None,
                mensaje: None,
                modo: ModoResultado::Aplicar,
                numero: Some("FE-901".to_owned()),
                clave_dian: Some("CUFE-901".to_owned()),
                envio_uuid: Some("ENVIO-901".to_owned()),
            }]
        );

        let mut rechazada = DocumentoPrueba::nuevo(EstadoFactura::Submitting);
        rechazada.intento.antiguedad = ESPERA_LIBERACION;
        rechazada.respuesta_proveedor = Ok(EstadoRemoto::Rechazada {
            mensaje: "rechazo dian".to_owned(),
            referencia_proveedor: Some("ENVIO-R".to_owned()),
        });
        liberar(&rechazada, "Verificado en portal sin registro")
            .await
            .expect("ok");
        assert_eq!(
            rechazada.acciones(),
            vec![AccionRegistrada::Aplicada {
                estado: EstadoFactura::Rejected,
                evento: "conciliacion_rechazada".to_owned(),
                detalle: "conciliacion rechazada: rechazo dian".to_owned(),
                codigo: Some("dian_rejected"),
                mensaje: Some("rechazo dian".to_owned()),
                modo: ModoResultado::Aplicar,
                numero: None,
                clave_dian: None,
                envio_uuid: Some("ENVIO-R".to_owned()),
            }]
        );
    }

    #[tokio::test]
    async fn liberar_sin_confirmacion_se_ejecuta_ante_autorizacion_incompleta_o_sin_resultado() {
        let escenarios = [
            Ok(EstadoRemoto::Autorizada(DatosAutorizacion {
                numero: None,
                cufe: Some("CUFE-SIN-NUM".to_owned()),
                referencia_proveedor: None,
                tiene_pdf: false,
                tiene_xml: false,
                impuestos_reportados_vacios: false,
            })),
            Ok(EstadoRemoto::EnProceso),
            Ok(EstadoRemoto::NoEncontrada),
            Err(ErrorProveedor::NoDisponible),
        ];

        for respuesta in escenarios {
            let mut doc = DocumentoPrueba::nuevo(EstadoFactura::Unknown);
            doc.intento.antiguedad = ESPERA_LIBERACION;
            doc.respuesta_proveedor = respuesta;
            liberar(&doc, "Confirmado manualmente en portal del proveedor")
                .await
                .expect("ok");
            assert_eq!(
                doc.acciones(),
                vec![AccionRegistrada::LiberadaAdmin {
                    motivo: "Confirmado manualmente en portal del proveedor".to_owned(),
                    evento_intentada: "liberacion_no_aplicada".to_owned(),
                    detalle_intentada: TEXTOS_PRUEBA.detalle_liberacion_no_aplicada.to_owned(),
                }]
            );
        }
    }

    #[test]
    fn validar_motivo_liberacion_recorta_y_rechaza_invalidos_o_secretos() {
        let valido = validar_motivo_liberacion("   Envio verificado en portal sin registro   ")
            .expect("valido");
        assert_eq!(valido, "Envio verificado en portal sin registro");

        let largo_excedido = "a".repeat(501);
        for invalido in [
            "corto",
            &largo_excedido,
            "Motivo con salto\nde linea prohibido",
            "Se intento con Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.aaa.bbb",
        ] {
            let error = validar_motivo_liberacion(invalido).expect_err("invalido");
            assert_eq!(error.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
}
