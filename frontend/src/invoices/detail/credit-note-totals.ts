import type { Item, Totals } from "../../api";

const SCALE_SIX = 6;
const SCALE_FOUR = 4;
const PRICE_DIVISOR = 10_000_000_000n;
const PERCENT_DIVISOR = 1_000_000n;

function parseUnsignedScaled(value: string, scale: number): bigint | null {
  const trimmed = value.trim();
  const match = /^(\d+)(?:\.(\d+))?$/.exec(trimmed);
  if (!match) return null;

  const [, whole, rawFraction = ""] = match;
  const padded = rawFraction.padEnd(scale, "0");
  let scaledFraction = BigInt(padded.slice(0, scale) || "0");
  if (rawFraction.length > scale && rawFraction[scale] >= "5") {
    scaledFraction += 1n;
  }

  return BigInt(whole) * 10n ** BigInt(scale) + scaledFraction;
}

function roundHalfUp(numerator: bigint, denominator: bigint): bigint {
  return (numerator + denominator / 2n) / denominator;
}

function formatCents(cents: bigint): string {
  const whole = cents / 100n;
  const remainder = (cents % 100n).toString().padStart(2, "0");
  return `${whole}.${remainder}`;
}

export function calculateCreditNoteTotals(items: Item[]): Totals | null {
  if (items.length === 0) return null;

  let subtotalCents = 0n;
  let discountTotalCents = 0n;
  let taxTotalCents = 0n;

  for (const item of items) {
    const quantity = parseUnsignedScaled(item.quantity, SCALE_SIX);
    const unitPrice = parseUnsignedScaled(item.unit_price, SCALE_SIX);
    const discountRate = parseUnsignedScaled(item.discount_percent, SCALE_FOUR);
    const taxRate = parseUnsignedScaled(item.tax_percent, SCALE_FOUR);

    if (
      quantity === null ||
      quantity <= 0n ||
      unitPrice === null ||
      discountRate === null ||
      discountRate > 1_000_000n ||
      taxRate === null
    ) {
      return null;
    }

    const grossCents = roundHalfUp(quantity * unitPrice, PRICE_DIVISOR);
    const discountCents = roundHalfUp(grossCents * discountRate, PERCENT_DIVISOR);
    const taxableCents = grossCents - discountCents;
    const taxCents = roundHalfUp(taxableCents * taxRate, PERCENT_DIVISOR);

    subtotalCents += grossCents;
    discountTotalCents += discountCents;
    taxTotalCents += taxCents;
  }

  const totalCents = subtotalCents - discountTotalCents + taxTotalCents;

  return {
    subtotal: formatCents(subtotalCents),
    discount: formatCents(discountTotalCents),
    tax: formatCents(taxTotalCents),
    total: formatCents(totalCents),
  };
}

export function compareDecimalStrings(left: string, right: string): number {
  const leftScaled = parseUnsignedScaled(left, SCALE_SIX);
  const rightScaled = parseUnsignedScaled(right, SCALE_SIX);
  if (leftScaled === null || rightScaled === null) return 0;
  if (leftScaled < rightScaled) return -1;
  if (leftScaled > rightScaled) return 1;
  return 0;
}

export function isPositiveDecimal(value?: string | null): boolean {
  if (!value) return false;
  const scaled = parseUnsignedScaled(value, SCALE_SIX);
  return scaled !== null && scaled > 0n;
}
