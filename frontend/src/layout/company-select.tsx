import { ChevronDown } from "lucide-react";
import type { Account } from "../app/use-account";
import { environmentName } from "../company";

export function CompanySelect({ account, disabled }: { account: Account; disabled: boolean }) {
  return (
    <label className="company-select">
      <span className="sr-only">Empresa activa</span>
      <select
        value={account.companyId}
        disabled={disabled}
        onChange={(e) => account.setCompanyId(e.target.value)}
      >
        {account.me?.companies.map((c) => (
          <option key={c.id} value={c.id}>
            {c.legal_name} · {environmentName(c.environment)}
          </option>
        ))}
      </select>
      <ChevronDown size={16} />
    </label>
  );
}
