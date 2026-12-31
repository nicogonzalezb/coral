import { createAuthClient } from "@neon/auth";
import { BetterAuthReactAdapter } from "@neon/auth/react/adapters";

function resolveApiUrl() {
  const raw = import.meta.env.VITE_API_URL;
  if (typeof raw === "string") return raw.replace(/\/$/, "");
  return import.meta.env.PROD ? "" : "http://127.0.0.1:8000";
}

const neonAuthUrl = import.meta.env.VITE_NEON_AUTH_URL?.trim() ?? "";
export const API_URL = resolveApiUrl();
export const configured = Boolean(neonAuthUrl);
export const authClient = configured
  ? createAuthClient(neonAuthUrl, {
      adapter: BetterAuthReactAdapter({
        fetchOptions: { credentials: "include" },
      }),
    })
  : null;

export function readResetToken(): string {
  if (typeof window === "undefined") return "";
  return new URLSearchParams(window.location.search).get("token")?.trim() ?? "";
}

export function readResetError(): string {
  if (typeof window === "undefined") return "";
  return new URLSearchParams(window.location.search).get("error")?.trim() ?? "";
}

export function clearResetParamsFromUrl(): void {
  if (typeof window === "undefined") return;
  const url = new URL(window.location.href);
  if (!url.searchParams.has("token") && !url.searchParams.has("error")) return;
  url.searchParams.delete("token");
  url.searchParams.delete("error");
  const search = url.searchParams.toString();
  const nextUrl = `${url.pathname}${search ? `?${search}` : ""}${url.hash}`;
  window.history.replaceState({}, "", nextUrl);
}

type TokenResult =
  | { kind: "ok"; token: string }
  | { kind: "unauthorized" }
  | { kind: "retryable"; status: number }
  | { kind: "stale" };

const NETWORK_ERROR_MESSAGE =
  "No se pudo conectar con Coral. Revisa tu conexión e intenta de nuevo.";

let activeTokenUserId: string | null = null;
let cachedJwt: string | null = null;
let cachedJwtUserId: string | null = null;
let pendingJwt: Promise<TokenResult> | null = null;
let pendingJwtUserId: string | null = null;
let tokenCacheVersion = 0;
let pendingSignOut: Promise<void> | null = null;

export function clearAccessTokenCache(): void {
  tokenCacheVersion += 1;
  cachedJwt = null;
  cachedJwtUserId = null;
  pendingJwt = null;
  pendingJwtUserId = null;
}

export function setAccessTokenUserId(userId: string | null): void {
  if (activeTokenUserId === userId) return;
  activeTokenUserId = userId;
  clearAccessTokenCache();
}

async function endExpiredSession(): Promise<void> {
  clearAccessTokenCache();
  if (!authClient) return;
  if (pendingSignOut) return pendingSignOut;
  const request = Promise.resolve(authClient.signOut())
    .then(() => undefined)
    .catch(() => undefined);
  pendingSignOut = request;
  try {
    await request;
  } finally {
    if (pendingSignOut === request) pendingSignOut = null;
  }
}

function extractErrorStatus(error: unknown): number {
  if (!error || typeof error !== "object") return 0;
  const candidate = error as {
    status?: unknown;
    error?: { status?: unknown; error?: { status?: unknown } };
  };
  if (typeof candidate.error?.error?.status === "number") {
    return candidate.error.error.status;
  }
  if (typeof candidate.error?.status === "number") {
    return candidate.error.status;
  }
  if (typeof candidate.status === "number") {
    return candidate.status;
  }
  return 0;
}

function classifyTokenError(error: unknown): TokenResult {
  const status = extractErrorStatus(error);
  if (status === 401 || status === 403) {
    return { kind: "unauthorized" };
  }
  return { kind: "retryable", status };
}

async function fetchFreshJwt(
  version: number,
  userId: string | null,
): Promise<TokenResult> {
  if (!authClient) return { kind: "unauthorized" };
  try {
    const { data, error } = await authClient.token();
    if (tokenCacheVersion !== version || activeTokenUserId !== userId) {
      return { kind: "stale" };
    }
    if (error) {
      cachedJwt = null;
      cachedJwtUserId = null;
      return classifyTokenError(error);
    }
    const token = data?.token?.trim();
    if (!token) {
      cachedJwt = null;
      cachedJwtUserId = null;
      return { kind: "retryable", status: 0 };
    }
    cachedJwt = token;
    cachedJwtUserId = userId;
    return { kind: "ok", token };
  } catch (err) {
    if (tokenCacheVersion !== version || activeTokenUserId !== userId) {
      return { kind: "stale" };
    }
    cachedJwt = null;
    cachedJwtUserId = null;
    return classifyTokenError(err);
  }
}

async function getAccessTokenResult(
  forceRefresh = false,
): Promise<TokenResult> {
  if (!authClient) return { kind: "unauthorized" };
  const userId = activeTokenUserId;
  if (!forceRefresh && cachedJwt && cachedJwtUserId === userId) {
    return { kind: "ok", token: cachedJwt };
  }
  if (!forceRefresh && pendingJwt && pendingJwtUserId === userId) {
    return pendingJwt;
  }
  cachedJwt = null;
  cachedJwtUserId = null;
  const version = tokenCacheVersion;
  const request = fetchFreshJwt(version, userId);
  pendingJwt = request;
  pendingJwtUserId = userId;
  try {
    return await request;
  } finally {
    if (pendingJwt === request) {
      pendingJwt = null;
      pendingJwtUserId = null;
    }
  }
}

export async function getAccessToken(
  forceRefresh = false,
): Promise<string | null> {
  const result = await getAccessTokenResult(forceRefresh);
  return result.kind === "ok" ? result.token : null;
}

async function resolveTokenForRequest(
  forceRefresh: boolean,
  sessionErrorMessage: string,
): Promise<string> {
  let result = await getAccessTokenResult(forceRefresh);
  if (result.kind === "stale" && activeTokenUserId) {
    result = await getAccessTokenResult(true);
  }
  if (result.kind === "ok") return result.token;
  if (result.kind === "unauthorized") {
    await endExpiredSession();
    throw new ApiError(sessionErrorMessage, {}, 401);
  }
  if (result.kind === "retryable") {
    throw new ApiError(NETWORK_ERROR_MESSAGE, {}, result.status);
  }
  throw new ApiError(NETWORK_ERROR_MESSAGE, {}, 0);
}

async function fetchWithAuth(
  url: string,
  init: RequestInit,
  sessionErrorMessage: string,
): Promise<Response> {
  const token = await resolveTokenForRequest(false, sessionErrorMessage);
  const send = (jwt: string) =>
    fetch(url, {
      ...init,
      headers: {
        ...init.headers,
        Authorization: `Bearer ${jwt}`,
      },
    });
  const firstResponse = await send(token);
  if (firstResponse.status !== 401) return firstResponse;
  const refreshed = await resolveTokenForRequest(true, sessionErrorMessage);
  const retryResponse = await send(refreshed);
  if (retryResponse.status === 401) {
    await endExpiredSession();
  }
  return retryResponse;
}
export interface Company {
  id: string;
  nit: string;
  dv: string;
  legal_name: string;
  environment: "sandbox" | "production";
  role: string;
  can_issue?: boolean;
  issue_block_reason?: string | null;
  can_view_provider_history?: boolean;
}
export interface Me {
  user_id: string;
  email: string;
  companies: Company[];
}
export interface Item {
  description: string;
  quantity: string;
  unit_price: string;
  discount_percent: string;
  tax_percent: "0" | "5" | "19";
}
export interface Draft {
  issue_date: string;
  due_date: string | null;
  currency: "COP";
  payment_form: "cash" | "credit";
  payment_method: "cash" | "bank_transfer" | "card" | "other";
  customer: {
    document_type: string;
    document_number: string;
    name: string;
    email: string;
    address: string;
    city: string;
    phone: string;
    dv: string;
    type_organization: "company" | "person";
  };
  items: Item[];
  notes: string;
}
export interface Totals {
  subtotal: string;
  discount: string;
  tax: string;
  total: string;
}
export type Status =
  | "draft"
  | "queued"
  | "submitting"
  | "authorized"
  | "rejected"
  | "unknown"
  | "validation_error";
export interface Invoice {
  id: string;
  status: Status;
  number?: string | null;
  created_at: string;
  payload: Draft;
  totals: Totals;
  provider_message?: string | null;
  documents?: { pdf: boolean; xml: boolean };
  result_code?: string | null;
  validation_errors?: string[];
  content_locked?: boolean;
}
export interface CorrectionReason {
  id: string;
  document_id: number;
  code: string;
  description: string;
}
export interface CorrectionReasonsResponse {
  document_id: number | null;
  items: CorrectionReason[];
}
export interface CreditNote {
  id: string;
  invoice_id: string;
  status: Status;
  correction_reason_id: string;
  observations?: string | null;
  number?: string | null;
  cude?: string | null;
  payload: Draft;
  totals: Totals;
  provider_message?: string | null;
  documents?: { pdf: boolean; xml: boolean };
  result_code?: string | null;
  validation_errors?: string[];
  content_locked?: boolean;
  issued_at?: string | null;
  created_at: string;
}
export interface InvoiceCreditNotesResponse {
  invoice_total: string;
  credited_total: string;
  available_balance: string;
  items: CreditNote[];
}
export interface CreditNoteInput {
  correction_reason_id: string;
  observations?: string | null;
  payload: Draft;
}
export interface DebitNote {
  id: string;
  invoice_id: string;
  status: Status;
  correction_reason_id: string;
  observations?: string | null;
  number?: string | null;
  cude?: string | null;
  payload: Draft;
  totals: Totals;
  provider_message?: string | null;
  documents?: { pdf: boolean; xml: boolean };
  result_code?: string | null;
  validation_errors?: string[];
  content_locked?: boolean;
  issued_at?: string | null;
  created_at: string;
}
export interface InvoiceDebitNotesResponse {
  invoice_total: string;
  debited_total: string;
  items: DebitNote[];
}
export interface DebitNoteInput {
  correction_reason_id: string;
  observations?: string | null;
  payload: Draft;
}
export interface ProviderHistoryRecord {
  provider_reference?: string | null;
  number?: string | null;
  issue_date?: string | null;
  customer_name?: string | null;
  customer_document?: string | null;
  total?: string | null;
  status?: string | null;
}
export interface ProviderHistoryPage {
  items: ProviderHistoryRecord[];
  page: number;
  limit: number;
  total: number;
}
export class ApiError extends Error {
  constructor(
    message: string,
    public fields: Record<string, string> = {},
    public status = 0,
    public code = "",
  ) {
    super(message);
  }
}
async function request(path: string, init: RequestInit): Promise<Response> {
  let response: Response;
  try {
    response = await fetchWithAuth(
      `${API_URL}${path}`,
      {
        ...init,
        headers: {
          "Content-Type": "application/json",
          ...init.headers,
        },
      },
      "Tu sesión terminó. Inicia sesión de nuevo.",
    );
  } catch (err) {
    if (err instanceof ApiError) throw err;
    throw new ApiError(
      "No se pudo conectar con Coral. Revisa tu conexión e intenta de nuevo.",
    );
  }
  if (!response.ok) {
    const error = await response.json().catch(() => ({}));
    const fields: Record<string, string> = {};
    if (Array.isArray(error.detail))
      for (const d of error.detail)
        fields[d.loc?.filter((v: string) => v !== "body").join(".")] = d.msg;
    throw new ApiError(
      typeof error.detail === "string"
        ? error.detail
        : "No se pudo completar la operación. Revisa los campos e intenta de nuevo.",
      fields,
      response.status,
      typeof error.code === "string" ? error.code : "",
    );
  }
  return response;
}
export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const response = await request(path, init);
  return response.status === 204
    ? (undefined as T)
    : ((await response.json()) as T);
}
export async function apiBlob(path: string): Promise<Blob> {
  const response = await request(path, {});
  return response.blob();
}
export async function downloadDocument(
  company: string,
  id: string,
  format: "pdf" | "xml",
) {
  let response: Response;
  try {
    response = await fetchWithAuth(
      `${API_URL}/companies/${encodeURIComponent(company)}/invoices/${encodeURIComponent(id)}/documents/${format}`,
      {},
      "Inicia sesión de nuevo para descargar.",
    );
  } catch (err) {
    if (err instanceof ApiError) throw err;
    throw new ApiError(
      "No se pudo descargar el archivo. Consulta el estado e intenta de nuevo.",
    );
  }
  if (!response.ok)
    throw new ApiError(
      "No se pudo descargar el archivo. Consulta el estado e intenta de nuevo.",
      {},
      response.status,
    );
  const url = URL.createObjectURL(await response.blob());
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `factura-${id}.${format}`;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
export function listInvoiceCreditNotes(
  companyId: string,
  invoiceId: string,
): Promise<InvoiceCreditNotesResponse> {
  return api<InvoiceCreditNotesResponse>(
    `/companies/${encodeURIComponent(companyId)}/invoices/${encodeURIComponent(invoiceId)}/credit-notes`,
  );
}
export function createCreditNote(
  companyId: string,
  invoiceId: string,
  input: CreditNoteInput,
): Promise<CreditNote> {
  return api<CreditNote>(
    `/companies/${encodeURIComponent(companyId)}/invoices/${encodeURIComponent(invoiceId)}/credit-notes`,
    {
      method: "POST",
      body: JSON.stringify(input),
    },
  );
}
export function updateCreditNote(
  companyId: string,
  creditNoteId: string,
  input: CreditNoteInput,
): Promise<CreditNote> {
  return api<CreditNote>(
    `/companies/${encodeURIComponent(companyId)}/credit-notes/${encodeURIComponent(creditNoteId)}`,
    {
      method: "PATCH",
      body: JSON.stringify(input),
    },
  );
}
export function issueCreditNote(
  companyId: string,
  creditNoteId: string,
  idempotencyKey: string,
): Promise<CreditNote> {
  return api<CreditNote>(
    `/companies/${encodeURIComponent(companyId)}/credit-notes/${encodeURIComponent(creditNoteId)}/issue`,
    {
      method: "POST",
      headers: { "Idempotency-Key": idempotencyKey },
      body: JSON.stringify({}),
    },
  );
}
export function reconcileCreditNote(
  companyId: string,
  creditNoteId: string,
): Promise<CreditNote> {
  return api<CreditNote>(
    `/companies/${encodeURIComponent(companyId)}/credit-notes/${encodeURIComponent(creditNoteId)}/reconcile`,
    {
      method: "POST",
      body: JSON.stringify({}),
    },
  );
}
export function listInvoiceDebitNotes(
  companyId: string,
  invoiceId: string,
): Promise<InvoiceDebitNotesResponse> {
  return api<InvoiceDebitNotesResponse>(
    `/companies/${encodeURIComponent(companyId)}/invoices/${encodeURIComponent(invoiceId)}/debit-notes`,
  );
}
export function createDebitNote(
  companyId: string,
  invoiceId: string,
  input: DebitNoteInput,
): Promise<DebitNote> {
  return api<DebitNote>(
    `/companies/${encodeURIComponent(companyId)}/invoices/${encodeURIComponent(invoiceId)}/debit-notes`,
    {
      method: "POST",
      body: JSON.stringify(input),
    },
  );
}
export function getDebitNote(
  companyId: string,
  debitNoteId: string,
): Promise<DebitNote> {
  return api<DebitNote>(
    `/companies/${encodeURIComponent(companyId)}/debit-notes/${encodeURIComponent(debitNoteId)}`,
  );
}
export function updateDebitNote(
  companyId: string,
  debitNoteId: string,
  input: DebitNoteInput,
): Promise<DebitNote> {
  return api<DebitNote>(
    `/companies/${encodeURIComponent(companyId)}/debit-notes/${encodeURIComponent(debitNoteId)}`,
    {
      method: "PATCH",
      body: JSON.stringify(input),
    },
  );
}
export function issueDebitNote(
  companyId: string,
  debitNoteId: string,
  idempotencyKey: string,
): Promise<DebitNote> {
  return api<DebitNote>(
    `/companies/${encodeURIComponent(companyId)}/debit-notes/${encodeURIComponent(debitNoteId)}/issue`,
    {
      method: "POST",
      headers: { "Idempotency-Key": idempotencyKey },
      body: JSON.stringify({}),
    },
  );
}
export function reconcileDebitNote(
  companyId: string,
  debitNoteId: string,
): Promise<DebitNote> {
  return api<DebitNote>(
    `/companies/${encodeURIComponent(companyId)}/debit-notes/${encodeURIComponent(debitNoteId)}/reconcile`,
    {
      method: "POST",
      body: JSON.stringify({}),
    },
  );
}
export function listCorrectionReasons(
  companyId: string,
  documentId = 5,
): Promise<CorrectionReasonsResponse> {
  return api<CorrectionReasonsResponse>(
    `/companies/${encodeURIComponent(companyId)}/catalogs/correction-notes?document_id=${encodeURIComponent(String(documentId))}`,
  );
}
export function blankDraft(): Draft {
  return {
    issue_date: new Intl.DateTimeFormat("en-CA", {
      timeZone: "America/Bogota",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
    }).format(new Date()),
    due_date: null,
    currency: "COP",
    payment_form: "cash",
    payment_method: "bank_transfer",
    customer: {
      document_type: "NIT",
      document_number: "",
      name: "",
      email: "",
      address: "",
      city: "",
      phone: "",
      dv: "",
      type_organization: "company",
    },
    items: [
      {
        description: "",
        quantity: "1",
        unit_price: "0",
        discount_percent: "0",
        tax_percent: "19",
      },
    ],
    notes: "",
  };
}
