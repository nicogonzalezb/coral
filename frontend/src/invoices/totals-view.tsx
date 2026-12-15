import type { Totals } from "../api";
import { formatCop } from "../money";

export function TotalsView({ totals }: { totals: Totals | null }) {
  return (
    <dl className="totals">
      <div>
        <dt>Subtotal</dt>
        <dd>{formatCop(totals?.subtotal)}</dd>
      </div>
      <div>
        <dt>Descuentos</dt>
        <dd>{formatCop(totals?.discount)}</dd>
      </div>
      <div>
        <dt>IVA</dt>
        <dd>{formatCop(totals?.tax)}</dd>
      </div>
      <div className="grand-total">
        <dt>Total COP</dt>
        <dd>{formatCop(totals?.total)}</dd>
      </div>
    </dl>
  );
}
