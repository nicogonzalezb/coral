use super::*;

#[derive(Clone)]
pub struct RepositorioNotasCreditoPostgres {
    pool: PgPool,
}

impl RepositorioNotasCreditoPostgres {
    pub fn nuevo(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RepositorioNotasCredito for RepositorioNotasCreditoPostgres {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasCreditoFactura>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resumen = listar_por_factura_tx(&mut tx, empresa_id, factura_id).await?;
        tx.commit()
            .await
            .map_err(log_db("listar_notas_credito_commit", empresa_id, None))?;
        log_listar(empresa_id, factura_id, resumen.as_ref());
        Ok(resumen)
    }

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNotaCredito,
    ) -> Result<ResultadoCrearNotaCredito, InfraError> {
        let borrador_json = serializar_borrador(
            "crear_borrador_nota_credito",
            empresa_id,
            None,
            &nueva.borrador,
        )?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado = crear_borrador_tx(
            &mut tx,
            empresa_id,
            usuario_id,
            factura_id,
            borrador_json,
            nueva,
        )
        .await?;
        if matches!(resultado, ResultadoCrearNotaCredito::Creada(_)) {
            tx.commit().await.map_err(log_db(
                "crear_borrador_nota_credito_commit",
                empresa_id,
                None,
            ))?;
        } else {
            tx.rollback().await.map_err(log_db(
                "crear_borrador_nota_credito_rollback",
                empresa_id,
                None,
            ))?;
        }
        log_crear(empresa_id, factura_id, &resultado);
        Ok(resultado)
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
    ) -> Result<Option<NotaCreditoRegistro>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let fila = sqlx::query(&format!(
            "SELECT {SEL_NOTA_CREDITO} FROM notas_credito n WHERE n.id = $1 AND n.empresa_id = $2"
        ))
        .bind(nota_credito_id)
        .bind(empresa_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(log_db(
            "obtener_nota_credito",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        tx.commit().await.map_err(log_db(
            "obtener_nota_credito_commit",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        let registro = fila.map(|f| mapear_nota_credito(&f)).transpose()?;
        log_obtener(empresa_id, nota_credito_id, registro.is_some());
        Ok(registro)
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        nueva: &NuevaNotaCredito,
    ) -> Result<ResultadoEdicionNotaCredito, InfraError> {
        let borrador_json = serializar_borrador(
            "reemplazar_borrador_nota_credito",
            empresa_id,
            Some(nota_credito_id),
            &nueva.borrador,
        )?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            reemplazar_borrador_tx(&mut tx, empresa_id, nota_credito_id, borrador_json, nueva)
                .await?;
        if matches!(resultado, ResultadoEdicionNotaCredito::Actualizada(_)) {
            tx.commit().await.map_err(log_db(
                "reemplazar_borrador_nota_credito_commit",
                empresa_id,
                Some(nota_credito_id),
            ))?;
        } else {
            tx.rollback().await.map_err(log_db(
                "reemplazar_borrador_nota_credito_rollback",
                empresa_id,
                Some(nota_credito_id),
            ))?;
        }
        log_edicion(
            "reemplazar_borrador_nota_credito",
            empresa_id,
            nota_credito_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaCredito, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado = reservar_emision_tx(
            &mut tx,
            empresa_id,
            nota_credito_id,
            clave,
            updated_at_esperado,
        )
        .await?;
        cerrar_tx_reserva(tx, empresa_id, nota_credito_id, &resultado).await?;
        log_reserva(
            "reservar_emision_nota_credito",
            empresa_id,
            nota_credito_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            registrar_resultado_tx(&mut tx, empresa_id, nota_credito_id, actualizacion).await?;
        tx.commit().await.map_err(log_db(
            "registrar_resultado_emision_nota_credito_commit",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        log_actualizacion(
            "registrar_resultado_emision_nota_credito",
            empresa_id,
            nota_credito_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        bloqueo_compartido(&mut tx, empresa_id, nota_credito_id).await?;
        insertar_evento(&mut tx, empresa_id, nota_credito_id, evento, detalle).await?;
        tx.commit().await.map_err(log_db(
            "registrar_evento_nota_credito_commit",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        tracing::info!(
            operacion = "registrar_evento_nota_credito",
            empresa_id = %empresa_id,
            nota_credito_id = %nota_credito_id,
            evento = evento,
            "evento de nota credito registrado"
        );
        Ok(())
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let nota_de_la_clave = nota_de_clave(&mut tx, empresa_id, clave).await?;
        tx.commit().await.map_err(log_db(
            "clave_ya_usada_nota_credito_commit",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        Ok(nota_de_la_clave == Some(nota_credito_id))
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let intento = leer_intento_vigente(&mut tx, empresa_id, nota_credito_id).await?;
        tx.commit().await.map_err(log_db(
            "intento_vigente_nota_credito_commit",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        Ok(intento)
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let liberacion = LiberacionNotaCredito {
            empresa_id,
            usuario_id,
            nota_credito_id,
            clave_esperada,
            motivo,
        };
        let resultado = liberar_tx(&mut tx, liberacion).await?;
        tx.commit().await.map_err(log_db(
            "liberar_nota_credito_commit",
            empresa_id,
            Some(nota_credito_id),
        ))?;
        log_actualizacion(
            "liberar_nota_credito",
            empresa_id,
            nota_credito_id,
            &resultado,
        );
        Ok(resultado)
    }
}
