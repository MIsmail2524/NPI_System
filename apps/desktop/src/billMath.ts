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

export type DiscountUnit = "rs" | "percent";

/**
 * Discount taken from `base` paisa, typed as rupees or a percent. Empty means
 * no discount. Returns the paisa off, or a plain-language problem.
 */
export function discountOff(base: number, text: string, unit: DiscountUnit): { off: number } | { problem: string } {
  const t = text.trim();
  if (t === "") return { off: 0 };
  if (unit === "percent") {
    const bps = percentToBps(t);
    if (bps === null) return { problem: "Percent must be from 0 to 100, like 5 or 2.5" };
    return { off: percentOf(base, bps) };
  }
  const m = /^(\d{1,13})(?:\.(\d{0,2}))?$/.exec(t);
  if (!m) return { problem: "Amount must be like 50 or 50.50" };
  const off = Number(m[1]) * 100 + Number((m[2] ?? "").padEnd(2, "0"));
  if (off > base) return { problem: "Discount is more than the amount" };
  return { off };
}

/**
 * Problems and warnings for a payment typed in a box. `problem` blocks saving
 * (not an amount); `warning` is allowed but worth a second look (more than
 * owed becomes advance).
 */
export function checkPayment(text: string, owed: number): { paisa: number | null; problem?: string; warning?: string } {
  const t = text.trim();
  if (t === "") return { paisa: null, problem: "Enter the amount received" };
  const m = /^(\d{1,13})(?:\.(\d{0,2}))?$/.exec(t);
  if (!m) return { paisa: null, problem: "Amount must be like 1500 or 1500.50" };
  const paisa = Number(m[1]) * 100 + Number((m[2] ?? "").padEnd(2, "0"));
  if (paisa <= 0) return { paisa: null, problem: "Amount must be more than zero" };
  if (owed > 0 && paisa > owed) return { paisa, warning: `This is more than they owe. The extra becomes advance.` };
  if (owed <= 0) return { paisa, warning: "They owe nothing now. This will be kept as advance." };
  return { paisa };
}
