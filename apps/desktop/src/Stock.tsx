import { useCallback, useEffect, useState } from "react";
import { api, Product, StockLine } from "./api";
import { QtyStepper } from "./fields";
import { ProductFinder } from "./ProductFinder";
import { friendly, useToast } from "./toast";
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
  const [locations, setLocations] = useState<string[]>([]);
  const [location, setLocation] = useState("");
  const [party, setParty] = useState("");
  const [reference, setReference] = useState("");
  const [note, setNote] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const toast = useToast();

  const [filterProduct, setFilterProduct] = useState("");
  const [items, setItems] = useState<[string, string][]>([]);
  const [kind, setKind] = useState("");
  const [filterLocation, setFilterLocation] = useState("");
  const [from, setFrom] = useState(daysAgo(30));
  const [to, setTo] = useState(today());
  const [register, setRegister] = useState<StockLine[]>([]);
  const [registerError, setRegisterError] = useState<string | null>(null);

  useEffect(() => {
    api
      .settings()
      .then((s) => {
        setLocations(s.stock_locations ?? []);
        setLocation((l) => l || s.stock_locations?.[0] || "");
      })
      .catch(() => setLocations([]));
  }, []);

  const loadRegister = useCallback(() => {
    const params = new URLSearchParams({ from, to });
    if (filterProduct) params.set("product_id", filterProduct);
    if (kind) params.set("kind", kind);
    if (filterLocation) params.set("location", filterLocation);
    api
      .online<StockLine[]>("GET", `/v1/stock/movements?${params}`)
      .then((r) => {
        setRegister(r);
        setRegisterError(null);
        if (!filterProduct) setItems([...new Map(r.map((x) => [x.product_id, x.product_name])).entries()]);
      })
      .catch((e) => setRegisterError(`${e} The register needs an internet connection.`));
  }, [from, to, filterProduct, kind, filterLocation]);
  useEffect(loadRegister, [loadRegister, refreshKey]);

  function add(p: Product) {
    setLines((ls) => (ls.some((l) => l.product.id === p.id) ? ls : [...ls, { product: p, quantity: "1", packs: false }]));
    setMessage(null);
  }

  async function save() {
    const parsed = lines.map((l) => ({
      product_id: l.product.id,
      quantity: Number(l.quantity),
      unit_factor: l.packs && l.product.pack_units[0] ? l.product.pack_units[0].factor : 1,
    }));
    if (parsed.length === 0) return setMessage({ ok: false, text: "Add at least one item." });
    if (parsed.some((l) => !Number.isInteger(l.quantity) || l.quantity <= 0)) {
      return setMessage({ ok: false, text: "Quantities must be whole numbers above zero." });
    }
    if (locations.length > 0 && !location) {
      return setMessage({ ok: false, text: direction === "in" ? "Choose where the goods are going." : "Choose where the goods are coming out of." });
    }
    try {
      await api.moveStock({
        move_id: NIL,
        direction,
        lines: parsed,
        party: party || null,
        reference: reference || null,
        note: note || null,
        location: location || null,
      });
      toast("ok", `${direction === "in" ? "Stock in" : "Stock out"} saved: ${parsed.length} item(s)${location ? (direction === "in" ? ` into ${location}` : ` from ${location}`) : ""}.`);
      setMessage({
        ok: true,
        text: `${direction === "in" ? "Stock in" : "Stock out"} saved: ${parsed.length} item(s)${location ? (direction === "in" ? ` into ${location}` : ` from ${location}`) : ""}.`,
      });
      setLines([]);
      setParty("");
      setReference("");
      setNote("");
      onChanged();
    } catch (err) {
      setMessage({ ok: false, text: `Not saved: ${friendly(err)}` });
    }
  }

  return (
    <section className="reports">
      <div className="card wide stock-form">
        <div className="segmented big" role="radiogroup" aria-label="Direction">
          {(["in", "out"] as const).map((d) => (
            <button key={d} type="button" role="radio" aria-checked={direction === d} className={direction === d ? "on" : ""} onClick={() => setDirection(d)}>
              {d === "in" ? "↓ Stock coming in" : "↑ Stock going out"}
            </button>
          ))}
        </div>

        <fieldset className="choices">
          <legend>{direction === "in" ? "Where is it going?" : "Where is it coming out of?"}</legend>
          {locations.length > 0 ? (
            <div className="segmented" role="radiogroup">
              {locations.map((l) => (
                <button key={l} type="button" role="radio" aria-checked={location === l} className={location === l ? "on" : ""} onClick={() => setLocation(l)}>
                  {l}
                </button>
              ))}
            </div>
          ) : (
            <p className="hint">Add your shop and godown names in Settings (for example Sargodha Dukan, Godam 1, Godam 2) to choose them here.</p>
          )}
        </fieldset>

        <ProductFinder onPick={add} label="Item: scan, or search name / code" />

        {lines.length > 0 ? (
          <table>
            <thead>
              <tr>
                <th>Item</th>
                <th>Quantity</th>
                <th>Unit</th>
                <th>In stock now</th>
                <th aria-label="Remove" />
              </tr>
            </thead>
            <tbody>
              {lines.map((l, i) => (
                <tr key={l.product.id}>
                  <td>
                    <strong>{l.product.name}</strong>
                    {l.product.category && <small>{l.product.category}</small>}
                  </td>
                  <td>
                    <QtyStepper
                      label={`quantity of ${l.product.name}`}
                      value={l.quantity}
                      onChange={(v) => setLines(lines.map((x, j) => (j === i ? { ...x, quantity: v } : x)))}
                    />
                  </td>
                  <td>
                    {l.product.pack_units[0] ? (
                      <select
                        aria-label={`Unit of ${l.product.name}`}
                        value={l.packs ? "pack" : "base"}
                        onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, packs: e.target.value === "pack" } : x)))}
                      >
                        <option value="base">{l.product.base_unit}</option>
                        <option value="pack">
                          {l.product.pack_units[0].name} of {l.product.pack_units[0].factor}
                        </option>
                      </select>
                    ) : (
                      l.product.base_unit
                    )}
                  </td>
                  <td>{l.product.stock}</td>
                  <td>
                    <button type="button" className="icon-button" aria-label={`Remove ${l.product.name}`} onClick={() => setLines(lines.filter((_, j) => j !== i))}>
                      ×
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <div className="empty-cart small">No items yet. Search or scan above.</div>
        )}

        <details className="more">
          <summary>More details (optional): from / to, gate pass, note</summary>
          <div className="grid">
            <label>
              {direction === "in" ? "Received from" : "Sent to"}
              <input value={party} maxLength={200} onChange={(e) => setParty(e.target.value)} />
            </label>
            <label>
              Gate pass / bilty no.
              <input value={reference} maxLength={100} onChange={(e) => setReference(e.target.value)} />
            </label>
            <label>
              Note
              <input value={note} onChange={(e) => setNote(e.target.value)} />
            </label>
          </div>
        </details>

        {message && (
          <p role={message.ok ? "status" : "alert"} className={message.ok ? "ok" : "error"}>
            {message.text}
          </p>
        )}
        <button className="big-button" onClick={() => void save()} disabled={lines.length === 0}>
          Save {direction === "in" ? "stock in" : "stock out"}
        </button>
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
            Place
            <select value={filterLocation} onChange={(e) => setFilterLocation(e.target.value)}>
              <option value="">All places</option>
              {locations.map((l) => (
                <option key={l} value={l}>
                  {l}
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
              <th>Place</th>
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
                <td>{r.location ?? ""}</td>
                <td>{r.party ?? r.reason ?? ""}</td>
                <td>{r.reference ?? ""}</td>
                <td>{r.user_name ?? ""}</td>
              </tr>
            ))}
            {register.length === 0 && (
              <tr>
                <td colSpan={9} className="empty">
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
