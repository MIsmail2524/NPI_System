import { describe, expect, it } from "vitest";
import type { Product } from "./api";
import { bpsText, markup, priceWithMarkup } from "./pricing";
import { arrangeProducts } from "./Products";
import { receiptPreview, wrap } from "./SettingsPage";
import { makePassword, passwordStrength } from "./Staff";
import { timeAgo } from "./table";

describe("pricing", () => {
  it("profit and markup on cost in whole numbers", () => {
    expect(markup(12500, 10000)).toEqual({ profit: 2500, bps: 2500 });
    expect(markup(9000, 10000)).toEqual({ profit: -1000, bps: -1000 });
    expect(markup(10000, 30000)).toEqual({ profit: -20000, bps: -6667 });
    expect(markup(40000, 30000)).toEqual({ profit: 10000, bps: 3333 });
    expect(markup(100, null)).toBeNull();
    expect(markup(100, 0)).toBeNull();
  });
  it("markup text", () => {
    expect(bpsText(2500)).toBe("25%");
    expect(bpsText(1250)).toBe("12.5%");
    expect(bpsText(3333)).toBe("33.33%");
    expect(bpsText(-1000)).toBe("-10%");
  });
  it("price from markup rounds up to a whole rupee", () => {
    expect(priceWithMarkup(10000, 20)).toBe(12000);
    expect(priceWithMarkup(12345, 25)).toBe(15500); // 154.31 → 155
    expect(priceWithMarkup(10000, 0)).toBe(10000);
  });
});

describe("product list", () => {
  const p = (id: string, stock: number, price: number): Product => ({
    id, name: id, code: null, category: null, base_unit: "pc", retail_price: price, wholesale_price: null, cost_price: null, pack_units: [], active: true, stock,
  });
  const rows = [p("a", 0, 500), p("b", 3, 900), p("c", 40, 100), p("d", -2, 50)];
  it("stock chips", () => {
    expect(arrangeProducts(rows, "out", "name").map((x) => x.id)).toEqual(["a", "d"]);
    expect(arrangeProducts(rows, "low", "name").map((x) => x.id)).toEqual(["b"]);
    expect(arrangeProducts(rows, "in", "name").map((x) => x.id)).toEqual(["b", "c"]);
  });
  it("sorts by price and by stock", () => {
    expect(arrangeProducts(rows, "all", "price").map((x) => x.id)).toEqual(["b", "a", "c", "d"]);
    expect(arrangeProducts(rows, "all", "stock").map((x) => x.id)).toEqual(["d", "a", "b", "c"]);
  });
});

describe("staff passwords", () => {
  it("rates length and variety", () => {
    expect(passwordStrength("short").score).toBe(0);
    expect(passwordStrength("aaaaaaaaaaaa").score).toBe(1);
    expect(passwordStrength("password123").score).toBe(1);
    expect(passwordStrength("kursi-pani-chai-42").score).toBeGreaterThanOrEqual(3);
  });
  it("makes four words and a number", () => {
    let i = 0;
    const pw = makePassword(() => i++);
    expect(pw).toMatch(/^[a-z]+-[a-z]+-[a-z]+-[a-z]+-\d{2}$/);
    expect(passwordStrength(pw).score).toBeGreaterThanOrEqual(3);
  });
});

describe("time ago", () => {
  const now = Date.parse("2027-01-15T12:00:00Z");
  it("reads naturally", () => {
    expect(timeAgo(null, now)).toBe("never");
    expect(timeAgo("2027-01-15T11:59:40Z", now)).toBe("just now");
    expect(timeAgo("2027-01-15T11:15:00Z", now)).toBe("45 min ago");
    expect(timeAgo("2027-01-15T07:00:00Z", now)).toBe("5 h ago");
    expect(timeAgo("2027-01-14T10:00:00Z", now)).toBe("1 day ago");
    expect(timeAgo("2026-10-01T10:00:00Z", now)).toBe("2026-10-01");
  });
});

describe("receipt preview", () => {
  it("wraps words to the paper width", () => {
    expect(wrap("Ali Hardware Store Sargodha Road", 12)).toEqual(["Ali Hardware", "Store", "Sargodha", "Road"]);
    expect(wrap("A\n\nB", 10)).toEqual(["A", "B"]);
  });
  it("every line fits the paper", () => {
    for (const width of [32, 42, 48]) {
      const lines = receiptPreview("Ali Hardware\nMain Bazaar, Sargodha\n0300 1234567", "Thank you, come again", width);
      expect(lines.every((l) => l.length <= width)).toBe(true);
      expect(lines.some((l) => l.includes("TOTAL"))).toBe(true);
    }
  });
});
