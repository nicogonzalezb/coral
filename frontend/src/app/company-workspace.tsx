import { CompanyScreen } from "../admin-company";
import { TokenScreen } from "../admin-token";
import { UsersScreen } from "../admin-users";
import type { Company } from "../api";
import { canAdminister, canWriteInvoices } from "../company";
import { InvoiceDetail } from "../invoices/detail/invoice-detail";
import { InvoiceForm } from "../invoices/form/invoice-form";
import { ProviderHistory } from "../invoices/history/provider-history";
import { InvoiceListPage } from "../invoices/list/invoice-list-page";
import type { LogoFailure } from "../company-logo";
import type { InvoiceList } from "../invoices/use-invoice-list";
import { MatiasNextStep } from "../matias-next-step";
import type { Navigation } from "./use-navigation";

export function CompanyWorkspace({
  company,
  userId,
  refreshMe,
  list,
  navigation,
  justCreated,
  logoFailure,
  onLogoFailureChange,
  onConnectionOpened,
}: {
  company: Company;
  userId: string;
  refreshMe: () => Promise<void>;
  list: InvoiceList;
  navigation: Navigation;
  justCreated: boolean;
  logoFailure: LogoFailure | null;
  onLogoFailureChange: (failure: LogoFailure | null) => void;
  onConnectionOpened: () => void;
}) {
  const { view, selected } = navigation;
  const isAdmin = canAdminister(company);
  const matiasNextStep = isAdmin && (
    <MatiasNextStep
      key={`${company.id}-${company.environment}`}
      companyId={company.id}
      justCreated={justCreated}
      onOpen={() => {
        onConnectionOpened();
        navigation.showAdmin("token");
      }}
    />
  );
  if (view === "company" && isAdmin)
    return (
      <>
        {matiasNextStep}
        <CompanyScreen
          key={company.id}
          companyId={company.id}
          logoFailure={logoFailure}
          onLogoFailureChange={onLogoFailureChange}
          onSaved={() => void refreshMe()}
        />
      </>
    );
  if (view === "users" && isAdmin)
    return (
      <UsersScreen
        key={company.id}
        companyId={company.id}
        currentUserId={userId}
        onOwnAccessChanged={() => {
          navigation.showList();
          void refreshMe();
        }}
      />
    );
  if (view === "token" && isAdmin)
    return (
      <TokenScreen
        key={company.id}
        companyId={company.id}
        environment={company.environment}
        onChanged={() => void refreshMe()}
        onReviewInvoices={navigation.showInvoices}
      />
    );
  if (view === "form" && canWriteInvoices(company))
    return (
      <InvoiceForm
        key={`${company.id}-${selected?.id || "new"}`}
        company={company}
        invoice={selected}
        onCancel={navigation.showInvoices}
        onSaved={navigation.showSaved}
      />
    );
  if (view === "detail" && selected)
    return (
      <InvoiceDetail
        company={company}
        invoice={selected}
        onBack={navigation.leaveDetail}
        onChange={navigation.setSelected}
        onEdit={navigation.editSelected}
      />
    );
  if (view === "history")
    return <ProviderHistory key={company.id} company={company} onBack={navigation.showList} />;
  return (
    <>
      {matiasNextStep}
      <InvoiceListPage
        company={company}
        list={list}
        onNewInvoice={navigation.startNewInvoice}
        onShowHistory={navigation.showHistory}
        onOpenInvoice={(id) => void list.openInvoice(id, (invoice) => navigation.showOpened(invoice, company))}
      />
    </>
  );
}
