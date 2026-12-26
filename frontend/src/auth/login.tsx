import { useState } from "react";
import type { FormEvent } from "react";
import { ArrowRight } from "lucide-react";
import { authClient, clearAccessTokenCache, configured } from "../api";
import { ErrorBox } from "../ui";
import { AuthStory } from "./auth-story";

export function Login({ notice = "" }: { notice?: string }) {
  return (
    <main className="login-layout">
      <AuthStory
        eyebrow="TU EMPRESA, EN ORDEN."
        title={<>Menos vueltas.<br />Más facturas.</>}
        lead="Un solo lugar para facturar por cada una de tus empresas."
      >
        <div className="story-bottom">
          CORAL / FACTURACIÓN ELECTRÓNICA <ArrowRight size={24} />
        </div>
      </AuthStory>
      <section className="login-form">
        <div className="status sandbox">FACTURACIÓN ELECTRÓNICA</div>
        <h2>Entra a Coral</h2>
        <p className="muted">Usa el acceso habilitado para tu empresa.</p>
        {notice ? (
          <div className="notice" role="status">
            {notice}
          </div>
        ) : null}
        {configured ? <LoginForm /> : <MissingConfiguration />}
        <p className="small muted">El ambiente depende de la empresa que selecciones.</p>
      </section>
    </main>
  );
}

function MissingConfiguration() {
  return (
    <div className="notice">
      Configura <code>VITE_NEON_AUTH_URL</code> para iniciar sesión.
      Consulta el README de coral/frontend.
    </div>
  );
}

function LoginForm() {
  const [mode, setMode] = useState<"sign-in" | "reset">("sign-in");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function signIn(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    clearAccessTokenCache();
    try {
      const { error: signInError } = await authClient!.signIn.email({
        email,
        password,
      });
      if (signInError) {
        setError("No pudimos iniciar sesión. Revisa tu correo y contraseña.");
      }
    } catch {
      setError("No pudimos iniciar sesión. Revisa tu correo y contraseña.");
    } finally {
      setBusy(false);
    }
  }

  if (mode === "reset") {
    return (
      <RequestPasswordResetForm
        email={email}
        onEmailChange={setEmail}
        onBack={() => {
          setError("");
          setMode("sign-in");
        }}
      />
    );
  }

  return (
    <form onSubmit={signIn}>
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
      <button
        type="button"
        className="btn btn-ghost"
        onClick={() => {
          setError("");
          setMode("reset");
        }}
      >
        ¿Olvidaste tu contraseña?
      </button>
    </form>
  );
}

const RESET_REQUEST_MESSAGE =
  "Si existe una cuenta con ese correo, enviaremos un enlace para definir o restablecer tu contraseña.";

function RequestPasswordResetForm({
  email,
  onEmailChange,
  onBack,
}: {
  email: string;
  onEmailChange: (value: string) => void;
  onBack: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [sent, setSent] = useState(false);

  async function requestReset(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setSent(false);
    try {
      await authClient!.requestPasswordReset({
        email,
        redirectTo: window.location.origin + window.location.pathname,
      });
    } catch {
    } finally {
      setSent(true);
      setBusy(false);
    }
  }

  return (
    <form onSubmit={requestReset}>
      <label>
        Correo electrónico
        <input
          required
          type="email"
          autoComplete="username"
          value={email}
          onChange={(e) => onEmailChange(e.target.value)}
        />
      </label>
      {sent ? (
        <div className="notice" role="status">
          {RESET_REQUEST_MESSAGE}
        </div>
      ) : null}
      <button className="btn btn-primary" disabled={busy}>
        {busy ? "Enviando…" : "Enviar enlace"}
        <ArrowRight size={18} />
      </button>
      <button type="button" className="btn btn-ghost" onClick={onBack}>
        Volver a iniciar sesión
      </button>
    </form>
  );
}
