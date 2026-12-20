import { describe, expect, it } from "vitest";
import { cleanMoney, cleanWhole } from "./fields";

describe("input cleaning", () => {
  it("keeps only a valid rupee amount", () => {
    expect(cleanMoney("1,500")).toBe("1500");
    expect(cleanMoney("Rs 12a3.456")).toBe("123.45");
    expect(cleanMoney("1.2.3")).toBe("1.23");
    expect(cleanMoney("-50")).toBe("50");
    expect(cleanMoney("")).toBe("");
  });
  it("keeps only whole numbers for quantities", () => {
    expect(cleanWhole("12.5")).toBe("125");
    expect(cleanWhole("3 dz")).toBe("3");
    expect(cleanWhole("-2")).toBe("2");
  });
});
