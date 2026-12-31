CREATE TABLE logos_empresa (
    empresa_id UUID PRIMARY KEY REFERENCES empresas(id) ON DELETE CASCADE,
    tipo_mime TEXT NOT NULL,
    contenido BYTEA NOT NULL,
    actualizado_en TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT logos_empresa_tipo_mime_valido
        CHECK (tipo_mime IN ('image/png', 'image/jpeg')),
    CONSTRAINT logos_empresa_contenido_tamano_valido
        CHECK (octet_length(contenido) BETWEEN 1 AND 1048576)
);

ALTER TABLE logos_empresa ENABLE ROW LEVEL SECURITY;
ALTER TABLE logos_empresa FORCE ROW LEVEL SECURITY;

CREATE POLICY logos_empresa_all ON logos_empresa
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
        GRANT SELECT, INSERT, DELETE ON TABLE logos_empresa TO coral_app;
        GRANT UPDATE (tipo_mime, contenido, actualizado_en) ON TABLE logos_empresa TO coral_app;
    END IF;
END
$$;
