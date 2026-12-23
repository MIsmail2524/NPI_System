import { describe, expect, it } from "vitest";
import { formatPaisa, formatPhone, parsePercent, parseRupees, rupeeText } from "./money";
import { quantityText } from "./OldBills";

describe("parseRupees", () => {
  it("parses whole and fractional rupees exactly", () => {
    expect(parseRupees("1234")).toBe(123400);
    expect(parseRupees("1,234.5")).toBe(123450);
    expect(parseRupees("0.05")).toBe(5);
    expect(parseRupees(" 10.10 ")).toBe(1010);
    // Values where float math would drift.
    expect(parseRupees("0.29")).toBe(29);
    expect(parseRupees("1.15")).toBe(115);
    expect(parseRupees("4.35")).toBe(435);
  });

  it("rejects invalid input", () => {
    for (const bad of ["", "-5", "1.234", "abc", "1e3", "12..3", "99999999999999"]) {
      expect(parseRupees(bad)).toBeNull();
    }
  });
});

describe("formatPaisa", () => {
  it("formats with grouping and sign", () => {
    expect(formatPaisa(123450)).toBe("Rs 1,234.50");
    expect(formatPaisa(-1500)).toBe("-Rs 15.00");
    expect(formatPaisa(5)).toBe("Rs 0.05");
    expect(formatPaisa(0)).toBe("Rs 0.00");
  });

  it("round-trips with parseRupees", () => {
    for (const p of [0, 1, 99, 100, 123456789]) {
      expect(parseRupees(formatPaisa(p).replace("Rs ", ""))).toBe(p);
    }
  });
});

describe("parsePercent", () => {
  it("converts to basis points", () => {
    expect(parsePercent("20")).toBe(2000);
    expect(parsePercent("2.5")).toBe(250);
    expect(parsePercent("abc")).toBeNull();
  });
});

describe("rupeeText", () => {
  it("formats for inputs and round-trips", () => {
    expect(rupeeText(123450)).toBe("1234.50");
    expect(rupeeText(5)).toBe("0.05");
    expect(rupeeText(null)).toBe("");
    for (const p of [0, 7, 99, 100, 123456789]) expect(parseRupees(rupeeText(p))).toBe(p);
  });
});


describe("formatPhone", () => {
  it("groups Pakistani mobile numbers", () => {
    expect(formatPhone("03001234567")).toBe("0300 1234567");
    expect(formatPhone("0300-1234567")).toBe("0300 1234567");
    expect(formatPhone("+923001234567")).toBe("+92 300 1234567");
  });
  it("leaves other numbers alone", () => {
    expect(formatPhone("021-34567890")).toBe("021-34567890");
    expect(formatPhone(null)).toBe("");
  });
});


describe("old bill quantities", () => {
  it("shows thousandths as plain numbers", () => {
    expect(quantityText(12000)).toBe("12");
    expect(quantityText(1500)).toBe("1.5");
    expect(quantityText(250)).toBe("0.25");
  });
});
