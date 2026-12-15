import { ArrowLeft, RefreshCw } from "lucide-react";
import type { Company, Invoice } from "../../api";
import { canWriteInvoices, environmentName } from "../../company";
import { canEdit } from "../../invoice-state";
import { Badge } from "../badge";

export function DetailHeader({
  company,
  invoice,
  busy,
  onBack,
  onRefresh,
  onEdit,
}: {
  company: Company;
  invoice: Invoice;
  busy: boolean;
  onBack: () => void;
  onRefresh: () => void;
  onEdit: () => void;
}) {
  return (
    <>
      <div className="form-top">
        <button className="btn btn-ghost" onClick={onBack}>
          <ArrowLeft size={16} /> Facturas
        </button>
        <span className="muted small">/ Detalle</span>
        <Badge status={invoice.status} environment={company.environment} />
        <button className="btn btn-secondary" disabled={busy} onClick={onRefresh}>
          <RefreshCw size={16} /> Actualizar
        </button>
      </div>
      <div className="page-heading">
        <div>
          <div className="eyebrow">FACTURA DE VENTA / {environmentName(company.environment).toUpperCase()}</div>
          <h1>
            {invoice.number || "Revisa tu factura"}
            <span className="red-dot">.</span>
          </h1>
          <p className="muted">
            {invoice.payload.customer.name} · {invoice.payload.issue_date}
          </p>
        </div>
        {canEdit(invoice) && canWriteInvoices(company) && (
          <button className="btn btn-secondary" onClick={onEdit}>
            {invoice.status === "draft" ? "Editar borrador" : "Corregir factura"}
          </button>
        )}
      </div>
    </>
  );
}
