import { useEffect, useRef, useState } from "react";
import { Appearance, applyAppearance, loadAppearance, TextSize, Theme } from "./appearance";
import { L, LANG_CHOICES, setLang, useLang } from "./i18n";

const THEMES: [Theme, string][] = [
  ["light", "Light"],
  ["dark", "Dark"],
  ["auto", "Automatic"],
];
const SIZES: [TextSize, string][] = [
  ["normal", "Normal"],
  ["large", "Large"],
  ["xlarge", "Extra large"],
];

/** Light or dark colours and text size, for this computer. */
export function DisplayControls() {
  const [a, setA] = useState<Appearance>(loadAppearance);
  const set = (next: Appearance) => {
    setA(next);
    applyAppearance(next);
  };
  const lang = useLang();
  return (
    <div className="display-controls">
      <div>
        <span className="control-label" id="lang-label">
          <L>Language</L> / زبان
        </span>
        <div className="segmented" role="radiogroup" aria-labelledby="lang-label">
          {LANG_CHOICES.map(([l, label]) => (
            <button key={l} type="button" role="radio" aria-checked={lang === l} className={lang === l ? "on" : ""} onClick={() => setLang(l)}>
              {label}
            </button>
          ))}
        </div>
      </div>
      <div>
        <span className="control-label" id="theme-label">
          <L>Colours</L>
        </span>
        <div className="segmented" role="radiogroup" aria-labelledby="theme-label">
          {THEMES.map(([t, label]) => (
            <button key={t} type="button" role="radio" aria-checked={a.theme === t} className={a.theme === t ? "on" : ""} onClick={() => set({ ...a, theme: t })}>
              {t === "light" ? "☀ " : t === "dark" ? "☾ " : ""}
              <L>{label}</L>
            </button>
          ))}
        </div>
      </div>
      <div>
        <span className="control-label" id="size-label">
          <L>Text size</L>
        </span>
        <div className="segmented" role="radiogroup" aria-labelledby="size-label">
          {SIZES.map(([s, label]) => (
            <button
              key={s}
              type="button"
              role="radio"
              aria-checked={a.text === s}
              className={a.text === s ? "on" : ""}
              style={{ fontSize: s === "normal" ? "0.9rem" : s === "large" ? "1.05rem" : "1.2rem" }}
              onClick={() => set({ ...a, text: s })}
            >
              <L>{label}</L>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

/** A small menu that closes on a click outside, on Esc, or when asked. */
export function useClosingMenu() {
  const ref = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    const close = (e: Event) => {
      const el = ref.current;
      if (!el?.open) return;
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !el.contains(e.target as Node)) el.open = false;
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", close);
    };
  }, []);
  return ref;
}

export function DisplayMenu() {
  const ref = useClosingMenu();
  return (
    <details className="user-menu display-menu" ref={ref}>
      <summary title="Colours and text size">
        <span aria-hidden="true">Aa</span> Display
      </summary>
      <div className="menu-pop wide-pop">
        <DisplayControls />
      </div>
    </details>
  );
}
