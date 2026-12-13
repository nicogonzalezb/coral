CREATE POLICY administradores_plataforma_select ON administradores_plataforma
    FOR SELECT
    USING (
        usuario_id = NULLIF(current_setting('app.usuario_id', true), '')::uuid
    );

CREATE POLICY administradores_plataforma_insert ON administradores_plataforma
    FOR INSERT
    WITH CHECK (
        usuario_id = NULLIF(current_setting('app.usuario_id', true), '')::uuid
    );

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT SELECT ON TABLE administradores_plataforma TO coral_app;
    END IF;
END
$$;
