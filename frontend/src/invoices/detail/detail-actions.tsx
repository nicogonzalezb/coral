import { RefreshCw } from "lucide-react";
import type { Company, Invoice } from "../../api";
import { canAdminister, canWriteInvoices } from "../../company";
import { ReleaseInvoice } from "../../invoice-release";
import { canReconcile, canSend, isAwaitingResult } from "../../invoice-state";
import { TotalsView } from "../totals-view";
import { IssueControls } from "./issue-controls";
import type { InvoiceActions } from "./use-invoice-actions";

export function DetailActions({
  company,
  invoice,
  actions,
}: {
  company: Company;
  invoice: Invoice;
  actions: InvoiceActions;
}) {
  const canWrite = canWriteInvoices(company);
  return (
    <div>
      <TotalsView totals={invoice.totals} />
      {canSend(invoice) && canWrite && <IssueControls company={company} invoice={invoice} actions={actions} />}
      {canReconcile(invoice) && canWrite && (
        <button
          className="btn btn-primary btn-block"
          disabled={actions.busy}
          onClick={() => void actions.run("reconcile")}
        >
          {actions.busy ? "Consultando…" : "Consultar resultado del proveedor"}
          <RefreshCw size={17} />
        </button>
      )}
      {isAwaitingResult(invoice) && canAdminister(company) && (
        <ReleaseInvoice busy={actions.busy} onRelease={(reason) => void actions.run("release", reason)} />
      )}
    </div>
  );
}
