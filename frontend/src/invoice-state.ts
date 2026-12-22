import type { Invoice, Status } from "./api";

type FiscalDocument = Pick<Invoice, "status" | "content_locked">;

const sendableStatuses: Status[] = ["draft", "validation_error", "rejected"];

export const canSend = (document: FiscalDocument) => sendableStatuses.includes(document.status);

export const canEdit = (document: FiscalDocument) => canSend(document) && !document.content_locked;

export const isAwaitingResult = (document: FiscalDocument) =>
  document.status === "unknown" || document.status === "submitting";

export const canReconcile = (document: FiscalDocument) =>
  isAwaitingResult(document) || (document.status === "draft" && Boolean(document.content_locked));

export const isResend = (document: FiscalDocument) =>
  document.status === "validation_error" ||
  document.status === "rejected" ||
  Boolean(document.content_locked);

export const opensInForm = (invoice: Invoice) =>
  invoice.status === "draft" && !invoice.content_locked && !invoice.result_code;
