import { useCallback, useEffect, useRef, useState } from "react";
import {
  createCreditNote,
  issueCreditNote,
  listCorrectionReasons,
  listInvoiceCreditNotes,
  reconcileCreditNote,
  updateCreditNote,
} from "../../api";
import type {
  Company,
  CorrectionReason,
  CreditNote,
  CreditNoteInput,
  Invoice,
  InvoiceCreditNotesResponse,
} from "../../api";

function defaultSummary(invoice: Invoice): InvoiceCreditNotesResponse {
  return {
    invoice_total: invoice.totals.total,
    credited_total: "0.00",
    available_balance: invoice.totals.total,
    items: [],
  };
}

function isCreditNotesResponse(value: unknown): value is InvoiceCreditNotesResponse {
  if (!value || typeof value !== "object") return false;
  const record = value as Record<string, unknown>;
  return (
    typeof record.invoice_total === "string" &&
    typeof record.credited_total === "string" &&
    typeof record.available_balance === "string" &&
    Array.isArray(record.items)
  );
}

function isCorrectionReasonsResponse(value: unknown): value is { items: CorrectionReason[] } {
  if (!value || typeof value !== "object") return false;
  const record = value as Record<string, unknown>;
  return Array.isArray(record.items);
}

export function useCreditNotes(company: Company, invoice: Invoice) {
  const enabled = invoice.status === "authorized";
  const [summary, setSummary] = useState<InvoiceCreditNotesResponse>(() => defaultSummary(invoice));
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [busyNoteId, setBusyNoteId] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [formOpen, setFormOpen] = useState(false);
  const [editingNote, setEditingNote] = useState<CreditNote | null>(null);
  const [reasons, setReasons] = useState<CorrectionReason[]>([]);
  const [reasonsLoaded, setReasonsLoaded] = useState(false);
  const [reasonsAttempted, setReasonsAttempted] = useState(false);
  const [reasonsLoading, setReasonsLoading] = useState(false);
  const [reasonsError, setReasonsError] = useState("");
  const actionInFlight = useRef(false);
  const reasonsInFlight = useRef(false);
  const issueKeys = useRef<Map<string, string>>(new Map());

  const refresh = useCallback(async () => {
    if (!enabled) return;
    setLoading(true);
    try {
      const response = await listInvoiceCreditNotes(company.id, invoice.id);
      setSummary(isCreditNotesResponse(response) ? response : defaultSummary(invoice));
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setLoading(false);
    }
  }, [company.id, enabled, invoice]);

  const fetchReasons = useCallback(async () => {
    if (!enabled || reasonsLoaded || reasonsInFlight.current) return;
    reasonsInFlight.current = true;
    setReasonsAttempted(true);
    setReasonsLoading(true);
    setReasonsError("");
    try {
      const response = await listCorrectionReasons(company.id, 5);
      if (isCorrectionReasonsResponse(response)) {
        setReasons(response.items);
        setReasonsLoaded(true);
      } else {
        setReasonsError("No se pudieron cargar los motivos de corrección.");
      }
    } catch (err) {
      setReasonsError((err as Error).message);
    } finally {
      reasonsInFlight.current = false;
      setReasonsLoading(false);
    }
  }, [company.id, enabled, reasonsLoaded]);

  const retryReasons = useCallback(() => {
    if (!enabled || reasonsInFlight.current) return;
    void fetchReasons();
  }, [enabled, fetchReasons]);

  useEffect(() => {
    setFormOpen(false);
    setEditingNote(null);
    setError("");
    setSummary(defaultSummary(invoice));
    if (enabled) void refresh();
  }, [company.id, enabled, invoice.id, refresh]);

  useEffect(() => {
    reasonsInFlight.current = false;
    setReasons([]);
    setReasonsLoaded(false);
    setReasonsAttempted(false);
    setReasonsError("");
  }, [company.id]);

  useEffect(() => {
    const needsReasons = formOpen || editingNote !== null || summary.items.length > 0;
    if (
      enabled &&
      needsReasons &&
      !reasonsLoaded &&
      !reasonsLoading &&
      !reasonsAttempted &&
      !reasonsError
    ) {
      void fetchReasons();
    }
  }, [
    editingNote,
    enabled,
    fetchReasons,
    formOpen,
    reasonsAttempted,
    reasonsError,
    reasonsLoaded,
    reasonsLoading,
    summary.items.length,
  ]);

  function keyFor(noteId: string) {
    const existing = issueKeys.current.get(noteId);
    if (existing) return existing;
    const created = crypto.randomUUID();
    issueKeys.current.set(noteId, created);
    return created;
  }

  function startCreate() {
    setEditingNote(null);
    setFormOpen(true);
    setError("");
  }

  function startEdit(note: CreditNote) {
    setFormOpen(false);
    setEditingNote(note);
    setError("");
  }

  function cancelForm() {
    setFormOpen(false);
    setEditingNote(null);
  }

  async function createAndIssue(input: CreditNoteInput): Promise<boolean> {
    if (actionInFlight.current) return false;
    actionInFlight.current = true;
    setBusy(true);
    setError("");
    let created: CreditNote | null = null;
    try {
      created = await createCreditNote(company.id, invoice.id, input);
      const idempotencyKey = keyFor(created.id);
      await issueCreditNote(company.id, created.id, idempotencyKey);
      issueKeys.current.delete(created.id);
      await refresh();
      setFormOpen(false);
      return true;
    } catch (err) {
      setError((err as Error).message);
      if (created) {
        setFormOpen(false);
        await refresh();
      }
      return false;
    } finally {
      actionInFlight.current = false;
      setBusy(false);
    }
  }

  async function updateExisting(creditNoteId: string, input: CreditNoteInput): Promise<boolean> {
    if (actionInFlight.current) return false;
    actionInFlight.current = true;
    setBusy(true);
    setBusyNoteId(creditNoteId);
    setError("");
    try {
      await updateCreditNote(company.id, creditNoteId, input);
      issueKeys.current.delete(creditNoteId);
      await refresh();
      setEditingNote(null);
      return true;
    } catch (err) {
      setError((err as Error).message);
      return false;
    } finally {
      actionInFlight.current = false;
      setBusy(false);
      setBusyNoteId(null);
    }
  }

  async function issueExisting(creditNote: CreditNote) {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(true);
    setBusyNoteId(creditNote.id);
    setError("");
    try {
      const idempotencyKey = keyFor(creditNote.id);
      await issueCreditNote(company.id, creditNote.id, idempotencyKey);
      issueKeys.current.delete(creditNote.id);
      await refresh();
    } catch (err) {
      setError((err as Error).message);
      await refresh();
    } finally {
      actionInFlight.current = false;
      setBusy(false);
      setBusyNoteId(null);
    }
  }

  async function reconcile(creditNote: CreditNote) {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(true);
    setBusyNoteId(creditNote.id);
    setError("");
    try {
      await reconcileCreditNote(company.id, creditNote.id);
      await refresh();
    } catch (err) {
      setError((err as Error).message);
      await refresh();
    } finally {
      actionInFlight.current = false;
      setBusy(false);
      setBusyNoteId(null);
    }
  }

  return {
    enabled,
    summary,
    loading,
    busy,
    busyNoteId,
    error,
    formOpen,
    editingNote,
    startCreate,
    startEdit,
    cancelForm,
    reasons,
    reasonsLoading,
    reasonsError,
    retryReasons,
    createAndIssue,
    updateExisting,
    issueExisting,
    reconcile,
  };
}
