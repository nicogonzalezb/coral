import { useState } from "react";
import type { FormEvent, RefObject } from "react";
import { api, ApiError } from "../../api";
import type { Draft, Invoice } from "../../api";
import type { FieldErrors } from "./fields";

function focusField(formRef: RefObject<HTMLFormElement | null>, name: string) {
  requestAnimationFrame(() =>
    formRef.current?.querySelector<HTMLElement>(`[name="${CSS.escape(name)}"]`)?.focus(),
  );
}

export function useInvoiceSave({
  companyId,
  invoice,
  draft,
  formRef,
  onSaved,
}: {
  companyId: string;
  invoice: Invoice | null;
  draft: Draft;
  formRef: RefObject<HTMLFormElement | null>;
  onSaved: (invoice: Invoice) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [fieldErrors, setFieldErrors] = useState<FieldErrors>({});

  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    setFieldErrors({});
    try {
      const saved = await api<Invoice>(
        `/companies/${companyId}/invoices${invoice ? `/${invoice.id}` : ""}`,
        { method: invoice ? "PATCH" : "POST", body: JSON.stringify(draft) },
      );
      onSaved(saved);
    } catch (e) {
      setError((e as Error).message);
      if (e instanceof ApiError) {
        setFieldErrors(e.fields);
        focusField(formRef, Object.keys(e.fields)[0]);
      }
    } finally {
      setBusy(false);
    }
  }

  return { busy, error, fieldErrors, save };
}
