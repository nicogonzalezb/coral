import { useRef, useState } from "react";
import { api, ApiError, downloadDocument } from "../../api";
import type { Company, Invoice } from "../../api";

export type InvoiceActionKind = "issue" | "reconcile" | "refresh" | "release";
export type DocumentFormat = "pdf" | "xml";

function actionRequest(
  kind: InvoiceActionKind,
  path: string,
  idempotencyKey: string,
  reason?: string,
): { url: string; init: RequestInit } {
  if (kind === "refresh") return { url: path, init: {} };
  return {
    url: `${path}/${kind}`,
    init: {
      method: "POST",
      headers: kind === "issue" ? { "Idempotency-Key": idempotencyKey } : {},
      body: JSON.stringify(kind === "release" ? { reason } : {}),
    },
  };
}

function actionErrorMessage(e: unknown) {
  return e instanceof ApiError && e.fields["reason"] ? e.fields["reason"] : (e as Error).message;
}

export function useInvoiceActions(company: Company, invoice: Invoice, onChange: (i: Invoice) => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [confirming, setConfirming] = useState(false);
  const actionInFlight = useRef(false);
  const [idempotencyKey, setIdempotencyKey] = useState(() => crypto.randomUUID());
  const path = `/companies/${company.id}/invoices/${invoice.id}`;

  async function showCurrentState() {
    try {
      onChange(await api<Invoice>(path));
    } catch {
      console.warn("invoice_refresh_failed", { invoice_id: invoice.id });
    }
  }

  async function run(kind: InvoiceActionKind, reason?: string) {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(true);
    setError("");
    try {
      const { url, init } = actionRequest(kind, path, idempotencyKey, reason);
      onChange(await api<Invoice>(url, init));
      if (kind === "issue") setIdempotencyKey(crypto.randomUUID());
      setConfirming(false);
    } catch (e) {
      setError(actionErrorMessage(e));
      if (kind !== "refresh") await showCurrentState();
    } finally {
      actionInFlight.current = false;
      setBusy(false);
    }
  }

  async function download(format: DocumentFormat) {
    setBusy(true);
    try {
      await downloadDocument(company.id, invoice.id, format);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  return { busy, error, confirming, setConfirming, run, download };
}

export type InvoiceActions = ReturnType<typeof useInvoiceActions>;
