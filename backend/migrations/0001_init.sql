CREATE TABLE empresas (
    id UUID PRIMARY KEY,
    nit TEXT NOT NULL,
    dv TEXT NOT NULL,
    razon_social TEXT NOT NULL,
    ambiente TEXT NOT NULL CHECK (ambiente IN ('habilitacion', 'produccion')),
    matias_client_uuid UUID NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE usuarios_empresa (
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    usuario_id UUID NOT NULL,
    rol TEXT NOT NULL,
    PRIMARY KEY (empresa_id, usuario_id)
);

CREATE INDEX ix_usuarios_empresa_usuario_id ON usuarios_empresa (usuario_id);

CREATE TABLE secretos_empresa (
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    tipo TEXT NOT NULL CHECK (length(trim(tipo)) > 0),
    valor_cifrado BYTEA NOT NULL,
    nonce BYTEA NOT NULL CHECK (octet_length(nonce) = 12),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (empresa_id, tipo)
);

CREATE TABLE administradores_plataforma (
    usuario_id UUID PRIMARY KEY,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE empresas ENABLE ROW LEVEL SECURITY;
ALTER TABLE empresas FORCE ROW LEVEL SECURITY;

ALTER TABLE usuarios_empresa ENABLE ROW LEVEL SECURITY;
ALTER TABLE usuarios_empresa FORCE ROW LEVEL SECURITY;

ALTER TABLE secretos_empresa ENABLE ROW LEVEL SECURITY;
ALTER TABLE secretos_empresa FORCE ROW LEVEL SECURITY;

ALTER TABLE administradores_plataforma ENABLE ROW LEVEL SECURITY;
ALTER TABLE administradores_plataforma FORCE ROW LEVEL SECURITY;

CREATE FUNCTION impedir_cambio_identidad_membresia() RETURNS trigger
    LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.empresa_id IS DISTINCT FROM OLD.empresa_id
        OR NEW.usuario_id IS DISTINCT FROM OLD.usuario_id THEN
        RAISE EXCEPTION 'la identidad de una membresia no se puede modificar'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER usuarios_empresa_identidad_inmutable
    BEFORE UPDATE ON usuarios_empresa
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_identidad_membresia();

CREATE POLICY usuarios_empresa_select ON usuarios_empresa
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
        OR usuario_id = NULLIF(current_setting('app.usuario_id', true), '')::uuid
    );

CREATE POLICY usuarios_empresa_insert ON usuarios_empresa
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY usuarios_empresa_update ON usuarios_empresa
    FOR UPDATE
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    )
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY usuarios_empresa_delete ON usuarios_empresa
    FOR DELETE
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY empresas_select ON empresas
    FOR SELECT
    USING (
        id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
        OR EXISTS (
            SELECT 1
            FROM usuarios_empresa ue
            WHERE ue.empresa_id = empresas.id
              AND ue.usuario_id = NULLIF(current_setting('app.usuario_id', true), '')::uuid
        )
    );

CREATE POLICY empresas_insert ON empresas
    FOR INSERT
    WITH CHECK (
        id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY empresas_update ON empresas
    FOR UPDATE
    USING (
        id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    )
    WITH CHECK (
        id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY empresas_delete ON empresas
    FOR DELETE
    USING (
        id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY secretos_empresa_all ON secretos_empresa
    FOR ALL
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    )
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT USAGE ON SCHEMA public TO coral_app;
        GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE empresas, usuarios_empresa, secretos_empresa TO coral_app;
    END IF;
END
$$;
