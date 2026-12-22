import { Pencil, Plus, RefreshCw, Send } from "lucide-react";
import type { Company, CorrectionReason, DebitNote, Invoice } from "../../api";
import { canWriteInvoices } from "../../company";
import { canEdit, canReconcile, canSend } from "../../invoice-state";
import { formatCop } from "../../money";
import { ErrorBox } from "../../ui";
import { Badge } from "../badge";
import { DebitNoteForm } from "./debit-note-form";
import { useDebitNotes } from "./use-debit-notes";

function reasonLabel(reasonId: string, reasons: CorrectionReason[]): string {
  const match = reasons.find((reason) => reason.id === reasonId || reason.code === reasonId);
  return match ? `${match.code} - ${match.description}` : reasonId;
}

function DebitNoteRow({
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
  note: DebitNote;
  reasons: CorrectionReason[];
  canWrite: boolean;
  busy: boolean;
  isBusyNote: boolean;
  onEdit: (note: DebitNote) => void;
  onIssue: (note: DebitNote) => void;
  onReconcile: (note: DebitNote) => void;
}) {
  const showEdit = canWrite && canEdit(note);
  const showIssue = canWrite && canSend(note) && company.can_issue === true;
  const showReconcile = canWrite && canReconcile(note);

  return (
    <article className="debit-note-item">
      <div className="debit-note-item-main">
        <div>
          <strong>{note.number || "Sin consecutivo"}</strong>
          {note.cude && <small className="debit-note-cude">CUDE: {note.cude}</small>}
          <small>{reasonLabel(note.correction_reason_id, reasons)}</small>
          {note.observations && <small>{note.observations}</small>}
        </div>
        <div className="debit-note-item-meta">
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
        <div className="debit-note-actions">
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
              {isBusyNote ? "Emitiendo…" : "Emitir nota débito"}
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

export function DebitNotesSection({
  company,
  invoice,
}: {
  company: Company;
  invoice: Invoice;
}) {
  const debitNotes = useDebitNotes(company, invoice);
  if (!debitNotes.enabled) return null;

  const canWrite = canWriteInvoices(company);
  const isFormOpen = debitNotes.formOpen || debitNotes.editingNote !== null;

  return (
    <section className="form-section debit-notes-section" aria-labelledby="debit-notes-heading">
      <div className="section-heading">
        <div>
          <div className="eyebrow">NOTAS DÉBITO · DIAN 92</div>
          <h2 id="debit-notes-heading">Notas débito</h2>
        </div>
        {canWrite && !isFormOpen && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={debitNotes.busy}
            onClick={() => debitNotes.startCreate()}
          >
            Nueva nota débito
            <Plus size={17} />
          </button>
        )}
      </div>

      <div className="stats debit-notes-stats">
        <div>
          <span>Total debitado</span>
          <strong>{formatCop(debitNotes.summary.debited_total)}</strong>
        </div>
        <div>
          <span>Total factura</span>
          <strong>{formatCop(debitNotes.summary.invoice_total)}</strong>
        </div>
      </div>

      <ErrorBox message={debitNotes.error} />

      {!isFormOpen && debitNotes.reasonsError && (
        <div className="debit-note-reasons-error">
          <ErrorBox message={debitNotes.reasonsError} />
          <button
            type="button"
            className="btn btn-secondary"
            disabled={debitNotes.reasonsLoading}
            onClick={() => debitNotes.retryReasons()}
          >
            Reintentar
          </button>
        </div>
      )}

      {isFormOpen && (
        <DebitNoteForm
          key={debitNotes.editingNote?.id ?? "new"}
          company={company}
          invoice={invoice}
          editingNote={debitNotes.editingNote}
          reasons={debitNotes.reasons}
          reasonsLoading={debitNotes.reasonsLoading}
          reasonsError={debitNotes.reasonsError}
          busy={debitNotes.busy}
          onRetryReasons={() => debitNotes.retryReasons()}
          onSubmit={(input) =>
            debitNotes.editingNote
              ? debitNotes.updateExisting(debitNotes.editingNote.id, input)
              : debitNotes.createAndIssue(input)
          }
          onCancel={() => debitNotes.cancelForm()}
        />
      )}

      {debitNotes.loading && debitNotes.summary.items.length === 0 ? (
        <p className="muted small">Cargando notas débito…</p>
      ) : debitNotes.summary.items.length === 0 ? (
        <p className="muted small">Aún no hay notas débito registradas para esta factura.</p>
      ) : (
        <div className="debit-notes-list">
          {debitNotes.summary.items.map((note) => (
            <DebitNoteRow
              key={note.id}
              company={company}
              note={note}
              reasons={debitNotes.reasons}
              canWrite={canWrite}
              busy={debitNotes.busy}
              isBusyNote={debitNotes.busyNoteId === note.id}
              onEdit={(item) => debitNotes.startEdit(item)}
              onIssue={(item) => void debitNotes.issueExisting(item)}
              onReconcile={(item) => void debitNotes.reconcile(item)}
            />
          ))}
        </div>
      )}
    </section>
  );
}
