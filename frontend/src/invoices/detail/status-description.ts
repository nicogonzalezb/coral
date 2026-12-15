import type { Company, Status } from "../../api";

export function statusDescription(status: Status, environment: Company["environment"]) {
  const production = environment === "production";
  const descriptions: Partial<Record<Status, string>> = {
    queued:
      "La factura está guardada en la cola de emisión. Su resultado se actualizará automáticamente.",
    submitting: production
      ? "Enviando al proveedor de producción. Espera el resultado antes de iniciar otra operación."
      : "Enviando al proveedor sandbox. Espera el resultado antes de iniciar otra operación.",
    authorized: production
      ? "El proveedor reportó la aceptación de esta factura en producción."
      : "El proveedor aceptó esta factura de prueba. Este resultado no representa aceptación real de la DIAN.",
    rejected:
      "La factura fue rechazada. Corrígela y reenvíala desde aquí: no crees una nueva, así se conserva su numeración.",
    validation_error:
      "Matías no aceptó los datos. No es un rechazo de la DIAN: corrige la factura y vuelve a enviarla.",
    unknown:
      "No se pudo confirmar el resultado del envío. Consulta al proveedor; no se puede reenviar hasta confirmarlo.",
  };
  return descriptions[status];
}
