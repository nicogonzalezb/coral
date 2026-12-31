import React, { useEffect, useId, useRef, useState } from "react";
import { ArrowRight, Info } from "lucide-react";
import { ApiError } from "./api";
import { createCompany, getAccountingRegimes, getCompany, updateCompany } from "./admin-api";
import type {
  AccountingRegime,
  CompanyData,
  CompanySettings,
  Environment,
} from "./admin-api";
import { LogoFailureNotice, LogoField, useCompanyLogo } from "./company-logo";
import type { LogoFailure } from "./company-logo";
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
] as const;

const certificateAccountHelpText =
  "Es el número de tu cuenta en MATICERTS, el servicio con el que se obtiene el certificado digital para firmar facturas. No es el certificado en sí. Puedes dejar este campo vacío y completarlo más adelante, antes de necesitarlo para facturar en producción.";

const certificateNoticeText =
  "Para emitir facturas reales en producción necesitas un certificado digital de firma real y vigente, a nombre del NIT de tu empresa. El certificado de prueba es distinto: se asigna automáticamente para ensayar y no sirve para facturas reales.";

const regimeHelpText =
  "El régimen indica cómo está clasificada tu empresa ante la DIAN para efectos de impuestos, en particular si es o no responsable de IVA. Este dato aparece en el RUT o te lo puede confirmar tu contador. Es distinto de las demás responsabilidades fiscales del RUT, que detallan obligaciones específicas como retención en la fuente o facturación electrónica.";

function useAccountingRegimes() {
  const [regimes, setRegimes] = useState<AccountingRegime[] | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let cancelled = false;
    getAccountingRegimes()
      .then(({ items }) => !cancelled && setRegimes(items))
      .catch(() => !cancelled && setFailed(true));
    return () => {
      cancelled = true;
    };
  }, []);
  return { regimes, failed };
}

function RegimeField({
  value,
  savedValue,
  error,
  onChange,
}: {
  value: string;
  savedValue: string;
  error?: string;
  onChange: (value: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const inputId = useId();
  const helpId = useId();
  const errorId = useId();
  const loadErrorId = useId();
  const { regimes, failed } = useAccountingRegimes();
  const savedOutsideOptions =
    savedValue !== "" && !regimes?.some((regime) => regime.code === savedValue);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const helpRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    function handleClick(event: MouseEvent) {
      const target = event.target;
      if (
        target instanceof Node &&
        (buttonRef.current?.contains(target) || helpRef.current?.contains(target))
      ) {
        return;
      }
      setOpen(false);
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      const active = document.activeElement;
      const focusInHelp =
        active instanceof Node &&
        (buttonRef.current?.contains(active) || helpRef.current?.contains(active));
      event.preventDefault();
      setOpen(false);
      if (focusInHelp) buttonRef.current?.focus();
    }
    document.addEventListener("click", handleClick);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("click", handleClick);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

  const describedBy =
    [open ? helpId : null, failed ? loadErrorId : null, error ? errorId : null]
      .filter(Boolean)
      .join(" ") || undefined;

  return (
    <div className="field-with-help">
      <div className="field-label-row">
        <label htmlFor={inputId}>Régimen</label>
        <button
          ref={buttonRef}
          type="button"
          className="field-help-btn"
          aria-label="Información sobre Régimen"
          aria-expanded={open}
          aria-controls={open ? helpId : undefined}
          onClick={() => setOpen((current) => !current)}
        >
          <Info size={14} aria-hidden="true" />
        </button>
      </div>
      <select
        id={inputId}
        name="regime"
        value={value}
        aria-describedby={describedBy}
        onChange={(e) => onChange(e.target.value)}
      >
        <option value="">Sin especificar</option>
        {savedOutsideOptions && (
          <option value={savedValue}>
            {regimes ? "Valor anterior" : "Valor actual"}: {savedValue}
          </option>
        )}
        {regimes?.map((regime) => (
          <option key={regime.code} value={regime.code}>
            {regime.description}
          </option>
        ))}
      </select>
      {failed && (
        <small id={loadErrorId} className="field-error" role="alert">
          No se pudieron cargar las opciones de régimen. El valor actual no cambia y puedes guardar
          el resto de los datos.
        </small>
      )}
      {open && (
        <div id={helpId} ref={helpRef} className="field-help">
          <p>{regimeHelpText}</p>
        </div>
      )}
      {error && (
        <small id={errorId} className="field-error" role="alert">
          {error}
        </small>
      )}
    </div>
  );
}

function EnvironmentNotice({ saved }: { saved: Environment | null }) {
  const production = saved === "production";
  return (
    <div
      className={`notice ${production ? "production-notice" : ""}`}
      role="region"
      aria-label="Ambiente de la empresa"
    >
      {production ? (
        <p>
          Tu empresa está en el ambiente de producción. Las facturas que emitas son reales y tienen
          validez fiscal.
        </p>
      ) : (
        <>
          <p>
            {saved ? "Tu empresa está" : "Tu empresa empieza"} en el ambiente de pruebas. Así puedes
            conocer Coral y comprobar que todo funcione sin emitir facturas con validez fiscal.
            Seguirá en pruebas mientras realizas las pruebas de habilitación ante la DIAN. Cuando
            termines ese proceso podrás pasar a producción para emitir facturas reales.
          </p>
          <p>
            Usar este ambiente no completa por sí solo la habilitación, porque aquí la respuesta de
            la DIAN es simulada.
          </p>
        </>
      )}
      <p>{certificateNoticeText}</p>
    </div>
  );
}

type Values = Record<string, string>;

function valuesFrom(company: CompanySettings | null): Values {
  const values: Values = {
    nit: company?.nit ?? "",
    dv: company?.dv ?? "",
    legal_name: company?.legal_name ?? "",
    environment: company?.environment ?? "sandbox",
  };
  for (const [key] of optionalFields) values[key] = String(company?.[key] ?? "");
  values.maticerts_account_id = String(company?.maticerts_account_id ?? "");
  for (const [key] of resolutionFields)
    values[`resolution.${key}`] = String(company?.resolution?.[key] ?? "");
  return values;
}

const hasResolution = (values: Values) =>
  resolutionFields.some(([key]) => values[`resolution.${key}`].trim() !== "");

function dataFrom(values: Values, logoUrl: string | null): CompanyData {
  const optional = (key: string) => values[key].trim() || null;
  const text = (key: string) => values[`resolution.${key}`].trim();
  return {
    nit: values.nit.trim(),
    dv: values.dv.trim(),
    legal_name: values.legal_name.trim(),
    environment: values.environment as Environment,
    regime: values.regime || null,
    logo_url: logoUrl,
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
  logoFailure,
  onLogoFailureChange,
  onSaved,
}: {
  companyId: string | null;
  logoFailure: LogoFailure | null;
  onLogoFailureChange: (failure: LogoFailure | null) => void;
  onSaved: (company: CompanySettings, logoFailure: LogoFailure | null) => void;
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
  return (
    <CompanyForm
      company={company}
      logoFailure={logoFailure}
      onLogoFailureChange={onLogoFailureChange}
      onSaved={onSaved}
    />
  );
}

function CompanyForm({
  company,
  logoFailure,
  onLogoFailureChange,
  onSaved,
}: {
  company: CompanySettings | null;
  logoFailure: LogoFailure | null;
  onLogoFailureChange: (failure: LogoFailure | null) => void;
  onSaved: (company: CompanySettings, logoFailure: LogoFailure | null) => void;
}) {
  const [current, setCurrent] = useState(company);
  const currentLogoFailure =
    logoFailure && logoFailure.companyId === current?.id ? logoFailure : null;
  const logo = useCompanyLogo(company?.id ?? null, currentLogoFailure);
  const [values, setValues] = useState(() => valuesFrom(company));
  const [fields, setFields] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  const [savedNotice, setSavedNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(company?.maticerts_account_id != null);
  const certificateAccountHelpId = useId();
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
          setSavedNotice("");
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
    const logoUrl = logo.change?.kind === "remove" ? null : (current?.logo_url ?? null);
    const data = dataFrom(values, logoUrl);
    const goesLive = data.environment === "production" && current?.environment !== "production";
    if (goesLive && !window.confirm("Vas a configurar producción: las emisiones tendrán efectos fiscales. ¿Continuar?"))
      return;
    setBusy(true);
    setError("");
    setFields({});
    setSavedNotice("");
    try {
      const result = current
        ? await updateCompany(current.id, data)
        : await createCompany({ ...data, environment: "sandbox" });
      const failure = await logo.save(result.id);
      setCurrent(result);
      setValues(valuesFrom(result));
      setSavedNotice(failure ? "" : "Empresa guardada.");
      onLogoFailureChange(failure);
      onSaved(result, failure);
    } catch (e) {
      setError((e as Error).message);
      if (e instanceof ApiError) {
        setFields(e.fields);
        if (e.fields.maticerts_account_id) setAdvancedOpen(true);
      }
    } finally {
      setBusy(false);
    }
  }
  async function retryLogo(companyId: string) {
    setBusy(true);
    setError("");
    const failure = await logo.save(companyId);
    onLogoFailureChange(failure);
    if (!failure) setSavedNotice("Logo actualizado.");
    setBusy(false);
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
      {currentLogoFailure && (
        <LogoFailureNotice
          failure={currentLogoFailure}
          busy={busy || logo.checking}
          onRetry={() => void retryLogo(currentLogoFailure.companyId)}
        />
      )}
      {savedNotice && (
        <div role="status" className="notice">
          {savedNotice}
        </div>
      )}
      <EnvironmentNotice saved={current?.environment ?? null} />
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
          {current && (
            <label>
              Ambiente
              <select
                name="environment"
                value={values.environment}
                onChange={(e) => {
                  setSavedNotice("");
                  setValues((v) => ({ ...v, environment: e.target.value }));
                }}
              >
                <option value="sandbox">Sandbox · pruebas</option>
                <option value="production">Producción</option>
              </select>
            </label>
          )}
          {optionalFields.map(([key, label, type]) =>
            key === "regime" ? (
              <RegimeField
                key={key}
                value={values.regime}
                savedValue={current?.regime ?? ""}
                error={fields.regime}
                onChange={(nextValue) => {
                  setSavedNotice("");
                  setValues((v) => ({ ...v, regime: nextValue }));
                }}
              />
            ) : (
              input(key, label, type)
            ),
          )}
        </div>
        <LogoField
          logo={logo}
          previousUrl={current?.logo_url ?? null}
          serverError={fields.logo_url}
          busy={busy}
          onChanged={() => {
            setSavedNotice("");
            onLogoFailureChange(null);
          }}
        />
        <details
          className="advanced-options"
          open={advancedOpen}
          onToggle={(e) => setAdvancedOpen(e.currentTarget.open)}
          onInvalid={(e) => {
            e.currentTarget.open = true;
          }}
        >
          <summary>Opciones avanzadas</summary>
          <div className="fields-grid">
            {input("maticerts_account_id", "Cuenta de certificados (número)", "number", {
              "aria-describedby": certificateAccountHelpId,
            })}
          </div>
          <p id={certificateAccountHelpId} className="small muted">
            {certificateAccountHelpText}
          </p>
        </details>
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
        <button className="btn btn-primary" disabled={busy || logo.checking}>
          {busy ? "Guardando…" : current ? "Guardar cambios" : "Crear empresa"}
          <ArrowRight size={16} />
        </button>
      </p>
    </form>
  );
}
