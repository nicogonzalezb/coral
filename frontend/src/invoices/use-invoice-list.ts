import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Invoice } from "../api";

const PAGE_SIZE = 100;

type InvoicePage = { items: Invoice[] };

const invoicesPath = (companyId: string) => `/companies/${encodeURIComponent(companyId)}/invoices`;

function appendNew(previous: Invoice[], incoming: Invoice[]) {
  return [...previous, ...incoming.filter((item) => !previous.some((existing) => existing.id === item.id))];
}

function matchesListFilters(invoice: Invoice, filter: string, search: string) {
  const text = `${invoice.number || ""} ${invoice.payload.customer.name} ${invoice.payload.customer.document_number}`;
  return (!filter || invoice.status === filter) && text.toLowerCase().includes(search.toLowerCase());
}

function useListFilters(invoices: Invoice[]) {
  const [filter, setFilter] = useState("");
  const [search, setSearch] = useState("");
  const filtered = invoices.filter((invoice) => matchesListFilters(invoice, filter, search));
  return { filter, setFilter, search, setSearch, filtered };
}

export function useInvoiceList(companyId: string, setError: (message: string) => void) {
  const [invoices, setInvoices] = useState<Invoice[]>([]);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const filters = useListFilters(invoices);
  const generation = useRef(0);

  const reload = useCallback(async () => {
    if (!companyId) return;
    const id = generation.current;
    setBusy(true);
    setError("");
    try {
      const value = await api<InvoicePage>(invoicesPath(companyId));
      if (id === generation.current) {
        setInvoices(value.items);
        setHasMore(value.items.length === PAGE_SIZE);
        setLoaded(true);
      }
    } catch (e) {
      if (id === generation.current) setError((e as Error).message);
    } finally {
      if (id === generation.current) setBusy(false);
    }
  }, [companyId]);

  useEffect(() => {
    generation.current++;
    setInvoices([]);
    setLoaded(false);
    void reload();
  }, [reload]);

  async function loadMore() {
    const current = generation.current;
    setBusy(true);
    setError("");
    try {
      const value = await api<InvoicePage>(
        `${invoicesPath(companyId)}?limit=${PAGE_SIZE}&offset=${invoices.length}`,
      );
      if (current === generation.current) {
        setInvoices((previous) => appendNew(previous, value.items));
        setHasMore(value.items.length === PAGE_SIZE);
      }
    } catch (e) {
      if (current === generation.current) setError((e as Error).message);
    } finally {
      if (current === generation.current) setBusy(false);
    }
  }

  async function openInvoice(id: string, onOpened: (invoice: Invoice) => void) {
    const current = generation.current;
    setBusy(true);
    setError("");
    try {
      const invoice = await api<Invoice>(`${invoicesPath(companyId)}/${id}`);
      if (current === generation.current) onOpened(invoice);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  const clear = () => setInvoices([]);

  return { ...filters, invoices, busy, loaded, hasMore, reload, loadMore, openInvoice, clear };
}

export type InvoiceList = ReturnType<typeof useInvoiceList>;
