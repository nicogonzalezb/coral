import type { Invoice, Status } from "./api";

const sendableStatuses: Status[] = ["draft", "validation_error", "rejected"];

export const canSend = (invoice: Invoice) => sendableStatuses.includes(invoice.status);

export const canEdit = (invoice: Invoice) => canSend(invoice) && !invoice.content_locked;

export const isAwaitingResult = (invoice: Invoice) =>
  invoice.status === "unknown" || invoice.status === "submitting";

export const canReconcile = (invoice: Invoice) =>
  isAwaitingResult(invoice) || (invoice.status === "draft" && Boolean(invoice.content_locked));

export const isResend = (invoice: Invoice) =>
  invoice.status === "validation_error" ||
  invoice.status === "rejected" ||
  Boolean(invoice.content_locked);

export const opensInForm = (invoice: Invoice) =>
  invoice.status === "draft" && !invoice.content_locked && !invoice.result_code;
