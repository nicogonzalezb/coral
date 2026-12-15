import type { Company, Status } from "../api";

export const statusLabels: Record<Status, string> = {
  draft: "Borrador",
  queued: "En cola",
  submitting: "Enviando",
  authorized: "Aceptada",
  rejected: "Rechazada",
  unknown: "Resultado por confirmar",
  validation_error: "Error de validación",
};

export const allStatuses = Object.keys(statusLabels) as Status[];

export function statusName(status: Status, environment: Company["environment"]) {
  if (status === "authorized" && environment === "sandbox") return "Aceptada en sandbox";
  if (status === "authorized" && environment === "production") return "Aceptada por proveedor";
  return statusLabels[status];
}
