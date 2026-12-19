import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, Product, StockLine } from "./api";
import { NIL } from "./Products";

const KINDS: Record<string, string> = {
  sale: "Sale",
  purchase: "Purchase",
  adjustment: "Adjustment",
  opening: "Opening",
  stock_in: "Stock in",
  stock_out: "Stock out",
};

type Line = { product: Product; quantity: string; packs: boolean };

const today = () => new Date().toISOString().slice(0, 10);
const daysAgo = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString().slice(0, 10);

/** Goods received or sent out without an invoice, and the full stock register. */
export function Stock({ refreshKey, onChanged }: { refreshKey: number; onChanged: () => void }) {
  const [direction, setDirection] = useState<"in" | "out">("in");
  const [party, setParty] = useState("");
  const [reference, setReference] = useState("");
  const [note, setNote] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Product[]>([]);
  const [message, setMessage] = useState<string | null>(null);

  const [filterProduct, setFilterProduct] = useState("");
  const [items, setItems] = useState<[string, string][]>([]);
  const [kind, setKind] = useState("");
  const [from, setFrom] = useState(daysAgo(30));
  const [to, setTo] = useState(today());
  const [register, setRegister] = useState<StockLine[]>([]);
  const [registerError, setRegisterError] = useState<string | null>(null);

  useEffect(() => {
    if (!query.trim()) return setMatches([]);
    api.searchProducts(query).then((p) => setMatches(p.slice(0, 8))).catch(() => setMatches([]));
  }, [query]);

  const loadRegister = useCallback(() => {
    const params = new URLSearchParams({ from, to });
    if (filterProduct) params.set("product_id", filterProduct);
    if (kind) params.set("kind", kind);
    api
      .online<StockLine[]>("GET", `/v1/stock/movements?${params}`)
      .then((r) => {
        setRegister(r);
        setRegisterError(null);
        if (!filterProduct) setItems([...new Map(r.map((x) => [x.product_id, x.product_name])).entries()]);
      })
      .catch((e) => setRegisterError(`${e} The register needs an internet connection.`));
  }, [from, to, filterProduct, kind]);
  useEffect(loadRegister, [loadRegister, refreshKey]);

  async function scan(e: FormEvent) {
    e.preventDefault();
    const code = query.trim();
    if (!code) return;
    const p = (await api.productByCode(code).catch(() => null)) ?? matches[0];
    if (p) add(p);
  }

  function add(p: Product) {
    setLines((ls) => (ls.some((l) => l.product.id === p.id) ? ls : [...ls, { product: p, quantity: "1", packs: false }]));
    setQuery("");
    setMatches([]);
  }

  async function save() {
    const parsed = lines.map((l) => ({
      product_id: l.product.id,
      quantity: Number(l.quantity),
      unit_factor: l.packs && l.product.pack_units[0] ? l.product.pack_units[0].factor : 1,
    }));
    if (parsed.length === 0) return setMessage("Add at least one item.");
    if (parsed.some((l) => !Number.isInteger(l.quantity) || l.quantity <= 0)) {
      return setMessage("Quantities must be whole numbers above zero.");
    }
    if (!party.trim()) {
      return setMessage(direction === "in" ? "Who did the goods come from?" : "Who are the goods going to?");
    }
    try {
      await api.moveStock({ move_id: NIL, direction, lines: parsed, party, reference: reference || null, note: note || null });
      setMessage(`Recorded ${direction === "in" ? "stock in" : "stock out"} of ${parsed.length} item(s).`);
      setLines([]);
      setParty("");
      setReference("");
      setNote("");
      onChanged();
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <section className="reports">
      <div className="card wide">
        <h2>Stock in / out</h2>
        <p className="hint">
          For goods that arrive or leave without a supplier invoice or a bill: transfers, gate passes, samples, own use.
          Purchases and sales move stock on their own.
        </p>
        <div className="grid">
          <label>
            Direction
            <select value={direction} onChange={(e) => setDirection(e.target.value as "in" | "out")}>
              <option value="in">Stock coming in</option>
              <option value="out">Stock going out</option>
            </select>
          </label>
          <label>
            {direction === "in" ? "Received from" : "Sent to"}
            <input value={party} maxLength={200} onChange={(e) => setParty(e.target.value)} />
          </label>
          <label>
            Gate pass / bilty / note no.
            <input value={reference} maxLength={100} onChange={(e) => setReference(e.target.value)} />
          </label>
          <label>
            Note
            <input value={note} onChange={(e) => setNote(e.target.value)} />
          </label>
        </div>
        <form className="inline" onSubmit={scan}>
          <label>
            Scan barcode or search item
            <input value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
        </form>
        {matches.length > 0 && (
          <ul className="list">
            {matches.map((p) => (
              <li key={p.id}>
                <button type="button" onClick={() => add(p)}>
                  <span>{p.name}</span>
                  <small>
                    {p.stock} {p.base_unit} in stock
                  </small>
                </button>
              </li>
            ))}
          </ul>
        )}
        {lines.length > 0 && (
          <table>
            <thead>
              <tr>
                <th>Item</th>
                <th>Quantity</th>
                <th>Unit</th>
                <th>In stock</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {lines.map((l, i) => (
                <tr key={l.product.id}>
                  <td>{l.product.name}</td>
                  <td>
                    <input
                      aria-label={`Quantity of ${l.product.name}`}
                      inputMode="numeric"
                      value={l.quantity}
                      onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, quantity: e.target.value } : x)))}
                    />
                  </td>
                  <td>
                    <select
                      aria-label={`Unit of ${l.product.name}`}
                      value={l.packs ? "pack" : "base"}
                      onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, packs: e.target.value === "pack" } : x)))}
                    >
                      <option value="base">{l.product.base_unit}</option>
                      {l.product.pack_units[0] && (
                        <option value="pack">
                          {l.product.pack_units[0].name} ({l.product.pack_units[0].factor})
                        </option>
                      )}
                    </select>
                  </td>
                  <td>{l.product.stock}</td>
                  <td>
                    <button type="button" className="secondary" onClick={() => setLines(lines.filter((_, j) => j !== i))}>
                      Remove
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {message && <p role="status">{message}</p>}
        <div className="actions">
          <button onClick={() => void save()}>Save {direction === "in" ? "stock in" : "stock out"}</button>
        </div>
      </div>

      <div className="card wide">
        <h2>Stock register</h2>
        <div className="grid">
          <label>
            From
            <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label>
            To
            <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
          </label>
          <label>
            Type
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              <option value="">All</option>
              {Object.entries(KINDS).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </label>
          <label>
            Item
            <select value={filterProduct} onChange={(e) => setFilterProduct(e.target.value)}>
              <option value="">All items</option>
              {items.map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          </label>
        </div>
        {registerError && <p role="alert" className="error">{registerError}</p>}
        <table>
          <thead>
            <tr>
              <th>When</th>
              <th>Item</th>
              <th>Type</th>
              <th>In / out</th>
              <th>Balance</th>
              <th>From / to</th>
              <th>Ref.</th>
              <th>By</th>
            </tr>
          </thead>
          <tbody>
            {register.map((r) => (
              <tr key={r.id}>
                <td>{r.occurred_at.slice(0, 16).replace("T", " ")}</td>
                <td>{r.product_name}</td>
                <td>{KINDS[r.kind] ?? r.kind}</td>
                <td className={r.quantity < 0 ? "owes" : ""}>{r.quantity > 0 ? `+${r.quantity}` : r.quantity}</td>
                <td>{r.balance_after}</td>
                <td>{r.party ?? r.reason ?? ""}</td>
                <td>{r.reference ?? ""}</td>
                <td>{r.user_name ?? ""}</td>
              </tr>
            ))}
            {register.length === 0 && (
              <tr>
                <td colSpan={8} className="empty">
                  No stock movements in this period.
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </section>
  );
}
