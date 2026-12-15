import { useEffect, useState } from "react";
import { api } from "../../api";
import type { Draft, Totals } from "../../api";

const CALCULATE_DELAY_MS = 650;

export function useServerTotals(companyId: string, draft: Draft, initialTotals: Totals | null) {
  const [totals, setTotals] = useState<Totals | null>(initialTotals);
  const [calculating, setCalculating] = useState(false);
  const [calcError, setCalcError] = useState("");

  useEffect(() => {
    let cancelled = false;
    setTotals(null);
    setCalcError("");
    const timer = setTimeout(async () => {
      setCalculating(true);
      try {
        const next = await api<Totals>(
          `/companies/${companyId}/invoices/calculate`,
          { method: "POST", body: JSON.stringify(draft) },
        );
        if (!cancelled) setTotals(next);
      } catch {
        if (!cancelled) setCalcError("Completa los datos para calcular los totales en el servidor.");
      } finally {
        if (!cancelled) setCalculating(false);
      }
    }, CALCULATE_DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [draft, companyId]);

  return { totals, calculating, calcError };
}
