import { L, Name } from "./i18n";
import { FormEvent, useEffect, useMemo, useState } from "react";
import { api, Product } from "./api";
import { FormDialog, MoneyInput, QtyStepper } from "./fields";
import { friendly, useToast } from "./toast";
import { formatPaisa, parseRupees, rupeeText } from "./money";
import { bpsText, markup, priceWithMarkup } from "./pricing";

export const NIL = "00000000-0000-0000-0000-000000000000";

type Draft = {
  id: string;
  name: string;
  nameUr: string;
  code: string;
  barcodes: string;
  category: string;
  base_unit: string;
  retail: string;
  wholesale: string;
  cost: string;
  packName: string;
  packFactor: string;
  /** Blank keeps the level already saved. */
  reorder: string;
  active: boolean;
};

const empty: Draft = {
  id: NIL,
  name: "",
  nameUr: "",
  code: "",
  barcodes: "",
  category: "",
  base_unit: "pc",
  retail: "",
  wholesale: "",
  cost: "",
  packName: "",
  packFactor: "",
  reorder: "",
  active: true,
};

const rupees = rupeeText;

function fromProduct(p: Product): Draft {
  return {
    id: p.id,
    name: p.name,
    nameUr: p.name_ur ?? "",
    code: p.code ?? "",
    barcodes: "",
    category: p.category ?? "",
    base_unit: p.base_unit,
    retail: rupees(p.retail_price),
    wholesale: rupees(p.wholesale_price),
    cost: rupees(p.cost_price),
    packName: p.pack_units[0]?.name ?? "",
    packFactor: p.pack_units[0] ? String(p.pack_units[0].factor) : "",
    reorder: "",
    active: p.active,
  };
}

export type StockFilter = "all" | "in" | "low" | "out";
export type ProductSort = "name" | "price" | "stock";

/** Products for a stock chip, in the order chosen. "Low" means 1–5 left. */
export function arrangeProducts(rows: Product[], filter: StockFilter, sort: ProductSort): Product[] {
  const kept = rows.filter((p) =>
    filter === "in" ? p.stock > 0 : filter === "out" ? p.stock <= 0 : filter === "low" ? p.stock > 0 && p.stock <= LOW : true,
  );
  if (sort === "price") return [...kept].sort((a, b) => b.retail_price - a.retail_price);
  if (sort === "stock") return [...kept].sort((a, b) => a.stock - b.stock);
  return kept;
}
const LOW = 5;

const sameDraft = (a: Draft, b: Draft) => (Object.keys(a) as (keyof Draft)[]).every((k) => a[k] === b[k]);

export function Products({ refreshKey, onChanged, initialQuery }: { refreshKey: number; onChanged: () => void; initialQuery?: string }) {
  const [query, setQuery] = useState(initialQuery ?? "");
  const [category, setCategory] = useState("");
  const [categories, setCategories] = useState<string[]>([]);
  const [rows, setRows] = useState<Product[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [original, setOriginal] = useState<Draft | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [adjusting, setAdjusting] = useState<Product | null>(null);
  const [stockFilter, setStockFilter] = useState<StockFilter>("all");
  const [sort, setSort] = useState<ProductSort>("name");
  const [active, setActive] = useState(-1);
  const [savedId, setSavedId] = useState<string | null>(null);
  const toast = useToast();

  useEffect(() => {
    api.findProducts(query, category || null).then(setRows).catch((e) => setMessage(friendly(e)));
  }, [query, category, refreshKey]);
  useEffect(() => {
    api.productCategories().then(setCategories).catch(() => setCategories([]));
  }, [refreshKey]);
  useEffect(() => setActive(-1), [query, category, stockFilter, sort]);

  const shown = useMemo(() => arrangeProducts(rows, stockFilter, sort), [rows, stockFilter, sort]);
  const counts = useMemo(
    () => ({ all: rows.length, in: arrangeProducts(rows, "in", "name").length, low: arrangeProducts(rows, "low", "name").length, out: arrangeProducts(rows, "out", "name").length }),
    [rows],
  );
  const dirty = draft !== null && original !== null && !sameDraft(draft, original);

  function open(d: Draft) {
    setDraft(d);
    setOriginal(d);
    setMessage(null);
  }

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!draft) return;
    const retail = parseRupees(draft.retail);
    const wholesale = draft.wholesale.trim() ? parseRupees(draft.wholesale) : null;
    const cost = draft.cost.trim() ? parseRupees(draft.cost) : null;
    const factor = draft.packFactor.trim() ? Number(draft.packFactor) : null;
    if (retail === null || (draft.wholesale.trim() && wholesale === null) || (draft.cost.trim() && cost === null)) {
      return setMessage("Prices must be amounts like 150 or 150.50.");
    }
    const reorder = draft.reorder.trim() ? Number(draft.reorder) : null;
    if (reorder !== null && (!Number.isInteger(reorder) || reorder < 0)) {
      return setMessage("Reorder level must be a whole number (0 turns alerts off).");
    }
    if (factor !== null && (!Number.isInteger(factor) || factor < 2)) {
      return setMessage("Pack size must be a whole number of at least 2.");
    }
    try {
      const id = await api.saveProduct({
        id: draft.id,
        name: draft.name,
        // Sent even when empty, so clearing the Urdu name reaches other devices.
        name_ur: draft.nameUr.trim(),
        code: draft.code.trim() || null,
        barcodes: draft.barcodes.split(",").map((b) => b.trim()).filter(Boolean),
        category: draft.category.trim() || null,
        base_unit: draft.base_unit.trim() || "pc",
        retail_price: retail,
        wholesale_price: wholesale,
        cost_price: cost,
        pack_units: factor ? [{ name: draft.packName.trim() || `pack of ${factor}`, factor, price: null }] : [],
        active: draft.active,
        reorder_level: reorder,
      });
      toast("ok", `Saved ${draft.name}.`);
      setMessage(null);
      setSavedId(typeof id === "string" ? id : draft.id);
      setTimeout(() => setSavedId(null), 1600);
      setDraft(null);
      setOriginal(null);
      onChanged();
    } catch (err) {
      setMessage(friendly(err));
    }
  }

  const retailP = draft ? parseRupees(draft.retail) : null;
  const wholesaleP = draft && draft.wholesale.trim() ? parseRupees(draft.wholesale) : null;
  const costP = draft && draft.cost.trim() ? parseRupees(draft.cost) : null;
  const packN = draft ? Number(draft.packFactor) : 0;

  return (
    <section className="split">
      <div className="list-pane">
        <div className="toolbar">
          <input
            autoFocus
            type="search"
            placeholder="Search name, code or category"
            aria-label="Search products"
            aria-controls="productList"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActive((a) => Math.min(shown.length - 1, a + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActive((a) => Math.max(0, a - 1));
              } else if (e.key === "Enter" && shown[Math.max(0, active)]) {
                e.preventDefault();
                open(fromProduct(shown[Math.max(0, active)]));
              }
            }}
          />
          <button onClick={() => open({ ...empty })}>+ New</button>
        </div>
        <div className="product-filters">
          <select aria-label="Category" className="category-filter" value={category} onChange={(e) => setCategory(e.target.value)}>
            <option value="">All categories</option>
            {categories.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </select>
          <select aria-label="Sort by" value={sort} onChange={(e) => setSort(e.target.value as ProductSort)}>
            <option value="name">A–Z</option>
            <option value="price">Price, highest first</option>
            <option value="stock">Stock, lowest first</option>
          </select>
        </div>
        <div className="chips" role="group" aria-label="Stock">
          {(
            [
              ["all", "All"],
              ["in", "In stock"],
              ["low", `Low (≤${LOW})`],
              ["out", "Out"],
            ] as const
          ).map(([k, label]) => (
            <button key={k} type="button" className={`chip ${stockFilter === k ? "on" : ""} ${k === "out" && counts.out > 0 ? "warn" : ""}`} aria-pressed={stockFilter === k} onClick={() => setStockFilter(k)}>
              {label} <span className="chip-count">{counts[k]}</span>
            </button>
          ))}
        </div>
        {message && <p role="status">{message}</p>}
        <ul className="list" id="productList">
          {shown.map((p, i) => {
            const level = p.stock <= 0 ? "out" : p.stock <= LOW ? "low" : "ok";
            return (
              <li key={p.id} className={`${i === active ? "kbd-active" : ""} ${savedId === p.id ? "just-saved" : ""} ${draft?.id === p.id ? "open" : ""}`}>
                <button onClick={() => open(fromProduct(p))} aria-current={draft?.id === p.id ? "true" : undefined}>
                  <span>
                    <strong>
                      <Name en={p.name} ur={p.name_ur} />
                    </strong>
                    <small>{[p.code, p.category, p.active ? "" : "inactive"].filter(Boolean).join(" · ")}</small>
                  </span>
                  <span>
                    {formatPaisa(p.retail_price)}
                    <small className={`stock-badge ${level}`}>
                      {p.stock} {p.base_unit}
                    </small>
                  </span>
                </button>
              </li>
            );
          })}
          {shown.length === 0 && <li className="empty">{rows.length ? "Nothing in this filter." : "No products. Add one or import from Candela."}</li>}
        </ul>
      </div>
      <div className="detail-pane">
        {!draft && (
          <div className="empty-cart">
            <p>Choose a product to edit, or press <strong>+ New</strong>.</p>
            <p className="hint small">Tip: type in the search, then ↑ ↓ and Enter.</p>
          </div>
        )}
        {draft && (
          <form
            className="card product-form"
            onSubmit={save}
            onKeyDown={(e) => {
              if (e.key === "Escape" && !dirty) setDraft(null);
            }}
          >
            <div className="card-head">
              <h2>{draft.id === NIL ? "New product" : "Edit product"}</h2>
              {dirty && <span className="dirty-pill">Unsaved changes</span>}
            </div>
            <div className="grid">
              <label>Name<input required value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} /></label>
              <label>
                <L>Name in Urdu</L>
                <input lang="ur" dir="rtl" maxLength={200} placeholder="مثلاً دروازے کا قبضہ" value={draft.nameUr} onChange={(e) => setDraft({ ...draft, nameUr: e.target.value })} />
              </label>
              <label>Item code<input value={draft.code} onChange={(e) => setDraft({ ...draft, code: e.target.value })} /></label>
              <label>Extra barcodes (comma separated)<input value={draft.barcodes} onChange={(e) => setDraft({ ...draft, barcodes: e.target.value })} /></label>
              <label>
                Category
                <input list="productCategories" value={draft.category} onChange={(e) => setDraft({ ...draft, category: e.target.value })} />
                <datalist id="productCategories">
                  {categories.map((c) => (
                    <option key={c} value={c} />
                  ))}
                </datalist>
              </label>
              <label>Unit<input value={draft.base_unit} onChange={(e) => setDraft({ ...draft, base_unit: e.target.value })} /></label>
              <label>Cost price<MoneyInput value={draft.cost} onChange={(v) => setDraft({ ...draft, cost: v })} /></label>
              <label>Retail price<MoneyInput value={draft.retail} onChange={(v) => setDraft({ ...draft, retail: v })} /></label>
              <label>Wholesale price<MoneyInput value={draft.wholesale} onChange={(v) => setDraft({ ...draft, wholesale: v })} /></label>
            </div>
            {costP !== null && costP > 0 && (
              <div className="price-help">
                <span>Retail from cost +</span>
                {[10, 15, 20, 25, 30].map((pct) => (
                  <button key={pct} type="button" className="chip" onClick={() => setDraft({ ...draft, retail: rupeeText(priceWithMarkup(costP, pct)) })}>
                    {pct}%
                  </button>
                ))}
              </div>
            )}
            <div className="margins" aria-live="polite">
              {[
                ["Retail", retailP],
                ["Wholesale", wholesaleP],
              ].map(([label, price]) => {
                const m = markup(price as number | null, costP);
                if (!m) return null;
                return (
                  <span key={label as string} className={m.profit < 0 ? "owes" : m.bps < 500 ? "warn-text" : "ok"}>
                    {label}: {m.profit < 0 ? "loss" : "profit"} {formatPaisa(Math.abs(m.profit))} per {draft.base_unit || "pc"} ({bpsText(m.bps)} on cost)
                  </span>
                );
              })}
              {wholesaleP !== null && retailP !== null && wholesaleP > retailP && <span className="owes">Wholesale is higher than retail.</span>}
            </div>
            <div className="grid">
              <label>Pack name (e.g. dz, box)<input value={draft.packName} onChange={(e) => setDraft({ ...draft, packName: e.target.value })} /></label>
              <label>Pieces per pack<input inputMode="numeric" value={draft.packFactor} onChange={(e) => setDraft({ ...draft, packFactor: e.target.value })} /></label>
              <label>Reorder level ({draft.base_unit || "pc"}, blank = unchanged)<input inputMode="numeric" value={draft.reorder} onChange={(e) => setDraft({ ...draft, reorder: e.target.value })} /></label>
            </div>
            {Number.isInteger(packN) && packN >= 2 && retailP !== null && (
              <p className="hint">
                1 {draft.packName || "pack"} = {packN} {draft.base_unit || "pc"} = <strong>{formatPaisa(retailP * packN)}</strong> retail
                {wholesaleP !== null && <> · {formatPaisa(wholesaleP * packN)} wholesale</>}
              </p>
            )}
            <label className="check">
              <input type="checkbox" checked={draft.active} onChange={(e) => setDraft({ ...draft, active: e.target.checked })} /> Active (shown on bills and the website)
            </label>
            <div className="actions">
              <button type="submit">Save</button>
              {draft.id !== NIL && (
                <button type="button" className="secondary" onClick={() => setAdjusting(rows.find((r) => r.id === draft.id) ?? null)}>
                  Change stock…
                </button>
              )}
              {draft.id !== NIL && (
                <button
                  type="button"
                  className="secondary"
                  title="Start a new product with these details, e.g. the next size"
                  onClick={() => {
                    setDraft({ ...draft, id: NIL, name: `${draft.name} (copy)`, code: "", barcodes: "" });
                    setOriginal({ ...empty });
                  }}
                >
                  Copy as new
                </button>
              )}
              <button type="button" className="secondary" onClick={() => setDraft(null)}>
                {dirty ? "Discard changes" : "Close"}
              </button>
            </div>
          </form>
        )}
      </div>
      {adjusting && (
        <AdjustDialog
          product={adjusting}
          onCancel={() => setAdjusting(null)}
          onSaved={(text) => {
            setAdjusting(null);
            toast("ok", text);
            onChanged();
          }}
        />
      )}
    </section>
  );
}

const REASONS = [
  { id: "count", label: "Counted: the real stock is different", sign: 0 },
  { id: "damage", label: "Damaged, lost or expired (stock goes down)", sign: -1 },
  { id: "opening", label: "Opening stock (first count)", sign: 1 },
  { id: "return", label: "Returned to stock", sign: 1 },
] as const;

/** Change stock by hand, with a reason chosen from a list. */
function AdjustDialog({ product, onSaved, onCancel }: { product: Product; onSaved: (text: string) => void; onCancel: () => void }) {
  const [reason, setReason] = useState<(typeof REASONS)[number]["id"]>(product.stock === 0 ? "opening" : "count");
  const [direction, setDirection] = useState<1 | -1>(-1);
  const [qty, setQty] = useState("1");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const sign = REASONS.find((r) => r.id === reason)?.sign || direction;
  const n = Number(qty) || 0;
  const after = product.stock + sign * n;
  return (
    <FormDialog
      title={`Change stock: ${product.name}`}
      submitLabel="Save change"
      busy={busy}
      error={error}
      onCancel={onCancel}
      onSubmit={() => {
        if (n <= 0) return setError("Quantity must be 1 or more");
        setBusy(true);
        api
          .adjustStock(product.id, sign * n, reason, null)
          .then(() => onSaved(`${product.name}: stock ${sign > 0 ? "+" : "−"}${n}, now ${after} ${product.base_unit}.`))
          .catch((e) => {
            setError(friendly(e));
            setBusy(false);
          });
      }}
    >
      <p>
        In stock now: <strong>{product.stock} {product.base_unit}</strong>
      </p>
      <fieldset className="choices">
        <legend>Why?</legend>
        {REASONS.map((r) => (
          <label key={r.id} className="check">
            <input type="radio" name="reason" checked={reason === r.id} onChange={() => setReason(r.id)} /> {r.label}
          </label>
        ))}
      </fieldset>
      {reason === "count" && (
        <div className="segmented" role="radiogroup" aria-label="More or less than the system">
          <button type="button" role="radio" aria-checked={direction === 1} className={direction === 1 ? "on" : ""} onClick={() => setDirection(1)}>
            + More than shown
          </button>
          <button type="button" role="radio" aria-checked={direction === -1} className={direction === -1 ? "on" : ""} onClick={() => setDirection(-1)}>
            − Less than shown
          </button>
        </div>
      )}
      <label className="amount-label">
        How many {product.base_unit}?
        <QtyStepper label="quantity" value={qty} onChange={setQty} />
      </label>
      <p className={after < 0 ? "error" : "hint"}>
        Stock after: <strong>{after} {product.base_unit}</strong>
        {after < 0 && " (below zero: check the number)"}
      </p>
    </FormDialog>
  );
}
