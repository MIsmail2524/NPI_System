import { describe, expect, it } from "vitest";
import { allItems } from "./nav";
import { matchScreens } from "./Palette";

describe("find anything", () => {
  const items = allItems("owner");
  it("shows every screen before typing", () => {
    expect(matchScreens("", items).length).toBe(items.length);
  });
  it("puts screens whose name starts with the word first", () => {
    expect(matchScreens("sale", items)[0].id).toBe("sales");
    expect(matchScreens("new sale", items)[0].id).toBe("sale");
  });
  it("finds by hint and by key", () => {
    expect(matchScreens("udhaar", items).map((i) => i.id)).toContain("sale");
    expect(matchScreens("f7", items)[0].id).toBe("addRecovery");
  });
  it("only offers screens the role may use", () => {
    expect(matchScreens("staff", allItems("cashier")).map((i) => i.id)).not.toContain("staff");
  });
});
