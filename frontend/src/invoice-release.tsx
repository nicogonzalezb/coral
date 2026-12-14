import { useState } from "react";

const MIN_REASON = 10;

export function ReleaseInvoice({
  busy,
  onRelease,
}: {
  busy: boolean;
  onRelease: (reason: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [reason, setReason] = useState("");
  if (!open)
    return (
      <button className="btn btn-ghost btn-block" onClick={() => setOpen(true)}>
        Liberar factura atascada
      </button>
    );
  return (
    <div className="notice">
      <strong>Liberar sin confirmación de Matías</strong>
      <p>
        Úsalo solo si ya revisaste en Matías y no se puede conciliar. La factura vuelve a
        borrador, no se puede editar y solo se reenvía igual. La acción queda auditada con
        tu usuario.
      </p>
      <label>
        Motivo de la liberación
        <textarea
          value={reason}
          maxLength={500}
          onChange={(event) => setReason(event.target.value)}
        />
      </label>
      <button
        className="btn btn-primary btn-block"
        disabled={busy || reason.trim().length < MIN_REASON}
        onClick={() => onRelease(reason.trim())}
      >
        {busy ? "Liberando…" : "Confirmar liberación"}
      </button>
      <button className="btn btn-ghost" disabled={busy} onClick={() => setOpen(false)}>
        Cancelar
      </button>
    </div>
  );
}
