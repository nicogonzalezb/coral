use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::ResolucionEmpresa;
use coral_infra::facturacion::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, ConsultasProveedor, DatosAutorizacion,
    DescargaDocumentos, Documento, EmisionPreparada, EmisorDocumentos, ErrorProveedor,
    EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, FabricaProveedor, FiltroHistorial,
    MotivoCorreccion, OpcionesDescarga, PaginaHistorial, ProveedorFacturacion, ReferenciaDocumento,
    RegimenContable, RegistroHistorial, ResultadoEmision, ResultadoReenvioCorreo, SolicitudEmision,
    SolicitudEmisionNotaCredito, SolicitudEmisionNotaDebito, TipoDocumento, TokenCandidato,
    UltimoDocumentoValido,
};
use uuid::Uuid;

#[derive(Default)]
pub struct ContadoresProveedor {
    pub para_empresa: AtomicUsize,
    pub preparar_emision: AtomicUsize,
    pub preparar_emision_nota_credito: AtomicUsize,
    pub preparar_emision_nota_debito: AtomicUsize,
    pub emitir: AtomicUsize,
    pub consultar_estado: AtomicUsize,
    pub consultar_estado_interno: AtomicUsize,
    pub consultar_estado_dian: AtomicUsize,
    pub consultar_ultimo_documento: AtomicUsize,
    pub descargar_documento: AtomicUsize,
    pub historial: AtomicUsize,
    pub reenviar_correo: AtomicUsize,
    pub consultar_motivos_correccion: AtomicUsize,
    pub consultar_regimenes_contables: AtomicUsize,
    pub nit_titular: AtomicUsize,
}

#[derive(Default)]
pub struct CompuertaConsulta {
    pub llegada: tokio::sync::Notify,
    pub continuar: tokio::sync::Notify,
}

pub struct EstadoProveedorFalso {
    pub contadores: ContadoresProveedor,
    preparar_error: Mutex<Option<ErrorProveedor>>,
    titular_error: Mutex<Option<ErrorProveedor>>,
    pub titular: Mutex<String>,
    pub tokens_candidatos: Mutex<Vec<Vec<u8>>>,
    pub demora_emitir: Mutex<Option<Duration>>,
    pub compuerta_emitir: Mutex<Option<Arc<CompuertaConsulta>>>,
    pub ultima_cantidad_emitida: Mutex<Option<String>>,
    pub envios_anteriores: Mutex<Vec<Option<String>>>,
    pub resoluciones_nota_credito: Mutex<Vec<ResolucionEmpresa>>,
    pub resoluciones_nota_debito: Mutex<Vec<ResolucionEmpresa>>,
    pub emitir_colas: Mutex<Vec<ResultadoEmision>>,
    pub consultar_colas: Mutex<Vec<Result<EstadoRemoto, ErrorProveedor>>>,
    pub compuerta_consultar: Mutex<Option<Arc<CompuertaConsulta>>>,
    pub referencias_consultadas: Mutex<Vec<ReferenciaDocumento>>,
    pub estado_interno_colas: Mutex<Vec<Result<Option<EstadoInternoDocumento>, ErrorProveedor>>>,
    pub consultas_estado_interno: Mutex<Vec<ConsultaEstadoInterno>>,
    pub estado_dian_colas: Mutex<Vec<Result<Option<EstadoDianDocumento>, ErrorProveedor>>>,
    pub consultas_estado_dian: Mutex<Vec<String>>,
    pub ultimo_documento_colas: Mutex<Vec<Result<Option<UltimoDocumentoValido>, ErrorProveedor>>>,
    pub consultas_ultimo_documento: Mutex<Vec<ConsultaUltimoDocumento>>,
    pub descargas_documento: Mutex<Vec<(TipoDocumento, OpcionesDescarga)>>,
    pub descargar_respuesta: Mutex<Option<Documento>>,
    pub historial_respuesta: Mutex<Result<PaginaHistorial, ErrorProveedor>>,
    pub reenvios_correo: Mutex<Vec<(String, Vec<String>)>>,
    pub reenviar_correo_colas: Mutex<Vec<Result<Option<ResultadoReenvioCorreo>, ErrorProveedor>>>,
    pub motivos_correccion_colas: Mutex<Vec<Result<Vec<MotivoCorreccion>, ErrorProveedor>>>,
    pub consultas_motivos_correccion: Mutex<Vec<Option<i64>>>,
    pub regimenes_contables_colas: Mutex<Vec<Result<Vec<RegimenContable>, ErrorProveedor>>>,
    pub consultas_regimenes_contables: Mutex<Vec<Ambiente>>,
}

impl EstadoProveedorFalso {
    pub fn nuevo() -> Arc<Self> {
        Arc::new(Self {
            contadores: ContadoresProveedor::default(),
            preparar_error: Mutex::new(None),
            titular_error: Mutex::new(None),
            titular: Mutex::new("900123456".to_owned()),
            tokens_candidatos: Mutex::new(Vec::new()),
            demora_emitir: Mutex::new(None),
            compuerta_emitir: Mutex::new(None),
            ultima_cantidad_emitida: Mutex::new(None),
            envios_anteriores: Mutex::new(Vec::new()),
            resoluciones_nota_credito: Mutex::new(Vec::new()),
            resoluciones_nota_debito: Mutex::new(Vec::new()),
            emitir_colas: Mutex::new(vec![resultado_autorizado_default()]),
            consultar_colas: Mutex::new(Vec::new()),
            compuerta_consultar: Mutex::new(None),
            referencias_consultadas: Mutex::new(Vec::new()),
            estado_interno_colas: Mutex::new(Vec::new()),
            consultas_estado_interno: Mutex::new(Vec::new()),
            estado_dian_colas: Mutex::new(Vec::new()),
            consultas_estado_dian: Mutex::new(Vec::new()),
            ultimo_documento_colas: Mutex::new(Vec::new()),
            consultas_ultimo_documento: Mutex::new(Vec::new()),
            descargas_documento: Mutex::new(Vec::new()),
            descargar_respuesta: Mutex::new(Some(documento_pdf())),
            historial_respuesta: Mutex::new(Ok(pagina_historial_vacia())),
            reenvios_correo: Mutex::new(Vec::new()),
            reenviar_correo_colas: Mutex::new(Vec::new()),
            motivos_correccion_colas: Mutex::new(Vec::new()),
            consultas_motivos_correccion: Mutex::new(Vec::new()),
            regimenes_contables_colas: Mutex::new(Vec::new()),
            consultas_regimenes_contables: Mutex::new(Vec::new()),
        })
    }

    pub fn encolar_emitir(self: &Arc<Self>, resultados: Vec<ResultadoEmision>) {
        *self.emitir_colas.lock().unwrap() = resultados;
    }

    pub fn fijar_titular_error(self: &Arc<Self>, error: ErrorProveedor) {
        *self.titular_error.lock().unwrap() = Some(error);
    }

    pub fn fijar_preparar_error(self: &Arc<Self>, error: ErrorProveedor) {
        *self.preparar_error.lock().unwrap() = Some(error);
    }
}

pub struct FabricaProveedorFalsa {
    pub estado: Arc<EstadoProveedorFalso>,
}

impl FabricaProveedorFalsa {
    pub fn nueva() -> Arc<Self> {
        Arc::new(Self {
            estado: EstadoProveedorFalso::nuevo(),
        })
    }
}

#[async_trait]
impl FabricaProveedor for FabricaProveedorFalsa {
    async fn para_empresa(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        self.estado
            .contadores
            .para_empresa
            .fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(ProveedorFacturacionFalso {
            estado: Arc::clone(&self.estado),
        }))
    }

    async fn para_token(
        &self,
        candidato: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        self.estado
            .tokens_candidatos
            .lock()
            .unwrap()
            .push(candidato.token.to_vec());
        Ok(Arc::new(ProveedorFacturacionFalso {
            estado: Arc::clone(&self.estado),
        }))
    }

    async fn consultar_regimenes_contables(
        &self,
        ambiente: Ambiente,
    ) -> Result<Vec<RegimenContable>, ErrorProveedor> {
        self.estado
            .contadores
            .consultar_regimenes_contables
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .consultas_regimenes_contables
            .lock()
            .unwrap()
            .push(ambiente);
        let mut cola = self.estado.regimenes_contables_colas.lock().unwrap();
        if !cola.is_empty() {
            return cola.remove(0);
        }
        Ok(regimenes_contables_default())
    }
}

struct ProveedorFacturacionFalso {
    estado: Arc<EstadoProveedorFalso>,
}

#[async_trait]
impl EmisorDocumentos for ProveedorFacturacionFalso {
    async fn preparar_emision(
        &self,
        solicitud: &SolicitudEmision,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        self.estado
            .contadores
            .preparar_emision
            .fetch_add(1, Ordering::SeqCst);
        if let Some(err) = self.estado.preparar_error.lock().unwrap().take() {
            return Err(err);
        }
        self.estado
            .envios_anteriores
            .lock()
            .unwrap()
            .push(solicitud.envio_anterior.clone());
        let cantidad = solicitud.borrador.items.first().map(|i| i.quantity.clone());
        *self.estado.ultima_cantidad_emitida.lock().unwrap() = cantidad;
        Ok(EmisionPreparada::para_pruebas(
            solicitud.factura_id,
            solicitud.empresa_id,
            solicitud.totales.impuesto,
        ))
    }

    async fn preparar_emision_nota_credito(
        &self,
        solicitud: &SolicitudEmisionNotaCredito,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        self.estado
            .contadores
            .preparar_emision_nota_credito
            .fetch_add(1, Ordering::SeqCst);
        if let Some(err) = self.estado.preparar_error.lock().unwrap().take() {
            return Err(err);
        }
        self.estado
            .envios_anteriores
            .lock()
            .unwrap()
            .push(solicitud.envio_anterior.clone());
        self.estado
            .resoluciones_nota_credito
            .lock()
            .unwrap()
            .push(solicitud.resolucion.clone());
        let cantidad = solicitud.borrador.items.first().map(|i| i.quantity.clone());
        *self.estado.ultima_cantidad_emitida.lock().unwrap() = cantidad;
        Ok(EmisionPreparada::para_pruebas_nota_credito(
            solicitud.nota_credito_id,
            solicitud.empresa_id,
            solicitud.totales.impuesto,
        ))
    }

    async fn preparar_emision_nota_debito(
        &self,
        solicitud: &SolicitudEmisionNotaDebito,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        self.estado
            .contadores
            .preparar_emision_nota_debito
            .fetch_add(1, Ordering::SeqCst);
        if let Some(err) = self.estado.preparar_error.lock().unwrap().take() {
            return Err(err);
        }
        self.estado
            .envios_anteriores
            .lock()
            .unwrap()
            .push(solicitud.envio_anterior.clone());
        self.estado
            .resoluciones_nota_debito
            .lock()
            .unwrap()
            .push(solicitud.resolucion.clone());
        let cantidad = solicitud.borrador.items.first().map(|i| i.quantity.clone());
        *self.estado.ultima_cantidad_emitida.lock().unwrap() = cantidad;
        Ok(EmisionPreparada::para_pruebas_nota_debito(
            solicitud.nota_debito_id,
            solicitud.empresa_id,
            solicitud.totales.impuesto,
        ))
    }

    async fn emitir(&self, _preparada: &EmisionPreparada) -> ResultadoEmision {
        self.estado.contadores.emitir.fetch_add(1, Ordering::SeqCst);
        let demora = *self.estado.demora_emitir.lock().unwrap();
        if let Some(demora) = demora {
            tokio::time::sleep(demora).await;
        }
        let compuerta = self.estado.compuerta_emitir.lock().unwrap().take();
        if let Some(compuerta) = compuerta {
            compuerta.llegada.notify_one();
            compuerta.continuar.notified().await;
        }
        let mut cola = self.estado.emitir_colas.lock().unwrap();
        if cola.is_empty() {
            return resultado_desconocido();
        }
        cola.remove(0)
    }
}

#[async_trait]
impl ConsultasProveedor for ProveedorFacturacionFalso {
    async fn consultar_estado(
        &self,
        referencia: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor> {
        self.estado
            .contadores
            .consultar_estado
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .referencias_consultadas
            .lock()
            .unwrap()
            .push(referencia.clone());
        let respuesta = {
            let mut cola = self.estado.consultar_colas.lock().unwrap();
            if cola.is_empty() {
                Ok(EstadoRemoto::NoEncontrada)
            } else {
                cola.remove(0)
            }
        };
        let compuerta = self.estado.compuerta_consultar.lock().unwrap().take();
        if let Some(compuerta) = compuerta {
            compuerta.llegada.notify_one();
            compuerta.continuar.notified().await;
        }
        respuesta
    }

    async fn consultar_estado_interno(
        &self,
        consulta: &ConsultaEstadoInterno,
    ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
        self.estado
            .contadores
            .consultar_estado_interno
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .consultas_estado_interno
            .lock()
            .unwrap()
            .push(consulta.clone());
        let mut cola = self.estado.estado_interno_colas.lock().unwrap();
        if cola.is_empty() {
            return Ok(None);
        }
        cola.remove(0)
    }

    async fn consultar_estado_dian(
        &self,
        track_id: &str,
    ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
        self.estado
            .contadores
            .consultar_estado_dian
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .consultas_estado_dian
            .lock()
            .unwrap()
            .push(track_id.to_owned());
        let mut cola = self.estado.estado_dian_colas.lock().unwrap();
        if cola.is_empty() {
            return Ok(None);
        }
        cola.remove(0)
    }

    async fn consultar_ultimo_documento(
        &self,
        consulta: &ConsultaUltimoDocumento,
    ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
        self.estado
            .contadores
            .consultar_ultimo_documento
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .consultas_ultimo_documento
            .lock()
            .unwrap()
            .push(consulta.clone());
        let mut cola = self.estado.ultimo_documento_colas.lock().unwrap();
        if cola.is_empty() {
            return Ok(None);
        }
        cola.remove(0)
    }

    async fn historial(&self, _: &FiltroHistorial) -> Result<PaginaHistorial, ErrorProveedor> {
        self.estado
            .contadores
            .historial
            .fetch_add(1, Ordering::SeqCst);
        clone_resultado_historial(&self.estado.historial_respuesta.lock().unwrap())
    }

    async fn consultar_motivos_correccion(
        &self,
        document_id: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
        self.estado
            .contadores
            .consultar_motivos_correccion
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .consultas_motivos_correccion
            .lock()
            .unwrap()
            .push(document_id);
        let mut cola = self.estado.motivos_correccion_colas.lock().unwrap();
        if !cola.is_empty() {
            return cola.remove(0);
        }
        let todos = motivos_correccion_default();
        Ok(match document_id {
            Some(id) => todos.into_iter().filter(|m| m.document_id == id).collect(),
            None => todos,
        })
    }

    async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
        self.estado
            .contadores
            .nit_titular
            .fetch_add(1, Ordering::SeqCst);
        if let Some(err) = self.estado.titular_error.lock().unwrap().take() {
            return Err(err);
        }
        Ok(self.estado.titular.lock().unwrap().clone())
    }
}

#[async_trait]
impl DescargaDocumentos for ProveedorFacturacionFalso {
    async fn descargar_documento(
        &self,
        _: &ReferenciaDocumento,
        tipo: TipoDocumento,
        opciones: OpcionesDescarga,
    ) -> Result<Option<Documento>, ErrorProveedor> {
        self.estado
            .contadores
            .descargar_documento
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .descargas_documento
            .lock()
            .unwrap()
            .push((tipo, opciones));
        Ok(self.estado.descargar_respuesta.lock().unwrap().clone())
    }

    async fn reenviar_correo(
        &self,
        track_id: &str,
        destinatarios: &[String],
    ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor> {
        self.estado
            .contadores
            .reenviar_correo
            .fetch_add(1, Ordering::SeqCst);
        self.estado
            .reenvios_correo
            .lock()
            .unwrap()
            .push((track_id.to_owned(), destinatarios.to_vec()));
        let mut cola = self.estado.reenviar_correo_colas.lock().unwrap();
        if cola.is_empty() {
            return Ok(Some(ResultadoReenvioCorreo {
                recipients_count: destinatarios.len(),
            }));
        }
        cola.remove(0)
    }
}

pub fn resultado_desconocido() -> ResultadoEmision {
    ResultadoEmision::Desconocida {
        codigo: "result_unknown",
        motivo: "resultado incierto",
        referencia_proveedor: None,
    }
}

pub fn resultado_rechazado(envio: &str) -> ResultadoEmision {
    ResultadoEmision::Rechazada {
        mensaje: "rechazo proveedor".to_owned(),
        referencia_proveedor: Some(envio.to_owned()),
    }
}

pub fn resultado_autorizado_default() -> ResultadoEmision {
    ResultadoEmision::Autorizada(DatosAutorizacion {
        numero: Some("FV-1".to_owned()),
        cufe: Some("cufe-prueba".to_owned()),
        referencia_proveedor: Some("ref-prueba".to_owned()),
        tiene_pdf: true,
        tiene_xml: true,
        impuestos_reportados_vacios: false,
    })
}

pub fn resultado_iva_vacio() -> ResultadoEmision {
    ResultadoEmision::Autorizada(DatosAutorizacion {
        numero: Some("FV-2".to_owned()),
        cufe: Some("cufe-2".to_owned()),
        referencia_proveedor: Some("ref-2".to_owned()),
        tiene_pdf: true,
        tiene_xml: true,
        impuestos_reportados_vacios: true,
    })
}

pub fn emitir_autorizada_sin_cufe() -> Vec<ResultadoEmision> {
    vec![ResultadoEmision::Autorizada(DatosAutorizacion {
        numero: Some("FV-SIN-CUFE".to_owned()),
        cufe: None,
        referencia_proveedor: Some("ref-incompleta".to_owned()),
        tiene_pdf: false,
        tiene_xml: false,
        impuestos_reportados_vacios: false,
    })]
}

pub fn documento_pdf() -> Documento {
    Documento {
        content_type: "application/pdf".to_owned(),
        bytes: vec![0x25, 0x50, 0x44, 0x46],
    }
}

pub fn documento_attached_xml() -> Documento {
    Documento {
        content_type: "application/xml".to_owned(),
        bytes: b"<AttachedDocument/>".to_vec(),
    }
}

pub fn documento_attached_zip() -> Documento {
    Documento {
        content_type: "application/zip".to_owned(),
        bytes: vec![0x50, 0x4B, 0x03, 0x04],
    }
}

fn clone_resultado_historial(
    valor: &Result<PaginaHistorial, ErrorProveedor>,
) -> Result<PaginaHistorial, ErrorProveedor> {
    match valor {
        Ok(p) => Ok(p.clone()),
        Err(ErrorProveedor::NoDisponible) => Err(ErrorProveedor::NoDisponible),
        Err(ErrorProveedor::RespuestaInvalida) => Err(ErrorProveedor::RespuestaInvalida),
        Err(ErrorProveedor::Limite { retry_after_secs }) => Err(ErrorProveedor::Limite {
            retry_after_secs: *retry_after_secs,
        }),
        Err(ErrorProveedor::TokenFaltante) => Err(ErrorProveedor::TokenFaltante),
        Err(ErrorProveedor::TokenInvalido) => Err(ErrorProveedor::TokenInvalido),
        Err(ErrorProveedor::ConfiguracionIncompleta(m)) => {
            Err(ErrorProveedor::ConfiguracionIncompleta(m))
        }
        Err(ErrorProveedor::SoloProduccion) => Err(ErrorProveedor::SoloProduccion),
        Err(ErrorProveedor::CorreoRechazado) => Err(ErrorProveedor::CorreoRechazado),
        Err(ErrorProveedor::Prohibido) => Err(ErrorProveedor::Prohibido),
    }
}

fn motivos_correccion_default() -> Vec<MotivoCorreccion> {
    vec![
        MotivoCorreccion {
            id: "1".to_owned(),
            document_id: 5,
            code: "1".to_owned(),
            description: "Devolución parcial de los bienes y/o no aceptación parcial del servicio"
                .to_owned(),
        },
        MotivoCorreccion {
            id: "2".to_owned(),
            document_id: 5,
            code: "2".to_owned(),
            description: "Anulación de factura electrónica".to_owned(),
        },
        MotivoCorreccion {
            id: "6".to_owned(),
            document_id: 4,
            code: "1".to_owned(),
            description: "Intereses".to_owned(),
        },
        MotivoCorreccion {
            id: "10".to_owned(),
            document_id: 94,
            code: "1".to_owned(),
            description: "Devolución parcial en documento soporte".to_owned(),
        },
        MotivoCorreccion {
            id: "14".to_owned(),
            document_id: 15,
            code: "1".to_owned(),
            description: "Anulación de documento equivalente".to_owned(),
        },
    ]
}

fn regimenes_contables_default() -> Vec<RegimenContable> {
    vec![
        RegimenContable {
            code: "48".to_owned(),
            description: "Impuesto sobre las ventas – IVA".to_owned(),
        },
        RegimenContable {
            code: "49".to_owned(),
            description: "No responsable de IVA".to_owned(),
        },
    ]
}

fn pagina_historial_vacia() -> PaginaHistorial {
    PaginaHistorial {
        items: vec![RegistroHistorial {
            provider_reference: Some("r1".to_owned()),
            number: Some("100".to_owned()),
            issue_date: Some("2026-01-01".to_owned()),
            customer_name: Some("Cliente".to_owned()),
            customer_document: Some("900".to_owned()),
            total: Some("1000.00".to_owned()),
            status: Some("authorized".to_owned()),
        }],
        page: 1,
        limit: 50,
        total: 1,
    }
}
