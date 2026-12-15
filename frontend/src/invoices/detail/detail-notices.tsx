import type { Company, Invoice } from "../../api";
import { canWriteInvoices } from "../../company";
import { canSend } from "../../invoice-state";
import { ErrorBox } from "../../ui";
import { statusDescription } from "./status-description";

export function DetailNotices({ company, invoice, error }: { company: Company; invoice: Invoice; error: string }) {
  const description = statusDescription(invoice.status, company.environment);
  return (
    <>
      {canSend(invoice) && !canWriteInvoices(company) && (
        <div className="notice" role="status">
          Esta empresa está en modo de solo consulta. Tu rol no permite editar borradores ni emitir facturas.
        </div>
      )}
      <ErrorBox message={error} />
      {description && (
        <div className="notice" role="status">
          {description}
        </div>
      )}
      {invoice.provider_message && (
        <div className="notice">
          <strong>Respuesta del proveedor</strong>
          <p>{invoice.provider_message}</p>
        </div>
      )}
      {Boolean(invoice.validation_errors?.length) && (
        <div className="notice">
          <strong>Datos por corregir</strong>
          <ul>
            {invoice.validation_errors?.map((message) => <li key={message}>{message}</li>)}
          </ul>
        </div>
      )}
      {invoice.content_locked && invoice.status !== "authorized" && (
        <div className="notice" role="status">
          Esta factura fue liberada sin confirmación de Matías: su contenido no se puede editar.
          Concíliala o reenvíala sin cambios.
        </div>
      )}
    </>
  );
}
