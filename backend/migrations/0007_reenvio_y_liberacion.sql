ALTER TABLE facturas DROP CONSTRAINT facturas_estado_check;
ALTER TABLE facturas ADD CONSTRAINT facturas_estado_check
    CHECK (estado IN ('draft', 'queued', 'submitting', 'authorized', 'rejected', 'unknown', 'validation_error'));

ALTER TABLE facturas
    ADD COLUMN contenido_bloqueado boolean NOT NULL DEFAULT false,
    ADD COLUMN codigo_resultado text NULL,
    ADD COLUMN detalle_validacion jsonb NULL;

CREATE TABLE facturas_intentos (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id uuid NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    factura_id uuid NOT NULL,
    clave_idempotencia text NOT NULL,
    metodo text NOT NULL CHECK (metodo IN ('post', 'patch')),
    estado_previo text NOT NULL CHECK (estado_previo IN ('draft', 'validation_error', 'rejected')),
    payload jsonb NOT NULL,
    subtotal numeric(18, 2) NOT NULL,
    descuento numeric(18, 2) NOT NULL,
    impuesto numeric(18, 2) NOT NULL,
    total numeric(18, 2) NOT NULL,
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT facturas_intentos_factura_fk FOREIGN KEY (empresa_id, factura_id)
        REFERENCES facturas (empresa_id, id) ON DELETE CASCADE,
    CONSTRAINT facturas_intentos_clave_unica UNIQUE (empresa_id, clave_idempotencia)
);

CREATE INDEX ix_facturas_intentos_factura ON facturas_intentos (empresa_id, factura_id, created_at DESC);

CREATE FUNCTION impedir_cambio_factura_intento() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'un intento de emision no se puede modificar ni eliminar'
        USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER facturas_intentos_solo_insert
    BEFORE UPDATE OR DELETE ON facturas_intentos
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_factura_intento();

ALTER TABLE facturas_intentos ENABLE ROW LEVEL SECURITY;
ALTER TABLE facturas_intentos FORCE ROW LEVEL SECURITY;

CREATE POLICY facturas_intentos_select ON facturas_intentos
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY facturas_intentos_insert ON facturas_intentos
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE OR REPLACE FUNCTION factura_transicion_estado_permitida(desde text, hacia text) RETURNS boolean
    LANGUAGE sql
    IMMUTABLE
AS $$
    SELECT CASE
        WHEN desde = hacia THEN true
        WHEN desde = 'draft' AND hacia IN ('queued', 'submitting') THEN true
        WHEN desde = 'queued' AND hacia IN ('submitting', 'draft') THEN true
        WHEN desde IN ('validation_error', 'rejected') AND hacia = 'submitting' THEN true
        WHEN desde IN ('submitting', 'unknown')
            AND hacia IN ('authorized', 'rejected', 'validation_error', 'draft') THEN true
        WHEN desde = 'submitting' AND hacia = 'unknown' THEN true
        ELSE false
    END;
$$;

CREATE OR REPLACE FUNCTION impedir_cambio_factura_inmutable() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.estado = 'authorized' THEN
            RAISE EXCEPTION 'factura autorizada no se puede eliminar'
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;

    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.empresa_id IS DISTINCT FROM OLD.empresa_id
        OR NEW.created_by IS DISTINCT FROM OLD.created_by
        OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'campos inmutables de factura no se pueden cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado = 'authorized' THEN
        RAISE EXCEPTION 'factura autorizada no se puede modificar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.clave_idempotencia IS NOT NULL
        AND NEW.clave_idempotencia IS DISTINCT FROM OLD.clave_idempotencia
        AND NOT (
            NEW.clave_idempotencia IS NOT NULL
            AND OLD.estado IN ('draft', 'validation_error', 'rejected')
            AND NEW.estado = 'submitting'
        ) THEN
        RAISE EXCEPTION 'clave de idempotencia ya fijada no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado IS DISTINCT FROM NEW.estado
        AND NOT public.factura_transicion_estado_permitida(OLD.estado, NEW.estado)
        AND NOT (OLD.estado = 'draft' AND OLD.contenido_bloqueado
            AND NEW.estado IN ('authorized', 'rejected')) THEN
        RAISE EXCEPTION 'transicion de estado de factura no permitida'
            USING ERRCODE = 'check_violation';
    END IF;

    IF NOT OLD.contenido_bloqueado AND NEW.contenido_bloqueado
        AND NOT (OLD.estado IN ('submitting', 'unknown') AND NEW.estado = 'draft') THEN
        RAISE EXCEPTION 'el contenido solo se bloquea al liberar un envio sin confirmar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.contenido_bloqueado AND NOT NEW.contenido_bloqueado
        AND NEW.estado NOT IN ('validation_error', 'rejected', 'authorized') THEN
        RAISE EXCEPTION 'el contenido bloqueado solo se libera con una respuesta definitiva'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.numero IS NOT NULL AND NEW.numero IS DISTINCT FROM OLD.numero THEN
        RAISE EXCEPTION 'numero de factura ya fijado no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.cufe IS NOT NULL AND NEW.cufe IS DISTINCT FROM OLD.cufe THEN
        RAISE EXCEPTION 'cufe ya fijado no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.payload IS DISTINCT FROM OLD.payload
        OR NEW.subtotal IS DISTINCT FROM OLD.subtotal
        OR NEW.descuento IS DISTINCT FROM OLD.descuento
        OR NEW.impuesto IS DISTINCT FROM OLD.impuesto
        OR NEW.total IS DISTINCT FROM OLD.total THEN
        IF OLD.estado IS DISTINCT FROM NEW.estado
            OR OLD.estado NOT IN ('draft', 'validation_error', 'rejected')
            OR OLD.contenido_bloqueado THEN
            RAISE EXCEPTION 'solo borradores permiten cambiar contenido o totales'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;

    IF OLD.estado = NEW.estado AND OLD.estado NOT IN ('draft', 'submitting', 'unknown') THEN
        IF NEW.referencia_proveedor IS DISTINCT FROM OLD.referencia_proveedor
            OR NEW.mensaje_proveedor IS DISTINCT FROM OLD.mensaje_proveedor
            OR NEW.tiene_pdf IS DISTINCT FROM OLD.tiene_pdf
            OR NEW.tiene_xml IS DISTINCT FROM OLD.tiene_xml THEN
            RAISE EXCEPTION 'datos de proveedor no editables en este estado'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;

    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT SELECT, INSERT ON TABLE facturas_intentos TO coral_app;
    END IF;
END
$$;
