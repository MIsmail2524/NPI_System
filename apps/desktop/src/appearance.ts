// How the app looks on this computer: light, dark or automatic (follows
// Windows), and text size. Saved per computer; works without storage.

export type Theme = "auto" | "light" | "dark";
export type TextSize = "normal" | "large" | "xlarge";

export const TEXT_SCALE: Record<TextSize, number> = { normal: 1, large: 1.15, xlarge: 1.3 };

const KEY = "retailos.appearance";

export type Appearance = { theme: Theme; text: TextSize };

export function loadAppearance(): Appearance {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const a = JSON.parse(raw) as Partial<Appearance>;
      return {
        theme: a.theme === "light" || a.theme === "dark" ? a.theme : "auto",
        text: a.text === "large" || a.text === "xlarge" ? a.text : "normal",
      };
    }
  } catch {
    // Unavailable storage: defaults.
  }
  return { theme: "auto", text: "normal" };
}

export function applyAppearance(a: Appearance) {
  const root = document.documentElement;
  if (a.theme === "auto") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", a.theme);
  root.style.setProperty("--text-scale", String(TEXT_SCALE[a.text]));
  root.dataset.text = a.text;
  try {
    localStorage.setItem(KEY, JSON.stringify(a));
  } catch {
    // Not saved; still applied for this session.
  }
}
