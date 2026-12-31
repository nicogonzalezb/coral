use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::Ambiente;
use uuid::Uuid;

use super::aprovisionamiento::{ErrorCasaSoftware, SolicitudSubcuenta, Subcuenta};
use super::errores::ErrorProveedor;
use super::tipos::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, Documento, EmisionPreparada,
    EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, FiltroHistorial, MotivoCorreccion,
    OpcionesDescarga, PaginaHistorial, ReferenciaDocumento, RegimenContable, ResultadoEmision,
    ResultadoReenvioCorreo, SolicitudEmision, SolicitudEmisionNotaCredito,
    SolicitudEmisionNotaDebito, TipoDocumento, TokenCandidato, UltimoDocumentoValido,
};

#[async_trait]
pub trait EmisorDocumentos: Send + Sync {
    async fn preparar_emision(
        &self,
        solicitud: &SolicitudEmision,
    ) -> Result<EmisionPreparada, ErrorProveedor>;

    async fn preparar_emision_nota_credito(
        &self,
        solicitud: &SolicitudEmisionNotaCredito,
    ) -> Result<EmisionPreparada, ErrorProveedor>;

    async fn preparar_emision_nota_debito(
        &self,
        solicitud: &SolicitudEmisionNotaDebito,
    ) -> Result<EmisionPreparada, ErrorProveedor>;

    async fn emitir(&self, preparada: &EmisionPreparada) -> ResultadoEmision;
}

#[async_trait]
pub trait ConsultasProveedor: Send + Sync {
    async fn consultar_estado(
        &self,
        referencia: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor>;

    async fn consultar_estado_interno(
        &self,
        consulta: &ConsultaEstadoInterno,
    ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor>;

    async fn consultar_estado_dian(
        &self,
        track_id: &str,
    ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor>;

    async fn consultar_ultimo_documento(
        &self,
        consulta: &ConsultaUltimoDocumento,
    ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor>;

    async fn historial(&self, filtro: &FiltroHistorial) -> Result<PaginaHistorial, ErrorProveedor>;

    async fn consultar_motivos_correccion(
        &self,
        document_id: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor>;

    async fn nit_titular(&self) -> Result<String, ErrorProveedor>;
}

#[async_trait]
pub trait DescargaDocumentos: Send + Sync {
    async fn descargar_documento(
        &self,
        referencia: &ReferenciaDocumento,
        tipo: TipoDocumento,
        opciones: OpcionesDescarga,
    ) -> Result<Option<Documento>, ErrorProveedor>;

    async fn reenviar_correo(
        &self,
        track_id: &str,
        destinatarios: &[String],
    ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor>;
}

#[async_trait]
pub trait AprovisionadorProveedor: Send + Sync {
    async fn buscar_subcuentas(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        nit: &str,
    ) -> Result<Vec<Subcuenta>, ErrorCasaSoftware>;

    async fn crear_subcuenta(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        solicitud: &SolicitudSubcuenta,
    ) -> Result<Uuid, ErrorCasaSoftware>;
}

pub trait ProveedorFacturacion:
    EmisorDocumentos + ConsultasProveedor + DescargaDocumentos + Send + Sync
{
}

impl<T> ProveedorFacturacion for T where
    T: EmisorDocumentos + ConsultasProveedor + DescargaDocumentos + Send + Sync
{
}

#[async_trait]
pub trait FabricaProveedor: Send + Sync {
    async fn para_empresa(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor>;

    async fn para_token(
        &self,
        candidato: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor>;

    async fn consultar_regimenes_contables(
        &self,
        ambiente: Ambiente,
    ) -> Result<Vec<RegimenContable>, ErrorProveedor>;
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::*;
    use crate::facturacion::tipos::MotivoNoEnvio;

    struct StubEmisor;

    #[async_trait]
    impl EmisorDocumentos for StubEmisor {
        async fn preparar_emision(
            &self,
            _solicitud: &SolicitudEmision,
        ) -> Result<EmisionPreparada, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn preparar_emision_nota_credito(
            &self,
            _solicitud: &SolicitudEmisionNotaCredito,
        ) -> Result<EmisionPreparada, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn preparar_emision_nota_debito(
            &self,
            _solicitud: &SolicitudEmisionNotaDebito,
        ) -> Result<EmisionPreparada, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn emitir(&self, _preparada: &EmisionPreparada) -> ResultadoEmision {
            ResultadoEmision::NoEnviada(MotivoNoEnvio::SinCupo)
        }
    }

    struct StubConsultas {
        nit: String,
    }

    #[async_trait]
    impl ConsultasProveedor for StubConsultas {
        async fn consultar_estado(
            &self,
            _referencia: &ReferenciaDocumento,
        ) -> Result<EstadoRemoto, ErrorProveedor> {
            Ok(EstadoRemoto::NoEncontrada)
        }

        async fn consultar_estado_interno(
            &self,
            _consulta: &ConsultaEstadoInterno,
        ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
            Ok(None)
        }

        async fn consultar_estado_dian(
            &self,
            _track_id: &str,
        ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
            Ok(None)
        }

        async fn consultar_ultimo_documento(
            &self,
            _consulta: &ConsultaUltimoDocumento,
        ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
            Ok(None)
        }

        async fn historial(
            &self,
            filtro: &FiltroHistorial,
        ) -> Result<PaginaHistorial, ErrorProveedor> {
            Ok(PaginaHistorial {
                items: Vec::new(),
                page: filtro.page,
                limit: filtro.limit,
                total: 0,
            })
        }

        async fn consultar_motivos_correccion(
            &self,
            _document_id: Option<i64>,
        ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
            Ok(Vec::new())
        }

        async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
            Ok(self.nit.clone())
        }
    }

    struct StubDescarga;

    #[async_trait]
    impl DescargaDocumentos for StubDescarga {
        async fn descargar_documento(
            &self,
            _referencia: &ReferenciaDocumento,
            _tipo: TipoDocumento,
            _opciones: OpcionesDescarga,
        ) -> Result<Option<Documento>, ErrorProveedor> {
            Ok(Some(Documento {
                content_type: "application/pdf".to_owned(),
                bytes: b"%PDF".to_vec(),
            }))
        }

        async fn reenviar_correo(
            &self,
            _track_id: &str,
            _destinatarios: &[String],
        ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor> {
            Ok(None)
        }
    }

    struct ProveedorCompuesto {
        nit: String,
    }

    #[async_trait]
    impl EmisorDocumentos for ProveedorCompuesto {
        async fn preparar_emision(
            &self,
            _solicitud: &SolicitudEmision,
        ) -> Result<EmisionPreparada, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn preparar_emision_nota_credito(
            &self,
            _solicitud: &SolicitudEmisionNotaCredito,
        ) -> Result<EmisionPreparada, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn preparar_emision_nota_debito(
            &self,
            _solicitud: &SolicitudEmisionNotaDebito,
        ) -> Result<EmisionPreparada, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn emitir(&self, _preparada: &EmisionPreparada) -> ResultadoEmision {
            ResultadoEmision::NoEnviada(MotivoNoEnvio::Limite)
        }
    }

    #[async_trait]
    impl ConsultasProveedor for ProveedorCompuesto {
        async fn consultar_estado(
            &self,
            _referencia: &ReferenciaDocumento,
        ) -> Result<EstadoRemoto, ErrorProveedor> {
            Ok(EstadoRemoto::EnProceso)
        }

        async fn consultar_estado_interno(
            &self,
            _consulta: &ConsultaEstadoInterno,
        ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
            Ok(None)
        }

        async fn consultar_estado_dian(
            &self,
            _track_id: &str,
        ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
            Ok(None)
        }

        async fn consultar_ultimo_documento(
            &self,
            _consulta: &ConsultaUltimoDocumento,
        ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
            Ok(None)
        }

        async fn historial(
            &self,
            filtro: &FiltroHistorial,
        ) -> Result<PaginaHistorial, ErrorProveedor> {
            Ok(PaginaHistorial {
                items: Vec::new(),
                page: filtro.page,
                limit: filtro.limit,
                total: 0,
            })
        }

        async fn consultar_motivos_correccion(
            &self,
            _document_id: Option<i64>,
        ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
            Ok(Vec::new())
        }

        async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
            Ok(self.nit.clone())
        }
    }

    #[async_trait]
    impl DescargaDocumentos for ProveedorCompuesto {
        async fn descargar_documento(
            &self,
            _referencia: &ReferenciaDocumento,
            _tipo: TipoDocumento,
            _opciones: OpcionesDescarga,
        ) -> Result<Option<Documento>, ErrorProveedor> {
            Ok(Some(Documento {
                content_type: "application/xml".to_owned(),
                bytes: b"<xml/>".to_vec(),
            }))
        }

        async fn reenviar_correo(
            &self,
            _track_id: &str,
            _destinatarios: &[String],
        ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor> {
            Ok(None)
        }
    }

    struct StubAprovisionador {
        subcuenta: Subcuenta,
        nueva_subcuenta_id: Uuid,
    }

    #[async_trait]
    impl AprovisionadorProveedor for StubAprovisionador {
        async fn buscar_subcuentas(
            &self,
            _ambiente: Ambiente,
            _empresa_id: Uuid,
            _nit: &str,
        ) -> Result<Vec<Subcuenta>, ErrorCasaSoftware> {
            Ok(vec![self.subcuenta.clone()])
        }

        async fn crear_subcuenta(
            &self,
            _ambiente: Ambiente,
            _empresa_id: Uuid,
            _solicitud: &SolicitudSubcuenta,
        ) -> Result<Uuid, ErrorCasaSoftware> {
            Ok(self.nueva_subcuenta_id)
        }
    }

    async fn buscar_subcuentas_desde_consumidor(
        aprovisionador: &(impl AprovisionadorProveedor + ?Sized),
        ambiente: Ambiente,
        empresa_id: Uuid,
        nit: &str,
    ) -> Result<Vec<Subcuenta>, ErrorCasaSoftware> {
        aprovisionador
            .buscar_subcuentas(ambiente, empresa_id, nit)
            .await
    }

    async fn crear_subcuenta_desde_consumidor(
        aprovisionador: &(impl AprovisionadorProveedor + ?Sized),
        ambiente: Ambiente,
        empresa_id: Uuid,
        solicitud: &SolicitudSubcuenta,
    ) -> Result<Uuid, ErrorCasaSoftware> {
        aprovisionador
            .crear_subcuenta(ambiente, empresa_id, solicitud)
            .await
    }

    fn aceptar_proveedor_empresa(_proveedor: &(impl ProveedorFacturacion + ?Sized)) {}

    fn aceptar_aprovisionador_plataforma(
        _aprovisionador: &(impl AprovisionadorProveedor + ?Sized),
    ) {
    }

    async fn emitir_desde_consumidor(
        emisor: &(impl EmisorDocumentos + ?Sized),
        preparada: &EmisionPreparada,
    ) -> ResultadoEmision {
        emisor.emitir(preparada).await
    }

    async fn consultar_nit_desde_consumidor(
        consultas: &(impl ConsultasProveedor + ?Sized),
    ) -> Result<String, ErrorProveedor> {
        consultas.nit_titular().await
    }

    async fn descargar_desde_consumidor(
        descarga: &(impl DescargaDocumentos + ?Sized),
        referencia: &ReferenciaDocumento,
    ) -> Result<Option<Documento>, ErrorProveedor> {
        descarga
            .descargar_documento(referencia, TipoDocumento::Pdf, OpcionesDescarga::default())
            .await
    }

    #[tokio::test]
    async fn consumidor_acotado_a_emisor_acepta_stub_solo_emisor() {
        let emisor = StubEmisor;
        let preparada =
            EmisionPreparada::para_pruebas(Uuid::new_v4(), Uuid::new_v4(), Decimal::ZERO);

        let resultado = emitir_desde_consumidor(&emisor, &preparada).await;
        assert_eq!(
            resultado,
            ResultadoEmision::NoEnviada(MotivoNoEnvio::SinCupo)
        );
    }

    #[tokio::test]
    async fn consumidor_acotado_a_consultas_acepta_stub_solo_consultas() {
        let consultas = StubConsultas {
            nit: "900123456".to_owned(),
        };

        let nit = consultar_nit_desde_consumidor(&consultas)
            .await
            .expect("nit de stub");
        assert_eq!(nit, "900123456");
    }

    #[tokio::test]
    async fn consumidor_acotado_a_descarga_acepta_stub_solo_descarga() {
        let descarga = StubDescarga;
        let referencia = ReferenciaDocumento {
            factura_id: Uuid::new_v4(),
            cufe: None,
            referencia_proveedor: None,
            numero: None,
        };

        let documento = descargar_desde_consumidor(&descarga, &referencia)
            .await
            .expect("descarga de stub")
            .expect("documento presente");
        assert_eq!(documento.content_type, "application/pdf");
        assert_eq!(documento.bytes, b"%PDF");
    }

    #[tokio::test]
    async fn implementacion_blanket_permite_usar_dyn_proveedor_en_los_tres_consumidores() {
        let proveedor: Arc<dyn ProveedorFacturacion> = Arc::new(ProveedorCompuesto {
            nit: "901987654".to_owned(),
        });
        let preparada =
            EmisionPreparada::para_pruebas(Uuid::new_v4(), Uuid::new_v4(), Decimal::ZERO);
        let referencia = ReferenciaDocumento {
            factura_id: Uuid::new_v4(),
            cufe: None,
            referencia_proveedor: None,
            numero: None,
        };

        let resultado = emitir_desde_consumidor(proveedor.as_ref(), &preparada).await;
        assert_eq!(
            resultado,
            ResultadoEmision::NoEnviada(MotivoNoEnvio::Limite)
        );

        let nit = consultar_nit_desde_consumidor(proveedor.as_ref())
            .await
            .expect("nit desde dyn proveedor");
        assert_eq!(nit, "901987654");

        let documento = descargar_desde_consumidor(proveedor.as_ref(), &referencia)
            .await
            .expect("descarga desde dyn proveedor")
            .expect("documento compuesto presente");
        assert_eq!(documento.content_type, "application/xml");
        assert_eq!(documento.bytes, b"<xml/>");
    }

    #[tokio::test]
    async fn consumidor_acotado_a_aprovisionador_acepta_stub_y_dyn_aprovisionador() {
        let subcuenta_id = Uuid::new_v4();
        let nueva_id = Uuid::new_v4();
        let empresa_id = Uuid::new_v4();
        let stub = StubAprovisionador {
            subcuenta: Subcuenta {
                uuid: subcuenta_id,
                correo: "facturacion@ejemplo.test".to_owned(),
                activa: true,
            },
            nueva_subcuenta_id: nueva_id,
        };
        let solicitud = SolicitudSubcuenta {
            nit: "900123456".to_owned(),
            razon_social: "Empresa Ficticia SAS".to_owned(),
            correo: "facturacion@ejemplo.test".to_owned(),
        };

        let encontradas = buscar_subcuentas_desde_consumidor(
            &stub,
            Ambiente::Habilitacion,
            empresa_id,
            "900123456",
        )
        .await
        .expect("busqueda desde stub");
        assert_eq!(encontradas.len(), 1);
        assert_eq!(encontradas[0].uuid, subcuenta_id);
        assert!(encontradas[0].activa);

        let creada =
            crear_subcuenta_desde_consumidor(&stub, Ambiente::Habilitacion, empresa_id, &solicitud)
                .await
                .expect("creacion desde stub");
        assert_eq!(creada, nueva_id);

        let aprovisionador: Arc<dyn AprovisionadorProveedor> = Arc::new(stub);

        let encontradas_dyn = buscar_subcuentas_desde_consumidor(
            aprovisionador.as_ref(),
            Ambiente::Produccion,
            empresa_id,
            "900123456",
        )
        .await
        .expect("busqueda desde dyn aprovisionador");
        assert_eq!(encontradas_dyn.len(), 1);
        assert_eq!(encontradas_dyn[0].uuid, subcuenta_id);

        let creada_dyn = crear_subcuenta_desde_consumidor(
            aprovisionador.as_ref(),
            Ambiente::Produccion,
            empresa_id,
            &solicitud,
        )
        .await
        .expect("creacion desde dyn aprovisionador");
        assert_eq!(creada_dyn, nueva_id);
    }

    #[tokio::test]
    async fn capacidades_de_empresa_y_plataforma_permanecen_separadas() {
        let proveedor_empresa = ProveedorCompuesto {
            nit: "900987654".to_owned(),
        };
        aceptar_proveedor_empresa(&proveedor_empresa);
        let dyn_empresa: Arc<dyn ProveedorFacturacion> = Arc::new(proveedor_empresa);
        aceptar_proveedor_empresa(dyn_empresa.as_ref());

        let aprovisionador_plataforma = StubAprovisionador {
            subcuenta: Subcuenta {
                uuid: Uuid::new_v4(),
                correo: "plataforma@ejemplo.test".to_owned(),
                activa: true,
            },
            nueva_subcuenta_id: Uuid::new_v4(),
        };
        aceptar_aprovisionador_plataforma(&aprovisionador_plataforma);
        let dyn_plataforma: Arc<dyn AprovisionadorProveedor> = Arc::new(aprovisionador_plataforma);
        aceptar_aprovisionador_plataforma(dyn_plataforma.as_ref());

        let nit = consultar_nit_desde_consumidor(dyn_empresa.as_ref())
            .await
            .expect("nit empresa");
        assert_eq!(nit, "900987654");

        let subcuentas = buscar_subcuentas_desde_consumidor(
            dyn_plataforma.as_ref(),
            Ambiente::Habilitacion,
            Uuid::new_v4(),
            "900987654",
        )
        .await
        .expect("subcuentas plataforma");
        assert_eq!(subcuentas.len(), 1);
    }
}
