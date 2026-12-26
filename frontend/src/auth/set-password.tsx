import { useState } from "react";
import type { FormEvent } from "react";
import { ArrowRight } from "lucide-react";
import { authClient } from "../api";
import { ErrorBox } from "../ui";
import { AuthStory } from "./auth-story";

const INVALID_RESET_LINK_MESSAGE =
  "El enlace de recuperación no es válido o venció. Solicita uno nuevo desde el inicio de sesión.";

export function SetPassword({
  token,
  initialError = "",
  onDone,
  onBack,
}: {
  token: string;
  initialError?: string;
  onDone: () => void;
  onBack: () => void;
}) {
  const hasInvalidLink = Boolean(initialError) || !token;

  return (
    <main className="login-layout">
      <AuthStory
        eyebrow="BIENVENIDO A CORAL."
        title={<>Un paso<br />más.</>}
        lead="Crea la contraseña con la que vas a entrar a Coral."
      />
      <section className="login-form">
        <div className="status sandbox">AMBIENTE SANDBOX</div>
        <h2>Crea tu contraseña</h2>
        {hasInvalidLink ? (
          <>
            <ErrorBox message={INVALID_RESET_LINK_MESSAGE} />
            <button type="button" className="btn btn-ghost" onClick={onBack}>
              Volver a iniciar sesión
            </button>
          </>
        ) : (
          <>
            <p className="muted">Mínimo 8 caracteres.</p>
            <SetPasswordForm token={token} onDone={onDone} onBack={onBack} />
          </>
        )}
      </section>
    </main>
  );
}

function SetPasswordForm({
  token,
  onDone,
  onBack,
}: {
  token: string;
  onDone: () => void;
  onBack: () => void;
}) {
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function savePassword(event: FormEvent) {
    event.preventDefault();
    setError("");
    if (password !== confirm) {
      setError("Las contraseñas no coinciden.");
      return;
    }
    setBusy(true);
    try {
      const { error: resetError } = await authClient!.resetPassword({
        newPassword: password,
        token,
      });
      if (resetError) {
        setError(
          "No pudimos guardar la contraseña. Pide un nuevo enlace de recuperación.",
        );
      } else {
        onDone();
      }
    } catch {
      setError(
        "No pudimos guardar la contraseña. Pide un nuevo enlace de recuperación.",
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={savePassword}>
      <NewPasswordInput label="Nueva contraseña" value={password} onChange={setPassword} />
      <NewPasswordInput label="Confirma la contraseña" value={confirm} onChange={setConfirm} />
      <ErrorBox message={error} />
      <button className="btn btn-primary" disabled={busy}>
        {busy ? "Guardando…" : "Guardar y entrar"}
        <ArrowRight size={18} />
      </button>
      <button type="button" className="btn btn-ghost" onClick={onBack}>
        Volver a iniciar sesión
      </button>
    </form>
  );
}

function NewPasswordInput({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <label>
      {label}
      <input
        required
        type="password"
        minLength={8}
        autoComplete="new-password"
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  );
}
