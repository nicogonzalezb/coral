import React, { useCallback, useEffect, useState } from "react";
import { ApiError } from "./api";
import { deleteToken, getTokenStatus, retryMatiasConnection, saveToken } from "./admin-api";
import type { Environment, TokenStatus } from "./admin-api";
import {
  AutomaticConnection,
  environmentPhrase,
  isAutomatic,
  isConnected,
} from "./matias-connection";
import { ErrorBox } from "./ui";

const environmentLabel = (environment: Environment) =>
  environment === "production" ? "Producción" : "Sandbox";
function confirmsSave(status: TokenStatus) {
  if (isAutomatic(status))
    return (
      !isConnected(status) ||
      window.confirm("¿Dejar la conexión automática y usar un token propio?")
    );
  return !status.configured || window.confirm("¿Reemplazar el token guardado?");
}
const updatedAt = (value: string) =>
  new Intl.DateTimeFormat("es-CO", {
    dateStyle: "long",
    timeStyle: "short",
    timeZone: "America/Bogota",
  }).format(new Date(value));

export function TokenScreen({
  companyId,
  environment,
  onChanged,
  onReviewInvoices,
}: {
  companyId: string;
  environment: Environment;
  onChanged: () => void;
  onReviewInvoices: () => void;
}) {
  const [status, setStatus] = useState<TokenStatus | null>(null);
  const [token, setToken] = useState("");
  const [error, setError] = useState("");
  const [fieldError, setFieldError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [blockedByInvoices, setBlockedByInvoices] = useState(false);
  const load = useCallback(async () => {
    setError("");
    try {
      setStatus(await getTokenStatus(companyId));
    } catch (e) {
      setError((e as Error).message);
    }
  }, [companyId]);
  useEffect(() => {
    void load();
  }, [load]);
  async function run(action: () => Promise<TokenStatus>, done: (result: TokenStatus) => string) {
    setBusy(true);
    setError("");
    setFieldError("");
    setNotice("");
    setBlockedByInvoices(false);
    try {
      const result = await action();
      setStatus(result);
      setNotice(done(result));
      onChanged();
    } catch (e) {
      setError((e as Error).message);
      if (e instanceof ApiError) {
        setFieldError(e.fields.token ?? "");
        setBlockedByInvoices(e.code === "invoices_in_flight");
      }
    } finally {
      setBusy(false);
    }
  }
  function submit(event: React.FormEvent) {
    event.preventDefault();
    if (!status || !confirmsSave(status)) return;
    void run(async () => {
      const result = await saveToken(companyId, token.trim(), environment);
      setToken("");
      return result;
    }, () => "Token guardado.");
  }
  function retry() {
    void run(
      () => retryMatiasConnection(companyId),
      (result) =>
        isConnected(result)
          ? "Conexión con Matías lista."
          : "Lo intentamos de nuevo y la conexión aún no está lista.",
    );
  }
  function remove() {
    if (!window.confirm("¿Borrar el token? No podrás emitir ni consultar hasta guardar otro.")) return;
    void run(() => deleteToken(companyId), () => "Token borrado.");
  }
  const automatic = status !== null && isAutomatic(status);
  const tokenForm = status && (
    <form className="form-section" onSubmit={submit}>
      <div className="fields-grid">
        <label className="wide">
          {status.configured && !automatic ? "Nuevo token" : "Token"} de{" "}
          {environmentLabel(environment)}
          <input
            name="token"
            type="password"
            autoComplete="off"
            required
            maxLength={4096}
            value={token}
            onChange={(e) => setToken(e.target.value)}
          />
          {fieldError && (
            <small className="field-error" role="alert">
              {fieldError}
            </small>
          )}
        </label>
      </div>
      {environment === "production" && (
        <p className="muted">
          Antes de guardar, Coral confirma con Matías que el token pertenece al NIT de tu empresa.
        </p>
      )}
      <p className="actions">
        <button className="btn btn-primary" disabled={busy}>
          {status.configured && !automatic ? "Reemplazar token" : "Guardar token"}
        </button>
        {status.configured && !automatic && (
          <button type="button" className="btn btn-secondary" disabled={busy} onClick={remove}>
            Borrar token
          </button>
        )}
      </p>
    </form>
  );
  return (
    <>
      <div className="page-heading">
        <div>
          <div className="eyebrow">CONFIGURACIÓN</div>
          <h1>
            Conexión con Matías<span className="red-dot">.</span>
          </h1>
          <p className="muted">Matías es el proveedor que envía tus facturas a la DIAN.</p>
        </div>
      </div>
      <ErrorBox message={error} />
      {blockedByInvoices && (
        <div className="notice">
          <p>
            Abre cada factura «enviando» o «por confirmar» y usa «Consultar resultado del
            proveedor». Cuando tengan resultado podrás cambiar la conexión. Si Matías no puede dar
            uno, un administrador puede usar «Liberar factura atascada» desde el detalle.
          </p>
          <button type="button" className="btn btn-secondary" onClick={onReviewInvoices}>
            Ver facturas para conciliar
          </button>
        </div>
      )}
      {notice && (
        <div role="status" className="notice">
          {notice}
        </div>
      )}
      {!status ? (
        error ? (
          <button className="btn btn-secondary" onClick={() => void load()}>
            Reintentar
          </button>
        ) : (
          <div role="status" className="empty">
            Consultando la conexión…
          </div>
        )
      ) : automatic ? (
        <>
          <AutomaticConnection
            status={status}
            environment={environment}
            busy={busy}
            onRetry={retry}
          />
          <details>
            <summary>Opción avanzada: usar un token propio de Matías</summary>
            <p className="muted">
              Úsala solo si tu empresa ya tiene su propia cuenta de Matías. Al guardar un token,
              Coral deja de administrar la conexión automática.
            </p>
            {tokenForm}
          </details>
        </>
      ) : (
        <>
          <p>
            {status.casa_software_available
              ? "Esta empresa usa un token propio de Matías. Si lo borras, podrás usar la conexión automática."
              : `En esta instalación debes ingresar tu propio token de Matías. Debe ser del ambiente de ${environmentPhrase(environment)}.`}
          </p>
          <div className="notice">
            {status.configured && status.environment && status.updated_at
              ? `Token configurado para ${environmentLabel(status.environment)}. Última actualización: ${updatedAt(status.updated_at)}.`
              : "No hay token guardado."}
          </div>
          <p className="muted">El token se guarda cifrado y no se vuelve a mostrar.</p>
          {tokenForm}
        </>
      )}
    </>
  );
}
