import { describe, expect, it } from "vitest";
import { shiftDay } from "./Reports";
import { sortRows } from "./table";

type R = { name: string; amount: number | null };
const rows: R[] = [
  { name: "item 10", amount: 500 },
  { name: "Item 2", amount: null },
  { name: "item 1", amount: 2000 },
];

describe("sortable tables", () => {
  it("sorts numbers both ways with empty values last", () => {
    expect(sortRows(rows, (r) => r.amount, "desc").map((r) => r.amount)).toEqual([2000, 500, null]);
    expect(sortRows(rows, (r) => r.amount, "asc").map((r) => r.amount)).toEqual([500, 2000, null]);
  });
  it("sorts words naturally, ignoring case (item 2 before item 10)", () => {
    expect(sortRows(rows, (r) => r.name, "asc").map((r) => r.name)).toEqual(["item 1", "Item 2", "item 10"]);
  });
  it("does not change the original list", () => {
    sortRows(rows, (r) => r.amount, "asc");
    expect(rows[0].name).toBe("item 10");
  });
});

describe("day report stepping", () => {
  it("moves across month and year ends", () => {
    expect(shiftDay("2027-01-01", -1)).toBe("2026-12-31");
    expect(shiftDay("2027-02-28", 1)).toBe("2027-03-01");
    expect(shiftDay("2028-02-28", 1)).toBe("2028-02-29");
  });
});
