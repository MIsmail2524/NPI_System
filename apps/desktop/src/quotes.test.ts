import { describe, expect, it } from "vitest";
import type { Product } from "./api";
import { daysLeft, lineAmount, nextSpecialStep, Quotation, quoteToDraft, quoteTotal } from "./quotes";

describe("quotation maths (same rule as the server)", () => {
  it("quantity × price − discount, whole paisa", () => {
    expect(lineAmount(24, 15_000, 0)).toBe(360_000);
    expect(lineAmount(10, 140_000, 20_000)).toBe(1_380_000);
    expect(lineAmount(2, 15_000, 30_000)).toBe(0);
    expect(lineAmount(2, 15_000, 30_001)).toBeNull();
    expect(lineAmount(0, 15_000, 0)).toBeNull();
    expect(lineAmount(1.5, 15_000, 0)).toBeNull();
    expect(lineAmount(1, null, 0)).toBeNull();
  });
  it("total waits for every line", () => {
    expect(quoteTotal([360_000, 1_380_000])).toBe(1_740_000);
    expect(quoteTotal([360_000, null])).toBeNull();
    expect(quoteTotal([])).toBe(0);
  });
  it("days left", () => {
    expect(daysLeft("2027-01-20", "2027-01-15")).toBe(5);
    expect(daysLeft("2027-01-15", "2027-01-15")).toBe(0);
    expect(daysLeft("2027-01-10", "2027-01-15")).toBe(-5);
  });
});

describe("billing a quotation", () => {
  const q: Quotation = {
    id: "q1", number: 5, customer_id: null, party_name: "Rashid Builders", party_phone: "03001234567",
    valid_until: "2027-01-20", note: null, total: 1_740_000, status: "accepted", bill_number: null, created_by_name: null,
    created_at: "2027-01-13T10:00:00Z",
    lines: [
      { product_id: "p1", description: "Door hinge 4 inch", quantity: 24, unit: "pc", unit_price: 15_000, discount: 0, amount: 360_000 },
      { product_id: "gone", description: "Old item", quantity: 1, unit: "pc", unit_price: 1_000, discount: 0, amount: 1_000 },
      { product_id: null, description: "Cement bag", quantity: 10, unit: "bag", unit_price: 140_000, discount: 20_000, amount: 1_380_000 },
    ],
  };
  const hinge = { id: "p1", name: "Door hinge 4 inch" } as Product;
  it("keeps quoted prices, finds products, carries the quotation", () => {
    const { draft, missing } = quoteToDraft(q, new Map([["p1", hinge]]), null);
    expect(missing).toBe(1);
    expect(draft.quote).toEqual({ id: "q1", number: 5 });
    expect(draft.walkInName).toBe("Rashid Builders");
    expect(draft.rows[0].product?.id).toBe("p1");
    expect(draft.rows[0].price).toBe("150.00");
    expect(draft.rows[1].product).toBeUndefined();
    expect(draft.rows[2]).toMatchObject({ quantity: "10", unit: "bag", price: "1400.00", disc: "200.00", discUnit: "rs" });
  });
});

describe("special order steps", () => {
  it("move forward one at a time", () => {
    expect(nextSpecialStep("requested")).toBe("ordered");
    expect(nextSpecialStep("ordered")).toBe("arrived");
    expect(nextSpecialStep("arrived")).toBe("collected");
    expect(nextSpecialStep("collected")).toBeNull();
    expect(nextSpecialStep("cancelled")).toBeNull();
  });
});
