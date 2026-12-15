import type { ProviderHistoryRecord } from "../../api";
import { formatCop } from "../../money";
import { HISTORY_PAGE_SIZE } from "./use-provider-history";
import type { ProviderHistoryState } from "./use-provider-history";

export function HistoryResults({ history }: { history: ProviderHistoryState }) {
  const { items, page, busy, loaded, error } = history;
  if (busy && !loaded)
    return <div className="empty" role="status">Consultando el histórico del proveedor…</div>;
  if (!items.length)
    return (
      <div className="empty">
        <h2>{error ? "No se pudo consultar el histórico" : "No se encontraron facturas"}</h2>
        {!error && <p className="muted">El proveedor no devolvió registros para estos filtros.</p>}
      </div>
    );
  return (
    <>
      <div className="table-wrap">
        <table className="invoice-table">
          <thead><tr><th>Factura / fecha</th><th>Cliente</th><th>Documento</th><th>Estado proveedor</th><th className="numeric">Total COP</th></tr></thead>
          <tbody>
            {items.map((item, index) => (
              <HistoryRow key={item.provider_reference || item.number || `${page}-${index}`} item={item} />
            ))}
          </tbody>
        </table>
      </div>
      <HistoryPagination history={history} />
    </>
  );
}

function HistoryRow({ item }: { item: ProviderHistoryRecord }) {
  return (
    <tr>
      <td><strong>{item.number || "Sin número informado"}</strong><small>{item.issue_date || "Fecha no informada"}</small></td>
      <td>{item.customer_name || "Cliente no informado"}</td>
      <td>{item.customer_document || "—"}</td>
      <td>{item.status || "Estado no informado"}</td>
      <td className="numeric">{item.total ? formatCop(item.total) : "—"}</td>
    </tr>
  );
}

function HistoryPagination({ history }: { history: ProviderHistoryState }) {
  const { page, total, busy, load } = history;
  return (
    <div className="notice history-pagination">
      <span>{total} registros · página {page}</span>
      <div>
        <button className="btn btn-secondary" disabled={busy || page <= 1} onClick={() => void load(page - 1)}>Anterior</button>
        <button className="btn btn-secondary" disabled={busy || page * HISTORY_PAGE_SIZE >= total} onClick={() => void load(page + 1)}>Siguiente</button>
      </div>
    </div>
  );
}
