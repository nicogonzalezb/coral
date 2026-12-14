import React, { useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import type { Session } from "@supabase/supabase-js";
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  Check,
  ChevronDown,
  FileText,
  LogOut,
  Plus,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import {
  api,
  ApiError,
  blankDraft,
  configured,
  downloadDocument,
  passwordSetupLink,
  supabase,
} from "./api";
import type { Company, Draft, Invoice, Item, Me, ProviderHistoryPage, ProviderHistoryRecord, Status, Totals } from "./api";
import { formatCop } from "./money";
import { getSetup } from "./admin-api";
import { CompanyScreen } from "./admin-company";
import { TokenScreen } from "./admin-token";
import { UsersScreen } from "./admin-users";
import { ReleaseInvoice } from "./invoice-release";
import { canEdit, canReconcile, canSend, isAwaitingResult, isResend, opensInForm } from "./invoice-state";
import { ErrorBox } from "./ui";
import "./modernist.css";
import "./styles.css";

const labels: Record<Status, string> = {
  draft: "Borrador",
  queued: "En cola",
  submitting: "Enviando",
  authorized: "Aceptada",
  rejected: "Rechazada",
  unknown: "Resultado por confirmar",
  validation_error: "Error de validación",
};
const environmentName = (environment: Company["environment"]) =>
  environment === "production" ? "Producción" : "Sandbox · pruebas";
const canWriteInvoices = (company: Company) =>
  ["admin", "administrador", "facturador"].includes(
    company.role.trim().toLowerCase(),
  );
const canAdminister = (company: Company) => company.role === "admin";
const adminViews = [
  ["company", "Empresa"],
  ["users", "Usuarios"],
  ["token", "Token Matías"],
] as const;
type AdminView = (typeof adminViews)[number][0];
const isAdminView = (view: string): view is AdminView =>
  adminViews.some(([key]) => key === view);
const issueBlockMessages: Record<string, string> = {
  rol_sin_permiso: "Tu rol no permite emitir facturas en esta empresa.",
  falta_token_proveedor: "Falta conectar el proveedor de facturación de esta empresa.",
  falta_resolucion: "Falta configurar la resolución de facturación de esta empresa.",
};
const issueBlockMessage = (reason?: string | null) =>
  (reason && issueBlockMessages[reason]) ||
  reason ||
  "El servidor no confirma que la conexión y la resolución estén listas para emitir en este ambiente.";
const statusName = (status: Status, environment: Company["environment"]) =>
  status === "authorized" && environment === "sandbox"
    ? "Aceptada en sandbox"
    : status === "authorized" && environment === "production"
      ? "Aceptada por proveedor"
    : labels[status];
const money = formatCop;
function Badge({ status, environment }: { status: Status; environment: Company["environment"] }) {
  return (
    <span className={`status status-${status}`}>
      {statusName(status, environment) ?? status}
    </span>
  );
}
function Logo() {
  return (
    <img
      className="logo"
      src="/coral-logo.svg"
      alt="Coral"
      width="139"
      height="40"
    />
  );
}
function Login() {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  return (
    <main className="login-layout">
      <div className="login-story">
        <Logo />
        <span className="eyebrow">TU EMPRESA, EN ORDEN.</span>
        <h1>
          Menos vueltas.
          <br />
          Más facturas.
        </h1>
        <p>Un solo lugar para facturar por cada una de tus empresas.</p>
        <div className="story-bottom">
          CORAL / FACTURACIÓN ELECTRÓNICA <ArrowRight size={24} />
        </div>
      </div>
      <section className="login-form">
        <div className="status sandbox">FACTURACIÓN ELECTRÓNICA</div>
        <h2>Entra a Coral</h2>
        <p className="muted">Usa el acceso habilitado para tu empresa.</p>
        {!configured ? (
          <div className="notice">
            Configura la URL y la clave pública de Supabase para iniciar sesión.
            Consulta el README de coral/frontend.
          </div>
        ) : (
          <form
            onSubmit={async (e) => {
              e.preventDefault();
              setBusy(true);
              setError("");
              const { error } = await supabase!.auth.signInWithPassword({
                email,
                password,
              });
              if (error)
                setError(
                  "No pudimos iniciar sesión. Revisa tu correo y contraseña.",
                );
              setBusy(false);
            }}
          >
            <label>
              Correo electrónico
              <input
                required
                type="email"
                autoComplete="username"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
              />
            </label>
            <label>
              Contraseña
              <input
                required
                type="password"
                autoComplete="current-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </label>
            <ErrorBox message={error} />
            <button className="btn btn-primary" disabled={busy}>
              {busy ? "Ingresando…" : "Ingresar"}
              <ArrowRight size={18} />
            </button>
          </form>
        )}
        <p className="small muted">El ambiente depende de la empresa que selecciones.</p>
      </section>
    </main>
  );
}
function SetPassword({ onDone }: { onDone: () => void }) {
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  return (
    <main className="login-layout">
      <div className="login-story">
        <Logo />
        <span className="eyebrow">BIENVENIDO A CORAL.</span>
        <h1>
          Un paso
          <br />
          más.
        </h1>
        <p>Crea la contraseña con la que vas a entrar a Coral.</p>
      </div>
      <section className="login-form">
        <div className="status sandbox">AMBIENTE SANDBOX</div>
        <h2>Crea tu contraseña</h2>
        <p className="muted">Mínimo 8 caracteres.</p>
        <form
          onSubmit={async (e) => {
            e.preventDefault();
            setError("");
            if (password !== confirm) {
              setError("Las contraseñas no coinciden.");
              return;
            }
            setBusy(true);
            const { error } = await supabase!.auth.updateUser({ password });
            setBusy(false);
            if (error)
              setError(
                "No pudimos guardar la contraseña. Pide un nuevo enlace de invitación.",
              );
            else onDone();
          }}
        >
          <label>
            Nueva contraseña
            <input
              required
              type="password"
              minLength={8}
              autoComplete="new-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          <label>
            Confirma la contraseña
            <input
              required
              type="password"
              minLength={8}
              autoComplete="new-password"
              value={confirm}
              onChange={(e) => setConfirm(e.target.value)}
            />
          </label>
          <ErrorBox message={error} />
          <button className="btn btn-primary" disabled={busy}>
            {busy ? "Guardando…" : "Guardar y entrar"}
            <ArrowRight size={18} />
          </button>
        </form>
      </section>
    </main>
  );
}
function App() {
  const [session, setSession] = useState<Session | null>(null);
  const [needsPassword, setNeedsPassword] = useState(passwordSetupLink);
  const [authReady, setAuthReady] = useState(!configured);
  const [me, setMe] = useState<Me | null>(null);
  const [companyId, setCompanyId] = useState("");
  const [invoices, setInvoices] = useState<Invoice[]>([]);
  const [selected, setSelected] = useState<Invoice | null>(null);
  const [view, setView] = useState<"list" | "form" | "detail" | "history" | AdminView>("list");
  const [canCreateCompany, setCanCreateCompany] = useState(false);
  const [filter, setFilter] = useState("");
  const [search, setSearch] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const generation = useRef(0);
  const company = me?.companies.find((c) => c.id === companyId);
  useEffect(() => {
    if (!supabase) return;
    supabase.auth.getSession().then(({ data }) => {
      setSession(data.session);
      setAuthReady(true);
    });
    const { data } = supabase.auth.onAuthStateChange((event, next) => {
      if (event === "PASSWORD_RECOVERY") setNeedsPassword(true);
      setSession(next);
      setAuthReady(true);
      if (!next) {
        meRequest.current++;
        setMe(null);
        setCompanyId("");
        setInvoices([]);
        setSelected(null);
        setView("list");
      }
    });
    return () => data.subscription.unsubscribe();
  }, []);
  const meRequest = useRef(0);
  const refreshMe = useCallback(async (preferred?: string) => {
    const request = ++meRequest.current;
    try {
      const value = await api<Me>("/me");
      const setup = value.companies.length
        ? { can_create_company: false }
        : await getSetup().catch(() => ({ can_create_company: false }));
      if (request !== meRequest.current) return;
      setCanCreateCompany(setup.can_create_company);
      setMe(value);
      setCompanyId((current) => {
        const wanted = preferred ?? current;
        return (
          value.companies.find((c) => c.id === wanted)?.id ||
          value.companies.find((c) => c.environment === "sandbox")?.id ||
          value.companies[0]?.id ||
          ""
        );
      });
    } catch (e) {
      if (request === meRequest.current) setError((e as Error).message);
    }
  }, []);
  useEffect(() => {
    if (!session) return;
    void refreshMe();
    return () => {
      meRequest.current++;
    };
  }, [session?.user.id]);
  const reload = useCallback(async () => {
    if (!companyId) return;
    const id = generation.current;
    setBusy(true);
    setError("");
    try {
      const value = await api<{ items: Invoice[] }>(
        `/companies/${encodeURIComponent(companyId)}/invoices`,
      );
      if (id === generation.current) {
        setInvoices(value.items);
        setHasMore(value.items.length === 100);
        setLoaded(true);
      }
    } catch (e) {
      if (id === generation.current) setError((e as Error).message);
    } finally {
      if (id === generation.current) setBusy(false);
    }
  }, [companyId]);
  useEffect(() => {
    generation.current++;
    setInvoices([]);
    setSelected(null);
    setView("list");
    setLoaded(false);
    void reload();
  }, [reload]);
  useEffect(() => {
    if (!selected || !["queued", "submitting"].includes(selected.status))
      return;
    const companyAtStart = companyId;
    const timer = setInterval(async () => {
      try {
        const invoice = await api<Invoice>(
          `/companies/${encodeURIComponent(companyAtStart)}/invoices/${selected.id}`,
        );
        setSelected((current) =>
          current?.id === invoice.id ? invoice : current,
        );
      } catch (error) {
        console.warn("invoice_poll_failed", {
          invoice_id: selected.id,
          reason: error instanceof Error ? error.name : "unknown",
        });
      }
    }, 4000);
    return () => clearInterval(timer);
  }, [selected?.id, selected?.status, companyId]);
  async function loadMore() {
    const current = generation.current;
    setBusy(true);
    setError("");
    try {
      const value = await api<{ items: Invoice[] }>(
        `/companies/${encodeURIComponent(companyId)}/invoices?limit=100&offset=${invoices.length}`,
      );
      if (current === generation.current) {
        setInvoices((previous) => [
          ...previous,
          ...value.items.filter(
            (item) => !previous.some((existing) => existing.id === item.id),
          ),
        ]);
        setHasMore(value.items.length === 100);
      }
    } catch (e) {
      if (current === generation.current) setError((e as Error).message);
    } finally {
      if (current === generation.current) setBusy(false);
    }
  }
  async function openInvoice(id: string) {
    const current = generation.current;
    setBusy(true);
    setError("");
    try {
      const invoice = await api<Invoice>(
        `/companies/${encodeURIComponent(companyId)}/invoices/${id}`,
      );
      if (current === generation.current) {
        setSelected(invoice);
        setView(opensInForm(invoice) && company && canWriteInvoices(company) ? "form" : "detail");
      }
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  if (!authReady)
    return (
      <main className="loading" role="status">
        Cargando Coral…
      </main>
    );
  if (!session) return <Login />;
  if (needsPassword)
    return <SetPassword onDone={() => setNeedsPassword(false)} />;
  const filtered = invoices.filter(
    (i) =>
      (!filter || i.status === filter) &&
      `${i.number || ""} ${i.payload.customer.name} ${i.payload.customer.document_number}`
        .toLowerCase()
        .includes(search.toLowerCase()),
  );
  return (
    <div className="app">
      <a className="skip" href="#main">
        Ir al contenido
      </a>
      <aside className="sidebar">
        <div className="brand">
          <Logo />
        </div>
        <div className="company-label">
          <Building2 size={16} /> ESPACIO DE TRABAJO
        </div>
        <label className="company-select">
          <span className="sr-only">Empresa activa</span>
          <select
            value={companyId}
            disabled={!me || busy || view === "form"}
            onChange={(e) => setCompanyId(e.target.value)}
          >
            {me?.companies.map((c) => (
              <option key={c.id} value={c.id}>
                {c.legal_name} · {environmentName(c.environment)}
              </option>
            ))}
          </select>
          <ChevronDown size={16} />
        </label>
        {company && (
          <div className="company-nit">
            NIT {company.nit}
            {company.dv && `-${company.dv}`}
          </div>
        )}
        <nav>
          <button
            aria-current={isAdminView(view) ? undefined : "page"}
            onClick={() => {
              setView("list");
              setSelected(null);
              void reload();
            }}
            disabled={view === "form"}
          >
            <FileText size={19} /> Facturas de venta
            <ArrowRight size={16} />
          </button>
        </nav>
        {company && canAdminister(company) && (
          <div className="admin-nav" role="navigation" aria-label="Configuración">
            {adminViews.map(([key, label]) => (
              <button
                key={key}
                className="btn btn-ghost"
                aria-current={view === key ? "page" : undefined}
                disabled={view === "form"}
                onClick={() => {
                  setSelected(null);
                  setView(key);
                }}
              >
                {label}
              </button>
            ))}
          </div>
        )}
        <div className="sidebar-bottom">
          <span className={`status ${company?.environment === "production" ? "production" : "sandbox"}`}>
            {company ? environmentName(company.environment).toUpperCase() : "SIN EMPRESA"}
          </span>
          <p>
            {company?.environment === "production"
              ? "Estás en producción. Las emisiones tienen efectos fiscales."
              : "Estás en un ambiente de prueba. Las emisiones no tienen validez fiscal."}
          </p>
          <span className="user-email">{me?.email || session.user.email}</span>
          <button
            className="btn btn-ghost"
            onClick={() => void supabase!.auth.signOut()}
          >
            <LogOut size={16} /> Cerrar sesión
          </button>
        </div>
      </aside>
      <div className="workspace">
        <header className="topbar">
          <span>
            Facturación electrónica{" "}
            <span className="muted">
              / {company?.legal_name || "Tus empresas"}
            </span>
          </span>
          <span className={`sandbox-marker ${company?.environment === "production" ? "production-marker" : ""}`}>
            <ShieldCheck size={16} /> {company ? environmentName(company.environment) : "Selecciona empresa"}
          </span>
        </header>
        <main id="main" className="content">
          <ErrorBox message={error} />
          {!me ? (
            <div className="empty">
              <h1>Conectando tu espacio</h1>
              <p>Consultando tus empresas y permisos…</p>
              {error && (
                <button
                  className="btn btn-secondary"
                  onClick={() => location.reload()}
                >
                  Reintentar
                </button>
              )}
            </div>
          ) : !company && canCreateCompany ? (
            <CompanyScreen
              companyId={null}
              onSaved={(created) => void refreshMe(created.id)}
            />
          ) : !company ? (
            <div className="empty">
              <Building2 size={36} />
              <h1>Aún no tienes empresas</h1>
              <p>
                Solicita a tu administrador una membresía para empezar a
                facturar. Compártele tu identificador de usuario:
              </p>
              <p className="user-id">{me.user_id}</p>
              <button className="btn btn-secondary" onClick={() => void refreshMe()}>
                Ya me dieron acceso
              </button>
            </div>
          ) : view === "company" && canAdminister(company) ? (
            <CompanyScreen
              key={company.id}
              companyId={company.id}
              onSaved={() => void refreshMe()}
            />
          ) : view === "users" && canAdminister(company) ? (
            <UsersScreen
              key={company.id}
              companyId={company.id}
              currentUserId={me.user_id}
              onOwnAccessChanged={() => {
                setView("list");
                void refreshMe();
              }}
            />
          ) : view === "token" && canAdminister(company) ? (
            <TokenScreen
              key={company.id}
              companyId={company.id}
              environment={company.environment}
              onChanged={() => void refreshMe()}
              onReviewInvoices={() => {
                setView("list");
                setSelected(null);
                void reload();
              }}
            />
          ) : view === "form" && canWriteInvoices(company) ? (
            <InvoiceForm
              key={`${companyId}-${selected?.id || "new"}`}
              company={company}
              invoice={selected}
              onCancel={() => {
                setView("list");
                setSelected(null);
                void reload();
              }}
              onSaved={(invoice) => {
                setSelected(invoice);
                setView("detail");
                void reload();
              }}
            />
          ) : view === "detail" && selected ? (
            <InvoiceDetail
              company={company}
              invoice={selected}
              onBack={() => {
                setView("list");
                void reload();
              }}
              onChange={setSelected}
              onEdit={() => setView("form")}
            />
          ) : view === "history" ? (
            <ProviderHistory
              key={companyId}
              company={company}
              onBack={() => setView("list")}
            />
          ) : (
            <>
              <div className="page-heading">
                <div>
                  <div className="eyebrow">VENTAS / COP · {environmentName(company.environment).toUpperCase()}</div>
                  <h1>
                    Facturas de venta<span className="red-dot">.</span>
                  </h1>
                  <p className="muted">
                    De borrador a emitida. Todo bajo control.
                  </p>
                </div>
                {canWriteInvoices(company) && <button
                  className="btn btn-primary"
                  onClick={() => {
                    setSelected(null);
                    setView("form");
                  }}
                >
                  Nueva factura
                  <Plus size={19} />
                </button>}
                <button
                  className="btn btn-secondary"
                  title={company.can_view_provider_history === true ? undefined : "El servidor no habilita la consulta de históricos para esta empresa."}
                  onClick={() => setView("history")}
                >
                  Histórico del proveedor
                  <ArrowRight size={17} />
                </button>
              </div>
              <div className="stats">
                <div>
                  <span>Facturas cargadas</span>
                  <strong>{invoices.length.toString().padStart(2, "0")}</strong>
                </div>
                <div>
                  <span>Borradores</span>
                  <strong>
                    {invoices
                      .filter((i) => i.status === "draft")
                      .length.toString()
                      .padStart(2, "0")}
                  </strong>
                </div>
                <div>
                  <span>{company.environment === "production" ? "Aceptadas" : "Aceptadas en sandbox"}</span>
                  <strong>
                    {invoices
                      .filter((i) => i.status === "authorized")
                      .length.toString()
                      .padStart(2, "0")}
                  </strong>
                </div>
              </div>
              <div className="list-toolbar">
                <label className="search">
                  <span className="sr-only">
                    Buscar por cliente, documento o número
                  </span>
                  <input
                    placeholder="Buscar por cliente, documento o número"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                  />
                </label>
                <label>
                  <span className="sr-only">Filtrar por estado</span>
                  <select
                    value={filter}
                    onChange={(e) => setFilter(e.target.value)}
                  >
                    <option value="">Todos los estados</option>
                    {Object.entries(labels).map(([value]) => (
                      <option key={value} value={value}>
                        {statusName(value as Status, company.environment)}
                      </option>
                    ))}
                  </select>
                </label>
                <button
                  className="btn btn-secondary"
                  disabled={busy}
                  onClick={() => void reload()}
                >
                  <RefreshCw size={16} /> {busy ? "Cargando…" : "Actualizar"}
                </button>
              </div>
              {busy && !loaded ? (
                <div role="status" className="empty">
                  Cargando facturas…
                </div>
              ) : !filtered.length ? (
                <div className="empty">
                  <FileText size={36} />
                  <h2>
                    {invoices.length
                      ? "No hay coincidencias"
                      : "Tu próxima venta empieza aquí"}
                  </h2>
                  <p className="muted">
                    {invoices.length
                      ? "Prueba con otro cliente o estado."
                      : company.environment === "production"
                        ? "No hay facturas de producción en esta empresa."
                        : "Crea tu primera factura de prueba para esta empresa."}
                  </p>
                  {!invoices.length && canWriteInvoices(company) && (
                    <button
                      className="btn btn-secondary"
                      onClick={() => {
                        setSelected(null);
                        setView("form");
                      }}
                    >
                      Crear factura
                      <ArrowRight size={16} />
                    </button>
                  )}
                </div>
              ) : (
                <div className="table-wrap">
                  <table className="invoice-table">
                    <thead>
                      <tr>
                        <th>Factura / fecha</th>
                        <th>Cliente</th>
                        <th>Estado</th>
                        <th className="numeric">Total COP</th>
                        <th>
                          <span className="sr-only">Acción</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {filtered.map((i) => (
                        <tr key={i.id}>
                          <td>
                            <strong>
                              {i.number || `Borrador ${i.id.slice(0, 8)}`}
                            </strong>
                            <small>{i.payload.issue_date}</small>
                          </td>
                          <td>
                            {i.payload.customer.name}
                            <small>{i.payload.customer.document_number}</small>
                          </td>
                          <td>
                            <Badge status={i.status} environment={company.environment} />
                          </td>
                          <td className="numeric">{money(i.totals.total)}</td>
                          <td>
                            <button
                              className="btn btn-ghost"
                              onClick={() => void openInvoice(i.id)}
                              aria-label={`Abrir factura ${i.number || i.id}`}
                            >
                              Ver
                              <ArrowRight size={16} />
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
              {hasMore && (
                <div className="notice">
                  <p>
                    Mostrando {invoices.length} facturas. Los filtros se aplican
                    a las facturas cargadas.
                  </p>
                  <button
                    className="btn btn-secondary"
                    disabled={busy}
                    onClick={() => void loadMore()}
                  >
                    {busy ? "Cargando…" : "Cargar más facturas"}
                    <Plus size={16} />
                  </button>
                </div>
              )}
              <p className="footnote">
                <ShieldCheck size={15} /> {company.environment === "production"
                  ? "Producción · revisa cada factura antes de emitirla."
                  : "Ambiente de prueba. Los resultados del sandbox no son una aceptación real de la DIAN."}
              </p>
            </>
          )}
        </main>
      </div>
    </div>
  );
}

function InvoiceForm({
  company,
  invoice,
  onCancel,
  onSaved,
}: {
  company: Company;
  invoice: Invoice | null;
  onCancel: () => void;
  onSaved: (i: Invoice) => void;
}) {
  const [draft, setDraft] = useState<Draft>(
    () => invoice?.payload || blankDraft(),
  );
  const [totals, setTotals] = useState<Totals | null>(invoice?.totals || null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [fields, setFields] = useState<Record<string, string>>({});
  const [dirty, setDirty] = useState(false);
  const [calculating, setCalculating] = useState(false);
  const [calcError, setCalcError] = useState("");
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    const handler = (event: BeforeUnloadEvent) => {
      if (dirty) event.preventDefault();
    };
    window.addEventListener("beforeunload", handler);
    return () => window.removeEventListener("beforeunload", handler);
  }, [dirty]);
  useEffect(() => {
    let cancelled = false;
    setTotals(null);
    setCalcError("");
    const timer = setTimeout(async () => {
      setCalculating(true);
      try {
        const next = await api<Totals>(
          `/companies/${company.id}/invoices/calculate`,
          { method: "POST", body: JSON.stringify(draft) },
        );
        if (!cancelled) setTotals(next);
      } catch {
        if (!cancelled)
          setCalcError(
            "Completa los datos para calcular los totales en el servidor.",
          );
      } finally {
        if (!cancelled) setCalculating(false);
      }
    }, 650);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [draft, company.id]);
  function change<K extends keyof Draft>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }));
    setDirty(true);
  }
  function customer(key: keyof Draft["customer"], value: string) {
    change("customer", { ...draft.customer, [key]: value });
  }
  function item(index: number, key: keyof Item, value: string) {
    change(
      "items",
      draft.items.map((i, n) => (n === index ? { ...i, [key]: value } : i)),
    );
  }
  function fieldError(path: string) {
    return fields[path] ? (
      <small className="field-error" role="alert">
        {fields[path]}
      </small>
    ) : null;
  }
  async function save(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    setFields({});
    try {
      const saved = await api<Invoice>(
        `/companies/${company.id}/invoices${invoice ? `/${invoice.id}` : ""}`,
        { method: invoice ? "PATCH" : "POST", body: JSON.stringify(draft) },
      );
      setDirty(false);
      onSaved(saved);
    } catch (e) {
      setError((e as Error).message);
      if (e instanceof ApiError) {
        setFields(e.fields);
        const key = Object.keys(e.fields)[0];
        requestAnimationFrame(() =>
          form.current
            ?.querySelector<HTMLElement>(`[name="${CSS.escape(key)}"]`)
            ?.focus(),
        );
      }
    } finally {
      setBusy(false);
    }
  }
  return (
    <form ref={form} onSubmit={save}>
      <div className="form-top">
        <button
          type="button"
          className="btn btn-ghost"
          onClick={() => {
            if (
              !dirty ||
              window.confirm(
                "Tienes cambios sin guardar. ¿Salir de la factura?",
              )
            )
              onCancel();
          }}
        >
          <ArrowLeft size={16} /> Facturas
        </button>
        <span className="muted small">
          / {!invoice ? "Nueva factura" : invoice.status === "draft" ? "Editar borrador" : "Corregir factura"}
        </span>
        <span className="status">
          {invoice ? labels[invoice.status] : labels.draft} {dirty ? "· sin guardar" : ""}
        </span>
        <button className="btn btn-primary" disabled={busy}>
          {busy ? "Guardando…" : "Guardar y revisar"}
          <ArrowRight size={16} />
        </button>
      </div>
      <ErrorBox message={error} />
      <section className="form-section">
        <div className="section-heading">
          <div>
            <div className="eyebrow">01 / INFORMACIÓN GENERAL</div>
            <h1>
              Factura de venta<span className="red-dot">.</span>
            </h1>
          </div>
          <span className="small muted">
            COP · Consecutivo asignado al emitir
          </span>
        </div>
        <div className="fields-grid">
          <label className="wide">
            Nombre o razón social del cliente
            <input
              name="customer.name"
              required
              maxLength={200}
              value={draft.customer.name}
              onChange={(e) => customer("name", e.target.value)}
            />
            {fieldError("customer.name")}
          </label>
          <label>
            Fecha de emisión
            <input
              name="issue_date"
              type="date"
              required
              value={draft.issue_date}
              onChange={(e) => change("issue_date", e.target.value)}
            />
            {fieldError("issue_date")}
          </label>
          <label>
            Tipo de documento
            <select
              name="customer.document_type"
              value={draft.customer.document_type}
              onChange={(e) => customer("document_type", e.target.value)}
            >
              <option value="NIT">NIT</option>
              <option value="CC">Cédula de ciudadanía</option>
              <option value="CE">Cédula de extranjería</option>
              <option value="TI">Tarjeta de identidad</option>
              <option value="PASSPORT">Pasaporte</option>
            </select>
          </label>
          <label>
            Tipo de persona
            <select
              name="customer.type_organization"
              value={draft.customer.type_organization || "company"}
              onChange={(e) => customer("type_organization", e.target.value)}
            >
              <option value="company">Persona jurídica</option>
              <option value="person">Persona natural</option>
            </select>
          </label>
          <label>
            Número de documento
            <input
              name="customer.document_number"
              required
              inputMode="numeric"
              value={draft.customer.document_number}
              onChange={(e) => customer("document_number", e.target.value)}
            />
            {fieldError("customer.document_number")}
          </label>
          {draft.customer.document_type === "NIT" && (
            <label>
              Dígito de verificación
              <input
                name="customer.dv"
                inputMode="numeric"
                pattern="[0-9]"
                maxLength={1}
                value={draft.customer.dv || ""}
                onChange={(e) => customer("dv", e.target.value)}
              />
              {fieldError("customer.dv")}
            </label>
          )}
          <label>
            Correo del cliente
            <input
              name="customer.email"
              required
              type="email"
              value={draft.customer.email}
              onChange={(e) => customer("email", e.target.value)}
            />
            {fieldError("customer.email")}
          </label>
          <label className="wide">
            Dirección
            <input
              name="customer.address"
              required
              value={draft.customer.address}
              onChange={(e) => customer("address", e.target.value)}
            />
            {fieldError("customer.address")}
          </label>
          <label>
            Municipio · código Matias
            <input
              name="customer.city"
              required
              inputMode="numeric"
              pattern="[0-9]+"
              value={draft.customer.city}
              onChange={(e) => customer("city", e.target.value)}
            />
            <small className="muted">
              Identificador del catálogo del proveedor.
            </small>
            {fieldError("customer.city")}
          </label>
          <label>
            Teléfono
            <input
              name="customer.phone"
              required
              type="tel"
              value={draft.customer.phone}
              onChange={(e) => customer("phone", e.target.value)}
            />
            {fieldError("customer.phone")}
          </label>
          <label>
            Forma de pago
            <select
              name="payment_form"
              value={draft.payment_form}
              onChange={(e) => {
                change("payment_form", e.target.value as Draft["payment_form"]);
                if (e.target.value === "cash") change("due_date", null);
              }}
            >
              <option value="cash">Contado</option>
              <option value="credit">Crédito</option>
            </select>
          </label>
          <label>
            Medio de pago
            <select
              name="payment_method"
              value={draft.payment_method}
              onChange={(e) =>
                change(
                  "payment_method",
                  e.target.value as Draft["payment_method"],
                )
              }
            >
              <option value="bank_transfer">Transferencia bancaria</option>
              <option value="cash">Efectivo</option>
              <option value="card">Tarjeta</option>
              <option value="other">Otro</option>
            </select>
          </label>
          {draft.payment_form === "credit" && (
            <label>
              Fecha de vencimiento
              <input
                name="due_date"
                required
                type="date"
                min={draft.issue_date}
                value={draft.due_date || ""}
                onChange={(e) => change("due_date", e.target.value)}
              />
              {fieldError("due_date")}
            </label>
          )}
        </div>
      </section>
      <section className="form-section">
        <div className="section-heading">
          <div>
            <div className="eyebrow">02 / PRODUCTOS Y SERVICIOS</div>
            <h2>Ítems de la factura</h2>
          </div>
          <span className="small muted">Precios sin IVA · COP</span>
        </div>
        <div className="items">
          {draft.items.map((line, index) => (
            <div className="item-row" key={index}>
              <label className="description">
                Descripción
                <input
                  name={`items.${index}.description`}
                  required
                  value={line.description}
                  onChange={(e) => item(index, "description", e.target.value)}
                />
                {fieldError(`items.${index}.description`)}
              </label>
              <label>
                Cantidad
                <input
                  name={`items.${index}.quantity`}
                  required
                  type="number"
                  min="0.000001"
                  step="any"
                  value={line.quantity}
                  onChange={(e) => item(index, "quantity", e.target.value)}
                />
                {fieldError(`items.${index}.quantity`)}
              </label>
              <label>
                Precio unitario
                <input
                  name={`items.${index}.unit_price`}
                  required
                  type="number"
                  min="0"
                  step="0.01"
                  value={line.unit_price}
                  onChange={(e) => item(index, "unit_price", e.target.value)}
                />
                {fieldError(`items.${index}.unit_price`)}
              </label>
              <label>
                Dcto. %
                <input
                  name={`items.${index}.discount_percent`}
                  required
                  type="number"
                  min="0"
                  max="100"
                  step="0.01"
                  value={line.discount_percent}
                  onChange={(e) =>
                    item(index, "discount_percent", e.target.value)
                  }
                />
                {fieldError(`items.${index}.discount_percent`)}
              </label>
              <label>
                IVA %
                <select
                  name={`items.${index}.tax_percent`}
                  value={line.tax_percent}
                  onChange={(e) => item(index, "tax_percent", e.target.value)}
                >
                  <option value="19">19%</option>
                  <option value="5">5%</option>
                  <option value="0">0%</option>
                </select>
                {fieldError(`items.${index}.tax_percent`)}
              </label>
              <button
                type="button"
                className="btn btn-icon btn-secondary"
                disabled={draft.items.length === 1}
                aria-label={`Quitar ítem ${index + 1}`}
                onClick={() =>
                  change(
                    "items",
                    draft.items.filter((_, n) => n !== index),
                  )
                }
              >
                <Trash2 size={18} />
              </button>
            </div>
          ))}
        </div>
        <button
          type="button"
          className="btn btn-ghost"
          onClick={() =>
            change("items", [
              ...draft.items,
              {
                description: "",
                quantity: "1",
                unit_price: "0",
                discount_percent: "0",
                tax_percent: "19",
              },
            ])
          }
        >
          <Plus size={18} /> Agregar ítem
        </button>
      </section>
      <section className="form-summary">
        <label>
          Notas y observaciones
          <textarea
            name="notes"
            maxLength={2000}
            rows={5}
            placeholder="Referencia de la orden, condiciones de entrega…"
            value={draft.notes}
            onChange={(e) => change("notes", e.target.value)}
          />
          {fieldError("notes")}
        </label>
        <div>
          <TotalsView totals={totals} />
          <p className="small muted" aria-live="polite">
            {calculating
              ? "Calculando en el servidor…"
              : calcError ||
                (totals
                  ? "Totales calculados por Coral. Revisa antes de emitir."
                  : "Calculando los totales de la factura…")}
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
    </form>
  );
}
function TotalsView({ totals }: { totals: Totals | null }) {
  return (
    <dl className="totals">
      <div>
        <dt>Subtotal</dt>
        <dd>{money(totals?.subtotal)}</dd>
      </div>
      <div>
        <dt>Descuentos</dt>
        <dd>{money(totals?.discount)}</dd>
      </div>
      <div>
        <dt>IVA</dt>
        <dd>{money(totals?.tax)}</dd>
      </div>
      <div className="grand-total">
        <dt>Total COP</dt>
        <dd>{money(totals?.total)}</dd>
      </div>
    </dl>
  );
}

function ProviderHistory({
  company,
  onBack,
}: {
  company: Company;
  onBack: () => void;
}) {
  const [items, setItems] = useState<ProviderHistoryRecord[]>([]);
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState("");
  const [filters, setFilters] = useState({
    start_date: "",
    end_date: "",
    number: "",
    prefix: "",
    resolution: "",
  });
  const limit = 50;

  async function load(targetPage = 1, searchFilters = filters) {
    if (company.can_view_provider_history !== true) return;
    setBusy(true);
    setError("");
    const query = new URLSearchParams({ page: String(targetPage), limit: String(limit) });
    for (const [key, value] of Object.entries(searchFilters))
      if (value.trim()) query.set(key, value.trim());
    try {
      const result = await api<ProviderHistoryPage>(
        `/companies/${encodeURIComponent(company.id)}/invoices/provider-history?${query}`,
      );
      setItems(result.items);
      setPage(result.page);
      setTotal(result.total);
      setLoaded(true);
    } catch (e) {
      setError((e as Error).message);
      setItems([]);
      setLoaded(true);
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    void load(1);
  }, [company.id, company.can_view_provider_history]);

  if (company.can_view_provider_history !== true) {
    return (
      <section>
        <button className="btn btn-ghost" onClick={onBack}>
          <ArrowLeft size={16} /> Facturas de Coral
        </button>
        <div className="empty">
          <h1>Histórico externo no disponible</h1>
          <p>El servidor no habilita la consulta del histórico del proveedor para esta empresa.</p>
        </div>
      </section>
    );
  }

  return (
    <section className="provider-history">
      <div className="form-top">
        <button className="btn btn-ghost" onClick={onBack}>
          <ArrowLeft size={16} /> Facturas de Coral
        </button>
        <span className={`status ${company.environment === "production" ? "production" : "sandbox"}`}>
          {environmentName(company.environment).toUpperCase()}
        </span>
      </div>
      <div className="page-heading">
        <div>
          <div className="eyebrow">CONSULTA EXTERNA / SOLO LECTURA</div>
          <h1>Histórico del proveedor<span className="red-dot">.</span></h1>
          <p className="muted">{company.legal_name} · Esta consulta no importa registros ni permite emitir o editar.</p>
        </div>
      </div>
      <ErrorBox message={error} />
      <form
        className="list-toolbar history-filters"
        onSubmit={(event) => {
          event.preventDefault();
          void load(1);
        }}
      >
        <label>Desde<input type="date" value={filters.start_date} onChange={(e) => setFilters((f) => ({ ...f, start_date: e.target.value }))} /></label>
        <label>Hasta<input type="date" value={filters.end_date} onChange={(e) => setFilters((f) => ({ ...f, end_date: e.target.value }))} /></label>
        <label>Número<input value={filters.number} onChange={(e) => setFilters((f) => ({ ...f, number: e.target.value }))} /></label>
        <label>Prefijo<input value={filters.prefix} onChange={(e) => setFilters((f) => ({ ...f, prefix: e.target.value }))} /></label>
        <label>Resolución<input value={filters.resolution} onChange={(e) => setFilters((f) => ({ ...f, resolution: e.target.value }))} /></label>
        <button className="btn btn-secondary" disabled={busy}>
          <RefreshCw size={16} /> {busy ? "Consultando…" : "Consultar"}
        </button>
      </form>
      {busy && !loaded ? (
        <div className="empty" role="status">Consultando el histórico del proveedor…</div>
      ) : !items.length ? (
        <div className="empty">
          <h2>{error ? "No se pudo consultar el histórico" : "No se encontraron facturas"}</h2>
          {!error && <p className="muted">El proveedor no devolvió registros para estos filtros.</p>}
        </div>
      ) : (
        <>
          <div className="table-wrap">
            <table className="invoice-table">
              <thead><tr><th>Factura / fecha</th><th>Cliente</th><th>Documento</th><th>Estado proveedor</th><th className="numeric">Total COP</th></tr></thead>
              <tbody>
                {items.map((item, index) => (
                  <tr key={item.provider_reference || item.number || `${page}-${index}`}>
                    <td><strong>{item.number || "Sin número informado"}</strong><small>{item.issue_date || "Fecha no informada"}</small></td>
                    <td>{item.customer_name || "Cliente no informado"}</td>
                    <td>{item.customer_document || "—"}</td>
                    <td>{item.status || "Estado no informado"}</td>
                    <td className="numeric">{item.total ? money(item.total) : "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <div className="notice history-pagination">
            <span>{total} registros · página {page}</span>
            <div>
              <button className="btn btn-secondary" disabled={busy || page <= 1} onClick={() => void load(page - 1)}>Anterior</button>
              <button className="btn btn-secondary" disabled={busy || page * limit >= total} onClick={() => void load(page + 1)}>Siguiente</button>
            </div>
          </div>
        </>
      )}
    </section>
  );
}

function InvoiceDetail({
  company,
  invoice,
  onBack,
  onChange,
  onEdit,
}: {
  company: Company;
  invoice: Invoice;
  onBack: () => void;
  onChange: (i: Invoice) => void;
  onEdit: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [confirm, setConfirm] = useState(false);
  const actionInFlight = useRef(false);
  const [key, setKey] = useState(() => crypto.randomUUID());
  const path = `/companies/${company.id}/invoices/${invoice.id}`;
  async function showCurrentState() {
    try {
      onChange(await api<Invoice>(path));
    } catch {
      console.warn("invoice_refresh_failed", { invoice_id: invoice.id });
    }
  }
  async function action(kind: "issue" | "reconcile" | "refresh" | "release", reason?: string) {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(true);
    setError("");
    try {
      onChange(
        await api<Invoice>(
          kind === "refresh" ? path : `${path}/${kind}`,
          kind === "refresh"
            ? {}
            : {
                method: "POST",
                headers: kind === "issue" ? { "Idempotency-Key": key } : {},
                body: JSON.stringify(kind === "release" ? { reason } : {}),
              },
        ),
      );
      if (kind === "issue") setKey(crypto.randomUUID());
      setConfirm(false);
    } catch (e) {
      setError(
        e instanceof ApiError && e.fields["reason"] ? e.fields["reason"] : (e as Error).message,
      );
      if (kind !== "refresh") await showCurrentState();
    } finally {
      actionInFlight.current = false;
      setBusy(false);
    }
  }
  const descriptions: Partial<Record<Status, string>> = {
    queued:
      "La factura está guardada en la cola de emisión. Su resultado se actualizará automáticamente.",
    submitting:
      company.environment === "production"
        ? "Enviando al proveedor de producción. Espera el resultado antes de iniciar otra operación."
        : "Enviando al proveedor sandbox. Espera el resultado antes de iniciar otra operación.",
    authorized:
      company.environment === "production"
        ? "El proveedor reportó la aceptación de esta factura en producción."
        : "El proveedor aceptó esta factura de prueba. Este resultado no representa aceptación real de la DIAN.",
    rejected:
      "La factura fue rechazada. Corrígela y reenvíala desde aquí: no crees una nueva, así se conserva su numeración.",
    validation_error:
      "Matías no aceptó los datos. No es un rechazo de la DIAN: corrige la factura y vuelve a enviarla.",
    unknown:
      "No se pudo confirmar el resultado del envío. Consulta al proveedor; no se puede reenviar hasta confirmarlo.",
  };
  return (
    <>
      <div className="form-top">
        <button className="btn btn-ghost" onClick={onBack}>
          <ArrowLeft size={16} /> Facturas
        </button>
        <span className="muted small">/ Detalle</span>
        <Badge status={invoice.status} environment={company.environment} />
        <button
          className="btn btn-secondary"
          disabled={busy}
          onClick={() => void action("refresh")}
        >
          <RefreshCw size={16} /> Actualizar
        </button>
      </div>
      <div className="page-heading">
        <div>
          <div className="eyebrow">FACTURA DE VENTA / {environmentName(company.environment).toUpperCase()}</div>
          <h1>
            {invoice.number || "Revisa tu factura"}
            <span className="red-dot">.</span>
          </h1>
          <p className="muted">
            {invoice.payload.customer.name} · {invoice.payload.issue_date}
          </p>
        </div>
        {canEdit(invoice) && canWriteInvoices(company) && (
          <button className="btn btn-secondary" onClick={onEdit}>
            {invoice.status === "draft" ? "Editar borrador" : "Corregir factura"}
          </button>
        )}
      </div>
      {canSend(invoice) && !canWriteInvoices(company) && (
        <div className="notice" role="status">
          Esta empresa está en modo de solo consulta. Tu rol no permite editar borradores ni emitir facturas.
        </div>
      )}
      <ErrorBox message={error} />
      {descriptions[invoice.status] && (
        <div className="notice" role="status">
          {descriptions[invoice.status]}
        </div>
      )}
      {invoice.provider_message && (
        <div className="notice">
          <strong>Respuesta del proveedor</strong>
          <p>{invoice.provider_message}</p>
        </div>
      )}
      {Boolean(invoice.validation_errors?.length) && (
        <div className="notice">
          <strong>Datos por corregir</strong>
          <ul>
            {invoice.validation_errors?.map((message) => <li key={message}>{message}</li>)}
          </ul>
        </div>
      )}
      {invoice.content_locked && invoice.status !== "authorized" && (
        <div className="notice" role="status">
          Esta factura fue liberada sin confirmación de Matías: su contenido no se puede editar.
          Concíliala o reenvíala sin cambios.
        </div>
      )}
      <div className="detail-meta">
        <div>
          <div className="eyebrow">EMISOR</div>
          <h3>{company.legal_name}</h3>
          <p>
            NIT {company.nit}-{company.dv}
          </p>
        </div>
        <div>
          <div className="eyebrow">CLIENTE</div>
          <h3>{invoice.payload.customer.name}</h3>
          <p>
            {invoice.payload.customer.document_type}{" "}
            {invoice.payload.customer.document_number}
            <br />
            {invoice.payload.customer.email}
            <br />
            {invoice.payload.customer.address}
          </p>
        </div>
        <div>
          <div className="eyebrow">PAGO</div>
          <h3>
            {invoice.payload.payment_form === "cash" ? "Contado" : "Crédito"}
          </h3>
          <p>
            {invoice.payload.payment_method === "bank_transfer"
              ? "Transferencia bancaria"
              : invoice.payload.payment_method === "cash"
                ? "Efectivo"
                : invoice.payload.payment_method === "card"
                  ? "Tarjeta"
                  : "Otro"}
            {invoice.payload.due_date && (
              <>
                <br />
                Vence {invoice.payload.due_date}
              </>
            )}
          </p>
        </div>
      </div>
      <div className="table-wrap">
        <table className="invoice-table">
          <thead>
            <tr>
              <th>Descripción</th>
              <th className="numeric">Cantidad</th>
              <th className="numeric">Precio unitario</th>
              <th className="numeric">Dcto.</th>
              <th className="numeric">IVA</th>
            </tr>
          </thead>
          <tbody>
            {invoice.payload.items.map((i, n) => (
              <tr key={n}>
                <td>{i.description}</td>
                <td className="numeric">{i.quantity}</td>
                <td className="numeric">{money(i.unit_price)}</td>
                <td className="numeric">{i.discount_percent}%</td>
                <td className="numeric">{i.tax_percent}%</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="form-summary">
        <div>
          <div className="eyebrow">OBSERVACIONES</div>
          <p className="preserve">
            {invoice.payload.notes || "Sin observaciones."}
          </p>
          <p className="small muted">ID: {invoice.id}</p>
          {(["pdf", "xml"] as const)
            .filter(() => invoice.status === "authorized")
            .map((format) => (
              <button
                key={format}
                className="btn btn-secondary"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  try {
                    await downloadDocument(company.id, invoice.id, format);
                  } catch (e) {
                    setError((e as Error).message);
                  } finally {
                    setBusy(false);
                  }
                }}
              >
                {invoice.documents?.[format] ? "Descargar" : "Solicitar"}{" "}
                {format.toUpperCase()}
              </button>
            ))}
        </div>
        <div>
          <TotalsView totals={invoice.totals} />
          {canSend(invoice) && canWriteInvoices(company) && (
            <>
              {confirm ? (
                <div className={`notice ${company.environment === "production" ? "production-notice" : ""}`}>
                  <strong>{company.environment === "production" ? "Confirma la emisión en producción" : isResend(invoice) ? "¿Reenviar esta factura de prueba?" : "¿Emitir esta factura de prueba?"}</strong>
                  <p>
                    Empresa: {company.legal_name}. Cliente: {invoice.payload.customer.name}. Total: {money(invoice.totals.total)}.
                  </p>
                  <p>
                    {company.environment === "production"
                      ? "Esta acción enviará la factura real al proveedor y tendrá efectos fiscales. El contenido dejará de ser editable."
                      : "La información dejará de ser editable. El proveedor asignará el consecutivo."}
                  </p>
                  <button
                    className="btn btn-primary btn-block"
                    disabled={busy || company.can_issue !== true}
                    onClick={() => void action("issue")}
                  >
                    {busy
                      ? "Solicitando emisión…"
                      : company.environment === "production" ? "Confirmar emisión en producción" : "Confirmar emisión sandbox"}
                    <Check size={17} />
                  </button>
                  <button
                    className="btn btn-ghost"
                    disabled={busy}
                    onClick={() => setConfirm(false)}
                  >
                    Volver a revisar
                  </button>
                </div>
              ) : (
                <>
                {company.can_issue === true ? <button
                  className="btn btn-primary btn-block"
                  onClick={() => setConfirm(true)}
                >
                  {company.environment === "production"
                    ? isResend(invoice) ? "Revisar reenvío en producción" : "Revisar emisión en producción"
                    : isResend(invoice) ? "Reenviar factura de prueba" : "Emitir factura de prueba"}
                  <ArrowRight size={17} />
                </button> : <div className="notice" role="status">
                  <strong>Emisión no disponible</strong>
                  <p>{issueBlockMessage(company.issue_block_reason)}</p>
                </div>}
                </>
              )}
            </>
          )}
          {canReconcile(invoice) && canWriteInvoices(company) && (
            <button
              className="btn btn-primary btn-block"
              disabled={busy}
              onClick={() => void action("reconcile")}
            >
              {busy ? "Consultando…" : "Consultar resultado del proveedor"}
              <RefreshCw size={17} />
            </button>
          )}
          {isAwaitingResult(invoice) && canAdminister(company) && (
            <ReleaseInvoice busy={busy} onRelease={(reason) => void action("release", reason)} />
          )}
        </div>
      </div>
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
