use std::fmt;

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use coral_domain::{ContextoTenant, TipoSecreto};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;
use zeroize::Zeroize;

use crate::db::iniciar_tx_tenant;
use crate::error::{InfraError, SecretoError};

const ENV_CLAVE_SECRETOS: &str = "CORAL_SECRETS_KEY";
const LONGITUD_CLAVE: usize = 32;
const LONGITUD_NONCE: usize = 12;

#[derive(Clone, PartialEq, Eq)]
pub struct SecretoCifrado {
    pub valor_cifrado: Vec<u8>,
    pub nonce: Vec<u8>,
}

impl fmt::Debug for SecretoCifrado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretoCifrado")
            .field(
                "valor_cifrado",
                &format_args!("[REDACTED; {} bytes]", self.valor_cifrado.len()),
            )
            .field("nonce_len", &self.nonce.len())
            .finish()
    }
}

#[derive(Clone)]
pub struct CifradorSecretos {
    clave: [u8; LONGITUD_CLAVE],
}

impl Drop for CifradorSecretos {
    fn drop(&mut self) {
        self.clave.zeroize();
    }
}

impl fmt::Debug for CifradorSecretos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CifradorSecretos")
            .field("clave", &"[REDACTED]")
            .finish()
    }
}

impl CifradorSecretos {
    pub fn desde_bytes(clave: [u8; LONGITUD_CLAVE]) -> Self {
        Self { clave }
    }

    pub fn desde_base64(entrada: &str) -> Result<Self, SecretoError> {
        let mut decodificada = STANDARD
            .decode(entrada.trim())
            .map_err(|_| SecretoError::ClaveInvalida)?;

        if decodificada.len() != LONGITUD_CLAVE {
            decodificada.zeroize();
            return Err(SecretoError::ClaveInvalida);
        }

        let mut clave = [0u8; LONGITUD_CLAVE];
        clave.copy_from_slice(&decodificada);
        decodificada.zeroize();

        Ok(Self { clave })
    }

    pub fn desde_entorno() -> Result<Self, SecretoError> {
        let mut valor =
            std::env::var(ENV_CLAVE_SECRETOS).map_err(|_| SecretoError::ClaveFaltante)?;
        if valor.trim().is_empty() {
            valor.zeroize();
            return Err(SecretoError::ClaveFaltante);
        }
        let resultado = Self::desde_base64(&valor);
        valor.zeroize();
        resultado
    }

    pub fn cifrar(
        &self,
        texto_plano: &[u8],
        contexto: &[u8],
    ) -> Result<SecretoCifrado, SecretoError> {
        let cifrador =
            Aes256Gcm::new_from_slice(&self.clave).map_err(|_| SecretoError::FalloCifrado)?;
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let valor_cifrado = cifrador
            .encrypt(
                &nonce,
                Payload {
                    msg: texto_plano,
                    aad: contexto,
                },
            )
            .map_err(|_| SecretoError::FalloCifrado)?;

        Ok(SecretoCifrado {
            valor_cifrado,
            nonce: nonce.to_vec(),
        })
    }

    pub fn descifrar(
        &self,
        cifrado: &SecretoCifrado,
        contexto: &[u8],
    ) -> Result<Vec<u8>, SecretoError> {
        if cifrado.nonce.len() != LONGITUD_NONCE {
            return Err(SecretoError::NonceInvalido);
        }

        let cifrador =
            Aes256Gcm::new_from_slice(&self.clave).map_err(|_| SecretoError::FalloDescifrado)?;
        let nonce = Nonce::from_slice(&cifrado.nonce);

        cifrador
            .decrypt(
                nonce,
                Payload {
                    msg: cifrado.valor_cifrado.as_slice(),
                    aad: contexto,
                },
            )
            .map_err(|_| SecretoError::FalloDescifrado)
    }
}

fn contexto_secreto(empresa_id: Uuid, tipo: TipoSecreto) -> Vec<u8> {
    format!("{empresa_id}:{}", tipo.como_str()).into_bytes()
}

#[derive(Clone)]
pub struct AlmacenSecretosPostgres {
    pool: PgPool,
    cifrador: CifradorSecretos,
}

impl AlmacenSecretosPostgres {
    pub fn nuevo(pool: PgPool, cifrador: CifradorSecretos) -> Self {
        Self { pool, cifrador }
    }

    pub async fn guardar(
        &self,
        empresa_id: Uuid,
        tipo: TipoSecreto,
        texto_plano: &[u8],
    ) -> Result<(), InfraError> {
        let mut tx =
            iniciar_tx_tenant(&self.pool, ContextoTenant::solo_empresa(empresa_id)).await?;
        self.guardar_en_tx(&mut tx, empresa_id, tipo, texto_plano)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn guardar_en_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        empresa_id: Uuid,
        tipo: TipoSecreto,
        texto_plano: &[u8],
    ) -> Result<(), InfraError> {
        let cifrado = self
            .cifrador
            .cifrar(texto_plano, &contexto_secreto(empresa_id, tipo))
            .inspect_err(|err| {
                tracing::error!(
                    empresa_id = %empresa_id,
                    tipo = tipo.como_str(),
                    error = %err,
                    "error al cifrar secreto de empresa"
                );
            })?;

        sqlx::query(
            "INSERT INTO secretos_empresa (empresa_id, tipo, valor_cifrado, nonce)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (empresa_id, tipo)
             DO UPDATE SET valor_cifrado = EXCLUDED.valor_cifrado, nonce = EXCLUDED.nonce,
                 updated_at = now()",
        )
        .bind(empresa_id)
        .bind(tipo.como_str())
        .bind(&cifrado.valor_cifrado)
        .bind(&cifrado.nonce)
        .execute(&mut **tx)
        .await
        .map_err(|err| {
            tracing::error!(
                empresa_id = %empresa_id,
                tipo = tipo.como_str(),
                error = %err,
                "error al guardar secreto de empresa"
            );
            InfraError::from(err)
        })?;

        tracing::info!(
            empresa_id = %empresa_id,
            tipo = tipo.como_str(),
            "secreto de empresa guardado"
        );

        Ok(())
    }

    pub async fn obtener(
        &self,
        empresa_id: Uuid,
        tipo: TipoSecreto,
    ) -> Result<Option<Vec<u8>>, InfraError> {
        let mut tx =
            iniciar_tx_tenant(&self.pool, ContextoTenant::solo_empresa(empresa_id)).await?;

        let fila = sqlx::query(
            "SELECT valor_cifrado, nonce
             FROM secretos_empresa
             WHERE empresa_id = $1 AND tipo = $2",
        )
        .bind(empresa_id)
        .bind(tipo.como_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|err| {
            tracing::error!(
                empresa_id = %empresa_id,
                tipo = tipo.como_str(),
                error = %err,
                "error al consultar secreto de empresa"
            );
            InfraError::from(err)
        })?;

        tx.commit().await?;

        let Some(fila) = fila else {
            tracing::info!(
                empresa_id = %empresa_id,
                tipo = tipo.como_str(),
                encontrado = false,
                "consulta de secreto de empresa"
            );
            return Ok(None);
        };

        let cifrado = SecretoCifrado {
            valor_cifrado: fila.try_get("valor_cifrado")?,
            nonce: fila.try_get("nonce")?,
        };

        let texto_plano = self
            .cifrador
            .descifrar(&cifrado, &contexto_secreto(empresa_id, tipo))
            .inspect_err(|err| {
                tracing::error!(
                    empresa_id = %empresa_id,
                    tipo = tipo.como_str(),
                    error = %err,
                    "error al descifrar secreto de empresa"
                );
            })?;

        tracing::info!(
            empresa_id = %empresa_id,
            tipo = tipo.como_str(),
            encontrado = true,
            "consulta de secreto de empresa"
        );

        Ok(Some(texto_plano))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTEXTO: &[u8] = b"empresa-a:matias_token";

    fn clave_base64_prueba(byte_relleno: u8) -> String {
        let clave = [byte_relleno; LONGITUD_CLAVE];
        STANDARD.encode(clave)
    }

    #[test]
    fn cifrado_y_descifrado_ida_y_vuelta_con_clave_base64() {
        let cifrador = CifradorSecretos::desde_base64(&clave_base64_prueba(0x2A)).unwrap();
        let texto_plano = b"token-secreto-matias-12345";

        let cifrado = cifrador.cifrar(texto_plano, CONTEXTO).unwrap();
        assert_eq!(cifrado.nonce.len(), LONGITUD_NONCE);
        assert_ne!(cifrado.valor_cifrado.as_slice(), texto_plano);

        let descifrado = cifrador.descifrar(&cifrado, CONTEXTO).unwrap();
        assert_eq!(descifrado, texto_plano);
    }

    #[test]
    fn cifrar_mismo_texto_genera_nonces_y_textos_cifrados_distintos() {
        let cifrador = CifradorSecretos::desde_bytes([0x11; LONGITUD_CLAVE]);
        let texto_plano = b"clave-p12-super-secreta";

        let primero = cifrador.cifrar(texto_plano, CONTEXTO).unwrap();
        let segundo = cifrador.cifrar(texto_plano, CONTEXTO).unwrap();

        assert_ne!(primero.nonce, segundo.nonce);
        assert_ne!(primero.valor_cifrado, segundo.valor_cifrado);
    }

    #[test]
    fn texto_cifrado_alterado_falla_y_error_no_expone_texto_plano() {
        let cifrador = CifradorSecretos::desde_bytes([0x33; LONGITUD_CLAVE]);
        let texto_plano = b"secreto-ultra-confidencial-xyz";

        let mut cifrado = cifrador.cifrar(texto_plano, CONTEXTO).unwrap();
        cifrado.valor_cifrado[0] ^= 0xFF;

        let err = cifrador.descifrar(&cifrado, CONTEXTO).unwrap_err();
        assert_eq!(err, SecretoError::FalloDescifrado);

        let texto_plano_str = std::str::from_utf8(texto_plano).unwrap();
        assert!(!err.to_string().contains(texto_plano_str));
        assert!(!format!("{err:?}").contains(texto_plano_str));
    }

    #[test]
    fn nonce_alterado_falla_descifrado() {
        let cifrador = CifradorSecretos::desde_bytes([0x44; LONGITUD_CLAVE]);
        let mut cifrado = cifrador.cifrar(b"contenido-sensible", CONTEXTO).unwrap();
        cifrado.nonce[0] ^= 0x01;

        let err = cifrador.descifrar(&cifrado, CONTEXTO).unwrap_err();
        assert_eq!(err, SecretoError::FalloDescifrado);
    }

    #[test]
    fn nonce_con_longitud_invalida_retorna_nonce_invalido() {
        let cifrador = CifradorSecretos::desde_bytes([0x55; LONGITUD_CLAVE]);
        let mut cifrado = cifrador.cifrar(b"contenido-sensible", CONTEXTO).unwrap();
        cifrado.nonce.pop();

        let err = cifrador.descifrar(&cifrado, CONTEXTO).unwrap_err();
        assert_eq!(err, SecretoError::NonceInvalido);
    }

    #[test]
    fn clave_equivocada_falla_descifrado() {
        let cifrador_uno = CifradorSecretos::desde_bytes([0x66; LONGITUD_CLAVE]);
        let cifrador_dos = CifradorSecretos::desde_bytes([0x77; LONGITUD_CLAVE]);

        let cifrado = cifrador_uno.cifrar(b"dato-secreto", CONTEXTO).unwrap();
        let err = cifrador_dos.descifrar(&cifrado, CONTEXTO).unwrap_err();
        assert_eq!(err, SecretoError::FalloDescifrado);
    }

    #[test]
    fn base64_invalida_o_longitud_incorrecta_retorna_clave_invalida() {
        assert_eq!(
            CifradorSecretos::desde_base64("no-es-base64!!!").unwrap_err(),
            SecretoError::ClaveInvalida
        );

        let clave_corta = STANDARD.encode([0x10u8; 16]);
        assert_eq!(
            CifradorSecretos::desde_base64(&clave_corta).unwrap_err(),
            SecretoError::ClaveInvalida
        );

        let clave_larga = STANDARD.encode([0x10u8; 64]);
        assert_eq!(
            CifradorSecretos::desde_base64(&clave_larga).unwrap_err(),
            SecretoError::ClaveInvalida
        );
    }

    #[test]
    fn debug_redacta_clave_y_bytes_cifrados() {
        let clave = [0xAB; LONGITUD_CLAVE];
        let cifrador = CifradorSecretos::desde_bytes(clave);
        let cifrado = cifrador
            .cifrar(b"secreto-para-probar-debug", CONTEXTO)
            .unwrap();

        let debug_cifrador = format!("{cifrador:?}");
        assert!(debug_cifrador.contains("[REDACTED]"));
        assert!(!debug_cifrador.contains("171"));
        assert!(!debug_cifrador.contains("ab"));

        let debug_cifrado = format!("{cifrado:?}");
        assert!(debug_cifrado.contains("[REDACTED;"));
        for byte in &cifrado.valor_cifrado {
            assert!(!debug_cifrado.contains(&format!(" {byte},")));
        }
        assert!(!debug_cifrado.contains(&format!("{:?}", cifrado.valor_cifrado)));
    }

    #[test]
    fn contexto_secreto_une_empresa_y_tipo() {
        let empresa_id = Uuid::from_u128(0x1234);
        for tipo in [TipoSecreto::MatiasToken, TipoSecreto::CertificadoP12] {
            let esperado = format!("00000000-0000-0000-0000-000000001234:{}", tipo.como_str());
            assert_eq!(contexto_secreto(empresa_id, tipo), esperado.into_bytes());
        }
    }

    #[test]
    fn contexto_distinto_falla_descifrado() {
        let cifrador = CifradorSecretos::desde_bytes([0x88; LONGITUD_CLAVE]);
        let cifrado = cifrador.cifrar(b"clave-del-p12", CONTEXTO).unwrap();

        let err = cifrador
            .descifrar(&cifrado, b"empresa-a:certificado_p12")
            .unwrap_err();
        assert_eq!(err, SecretoError::FalloDescifrado);
    }
}
