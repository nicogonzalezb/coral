import { useState } from "react";
import type { FormEvent } from "react";
import { ArrowRight } from "lucide-react";
import { configured, supabase } from "../api";
import { ErrorBox } from "../ui";
import { AuthStory } from "./auth-story";

export function Login() {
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
        {configured ? <LoginForm /> : <MissingConfiguration />}
        <p className="small muted">El ambiente depende de la empresa que selecciones.</p>
      </section>
    </main>
  );
}

function MissingConfiguration() {
  return (
    <div className="notice">
      Configura la URL y la clave pública de Supabase para iniciar sesión.
      Consulta el README de coral/frontend.
    </div>
  );
}

function LoginForm() {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function signIn(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    const { error } = await supabase!.auth.signInWithPassword({ email, password });
    if (error) setError("No pudimos iniciar sesión. Revisa tu correo y contraseña.");
    setBusy(false);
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
    </form>
  );
}
