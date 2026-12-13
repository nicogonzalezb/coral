ALTER TABLE secretos_empresa
    ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now();

UPDATE secretos_empresa SET updated_at = created_at;
