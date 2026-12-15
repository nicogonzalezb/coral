import { ShieldCheck } from "lucide-react";
import type { Company } from "../../api";
import type { InvoiceList } from "../use-invoice-list";
import { EmptyInvoices } from "./empty-invoices";
import { InvoiceStats } from "./invoice-stats";
import { InvoiceTable } from "./invoice-table";
import { ListHeading } from "./list-heading";
import { ListToolbar } from "./list-toolbar";
import { LoadMoreNotice } from "./load-more-notice";

export function InvoiceListPage({
  company,
  list,
  onNewInvoice,
  onShowHistory,
  onOpenInvoice,
}: {
  company: Company;
  list: InvoiceList;
  onNewInvoice: () => void;
  onShowHistory: () => void;
  onOpenInvoice: (id: string) => void;
}) {
  return (
    <>
      <ListHeading company={company} onNewInvoice={onNewInvoice} onShowHistory={onShowHistory} />
      <InvoiceStats company={company} invoices={list.invoices} />
      <ListToolbar company={company} list={list} />
      {list.busy && !list.loaded ? (
        <div role="status" className="empty">
          Cargando facturas…
        </div>
      ) : !list.filtered.length ? (
        <EmptyInvoices company={company} hasInvoices={list.invoices.length > 0} onNewInvoice={onNewInvoice} />
      ) : (
        <InvoiceTable company={company} invoices={list.filtered} onOpenInvoice={onOpenInvoice} />
      )}
      {list.hasMore && (
        <LoadMoreNotice count={list.invoices.length} busy={list.busy} onLoadMore={() => void list.loadMore()} />
      )}
      <p className="footnote">
        <ShieldCheck size={15} /> {company.environment === "production"
          ? "Producción · revisa cada factura antes de emitirla."
          : "Ambiente de prueba. Los resultados del sandbox no son una aceptación real de la DIAN."}
      </p>
    </>
  );
}
