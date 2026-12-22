import { describe, expect, it } from "vitest";
import { nextSteps } from "./Orders";

describe("order steps", () => {
  it("delivery path goes new → confirmed → on the way → delivered", () => {
    expect(nextSteps("open")[0]).toBe("confirmed");
    expect(nextSteps("confirmed")[0]).toBe("dispatched");
    expect(nextSteps("dispatched")[0]).toBe("delivered");
  });
  it("pickup orders can still be marked delivered", () => {
    expect(nextSteps("fulfilled")).toEqual(["delivered"]);
  });
  it("finished orders have no steps", () => {
    expect(nextSteps("delivered")).toEqual([]);
    expect(nextSteps("cancelled")).toEqual([]);
  });
  it("cancelling is possible until delivered", () => {
    for (const s of ["open", "confirmed", "dispatched"] as const) expect(nextSteps(s)).toContain("cancelled");
  });
});
