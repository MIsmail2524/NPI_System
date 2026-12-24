import { describe, expect, it } from "vitest";
import type { MessageLog } from "./api";
import { countCash, varianceText } from "./cash";
import { previewParams } from "./Marketing";
import { filterLog, templateName } from "./Messages";
import { formatPaisa } from "./money";
import { rangeFor, toTsv } from "./table";

describe("day-end cash count", () => {
  it("adds notes and coins in paisa", () => {
    expect(countCash({ 500000: "2", 100000: "3", 1000: "4", 100: "7" })).toBe(1_000_000 + 300_000 + 4_000 + 700);
  });
  it("ignores empty, negative and fractional pieces", () => {
    expect(countCash({ 500000: "", 100000: "-1", 50000: "1.5", 10000: "abc" })).toBe(0);
    expect(countCash({})).toBe(0);
  });
  it("says short, extra or exact", () => {
    expect(varianceText(900, 1000, formatPaisa)).toBe(`${formatPaisa(100)} short`);
    expect(varianceText(1100, 1000, formatPaisa)).toBe(`${formatPaisa(100)} extra`);
    expect(varianceText(1000, 1000, formatPaisa)).toBe("Matches exactly");
  });
});

describe("copy for Excel", () => {
  it("joins cells with tabs and keeps one row per line", () => {
    expect(toTsv(["A", "B"], [[1, "x\ty"], [null, "two\nlines"]])).toBe("A\tB\n1\tx y\n\ttwo lines");
  });
});

describe("quick date ranges", () => {
  const now = new Date(2027, 0, 15, 10);
  it("covers today, a week, 30 days and the month so far", () => {
    expect(rangeFor("today", now)).toEqual({ from: "2027-01-15", to: "2027-01-15" });
    expect(rangeFor("7d", now)).toEqual({ from: "2027-01-09", to: "2027-01-15" });
    expect(rangeFor("30d", now)).toEqual({ from: "2026-12-17", to: "2027-01-15" });
    expect(rangeFor("month", now)).toEqual({ from: "2027-01-01", to: "2027-01-15" });
  });
});

describe("message log", () => {
  const m = (id: string, template: string, status: string, recipient = "+923001234567", last_error: string | null = null): MessageLog => ({
    id,
    event: "x",
    recipient,
    template,
    status,
    attempts: 1,
    last_error,
    created_at: "2027-01-15T10:00:00Z",
  });
  const log = [m("1", "order_dispatched", "sent"), m("2", "payment_reminder", "failed", "+923339876543", "number not on WhatsApp"), m("3", "new_arrival", "queued")];

  it("names templates in plain words", () => {
    expect(templateName("order_dispatched")).toBe("Order on the way");
    expect(templateName("new_arrival")).toBe("new arrival");
  });
  it("filters by status", () => {
    expect(filterLog(log, "failed", "").map((x) => x.id)).toEqual(["2"]);
    expect(filterLog(log, "sent", "").map((x) => x.id)).toEqual(["1"]);
    expect(filterLog(log, "queued", "").map((x) => x.id)).toEqual(["3"]);
    expect(filterLog(log, "all", "")).toHaveLength(3);
  });
  it("searches names, phone digits and errors", () => {
    expect(filterLog(log, "all", "on the way").map((x) => x.id)).toEqual(["1"]);
    expect(filterLog(log, "all", "0333 987").map((x) => x.id)).toEqual(["2"]);
    expect(filterLog(log, "all", "not on whatsapp").map((x) => x.id)).toEqual(["2"]);
  });
});

describe("campaign preview", () => {
  it("fills the customer's name and drops empty blanks", () => {
    expect(previewParams("{name}, 10% off,  , paints", "Ali")).toEqual(["Ali", "10% off", "paints"]);
  });
});
