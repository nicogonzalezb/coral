import { ArrowRight, Check } from "lucide-react";
import type { Company, Invoice } from "../../api";
import { issueBlockMessage } from "../../company";
import { isResend } from "../../invoice-state";
import { formatCop } from "../../money";
import type { InvoiceActions } from "./use-invoice-actions";

type IssueProps = { company: Company; invoice: Invoice; actions: InvoiceActions };

export function IssueControls({ company, invoice, actions }: IssueProps) {
  if (actions.confirming) return <IssueConfirmation company={company} invoice={invoice} actions={actions} />;
  if (company.can_issue !== true)
    return (
      <div className="notice" role="status">
        <strong>Emisión no disponible</strong>
        <p>{issueBlockMessage(company.issue_block_reason)}</p>
      </div>
    );
  return (
    <button className="btn btn-primary btn-block" onClick={() => actions.setConfirming(true)}>
      {reviewIssueLabel(company, invoice)}
      <ArrowRight size={17} />
    </button>
  );
}

function reviewIssueLabel(company: Company, invoice: Invoice) {
  const resend = isResend(invoice);
  if (company.environment === "production")
    return resend ? "Revisar reenvío en producción" : "Revisar emisión en producción";
  return resend ? "Reenviar factura de prueba" : "Emitir factura de prueba";
}

function confirmationTitle(company: Company, invoice: Invoice) {
  if (company.environment === "production") return "Confirma la emisión en producción";
  return isResend(invoice) ? "¿Reenviar esta factura de prueba?" : "¿Emitir esta factura de prueba?";
}

function IssueConfirmation({ company, invoice, actions }: IssueProps) {
  const production = company.environment === "production";
  return (
    <div className={`notice ${production ? "production-notice" : ""}`}>
      <strong>{confirmationTitle(company, invoice)}</strong>
      <p>
        Empresa: {company.legal_name}. Cliente: {invoice.payload.customer.name}. Total: {formatCop(invoice.totals.total)}.
      </p>
      <p>
        {production
          ? "Esta acción enviará la factura real al proveedor y tendrá efectos fiscales. El contenido dejará de ser editable."
          : "La información dejará de ser editable. El proveedor asignará el consecutivo."}
      </p>
      <button
        className="btn btn-primary btn-block"
        disabled={actions.busy || company.can_issue !== true}
        onClick={() => void actions.run("issue")}
      >
        {actions.busy
          ? "Solicitando emisión…"
          : production ? "Confirmar emisión en producción" : "Confirmar emisión sandbox"}
        <Check size={17} />
      </button>
      <button
        className="btn btn-ghost"
        disabled={actions.busy}
        onClick={() => actions.setConfirming(false)}
      >
        Volver a revisar
      </button>
    </div>
  );
}
