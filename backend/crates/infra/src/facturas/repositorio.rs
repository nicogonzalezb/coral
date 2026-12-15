use super::*;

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
