import type { Company, Draft, Invoice } from "../../api";

const paymentMethodNames: Record<Draft["payment_method"], string> = {
  bank_transfer: "Transferencia bancaria",
  cash: "Efectivo",
  card: "Tarjeta",
  other: "Otro",
};

const paymentMethodName = (method: Draft["payment_method"]) => paymentMethodNames[method] ?? "Otro";

export function DetailMeta({ company, invoice }: { company: Company; invoice: Invoice }) {
  const { customer, payment_form, payment_method, due_date } = invoice.payload;
  return (
    <div className="detail-meta">
      <div>
        <div className="eyebrow">EMISOR</div>
        <h3>{company.legal_name}</h3>
        <p>
          NIT {company.nit}-{company.dv}
        </p>
      </div>
      <div>
        <div className="eyebrow">CLIENTE</div>
        <h3>{customer.name}</h3>
        <p>
          {customer.document_type}{" "}
          {customer.document_number}
          <br />
          {customer.email}
          <br />
          {customer.address}
        </p>
      </div>
      <div>
        <div className="eyebrow">PAGO</div>
        <h3>
          {payment_form === "cash" ? "Contado" : "Crédito"}
        </h3>
        <p>
          {paymentMethodName(payment_method)}
          {due_date && (
            <>
              <br />
              Vence {due_date}
            </>
          )}
        </p>
      </div>
    </div>
  );
}
