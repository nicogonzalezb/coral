import { ArrowRight, Building2, FileText } from "lucide-react";
import type { Account } from "../app/use-account";
import type { Navigation } from "../app/use-navigation";
import { canAdminister } from "../company";
import { AdminNav } from "./admin-nav";
import { isAdminView } from "./admin-views";
import { CompanySelect } from "./company-select";
import { Logo } from "./logo";
import { SidebarFooter } from "./sidebar-footer";

export function Sidebar({
  account,
  navigation,
  busy,
  userEmail,
}: {
  account: Account;
  navigation: Navigation;
  busy: boolean;
  userEmail?: string;
}) {
  const { company } = account;
  const editing = navigation.view === "form";
  return (
    <aside className="sidebar">
      <div className="brand">
        <Logo />
      </div>
      <div className="company-label">
        <Building2 size={16} /> ESPACIO DE TRABAJO
      </div>
      <CompanySelect account={account} disabled={!account.me || busy || editing} />
      {company && (
        <div className="company-nit">
          NIT {company.nit}
          {company.dv && `-${company.dv}`}
        </div>
      )}
      <nav>
        <button
          aria-current={isAdminView(navigation.view) ? undefined : "page"}
          onClick={navigation.showInvoices}
          disabled={editing}
        >
          <FileText size={19} /> Facturas de venta
          <ArrowRight size={16} />
        </button>
      </nav>
      {company && canAdminister(company) && <AdminNav navigation={navigation} />}
      <SidebarFooter company={company} userEmail={userEmail} />
    </aside>
  );
}
