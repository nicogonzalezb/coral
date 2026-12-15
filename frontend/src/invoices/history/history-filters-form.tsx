import { RefreshCw } from "lucide-react";
import type { HistoryFilters, ProviderHistoryState } from "./use-provider-history";

export function HistoryFiltersForm({ history }: { history: ProviderHistoryState }) {
  const filterInput = (label: string, key: keyof HistoryFilters, type?: string) => (
    <label>{label}<input type={type} value={history.filters[key]} onChange={(e) => history.setFilter(key, e.target.value)} /></label>
  );
  return (
    <form
      className="list-toolbar history-filters"
      onSubmit={(event) => {
        event.preventDefault();
        void history.load(1);
      }}
    >
      {filterInput("Desde", "start_date", "date")}
      {filterInput("Hasta", "end_date", "date")}
      {filterInput("Número", "number")}
      {filterInput("Prefijo", "prefix")}
      {filterInput("Resolución", "resolution")}
      <button className="btn btn-secondary" disabled={history.busy}>
        <RefreshCw size={16} /> {history.busy ? "Consultando…" : "Consultar"}
      </button>
    </form>
  );
}
