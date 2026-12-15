import type { Account } from "../app/use-account";
import type { Navigation } from "../app/use-navigation";
import { WorkspaceContent } from "../app/workspace-content";
import type { InvoiceList } from "../invoices/use-invoice-list";
import { ErrorBox } from "../ui";
import { Sidebar } from "./sidebar";
import { Topbar } from "./topbar";

export function AppShell({
  sessionEmail,
  account,
  list,
  navigation,
  error,
}: {
  sessionEmail?: string;
  account: Account;
  list: InvoiceList;
  navigation: Navigation;
  error: string;
}) {
  return (
    <div className="app">
      <a className="skip" href="#main">
        Ir al contenido
      </a>
      <Sidebar
        account={account}
        navigation={navigation}
        busy={list.busy}
        userEmail={account.me?.email || sessionEmail}
      />
      <div className="workspace">
        <Topbar company={account.company} />
        <main id="main" className="content">
          <ErrorBox message={error} />
          <WorkspaceContent account={account} list={list} navigation={navigation} error={error} />
        </main>
      </div>
    </div>
  );
}
