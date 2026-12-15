import { ArrowRight, Plus } from "lucide-react";
import type { Company } from "../../api";
import { canWriteInvoices, environmentName } from "../../company";

const HISTORY_DISABLED_HINT = "El servidor no habilita la consulta de históricos para esta empresa.";

export function ListHeading({
  company,
  onNewInvoice,
  onShowHistory,
}: {
  company: Company;
  onNewInvoice: () => void;
  onShowHistory: () => void;
}) {
  return (
    <div className="page-heading">
      <div>
        <div className="eyebrow">VENTAS / COP · {environmentName(company.environment).toUpperCase()}</div>
        <h1>
          Facturas de venta<span className="red-dot">.</span>
        </h1>
        <p className="muted">
          De borrador a emitida. Todo bajo control.
        </p>
      </div>
      {canWriteInvoices(company) && <button
        className="btn btn-primary"
        onClick={onNewInvoice}
      >
        Nueva factura
        <Plus size={19} />
      </button>}
      <button
        className="btn btn-secondary"
        title={company.can_view_provider_history === true ? undefined : HISTORY_DISABLED_HINT}
        onClick={onShowHistory}
      >
        Histórico del proveedor
        <ArrowRight size={17} />
      </button>
    </div>
  );
}
