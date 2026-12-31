import { useEffect, useState } from "react";
import { getTokenStatus } from "./admin-api";
import type { TokenStatus } from "./admin-api";

function nextStep(status: TokenStatus | null, justCreated: boolean) {
  if (status?.configured === false) {
    if (status.provisioning_status.startsWith("error"))
      return "Tu empresa está guardada, pero la conexión con Matías falló. Revísala para poder emitir.";
    return "Siguiente paso: completa la conexión con Matías para poder emitir.";
  }
  if (!justCreated) return "";
  return status?.configured
    ? "Tu empresa quedó conectada con Matías. Puedes revisar la conexión."
    : "Tu empresa está guardada. Siguiente paso: revisa la conexión con Matías.";
}

export function MatiasNextStep({
  companyId,
  justCreated,
  onOpen,
}: {
  companyId: string;
  justCreated: boolean;
  onOpen: () => void;
}) {
  const [result, setResult] = useState<{ status: TokenStatus | null } | null>(null);
  useEffect(() => {
    let cancelled = false;
    getTokenStatus(companyId)
      .then((status) => !cancelled && setResult({ status }))
      .catch(() => !cancelled && setResult({ status: null }));
    return () => {
      cancelled = true;
    };
  }, [companyId]);
  const message = result && nextStep(result.status, justCreated);
  if (!message) return null;
  return (
    <div className="notice" role="region" aria-label="Conexión con Matías">
      <p>{message}</p>
      <button type="button" className="btn btn-secondary" onClick={onOpen}>
        Ir a la conexión con Matías
      </button>
    </div>
  );
}
