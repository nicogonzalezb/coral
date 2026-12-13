ALTER TABLE usuarios_empresa
    ADD COLUMN activo boolean NOT NULL DEFAULT true,
    ADD COLUMN email text,
    ADD COLUMN nombre text,
    ADD COLUMN created_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now();

DROP POLICY empresas_select ON empresas;

CREATE POLICY empresas_select ON empresas
    FOR SELECT
    USING (
        id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
        OR EXISTS (
            SELECT 1
            FROM usuarios_empresa ue
            WHERE ue.empresa_id = empresas.id
              AND ue.usuario_id = NULLIF(current_setting('app.usuario_id', true), '')::uuid
              AND ue.activo
        )
    );

CREATE FUNCTION impedir_empresa_sin_admin() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF OLD.rol = 'admin' AND OLD.activo
        AND (TG_OP = 'DELETE' OR NEW.rol <> 'admin' OR NOT NEW.activo) THEN
        PERFORM 1 FROM public.empresas WHERE id = OLD.empresa_id FOR UPDATE;
        IF FOUND AND NOT EXISTS (
            SELECT 1 FROM public.usuarios_empresa
            WHERE empresa_id = OLD.empresa_id
              AND usuario_id <> OLD.usuario_id
              AND rol = 'admin'
              AND activo
        ) THEN
            RAISE EXCEPTION 'la empresa necesita al menos un administrador activo'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'usuarios_empresa_ultimo_admin';
        END IF;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER usuarios_empresa_conserva_admin
    BEFORE UPDATE OR DELETE ON usuarios_empresa
    FOR EACH ROW
    EXECUTE FUNCTION impedir_empresa_sin_admin();

CREATE TABLE instalacion (
    unica boolean PRIMARY KEY DEFAULT true CHECK (unica),
    empresa_id uuid NOT NULL UNIQUE REFERENCES empresas(id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO instalacion (empresa_id)
SELECT id FROM empresas ORDER BY created_at, id LIMIT 1;

ALTER TABLE instalacion ENABLE ROW LEVEL SECURITY;
ALTER TABLE instalacion FORCE ROW LEVEL SECURITY;

CREATE POLICY instalacion_select ON instalacion
    FOR SELECT
    USING (true);

CREATE POLICY instalacion_insert ON instalacion
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE TABLE auditoria (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id uuid NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    actor_id uuid NOT NULL,
    actor_tipo text NOT NULL CHECK (actor_tipo IN ('usuario', 'super_admin')),
    accion text NOT NULL,
    detalle jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX ix_auditoria_empresa_created ON auditoria (empresa_id, created_at DESC);

CREATE FUNCTION impedir_cambio_auditoria() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'un registro de auditoria no se puede modificar ni eliminar'
        USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER auditoria_solo_insert
    BEFORE UPDATE OR DELETE ON auditoria
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_auditoria();

ALTER TABLE auditoria ENABLE ROW LEVEL SECURITY;
ALTER TABLE auditoria FORCE ROW LEVEL SECURITY;

CREATE POLICY auditoria_select ON auditoria
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY auditoria_insert ON auditoria
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT SELECT, INSERT ON TABLE instalacion, auditoria TO coral_app;
    END IF;
END
$$;
