import { useEffect, useRef, useState } from "react";
import type { Company, Invoice } from "../api";
import { canWriteInvoices } from "../company";
import { opensInForm } from "../invoice-state";
import type { AdminView, View } from "../layout/admin-views";

export function useNavigation(companyId: string, reload: () => Promise<void>) {
  const [view, setView] = useState<View>("list");
  const [selected, setSelected] = useState<Invoice | null>(null);
  const viewForNextCompany = useRef<View>("list");

  useEffect(() => {
    setSelected(null);
    setView(viewForNextCompany.current);
    viewForNextCompany.current = "list";
  }, [companyId]);

  return {
    view,
    setView,
    selected,
    setSelected,
    reset() {
      setSelected(null);
      setView("list");
    },
    showInvoices() {
      setView("list");
      setSelected(null);
      void reload();
    },
    openNextCompanyIn(next: View) {
      viewForNextCompany.current = next;
    },
    showList: () => setView("list"),
    showHistory: () => setView("history"),
    editSelected: () => setView("form"),
    showAdmin(key: AdminView) {
      setSelected(null);
      setView(key);
    },
    startNewInvoice() {
      setSelected(null);
      setView("form");
    },
    showSaved(invoice: Invoice) {
      setSelected(invoice);
      setView("detail");
      void reload();
    },
    leaveDetail() {
      setView("list");
      void reload();
    },
    showOpened(invoice: Invoice, company: Company | undefined) {
      setSelected(invoice);
      setView(opensInForm(invoice) && company && canWriteInvoices(company) ? "form" : "detail");
    },
  };
}

export type Navigation = ReturnType<typeof useNavigation>;
