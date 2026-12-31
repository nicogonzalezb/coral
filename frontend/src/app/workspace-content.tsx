import { Building2 } from "lucide-react";
import { useState } from "react";
import { CompanyScreen } from "../admin-company";
import type { LogoFailure } from "../company-logo";
import type { InvoiceList } from "../invoices/use-invoice-list";
import { CompanyWorkspace } from "./company-workspace";
import type { Account } from "./use-account";
import type { Navigation } from "./use-navigation";

export function WorkspaceContent({
  account,
  list,
  navigation,
  error,
}: {
  account: Account;
  list: InvoiceList;
  navigation: Navigation;
  error: string;
}) {
  const { me, company } = account;
  const [createdCompanyId, setCreatedCompanyId] = useState("");
  const [logoFailure, setLogoFailure] = useState<LogoFailure | null>(null);
  if (!me) return <ConnectingWorkspace showRetry={Boolean(error)} />;
  if (!company && account.canCreateCompany)
    return (
      <CompanyScreen
        companyId={null}
        logoFailure={logoFailure}
        onLogoFailureChange={setLogoFailure}
        onSaved={(created, failure) => {
          navigation.openNextCompanyIn(failure ? "company" : "list");
          setCreatedCompanyId(created.id);
          void account.refreshMe(created.id);
        }}
      />
    );
  if (!company) return <NoCompanies userId={me.user_id} onAccessGranted={() => void account.refreshMe()} />;
  return (
    <CompanyWorkspace
      company={company}
      userId={me.user_id}
      refreshMe={account.refreshMe}
      list={list}
      navigation={navigation}
      justCreated={createdCompanyId === company.id}
      logoFailure={logoFailure}
      onLogoFailureChange={setLogoFailure}
      onConnectionOpened={() => setCreatedCompanyId("")}
    />
  );
}

function ConnectingWorkspace({ showRetry }: { showRetry: boolean }) {
  return (
    <div className="empty">
      <h1>Conectando tu espacio</h1>
      <p>Consultando tus empresas y permisos…</p>
      {showRetry && (
        <button
          className="btn btn-secondary"
          onClick={() => location.reload()}
        >
          Reintentar
        </button>
      )}
    </div>
  );
}

function NoCompanies({ userId, onAccessGranted }: { userId: string; onAccessGranted: () => void }) {
  return (
    <div className="empty">
      <Building2 size={36} />
      <h1>Aún no tienes empresas</h1>
      <p>
        Solicita a tu administrador una membresía para empezar a
        facturar. Compártele tu identificador de usuario:
      </p>
      <p className="user-id">{userId}</p>
      <button className="btn btn-secondary" onClick={onAccessGranted}>
        Ya me dieron acceso
      </button>
    </div>
  );
}
