import { describe, expect, it } from "vitest";
import { percentOf, percentToBps, splitPayment } from "./billMath";

describe("splitPayment", () => {
  it("empty cash box means the rest is paid in cash", () => {
    expect(splitPayment(275_000, 0, null)).toEqual({ cashKept: 275_000, change: 0, onAccount: 0 });
  });
  it("gives change when more cash is handed over", () => {
    expect(splitPayment(275_000, 0, 300_000)).toEqual({ cashKept: 275_000, change: 25_000, onAccount: 0 });
  });
  it("puts the unpaid part on udhaar", () => {
    expect(splitPayment(275_000, 0, 100_000)).toEqual({ cashKept: 100_000, change: 0, onAccount: 175_000 });
    expect(splitPayment(275_000, 0, 0)).toEqual({ cashKept: 0, change: 0, onAccount: 275_000 });
  });
  it("splits card and cash", () => {
    expect(splitPayment(275_000, 200_000, null)).toEqual({ cashKept: 75_000, change: 0, onAccount: 0 });
    expect(splitPayment(275_000, 275_000, null)).toEqual({ cashKept: 0, change: 0, onAccount: 0 });
  });
  it("refuses a card amount above the bill", () => {
    expect(splitPayment(275_000, 300_000, null)).toBeNull();
  });
});

describe("percent discounts", () => {
  it("parses percent text", () => {
    expect(percentToBps("5")).toBe(500);
    expect(percentToBps("2.5")).toBe(250);
    expect(percentToBps("12.75")).toBe(1275);
    expect(percentToBps("101")).toBeNull();
    expect(percentToBps("abc")).toBeNull();
  });
  it("rounds half away from zero to the paisa", () => {
    expect(percentOf(10_000, 500)).toBe(500); // 5% of Rs 100
    expect(percentOf(333, 1_500)).toBe(50); // 49.95 → 50
    expect(percentOf(330, 1_500)).toBe(50); // 49.5 → 50
    expect(percentOf(329, 1_500)).toBe(49); // 49.35 → 49
    expect(percentOf(-330, 1_500)).toBe(-50);
  });
  it("handles large bills exactly", () => {
    expect(percentOf(900_000_000_000, 1)).toBe(90_000_000);
  });
});
