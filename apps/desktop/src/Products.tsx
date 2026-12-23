import { FormEvent, useEffect, useState } from "react";
import { api, Product } from "./api";
import { FormDialog, MoneyInput, QtyStepper } from "./fields";
import { friendly, useToast } from "./toast";
import { formatPaisa, parseRupees, rupeeText } from "./money";

export const NIL = "00000000-0000-0000-0000-000000000000";

type Draft = {
  id: string;
  name: string;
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

export function Products({ refreshKey, onChanged, initialQuery }: { refreshKey: number; onChanged: () => void; initialQuery?: string }) {
  const [query, setQuery] = useState(initialQuery ?? "");
  const [category, setCategory] = useState("");
  const [categories, setCategories] = useState<string[]>([]);
  const [rows, setRows] = useState<Product[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [adjusting, setAdjusting] = useState<Product | null>(null);
  const toast = useToast();

  useEffect(() => {
    api.findProducts(query, category || null).then(setRows).catch((e) => setMessage(String(e)));
  }, [query, category, refreshKey]);
  useEffect(() => {
    api.productCategories().then(setCategories).catch(() => setCategories([]));
  }, [refreshKey]);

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
      await api.saveProduct({
        id: draft.id,
        name: draft.name,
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
      setMessage(`Saved ${draft.name}.`);
      setDraft(null);
      onChanged();
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <section className="split">
      <div className="list-pane">
        <div className="toolbar">
          <input autoFocus type="search" placeholder="Search name, code or category" aria-label="Search products"
            value={query} onChange={(e) => setQuery(e.target.value)} />
          <button onClick={() => setDraft({ ...empty })}>+ New</button>
        </div>
        <select aria-label="Category" className="category-filter" value={category} onChange={(e) => setCategory(e.target.value)}>
          <option value="">All categories</option>
          {categories.map((c) => (
            <option key={c} value={c}>
              {c}
            </option>
          ))}
        </select>
        {message && <p role="status">{message}</p>}
        <ul className="list">
          {rows.map((p) => (
            <li key={p.id}>
              <button onClick={() => setDraft(fromProduct(p))}>
                <span>
                  <strong>{p.name}</strong>
                  <small>{[p.code, p.category].filter(Boolean).join(" · ")}</small>
                </span>
                <span>
                  {formatPaisa(p.retail_price)}
                  <small className={p.stock <= 0 ? "owes" : ""}>{p.stock} {p.base_unit}</small>
                </span>
              </button>
            </li>
          ))}
          {rows.length === 0 && <li className="empty">No products. Add one or import from Candela.</li>}
        </ul>
      </div>
      <div className="detail-pane">
        {draft && (
          <form className="card" onSubmit={save}>
            <h2>{draft.id === NIL ? "New product" : "Edit product"}</h2>
            <div className="grid">
              <label>Name<input required value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} /></label>
              <label>Item code<input value={draft.code} onChange={(e) => setDraft({ ...draft, code: e.target.value })} /></label>
              <label>Extra barcodes (comma separated)<input value={draft.barcodes} onChange={(e) => setDraft({ ...draft, barcodes: e.target.value })} /></label>
              <label>Category<input value={draft.category} onChange={(e) => setDraft({ ...draft, category: e.target.value })} /></label>
              <label>Unit<input value={draft.base_unit} onChange={(e) => setDraft({ ...draft, base_unit: e.target.value })} /></label>
              <label>Retail price<MoneyInput value={draft.retail} onChange={(v) => setDraft({ ...draft, retail: v })} /></label>
              <label>Wholesale price<MoneyInput value={draft.wholesale} onChange={(v) => setDraft({ ...draft, wholesale: v })} /></label>
              <label>Cost price<MoneyInput value={draft.cost} onChange={(v) => setDraft({ ...draft, cost: v })} /></label>
              <label>Pack name (e.g. dz, box)<input value={draft.packName} onChange={(e) => setDraft({ ...draft, packName: e.target.value })} /></label>
              <label>Pieces per pack<input inputMode="numeric" value={draft.packFactor} onChange={(e) => setDraft({ ...draft, packFactor: e.target.value })} /></label>
              <label>Reorder level ({draft.base_unit || "pc"}, blank = unchanged)<input inputMode="numeric" value={draft.reorder} onChange={(e) => setDraft({ ...draft, reorder: e.target.value })} /></label>
            </div>
            <label className="check">
              <input type="checkbox" checked={draft.active} onChange={(e) => setDraft({ ...draft, active: e.target.checked })} /> Active
            </label>
            <div className="actions">
              <button type="submit">Save</button>
              {draft.id !== NIL && (
                <button type="button" className="secondary" onClick={() => setAdjusting(rows.find((r) => r.id === draft.id) ?? null)}>
                  Change stock…
                </button>
              )}
              <button type="button" className="secondary" onClick={() => setDraft(null)}>Cancel</button>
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
