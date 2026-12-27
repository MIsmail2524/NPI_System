import { useEffect, useMemo, useRef, useState } from "react";
import { api, Customer, Product } from "./api";
import { useDialogFocus } from "./fields";
import { formatPaisa, formatPhone } from "./money";
import { NavItem, Screen } from "./nav";
import { nameText, t, urdu } from "./i18n";

export type PaletteChoice =
  | { kind: "screen"; screen: Screen }
  | { kind: "customer"; id: string }
  | { kind: "product"; query: string }
  | { kind: "sync" };

type Row = { key: string; group: string; title: string; detail: string; choice: PaletteChoice };

/** Screens whose name, hint or key match every word typed, best first. */
export function matchScreens(query: string, items: NavItem[]): NavItem[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return items;
  return items
    .map((i) => {
      // Urdu words find screens too ("فروخت" → New sale).
      const hay = `${i.label} ${i.hint} ${i.key ?? ""} ${urdu(i.label) ?? ""} ${urdu(i.hint) ?? ""}`.toLowerCase();
      if (!words.every((w) => hay.includes(w))) return null;
      const label = i.label.toLowerCase();
      const score = label.startsWith(words[0]) ? 0 : label.includes(words[0]) ? 1 : 2;
      return { i, score };
    })
    .filter((x): x is { i: NavItem; score: number } => x !== null)
    .sort((a, b) => a.score - b.score)
    .map((x) => x.i);
}

/** Ctrl+K: go to any screen, find any customer or product, sync now. */
export function Palette({ items, onChoose, onClose }: { items: NavItem[]; onChoose: (c: PaletteChoice) => void; onClose: () => void }) {
  const box = useDialogFocus<HTMLDivElement>();
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [customers, setCustomers] = useState<Customer[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [active, setActive] = useState(0);

  useEffect(() => input.current?.focus(), []);
  useEffect(() => {
    const q = query.trim();
    if (q.length < 2) {
      setCustomers([]);
      setProducts([]);
      return;
    }
    let stale = false;
    const t = setTimeout(() => {
      api.searchCustomers(q).then((r) => !stale && setCustomers(r.slice(0, 5))).catch(() => undefined);
      api.searchProducts(q).then((r) => !stale && setProducts(r.slice(0, 5))).catch(() => undefined);
    }, 120);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [query]);

  const rows = useMemo<Row[]>(() => {
    const screens = matchScreens(query, items).slice(0, query ? 5 : 8);
    const out: Row[] = screens.map((s) => ({ key: `s-${s.id}`, group: "Go to", title: t(s.label), detail: s.key ? `${t(s.hint)} · ${s.key}` : t(s.hint), choice: { kind: "screen", screen: s.id } }));
    if (!query || "sync send update".includes(query.toLowerCase().trim())) {
      out.push({ key: "sync", group: "Do", title: "Sync now", detail: "Send and fetch changes · F5", choice: { kind: "sync" } });
    }
    for (const c of customers) {
      out.push({
        key: `c-${c.id}`,
        group: "Customers",
        title: nameText(c.name, c.name_ur),
        detail: [c.phone ? formatPhone(c.phone) : "", c.area ?? "", c.balance > 0 ? `owes ${formatPaisa(c.balance)}` : c.balance < 0 ? `advance ${formatPaisa(-c.balance)}` : "clear"].filter(Boolean).join(" · "),
        choice: { kind: "customer", id: c.id },
      });
    }
    for (const p of products) {
      out.push({
        key: `p-${p.id}`,
        group: "Products",
        title: nameText(p.name, p.name_ur),
        detail: [p.code ?? "", formatPaisa(p.retail_price), `${p.stock} ${p.base_unit} in stock`].filter(Boolean).join(" · "),
        choice: { kind: "product", query: p.code ?? p.name },
      });
    }
    return out;
  }, [query, items, customers, products]);

  useEffect(() => setActive(0), [query]);
  const pick = (r: Row | undefined) => {
    if (!r) return;
    onChoose(r.choice);
  };

  return (
    <div ref={box} className="overlay palette-overlay" role="dialog" aria-modal="true" aria-label="Find anything" onClick={onClose}>
      <div className="palette" onClick={(e) => e.stopPropagation()}>
        <input
          ref={input}
          type="search"
          className="palette-input"
          placeholder="Type a screen, customer, phone or product…"
          aria-label="Find anything"
          aria-controls="paletteList"
          aria-activedescendant={rows[active] ? `pal-${rows[active].key}` : undefined}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(rows.length - 1, a + 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(0, a - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              pick(rows[active]);
            } else if (e.key === "Escape") {
              onClose();
            }
          }}
        />
        <ul className="palette-list" id="paletteList" role="listbox" aria-label="Results">
          {rows.map((r, i) => (
            <li key={r.key} id={`pal-${r.key}`} role="option" aria-selected={i === active} className={i === active ? "on" : ""} onMouseEnter={() => setActive(i)} onClick={() => pick(r)}>
              {(i === 0 || rows[i - 1].group !== r.group) && <span className="palette-group">{r.group}</span>}
              <b>{r.title}</b>
              <small>{r.detail}</small>
            </li>
          ))}
          {rows.length === 0 && <li className="palette-empty">Nothing found. Try a name, phone number or item code.</li>}
        </ul>
        <p className="palette-keys">
          <kbd>↑</kbd> <kbd>↓</kbd> choose · <kbd>Enter</kbd> open · <kbd>Esc</kbd> close
        </p>
      </div>
    </div>
  );
}
