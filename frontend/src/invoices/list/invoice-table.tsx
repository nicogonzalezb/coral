import { ArrowRight } from "lucide-react";
import type { Company, Invoice } from "../../api";
import { formatCop } from "../../money";
import { Badge } from "../badge";

export function InvoiceTable({
  company,
  invoices,
  onOpenInvoice,
}: {
  company: Company;
  invoices: Invoice[];
  onOpenInvoice: (id: string) => void;
}) {
  return (
    <div className="table-wrap">
      <table className="invoice-table">
        <thead>
          <tr>
            <th>Factura / fecha</th>
            <th>Cliente</th>
            <th>Estado</th>
            <th className="numeric">Total COP</th>
            <th>
              <span className="sr-only">Acción</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {invoices.map((invoice) => (
            <InvoiceRow key={invoice.id} company={company} invoice={invoice} onOpen={onOpenInvoice} />
          ))}
        </tbody>
      </table>
    </div>
  );
}

function InvoiceRow({
  company,
  invoice,
  onOpen,
}: {
  company: Company;
  invoice: Invoice;
  onOpen: (id: string) => void;
}) {
  return (
    <tr>
      <td>
        <strong>
          {invoice.number || `Borrador ${invoice.id.slice(0, 8)}`}
        </strong>
        <small>{invoice.payload.issue_date}</small>
      </td>
      <td>
        {invoice.payload.customer.name}
        <small>{invoice.payload.customer.document_number}</small>
      </td>
      <td>
        <Badge status={invoice.status} environment={company.environment} />
      </td>
      <td className="numeric">{formatCop(invoice.totals.total)}</td>
      <td>
        <button
          className="btn btn-ghost"
          onClick={() => onOpen(invoice.id)}
          aria-label={`Abrir factura ${invoice.number || invoice.id}`}
        >
          Ver
          <ArrowRight size={16} />
        </button>
      </td>
    </tr>
  );
}
