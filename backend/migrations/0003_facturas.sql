CREATE TABLE facturas (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    estado TEXT NOT NULL DEFAULT 'draft' CHECK (estado IN ('draft', 'queued', 'submitting', 'authorized', 'rejected', 'unknown')),
    numero TEXT NULL,
    payload JSONB NOT NULL,
    subtotal NUMERIC(18, 2) NOT NULL,
    descuento NUMERIC(18, 2) NOT NULL,
    impuesto NUMERIC(18, 2) NOT NULL,
    total NUMERIC(18, 2) NOT NULL,
    clave_idempotencia TEXT NULL,
    referencia_proveedor TEXT NULL,
    cufe TEXT NULL,
    mensaje_proveedor TEXT NULL,
    tiene_pdf BOOLEAN NOT NULL DEFAULT FALSE,
    tiene_xml BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by UUID NOT NULL,
    CONSTRAINT facturas_empresa_id_id_unica UNIQUE (empresa_id, id),
    CONSTRAINT facturas_clave_idempotencia_unica UNIQUE (empresa_id, clave_idempotencia),
    CONSTRAINT facturas_autorizada_requiere_identidad CHECK (
        estado <> 'authorized' OR (numero IS NOT NULL AND cufe IS NOT NULL)
    )
);

CREATE UNIQUE INDEX ux_facturas_empresa_numero ON facturas (empresa_id, numero)
    WHERE numero IS NOT NULL;

CREATE INDEX ix_facturas_empresa_created ON facturas (empresa_id, created_at DESC);

CREATE TABLE facturas_eventos (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    factura_id UUID NOT NULL,
    CONSTRAINT facturas_eventos_factura_fk FOREIGN KEY (empresa_id, factura_id)
        REFERENCES facturas (empresa_id, id) ON DELETE CASCADE,
    evento TEXT NOT NULL,
    detalle TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ix_facturas_eventos_factura ON facturas_eventos (factura_id, created_at DESC);
CREATE INDEX ix_facturas_eventos_empresa_factura ON facturas_eventos (empresa_id, factura_id);

CREATE FUNCTION factura_transicion_estado_permitida(desde text, hacia text) RETURNS boolean
    LANGUAGE sql
    IMMUTABLE
AS $$
    SELECT CASE
        WHEN desde = hacia THEN true
        WHEN desde = 'draft' AND hacia IN ('queued', 'submitting') THEN true
        WHEN desde = 'queued' AND hacia IN ('submitting', 'draft') THEN true
        WHEN desde = 'submitting' AND hacia IN ('authorized', 'rejected', 'unknown') THEN true
        WHEN desde = 'unknown' AND hacia IN ('authorized', 'rejected') THEN true
        ELSE false
    END;
$$;

CREATE FUNCTION facturas_forzar_borrador_en_insert() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    NEW.estado := 'draft';
    RETURN NEW;
END;
$$;

CREATE TRIGGER facturas_insert_solo_borrador
    BEFORE INSERT ON facturas
    FOR EACH ROW
    EXECUTE FUNCTION facturas_forzar_borrador_en_insert();

CREATE FUNCTION impedir_cambio_factura_inmutable() RETURNS trigger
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

    IF OLD.clave_idempotencia IS NOT NULL
        AND NEW.clave_idempotencia IS DISTINCT FROM OLD.clave_idempotencia THEN
        RAISE EXCEPTION 'clave de idempotencia ya fijada no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado = 'authorized' THEN
        RAISE EXCEPTION 'factura autorizada no se puede modificar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado IS DISTINCT FROM NEW.estado
        AND NOT public.factura_transicion_estado_permitida(OLD.estado, NEW.estado) THEN
        RAISE EXCEPTION 'transicion de estado de factura no permitida'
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

    IF OLD.estado <> 'draft' OR NEW.estado <> 'draft' THEN
        IF NEW.payload IS DISTINCT FROM OLD.payload
            OR NEW.subtotal IS DISTINCT FROM OLD.subtotal
            OR NEW.descuento IS DISTINCT FROM OLD.descuento
            OR NEW.impuesto IS DISTINCT FROM OLD.impuesto
            OR NEW.total IS DISTINCT FROM OLD.total THEN
            RAISE EXCEPTION 'solo borradores permiten cambiar contenido o totales'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;

    IF OLD.estado NOT IN ('draft', 'submitting', 'unknown') THEN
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

CREATE TRIGGER facturas_inmutabilidad
    BEFORE UPDATE OR DELETE ON facturas
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_factura_inmutable();

CREATE FUNCTION impedir_cambio_factura_evento() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'evento de factura no se puede modificar ni eliminar'
        USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER facturas_eventos_solo_insert
    BEFORE UPDATE OR DELETE ON facturas_eventos
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_factura_evento();

ALTER TABLE facturas ENABLE ROW LEVEL SECURITY;
ALTER TABLE facturas FORCE ROW LEVEL SECURITY;

ALTER TABLE facturas_eventos ENABLE ROW LEVEL SECURITY;
ALTER TABLE facturas_eventos FORCE ROW LEVEL SECURITY;

CREATE POLICY facturas_all ON facturas
    FOR ALL
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    )
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY facturas_eventos_select ON facturas_eventos
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY facturas_eventos_insert ON facturas_eventos
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT SELECT, INSERT, UPDATE ON TABLE facturas TO coral_app;
        GRANT SELECT, INSERT ON TABLE facturas_eventos TO coral_app;
    END IF;
END
$$;