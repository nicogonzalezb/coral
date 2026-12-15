import { ArrowRight, FileText } from "lucide-react";
import type { Company } from "../../api";
import { canWriteInvoices } from "../../company";

function emptyHint(company: Company, hasInvoices: boolean) {
  if (hasInvoices) return "Prueba con otro cliente o estado.";
  if (company.environment === "production") return "No hay facturas de producción en esta empresa.";
  return "Crea tu primera factura de prueba para esta empresa.";
}

export function EmptyInvoices({
  company,
  hasInvoices,
  onNewInvoice,
}: {
  company: Company;
  hasInvoices: boolean;
  onNewInvoice: () => void;
}) {
  return (
    <div className="empty">
      <FileText size={36} />
      <h2>
        {hasInvoices
          ? "No hay coincidencias"
          : "Tu próxima venta empieza aquí"}
      </h2>
      <p className="muted">{emptyHint(company, hasInvoices)}</p>
      {!hasInvoices && canWriteInvoices(company) && (
        <button
          className="btn btn-secondary"
          onClick={onNewInvoice}
        >
          Crear factura
          <ArrowRight size={16} />
        </button>
      )}
    </div>
  );
}
