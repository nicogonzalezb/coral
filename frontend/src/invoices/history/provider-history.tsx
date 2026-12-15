import { ArrowLeft } from "lucide-react";
import type { Company } from "../../api";
import { environmentName } from "../../company";
import { ErrorBox } from "../../ui";
import { HistoryFiltersForm } from "./history-filters-form";
import { HistoryResults } from "./history-results";
import { useProviderHistory } from "./use-provider-history";

export function ProviderHistory({ company, onBack }: { company: Company; onBack: () => void }) {
  const history = useProviderHistory(company);
  if (company.can_view_provider_history !== true) return <HistoryUnavailable onBack={onBack} />;
  return (
    <section className="provider-history">
      <div className="form-top">
        <BackButton onBack={onBack} />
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
      <ErrorBox message={history.error} />
      <HistoryFiltersForm history={history} />
      <HistoryResults history={history} />
    </section>
  );
}

function BackButton({ onBack }: { onBack: () => void }) {
  return (
    <button className="btn btn-ghost" onClick={onBack}>
      <ArrowLeft size={16} /> Facturas de Coral
    </button>
  );
}

function HistoryUnavailable({ onBack }: { onBack: () => void }) {
  return (
    <section>
      <BackButton onBack={onBack} />
      <div className="empty">
        <h1>Histórico externo no disponible</h1>
        <p>El servidor no habilita la consulta del histórico del proveedor para esta empresa.</p>
      </div>
    </section>
  );
}
