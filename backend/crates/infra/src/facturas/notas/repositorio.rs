use super::*;

#[derive(Clone)]
pub struct RepositorioNotasPostgres {
    pool: PgPool,
    tipo: TipoNota,
}

impl RepositorioNotasPostgres {
    pub fn nuevo(pool: PgPool, tipo: TipoNota) -> Self {
        Self { pool, tipo }
    }

    pub fn para_credito(pool: PgPool) -> Self {
        Self::nuevo(pool, TipoNota::Credito)
    }

    pub fn para_debito(pool: PgPool) -> Self {
        Self::nuevo(pool, TipoNota::Debito)
    }

    pub fn tipo(&self) -> TipoNota {
        self.tipo
    }
}

#[async_trait]
impl RepositorioNotas for RepositorioNotasPostgres {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasFactura>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resumen = listar_por_factura_tx(&mut tx, self.tipo, empresa_id, factura_id).await?;
        tx.commit()
            .await
            .map_err(log_db(self.tipo, "listar_notas_commit", empresa_id, None))?;
        log_listar(self.tipo, empresa_id, factura_id, resumen.as_ref());
        Ok(resumen)
    }

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNota,
    ) -> Result<ResultadoCrearNota, InfraError> {
        let borrador_json = serializar_borrador(
            self.tipo,
            "crear_borrador_nota",
            empresa_id,
            None,
            &nueva.borrador,
        )?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado = crear_borrador_tx(
            &mut tx,
            self.tipo,
            empresa_id,
            usuario_id,
            factura_id,
            borrador_json,
            nueva,
        )
        .await?;
        if matches!(resultado, ResultadoCrearNota::Creada(_)) {
            tx.commit().await.map_err(log_db(
                self.tipo,
                "crear_borrador_nota_commit",
                empresa_id,
                None,
            ))?;
        } else {
            tx.rollback().await.map_err(log_db(
                self.tipo,
                "crear_borrador_nota_rollback",
                empresa_id,
                None,
            ))?;
        }
        log_crear(self.tipo, empresa_id, factura_id, &resultado);
        Ok(resultado)
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Option<NotaRegistro>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let fila = sqlx::query(&format!(
            "SELECT {SEL_NOTA} FROM {} n WHERE n.id = $1 AND n.empresa_id = $2",
            self.tipo.tabla_notas()
        ))
        .bind(nota_id)
        .bind(empresa_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(log_db(self.tipo, "obtener_nota", empresa_id, Some(nota_id)))?;
        tx.commit().await.map_err(log_db(
            self.tipo,
            "obtener_nota_commit",
            empresa_id,
            Some(nota_id),
        ))?;
        let registro = fila.map(|f| mapear_nota(self.tipo, &f)).transpose()?;
        log_obtener(self.tipo, empresa_id, nota_id, registro.is_some());
        Ok(registro)
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        nueva: &NuevaNota,
    ) -> Result<ResultadoEdicionNota, InfraError> {
        let borrador_json = serializar_borrador(
            self.tipo,
            "reemplazar_borrador_nota",
            empresa_id,
            Some(nota_id),
            &nueva.borrador,
        )?;
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado = reemplazar_borrador_tx(
            &mut tx,
            self.tipo,
            empresa_id,
            nota_id,
            borrador_json,
            nueva,
        )
        .await?;
        if matches!(resultado, ResultadoEdicionNota::Actualizada(_)) {
            tx.commit().await.map_err(log_db(
                self.tipo,
                "reemplazar_borrador_nota_commit",
                empresa_id,
                Some(nota_id),
            ))?;
        } else {
            tx.rollback().await.map_err(log_db(
                self.tipo,
                "reemplazar_borrador_nota_rollback",
                empresa_id,
                Some(nota_id),
            ))?;
        }
        log_edicion(
            self.tipo,
            "reemplazar_borrador_nota",
            empresa_id,
            nota_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNota, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado = reservar_emision_tx(
            &mut tx,
            self.tipo,
            empresa_id,
            nota_id,
            clave,
            updated_at_esperado,
        )
        .await?;
        cerrar_tx_reserva(tx, self.tipo, empresa_id, nota_id, &resultado).await?;
        log_reserva(
            self.tipo,
            "reservar_emision_nota",
            empresa_id,
            nota_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNota, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let resultado =
            registrar_resultado_tx(&mut tx, self.tipo, empresa_id, nota_id, actualizacion).await?;
        tx.commit().await.map_err(log_db(
            self.tipo,
            "registrar_resultado_emision_nota_commit",
            empresa_id,
            Some(nota_id),
        ))?;
        log_actualizacion(
            self.tipo,
            "registrar_resultado_emision_nota",
            empresa_id,
            nota_id,
            &resultado,
        );
        Ok(resultado)
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        bloqueo_compartido(&mut tx, self.tipo, empresa_id, nota_id).await?;
        insertar_evento(&mut tx, self.tipo, empresa_id, nota_id, evento, detalle).await?;
        tx.commit().await.map_err(log_db(
            self.tipo,
            "registrar_evento_nota_commit",
            empresa_id,
            Some(nota_id),
        ))?;
        tracing::info!(
            operacion = "registrar_evento_nota",
            tipo_nota = self.tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = %nota_id,
            evento = evento,
            "evento de nota registrado"
        );
        Ok(())
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let nota_de_la_clave = nota_de_clave(&mut tx, self.tipo, empresa_id, clave).await?;
        tx.commit().await.map_err(log_db(
            self.tipo,
            "clave_ya_usada_nota_commit",
            empresa_id,
            Some(nota_id),
        ))?;
        Ok(nota_de_la_clave == Some(nota_id))
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let intento = leer_intento_vigente(&mut tx, self.tipo, empresa_id, nota_id).await?;
        tx.commit().await.map_err(log_db(
            self.tipo,
            "intento_vigente_nota_commit",
            empresa_id,
            Some(nota_id),
        ))?;
        Ok(intento)
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNota, InfraError> {
        let mut tx = tx_tenant(&self.pool, empresa_id, usuario_id).await?;
        let liberacion = LiberacionNota {
            empresa_id,
            usuario_id,
            nota_id,
            clave_esperada,
            motivo,
        };
        let resultado = liberar_tx(&mut tx, self.tipo, liberacion).await?;
        tx.commit().await.map_err(log_db(
            self.tipo,
            "liberar_nota_commit",
            empresa_id,
            Some(nota_id),
        ))?;
        log_actualizacion(self.tipo, "liberar_nota", empresa_id, nota_id, &resultado);
        Ok(resultado)
    }
}
