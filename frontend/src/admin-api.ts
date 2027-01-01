import { api, apiBlob } from "./api";
import type { Company } from "./api";

export type Environment = Company["environment"];
export type Role = "admin" | "facturador";
export interface AccountingRegime {
  code: string;
  description: string;
}
export interface Resolution {
  number: string;
  prefix: string;
  range_from: number;
  range_to: number;
  valid_from: string;
  valid_to: string;
}
export interface CompanyData {
  nit: string;
  dv: string;
  legal_name: string;
  environment: Environment;
  regime: string | null;
  logo_url: string | null;
  contact_email: string | null;
  contact_phone: string | null;
  contact_address: string | null;
  maticerts_account_id: number | null;
  resolution: Resolution | null;
}
export type CompanySettings = CompanyData & { id: string };
export interface Member {
  user_id: string;
  role: Role;
  active: boolean;
  email: string | null;
  name: string | null;
}
export type ConnectionMode = "casa_software" | "manual";
export type ProvisioningStatus =
  | "no_aplica"
  | "pendiente"
  | "conectado"
  | "error_reintentable"
  | "error_requiere_revision";
export interface TokenStatus {
  configured: boolean;
  environment: Environment | null;
  updated_at: string | null;
  connection_mode: ConnectionMode;
  casa_software_available: boolean;
  provisioning_status: ProvisioningStatus;
  provisioning_error_code: string | null;
  has_client_uuid: boolean;
}

const companyPath = (id: string) => `/companies/${encodeURIComponent(id)}`;
const send = <T,>(path: string, method: string, body?: unknown) =>
  api<T>(path, { method, body: body === undefined ? undefined : JSON.stringify(body) });

export const getSetup = () => api<{ can_create_company: boolean }>("/setup");
export const getAccountingRegimes = (environment: Environment) =>
  api<{ items: AccountingRegime[] }>(`/catalogs/accounting-regimes?environment=${environment}`);
export const createCompany = (data: CompanyData) =>
  send<CompanySettings>("/companies", "POST", data);
export const getCompany = (id: string) => api<CompanySettings>(companyPath(id));
export const updateCompany = (id: string, data: CompanyData) =>
  send<CompanySettings>(companyPath(id), "PUT", data);
export const getCompanyLogo = (id: string) => apiBlob(`${companyPath(id)}/logo`);
export const uploadCompanyLogo = (id: string, file: File) =>
  api<unknown>(`${companyPath(id)}/logo`, {
    method: "PUT",
    headers: { "Content-Type": file.type },
    body: file,
  });
export const deleteCompanyLogo = (id: string) =>
  send<void>(`${companyPath(id)}/logo`, "DELETE");
export const listMembers = (id: string) =>
  api<{ items: Member[] }>(`${companyPath(id)}/users`);
export const addMember = (
  id: string,
  member: { user_id: string; role: Role; name: string | null; email: string | null },
) => send<Member>(`${companyPath(id)}/users`, "POST", member);
export const changeMember = (
  id: string,
  userId: string,
  change: { role?: Role; active?: boolean },
) => send<Member>(`${companyPath(id)}/users/${encodeURIComponent(userId)}`, "PATCH", change);
export const getTokenStatus = (id: string) =>
  api<TokenStatus>(`${companyPath(id)}/matias-token`);
export const saveToken = (id: string, token: string, environment: Environment) =>
  send<TokenStatus>(`${companyPath(id)}/matias-token`, "PUT", { token, environment });
export const deleteToken = (id: string) =>
  send<TokenStatus>(`${companyPath(id)}/matias-token`, "DELETE");
export const retryMatiasConnection = (id: string) =>
  send<TokenStatus>(`${companyPath(id)}/matias-connection/retry`, "POST");
