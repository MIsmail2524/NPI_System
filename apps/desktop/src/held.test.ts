import { describe, expect, it } from "vitest";
import { reminderText } from "./Customers";
import { cartCount, HeldBill, holdBill, MAX_HELD, takeHeld } from "./held";
import { formatPaisa } from "./money";

const bill = (id: string): HeldBill<{ n: string }> => ({ id, label: id, lines: 1, heldAt: "2027-01-15T10:00:00Z", draft: { n: id } });

describe("bills on hold", () => {
  it("adds to the front and takes one back out", () => {
    const list = holdBill(holdBill([], bill("a"))!, bill("b"))!;
    expect(list.map((b) => b.id)).toEqual(["b", "a"]);
    const { bill: got, rest } = takeHeld(list, "a");
    expect(got?.draft.n).toBe("a");
    expect(rest.map((b) => b.id)).toEqual(["b"]);
    expect(takeHeld(list, "zzz").bill).toBeNull();
  });
  it("refuses more than the limit", () => {
    let list: HeldBill<{ n: string }>[] = [];
    for (let i = 0; i < MAX_HELD; i++) list = holdBill(list, bill(String(i)))!;
    expect(holdBill(list, bill("x"))).toBeNull();
  });
});

describe("cart count", () => {
  it("counts lines and base pieces, skipping bad quantities", () => {
    expect(cartCount([{ quantity: "2", factor: 12 }, { quantity: "3", factor: 1 }, { quantity: "", factor: 1 }, { quantity: "1.5", factor: 1 }])).toEqual({ lines: 4, pieces: 27 });
    expect(cartCount([])).toEqual({ lines: 0, pieces: 0 });
  });
});

describe("udhaar reminder", () => {
  it("names the customer, shop and amount", () => {
    const en = reminderText("en", "Hamza", "Ali Hardware", 250_000, formatPaisa);
    expect(en).toContain("Hamza");
    expect(en).toContain("Ali Hardware");
    expect(en).toContain(formatPaisa(250_000));
    const ur = reminderText("ur", "حمزہ", "", 250_000, formatPaisa);
    expect(ur).toContain("حمزہ");
    expect(ur).toContain(formatPaisa(250_000));
  });
});
