import type { Invoice } from "../../api";
import type { DocumentFormat } from "./use-invoice-actions";

const documentFormats: DocumentFormat[] = ["pdf", "xml"];

export function DetailObservations({
  invoice,
  busy,
  onDownload,
}: {
  invoice: Invoice;
  busy: boolean;
  onDownload: (format: DocumentFormat) => void;
}) {
  return (
    <div>
      <div className="eyebrow">OBSERVACIONES</div>
      <p className="preserve">
        {invoice.payload.notes || "Sin observaciones."}
      </p>
      <p className="small muted">ID: {invoice.id}</p>
      {invoice.status === "authorized" &&
        documentFormats.map((format) => (
          <button
            key={format}
            className="btn btn-secondary"
            disabled={busy}
            onClick={() => onDownload(format)}
          >
            {invoice.documents?.[format] ? "Descargar" : "Solicitar"}{" "}
            {format.toUpperCase()}
          </button>
        ))}
    </div>
  );
}
