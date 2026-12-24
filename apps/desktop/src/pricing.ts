/** Profit on one unit and markup on cost, in integer paisa and basis points. */
export function markup(price: number | null, cost: number | null): { profit: number; bps: number } | null {
  if (price === null || cost === null || cost <= 0) return null;
  const profit = price - cost;
  // Basis points rounded half away from zero, integers only.
  const scaled = profit * 10000;
  const bps = scaled >= 0 ? Math.floor((scaled + cost / 2) / cost) : -Math.floor((-scaled + cost / 2) / cost);
  return { profit, bps };
}

/** "25%" or "12.5%" from basis points. */
export function bpsText(bps: number): string {
  const sign = bps < 0 ? "-" : "";
  const a = Math.abs(bps);
  const whole = Math.floor(a / 100);
  const frac = a % 100;
  if (frac === 0) return `${sign}${whole}%`;
  return `${sign}${whole}.${String(frac).padStart(2, "0").replace(/0$/, "")}%`;
}

/** Price for a markup on cost, rounded UP to a whole rupee so the shop never
 *  sells below the markup asked for. */
export function priceWithMarkup(cost: number, percent: number): number {
  const raw = cost * (100 + percent); // paisa × 100
  return Math.ceil(raw / 10000) * 100;
}
