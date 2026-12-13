use async_trait::async_trait;
use chrono::{DateTime, Utc};
use coral_domain::facturas::{Borrador, EstadoFactura, Totales};
use coral_domain::{ContextoTenant, DomainError};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::db::{compartir_bloqueo_de_emision, iniciar_tx_tenant};
use crate::error::InfraError;

const COLS_FACTURA: &str =
    "id, empresa_id, estado, numero, payload, subtotal, descuento, impuesto, total,
    clave_idempotencia, referencia_proveedor, cufe, mensaje_proveedor, tiene_pdf, tiene_xml,
    created_at, updated_at, created_by";
const SEL_FACTURA: &str =
    "f.id, f.empresa_id, f.estado, f.numero, f.payload, f.subtotal, f.descuento,
    f.impuesto, f.total, f.clave_idempotencia, f.referencia_proveedor, f.cufe, f.mensaje_proveedor,
    f.tiene_pdf, f.tiene_xml, f.created_at, f.updated_at, f.created_by";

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEdicion {
    Actualizada(Box<FacturaRegistro>),
    NoEncontrada,
    NoEditable,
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

fn estado_resultado_admite(estado: EstadoFactura) -> bool {
    matches!(
        estado,
        EstadoFactura::Authorized | EstadoFactura::Rejected | EstadoFactura::Unknown
    )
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
    })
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
    compartir_bloqueo_de_emision(tx, empresa_id)
        .await
        .map_err(log_db("bloqueo_emision", empresa_id, Some(factura_id)))?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoEdicion::NoEncontrada),
        Some(f) => f,
    };
    if actual.estado != EstadoFactura::Draft {
        return Ok(ResultadoEdicion::NoEditable);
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
         WHERE f.id = $1 AND f.empresa_id = $2 AND f.estado = 'draft'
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
    compartir_bloqueo_de_emision(tx, empresa_id)
        .await
        .map_err(log_db("bloqueo_emision", empresa_id, Some(factura_id)))?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoReserva::NoEncontrada),
        Some(f) => f,
    };
    if actual.clave_idempotencia.as_deref() == Some(clave) {
        return Ok(ResultadoReserva::YaSolicitada(Box::new(actual)));
    }
    if actual.estado != EstadoFactura::Draft || actual.clave_idempotencia.is_some() {
        return Ok(ResultadoReserva::Conflicto);
    }
    intentar_primera_reserva(tx, empresa_id, factura_id, clave, updated_at_esperado).await
}

async fn intentar_primera_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReserva, InfraError> {
    match actualizar_reserva(tx, empresa_id, factura_id, clave, updated_at_esperado).await {
        Ok(Some(registro)) => completar_reserva_emision(tx, empresa_id, factura_id, registro).await,
        Ok(None) => Ok(ResultadoReserva::Desactualizada),
        Err(InfraError::BaseDeDatos(sqlx::Error::Database(db)))
            if db.code().as_deref() == Some("23505") =>
        {
            Ok(ResultadoReserva::ClaveEnOtraFactura)
        }
        Err(err) => Err(err),
    }
}

async fn completar_reserva_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    registro: FacturaRegistro,
) -> Result<ResultadoReserva, InfraError> {
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        "emision_iniciada",
        "emision iniciada",
    )
    .await?;
    Ok(ResultadoReserva::Reservada(Box::new(registro)))
}

async fn actualizar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<Option<FacturaRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "UPDATE facturas f SET estado = 'submitting', clave_idempotencia = $3
         WHERE f.id = $1 AND f.empresa_id = $2 AND f.estado = 'draft'
           AND f.clave_idempotencia IS NULL AND f.updated_at = $4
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
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoActualizacion::NoEncontrada),
        Some(f) => f,
    };
    if let Some(resultado) =
        validar_registro_resultado(empresa_id, factura_id, &actual, actualizacion)
    {
        return Ok(resultado);
    }
    aplicar_resultado_emision(tx, empresa_id, factura_id, actualizacion).await
}

fn validar_registro_resultado(
    empresa_id: Uuid,
    factura_id: Uuid,
    actual: &FacturaRegistro,
    actualizacion: &ActualizacionEmision,
) -> Option<ResultadoActualizacion> {
    if !matches!(
        actual.estado,
        EstadoFactura::Submitting | EstadoFactura::Unknown
    ) {
        return Some(ResultadoActualizacion::EstadoNoAdmitido);
    }
    if estado_resultado_admite(actualizacion.estado) {
        return None;
    }
    tracing::warn!(
        operacion = "registrar_resultado_tx",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        estado_solicitado = actualizacion.estado.as_str(),
        "estado de resultado no admitido"
    );
    Some(ResultadoActualizacion::EstadoNoAdmitido)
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

fn sql_actualizar_resultado_emision() -> String {
    format!(
        "UPDATE facturas f SET estado = $3, numero = COALESCE($4, f.numero), cufe = COALESCE($5, f.cufe),
         referencia_proveedor = COALESCE($6, f.referencia_proveedor), mensaje_proveedor = COALESCE($7, f.mensaje_proveedor),
         tiene_pdf = COALESCE($8, f.tiene_pdf), tiene_xml = COALESCE($9, f.tiene_xml)
         WHERE f.id = $1 AND f.empresa_id = $2 AND f.estado IN ('submitting', 'unknown') RETURNING {COLS_FACTURA}"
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
