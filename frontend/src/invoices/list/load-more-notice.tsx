import { Plus } from "lucide-react";

export function LoadMoreNotice({
  count,
  busy,
  onLoadMore,
}: {
  count: number;
  busy: boolean;
  onLoadMore: () => void;
}) {
  return (
    <div className="notice">
      <p>
        Mostrando {count} facturas. Los filtros se aplican
        a las facturas cargadas.
      </p>
      <button
        className="btn btn-secondary"
        disabled={busy}
        onClick={onLoadMore}
      >
        {busy ? "Cargando…" : "Cargar más facturas"}
        <Plus size={16} />
      </button>
    </div>
  );
}
