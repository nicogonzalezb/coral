import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import { ArrowRight } from "lucide-react";
import type {
  Company,
  CorrectionReason,
  CreditNote,
  CreditNoteInput,
  Draft,
  Invoice,
  Item,
} from "../../api";
import { issueBlockMessage } from "../../company";
import { formatCop } from "../../money";
import { ErrorBox } from "../../ui";
import { ItemRow } from "../form/item-row";
import { TotalsView } from "../totals-view";
import {
  calculateCreditNoteTotals,
  compareDecimalStrings,
  isPositiveDecimal,
} from "./credit-note-totals";

function bogotaToday(): string {
  return new Intl.DateTimeFormat("en-CA", {
    timeZone: "America/Bogota",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(new Date());
}

function validateTotals(totalsTotal: string | null, availableBalance: string): string {
  if (!totalsTotal || !isPositiveDecimal(totalsTotal)) {
    return "El total de la nota crédito debe ser mayor a cero.";
  }
  if (compareDecimalStrings(totalsTotal, availableBalance) > 0) {
    return `El total de la nota crédito supera el saldo disponible (${formatCop(availableBalance)}).`;
  }
  return "";
}

export function CreditNoteForm({
  company,
  invoice,
  editingNote = null,
  availableBalance,
  reasons,
  reasonsLoading,
  reasonsError,
  busy,
  onRetryReasons,
  onSubmit,
  onCancel,
}: {
  company: Company;
  invoice: Invoice;
  editingNote?: CreditNote | null;
  availableBalance: string;
  reasons: CorrectionReason[];
  reasonsLoading: boolean;
  reasonsError: string;
  busy: boolean;
  onRetryReasons: () => void;
  onSubmit: (input: CreditNoteInput) => Promise<boolean>;
  onCancel: () => void;
}) {
  const isEditing = editingNote !== null;
  const [correctionReasonId, setCorrectionReasonId] = useState(
    () => editingNote?.correction_reason_id ?? reasons[0]?.id ?? "",
  );
  const [observations, setObservations] = useState(
    () => editingNote?.observations ?? editingNote?.payload.notes ?? "",
  );
  const [items, setItems] = useState<Item[]>(() =>
    (editingNote?.payload.items ?? invoice.payload.items).map((item) => ({ ...item })),
  );

  useEffect(() => {
    if (!correctionReasonId && reasons.length > 0) {
      setCorrectionReasonId(reasons[0].id);
    }
  }, [correctionReasonId, reasons]);

  const totals = calculateCreditNoteTotals(items);
  const validationMessage = validateTotals(totals?.total ?? null, availableBalance);
  const hasDescriptions = items.every((item) => item.description.trim().length > 0);
  const canIssue = company.can_issue === true;
  const canSubmit =
    !busy &&
    !reasonsLoading &&
    (isEditing || canIssue) &&
    Boolean(correctionReasonId) &&
    hasDescriptions &&
    Boolean(totals) &&
    !validationMessage;

  function updateItem(index: number, key: keyof Item, value: string) {
    setItems((current) =>
      current.map((item, position) => (position === index ? { ...item, [key]: value } : item)),
    );
  }

  function removeItem(index: number) {
    setItems((current) => (current.length > 1 ? current.filter((_, position) => position !== index) : current));
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!canSubmit) return;
    const trimmedObservations = observations.trim();
    const basePayload = editingNote?.payload ?? invoice.payload;
    const today = bogotaToday();
    const dueDate =
      basePayload.payment_form === "credit"
        ? basePayload.due_date && basePayload.due_date >= today
          ? basePayload.due_date
          : today
        : null;
    const payload: Draft = {
      ...basePayload,
      issue_date: today,
      due_date: dueDate,
      items,
      notes: trimmedObservations,
    };
    await onSubmit({
      correction_reason_id: correctionReasonId,
      observations: trimmedObservations || null,
      payload,
    });
  }

  const submitLabel = isEditing
    ? busy
      ? "Guardando cambios…"
      : "Guardar cambios"
    : busy
      ? "Emitiendo nota crédito…"
      : "Crear y emitir nota crédito";

  return (
    <form className="credit-note-form" onSubmit={(event) => void handleSubmit(event)}>
      <div className="eyebrow">{isEditing ? "EDITAR NOTA CRÉDITO" : "NUEVA NOTA CRÉDITO"}</div>

      {!isEditing && !canIssue && (
        <div className="notice" role="status">
          <strong>Emisión no disponible</strong>
          <p>{issueBlockMessage(company.issue_block_reason)}</p>
        </div>
      )}

      {reasonsError && (
        <div className="credit-note-reasons-error">
          <ErrorBox message={reasonsError} />
          <button
            type="button"
            className="btn btn-secondary"
            disabled={reasonsLoading}
            onClick={onRetryReasons}
          >
            Reintentar
          </button>
        </div>
      )}

      <div className="fields-grid">
        <label className="wide">
          Motivo de corrección
          <select
            name="correction_reason_id"
            required
            disabled={reasonsLoading || busy || reasons.length === 0}
            value={correctionReasonId}
            onChange={(event) => setCorrectionReasonId(event.target.value)}
          >
            {reasonsLoading && <option value="">Cargando motivos…</option>}
            {!reasonsLoading && reasons.length === 0 && (
              <option value="">No hay motivos disponibles</option>
            )}
            {reasons.map((reason) => (
              <option key={reason.id} value={reason.id}>
                {reason.code} - {reason.description}
              </option>
            ))}
          </select>
        </label>

        <label className="wide">
          Observaciones (opcional)
          <textarea
            name="observations"
            rows={2}
            disabled={busy}
            value={observations}
            onChange={(event) => setObservations(event.target.value)}
          />
        </label>
      </div>

      <div className="items">
        {items.map((line, index) => (
          <ItemRow
            key={index}
            line={line}
            index={index}
            canRemove={items.length > 1}
            errors={{}}
            onChange={(key, value) => updateItem(index, key, value)}
            onRemove={() => removeItem(index)}
          />
        ))}
      </div>

      {validationMessage && (
        <div role="alert" className="notice error">
          {validationMessage}
        </div>
      )}

      <div className="form-summary">
        <div className="actions">
          <button type="submit" className="btn btn-primary" disabled={!canSubmit}>
            {submitLabel}
            <ArrowRight size={17} />
          </button>
          <button type="button" className="btn btn-secondary" disabled={busy} onClick={onCancel}>
            Cancelar
          </button>
        </div>
        <div>
          <TotalsView totals={totals} />
        </div>
      </div>
    </form>
  );
}
