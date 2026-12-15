import { useRef } from "react";
import type { Company, Invoice } from "../../api";
import { ErrorBox } from "../../ui";
import { FormSummary } from "./form-summary";
import { FormTopBar } from "./form-top-bar";
import { GeneralSection } from "./general-section";
import { ItemsSection } from "./items-section";
import { useDraft } from "./use-draft";
import { useInvoiceSave } from "./use-invoice-save";
import { useServerTotals } from "./use-server-totals";
import { useUnsavedChangesWarning } from "./use-unsaved-changes-warning";

export function InvoiceForm({
  company,
  invoice,
  onCancel,
  onSaved,
}: {
  company: Company;
  invoice: Invoice | null;
  onCancel: () => void;
  onSaved: (i: Invoice) => void;
}) {
  const formRef = useRef<HTMLFormElement>(null);
  const editor = useDraft(invoice);
  useUnsavedChangesWarning(editor.dirty);
  const totals = useServerTotals(company.id, editor.draft, invoice?.totals || null);
  const saving = useInvoiceSave({
    companyId: company.id,
    invoice,
    draft: editor.draft,
    formRef,
    onSaved: (saved) => {
      editor.markSaved();
      onSaved(saved);
    },
  });

  return (
    <form ref={formRef} onSubmit={saving.save}>
      <FormTopBar invoice={invoice} dirty={editor.dirty} busy={saving.busy} onCancel={onCancel} />
      <ErrorBox message={saving.error} />
      <GeneralSection editor={editor} errors={saving.fieldErrors} />
      <ItemsSection editor={editor} errors={saving.fieldErrors} />
      <FormSummary
        company={company}
        editor={editor}
        errors={saving.fieldErrors}
        busy={saving.busy}
        {...totals}
      />
    </form>
  );
}
