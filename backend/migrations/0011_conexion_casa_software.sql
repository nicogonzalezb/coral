ALTER TABLE empresas
    ADD COLUMN matias_conexion_modo TEXT NOT NULL DEFAULT 'manual',
    ADD COLUMN matias_aprovisionamiento_estado TEXT NOT NULL DEFAULT 'no_aplica',
    ADD COLUMN matias_aprovisionamiento_codigo_error TEXT,
    ADD COLUMN matias_aprovisionamiento_correo TEXT,
    ADD COLUMN matias_aprovisionamiento_intentos INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN matias_aprovisionamiento_actualizado_en TIMESTAMPTZ,
    ADD COLUMN matias_aprovisionamiento_alta_enviada_en TIMESTAMPTZ,
    ADD COLUMN matias_aprovisionamiento_alta_nit TEXT,
    ADD COLUMN matias_aprovisionamiento_alta_ambiente TEXT,
    ADD COLUMN matias_aprovisionamiento_alta_correo TEXT,
    ADD CONSTRAINT empresas_matias_conexion_modo_valido
        CHECK (matias_conexion_modo IN ('manual', 'casa_software')),
    ADD CONSTRAINT empresas_matias_aprovisionamiento_estado_valido
        CHECK (matias_aprovisionamiento_estado IN
            ('no_aplica', 'pendiente', 'conectado', 'error_reintentable', 'error_requiere_revision')),
    ADD CONSTRAINT empresas_matias_aprovisionamiento_conectado_valido
        CHECK (matias_aprovisionamiento_estado <> 'conectado'
            OR (matias_conexion_modo = 'casa_software' AND matias_client_uuid IS NOT NULL)),
    ADD CONSTRAINT empresas_matias_aprovisionamiento_intentos_validos
        CHECK (matias_aprovisionamiento_intentos >= 0);

CREATE UNIQUE INDEX empresas_matias_client_uuid_unico
    ON empresas (matias_client_uuid)
    WHERE matias_client_uuid IS NOT NULL;

UPDATE empresas e
SET matias_conexion_modo = 'casa_software',
    matias_aprovisionamiento_estado = 'error_requiere_revision',
    matias_aprovisionamiento_codigo_error = 'matias_subcuenta_sin_verificar',
    matias_aprovisionamiento_actualizado_en = now()
WHERE e.matias_client_uuid IS NOT NULL
  AND NOT EXISTS (
      SELECT 1 FROM secretos_empresa s
      WHERE s.empresa_id = e.id AND s.tipo = 'matias_token'
  );
