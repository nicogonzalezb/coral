import { ArrowRight } from "lucide-react";
import type { Company, Totals } from "../../api";
import { TotalsView } from "../totals-view";
import type { FieldErrors } from "./fields";
import { FieldError } from "./fields";
import type { DraftEditor } from "./use-draft";

function totalsStatus(calculating: boolean, calcError: string, totals: Totals | null) {
  if (calculating) return "Calculando en el servidor…";
  if (calcError) return calcError;
  if (totals) return "Totales calculados por Coral. Revisa antes de emitir.";
  return "Calculando los totales de la factura…";
}

export function FormSummary({
  company,
  editor,
  errors,
  busy,
  totals,
  calculating,
  calcError,
}: {
  company: Company;
  editor: DraftEditor;
  errors: FieldErrors;
  busy: boolean;
  totals: Totals | null;
  calculating: boolean;
  calcError: string;
}) {
  return (
    <section className="form-summary">
      <label>
        Notas y observaciones
        <textarea
          name="notes"
          maxLength={2000}
          rows={5}
          placeholder="Referencia de la orden, condiciones de entrega…"
          value={editor.draft.notes}
          onChange={(e) => editor.change("notes", e.target.value)}
        />
        <FieldError message={errors["notes"]} />
      </label>
      <div>
        <TotalsView totals={totals} />
        <p className="small muted" aria-live="polite">
          {totalsStatus(calculating, calcError, totals)}
        </p>
        <button className="btn btn-primary btn-block" disabled={busy}>
          {busy ? "Guardando…" : "Guardar y revisar factura"}
          <ArrowRight size={17} />
        </button>
        <p className="small muted">
          {company.environment === "production"
            ? "El siguiente paso permite revisar la factura antes de emitirla en producción."
            : "El siguiente paso permite revisar y emitir la prueba."}
        </p>
      </div>
    </section>
  );
}
