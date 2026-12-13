import React, { useEffect, useState } from "react";
import { ArrowRight } from "lucide-react";
import { ApiError } from "./api";
import { createCompany, getCompany, updateCompany } from "./admin-api";
import type { CompanyData, CompanySettings, Environment } from "./admin-api";
import { ErrorBox } from "./ui";

const resolutionFields = [
  ["number", "Número de resolución", "text"],
  ["prefix", "Prefijo", "text"],
  ["range_from", "Rango desde", "number"],
  ["range_to", "Rango hasta", "number"],
  ["valid_from", "Vigente desde", "date"],
  ["valid_to", "Vigente hasta", "date"],
] as const;
const optionalFields = [
  ["regime", "Régimen", "text"],
  ["contact_email", "Correo de contacto", "email"],
  ["contact_phone", "Teléfono de contacto", "tel"],
  ["contact_address", "Dirección de contacto", "text"],
  ["logo_url", "Dirección del logo (https)", "url"],
  ["maticerts_account_id", "Cuenta de certificados (número)", "number"],
] as const;

type Values = Record<string, string>;

function valuesFrom(company: CompanySettings | null): Values {
  const values: Values = {
    nit: company?.nit ?? "",
    dv: company?.dv ?? "",
    legal_name: company?.legal_name ?? "",
    environment: company?.environment ?? "sandbox",
  };
  for (const [key] of optionalFields) values[key] = String(company?.[key] ?? "");
  for (const [key] of resolutionFields)
    values[`resolution.${key}`] = String(company?.resolution?.[key] ?? "");
  return values;
}

const hasResolution = (values: Values) =>
  resolutionFields.some(([key]) => values[`resolution.${key}`].trim() !== "");

function dataFrom(values: Values): CompanyData {
  const optional = (key: string) => values[key].trim() || null;
  const text = (key: string) => values[`resolution.${key}`].trim();
  return {
    nit: values.nit.trim(),
    dv: values.dv.trim(),
    legal_name: values.legal_name.trim(),
    environment: values.environment as Environment,
    regime: optional("regime"),
    logo_url: optional("logo_url"),
    contact_email: optional("contact_email"),
    contact_phone: optional("contact_phone"),
    contact_address: optional("contact_address"),
    maticerts_account_id: optional("maticerts_account_id")
      ? Number(values.maticerts_account_id)
      : null,
    resolution: hasResolution(values)
      ? {
          number: text("number"),
          prefix: text("prefix"),
          range_from: Number(text("range_from")),
          range_to: Number(text("range_to")),
          valid_from: text("valid_from"),
          valid_to: text("valid_to"),
        }
      : null,
  };
}

export function CompanyScreen({
  companyId,
  onSaved,
}: {
  companyId: string | null;
  onSaved: (company: CompanySettings) => void;
}) {
  const [company, setCompany] = useState<CompanySettings | null>(null);
  const [loading, setLoading] = useState(companyId !== null);
  const [loadError, setLoadError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!companyId) return;
    let cancelled = false;
    setLoading(true);
    setLoadError("");
    getCompany(companyId)
      .then((value) => !cancelled && setCompany(value))
      .catch((e) => !cancelled && setLoadError(e.message))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [companyId, attempt]);
  if (loading)
    return (
      <div role="status" className="empty">
        Cargando la empresa…
      </div>
    );
  if (loadError)
    return (
      <>
        <ErrorBox message={loadError} />
        <button className="btn btn-secondary" onClick={() => setAttempt((n) => n + 1)}>
          Reintentar
        </button>
      </>
    );
  return <CompanyForm company={company} onSaved={onSaved} />;
}

function CompanyForm({
  company,
  onSaved,
}: {
  company: CompanySettings | null;
  onSaved: (company: CompanySettings) => void;
}) {
  const [current, setCurrent] = useState(company);
  const [values, setValues] = useState(() => valuesFrom(company));
  const [fields, setFields] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const input = (
    name: string,
    label: string,
    type: string,
    extra: React.InputHTMLAttributes<HTMLInputElement> = {},
  ) => (
    <label key={name}>
      {label}
      <input
        name={name}
        type={type}
        value={values[name]}
        onChange={(e) => {
          setSaved(false);
          setValues((v) => ({ ...v, [name]: e.target.value }));
        }}
        {...extra}
      />
      {fields[name] && (
        <small className="field-error" role="alert">
          {fields[name]}
        </small>
      )}
    </label>
  );
  async function submit(event: React.FormEvent) {
    event.preventDefault();
    const data = dataFrom(values);
    const goesLive = data.environment === "production" && current?.environment !== "production";
    if (goesLive && !window.confirm("Vas a configurar producción: las emisiones tendrán efectos fiscales. ¿Continuar?"))
      return;
    setBusy(true);
    setError("");
    setFields({});
    setSaved(false);
    try {
      const result = current
        ? await updateCompany(current.id, data)
        : await createCompany(data);
      setCurrent(result);
      setValues(valuesFrom(result));
      setSaved(true);
      onSaved(result);
    } catch (e) {
      setError((e as Error).message);
      if (e instanceof ApiError) setFields(e.fields);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form onSubmit={submit}>
      <div className="page-heading">
        <div>
          <div className="eyebrow">CONFIGURACIÓN</div>
          <h1>
            {current ? "Datos de la empresa" : "Crea tu empresa"}
            <span className="red-dot">.</span>
          </h1>
          <p className="muted">
            {current
              ? "Identidad, contacto y resolución de numeración."
              : "Esta instalación factura por una sola empresa. Quedarás como administrador."}
          </p>
        </div>
      </div>
      <ErrorBox message={error} />
      {saved && (
        <div role="status" className="notice">
          Empresa guardada.
        </div>
      )}
      <section className="form-section">
        <div className="fields-grid">
          {input("legal_name", "Razón social", "text", { required: true, maxLength: 200 })}
          {input("nit", "NIT sin dígito de verificación", "text", {
            required: true,
            inputMode: "numeric",
            pattern: "[1-9][0-9]{5,14}",
          })}
          {input("dv", "DV", "text", {
            required: true,
            inputMode: "numeric",
            pattern: "[0-9]",
            maxLength: 1,
          })}
          <label>
            Ambiente
            <select
              name="environment"
              value={values.environment}
              onChange={(e) => {
                setSaved(false);
                setValues((v) => ({ ...v, environment: e.target.value }));
              }}
            >
              <option value="sandbox">Sandbox · pruebas</option>
              <option value="production">Producción</option>
            </select>
          </label>
          {optionalFields.map(([key, label, type]) => input(key, label, type))}
        </div>
      </section>
      <section className="form-section">
        <div className="section-heading">
          <div>
            <div className="eyebrow">RESOLUCIÓN DE NUMERACIÓN</div>
            <h2>Opcional hasta que vayas a emitir</h2>
          </div>
          <span className="small muted">Si llenas un campo, llénalos todos.</span>
        </div>
        <div className="fields-grid">
          {resolutionFields.map(([key, label, type]) =>
            input(`resolution.${key}`, label, type, { required: hasResolution(values) }),
          )}
        </div>
      </section>
      <p className="actions">
        <button className="btn btn-primary" disabled={busy}>
          {busy ? "Guardando…" : current ? "Guardar cambios" : "Crear empresa"}
          <ArrowRight size={16} />
        </button>
      </p>
    </form>
  );
}
