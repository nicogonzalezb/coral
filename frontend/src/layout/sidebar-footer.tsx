import { LogOut } from "lucide-react";
import { supabase } from "../api";
import type { Company } from "../api";
import { environmentName, isProduction } from "../company";

export function SidebarFooter({ company, userEmail }: { company?: Company; userEmail?: string }) {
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
      <button
        className="btn btn-ghost"
        onClick={() => void supabase!.auth.signOut()}
      >
        <LogOut size={16} /> Cerrar sesión
      </button>
    </div>
  );
}
