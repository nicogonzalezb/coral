import { Pencil, Plus, RefreshCw, Send } from "lucide-react";
import type { Company, CorrectionReason, CreditNote, Invoice } from "../../api";
import { canWriteInvoices } from "../../company";
import { canEdit, canReconcile, canSend } from "../../invoice-state";
import { formatCop } from "../../money";
import { ErrorBox } from "../../ui";
import { Badge } from "../badge";
import { CreditNoteForm } from "./credit-note-form";
import { isPositiveDecimal } from "./credit-note-totals";
import { useCreditNotes } from "./use-credit-notes";

function reasonLabel(reasonId: string, reasons: CorrectionReason[]): string {
  const match = reasons.find((reason) => reason.id === reasonId || reason.code === reasonId);
  return match ? `${match.code} - ${match.description}` : reasonId;
}

function CreditNoteRow({
  company,
  note,
  reasons,
  canWrite,
  busy,
  isBusyNote,
  onEdit,
  onIssue,
  onReconcile,
}: {
  company: Company;
  note: CreditNote;
  reasons: CorrectionReason[];
  canWrite: boolean;
  busy: boolean;
  isBusyNote: boolean;
  onEdit: (note: CreditNote) => void;
  onIssue: (note: CreditNote) => void;
  onReconcile: (note: CreditNote) => void;
}) {
  const showEdit = canWrite && canEdit(note);
  const showIssue = canWrite && canSend(note) && company.can_issue === true;
  const showReconcile = canWrite && canReconcile(note);

  return (
    <article className="credit-note-item">
      <div className="credit-note-item-main">
        <div>
          <strong>{note.number || "Sin consecutivo"}</strong>
          {note.cude && <small className="credit-note-cude">CUDE: {note.cude}</small>}
          <small>{reasonLabel(note.correction_reason_id, reasons)}</small>
          {note.observations && <small>{note.observations}</small>}
        </div>
        <div className="credit-note-item-meta">
          <Badge status={note.status} environment={company.environment} />
          <strong className="numeric">{formatCop(note.totals.total)}</strong>
        </div>
      </div>

      {note.provider_message && (
        <div className="notice">
          <strong>Respuesta del proveedor</strong>
          <p>{note.provider_message}</p>
        </div>
      )}

      {Boolean(note.validation_errors?.length) && (
        <div className="notice">
          <strong>Datos por corregir</strong>
          <ul>
            {note.validation_errors?.map((message) => (
              <li key={message}>{message}</li>
            ))}
          </ul>
        </div>
      )}

      {(showEdit || showIssue || showReconcile) && (
        <div className="credit-note-actions">
          {showEdit && (
            <button
              type="button"
              className="btn btn-secondary"
              disabled={busy}
              onClick={() => onEdit(note)}
            >
              Editar
              <Pencil size={15} />
            </button>
          )}
          {showIssue && (
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              onClick={() => onIssue(note)}
            >
              {isBusyNote ? "Emitiendo…" : "Emitir nota crédito"}
              <Send size={15} />
            </button>
          )}
          {showReconcile && (
            <button
              type="button"
              className="btn btn-secondary"
              disabled={busy}
              onClick={() => onReconcile(note)}
            >
              {isBusyNote ? "Consultando…" : "Consultar resultado"}
              <RefreshCw size={15} />
            </button>
          )}
        </div>
      )}
    </article>
  );
}

export function CreditNotesSection({
  company,
  invoice,
}: {
  company: Company;
  invoice: Invoice;
}) {
  const creditNotes = useCreditNotes(company, invoice);
  if (!creditNotes.enabled) return null;

  const canWrite = canWriteInvoices(company);
  const canCreate = canWrite && isPositiveDecimal(creditNotes.summary.available_balance);
  const isFormOpen = creditNotes.formOpen || creditNotes.editingNote !== null;

  return (
    <section className="form-section credit-notes-section" aria-labelledby="credit-notes-heading">
      <div className="section-heading">
        <div>
          <div className="eyebrow">NOTAS CRÉDITO · DIAN 91</div>
          <h2 id="credit-notes-heading">Notas crédito</h2>
        </div>
        {canCreate && !isFormOpen && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={creditNotes.busy}
            onClick={() => creditNotes.startCreate()}
          >
            Nueva nota crédito
            <Plus size={17} />
          </button>
        )}
      </div>

      <div className="stats credit-notes-stats">
        <div>
          <span>Saldo disponible</span>
          <strong>{formatCop(creditNotes.summary.available_balance)}</strong>
        </div>
        <div>
          <span>Total acreditado</span>
          <strong>{formatCop(creditNotes.summary.credited_total)}</strong>
        </div>
        <div>
          <span>Total factura</span>
          <strong>{formatCop(creditNotes.summary.invoice_total)}</strong>
        </div>
      </div>

      <ErrorBox message={creditNotes.error} />

      {!isFormOpen && creditNotes.reasonsError && (
        <div className="credit-note-reasons-error">
          <ErrorBox message={creditNotes.reasonsError} />
          <button
            type="button"
            className="btn btn-secondary"
            disabled={creditNotes.reasonsLoading}
            onClick={() => creditNotes.retryReasons()}
          >
            Reintentar
          </button>
        </div>
      )}

      {isFormOpen && (
        <CreditNoteForm
          key={creditNotes.editingNote?.id ?? "new"}
          company={company}
          invoice={invoice}
          editingNote={creditNotes.editingNote}
          availableBalance={creditNotes.summary.available_balance}
          reasons={creditNotes.reasons}
          reasonsLoading={creditNotes.reasonsLoading}
          reasonsError={creditNotes.reasonsError}
          busy={creditNotes.busy}
          onRetryReasons={() => creditNotes.retryReasons()}
          onSubmit={(input) =>
            creditNotes.editingNote
              ? creditNotes.updateExisting(creditNotes.editingNote.id, input)
              : creditNotes.createAndIssue(input)
          }
          onCancel={() => creditNotes.cancelForm()}
        />
      )}

      {creditNotes.loading && creditNotes.summary.items.length === 0 ? (
        <p className="muted small">Cargando notas crédito…</p>
      ) : creditNotes.summary.items.length === 0 ? (
        <p className="muted small">Aún no hay notas crédito registradas para esta factura.</p>
      ) : (
        <div className="credit-notes-list">
          {creditNotes.summary.items.map((note) => (
            <CreditNoteRow
              key={note.id}
              company={company}
              note={note}
              reasons={creditNotes.reasons}
              canWrite={canWrite}
              busy={creditNotes.busy}
              isBusyNote={creditNotes.busyNoteId === note.id}
              onEdit={(item) => creditNotes.startEdit(item)}
              onIssue={(item) => void creditNotes.issueExisting(item)}
              onReconcile={(item) => void creditNotes.reconcile(item)}
            />
          ))}
        </div>
      )}
    </section>
  );
}
