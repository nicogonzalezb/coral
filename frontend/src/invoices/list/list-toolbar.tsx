import { RefreshCw } from "lucide-react";
import type { Company } from "../../api";
import { allStatuses, statusName } from "../status";
import type { InvoiceList } from "../use-invoice-list";

export function ListToolbar({ company, list }: { company: Company; list: InvoiceList }) {
  return (
    <div className="list-toolbar">
      <label className="search">
        <span className="sr-only">
          Buscar por cliente, documento o número
        </span>
        <input
          placeholder="Buscar por cliente, documento o número"
          value={list.search}
          onChange={(e) => list.setSearch(e.target.value)}
        />
      </label>
      <label>
        <span className="sr-only">Filtrar por estado</span>
        <select
          value={list.filter}
          onChange={(e) => list.setFilter(e.target.value)}
        >
          <option value="">Todos los estados</option>
          {allStatuses.map((status) => (
            <option key={status} value={status}>
              {statusName(status, company.environment)}
            </option>
          ))}
        </select>
      </label>
      <button
        className="btn btn-secondary"
        disabled={list.busy}
        onClick={() => void list.reload()}
      >
        <RefreshCw size={16} /> {list.busy ? "Cargando…" : "Actualizar"}
      </button>
    </div>
  );
}
