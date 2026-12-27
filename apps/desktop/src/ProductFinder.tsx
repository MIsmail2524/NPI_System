import { Name } from "./i18n";
import { KeyboardEvent, useEffect, useState } from "react";
import { api, Product } from "./api";
import { formatPaisa } from "./money";

/**
 * Find a product by barcode, name or code, optionally within a category.
 * Enter adds the highlighted match (or an exact barcode / item code).
 */
export function ProductFinder({
  onPick,
  label = "Scan barcode or search item",
  autoFocus,
  showPrice = true,
}: {
  onPick: (p: Product) => void;
  label?: string;
  autoFocus?: boolean;
  showPrice?: boolean;
}) {
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const [categories, setCategories] = useState<string[]>([]);
  const [matches, setMatches] = useState<Product[]>([]);
  const [highlight, setHighlight] = useState(0);

  useEffect(() => {
    api.productCategories().then(setCategories).catch(() => setCategories([]));
  }, []);

  useEffect(() => {
    if (!query.trim() && !category) {
      setMatches([]);
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      api
        .findProducts(query, category || null)
        .then((p) => {
          if (live) {
            setMatches(p.slice(0, 12));
            setHighlight(0);
          }
        })
        .catch(() => undefined);
    }, 120);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [query, category]);

  function pick(p: Product) {
    onPick(p);
    setQuery("");
    if (!category) setMatches([]);
  }

  async function onKey(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setHighlight((h) => Math.min(h + 1, Math.max(0, matches.length - 1)));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setHighlight((h) => Math.max(h - 1, 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const text = query.trim();
      const exact = text ? await api.productByCode(text).catch(() => null) : null;
      const p = exact ?? matches[highlight];
      if (p) pick(p);
    } else if (e.key === "Escape") {
      setQuery("");
    }
  }

  return (
    <div className="finder">
      <div className="finder-row">
        <label className="grow">
          {label}
          <input
            autoFocus={autoFocus}
            autoComplete="off"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => void onKey(e)}
            role="combobox"
            aria-expanded={matches.length > 0}
            aria-autocomplete="list"
          />
        </label>
        <label>
          Category
          <select value={category} onChange={(e) => setCategory(e.target.value)}>
            <option value="">All categories</option>
            {categories.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </select>
        </label>
      </div>
      {matches.length > 0 && (
        <ul className="finder-list" role="listbox" aria-label="Matching items">
          {matches.map((p, i) => (
            <li key={p.id} role="option" aria-selected={i === highlight}>
              <button type="button" className={i === highlight ? "hl" : ""} onClick={() => pick(p)}>
                <span>
                  <Name en={p.name} ur={p.name_ur} /> <small>{[p.code, p.category].filter(Boolean).join(" · ")}</small>
                </span>
                <span className="num">
                  {showPrice && <>{formatPaisa(p.retail_price)} </>}
                  <small className={p.stock <= 0 ? "owes" : ""}>
                    {p.stock} {p.base_unit} in stock
                  </small>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
