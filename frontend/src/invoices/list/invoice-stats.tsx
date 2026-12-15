import type { Company, Invoice, Status } from "../../api";

const twoDigits = (count: number) => count.toString().padStart(2, "0");

const countWithStatus = (invoices: Invoice[], status: Status) =>
  invoices.filter((invoice) => invoice.status === status).length;

export function InvoiceStats({ company, invoices }: { company: Company; invoices: Invoice[] }) {
  return (
    <div className="stats">
      <div>
        <span>Facturas cargadas</span>
        <strong>{twoDigits(invoices.length)}</strong>
      </div>
      <div>
        <span>Borradores</span>
        <strong>{twoDigits(countWithStatus(invoices, "draft"))}</strong>
      </div>
      <div>
        <span>{company.environment === "production" ? "Aceptadas" : "Aceptadas en sandbox"}</span>
        <strong>{twoDigits(countWithStatus(invoices, "authorized"))}</strong>
      </div>
    </div>
  );
}
