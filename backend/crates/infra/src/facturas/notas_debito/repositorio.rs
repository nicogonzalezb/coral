use super::*;

#[derive(Clone)]
pub struct RepositorioNotasDebitoPostgres {
    pool: PgPool,
}

impl RepositorioNotasDebitoPostgres {
    pub fn nuevo(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RepositorioNotasDebito for RepositorioNotasDebitoPostgres {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasDebitoFactura>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resumen = listar_por_factura_tx(&mut tx, empresa_id, factura_id).await?;
        tx.commit()
            .await
            .map_err(log_db("listar_notas_debito_commit", empresa_id, None))?;
        log_listar(empresa_id, factura_id, resumen.as_ref());
        Ok(resumen)
    }

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoCrearNotaDebito, InfraError> {
        let borrador_json = serializar_borrador(
            "crear_borrador_nota_debito",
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
        if matches!(resultado, ResultadoCrearNotaDebito::Creada(_)) {
            tx.commit().await.map_err(log_db(
                "crear_borrador_nota_debito_commit",
                empresa_id,
                None,
            ))?;
        } else {
            tx.rollback().await.map_err(log_db(
                "crear_borrador_nota_debito_rollback",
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
        nota_debito_id: Uuid,
    ) -> Result<Option<NotaDebitoRegistro>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let fila = sqlx::query(&format!(
            "SELECT {SEL_NOTA_DEBITO} FROM notas_debito n WHERE n.id = $1 AND n.empresa_id = $2"
        ))
        .bind(nota_debito_id)
        .bind(empresa_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(log_db(
            "obtener_nota_debito",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        tx.commit().await.map_err(log_db(
            "obtener_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        let registro = fila.map(|f| mapear_nota_debito(&f)).transpose()?;
        log_obtener(empresa_id, nota_debito_id, registro.is_some());
        Ok(registro)
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoEdicionNotaDebito, InfraError> {
        let borrador_json = serializar_borrador(
            "reemplazar_borrador_nota_debito",
            empresa_id,
            Some(nota_debito_id),
            &nueva.borrador,
        )?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            reemplazar_borrador_tx(&mut tx, empresa_id, nota_debito_id, borrador_json, nueva)
                .await?;
        if matches!(resultado, ResultadoEdicionNotaDebito::Actualizada(_)) {
            tx.commit().await.map_err(log_db(
                "reemplazar_borrador_nota_debito_commit",
                empresa_id,
                Some(nota_debito_id),
            ))?;
        } else {
            tx.rollback().await.map_err(log_db(
                "reemplazar_borrador_nota_debito_rollback",
                empresa_id,
                Some(nota_debito_id),
            ))?;
        }
        log_edicion(
            "reemplazar_borrador_nota_debito",
            empresa_id,
            nota_debito_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaDebito, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado = reservar_emision_tx(
            &mut tx,
            empresa_id,
            nota_debito_id,
            clave,
            updated_at_esperado,
        )
        .await?;
        cerrar_tx_reserva(tx, empresa_id, nota_debito_id, &resultado).await?;
        log_reserva(
            "reservar_emision_nota_debito",
            empresa_id,
            nota_debito_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            registrar_resultado_tx(&mut tx, empresa_id, nota_debito_id, actualizacion).await?;
        tx.commit().await.map_err(log_db(
            "registrar_resultado_emision_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        log_actualizacion(
            "registrar_resultado_emision_nota_debito",
            empresa_id,
            nota_debito_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        bloqueo_compartido(&mut tx, empresa_id, nota_debito_id).await?;
        insertar_evento(&mut tx, empresa_id, nota_debito_id, evento, detalle).await?;
        tx.commit().await.map_err(log_db(
            "registrar_evento_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        tracing::info!(
            operacion = "registrar_evento_nota_debito",
            empresa_id = %empresa_id,
            nota_debito_id = %nota_debito_id,
            evento = evento,
            "evento de nota debito registrado"
        );
        Ok(())
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let nota_de_la_clave = nota_de_clave(&mut tx, empresa_id, clave).await?;
        tx.commit().await.map_err(log_db(
            "clave_ya_usada_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        Ok(nota_de_la_clave == Some(nota_debito_id))
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let intento = leer_intento_vigente(&mut tx, empresa_id, nota_debito_id).await?;
        tx.commit().await.map_err(log_db(
            "intento_vigente_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        Ok(intento)
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let liberacion = LiberacionNotaDebito {
            empresa_id,
            usuario_id,
            nota_debito_id,
            clave_esperada,
            motivo,
        };
        let resultado = liberar_tx(&mut tx, liberacion).await?;
        tx.commit().await.map_err(log_db(
            "liberar_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        ))?;
        log_actualizacion(
            "liberar_nota_debito",
            empresa_id,
            nota_debito_id,
            &resultado,
        );
        Ok(resultado)
    }
}
