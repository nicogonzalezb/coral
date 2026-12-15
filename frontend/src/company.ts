import type { Company } from "./api";

export const environmentName = (environment: Company["environment"]) =>
  environment === "production" ? "Producción" : "Sandbox · pruebas";

export const isProduction = (company?: Company) => company?.environment === "production";

export const canWriteInvoices = (company: Company) =>
  ["admin", "administrador", "facturador"].includes(company.role.trim().toLowerCase());

export const canAdminister = (company: Company) => company.role === "admin";

const issueBlockMessages: Record<string, string> = {
  rol_sin_permiso: "Tu rol no permite emitir facturas en esta empresa.",
  falta_token_proveedor: "Falta conectar el proveedor de facturación de esta empresa.",
  falta_resolucion: "Falta configurar la resolución de facturación de esta empresa.",
};

export const issueBlockMessage = (reason?: string | null) =>
  (reason && issueBlockMessages[reason]) ||
  reason ||
  "El servidor no confirma que la conexión y la resolución estén listas para emitir en este ambiente.";
