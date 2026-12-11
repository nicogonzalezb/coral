ALTER TABLE usuarios_empresa
    ADD CONSTRAINT usuarios_empresa_rol_valido CHECK (rol IN ('admin', 'facturador'));

ALTER TABLE empresas
    ADD CONSTRAINT empresas_nit_unico UNIQUE (nit);

ALTER TABLE empresas
    ADD COLUMN resolucion_prefijo text,
    ADD COLUMN resolucion_numero text,
    ADD COLUMN resolucion_rango_desde bigint,
    ADD COLUMN resolucion_rango_hasta bigint,
    ADD COLUMN resolucion_fecha_desde date,
    ADD COLUMN resolucion_fecha_hasta date,
    ADD COLUMN regimen text,
    ADD COLUMN logo_url text,
    ADD COLUMN contacto_email text,
    ADD COLUMN contacto_telefono text,
    ADD COLUMN contacto_direccion text,
    ADD COLUMN maticerts_cuenta_id bigint,
    ADD CONSTRAINT empresas_resolucion_rango_desde_positivo
        CHECK (resolucion_rango_desde IS NULL OR resolucion_rango_desde >= 1),
    ADD CONSTRAINT empresas_resolucion_rango_orden
        CHECK (resolucion_rango_desde IS NULL OR resolucion_rango_hasta IS NULL
               OR resolucion_rango_hasta >= resolucion_rango_desde),
    ADD CONSTRAINT empresas_resolucion_fechas_orden
        CHECK (resolucion_fecha_desde IS NULL OR resolucion_fecha_hasta IS NULL
               OR resolucion_fecha_hasta >= resolucion_fecha_desde),
    ADD CONSTRAINT empresas_maticerts_cuenta_id_positiva
        CHECK (maticerts_cuenta_id IS NULL OR maticerts_cuenta_id > 0);
