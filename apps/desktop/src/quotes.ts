import type { Customer, Product } from "./api";
import type { Draft, Row } from "./BillForm";
import { rupeeText } from "./money";

export type QuoteLine = {
  product_id: string | null;
  description: string;
  quantity: number;
  unit: string;
  /** Paisa per unit. */
  unit_price: number;
  /** Paisa off the line. */
  discount: number;
  amount: number;
};

export type Quotation = {
  id: string;
  number: number;
  customer_id: string | null;
  party_name: string;
  party_phone: string | null;
  valid_until: string;
  note: string | null;
  total: number;
  status: "open" | "accepted" | "declined" | "billed";
  bill_number: string | null;
  created_by_name: string | null;
  created_at: string;
  lines: QuoteLine[];
};

export type SpecialOrder = {
  id: string;
  number: number;
  customer_id: string | null;
  party_name: string;
  party_phone: string | null;
  item: string;
  quantity: number;
  unit: string;
  quoted_price: number | null;
  supplier_id: string | null;
  supplier_name: string | null;
  expected_on: string | null;
  note: string | null;
  status: "requested" | "ordered" | "arrived" | "collected" | "cancelled";
  created_at: string;
  updated_at: string;
};

/** Same rule as the server: quantity × price − discount, never below zero. */
export function lineAmount(quantity: number, unitPrice: number | null, discount: number | null): number | null {
  if (!Number.isInteger(quantity) || quantity <= 0 || unitPrice === null || unitPrice < 0) return null;
  const off = discount ?? 0;
  if (off < 0) return null;
  const net = quantity * unitPrice - off;
  return Number.isSafeInteger(net) && net >= 0 ? net : null;
}

/** Sum of line amounts, or null if any line is not valid yet. */
export function quoteTotal(amounts: (number | null)[]): number | null {
  let total = 0;
  for (const a of amounts) {
    if (a === null) return null;
    total += a;
  }
  return total;
}

/** Days left on a quotation (negative once it has expired). */
export function daysLeft(validUntil: string, today: string): number {
  const ms = Date.parse(`${validUntil}T00:00:00Z`) - Date.parse(`${today}T00:00:00Z`);
  return Math.round(ms / 86_400_000);
}

export function localToday(now = new Date()): string {
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
}

/** A quotation as a New sale draft: quoted prices and discounts, the same
 *  products (found by id) so stock moves; lines whose product is gone become
 *  items not in the list. */
export function quoteToDraft(q: Quotation, products: Map<string, Product>, customer: Customer | null): { draft: Draft; missing: number } {
  let missing = 0;
  const rows: Row[] = q.lines.map((l, i) => {
    const product = l.product_id ? products.get(l.product_id) : undefined;
    if (l.product_id && !product) missing++;
    return {
      key: i + 1,
      description: l.description,
      quantity: String(l.quantity),
      unit: l.unit,
      factor: 1,
      price: rupeeText(l.unit_price),
      disc: l.discount > 0 ? rupeeText(l.discount) : "",
      discUnit: "rs",
      ...(product ? { product } : {}),
    };
  });
  const draft: Draft = {
    rows,
    quote: { id: q.id, number: q.number },
    customer,
    discount: "",
    discountUnit: "percent",
    cash: "",
    bank: "",
    walkInName: customer ? "" : q.party_name,
    walkInPhone: customer ? "" : q.party_phone ?? "",
    savedAt: new Date().toISOString(),
  };
  return { draft, missing };
}

export const QUOTE_STATUS: Record<Quotation["status"], string> = {
  open: "Open",
  accepted: "Accepted",
  declined: "Declined",
  billed: "Billed",
};

export const SPECIAL_STEPS: { id: SpecialOrder["status"]; label: string }[] = [
  { id: "requested", label: "Asked for" },
  { id: "ordered", label: "Ordered" },
  { id: "arrived", label: "Arrived" },
  { id: "collected", label: "Collected" },
];

/** The next step a special order can take, if any. */
export function nextSpecialStep(s: SpecialOrder["status"]): SpecialOrder["status"] | null {
  return s === "requested" ? "ordered" : s === "ordered" ? "arrived" : s === "arrived" ? "collected" : null;
}
