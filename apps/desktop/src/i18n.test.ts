import { describe, expect, it } from "vitest";
import { t, UR, urdu } from "./i18n";
import { GROUPS, HOME } from "./nav";
import { matchScreens } from "./Palette";

describe("language", () => {
  it("English, Urdu or both", () => {
    expect(t("New sale", "en")).toBe("New sale");
    expect(t("New sale", "ur")).toBe("نئی فروخت");
    expect(t("New sale", "both")).toBe("New sale · نئی فروخت");
  });
  it("falls back to English for words not in the dictionary", () => {
    expect(t("Zebra crossing", "ur")).toBe("Zebra crossing");
    expect(t("Zebra crossing", "both")).toBe("Zebra crossing");
  });
  it("every menu group, screen and hint has Urdu", () => {
    const missing: string[] = [];
    for (const text of [HOME.label, HOME.hint, ...GROUPS.flatMap((g) => [g.label, ...g.items.flatMap((i) => [i.label, i.hint])])]) {
      if (!urdu(text)) missing.push(text);
    }
    expect(missing).toEqual([]);
  });
  it("no empty translations", () => {
    expect(Object.entries(UR).filter(([, v]) => !v.trim())).toEqual([]);
  });
  it("Ctrl+K finds screens by Urdu words", () => {
    const items = GROUPS.flatMap((g) => g.items);
    expect(matchScreens("فروخت", items).map((i) => i.id)).toContain("sale");
    expect(matchScreens("کوٹیشن", items).map((i) => i.id)).toContain("quotes");
  });
});

describe("Urdu names", () => {
  it("shows the name for the chosen language", async () => {
    const { nameText } = await import("./i18n");
    expect(nameText("Hamza Traders", "حمزہ ٹریڈرز", "en")).toBe("Hamza Traders");
    expect(nameText("Hamza Traders", "حمزہ ٹریڈرز", "ur")).toBe("حمزہ ٹریڈرز");
    expect(nameText("Hamza Traders", "حمزہ ٹریڈرز", "both")).toBe("Hamza Traders · حمزہ ٹریڈرز");
    // No Urdu name: English in every mode.
    expect(nameText("Usman", null, "ur")).toBe("Usman");
    expect(nameText("Usman", "  ", "both")).toBe("Usman");
  });
});
