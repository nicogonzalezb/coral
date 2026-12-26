import { useState } from "react";
import { LogOut } from "lucide-react";
import { authClient, clearAccessTokenCache } from "../api";
import type { Company } from "../api";
import { environmentName, isProduction } from "../company";

export function SidebarFooter({ company, userEmail }: { company?: Company; userEmail?: string }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function handleSignOut() {
    setBusy(true);
    setError("");
    clearAccessTokenCache();
    try {
      const result = await authClient!.signOut();
      if (result?.error) {
        setError("No pudimos cerrar sesión. Intenta de nuevo.");
      }
    } catch {
      setError("No pudimos cerrar sesión. Intenta de nuevo.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="sidebar-bottom">
      <span className={`status ${isProduction(company) ? "production" : "sandbox"}`}>
        {company ? environmentName(company.environment).toUpperCase() : "SIN EMPRESA"}
      </span>
      <p>
        {isProduction(company)
          ? "Estás en producción. Las emisiones tienen efectos fiscales."
          : "Estás en un ambiente de prueba. Las emisiones no tienen validez fiscal."}
      </p>
      <span className="user-email">{userEmail}</span>
      {error ? (
        <p className="field-error small" role="alert">
          {error}
        </p>
      ) : null}
      <button
        className="btn btn-ghost"
        disabled={busy}
        onClick={() => void handleSignOut()}
      >
        <LogOut size={16} /> {busy ? "Cerrando sesión…" : "Cerrar sesión"}
      </button>
    </div>
  );
}
