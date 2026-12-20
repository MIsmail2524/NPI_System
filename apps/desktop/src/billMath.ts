// Payment split for a counter sale, in integer paisa. The screen shows these
// numbers; the server re-checks the bill with the same rules.

export type Payment = {
  /** Cash kept for the bill (never more than what is due in cash). */
  cashKept: number;
  /** Cash to hand back to the customer. */
  change: number;
  /** Left unpaid: goes on the customer's udhaar. */
  onAccount: number;
};

/**
 * `tendered` is the cash the customer handed over; `null` means "pays the rest
 * in cash" (an empty Cash box). Returns null when the card amount is more
 * than the bill.
 */
export function splitPayment(net: number, bank: number, tendered: number | null): Payment | null {
  if (net < 0 || bank < 0 || bank > net) return null;
  const cashDue = net - bank;
  const given = tendered ?? cashDue;
  if (given < 0) return null;
  const cashKept = Math.min(given, cashDue);
  return { cashKept, change: given - cashKept, onAccount: cashDue - cashKept };
}

/** `percent` text ("5", "2.5") as basis points, or null. At most 100%. */
export function percentToBps(text: string): number | null {
  const m = /^(\d{1,3})(?:\.(\d{1,2}))?$/.exec(text.trim());
  if (!m) return null;
  const bps = Number(m[1]) * 100 + Number((m[2] ?? "").padEnd(2, "0"));
  return bps <= 10_000 ? bps : null;
}

/**
 * `amount × bps / 10 000` in paisa, rounded half away from zero: the same
 * single rounding rule as the server (docs/MONEY.md).
 */
export function percentOf(amount: number, bps: number): number {
  const a = BigInt(Math.abs(amount)) * BigInt(bps);
  const rounded = (a + 5_000n) / 10_000n;
  const value = Number(rounded);
  return amount < 0 ? -value : value;
}
