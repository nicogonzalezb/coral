import type { Invoice } from "../../api";
import { formatCop } from "../../money";

export function DetailItemsTable({ invoice }: { invoice: Invoice }) {
  return (
    <div className="table-wrap">
      <table className="invoice-table">
        <thead>
          <tr>
            <th>Descripción</th>
            <th className="numeric">Cantidad</th>
            <th className="numeric">Precio unitario</th>
            <th className="numeric">Dcto.</th>
            <th className="numeric">IVA</th>
          </tr>
        </thead>
        <tbody>
          {invoice.payload.items.map((i, n) => (
            <tr key={n}>
              <td>{i.description}</td>
              <td className="numeric">{i.quantity}</td>
              <td className="numeric">{formatCop(i.unit_price)}</td>
              <td className="numeric">{i.discount_percent}%</td>
              <td className="numeric">{i.tax_percent}%</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
