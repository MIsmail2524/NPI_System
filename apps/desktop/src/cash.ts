/** Pakistani notes and coins, in paisa, biggest first. */
export const DENOMINATIONS = [500000, 100000, 50000, 10000, 5000, 2000, 1000, 500, 200, 100] as const;

/** Total of a drawer count; empty or bad pieces count as zero. */
export function countCash(pieces: Record<number, string>): number {
  let total = 0;
  for (const d of DENOMINATIONS) {
    const n = Number((pieces[d] ?? "").trim() || 0);
    if (Number.isInteger(n) && n > 0) total += n * d;
  }
  return total;
}

/** Plain words for the gap between counted and expected cash. */
export function varianceText(counted: number, expected: number, format: (p: number) => string): string {
  if (counted === expected) return "Matches exactly";
  return counted < expected ? `${format(expected - counted)} short` : `${format(counted - expected)} extra`;
}
