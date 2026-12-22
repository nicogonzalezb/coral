CREATE TABLE notas_credito (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    factura_id UUID NOT NULL,
    estado TEXT NOT NULL DEFAULT 'draft' CHECK (estado IN (
        'draft', 'queued', 'submitting', 'authorized', 'rejected', 'unknown', 'validation_error'
    )),
    motivo_correccion_id TEXT NOT NULL CHECK (btrim(motivo_correccion_id) <> ''),
    observaciones TEXT NULL,
    borrador JSONB NOT NULL,
    subtotal NUMERIC(18, 2) NOT NULL,
    descuento NUMERIC(18, 2) NOT NULL,
    impuesto NUMERIC(18, 2) NOT NULL,
    total NUMERIC(18, 2) NOT NULL CHECK (total > 0),
    clave_idempotencia TEXT NULL,
    contenido_bloqueado BOOLEAN NOT NULL DEFAULT FALSE,
    intento_actual INTEGER NOT NULL DEFAULT 0 CHECK (intento_actual >= 0),
    referencia_proveedor TEXT NULL,
    numero_proveedor TEXT NULL,
    envio_proveedor_uuid TEXT NULL,
    mensaje_proveedor TEXT NULL,
    codigo_resultado TEXT NULL,
    detalle_validacion JSONB NULL,
    tiene_pdf BOOLEAN NOT NULL DEFAULT FALSE,
    tiene_xml BOOLEAN NOT NULL DEFAULT FALSE,
    emitida_en TIMESTAMPTZ NULL,
    created_by UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT notas_credito_empresa_id_id_unica UNIQUE (empresa_id, id),
    CONSTRAINT notas_credito_factura_fk FOREIGN KEY (empresa_id, factura_id)
        REFERENCES facturas (empresa_id, id) ON DELETE RESTRICT,
    CONSTRAINT notas_credito_autorizada_requiere_identidad CHECK (
        estado <> 'authorized' OR (numero_proveedor IS NOT NULL AND referencia_proveedor IS NOT NULL)
    )
);

CREATE UNIQUE INDEX ux_notas_credito_empresa_clave_idempotencia
    ON notas_credito (empresa_id, clave_idempotencia)
    WHERE clave_idempotencia IS NOT NULL;

CREATE UNIQUE INDEX ux_notas_credito_empresa_numero
    ON notas_credito (empresa_id, numero_proveedor)
    WHERE numero_proveedor IS NOT NULL;

CREATE INDEX ix_notas_credito_empresa_factura
    ON notas_credito (empresa_id, factura_id, created_at DESC);

CREATE INDEX ix_notas_credito_empresa_factura_estado
    ON notas_credito (empresa_id, factura_id, estado);

CREATE TABLE notas_credito_intentos (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    nota_credito_id UUID NOT NULL,
    clave_idempotencia TEXT NOT NULL,
    metodo TEXT NOT NULL CHECK (metodo IN ('post', 'patch')),
    estado_previo TEXT NOT NULL CHECK (estado_previo IN ('draft', 'validation_error', 'rejected')),
    borrador JSONB NOT NULL,
    subtotal NUMERIC(18, 2) NOT NULL,
    descuento NUMERIC(18, 2) NOT NULL,
    impuesto NUMERIC(18, 2) NOT NULL,
    total NUMERIC(18, 2) NOT NULL,
    created_by UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT notas_credito_intentos_nota_fk FOREIGN KEY (empresa_id, nota_credito_id)
        REFERENCES notas_credito (empresa_id, id) ON DELETE CASCADE,
    CONSTRAINT notas_credito_intentos_clave_unica UNIQUE (empresa_id, clave_idempotencia)
);

CREATE INDEX ix_notas_credito_intentos_nota
    ON notas_credito_intentos (empresa_id, nota_credito_id, created_at DESC);

CREATE TABLE notas_credito_eventos (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    nota_credito_id UUID NOT NULL,
    CONSTRAINT notas_credito_eventos_nota_fk FOREIGN KEY (empresa_id, nota_credito_id)
        REFERENCES notas_credito (empresa_id, id) ON DELETE CASCADE,
    evento TEXT NOT NULL,
    detalle TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ix_notas_credito_eventos_nota
    ON notas_credito_eventos (nota_credito_id, created_at DESC);

CREATE INDEX ix_notas_credito_eventos_empresa_nota
    ON notas_credito_eventos (empresa_id, nota_credito_id);

CREATE FUNCTION nota_credito_transicion_estado_permitida(desde text, hacia text) RETURNS boolean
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

CREATE FUNCTION notas_credito_forzar_borrador_en_insert() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    NEW.estado := 'draft';
    RETURN NEW;
END;
$$;

CREATE TRIGGER notas_credito_insert_solo_borrador
    BEFORE INSERT ON notas_credito
    FOR EACH ROW
    EXECUTE FUNCTION notas_credito_forzar_borrador_en_insert();

CREATE FUNCTION impedir_cambio_nota_credito_inmutable() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.estado = 'authorized' THEN
            RAISE EXCEPTION 'nota credito autorizada no se puede eliminar'
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;

    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.empresa_id IS DISTINCT FROM OLD.empresa_id
        OR NEW.factura_id IS DISTINCT FROM OLD.factura_id
        OR NEW.created_by IS DISTINCT FROM OLD.created_by
        OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'campos inmutables de nota credito no se pueden cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado = 'authorized' THEN
        RAISE EXCEPTION 'nota credito autorizada no se puede modificar'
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
        AND NOT public.nota_credito_transicion_estado_permitida(OLD.estado, NEW.estado)
        AND NOT (OLD.estado = 'draft' AND OLD.contenido_bloqueado
            AND NEW.estado IN ('authorized', 'rejected')) THEN
        RAISE EXCEPTION 'transicion de estado de nota credito no permitida'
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

    IF OLD.numero_proveedor IS NOT NULL
        AND NEW.numero_proveedor IS DISTINCT FROM OLD.numero_proveedor THEN
        RAISE EXCEPTION 'numero de nota credito ya fijado no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.referencia_proveedor IS NOT NULL
        AND NEW.referencia_proveedor IS DISTINCT FROM OLD.referencia_proveedor THEN
        RAISE EXCEPTION 'referencia de nota credito ya fijada no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.borrador IS DISTINCT FROM OLD.borrador
        OR NEW.motivo_correccion_id IS DISTINCT FROM OLD.motivo_correccion_id
        OR NEW.observaciones IS DISTINCT FROM OLD.observaciones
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
        IF NEW.envio_proveedor_uuid IS DISTINCT FROM OLD.envio_proveedor_uuid
            OR NEW.mensaje_proveedor IS DISTINCT FROM OLD.mensaje_proveedor
            OR NEW.tiene_pdf IS DISTINCT FROM OLD.tiene_pdf
            OR NEW.tiene_xml IS DISTINCT FROM OLD.tiene_xml
            OR NEW.emitida_en IS DISTINCT FROM OLD.emitida_en THEN
            RAISE EXCEPTION 'datos de proveedor no editables en este estado'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;

    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

CREATE TRIGGER notas_credito_inmutabilidad
    BEFORE UPDATE OR DELETE ON notas_credito
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_nota_credito_inmutable();

CREATE FUNCTION impedir_cambio_nota_credito_intento() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'un intento de emision de nota credito no se puede modificar ni eliminar'
        USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER notas_credito_intentos_solo_insert
    BEFORE UPDATE OR DELETE ON notas_credito_intentos
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_nota_credito_intento();

CREATE FUNCTION impedir_cambio_nota_credito_evento() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'evento de nota credito no se puede modificar ni eliminar'
        USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER notas_credito_eventos_solo_insert
    BEFORE UPDATE OR DELETE ON notas_credito_eventos
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_nota_credito_evento();

ALTER TABLE notas_credito ENABLE ROW LEVEL SECURITY;
ALTER TABLE notas_credito FORCE ROW LEVEL SECURITY;

ALTER TABLE notas_credito_intentos ENABLE ROW LEVEL SECURITY;
ALTER TABLE notas_credito_intentos FORCE ROW LEVEL SECURITY;

ALTER TABLE notas_credito_eventos ENABLE ROW LEVEL SECURITY;
ALTER TABLE notas_credito_eventos FORCE ROW LEVEL SECURITY;

CREATE POLICY notas_credito_all ON notas_credito
    FOR ALL
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    )
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY notas_credito_intentos_select ON notas_credito_intentos
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY notas_credito_intentos_insert ON notas_credito_intentos
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY notas_credito_eventos_select ON notas_credito_eventos
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY notas_credito_eventos_insert ON notas_credito_eventos
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT SELECT, INSERT, UPDATE ON TABLE notas_credito TO coral_app;
        GRANT SELECT, INSERT ON TABLE notas_credito_intentos TO coral_app;
        GRANT SELECT, INSERT ON TABLE notas_credito_eventos TO coral_app;
    END IF;
END
$$;

ALTER TABLE empresas
    ADD COLUMN resolucion_nc_prefijo text,
    ADD COLUMN resolucion_nc_numero text,
    ADD COLUMN resolucion_nc_rango_desde bigint,
    ADD COLUMN resolucion_nc_rango_hasta bigint,
    ADD COLUMN resolucion_nc_fecha_desde date,
    ADD COLUMN resolucion_nc_fecha_hasta date,
    ADD CONSTRAINT empresas_resolucion_nc_rango_desde_positivo
        CHECK (resolucion_nc_rango_desde IS NULL OR resolucion_nc_rango_desde >= 1),
    ADD CONSTRAINT empresas_resolucion_nc_rango_hasta_positivo
        CHECK (resolucion_nc_rango_hasta IS NULL OR resolucion_nc_rango_hasta >= 1),
    ADD CONSTRAINT empresas_resolucion_nc_rango_orden
        CHECK (resolucion_nc_rango_desde IS NULL OR resolucion_nc_rango_hasta IS NULL
               OR resolucion_nc_rango_hasta >= resolucion_nc_rango_desde),
    ADD CONSTRAINT empresas_resolucion_nc_fechas_orden
        CHECK (resolucion_nc_fecha_desde IS NULL OR resolucion_nc_fecha_hasta IS NULL
               OR resolucion_nc_fecha_hasta >= resolucion_nc_fecha_desde);
