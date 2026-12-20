import { describe, expect, it } from "vitest";
import { splitPayment } from "./billMath";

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
