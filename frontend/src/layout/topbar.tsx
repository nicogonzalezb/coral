import { ShieldCheck } from "lucide-react";
import type { Company } from "../api";
import { environmentName, isProduction } from "../company";

export function Topbar({ company }: { company?: Company }) {
  return (
    <header className="topbar">
      <span>
        Facturación electrónica{" "}
        <span className="muted">
          / {company?.legal_name || "Tus empresas"}
        </span>
      </span>
      <span className={`sandbox-marker ${isProduction(company) ? "production-marker" : ""}`}>
        <ShieldCheck size={16} /> {company ? environmentName(company.environment) : "Selecciona empresa"}
      </span>
    </header>
  );
}
