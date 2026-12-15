import { useEffect } from "react";
import type { Dispatch, SetStateAction } from "react";
import { api } from "../api";
import type { Invoice } from "../api";

const POLL_INTERVAL_MS = 4000;

const isInProgress = (invoice: Invoice) => ["queued", "submitting"].includes(invoice.status);

export function useInvoicePolling(
  companyId: string,
  selected: Invoice | null,
  setSelected: Dispatch<SetStateAction<Invoice | null>>,
) {
  useEffect(() => {
    if (!selected || !isInProgress(selected)) return;
    const companyAtStart = companyId;
    const timer = setInterval(async () => {
      try {
        const invoice = await api<Invoice>(
          `/companies/${encodeURIComponent(companyAtStart)}/invoices/${selected.id}`,
        );
        setSelected((current) => (current?.id === invoice.id ? invoice : current));
      } catch (error) {
        console.warn("invoice_poll_failed", {
          invoice_id: selected.id,
          reason: error instanceof Error ? error.name : "unknown",
        });
      }
    }, POLL_INTERVAL_MS);
    return () => clearInterval(timer);
  }, [selected?.id, selected?.status, companyId]);
}
