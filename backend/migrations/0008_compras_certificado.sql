CREATE TABLE compras_certificado (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    modalidad TEXT NOT NULL CHECK (modalidad IN ('cuenta_propia', 'reventa')),
    estado TEXT NOT NULL DEFAULT 'pendiente_pago' CHECK (estado IN (
        'pendiente_pago', 'pagada', 'orden_creada', 'cupo_disponible', 'solicitada',
        'kyc_pendiente', 'emitida', 'registrada', 'requiere_revision', 'reembolsada', 'cancelada'
    )),
    anios SMALLINT NOT NULL CHECK (anios IN (1, 2)),
    precio_cliente_cop NUMERIC(18, 2) NULL CHECK (
        precio_cliente_cop IS NULL
        OR (precio_cliente_cop > 0 AND precio_cliente_cop <> 'NaN'::numeric)
    ),
    costo_maticerts_cop NUMERIC(18, 2) NULL CHECK (
        costo_maticerts_cop IS NULL
        OR (costo_maticerts_cop > 0 AND costo_maticerts_cop <> 'NaN'::numeric)
    ),
    datos_titular JSONB NOT NULL CHECK (jsonb_typeof(datos_titular) = 'object'),
    terminos_version TEXT NOT NULL CHECK (terminos_version ~ '[^[:space:]]'),
    terminos_aceptados_at TIMESTAMPTZ NOT NULL,
    pasarela_preferencia_id TEXT NULL CHECK (
        pasarela_preferencia_id IS NULL OR pasarela_preferencia_id ~ '[^[:space:]]'
    ),
    pasarela_pago_id TEXT NULL CHECK (
        pasarela_pago_id IS NULL OR pasarela_pago_id ~ '[^[:space:]]'
    ),
    maticerts_orden_id UUID NULL,
    maticerts_pagada_at TIMESTAMPTZ NULL,
    maticerts_solicitud_id BIGINT NULL CHECK (maticerts_solicitud_id IS NULL OR maticerts_solicitud_id > 0),
    maticerts_solicitud_uuid UUID NULL,
    motivo_revision TEXT NULL CHECK (
        motivo_revision IS NULL OR motivo_revision ~ '[^[:space:]]'
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by UUID NOT NULL,
    CONSTRAINT compras_certificado_empresa_id_id_unica UNIQUE (empresa_id, id),
    CONSTRAINT compras_certificado_pago_unico UNIQUE (pasarela_pago_id),
    CONSTRAINT compras_certificado_orden_unica UNIQUE (maticerts_orden_id),
    CONSTRAINT compras_certificado_solicitud_unica UNIQUE (maticerts_solicitud_uuid),
    CONSTRAINT compras_certificado_precio_solo_en_reventa CHECK (
        (modalidad = 'reventa') = (precio_cliente_cop IS NOT NULL)
    ),
    CONSTRAINT compras_certificado_pasarela_solo_en_reventa CHECK (
        modalidad = 'reventa' OR (pasarela_preferencia_id IS NULL AND pasarela_pago_id IS NULL)
    ),
    CONSTRAINT compras_certificado_cobro_solo_en_reventa CHECK (
        modalidad = 'reventa' OR estado NOT IN ('pagada', 'reembolsada')
    ),
    CONSTRAINT compras_certificado_pagada_requiere_pago CHECK (
        modalidad = 'cuenta_propia'
        OR (
            (estado IN ('pendiente_pago', 'cancelada'))
            = (pasarela_pago_id IS NULL)
        )
    ),
    CONSTRAINT compras_certificado_orden_requiere_costo CHECK (
        maticerts_orden_id IS NULL OR costo_maticerts_cop IS NOT NULL
    ),
    CONSTRAINT compras_certificado_solicitud_completa CHECK (
        (maticerts_solicitud_id IS NULL) = (maticerts_solicitud_uuid IS NULL)
    ),
    CONSTRAINT compras_certificado_solicitud_requiere_orden CHECK (
        (maticerts_solicitud_id IS NULL AND maticerts_solicitud_uuid IS NULL)
        OR maticerts_orden_id IS NOT NULL
    ),
    CONSTRAINT compras_certificado_estado_coherente_con_referencias CHECK (
        CASE
            WHEN estado IN ('pendiente_pago', 'pagada') THEN
                maticerts_orden_id IS NULL
                AND maticerts_pagada_at IS NULL
                AND maticerts_solicitud_uuid IS NULL
            WHEN estado = 'cancelada' THEN
                maticerts_pagada_at IS NULL
                AND maticerts_solicitud_uuid IS NULL
                AND (modalidad = 'cuenta_propia' OR maticerts_orden_id IS NULL)
            WHEN estado = 'orden_creada' THEN
                maticerts_orden_id IS NOT NULL
                AND maticerts_pagada_at IS NULL
                AND maticerts_solicitud_uuid IS NULL
            WHEN estado = 'cupo_disponible' THEN
                maticerts_orden_id IS NOT NULL
                AND maticerts_pagada_at IS NOT NULL
                AND maticerts_solicitud_uuid IS NULL
            WHEN estado IN ('solicitada', 'kyc_pendiente', 'emitida', 'registrada') THEN
                maticerts_orden_id IS NOT NULL
                AND maticerts_pagada_at IS NOT NULL
                AND maticerts_solicitud_uuid IS NOT NULL
            ELSE
                maticerts_pagada_at IS NULL OR maticerts_orden_id IS NOT NULL
        END
    ),
    CONSTRAINT compras_certificado_revision_requiere_motivo CHECK (
        estado <> 'requiere_revision' OR motivo_revision IS NOT NULL
    )
);

CREATE INDEX ix_compras_certificado_empresa_created
    ON compras_certificado (empresa_id, created_at DESC);

CREATE INDEX ix_compras_certificado_estado
    ON compras_certificado (empresa_id, estado);

CREATE TABLE compras_certificado_eventos (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    empresa_id UUID NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    compra_id UUID NOT NULL,
    CONSTRAINT compras_certificado_eventos_compra_fk FOREIGN KEY (empresa_id, compra_id)
        REFERENCES compras_certificado (empresa_id, id) ON DELETE CASCADE,
    evento TEXT NOT NULL CHECK (evento ~ '[^[:space:]]'),
    detalle TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ix_compras_certificado_eventos_compra
    ON compras_certificado_eventos (empresa_id, compra_id, created_at DESC);

CREATE FUNCTION compra_certificado_transicion_comun(desde text, hacia text) RETURNS boolean
    LANGUAGE sql
    IMMUTABLE
AS $$
    SELECT CASE
        WHEN desde = 'orden_creada' AND hacia IN ('cupo_disponible', 'requiere_revision') THEN true
        WHEN desde = 'cupo_disponible' AND hacia IN ('solicitada', 'requiere_revision') THEN true
        WHEN desde = 'solicitada' AND hacia IN ('kyc_pendiente', 'requiere_revision') THEN true
        WHEN desde = 'kyc_pendiente' AND hacia IN ('emitida', 'requiere_revision') THEN true
        WHEN desde = 'emitida' AND hacia IN ('registrada', 'requiere_revision') THEN true
        WHEN desde = 'requiere_revision' AND hacia IN (
            'orden_creada', 'cupo_disponible', 'solicitada', 'kyc_pendiente', 'emitida', 'registrada'
        ) THEN true
        ELSE false
    END;
$$;

CREATE FUNCTION compra_certificado_transicion_permitida(modalidad text, desde text, hacia text)
    RETURNS boolean
    LANGUAGE sql
    IMMUTABLE
AS $$
    SELECT CASE
        WHEN desde = hacia THEN true
        WHEN modalidad = 'reventa' THEN CASE
            WHEN desde = 'pendiente_pago' AND hacia IN ('pagada', 'cancelada') THEN true
            WHEN desde = 'cancelada' AND hacia = 'requiere_revision' THEN true
            WHEN desde = 'pagada' AND hacia IN ('orden_creada', 'requiere_revision') THEN true
            WHEN desde = 'requiere_revision' AND hacia IN ('pagada', 'reembolsada') THEN true
            ELSE public.compra_certificado_transicion_comun(desde, hacia)
        END
        WHEN modalidad = 'cuenta_propia' THEN CASE
            WHEN desde = 'pendiente_pago' AND hacia IN ('orden_creada', 'requiere_revision', 'cancelada') THEN true
            WHEN desde = 'requiere_revision' AND hacia = 'cancelada' THEN true
            ELSE public.compra_certificado_transicion_comun(desde, hacia)
        END
        ELSE false
    END;
$$;

CREATE FUNCTION compras_certificado_forzar_inicio() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    NEW.estado := 'pendiente_pago';
    NEW.pasarela_preferencia_id := NULL;
    NEW.pasarela_pago_id := NULL;
    NEW.maticerts_orden_id := NULL;
    NEW.maticerts_pagada_at := NULL;
    NEW.costo_maticerts_cop := NULL;
    NEW.maticerts_solicitud_id := NULL;
    NEW.maticerts_solicitud_uuid := NULL;
    NEW.motivo_revision := NULL;
    RETURN NEW;
END;
$$;

CREATE TRIGGER compras_certificado_insert_inicial
    BEFORE INSERT ON compras_certificado
    FOR EACH ROW
    EXECUTE FUNCTION compras_certificado_forzar_inicio();

CREATE FUNCTION impedir_cambio_compra_certificado() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.estado <> 'pendiente_pago'
            OR OLD.pasarela_preferencia_id IS NOT NULL
            OR OLD.pasarela_pago_id IS NOT NULL THEN
            RAISE EXCEPTION 'compra de certificado con cobro iniciado no se puede eliminar'
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;

    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.empresa_id IS DISTINCT FROM OLD.empresa_id
        OR NEW.modalidad IS DISTINCT FROM OLD.modalidad
        OR NEW.created_by IS DISTINCT FROM OLD.created_by
        OR NEW.created_at IS DISTINCT FROM OLD.created_at
        OR NEW.anios IS DISTINCT FROM OLD.anios
        OR NEW.terminos_version IS DISTINCT FROM OLD.terminos_version
        OR NEW.terminos_aceptados_at IS DISTINCT FROM OLD.terminos_aceptados_at THEN
        RAISE EXCEPTION 'campos inmutables de compra de certificado no se pueden cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado IN ('registrada', 'reembolsada')
        OR (OLD.estado = 'cancelada' AND OLD.modalidad = 'cuenta_propia') THEN
        RAISE EXCEPTION 'compra de certificado finalizada no se puede modificar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado IS DISTINCT FROM NEW.estado
        AND NOT public.compra_certificado_transicion_permitida(OLD.modalidad, OLD.estado, NEW.estado) THEN
        RAISE EXCEPTION 'transicion de estado de compra de certificado no permitida'
            USING ERRCODE = 'check_violation';
    END IF;

    IF (NEW.precio_cliente_cop IS DISTINCT FROM OLD.precio_cliente_cop
        OR NEW.datos_titular IS DISTINCT FROM OLD.datos_titular)
        AND (OLD.estado <> 'pendiente_pago'
             OR NEW.estado <> 'pendiente_pago'
             OR OLD.pasarela_preferencia_id IS NOT NULL
             OR NEW.pasarela_preferencia_id IS NOT NULL
             OR OLD.pasarela_pago_id IS NOT NULL
             OR NEW.pasarela_pago_id IS NOT NULL
             OR OLD.maticerts_orden_id IS NOT NULL
             OR NEW.maticerts_orden_id IS NOT NULL) THEN
        RAISE EXCEPTION 'precio y datos del titular quedan fijos desde que se inicia el cobro'
            USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.pasarela_preferencia_id IS DISTINCT FROM OLD.pasarela_preferencia_id
        AND (OLD.estado <> 'pendiente_pago'
             OR NEW.estado <> 'pendiente_pago'
             OR OLD.pasarela_preferencia_id IS NOT NULL
             OR OLD.pasarela_pago_id IS NOT NULL) THEN
        RAISE EXCEPTION 'preferencia de pasarela ya fijada no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.pasarela_pago_id IS NOT NULL
        AND NEW.pasarela_pago_id IS DISTINCT FROM OLD.pasarela_pago_id THEN
        RAISE EXCEPTION 'pago de pasarela ya fijado no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.maticerts_orden_id IS NOT NULL
        AND (NEW.maticerts_orden_id IS DISTINCT FROM OLD.maticerts_orden_id
             OR NEW.costo_maticerts_cop IS DISTINCT FROM OLD.costo_maticerts_cop) THEN
        RAISE EXCEPTION 'orden MATICERTS ya fijada no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.maticerts_solicitud_uuid IS NOT NULL
        AND (NEW.maticerts_solicitud_uuid IS DISTINCT FROM OLD.maticerts_solicitud_uuid
             OR NEW.maticerts_solicitud_id IS DISTINCT FROM OLD.maticerts_solicitud_id) THEN
        RAISE EXCEPTION 'solicitud MATICERTS ya fijada no se puede cambiar'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.estado = 'pendiente_pago'
        AND NEW.estado = 'cancelada'
        AND (NEW.maticerts_orden_id IS NOT NULL OR NEW.costo_maticerts_cop IS NOT NULL) THEN
        RAISE EXCEPTION 'no se puede registrar orden MATICERTS al cancelar desde pendiente'
            USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.maticerts_pagada_at IS DISTINCT FROM OLD.maticerts_pagada_at THEN
        RAISE EXCEPTION 'pago de orden MATICERTS solo lo registra el sistema al confirmar cupo'
            USING ERRCODE = 'check_violation';
    END IF;

    IF OLD.maticerts_pagada_at IS NULL
        AND NEW.estado IN ('cupo_disponible', 'solicitada', 'kyc_pendiente', 'emitida', 'registrada') THEN
        NEW.maticerts_pagada_at := now();
    END IF;

    IF NEW.estado <> 'requiere_revision' THEN
        NEW.motivo_revision := NULL;
    END IF;

    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

CREATE TRIGGER compras_certificado_inmutabilidad
    BEFORE UPDATE OR DELETE ON compras_certificado
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_compra_certificado();

CREATE FUNCTION impedir_cambio_compra_certificado_evento() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'evento de compra de certificado no se puede modificar ni eliminar'
        USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER compras_certificado_eventos_solo_insert
    BEFORE UPDATE OR DELETE ON compras_certificado_eventos
    FOR EACH ROW
    EXECUTE FUNCTION impedir_cambio_compra_certificado_evento();

ALTER TABLE compras_certificado ENABLE ROW LEVEL SECURITY;
ALTER TABLE compras_certificado FORCE ROW LEVEL SECURITY;

ALTER TABLE compras_certificado_eventos ENABLE ROW LEVEL SECURITY;
ALTER TABLE compras_certificado_eventos FORCE ROW LEVEL SECURITY;

CREATE POLICY compras_certificado_all ON compras_certificado
    FOR ALL
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    )
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY compras_certificado_eventos_select ON compras_certificado_eventos
    FOR SELECT
    USING (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

CREATE POLICY compras_certificado_eventos_insert ON compras_certificado_eventos
    FOR INSERT
    WITH CHECK (
        empresa_id = NULLIF(current_setting('app.empresa_id', true), '')::uuid
    );

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app') THEN
        GRANT SELECT, INSERT, UPDATE ON TABLE compras_certificado TO coral_app;
        GRANT SELECT, INSERT ON TABLE compras_certificado_eventos TO coral_app;
    END IF;
END
$$;
