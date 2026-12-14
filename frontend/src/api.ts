import { createClient } from "@supabase/supabase-js";

export const API_URL = (
  import.meta.env.VITE_API_URL || "http://127.0.0.1:8000"
).replace(/\/$/, "");
export const configured = Boolean(
  import.meta.env.VITE_SUPABASE_URL && import.meta.env.VITE_SUPABASE_ANON_KEY,
);
export const passwordSetupLink =
  typeof window !== "undefined" &&
  /(^|[#&])type=(invite|recovery)(&|$)/.test(window.location.hash);
export const supabase = configured
  ? createClient(
      import.meta.env.VITE_SUPABASE_URL,
      import.meta.env.VITE_SUPABASE_ANON_KEY,
    )
  : null;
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
export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const { data } = await supabase!.auth.getSession();
  if (!data.session)
    throw new ApiError("Tu sesión terminó. Inicia sesión de nuevo.", {}, 401);
  let response: Response;
  try {
    response = await fetch(`${API_URL}${path}`, {
      ...init,
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${data.session.access_token}`,
        ...init.headers,
      },
    });
  } catch {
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
  return response.status === 204
    ? (undefined as T)
    : ((await response.json()) as T);
}
export async function downloadDocument(
  company: string,
  id: string,
  format: "pdf" | "xml",
) {
  const { data } = await supabase!.auth.getSession();
  if (!data.session)
    throw new ApiError("Inicia sesión de nuevo para descargar.");
  const response = await fetch(
    `${API_URL}/companies/${encodeURIComponent(company)}/invoices/${encodeURIComponent(id)}/documents/${format}`,
    { headers: { Authorization: `Bearer ${data.session.access_token}` } },
  );
  if (!response.ok)
    throw new ApiError(
      "No se pudo descargar el archivo. Consulta el estado e intenta de nuevo.",
    );
  const url = URL.createObjectURL(await response.blob());
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `factura-${id}.${format}`;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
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
