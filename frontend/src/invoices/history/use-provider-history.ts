import { useEffect, useState } from "react";
import { api } from "../../api";
import type { Company, ProviderHistoryPage, ProviderHistoryRecord } from "../../api";

export const HISTORY_PAGE_SIZE = 50;

const emptyFilters = {
  start_date: "",
  end_date: "",
  number: "",
  prefix: "",
  resolution: "",
};

export type HistoryFilters = typeof emptyFilters;

function historyQuery(page: number, filters: HistoryFilters) {
  const query = new URLSearchParams({ page: String(page), limit: String(HISTORY_PAGE_SIZE) });
  for (const [key, value] of Object.entries(filters))
    if (value.trim()) query.set(key, value.trim());
  return query;
}

export function useProviderHistory(company: Company) {
  const [items, setItems] = useState<ProviderHistoryRecord[]>([]);
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState("");
  const [filters, setFilters] = useState(emptyFilters);

  async function load(targetPage = 1, searchFilters = filters) {
    if (company.can_view_provider_history !== true) return;
    setBusy(true);
    setError("");
    const query = historyQuery(targetPage, searchFilters);
    try {
      const result = await api<ProviderHistoryPage>(
        `/companies/${encodeURIComponent(company.id)}/invoices/provider-history?${query}`,
      );
      setItems(result.items);
      setPage(result.page);
      setTotal(result.total);
      setLoaded(true);
    } catch (e) {
      setError((e as Error).message);
      setItems([]);
      setLoaded(true);
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    void load(1);
  }, [company.id, company.can_view_provider_history]);

  function setFilter(key: keyof HistoryFilters, value: string) {
    setFilters((f) => ({ ...f, [key]: value }));
  }

  return { items, page, total, busy, loaded, error, filters, setFilter, load };
}

export type ProviderHistoryState = ReturnType<typeof useProviderHistory>;
