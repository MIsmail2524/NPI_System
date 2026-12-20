import { describe, expect, it } from "vitest";
import { allItems, menuFor, screenForKey } from "./nav";

const ids = (role: string) => allItems(role).map((i) => i.id);

describe("menu by role", () => {
  it("cashiers see counter work only", () => {
    const c = ids("cashier");
    expect(c).toEqual(expect.arrayContaining(["home", "sale", "sales", "addRecovery", "customers", "money", "reports"]));
    for (const hidden of ["insights", "marketing", "staff", "whatsapp", "purchases"]) expect(c).not.toContain(hidden);
  });
  it("agents see customers and recovery, not the counter", () => {
    const a = ids("agent");
    expect(a).toEqual(expect.arrayContaining(["home", "customers", "recovery", "products"]));
    for (const hidden of ["sale", "sales", "money", "stock", "purchases", "insights", "staff"]) expect(a).not.toContain(hidden);
  });
  it("only the owner manages WhatsApp", () => {
    expect(ids("owner")).toContain("whatsapp");
    expect(ids("manager")).not.toContain("whatsapp");
  });
  it("an unknown role sees only Home", () => {
    expect(ids("hacker")).toEqual(["home"]);
    expect(menuFor("hacker")).toEqual([]);
  });
});

describe("function keys", () => {
  it("open screens the role may use", () => {
    expect(screenForKey("cashier", { key: "F2", altKey: false })).toBe("sale");
    expect(screenForKey("cashier", { key: "F7", altKey: false })).toBe("addRecovery");
    expect(screenForKey("cashier", { key: "h", altKey: true })).toBe("home");
  });
  it("do nothing for screens the role may not use", () => {
    expect(screenForKey("agent", { key: "F2", altKey: false })).toBeNull();
    expect(screenForKey("agent", { key: "F8", altKey: false })).toBeNull();
    expect(screenForKey("cashier", { key: "F12", altKey: false })).toBeNull();
  });
  it("every key is used once", () => {
    const keys = allItems("owner").map((i) => i.key).filter(Boolean);
    expect(new Set(keys).size).toBe(keys.length);
  });
});
