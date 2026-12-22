import type { Company, Invoice } from "../../api";
import { CreditNotesSection } from "./credit-notes-section";
import { DebitNotesSection } from "./debit-notes-section";
import { DetailActions } from "./detail-actions";
import { DetailHeader } from "./detail-header";
import { DetailItemsTable } from "./detail-items-table";
import { DetailMeta } from "./detail-meta";
import { DetailNotices } from "./detail-notices";
import { DetailObservations } from "./detail-observations";
import { useInvoiceActions } from "./use-invoice-actions";

export function InvoiceDetail({
  company,
  invoice,
  onBack,
  onChange,
  onEdit,
}: {
  company: Company;
  invoice: Invoice;
  onBack: () => void;
  onChange: (i: Invoice) => void;
  onEdit: () => void;
}) {
  const actions = useInvoiceActions(company, invoice, onChange);
  return (
    <>
      <DetailHeader
        company={company}
        invoice={invoice}
        busy={actions.busy}
        onBack={onBack}
        onRefresh={() => void actions.run("refresh")}
        onEdit={onEdit}
      />
      <DetailNotices company={company} invoice={invoice} error={actions.error} />
      <DetailMeta company={company} invoice={invoice} />
      <DetailItemsTable invoice={invoice} />
      <div className="form-summary">
        <DetailObservations invoice={invoice} busy={actions.busy} onDownload={(format) => void actions.download(format)} />
        <DetailActions company={company} invoice={invoice} actions={actions} />
      </div>
      {invoice.status === "authorized" && (
        <>
          <CreditNotesSection company={company} invoice={invoice} />
          <DebitNotesSection company={company} invoice={invoice} />
        </>
      )}
    </>
  );
}
