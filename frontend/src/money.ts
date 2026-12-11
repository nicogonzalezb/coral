const groupedInteger = new Intl.NumberFormat("es-CO", {
  maximumFractionDigits: 0,
});

export function formatCop(value?: string | null): string {
  if (value == null) return "—";
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(value.trim());
  if (!match) return "—";

  const [, sign, whole, rawFraction = ""] = match;
  let cents = BigInt(`${rawFraction}00`.slice(0, 2));
  const roundUp = rawFraction.length > 2 && rawFraction[2] >= "5";
  if (roundUp) cents += 1n;

  const amount = BigInt(whole) * 100n + cents;
  const isNegative = sign === "-" && amount !== 0n;
  const integer = amount / 100n;
  const remainder = amount % 100n;
  const centsText = remainder.toString().padStart(2, "0");
  const fraction = remainder === 0n ? "" : remainder % 10n === 0n ? `,${centsText[0]}` : `,${centsText}`;
  return `${isNegative ? "-" : ""}$\u00a0${groupedInteger.format(integer)}${fraction}`;
}
