import { ArrowLeft, ArrowRight } from "lucide-react";
import type { Invoice } from "../../api";
import { statusLabels } from "../status";

const UNSAVED_CHANGES_QUESTION = "Tienes cambios sin guardar. ¿Salir de la factura?";

function formTitle(invoice: Invoice | null) {
  if (!invoice) return "Nueva factura";
  return invoice.status === "draft" ? "Editar borrador" : "Corregir factura";
}

export function FormTopBar({
  invoice,
  dirty,
  busy,
  onCancel,
}: {
  invoice: Invoice | null;
  dirty: boolean;
  busy: boolean;
  onCancel: () => void;
}) {
  function leave() {
    if (!dirty || window.confirm(UNSAVED_CHANGES_QUESTION)) onCancel();
  }

  return (
    <div className="form-top">
      <button type="button" className="btn btn-ghost" onClick={leave}>
        <ArrowLeft size={16} /> Facturas
      </button>
      <span className="muted small">
        / {formTitle(invoice)}
      </span>
      <span className="status">
        {invoice ? statusLabels[invoice.status] : statusLabels.draft} {dirty ? "· sin guardar" : ""}
      </span>
      <button className="btn btn-primary" disabled={busy}>
        {busy ? "Guardando…" : "Guardar y revisar"}
        <ArrowRight size={16} />
      </button>
    </div>
  );
}
