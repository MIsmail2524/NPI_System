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
