import { KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { api, Customer, PackUnit, Product } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { percentOf, percentToBps, splitPayment } from "./billMath";
import { formatPaisa, parseRupees, rupeeText } from "./money";

type Row = {
  key: number;
  description: string;
  quantity: string;
  unit: string;
  factor: number;
  price: string;
  /** Optional item discount, percent text ("5", "2.5"). */
  disc: string;
  /** Set when the line is a catalog product (moves stock). */
  product?: Product;
};

let nextKey = 1;

/** Price of one `unit` of a product: pack price, or factor × base price. */
function unitPrice(p: Product, pack: PackUnit | null): number {
  if (!pack) return p.retail_price;
  return pack.price ?? p.retail_price * pack.factor;
}

function productRow(p: Product, pack: PackUnit | null = null, quantity = "1"): Row {
  return {
    key: nextKey++,
    description: p.name,
    quantity,
    unit: pack ? pack.name : p.base_unit,
    factor: pack ? pack.factor : 1,
    price: rupeeText(unitPrice(p, pack)),
    disc: "",
    product: p,
  };
}

function freeRow(description: string): Row {
  return {
    key: nextKey++,
    description,
    quantity: "1",
    unit: "pc",
    factor: 1,
    price: "",
    disc: "",
  };
}

/** Item discount in paisa (0 when the box is empty), or null if invalid. */
function lineDiscount(r: Row, amount: number): number | null {
  if (r.disc.trim() === "") return 0;
  const bps = percentToBps(r.disc);
  return bps === null ? null : percentOf(amount, bps);
}

function lineAmount(r: Row): number | null {
  const qty = Number(r.quantity);
  const price = parseRupees(r.price);
  if (!Number.isSafeInteger(qty) || qty <= 0 || price === null) return null;
  const amount = qty * price;
  return Number.isSafeInteger(amount) ? amount : null;
}

type Saved = {
  id: string;
  number: string;
  change: number;
  onAccount: number;
  printed: string;
};

/** Counter sale: scan or search on the left, payment on the right. */
export function BillForm({ onSaved }: { onSaved: () => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [rows, setRows] = useState<Row[]>([]);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Product[]>([]);
  const [highlight, setHighlight] = useState(0);
  const [discount, setDiscount] = useState("");
  const [discountMode, setDiscountMode] = useState<"rs" | "percent">("rs");
  const [itemDisc, setItemDisc] = useState(false);
  const [cash, setCash] = useState("");
  const [bank, setBank] = useState("");
  const [walkIn, setWalkIn] = useState(false);
  const [walkInName, setWalkInName] = useState("");
  const [walkInPhone, setWalkInPhone] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saved, setSaved] = useState<Saved | null>(null);
  const [busy, setBusy] = useState(false);
  const scanRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const text = query.trim();
    if (!text) {
      setMatches([]);
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      api
        .searchProducts(text)
        .then((p) => {
          if (live) {
            setMatches(p.slice(0, 8));
            setHighlight(0);
          }
        })
        .catch(() => undefined);
    }, 120);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [query]);

  const gross = useMemo(() => {
    let sum = 0;
    for (const r of rows) {
      const amount = lineAmount(r);
      if (amount === null) return null;
      sum += amount;
    }
    return Number.isSafeInteger(sum) ? sum : null;
  }, [rows]);
  // Item discounts first, then an optional discount on the whole bill
  // (in rupees or percent). The bill carries the total as one discount.
  const itemDiscounts = useMemo(() => {
    let sum = 0;
    for (const r of rows) {
      const amount = lineAmount(r);
      const d = amount === null ? null : lineDiscount(r, amount);
      if (d === null) return null;
      sum += d;
    }
    return sum;
  }, [rows]);
  const afterItems = gross !== null && itemDiscounts !== null ? gross - itemDiscounts : null;
  let billDiscount: number | null = 0;
  if (discount.trim() !== "") {
    if (discountMode === "percent") {
      const bps = percentToBps(discount);
      billDiscount = bps === null || afterItems === null ? null : percentOf(afterItems, bps);
    } else {
      billDiscount = parseRupees(discount);
    }
  }
  const discountPaisa = itemDiscounts !== null && billDiscount !== null ? itemDiscounts + billDiscount : null;
  const net = gross !== null && discountPaisa !== null ? gross - discountPaisa : null;
  const bankPaisa = bank.trim() === "" ? 0 : parseRupees(bank);
  // Cash received. Empty box: a walk-in pays the rest in cash; a customer's
  // bill goes on udhaar and payments are added later (Sales or Add recovery).
  const cashDue = net !== null && bankPaisa !== null ? Math.max(0, net - bankPaisa) : null;
  const tendered = cash.trim() === "" ? (customer ? 0 : null) : parseRupees(cash);
  const split =
    net !== null && bankPaisa !== null && (cash.trim() === "" || tendered !== null)
      ? splitPayment(net, bankPaisa, tendered)
      : null;
  const cashKept = split?.cashKept ?? null;
  const change = split?.change ?? 0;
  const onAccount = split?.onAccount ?? null;

  function addProduct(p: Product) {
    setRows((rs) => {
      // Scanning the same item again adds one more instead of a new line.
      const same = rs.findIndex((r) => r.product?.id === p.id && r.factor === 1);
      if (same >= 0) {
        return rs.map((r, j) => (j === same ? { ...r, quantity: String((Number(r.quantity) || 0) + 1) } : r));
      }
      return [...rs, productRow(p)];
    });
    setNotice(p.stock <= 0 ? `${p.name}: no stock recorded. The sale is still allowed.` : null);
    setQuery("");
    setMatches([]);
    setSaved(null);
  }

  async function pick() {
    const text = query.trim();
    if (!text) return;
    const exact = await api.productByCode(text).catch(() => null);
    const p = exact ?? matches[highlight] ?? null;
    if (p) addProduct(p);
    else {
      setNotice(`No item matches "${text}". Press Ctrl+Enter in the box to add it as a free item.`);
      // The next scan replaces the text instead of joining it.
      scanRef.current?.select();
    }
  }

  function onScanKey(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setHighlight((h) => Math.min(h + 1, Math.max(0, matches.length - 1)));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setHighlight((h) => Math.max(h - 1, 0));
    } else if (e.key === "Enter" && e.ctrlKey && query.trim()) {
      e.preventDefault();
      e.stopPropagation();
      setRows((rs) => [...rs, freeRow(query.trim())]);
      setQuery("");
      setMatches([]);
    } else if (e.key === "Enter") {
      e.preventDefault();
      void pick();
    } else if (e.key === "Escape") {
      setQuery("");
      setMatches([]);
    }
  }

  function update(i: number, patch: Partial<Row>) {
    setRows((rs) => rs.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  }

  function reset() {
    setRows([]);
    setDiscount("");
    setItemDisc(false);
    setCash("");
    setBank("");
    setWalkIn(false);
    setWalkInName("");
    setWalkInPhone("");
    setCustomer(null);
    setError(null);
    setNotice(null);
  }

  async function save(print: boolean) {
    if (busy) return;
    setError(null);
    if (rows.length === 0) return setError("Scan or search an item first.");
    if (rows.some((r) => !r.description.trim())) return setError("Every line needs an item name.");
    if (gross === null || net === null)
      return setError("Check the quantities and prices: whole quantities, prices like 150 or 150.50.");
    if (discountPaisa === null || net < 0)
      return setError("Check the discounts: an amount like 50, or a percent like 5 or 2.5, not more than the total.");
    if (bankPaisa === null || (cash.trim() !== "" && tendered === null)) return setError("Check the cash and card amounts.");
    if (bankPaisa > net) return setError("Card / bank is more than the bill.");
    if (split === null) return setError("Check the cash and card amounts.");
    if (onAccount !== null && onAccount > 0 && !customer) {
      return setError(
        `${formatPaisa(onAccount)} is unpaid. Choose a customer to put it on udhaar, or take the full amount.`,
      );
    }
    setBusy(true);
    try {
      const created = await api.createBill({
        customer_id: customer?.id ?? null,
        lines: rows.map((r) => ({
          product_id: r.product?.id ?? null,
          description: r.description.trim(),
          quantity: Number(r.quantity),
          unit: r.unit.trim() || "pc",
          unit_factor: r.factor,
          unit_price: parseRupees(r.price) ?? 0,
        })),
        discount: discountPaisa,
        paid_now: cashKept ?? 0,
        paid_bank: bankPaisa,
        walk_in_name: customer ? null : walkInName.trim() || null,
        walk_in_phone: customer ? null : walkInPhone.trim() || null,
      });
      let printed = "Not printed.";
      if (print) {
        printed = await api
          .printReceipt(created.id)
          .then(() => "Receipt printed.")
          .catch((e) => `Saved, but the receipt did not print: ${String(e)}. Check the printer in Settings.`);
      }
      setSaved({ ...created, change, onAccount: onAccount ?? 0, printed });
      reset();
      onSaved();
      scanRef.current?.focus();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  function onFormKey(e: KeyboardEvent) {
    if (e.key === "F10" || (e.key === "Enter" && e.ctrlKey)) {
      e.preventDefault();
      void save(false);
    } else if (e.key.toLowerCase() === "p" && e.ctrlKey) {
      e.preventDefault();
      void save(true);
    }
  }

  return (
    <div className="pos" onKeyDown={onFormKey}>
      <section className="pos-items card" aria-label="Items">
        <div className="scan">
          <label htmlFor="scan">Scan barcode or type item name / code</label>
          <div className="scan-box">
            <input
              id="scan"
              ref={scanRef}
              autoFocus
              autoComplete="off"
              className="scan-input"
              placeholder="e.g. 8960001004 or tap"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={onScanKey}
              role="combobox"
              aria-expanded={matches.length > 0}
              aria-controls="scan-results"
              aria-activedescendant={matches.length > 0 ? `scan-opt-${highlight}` : undefined}
            />
            {matches.length > 0 && (
              <ul className="suggestions" id="scan-results" role="listbox">
                {matches.map((p, i) => (
                  <li key={p.id} id={`scan-opt-${i}`} role="option" aria-selected={i === highlight}>
                    <button
                      type="button"
                      tabIndex={-1}
                      className={i === highlight ? "hl" : ""}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => addProduct(p)}
                    >
                      <span>
                        {p.name} <small>{[p.code, p.category].filter(Boolean).join(" · ")}</small>
                      </span>
                      <span className="num">
                        {formatPaisa(p.retail_price)}{" "}
                        <small className={p.stock <= 0 ? "owes" : ""}>{p.stock} in stock</small>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
          <p className="hint small">
            <kbd>Enter</kbd> add · <kbd>↑</kbd>
            <kbd>↓</kbd> choose · <kbd>Ctrl</kbd>+<kbd>Enter</kbd> add as free item (not in the list)
          </p>
        </div>
        {notice && <p className="notice">{notice}</p>}

        {rows.length === 0 ? (
          <div className="empty-cart">
            <p>No items yet.</p>
            <p className="hint">Scan a barcode, or type part of a name and press Enter.</p>
          </div>
        ) : (
          <table className="cart">
            <thead>
              <tr>
                <th>Item</th>
                <th className="num">Qty</th>
                <th>Unit</th>
                <th className="num">Price (Rs)</th>
                {itemDisc && <th className="num">Disc. %</th>}
                <th className="num">Amount</th>
                <th aria-label="Remove" />
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => {
                const amount = lineAmount(r);
                return (
                  <tr key={r.key}>
                    <td>
                      {r.product ? (
                        <strong>{r.description}</strong>
                      ) : (
                        <input
                          aria-label="Item name"
                          value={r.description}
                          onChange={(e) => update(i, { description: e.target.value })}
                        />
                      )}
                    </td>
                    <td className="qty">
                      <input
                        aria-label={`Quantity of ${r.description}`}
                        className="num"
                        inputMode="numeric"
                        value={r.quantity}
                        onChange={(e) => update(i, { quantity: e.target.value })}
                      />
                    </td>
                    <td>
                      {r.product && r.product.pack_units.length > 0 ? (
                        <select
                          aria-label={`Unit of ${r.description}`}
                          value={r.unit}
                          onChange={(e) => {
                            const p = r.product as Product;
                            const pack = p.pack_units.find((u) => u.name === e.target.value) ?? null;
                            update(i, {
                              ...productRow(p, pack, r.quantity),
                              key: r.key,
                            });
                          }}
                        >
                          <option value={r.product.base_unit}>{r.product.base_unit}</option>
                          {r.product.pack_units.map((u) => (
                            <option key={u.name} value={u.name}>
                              {u.name} of {u.factor}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <span>{r.unit}</span>
                      )}
                    </td>
                    <td className="price">
                      <input
                        aria-label={`Price of ${r.description}`}
                        className="num"
                        inputMode="decimal"
                        value={r.price}
                        onChange={(e) => update(i, { price: e.target.value })}
                      />
                    </td>
                    {itemDisc && (
                      <td className="disc">
                        <input
                          aria-label={`Discount percent on ${r.description}`}
                          className="num"
                          inputMode="decimal"
                          placeholder="0"
                          value={r.disc}
                          onChange={(e) => update(i, { disc: e.target.value })}
                        />
                      </td>
                    )}
                    <td className="num">
                      {amount === null ? (
                        <span className="error">check</span>
                      ) : (
                        <>
                          {formatPaisa(amount - (lineDiscount(r, amount) ?? 0))}
                          {r.disc.trim() !== "" && lineDiscount(r, amount) === null && <small className="error">bad %</small>}
                          {(lineDiscount(r, amount) ?? 0) > 0 && <small>was {formatPaisa(amount)}</small>}
                        </>
                      )}
                    </td>
                    <td>
                      <button
                        type="button"
                        className="icon-button"
                        aria-label={`Remove ${r.description}`}
                        onClick={() => setRows((rs) => rs.filter((_, j) => j !== i))}
                      >
                        ×
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </section>

      <aside className="pos-pay card" aria-label="Payment">
        {saved && (
          <div className="saved" role="status">
            <strong>Bill {saved.number} saved</strong>
            {saved.change > 0 && <span>Give back {formatPaisa(saved.change)}</span>}
            {saved.onAccount > 0 && <span>{formatPaisa(saved.onAccount)} added to udhaar</span>}
            <small>{saved.printed}</small>
            <button
              type="button"
              className="link"
              onClick={() =>
                api
                  .printReceipt(saved.id)
                  .then(() =>
                    setSaved({
                      ...saved,
                      printed: "Printed again (marked DUPLICATE).",
                    }),
                  )
                  .catch((e) =>
                    setSaved({
                      ...saved,
                      printed: `Did not print: ${String(e)}`,
                    }),
                  )
              }
            >
              Print again
            </button>
          </div>
        )}
        <CustomerPicker label="Customer" value={customer} onChange={setCustomer} />
        {!customer &&
          (walkIn ? (
            <div className="walk-in">
              <label>
                Buyer's name
                <input value={walkInName} onChange={(e) => setWalkInName(e.target.value)} />
              </label>
              <label>
                Buyer's phone (WhatsApp receipt)
                <input inputMode="tel" value={walkInPhone} onChange={(e) => setWalkInPhone(e.target.value)} />
              </label>
            </div>
          ) : (
            <button type="button" className="link" onClick={() => setWalkIn(true)}>
              + Add walk-in buyer's name / phone
            </button>
          ))}

        <dl className="sum">
          <div>
            <dt>Items</dt>
            <dd>{gross === null ? "—" : formatPaisa(gross)}</dd>
          </div>
          {itemDiscounts !== null && itemDiscounts > 0 && (
            <div>
              <dt>Item discounts</dt>
              <dd>−{formatPaisa(itemDiscounts)}</dd>
            </div>
          )}
          <div>
            <dt>
              <label htmlFor="discount">Bill discount</label>
            </dt>
            <dd className="disc-box">
              <input
                id="discount"
                className="num"
                inputMode="decimal"
                placeholder="0"
                value={discount}
                onChange={(e) => setDiscount(e.target.value)}
              />
              <div className="segmented small" role="radiogroup" aria-label="Discount in">
                {(["rs", "percent"] as const).map((m) => (
                  <button
                    key={m}
                    type="button"
                    role="radio"
                    aria-checked={discountMode === m}
                    className={discountMode === m ? "on" : ""}
                    onClick={() => setDiscountMode(m)}
                  >
                    {m === "rs" ? "Rs" : "%"}
                  </button>
                ))}
              </div>
            </dd>
          </div>
          {discount.trim() !== "" && billDiscount !== null && discountMode === "percent" && (
            <div>
              <dt />
              <dd>
                <small>−{formatPaisa(billDiscount)}</small>
              </dd>
            </div>
          )}
        </dl>
        <label className="check">
          <input type="checkbox" checked={itemDisc} onChange={(e) => setItemDisc(e.target.checked)} /> Discount on single items
        </label>
        <div className="grand" aria-live="polite">
          <span>Total</span>
          <strong>{net === null ? "—" : formatPaisa(net)}</strong>
        </div>

        <label>
          Cash received {customer && <small className="inline-hint">empty = all on udhaar</small>}
          <input
            className="num big-input"
            inputMode="decimal"
            placeholder={customer ? "0" : cashDue === null ? "" : rupeeText(cashDue)}
            value={cash}
            onChange={(e) => setCash(e.target.value)}
          />
        </label>
        <label>
          Card / bank / JazzCash
          <input
            className="num"
            inputMode="decimal"
            placeholder="0"
            value={bank}
            onChange={(e) => setBank(e.target.value)}
          />
        </label>
        {change > 0 && (
          <div className="change" aria-live="polite">
            Give back <strong>{formatPaisa(change)}</strong>
          </div>
        )}
        {onAccount !== null && onAccount > 0 && (
          <div className={customer ? "udhaar" : "udhaar missing"} aria-live="polite">
            {customer ? (
              <>
                On udhaar: <strong>{formatPaisa(onAccount)}</strong>
                <small>New balance {formatPaisa(customer.balance + onAccount)}</small>
              </>
            ) : (
              <>Unpaid {formatPaisa(onAccount)}: choose a customer for udhaar</>
            )}
          </div>
        )}

        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <button
          type="button"
          className="big-button"
          disabled={busy || rows.length === 0}
          onClick={() => void save(false)}
        >
          Save bill <kbd>F10</kbd>
        </button>
        <div className="pay-actions">
          <button
            type="button"
            className="secondary"
            disabled={busy || rows.length === 0}
            onClick={() => void save(true)}
          >
            Save & print <kbd>Ctrl+P</kbd>
          </button>
          <button type="button" className="secondary" disabled={rows.length === 0} onClick={reset}>
            Clear
          </button>
        </div>

      </aside>
    </div>
  );
}
