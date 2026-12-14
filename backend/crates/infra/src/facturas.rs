use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use coral_domain::facturas::{Borrador, EstadoFactura, Totales};
use coral_domain::{ContextoTenant, DomainError};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::administracion::registrar_liberacion_en_auditoria;
use crate::db::{compartir_bloqueo_de_emision, iniciar_tx_tenant};
use crate::error::InfraError;

const COLS_FACTURA: &str =
    "id, empresa_id, estado, numero, payload, subtotal, descuento, impuesto, total,
    clave_idempotencia, referencia_proveedor, cufe, mensaje_proveedor, tiene_pdf, tiene_xml,
    created_at, updated_at, created_by, contenido_bloqueado, codigo_resultado, detalle_validacion";
const SEL_FACTURA: &str =
    "f.id, f.empresa_id, f.estado, f.numero, f.payload, f.subtotal, f.descuento,
    f.impuesto, f.total, f.clave_idempotencia, f.referencia_proveedor, f.cufe, f.mensaje_proveedor,
    f.tiene_pdf, f.tiene_xml, f.created_at, f.updated_at, f.created_by, f.contenido_bloqueado,
    f.codigo_resultado, f.detalle_validacion";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacturaRegistro {
    pub id: Uuid,
    pub empresa_id: Uuid,
    pub estado: EstadoFactura,
    pub numero: Option<String>,
    pub payload: Borrador,
    pub totales: Totales,
    pub clave_idempotencia: Option<String>,
    pub referencia_proveedor: Option<String>,
    pub cufe: Option<String>,
    pub mensaje_proveedor: Option<String>,
    pub tiene_pdf: bool,
    pub tiene_xml: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: Uuid,
    pub contenido_bloqueado: bool,
    pub codigo_resultado: Option<String>,
    pub errores_validacion: Vec<String>,
}

impl FacturaRegistro {
    pub fn admite_conciliacion(&self) -> bool {
        self.estado.admite_conciliacion() || self.esta_liberada()
    }

    pub fn esta_liberada(&self) -> bool {
        self.estado == EstadoFactura::Draft && self.contenido_bloqueado
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEdicion {
    Actualizada(Box<FacturaRegistro>),
    NoEncontrada,
    NoEditable,
    ContenidoBloqueado,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoReserva {
    Reservada(Box<FacturaRegistro>),
    YaSolicitada(Box<FacturaRegistro>),
    NoEncontrada,
    Conflicto,
    ClaveEnOtraFactura,
    Desactualizada,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActualizacionEmision {
    pub estado: EstadoFactura,
    pub numero: Option<String>,
    pub cufe: Option<String>,
    pub referencia_proveedor: Option<String>,
    pub mensaje_proveedor: Option<String>,
    pub tiene_pdf: Option<bool>,
    pub tiene_xml: Option<bool>,
    pub evento: String,
    pub detalle: String,
    pub codigo: Option<&'static str>,
    pub errores_validacion: Vec<String>,
    pub clave_intento: Option<String>,
    pub modo: ModoResultado,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoResultado {
    Aplicar,
    RestaurarEstadoPrevio,
    Liberar,
}

impl ActualizacionEmision {
    pub fn nueva(estado: EstadoFactura, evento: &str, detalle: &str) -> Self {
        Self {
            estado,
            numero: None,
            cufe: None,
            referencia_proveedor: None,
            mensaje_proveedor: None,
            tiene_pdf: None,
            tiene_xml: None,
            evento: evento.to_owned(),
            detalle: detalle.to_owned(),
            codigo: None,
            errores_validacion: Vec::new(),
            clave_intento: None,
            modo: ModoResultado::Aplicar,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntentoVigente {
    pub es_reenvio: bool,
    pub antiguedad: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoActualizacion {
    Actualizada(Box<FacturaRegistro>),
    NoEncontrada,
    EstadoNoAdmitido,
}

#[async_trait]
pub trait RepositorioFacturas: Send + Sync {
    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<FacturaRegistro, InfraError>;

    async fn listar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<FacturaRegistro>, InfraError>;

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<FacturaRegistro>, InfraError>;

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<ResultadoEdicion, InfraError>;

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReserva, InfraError>;

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacion, InfraError>;

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError>;

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError>;

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError>;

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacion, InfraError>;
}

#[derive(Clone)]
pub struct RepositorioFacturasPostgres {
    pool: PgPool,
}

impl RepositorioFacturasPostgres {
    pub fn nuevo(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RepositorioFacturas for RepositorioFacturasPostgres {
    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<FacturaRegistro, InfraError> {
        let payload = serializar_borrador("crear_borrador", empresa_id, None, borrador)?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let registro =
            insertar_borrador_tx(&mut tx, empresa_id, usuario_id, payload, totales).await?;
        insertar_evento_borrador_creado(&mut tx, empresa_id, registro.id).await?;
        tx.commit().await.map_err(log_db(
            "crear_borrador_commit",
            empresa_id,
            Some(registro.id),
        ))?;
        log_crear_borrador(empresa_id, registro.id);
        Ok(registro)
    }

    async fn listar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<FacturaRegistro>, InfraError> {
        validar_paginacion_lista(limit, offset)?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let filas = consultar_lista_tx(&mut tx, empresa_id, limit, offset).await?;
        tx.commit()
            .await
            .map_err(log_db("listar_commit", empresa_id, None))?;
        let lista = mapear_filas_facturas(filas)?;
        log_listar(empresa_id, lista.len());
        Ok(lista)
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<FacturaRegistro>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let fila = sqlx::query(&format!(
            "SELECT {SEL_FACTURA} FROM facturas f WHERE f.id = $1 AND f.empresa_id = $2"
        ))
        .bind(factura_id)
        .bind(empresa_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(log_db("obtener", empresa_id, Some(factura_id)))?;
        tx.commit()
            .await
            .map_err(log_db("obtener_commit", empresa_id, Some(factura_id)))?;
        let registro = fila.map(|f| mapear_factura(&f)).transpose()?;
        log_obtener(empresa_id, factura_id, registro.is_some());
        Ok(registro)
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<ResultadoEdicion, InfraError> {
        let payload = serializar_borrador(
            "reemplazar_borrador",
            empresa_id,
            Some(factura_id),
            borrador,
        )?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            reemplazar_borrador_tx(&mut tx, empresa_id, factura_id, payload, totales).await?;
        tx.commit().await.map_err(log_db(
            "reemplazar_borrador_commit",
            empresa_id,
            Some(factura_id),
        ))?;
        log_edicion("reemplazar_borrador", empresa_id, factura_id, &resultado);
        Ok(resultado)
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReserva, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            reservar_emision_tx(&mut tx, empresa_id, factura_id, clave, updated_at_esperado)
                .await?;
        cerrar_tx_reserva(tx, empresa_id, factura_id, &resultado).await?;
        log_reserva("reservar_emision", empresa_id, factura_id, &resultado);
        Ok(resultado)
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacion, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            registrar_resultado_tx(&mut tx, empresa_id, factura_id, actualizacion).await?;
        tx.commit().await.map_err(log_db(
            "registrar_resultado_emision_commit",
            empresa_id,
            Some(factura_id),
        ))?;
        log_actualizacion(
            "registrar_resultado_emision",
            empresa_id,
            factura_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        bloqueo_compartido(&mut tx, empresa_id, factura_id).await?;
        insertar_evento(&mut tx, empresa_id, factura_id, evento, detalle).await?;
        tx.commit().await.map_err(log_db(
            "registrar_evento_commit",
            empresa_id,
            Some(factura_id),
        ))?;
        tracing::info!(
            operacion = "registrar_evento",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            evento = evento,
            "evento de factura registrado"
        );
        Ok(())
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let factura_de_la_clave = factura_de_clave(&mut tx, empresa_id, clave).await?;
        tx.commit().await.map_err(log_db(
            "clave_ya_usada_commit",
            empresa_id,
            Some(factura_id),
        ))?;
        Ok(factura_de_la_clave == Some(factura_id))
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let intento = leer_intento_vigente(&mut tx, empresa_id, factura_id).await?;
        tx.commit().await.map_err(log_db(
            "intento_vigente_commit",
            empresa_id,
            Some(factura_id),
        ))?;
        Ok(intento)
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacion, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let liberacion = Liberacion {
            empresa_id,
            usuario_id,
            factura_id,
            clave_esperada,
            motivo,
        };
        let resultado = liberar_tx(&mut tx, liberacion).await?;
        tx.commit().await.map_err(log_db(
            "liberar_factura_commit",
            empresa_id,
            Some(factura_id),
        ))?;
        log_actualizacion("liberar_factura", empresa_id, factura_id, &resultado);
        Ok(resultado)
    }
}

async fn bloqueo_compartido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<(), InfraError> {
    compartir_bloqueo_de_emision(tx, empresa_id)
        .await
        .map_err(log_db("bloqueo_emision", empresa_id, Some(factura_id)))
}

async fn factura_de_clave(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    clave: &str,
) -> Result<Option<Uuid>, InfraError> {
    sqlx::query_scalar(
        "SELECT factura_id FROM facturas_intentos
         WHERE empresa_id = $1 AND clave_idempotencia = $2
         UNION
         SELECT id FROM facturas WHERE empresa_id = $1 AND clave_idempotencia = $2
         LIMIT 1",
    )
    .bind(empresa_id)
    .bind(clave)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("factura_de_clave", empresa_id, None))
}

async fn leer_intento_vigente(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<IntentoVigente>, InfraError> {
    let fila = sqlx::query(
        "SELECT COALESCE(i.metodo = 'patch', f.referencia_proveedor IS NOT NULL) AS es_reenvio,
            GREATEST(EXTRACT(EPOCH FROM now() - COALESCE(i.created_at, f.updated_at)), 0)::bigint AS segundos
         FROM facturas f
         LEFT JOIN facturas_intentos i ON i.empresa_id = f.empresa_id AND i.factura_id = f.id
            AND i.clave_idempotencia = f.clave_idempotencia
         WHERE f.id = $1 AND f.empresa_id = $2",
    )
    .bind(factura_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("intento_vigente", empresa_id, Some(factura_id)))?;
    fila.map(|fila| {
        let segundos: i64 = fila.try_get("segundos")?;
        Ok(IntentoVigente {
            es_reenvio: fila.try_get("es_reenvio")?,
            antiguedad: Duration::from_secs(u64::try_from(segundos).unwrap_or_default()),
        })
    })
    .transpose()
}

struct Liberacion<'a> {
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    clave_esperada: Option<&'a str>,
    motivo: &'a str,
}

const MENSAJE_LIBERADA: &str =
    "Un administrador liberó esta factura. Reenvíala sin cambios o concíliala de nuevo.";

async fn liberar_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: Liberacion<'_>,
) -> Result<ResultadoActualizacion, InfraError> {
    let Liberacion {
        empresa_id,
        factura_id,
        ..
    } = liberacion;
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let Some(actual) = bloquear_factura(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoActualizacion::NoEncontrada);
    };
    if !actual.estado.admite_conciliacion()
        || actual.clave_idempotencia.as_deref() != liberacion.clave_esperada
    {
        return Ok(ResultadoActualizacion::EstadoNoAdmitido);
    }
    let fila = sqlx::query(&format!(
        "UPDATE facturas f SET estado = 'draft', contenido_bloqueado = TRUE,
         codigo_resultado = 'released_by_admin', mensaje_proveedor = $3, detalle_validacion = NULL
         WHERE f.id = $1 AND f.empresa_id = $2 RETURNING {COLS_FACTURA}"
    ))
    .bind(factura_id)
    .bind(empresa_id)
    .bind(MENSAJE_LIBERADA)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db("liberar_factura", empresa_id, Some(factura_id)))?;
    registrar_rastro_de_liberacion(tx, &liberacion, actual.estado).await?;
    Ok(ResultadoActualizacion::Actualizada(Box::new(
        mapear_factura(&fila)?,
    )))
}

async fn registrar_rastro_de_liberacion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: &Liberacion<'_>,
    anterior: EstadoFactura,
) -> Result<(), InfraError> {
    let detalle = format!(
        "estado anterior {}; estado nuevo draft; motivo: {}",
        anterior.as_str(),
        liberacion.motivo
    );
    insertar_evento(
        tx,
        liberacion.empresa_id,
        liberacion.factura_id,
        "liberacion_administrativa",
        &detalle,
    )
    .await?;
    let registro = serde_json::json!({
        "factura_id": liberacion.factura_id,
        "motivo": liberacion.motivo,
        "estado_anterior": anterior.as_str(),
        "estado_nuevo": EstadoFactura::Draft.as_str(),
    });
    registrar_liberacion_en_auditoria(tx, liberacion.empresa_id, liberacion.usuario_id, registro)
        .await
        .map_err(log_db(
            "auditar_liberacion",
            liberacion.empresa_id,
            Some(liberacion.factura_id),
        ))
}

async fn cerrar_tx_reserva(
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoReserva,
) -> Result<(), InfraError> {
    match resultado {
        ResultadoReserva::Reservada(_) | ResultadoReserva::YaSolicitada(_) => {
            tx.commit().await.map_err(log_db(
                "reservar_emision_commit",
                empresa_id,
                Some(factura_id),
            ))
        }
        ResultadoReserva::NoEncontrada
        | ResultadoReserva::Conflicto
        | ResultadoReserva::ClaveEnOtraFactura
        | ResultadoReserva::Desactualizada => tx.rollback().await.map_err(log_db(
            "reservar_emision_rollback",
            empresa_id,
            Some(factura_id),
        )),
    }
}

async fn tx_tenant(
    pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, InfraError> {
    iniciar_tx_tenant(
        pool,
        ContextoTenant::empresa_y_usuario(empresa_id, usuario_id),
    )
    .await
}

fn serializar_borrador(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Option<Uuid>,
    borrador: &Borrador,
) -> Result<Value, InfraError> {
    serde_json::to_value(borrador).map_err(|err| {
        tracing::error!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = ?factura_id,
            error = %err,
            "error al serializar borrador"
        );
        InfraError::PayloadInvalido
    })
}

fn validar_paginacion_lista(limit: i64, offset: i64) -> Result<(), InfraError> {
    if !(1..=100).contains(&limit) || offset < 0 {
        tracing::warn!(
            operacion = "listar",
            limit = limit,
            offset = offset,
            "paginacion invalida en listado de facturas"
        );
        return Err(InfraError::Dominio(DomainError::PaginacionInvalida));
    }
    Ok(())
}

async fn insertar_evento_borrador_creado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<(), InfraError> {
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        "borrador_creado",
        "borrador creado",
    )
    .await
}

fn log_crear_borrador(empresa_id: Uuid, factura_id: Uuid) {
    tracing::info!(
        operacion = "crear_borrador",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        "borrador de factura creado"
    );
}

fn estado_resultado_admite(estado: EstadoFactura, modo: ModoResultado) -> bool {
    match modo {
        ModoResultado::Aplicar => matches!(
            estado,
            EstadoFactura::Authorized
                | EstadoFactura::Rejected
                | EstadoFactura::Unknown
                | EstadoFactura::ValidationError
        ),
        ModoResultado::Liberar => estado == EstadoFactura::Draft,
        ModoResultado::RestaurarEstadoPrevio => true,
    }
}

fn mapear_factura(fila: &sqlx::postgres::PgRow) -> Result<FacturaRegistro, InfraError> {
    let estado_db: String = fila.try_get("estado")?;
    let payload = deserializar_payload(fila.try_get("payload")?)?;
    Ok(FacturaRegistro {
        id: fila.try_get("id")?,
        empresa_id: fila.try_get("empresa_id")?,
        estado: estado_db.parse()?,
        numero: fila.try_get("numero")?,
        payload,
        totales: mapear_totales_fila(fila)?,
        clave_idempotencia: fila.try_get("clave_idempotencia")?,
        referencia_proveedor: fila.try_get("referencia_proveedor")?,
        cufe: fila.try_get("cufe")?,
        mensaje_proveedor: fila.try_get("mensaje_proveedor")?,
        tiene_pdf: fila.try_get("tiene_pdf")?,
        tiene_xml: fila.try_get("tiene_xml")?,
        created_at: fila.try_get("created_at")?,
        updated_at: fila.try_get("updated_at")?,
        created_by: fila.try_get("created_by")?,
        contenido_bloqueado: fila.try_get("contenido_bloqueado")?,
        codigo_resultado: fila.try_get("codigo_resultado")?,
        errores_validacion: mapear_errores_validacion(fila)?,
    })
}

fn mapear_errores_validacion(fila: &sqlx::postgres::PgRow) -> Result<Vec<String>, InfraError> {
    let detalle: Option<Value> = fila.try_get("detalle_validacion")?;
    Ok(detalle
        .and_then(|valor| serde_json::from_value(valor).ok())
        .unwrap_or_default())
}

fn deserializar_payload(payload_val: Value) -> Result<Borrador, InfraError> {
    serde_json::from_value(payload_val).map_err(|_| {
        tracing::error!(
            operacion = "deserializar_payload",
            "payload de factura no deserializa a borrador"
        );
        InfraError::PayloadInvalido
    })
}

fn mapear_totales_fila(fila: &sqlx::postgres::PgRow) -> Result<Totales, InfraError> {
    Ok(Totales {
        subtotal: fila.try_get("subtotal")?,
        descuento: fila.try_get("descuento")?,
        impuesto: fila.try_get("impuesto")?,
        total: fila.try_get("total")?,
    })
}

fn mapear_filas_facturas(
    filas: Vec<sqlx::postgres::PgRow>,
) -> Result<Vec<FacturaRegistro>, InfraError> {
    filas.iter().map(mapear_factura).collect()
}

async fn insertar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    usuario_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<FacturaRegistro, InfraError> {
    let fila = sqlx::query(&format!(
        "INSERT INTO facturas (empresa_id, estado, payload, subtotal, descuento, impuesto, total, created_by)
         VALUES ($1, 'draft', $2, $3, $4, $5, $6, $7)
         RETURNING {COLS_FACTURA}"
    ))
    .bind(empresa_id)
    .bind(payload)
    .bind(totales.subtotal)
    .bind(totales.descuento)
    .bind(totales.impuesto)
    .bind(totales.total)
    .bind(usuario_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db("crear_borrador", empresa_id, None))?;
    mapear_factura(&fila)
}

async fn consultar_lista_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<sqlx::postgres::PgRow>, InfraError> {
    sqlx::query(&format!(
        "SELECT {SEL_FACTURA} FROM facturas f
         WHERE f.empresa_id = $1
         ORDER BY f.created_at DESC, f.id DESC
         LIMIT $2 OFFSET $3"
    ))
    .bind(empresa_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut **tx)
    .await
    .map_err(log_db("listar", empresa_id, None))
}

fn log_listar(empresa_id: Uuid, cantidad: usize) {
    tracing::info!(
        operacion = "listar",
        empresa_id = %empresa_id,
        cantidad = cantidad,
        "facturas listadas"
    );
}

fn log_obtener(empresa_id: Uuid, factura_id: Uuid, encontrada: bool) {
    tracing::info!(
        operacion = "obtener",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        encontrada = encontrada,
        "factura consultada"
    );
}

async fn insertar_evento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    evento: &str,
    detalle: &str,
) -> Result<(), InfraError> {
    sqlx::query(
        "INSERT INTO facturas_eventos (empresa_id, factura_id, evento, detalle)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(empresa_id)
    .bind(factura_id)
    .bind(evento)
    .bind(detalle)
    .execute(&mut **tx)
    .await
    .map_err(log_db("insertar_evento", empresa_id, Some(factura_id)))?;
    Ok(())
}

async fn bloquear_factura(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<FacturaRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "SELECT {SEL_FACTURA} FROM facturas f
         WHERE f.id = $1 AND f.empresa_id = $2
         FOR UPDATE"
    ))
    .bind(factura_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("bloquear_factura", empresa_id, Some(factura_id)))?;
    fila.map(|f| mapear_factura(&f)).transpose()
}

async fn reemplazar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<ResultadoEdicion, InfraError> {
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoEdicion::NoEncontrada),
        Some(f) => f,
    };
    if !actual.estado.admite_edicion() {
        return Ok(ResultadoEdicion::NoEditable);
    }
    if actual.contenido_bloqueado {
        return Ok(ResultadoEdicion::ContenidoBloqueado);
    }
    completar_reemplazo_borrador(tx, empresa_id, factura_id, payload, totales).await
}

async fn completar_reemplazo_borrador(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<ResultadoEdicion, InfraError> {
    let registro =
        ejecutar_reemplazo_borrador(tx, empresa_id, factura_id, payload, totales).await?;
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        "borrador_actualizado",
        "borrador actualizado",
    )
    .await?;
    Ok(ResultadoEdicion::Actualizada(Box::new(registro)))
}

async fn ejecutar_reemplazo_borrador(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<FacturaRegistro, InfraError> {
    let fila = actualizar_borrador_sql(tx, empresa_id, factura_id, payload, totales).await?;
    mapear_factura(&fila)
}

async fn actualizar_borrador_sql(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<sqlx::postgres::PgRow, InfraError> {
    sqlx::query(&sql_reemplazo_borrador())
        .bind(factura_id)
        .bind(empresa_id)
        .bind(payload)
        .bind(totales.subtotal)
        .bind(totales.descuento)
        .bind(totales.impuesto)
        .bind(totales.total)
        .fetch_one(&mut **tx)
        .await
        .map_err(log_db(
            "ejecutar_reemplazo_borrador",
            empresa_id,
            Some(factura_id),
        ))
}

fn sql_reemplazo_borrador() -> String {
    format!(
        "UPDATE facturas f SET payload = $3, subtotal = $4, descuento = $5, impuesto = $6, total = $7
         WHERE f.id = $1 AND f.empresa_id = $2
           AND f.estado IN ('draft', 'validation_error', 'rejected')
         RETURNING {COLS_FACTURA}"
    )
}

async fn reservar_emision_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReserva, InfraError> {
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoReserva::NoEncontrada),
        Some(f) => f,
    };
    match factura_de_clave(tx, empresa_id, clave).await? {
        Some(id) if id == factura_id => {
            return Ok(ResultadoReserva::YaSolicitada(Box::new(actual)))
        }
        Some(_) => return Ok(ResultadoReserva::ClaveEnOtraFactura),
        None => {}
    }
    if !actual.estado.admite_emision() {
        return Ok(ResultadoReserva::Conflicto);
    }
    intentar_reserva(tx, &actual, clave, updated_at_esperado).await
}

async fn intentar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &FacturaRegistro,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReserva, InfraError> {
    let empresa_id = anterior.empresa_id;
    let factura_id = anterior.id;
    match actualizar_reserva(tx, empresa_id, factura_id, clave, updated_at_esperado).await {
        Ok(Some(registro)) => completar_reserva_emision(tx, anterior, clave, registro).await,
        Ok(None) => Ok(ResultadoReserva::Desactualizada),
        Err(err) if es_clave_repetida(&err) => Ok(ResultadoReserva::ClaveEnOtraFactura),
        Err(err) => Err(err),
    }
}

fn es_clave_repetida(err: &InfraError) -> bool {
    matches!(
        err,
        InfraError::BaseDeDatos(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505")
    )
}

async fn completar_reserva_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &FacturaRegistro,
    clave: &str,
    registro: FacturaRegistro,
) -> Result<ResultadoReserva, InfraError> {
    let metodo = if anterior.referencia_proveedor.is_some() {
        "patch"
    } else {
        "post"
    };
    match insertar_intento(tx, anterior, clave, metodo).await {
        Ok(()) => {}
        Err(err) if es_clave_repetida(&err) => return Ok(ResultadoReserva::ClaveEnOtraFactura),
        Err(err) => return Err(err),
    }
    let detalle = format!(
        "emision iniciada ({metodo}) desde {}",
        anterior.estado.as_str()
    );
    insertar_evento(
        tx,
        anterior.empresa_id,
        anterior.id,
        "emision_iniciada",
        &detalle,
    )
    .await?;
    Ok(ResultadoReserva::Reservada(Box::new(registro)))
}

async fn insertar_intento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &FacturaRegistro,
    clave: &str,
    metodo: &'static str,
) -> Result<(), InfraError> {
    sqlx::query(
        "INSERT INTO facturas_intentos (empresa_id, factura_id, clave_idempotencia, metodo,
            estado_previo, payload, subtotal, descuento, impuesto, total, created_by)
         SELECT empresa_id, id, $3, $4, $5, payload, subtotal, descuento, impuesto, total,
            NULLIF(current_setting('app.usuario_id', true), '')::uuid
         FROM facturas WHERE id = $1 AND empresa_id = $2",
    )
    .bind(anterior.id)
    .bind(anterior.empresa_id)
    .bind(clave)
    .bind(metodo)
    .bind(anterior.estado.as_str())
    .execute(&mut **tx)
    .await
    .map_err(log_db(
        "insertar_intento",
        anterior.empresa_id,
        Some(anterior.id),
    ))?;
    Ok(())
}

async fn actualizar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<Option<FacturaRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "UPDATE facturas f SET estado = 'submitting', clave_idempotencia = $3,
           codigo_resultado = NULL, mensaje_proveedor = NULL
         WHERE f.id = $1 AND f.empresa_id = $2
           AND f.estado IN ('draft', 'validation_error', 'rejected') AND f.updated_at = $4
         RETURNING {COLS_FACTURA}"
    ))
    .bind(factura_id)
    .bind(empresa_id)
    .bind(clave)
    .bind(updated_at_esperado)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("actualizar_reserva", empresa_id, Some(factura_id)))?;
    fila.as_ref().map(mapear_factura).transpose()
}

async fn registrar_resultado_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<ResultadoActualizacion, InfraError> {
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoActualizacion::NoEncontrada),
        Some(f) => f,
    };
    if !resultado_admisible(&actual, actualizacion)
        || !intento_vigente_o_mismo_contenido(tx, &actual, actualizacion).await?
    {
        tracing::warn!(
            operacion = "registrar_resultado_tx",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            estado_actual = actual.estado.as_str(),
            estado_solicitado = actualizacion.estado.as_str(),
            "resultado no admitido para el estado o el intento actual"
        );
        return Ok(ResultadoActualizacion::EstadoNoAdmitido);
    }
    let actualizacion = resolver_estado_previo(tx, &actual, actualizacion).await?;
    aplicar_resultado_emision(tx, empresa_id, factura_id, &actualizacion).await
}

fn resultado_admisible(actual: &FacturaRegistro, actualizacion: &ActualizacionEmision) -> bool {
    let definitivo = matches!(
        actualizacion.estado,
        EstadoFactura::Authorized | EstadoFactura::Rejected
    );
    let estado_abierto =
        actual.estado.admite_conciliacion() || (actual.esta_liberada() && definitivo);
    estado_abierto && estado_resultado_admite(actualizacion.estado, actualizacion.modo)
}

async fn intento_vigente_o_mismo_contenido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actual: &FacturaRegistro,
    actualizacion: &ActualizacionEmision,
) -> Result<bool, InfraError> {
    let Some(clave) = actualizacion.clave_intento.as_deref() else {
        return Ok(true);
    };
    if actual.clave_idempotencia.as_deref() == Some(clave) {
        return Ok(true);
    }
    if actualizacion.estado != EstadoFactura::Authorized {
        return Ok(false);
    }
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM facturas f
            JOIN facturas_intentos i ON i.empresa_id = f.empresa_id AND i.factura_id = f.id
            WHERE f.id = $1 AND f.empresa_id = $2 AND i.clave_idempotencia = $3
              AND i.payload = f.payload AND i.total = f.total AND i.impuesto = f.impuesto)",
    )
    .bind(actual.id)
    .bind(actual.empresa_id)
    .bind(clave)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db(
        "comparar_contenido_de_intento",
        actual.empresa_id,
        Some(actual.id),
    ))
}

async fn resolver_estado_previo(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actual: &FacturaRegistro,
    actualizacion: &ActualizacionEmision,
) -> Result<ActualizacionEmision, InfraError> {
    let mut resuelta = actualizacion.clone();
    if resuelta.modo != ModoResultado::RestaurarEstadoPrevio {
        return Ok(resuelta);
    }
    let previo: Option<String> = sqlx::query_scalar(
        "SELECT estado_previo FROM facturas_intentos
         WHERE empresa_id = $1 AND factura_id = $2 AND clave_idempotencia = $3",
    )
    .bind(actual.empresa_id)
    .bind(actual.id)
    .bind(actual.clave_idempotencia.as_deref())
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(
        "leer_estado_previo",
        actual.empresa_id,
        Some(actual.id),
    ))?;
    resuelta.estado = match previo {
        Some(estado) => estado.parse()?,
        None => EstadoFactura::Draft,
    };
    Ok(resuelta)
}

async fn aplicar_resultado_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<ResultadoActualizacion, InfraError> {
    let Some(fila) =
        actualizar_factura_resultado(tx, empresa_id, factura_id, actualizacion).await?
    else {
        return Ok(ResultadoActualizacion::EstadoNoAdmitido);
    };
    let registro = mapear_factura(&fila)?;
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        &actualizacion.evento,
        &actualizacion.detalle,
    )
    .await?;
    Ok(ResultadoActualizacion::Actualizada(Box::new(registro)))
}

async fn actualizar_factura_resultado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<Option<sqlx::postgres::PgRow>, InfraError> {
    ejecutar_sql_actualizacion_resultado(tx, empresa_id, factura_id, actualizacion).await
}

async fn ejecutar_sql_actualizacion_resultado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<Option<sqlx::postgres::PgRow>, InfraError> {
    sqlx::query(&sql_actualizar_resultado_emision())
        .bind(factura_id)
        .bind(empresa_id)
        .bind(actualizacion.estado.as_str())
        .bind(actualizacion.numero.as_deref())
        .bind(actualizacion.cufe.as_deref())
        .bind(actualizacion.referencia_proveedor.as_deref())
        .bind(actualizacion.mensaje_proveedor.as_deref())
        .bind(actualizacion.tiene_pdf)
        .bind(actualizacion.tiene_xml)
        .bind(actualizacion.modo == ModoResultado::Liberar)
        .bind(actualizacion.codigo)
        .bind(errores_a_json(&actualizacion.errores_validacion))
        .bind(actualizacion.modo == ModoResultado::RestaurarEstadoPrevio)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|err| {
            registrar_log_numero_duplicado(empresa_id, factura_id, &err);
            log_db("actualizar_factura_resultado", empresa_id, Some(factura_id))(err)
        })
}

fn registrar_log_numero_duplicado(empresa_id: Uuid, factura_id: Uuid, err: &sqlx::Error) {
    if let sqlx::Error::Database(ref db) = err {
        if db.code().as_deref() == Some("23505")
            && db
                .constraint()
                .is_some_and(|c| c == "ux_facturas_empresa_numero")
        {
            tracing::error!(
                operacion = "numero_factura_duplicado",
                empresa_id = %empresa_id,
                factura_id = %factura_id,
                "numero de factura ya registrado en la empresa"
            );
        }
    }
}

fn errores_a_json(errores: &[String]) -> Option<Value> {
    (!errores.is_empty()).then(|| Value::from(errores.to_vec()))
}

fn sql_actualizar_resultado_emision() -> String {
    format!(
        "UPDATE facturas f SET estado = $3, numero = COALESCE($4, f.numero), cufe = COALESCE($5, f.cufe),
         referencia_proveedor = CASE WHEN $10 THEN NULL ELSE COALESCE($6, f.referencia_proveedor) END,
         mensaje_proveedor = $7, tiene_pdf = COALESCE($8, f.tiene_pdf), tiene_xml = COALESCE($9, f.tiene_xml),
         codigo_resultado = $11,
         detalle_validacion = CASE WHEN $13 THEN f.detalle_validacion ELSE $12 END,
         contenido_bloqueado = f.contenido_bloqueado AND $3 NOT IN ('validation_error', 'rejected', 'authorized')
         WHERE f.id = $1 AND f.empresa_id = $2 AND f.estado <> 'authorized' RETURNING {COLS_FACTURA}"
    )
}

fn log_db(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Option<Uuid>,
) -> impl FnOnce(sqlx::Error) -> InfraError {
    move |err| {
        tracing::error!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = ?factura_id,
            error = %err,
            "error de base de datos en facturas"
        );
        InfraError::from(err)
    }
}

fn log_edicion(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoEdicion,
) {
    let mensaje = match resultado {
        ResultadoEdicion::Actualizada(_) => "borrador reemplazado",
        ResultadoEdicion::NoEncontrada => "factura no encontrada al reemplazar",
        ResultadoEdicion::NoEditable => "factura no editable",
        ResultadoEdicion::ContenidoBloqueado => "contenido bloqueado por liberacion",
    };
    log_factura_op(
        operacion,
        empresa_id,
        factura_id,
        mensaje,
        matches!(resultado, ResultadoEdicion::Actualizada(_)),
    );
}

fn log_reserva(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoReserva,
) {
    let (mensaje, ok) = match resultado {
        ResultadoReserva::Reservada(_) => ("emision reservada", true),
        ResultadoReserva::YaSolicitada(_) => ("emision ya solicitada", true),
        ResultadoReserva::NoEncontrada => ("factura no encontrada al reservar", false),
        ResultadoReserva::Conflicto => ("conflicto al reservar emision", false),
        ResultadoReserva::ClaveEnOtraFactura => ("clave idempotencia en otra factura", false),
        ResultadoReserva::Desactualizada => ("factura desactualizada al reservar", false),
    };
    log_factura_op(operacion, empresa_id, factura_id, mensaje, ok);
}

fn log_actualizacion(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoActualizacion,
) {
    let (mensaje, ok) = match resultado {
        ResultadoActualizacion::Actualizada(_) => ("resultado de emision registrado", true),
        ResultadoActualizacion::NoEncontrada => {
            ("factura no encontrada al registrar resultado", false)
        }
        ResultadoActualizacion::EstadoNoAdmitido => ("estado no admite registrar resultado", false),
    };
    log_factura_op(operacion, empresa_id, factura_id, mensaje, ok);
}

fn log_factura_op(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    mensaje: &'static str,
    exito: bool,
) {
    if exito {
        tracing::info!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = mensaje,
            "operacion de factura"
        );
    } else {
        tracing::warn!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = mensaje,
            "operacion de factura"
        );
    }
}
