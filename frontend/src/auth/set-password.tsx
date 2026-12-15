import { useState } from "react";
import type { FormEvent } from "react";
import { ArrowRight } from "lucide-react";
import { supabase } from "../api";
import { ErrorBox } from "../ui";
import { AuthStory } from "./auth-story";

export function SetPassword({ onDone }: { onDone: () => void }) {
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
        <p className="muted">Mínimo 8 caracteres.</p>
        <SetPasswordForm onDone={onDone} />
      </section>
    </main>
  );
}

function SetPasswordForm({ onDone }: { onDone: () => void }) {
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
    const { error } = await supabase!.auth.updateUser({ password });
    setBusy(false);
    if (error) setError("No pudimos guardar la contraseña. Pide un nuevo enlace de invitación.");
    else onDone();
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
