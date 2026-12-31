import type { Environment, TokenStatus } from "./admin-api";

export const environmentPhrase = (environment: Environment) =>
  environment === "production" ? "producción" : "pruebas (sandbox)";

export const isAutomatic = (status: TokenStatus) =>
  status.casa_software_available &&
  (status.connection_mode === "casa_software" || !status.configured);

export const isConnected = (status: TokenStatus) =>
  status.configured && status.provisioning_status === "conectado";

const installationOwnerHelp = "Avisa a quien administra esta instalación de Coral.";

const errorMessages: Record<string, string> = {
  matias_casa_software_no_autenticado: `Matías no aceptó la credencial de Coral. ${installationOwnerHelp}`,
  matias_casa_software_no_autorizado: `La cuenta de Coral en Matías no tiene permiso para conectar empresas. ${installationOwnerHelp}`,
  matias_casa_software_no_configurada: `Falta configurar la cuenta de Coral en Matías. ${installationOwnerHelp}`,
  matias_empresa_principal_no_encontrada: `Matías no encontró la empresa principal de Coral. ${installationOwnerHelp}`,
  matias_proveedor_no_disponible: "Matías no respondió. Suele ser temporal.",
  matias_respuesta_invalida: "Matías envió una respuesta que Coral no pudo entender.",
  matias_limite_solicitudes:
    "Matías recibió demasiadas solicitudes. Espera unos minutos antes de reintentar.",
  matias_correo_subcuenta_faltante:
    "Falta un correo para crear la cuenta de tu empresa en Matías. Agrega un correo de contacto en «Empresa», guárdalo y luego reintenta la conexión.",
  matias_datos_invalidos:
    "Matías no aceptó los datos de la empresa. Revisa el NIT, la razón social y el correo de contacto en «Empresa».",
  matias_datos_duplicados:
    "Matías ya tiene registrado alguno de estos datos. Prueba con otro correo de contacto en «Empresa».",
  matias_subcuenta_conflicto_nit:
    "Matías ya tiene una cuenta con este NIT que Coral no puede usar sin revisarla.",
  matias_subcuenta_inactiva: "La cuenta de tu empresa en Matías está inactiva.",
};

function describe(status: TokenStatus) {
  const cause = errorMessages[status.provisioning_error_code ?? ""];
  if (isConnected(status))
    return {
      title: "Conectado",
      detail: "No tienes que pegar ningún token ni hacer nada más en esta pantalla.",
    };
  if (status.provisioning_status === "error_requiere_revision")
    return {
      title: "La conexión necesita revisión",
      detail: `${cause ?? "Se encontró un conflicto con la cuenta en Matías."} Tu empresa está guardada, pero no podrás emitir hasta resolverlo. ${installationOwnerHelp} Cuando esté revisado, reintenta la conexión.`,
    };
  if (status.provisioning_status === "error_reintentable")
    return {
      title: "No se pudo conectar",
      detail: `${cause ?? "Algo falló al conectar con Matías."} Tu empresa ya está guardada: puedes reintentar ahora o más tarde.`,
    };
  return {
    title: "Conexión pendiente",
    detail: "Tu empresa ya está guardada. Falta terminar la conexión para poder emitir.",
  };
}

function retryLabel(status: TokenStatus) {
  return status.provisioning_status === "pendiente" || status.provisioning_status === "no_aplica"
    ? "Conectar ahora"
    : "Reintentar conexión";
}

export function AutomaticConnection({
  status,
  environment,
  busy,
  onRetry,
}: {
  status: TokenStatus;
  environment: Environment;
  busy: boolean;
  onRetry: () => void;
}) {
  const { title, detail } = describe(status);
  return (
    <section className="form-section">
      <p>
        Coral crea y administra automáticamente la conexión con Matías para esta empresa. Ambiente:{" "}
        <strong>{environmentPhrase(environment)}</strong>.
      </p>
      <div className="notice">
        <h2>{title}</h2>
        <p>{detail}</p>
      </div>
      {!isConnected(status) && (
        <p className="actions">
          <button type="button" className="btn btn-primary" disabled={busy} onClick={onRetry}>
            {busy ? "Conectando…" : retryLabel(status)}
          </button>
        </p>
      )}
    </section>
  );
}
