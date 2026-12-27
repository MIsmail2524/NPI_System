/** Bills put on hold at the counter ("open tickets"): a second customer can be
 *  served while the first fetches more items. Kept on this computer only;
 *  nothing is saved to the shop until the bill itself is saved. */
export type HeldBill<D> = { id: string; label: string; lines: number; heldAt: string; draft: D };

export const HELD_STORE = "retailos.heldBills.v1";
export const MAX_HELD = 10;

export function loadHeld<D>(): HeldBill<D>[] {
  try {
    const raw = localStorage.getItem(HELD_STORE);
    const list = raw ? (JSON.parse(raw) as HeldBill<D>[]) : [];
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

export function storeHeld<D>(list: HeldBill<D>[]) {
  try {
    if (list.length) localStorage.setItem(HELD_STORE, JSON.stringify(list));
    else localStorage.removeItem(HELD_STORE);
  } catch {
    // Without storage, held bills last until the app closes.
  }
}

/** Adds a bill to the front; refuses when the list is full. */
export function holdBill<D>(list: HeldBill<D>[], bill: HeldBill<D>): HeldBill<D>[] | null {
  if (list.length >= MAX_HELD) return null;
  return [bill, ...list.filter((b) => b.id !== bill.id)];
}

/** Takes one bill out of the list. */
export function takeHeld<D>(list: HeldBill<D>[], id: string): { bill: HeldBill<D> | null; rest: HeldBill<D>[] } {
  const bill = list.find((b) => b.id === id) ?? null;
  return { bill, rest: list.filter((b) => b.id !== id) };
}

/** Lines and total pieces (packs counted in base units); bad quantities skipped. */
export function cartCount(rows: { quantity: string; factor: number }[]): { lines: number; pieces: number } {
  let pieces = 0;
  for (const r of rows) {
    const q = Number(r.quantity);
    if (Number.isInteger(q) && q > 0) pieces += q * (r.factor || 1);
  }
  return { lines: rows.length, pieces };
}
