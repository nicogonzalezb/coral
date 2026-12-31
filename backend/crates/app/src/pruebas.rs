use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use coral_domain::facturas::{
    Borrador, ClienteBorrador, EstadoFactura, FormaPago, ItemBorrador, IvaSolicitado, MetodoPago,
    ReferenciaFacturaAutorizada, TarifaIva, TipoOrganizacion, Totales,
};
use coral_domain::{Ambiente, MembresiaEmpresa, RolEmpresa};
use coral_infra::configuracion_emision::{
    ConfiguracionEmision, RepositorioConfiguracionEmision, ResolucionEmpresa,
};
use coral_infra::error::InfraError;
use coral_infra::facturacion::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, ConsultasProveedor, DatosAutorizacion,
    DescargaDocumentos, Documento, EmisionPreparada, EmisorDocumentos, ErrorProveedor,
    EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, FabricaProveedor, FiltroHistorial,
    MotivoCorreccion, OpcionesDescarga, PaginaHistorial, ProveedorFacturacion, ReferenciaDocumento,
    ResultadoEmision, ResultadoReenvioCorreo, SolicitudEmision, SolicitudEmisionNotaCredito,
    SolicitudEmisionNotaDebito, TipoDocumento, TokenCandidato, UltimoDocumentoValido,
};
use coral_infra::facturas::notas::{NotaRegistro, TipoNota};
use coral_infra::facturas::{
    ActualizacionEmision, FacturaRegistro, IntentoVigente, NotaCreditoRegistro, NotaDebitoRegistro,
    NuevaNotaCredito, NuevaNotaDebito, RepositorioFacturas, RepositorioNotasCredito,
    RepositorioNotasDebito, ResultadoActualizacion, ResultadoActualizacionNotaCredito,
    ResultadoActualizacionNotaDebito, ResultadoCrearNotaCredito, ResultadoCrearNotaDebito,
    ResultadoEdicion, ResultadoEdicionNotaCredito, ResultadoEdicionNotaDebito, ResultadoReserva,
    ResultadoReservaNotaCredito, ResultadoReservaNotaDebito, ResumenNotasCreditoFactura,
    ResumenNotasDebitoFactura,
};
use coral_infra::membresias::RepositorioMembresias;
use rust_decimal::Decimal;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::dependencias::{Dependencias, ESPERA_LIBERACION};
use crate::titular::{FalloTitular, VerificadorTitular};

pub const NOTAS: [TipoNota; 2] = [TipoNota::Credito, TipoNota::Debito];
pub const MOTIVO: &str = "Verificado en el portal sin registro";

pub type Bitacora = Arc<Mutex<Vec<&'static str>>>;

#[derive(Clone, Copy)]
pub enum Edicion {
    Exitosa,
    NoEditable,
    Bloqueada,
    ExcedeSaldo,
}

#[derive(Clone, Copy)]
pub enum Reserva {
    Exitosa,
    YaSolicitada,
    ClaveDistinta,
    ClaveEnOtroDocumento,
    Desactualizada,
    ExcedeSaldo,
}

pub struct Pausa {
    pub emision_iniciada: Notify,
    pub continuar: Notify,
}

pub struct ProveedorFalso {
    pub bitacora: Bitacora,
    pub emision: ResultadoEmision,
    pub remoto: Option<EstadoRemoto>,
    pub referencia_consultada: Mutex<Option<ReferenciaDocumento>>,
    pub pausa: Option<Arc<Pausa>>,
}

pub struct Escenario {
    pub empresa_id: Uuid,
    pub usuario_id: Uuid,
    pub rol: Option<RolEmpresa>,
    pub factura: FacturaRegistro,
    pub nota: NotaRegistro,
    pub config: ConfiguracionEmision,
    pub titular: Result<(), FalloTitular>,
    pub edicion: Edicion,
    pub reserva: Reserva,
    pub clave_usada: bool,
    pub admite_resultado: bool,
    pub antiguedad: Duration,
    pub proveedor: Arc<ProveedorFalso>,
    pub bitacora: Bitacora,
    pub actualizaciones: Mutex<Vec<ActualizacionEmision>>,
    pub eventos: Mutex<Vec<(String, String)>>,
    pub resultado_registrado: Arc<Notify>,
}

impl Escenario {
    pub fn nuevo(rol: RolEmpresa) -> Self {
        let empresa_id = Uuid::new_v4();
        let factura = factura(empresa_id);
        let nota = nota(empresa_id, factura.id);
        let bitacora = Bitacora::default();
        Self {
            empresa_id,
            usuario_id: Uuid::new_v4(),
            rol: Some(rol),
            factura,
            nota,
            config: configuracion(empresa_id),
            titular: Ok(()),
            edicion: Edicion::Exitosa,
            reserva: Reserva::Exitosa,
            clave_usada: false,
            admite_resultado: true,
            antiguedad: ESPERA_LIBERACION,
            proveedor: Arc::new(ProveedorFalso {
                bitacora: bitacora.clone(),
                emision: ResultadoEmision::Autorizada(autorizacion()),
                remoto: Some(EstadoRemoto::NoEncontrada),
                referencia_consultada: Mutex::new(None),
                pausa: None,
            }),
            bitacora,
            actualizaciones: Mutex::new(Vec::new()),
            eventos: Mutex::new(Vec::new()),
            resultado_registrado: Arc::new(Notify::new()),
        }
    }

    pub fn proveedor_mut(&mut self) -> &mut ProveedorFalso {
        Arc::get_mut(&mut self.proveedor).expect("proveedor sin compartir")
    }

    pub fn activar(self) -> (Arc<Self>, Dependencias) {
        let escenario = Arc::new(self);
        let deps = Dependencias {
            membresias: escenario.clone(),
            facturas: escenario.clone(),
            notas_credito: escenario.clone(),
            notas_debito: escenario.clone(),
            fabrica_proveedor: escenario.clone(),
            configuracion_emision: escenario.clone(),
            verificador_titular: escenario.clone(),
            espera_liberacion: ESPERA_LIBERACION,
        };
        (escenario, deps)
    }

    pub fn llamadas(&self) -> Vec<&'static str> {
        self.bitacora.lock().expect("bitacora").clone()
    }

    pub fn actualizacion(&self) -> ActualizacionEmision {
        let actualizaciones = self.actualizaciones.lock().expect("actualizaciones");
        assert_eq!(actualizaciones.len(), 1);
        actualizaciones[0].clone()
    }

    pub fn detalles_de_eventos(&self) -> Vec<String> {
        let eventos = self.eventos.lock().expect("eventos");
        eventos.iter().map(|(_, detalle)| detalle.clone()).collect()
    }

    fn anotar(&self, llamada: &'static str) {
        self.bitacora.lock().expect("bitacora").push(llamada);
    }

    fn anotar_en_empresa(&self, llamada: &'static str, empresa_id: Uuid, usuario_id: Uuid) {
        assert_eq!(empresa_id, self.empresa_id);
        assert_eq!(usuario_id, self.usuario_id);
        self.anotar(llamada);
    }

    fn intento(&self) -> IntentoVigente {
        IntentoVigente {
            es_reenvio: false,
            antiguedad: self.antiguedad,
        }
    }

    fn guardar_evento(&self, evento: &str, detalle: &str) {
        let mut eventos = self.eventos.lock().expect("eventos");
        eventos.push((evento.to_owned(), detalle.to_owned()));
    }

    fn guardar_actualizacion(&self, actualizacion: &ActualizacionEmision) {
        let mut actualizaciones = self.actualizaciones.lock().expect("actualizaciones");
        actualizaciones.push(actualizacion.clone());
        self.resultado_registrado.notify_one();
    }

    fn factura_reservada(&self, clave: &str) -> Box<FacturaRegistro> {
        Box::new(FacturaRegistro {
            estado: EstadoFactura::Submitting,
            clave_idempotencia: Some(clave.to_owned()),
            ..self.factura.clone()
        })
    }

    fn nota_reservada(&self, clave: &str) -> NotaRegistro {
        NotaRegistro {
            estado: EstadoFactura::Submitting,
            clave_idempotencia: Some(clave.to_owned()),
            ..self.nota.clone()
        }
    }

    fn nota_actualizada(&self, actualizacion: &ActualizacionEmision) -> NotaRegistro {
        NotaRegistro {
            estado: actualizacion.estado,
            numero_proveedor: actualizacion.numero.clone(),
            referencia_proveedor: actualizacion.clave_documento_dian.clone(),
            envio_proveedor_uuid: actualizacion.envio_proveedor_uuid.clone(),
            ..self.nota.clone()
        }
    }

    fn nota_liberada(&self) -> NotaRegistro {
        NotaRegistro {
            estado: EstadoFactura::Draft,
            contenido_bloqueado: true,
            ..self.nota.clone()
        }
    }
}

pub fn borrador() -> Borrador {
    Borrador {
        issue_date: "2026-03-15".to_owned(),
        due_date: Some("2026-04-15".to_owned()),
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "NIT".to_owned(),
            document_number: "900123456".to_owned(),
            name: "Cliente Ficticio SAS".to_owned(),
            email: "cliente@ejemplo.test".to_owned(),
            address: "Calle 10 # 20-30".to_owned(),
            city: "Bogota".to_owned(),
            phone: "3001234567".to_owned(),
            dv: "7".to_owned(),
            type_organization: TipoOrganizacion::Company,
        },
        items: vec![ItemBorrador {
            description: "Servicio de consultoria".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "100000".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: IvaSolicitado::Permitido(TarifaIva::Diecinueve),
        }],
        notes: "Ajuste de prueba".to_owned(),
    }
}

pub fn borrador_invalido() -> Borrador {
    Borrador {
        items: Vec::new(),
        ..borrador()
    }
}

pub fn totales() -> Totales {
    Totales {
        subtotal: Decimal::from(100_000),
        descuento: Decimal::ZERO,
        impuesto: Decimal::from(19_000),
        total: Decimal::from(119_000),
    }
}

pub fn autorizacion() -> DatosAutorizacion {
    DatosAutorizacion {
        numero: Some("DOC-1".to_owned()),
        cufe: Some("CLAVE-DIAN-1".to_owned()),
        referencia_proveedor: Some("ENVIO-1".to_owned()),
        tiene_pdf: true,
        tiene_xml: true,
        impuestos_reportados_vacios: false,
    }
}

fn fecha() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-03-15T12:00:00Z")
        .expect("fecha")
        .with_timezone(&Utc)
}

fn factura(empresa_id: Uuid) -> FacturaRegistro {
    FacturaRegistro {
        id: Uuid::new_v4(),
        empresa_id,
        estado: EstadoFactura::Draft,
        numero: None,
        payload: borrador(),
        totales: totales(),
        clave_idempotencia: None,
        referencia_proveedor: None,
        cufe: None,
        mensaje_proveedor: None,
        tiene_pdf: false,
        tiene_xml: false,
        created_at: fecha(),
        updated_at: fecha(),
        created_by: Uuid::new_v4(),
        contenido_bloqueado: false,
        codigo_resultado: None,
        errores_validacion: Vec::new(),
    }
}

fn nota(empresa_id: Uuid, factura_id: Uuid) -> NotaRegistro {
    NotaRegistro {
        id: Uuid::new_v4(),
        empresa_id,
        factura_id,
        estado: EstadoFactura::Draft,
        motivo_correccion_id: "2".to_owned(),
        observaciones: None,
        borrador: borrador(),
        totales: totales(),
        clave_idempotencia: None,
        contenido_bloqueado: false,
        intento_actual: 1,
        referencia_proveedor: None,
        numero_proveedor: None,
        envio_proveedor_uuid: None,
        mensaje_proveedor: None,
        codigo_resultado: None,
        errores_validacion: Vec::new(),
        tiene_pdf: false,
        tiene_xml: false,
        emitida_en: None,
        created_by: Uuid::new_v4(),
        created_at: fecha(),
        updated_at: fecha(),
    }
}

fn configuracion(empresa_id: Uuid) -> ConfiguracionEmision {
    ConfiguracionEmision {
        empresa_id,
        nit: "900123456".to_owned(),
        dv: "7".to_owned(),
        razon_social: "Empresa Demo SAS".to_owned(),
        ambiente: Ambiente::Habilitacion,
        matias_client_uuid: None,
        resolucion: Some(ResolucionEmpresa {
            numero: "18760000001".to_owned(),
            prefijo: "SETT".to_owned(),
            rango_desde: 1,
            rango_hasta: 5000,
            fecha_desde: NaiveDate::from_ymd_opt(2025, 1, 1).expect("fecha"),
            fecha_hasta: NaiveDate::from_ymd_opt(2027, 12, 31).expect("fecha"),
        }),
        resolucion_nota_credito: None,
        resolucion_nota_debito: None,
        tiene_token_matias: true,
        modo_casa_software: false,
        casa_software_disponible: false,
    }
}

#[async_trait]
impl RepositorioMembresias for Escenario {
    async fn listar_por_usuario(&self, _: Uuid) -> Result<Vec<MembresiaEmpresa>, InfraError> {
        Ok(Vec::new())
    }

    async fn rol_en_empresa(
        &self,
        usuario_id: Uuid,
        empresa_id: Uuid,
    ) -> Result<Option<RolEmpresa>, InfraError> {
        self.anotar_en_empresa("rol", empresa_id, usuario_id);
        Ok(self.rol)
    }
}

#[async_trait]
impl RepositorioConfiguracionEmision for Escenario {
    async fn cargar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Option<ConfiguracionEmision>, InfraError> {
        self.anotar_en_empresa("configuracion", empresa_id, usuario_id);
        Ok(Some(self.config.clone()))
    }
}

#[async_trait]
impl VerificadorTitular for Escenario {
    async fn verificar(
        &self,
        _: &dyn ProveedorFacturacion,
        empresa_id: Uuid,
        nit_empresa: &str,
    ) -> Result<(), FalloTitular> {
        assert_eq!(empresa_id, self.empresa_id);
        assert_eq!(nit_empresa, self.config.nit);
        self.anotar("titular");
        self.titular
    }
}

#[async_trait]
impl FabricaProveedor for Escenario {
    async fn consultar_regimenes_contables(
        &self,
        _ambiente: coral_domain::Ambiente,
    ) -> Result<
        Vec<coral_infra::facturacion::RegimenContable>,
        coral_infra::facturacion::ErrorProveedor,
    > {
        Ok(Vec::new())
    }
    async fn para_empresa(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        self.anotar_en_empresa("proveedor", empresa_id, usuario_id);
        Ok(self.proveedor.clone())
    }

    async fn para_token(
        &self,
        _: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        Err(ErrorProveedor::NoDisponible)
    }
}

#[async_trait]
impl RepositorioFacturas for Escenario {
    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<FacturaRegistro, InfraError> {
        self.anotar_en_empresa("crear", empresa_id, usuario_id);
        Ok(FacturaRegistro {
            payload: borrador.clone(),
            totales: totales.clone(),
            ..self.factura.clone()
        })
    }

    async fn listar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<FacturaRegistro>, InfraError> {
        self.anotar_en_empresa("listar", empresa_id, usuario_id);
        assert_eq!((limit, offset), (20, 40));
        Ok(vec![self.factura.clone()])
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<FacturaRegistro>, InfraError> {
        self.anotar_en_empresa("obtener_factura", empresa_id, usuario_id);
        Ok(Some(self.factura.clone()).filter(|factura| factura.id == factura_id))
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<ResultadoEdicion, InfraError> {
        self.anotar_en_empresa("reemplazar", empresa_id, usuario_id);
        Ok(match self.edicion {
            Edicion::Exitosa => ResultadoEdicion::Actualizada(Box::new(FacturaRegistro {
                payload: borrador.clone(),
                totales: totales.clone(),
                ..self.factura.clone()
            })),
            Edicion::NoEditable => ResultadoEdicion::NoEditable,
            Edicion::Bloqueada => ResultadoEdicion::ContenidoBloqueado,
            Edicion::ExcedeSaldo => ResultadoEdicion::NoEncontrada,
        })
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReserva, InfraError> {
        self.anotar_en_empresa("reservar", empresa_id, usuario_id);
        assert_eq!(updated_at_esperado, self.factura.updated_at);
        Ok(match self.reserva {
            Reserva::Exitosa => ResultadoReserva::Reservada(self.factura_reservada(clave)),
            Reserva::YaSolicitada => ResultadoReserva::YaSolicitada(self.factura_reservada(clave)),
            Reserva::ClaveDistinta => ResultadoReserva::Conflicto,
            Reserva::ClaveEnOtroDocumento => ResultadoReserva::ClaveEnOtraFactura,
            Reserva::Desactualizada => ResultadoReserva::Desactualizada,
            Reserva::ExcedeSaldo => ResultadoReserva::NoEncontrada,
        })
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacion, InfraError> {
        self.anotar_en_empresa("registrar", empresa_id, usuario_id);
        self.guardar_actualizacion(actualizacion);
        if !self.admite_resultado {
            return Ok(ResultadoActualizacion::EstadoNoAdmitido);
        }
        Ok(ResultadoActualizacion::Actualizada(Box::new(
            FacturaRegistro {
                estado: actualizacion.estado,
                numero: actualizacion.numero.clone(),
                cufe: actualizacion.clave_documento_dian.clone(),
                referencia_proveedor: actualizacion.envio_proveedor_uuid.clone(),
                ..self.factura.clone()
            },
        )))
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        self.anotar_en_empresa("evento", empresa_id, usuario_id);
        self.guardar_evento(evento, detalle);
        Ok(())
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
        _: &str,
    ) -> Result<bool, InfraError> {
        self.anotar_en_empresa("clave_usada", empresa_id, usuario_id);
        Ok(self.clave_usada)
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        self.anotar_en_empresa("intento", empresa_id, usuario_id);
        Ok(Some(self.intento()))
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        _: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacion, InfraError> {
        self.anotar_en_empresa("liberar", empresa_id, usuario_id);
        assert_eq!(clave_esperada, self.factura.clave_idempotencia.as_deref());
        assert_eq!(motivo, MOTIVO);
        Ok(ResultadoActualizacion::Actualizada(Box::new(
            FacturaRegistro {
                estado: EstadoFactura::Draft,
                contenido_bloqueado: true,
                ..self.factura.clone()
            },
        )))
    }
}

macro_rules! implementar_repositorio_notas {
    (
        $repositorio:ident, $registro:ident, $resumen:ident, $nueva:ident, $crear:ident,
        $edicion:ident, $reserva:ident, $actualizacion:ident, $acumulado:ident,
        { $($saldo:ident: $valor:expr),* },
        $crear_sin_saldo:expr, $edicion_sin_saldo:expr, $reserva_sin_saldo:expr
    ) => {
        #[async_trait]
        impl $repositorio for Escenario {
            async fn listar_por_factura(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                factura_id: Uuid,
            ) -> Result<Option<$resumen>, InfraError> {
                self.anotar_en_empresa("listar", empresa_id, usuario_id);
                Ok(Some($resumen {
                    invoice_total: Decimal::from(500_000),
                    $acumulado: Decimal::from(119_000),
                    items: vec![self.nota.clone().into()],
                    $($saldo: $valor),*
                })
                .filter(|_| factura_id == self.nota.factura_id))
            }

            async fn crear_borrador(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                nueva: &$nueva,
            ) -> Result<$crear, InfraError> {
                self.anotar_en_empresa("crear", empresa_id, usuario_id);
                assert_eq!(nueva.totales, totales());
                Ok(match self.edicion {
                    Edicion::ExcedeSaldo => $crear_sin_saldo,
                    Edicion::Exitosa => $crear::Creada(Box::new(self.nota.clone().into())),
                    _ => $crear::FacturaNoAutorizada,
                })
            }

            async fn obtener(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                nota_id: Uuid,
            ) -> Result<Option<$registro>, InfraError> {
                self.anotar_en_empresa("obtener_nota", empresa_id, usuario_id);
                Ok(Some(self.nota.clone())
                    .filter(|nota| nota.id == nota_id)
                    .map(Into::into))
            }

            async fn reemplazar_borrador(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                _: &$nueva,
            ) -> Result<$edicion, InfraError> {
                self.anotar_en_empresa("reemplazar", empresa_id, usuario_id);
                Ok(match self.edicion {
                    Edicion::Exitosa => $edicion::Actualizada(Box::new(self.nota.clone().into())),
                    Edicion::NoEditable => $edicion::NoEditable,
                    Edicion::Bloqueada => $edicion::ContenidoBloqueado,
                    Edicion::ExcedeSaldo => $edicion_sin_saldo,
                })
            }

            async fn reservar_emision(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                clave: &str,
                updated_at_esperado: DateTime<Utc>,
            ) -> Result<$reserva, InfraError> {
                self.anotar_en_empresa("reservar", empresa_id, usuario_id);
                assert_eq!(updated_at_esperado, self.nota.updated_at);
                let nota = Box::new(self.nota_reservada(clave).into());
                Ok(match self.reserva {
                    Reserva::Exitosa => $reserva::Reservada {
                        nota,
                        referencia_factura: ReferenciaFacturaAutorizada {
                            numero: "SETT100".to_owned(),
                            fecha: "2026-03-15".to_owned(),
                            cufe: "CUFE-FACTURA".to_owned(),
                        },
                    },
                    Reserva::YaSolicitada => $reserva::YaSolicitada(nota),
                    Reserva::ClaveDistinta => $reserva::Conflicto,
                    Reserva::ClaveEnOtroDocumento => $reserva::ClaveEnOtraNota,
                    Reserva::Desactualizada => $reserva::Desactualizada,
                    Reserva::ExcedeSaldo => $reserva_sin_saldo,
                })
            }

            async fn registrar_resultado_emision(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                actualizacion: &ActualizacionEmision,
            ) -> Result<$actualizacion, InfraError> {
                self.anotar_en_empresa("registrar", empresa_id, usuario_id);
                self.guardar_actualizacion(actualizacion);
                if !self.admite_resultado {
                    return Ok($actualizacion::EstadoNoAdmitido);
                }
                let nota = self.nota_actualizada(actualizacion);
                Ok($actualizacion::Actualizada(Box::new(nota.into())))
            }

            async fn registrar_evento(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                evento: &str,
                detalle: &str,
            ) -> Result<(), InfraError> {
                self.anotar_en_empresa("evento", empresa_id, usuario_id);
                self.guardar_evento(evento, detalle);
                Ok(())
            }

            async fn clave_ya_usada(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                _: &str,
            ) -> Result<bool, InfraError> {
                self.anotar_en_empresa("clave_usada", empresa_id, usuario_id);
                Ok(self.clave_usada)
            }

            async fn intento_vigente(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
            ) -> Result<Option<IntentoVigente>, InfraError> {
                self.anotar_en_empresa("intento", empresa_id, usuario_id);
                Ok(Some(self.intento()))
            }

            async fn liberar_por_administrador(
                &self,
                empresa_id: Uuid,
                usuario_id: Uuid,
                _: Uuid,
                clave_esperada: Option<&str>,
                motivo: &str,
            ) -> Result<$actualizacion, InfraError> {
                self.anotar_en_empresa("liberar", empresa_id, usuario_id);
                assert_eq!(clave_esperada, self.nota.clave_idempotencia.as_deref());
                assert_eq!(motivo, MOTIVO);
                Ok($actualizacion::Actualizada(Box::new(self.nota_liberada().into())))
            }
        }
    };
}

implementar_repositorio_notas!(
    RepositorioNotasCredito,
    NotaCreditoRegistro,
    ResumenNotasCreditoFactura,
    NuevaNotaCredito,
    ResultadoCrearNotaCredito,
    ResultadoEdicionNotaCredito,
    ResultadoReservaNotaCredito,
    ResultadoActualizacionNotaCredito,
    credited_total,
    { available_balance: Decimal::from(381_000) },
    ResultadoCrearNotaCredito::ExcedeSaldoDisponible {
        total_factura: Decimal::from(500_000),
        total_acreditado: Decimal::from(450_000),
        saldo_disponible: Decimal::from(50_000),
    },
    ResultadoEdicionNotaCredito::ExcedeSaldoDisponible {
        total_factura: Decimal::from(500_000),
        total_acreditado: Decimal::from(450_000),
        saldo_disponible: Decimal::from(50_000),
    },
    ResultadoReservaNotaCredito::ExcedeSaldoDisponible {
        total_factura: Decimal::from(500_000),
        total_acreditado: Decimal::from(450_000),
        saldo_disponible: Decimal::from(50_000),
    }
);

implementar_repositorio_notas!(
    RepositorioNotasDebito,
    NotaDebitoRegistro,
    ResumenNotasDebitoFactura,
    NuevaNotaDebito,
    ResultadoCrearNotaDebito,
    ResultadoEdicionNotaDebito,
    ResultadoReservaNotaDebito,
    ResultadoActualizacionNotaDebito,
    debited_total,
    {},
    ResultadoCrearNotaDebito::TotalNoPositivo,
    ResultadoEdicionNotaDebito::TotalNoPositivo,
    ResultadoReservaNotaDebito::NoEncontrada
);

impl ProveedorFalso {
    fn anotar(&self, llamada: &'static str) {
        self.bitacora.lock().expect("bitacora").push(llamada);
    }
}

#[async_trait]
impl EmisorDocumentos for ProveedorFalso {
    async fn preparar_emision(
        &self,
        solicitud: &SolicitudEmision,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        self.anotar("preparar");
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
        self.anotar("preparar");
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
        self.anotar("preparar");
        Ok(EmisionPreparada::para_pruebas_nota_debito(
            solicitud.nota_debito_id,
            solicitud.empresa_id,
            solicitud.totales.impuesto,
        ))
    }

    async fn emitir(&self, _: &EmisionPreparada) -> ResultadoEmision {
        self.anotar("emitir");
        if let Some(pausa) = &self.pausa {
            pausa.emision_iniciada.notify_one();
            pausa.continuar.notified().await;
        }
        self.emision.clone()
    }
}

#[async_trait]
impl ConsultasProveedor for ProveedorFalso {
    async fn consultar_estado(
        &self,
        referencia: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor> {
        self.anotar("consultar");
        *self.referencia_consultada.lock().expect("referencia") = Some(referencia.clone());
        self.remoto.clone().ok_or(ErrorProveedor::NoDisponible)
    }

    async fn consultar_estado_interno(
        &self,
        _: &ConsultaEstadoInterno,
    ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
        Ok(None)
    }

    async fn consultar_estado_dian(
        &self,
        _: &str,
    ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
        Ok(None)
    }

    async fn consultar_ultimo_documento(
        &self,
        _: &ConsultaUltimoDocumento,
    ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
        Ok(None)
    }

    async fn historial(&self, _: &FiltroHistorial) -> Result<PaginaHistorial, ErrorProveedor> {
        Err(ErrorProveedor::NoDisponible)
    }

    async fn consultar_motivos_correccion(
        &self,
        _: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
        Ok(Vec::new())
    }

    async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
        Err(ErrorProveedor::NoDisponible)
    }
}

#[async_trait]
impl DescargaDocumentos for ProveedorFalso {
    async fn descargar_documento(
        &self,
        _: &ReferenciaDocumento,
        _: TipoDocumento,
        _: OpcionesDescarga,
    ) -> Result<Option<Documento>, ErrorProveedor> {
        Ok(None)
    }

    async fn reenviar_correo(
        &self,
        _: &str,
        _: &[String],
    ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor> {
        Ok(None)
    }
}
