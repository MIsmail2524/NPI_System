import { L, Name, t } from "./i18n";
import { KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { api, Customer, PackUnit, Product } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { discountOff, DiscountUnit, splitPayment } from "./billMath";
import { cleanMoney, Confirm, DiscountInput, MoneyInput, QtyStepper } from "./fields";
import { formatPaisa, parseRupees, rupeeText } from "./money";
import { friendly, useToast } from "./toast";
import { cartCount, HeldBill, holdBill, loadHeld, MAX_HELD, storeHeld, takeHeld } from "./held";

export type Row = {
  key: number;
  description: string;
  quantity: string;
  unit: string;
  factor: number;
  price: string;
  /** Optional discount on this line, in rupees or percent. */
  disc: string;
  discUnit: DiscountUnit;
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
    discUnit: "percent",
    product: p,
  };
}

function freeRow(description: string): Row {
  return { key: nextKey++, description, quantity: "1", unit: "pc", factor: 1, price: "", disc: "", discUnit: "percent" };
}

type Line = { gross: number | null; off: number; problem: string | null };

/** Amount of one line, its discount, and what is wrong with it (if anything). */
function lineOf(r: Row): Line {
  if (!r.description.trim()) return { gross: null, off: 0, problem: "Type the item name" };
  const qty = Number(r.quantity);
  if (!Number.isSafeInteger(qty) || qty <= 0) return { gross: null, off: 0, problem: "Quantity must be 1 or more" };
  const price = parseRupees(r.price);
  if (price === null) return { gross: null, off: 0, problem: "Enter the price, like 150 or 150.50" };
  const gross = qty * price;
  if (!Number.isSafeInteger(gross)) return { gross: null, off: 0, problem: "Amount is too large" };
  const d = discountOff(gross, r.disc, r.discUnit);
  return "problem" in d ? { gross, off: 0, problem: d.problem } : { gross, off: d.off, problem: null };
}

type Saved = { id: string; number: string; change: number; onAccount: number; printed: string };

export type Draft = {
  rows: Row[];
  /** Set when the bill was started from a quotation; marked billed on save. */
  quote?: { id: string; number: number } | null;
  customer: Customer | null;
  discount: string;
  discountUnit: DiscountUnit;
  cash: string;
  bank: string;
  walkInName: string;
  walkInPhone: string;
  savedAt: string;
};

const DRAFT_KEY = "retailos.saleDraft.v1";

export function loadDraft(): Draft | null {
  try {
    const raw = localStorage.getItem(DRAFT_KEY);
    const d = raw ? (JSON.parse(raw) as Draft) : null;
    return d && Array.isArray(d.rows) && d.rows.length > 0 ? d : null;
  } catch {
    return null;
  }
}

export function storeDraft(d: Draft | null) {
  try {
    if (d) localStorage.setItem(DRAFT_KEY, JSON.stringify(d));
    else localStorage.removeItem(DRAFT_KEY);
  } catch {
    // Without storage the bill is simply not kept across restarts.
  }
}

/** Counter sale: scan or search on the left, payment on the right. */
/** The counter with bills on hold: holding or resuming swaps the bill on screen. */
export function BillForm({ onSaved }: { onSaved: () => void }) {
  const toast = useToast();
  const [held, setHeld] = useState<HeldBill<Draft>[]>(() => loadHeld<Draft>());
  const [screenKey, setScreenKey] = useState(0);
  const [resumed, setResumed] = useState<string | null>(null);

  function hold() {
    const d = loadDraft();
    if (!d) return;
    const who = d.customer?.name || d.walkInName.trim() || "Walk-in";
    const bill: HeldBill<Draft> = {
      id: crypto.randomUUID(),
      label: who,
      lines: d.rows.length,
      heldAt: new Date().toISOString(),
      draft: d,
    };
    const next = holdBill(held, bill);
    if (!next) return toast("warn", `${MAX_HELD} bills are already on hold. Finish or clear one first.`);
    setHeld(next);
    storeHeld(next);
    storeDraft(null);
    setResumed(null);
    setScreenKey((k) => k + 1);
    toast("ok", `Bill for ${who} is on hold. Start the next customer.`);
  }

  function resume(id: string) {
    const { bill, rest } = takeHeld(held, id);
    if (!bill) return;
    // The bill on screen (if any) goes on hold in its place, so nothing is lost.
    const current = loadDraft();
    const swapped = current
      ? [{ id: crypto.randomUUID(), label: current.customer?.name || current.walkInName.trim() || "Walk-in", lines: current.rows.length, heldAt: new Date().toISOString(), draft: current }, ...rest]
      : rest;
    setHeld(swapped);
    storeHeld(swapped);
    storeDraft(bill.draft);
    setResumed(bill.label);
    setScreenKey((k) => k + 1);
  }

  return (
    <>
      {held.length > 0 && (
        <div className="held-bar" role="region" aria-label="Bills on hold">
          <span className="held-title">
            <L>On hold</L>
          </span>
          {held.map((b) => (
            <button key={b.id} type="button" className="held-chip" onClick={() => resume(b.id)} title={`Bring back the bill for ${b.label}`}>
              <strong>{b.label}</strong>
              <small>
                {b.draft.rows[0]?.description || "item"}
                {b.lines > 1 ? ` +${b.lines - 1} more` : ""} · {new Date(b.heldAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
              </small>
            </button>
          ))}
        </div>
      )}
      <BillScreen key={screenKey} onSaved={onSaved} onHold={hold} resumed={resumed} />
    </>
  );
}

function BillScreen({ onSaved, onHold, resumed }: { onSaved: () => void; onHold: () => void; resumed: string | null }) {
  const toast = useToast();
  // An unfinished bill (power cut, closed by mistake, another screen) comes back.
  const [restored] = useState<Draft | null>(loadDraft);
  const [customer, setCustomer] = useState<Customer | null>(restored?.customer ?? null);
  const [rows, setRows] = useState<Row[]>(() => {
    const rs = restored?.rows ?? [];
    for (const r of rs) nextKey = Math.max(nextKey, r.key + 1);
    return rs;
  });
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Product[]>([]);
  const [highlight, setHighlight] = useState(0);
  const [discount, setDiscount] = useState(restored?.discount ?? "");
  const [discountUnit, setDiscountUnit] = useState<DiscountUnit>(restored?.discountUnit ?? "percent");
  const [cash, setCash] = useState(restored?.cash ?? "");
  const [bank, setBank] = useState(restored?.bank ?? "");
  const [walkIn, setWalkIn] = useState(!!(restored?.walkInName || restored?.walkInPhone));
  const [walkInName, setWalkInName] = useState(restored?.walkInName ?? "");
  const [walkInPhone, setWalkInPhone] = useState(restored?.walkInPhone ?? "");
  const [showRestored, setShowRestored] = useState(restored !== null && !restored.quote);
  const [quote, setQuote] = useState(restored?.quote ?? null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saved, setSaved] = useState<Saved | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  // The line a scan just added or increased flashes once, so the cashier sees it.
  const [flash, setFlash] = useState<number | null>(null);
  useEffect(() => {
    if (flash === null) return;
    const t = setTimeout(() => setFlash(null), 1000);
    return () => clearTimeout(t);
  }, [flash]);
  const scanRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    storeDraft(
      rows.length > 0
        ? { rows, quote, customer, discount, discountUnit, cash, bank, walkInName, walkInPhone, savedAt: new Date().toISOString() }
        : null,
    );
  }, [rows, quote, customer, discount, discountUnit, cash, bank, walkInName, walkInPhone]);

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

  // ------------------------------------------------------------ totals
  const lines = useMemo(() => rows.map(lineOf), [rows]);
  const rowProblems = lines.filter((l) => l.problem).length;
  const gross = rowProblems === 0 && lines.every((l) => l.gross !== null) ? lines.reduce((s, l) => s + (l.gross ?? 0), 0) : null;
  const itemDiscounts = lines.reduce((s, l) => s + l.off, 0);
  const afterItems = gross !== null ? gross - itemDiscounts : null;
  const billDisc = afterItems === null ? null : discountOff(afterItems, discount, discountUnit);
  const billOff = billDisc && "off" in billDisc ? billDisc.off : null;
  const billProblem = billDisc && "problem" in billDisc ? billDisc.problem : null;
  const net = afterItems !== null && billOff !== null ? afterItems - billOff : null;
  const bankPaisa = bank.trim() === "" ? 0 : parseRupees(bank);
  const bankProblem = bankPaisa === null ? "Amount must be like 500 or 500.50" : net !== null && bankPaisa > net ? "More than the bill" : null;
  // Empty cash box: a walk-in pays the rest in cash; a customer's bill goes on
  // udhaar and payments are added later (Sales list or Add recovery).
  const cashDue = net !== null && bankPaisa !== null ? Math.max(0, net - bankPaisa) : null;
  const tendered = cash.trim() === "" ? (customer ? 0 : null) : parseRupees(cash);
  const cashProblem = cash.trim() !== "" && tendered === null ? "Amount must be like 500 or 500.50" : null;
  const split = net !== null && bankPaisa !== null && !bankProblem && !cashProblem ? splitPayment(net, bankPaisa, tendered) : null;
  const change = split?.change ?? 0;
  const onAccount = split?.onAccount ?? null;

  const blocked: string[] = [];
  if (rows.length === 0) blocked.push("Add at least one item");
  if (rowProblems > 0) blocked.push(`Fix ${rowProblems} item line${rowProblems > 1 ? "s" : ""} marked in red`);
  if (billProblem) blocked.push(`Bill discount: ${billProblem.toLowerCase()}`);
  if (bankProblem) blocked.push(`Card / bank: ${bankProblem.toLowerCase()}`);
  if (cashProblem) blocked.push(`Cash: ${cashProblem.toLowerCase()}`);
  if (onAccount !== null && onAccount > 0 && !customer) blocked.push(`${formatPaisa(onAccount)} unpaid: choose a customer for udhaar, or take the full amount`);

  // ------------------------------------------------------------ editing
  function addProduct(p: Product) {
    setRows((rs) => {
      // Scanning the same item again adds one more instead of a new line.
      const same = rs.findIndex((r) => r.product?.id === p.id && r.factor === 1);
      if (same >= 0) {
        setFlash(rs[same].key);
        return rs.map((r, j) => (j === same ? { ...r, quantity: String((Number(r.quantity) || 0) + 1) } : r));
      }
      const row = productRow(p);
      setFlash(row.key);
      return [...rs, row];
    });
    setNotice(p.stock <= 0 ? `${p.name}: no stock recorded. The sale is still allowed.` : null);
    setQuery("");
    setMatches([]);
    setSaved(null);
    setShowRestored(false);
  }

  function addFree(name: string) {
    setRows((rs) => [...rs, freeRow(name)]);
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
      setNotice(`No item matches "${text}". Use "Item not in list" to sell it anyway.`);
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
      addFree(query.trim());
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

  function remove(i: number) {
    const row = rows[i];
    setRows((rs) => rs.filter((_, j) => j !== i));
    toast("warn", `Removed ${row.description}.`, {
      label: "Undo",
      run: () => setRows((rs) => [...rs.slice(0, i), row, ...rs.slice(i)]),
    });
  }

  function reset() {
    setRows([]);
    setDiscount("");
    setCash("");
    setBank("");
    setWalkIn(false);
    setWalkInName("");
    setWalkInPhone("");
    setCustomer(null);
    setNotice(null);
    setShowRestored(false);
    setQuote(null);
    storeDraft(null);
  }

  async function save(print: boolean) {
    if (busy) return;
    if (blocked.length > 0 || net === null || split === null || bankPaisa === null) {
      toast("error", `Not saved yet. ${blocked[0] ?? "Check the bill"}.`);
      return;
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
        discount: itemDiscounts + (billOff ?? 0),
        paid_now: split.cashKept,
        paid_bank: bankPaisa,
        walk_in_name: customer ? null : walkInName.trim() || null,
        walk_in_phone: customer ? null : walkInPhone.trim() || null,
      });
      let printed = "Saved without printing.";
      if (print) {
        printed = await api
          .printReceipt(created.id)
          .then(() => "Receipt printed.")
          .catch((e) => `Saved, but the receipt did not print: ${friendly(e)} Check the printer in Settings.`);
      }
      setSaved({ ...created, change, onAccount: onAccount ?? 0, printed });
      toast("ok", `Bill ${created.number} saved${change > 0 ? `. Give back ${formatPaisa(change)}` : ""}.`);
      if (quote) {
        const q = quote;
        api
          .online("POST", `/v1/quotations/${q.id}/status`, { status: "billed", bill_number: created.number })
          .then(() => toast("ok", `Quotation Q-${q.number} marked billed (${created.number}).`))
          .catch(() => toast("warn", `Bill saved. Mark quotation Q-${q.number} as billed on the Quotations screen when online.`));
      }
      reset();
      onSaved();
      scanRef.current?.focus();
    } catch (err) {
      toast("error", `Bill not saved. It is still on the screen: press F10 to try again. (${friendly(err)})`);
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
        {quote && rows.length > 0 && (
          <div className="draft-banner resumed" role="status">
            <span>
              Billing quotation <strong>Q-{quote.number}</strong> at its quoted prices. Check stock and payment, then save.
            </span>
          </div>
        )}
        {resumed && restored && rows.length > 0 && (
          <div className="draft-banner resumed" role="status">
            <span>
              Bill for <strong>{resumed}</strong> is back from hold. Prices are as they were when it was held.
            </span>
          </div>
        )}
        {!resumed && showRestored && restored && rows.length > 0 && (
          <div className="draft-banner" role="status">
            <span>
              Unfinished bill brought back (last changed{" "}
              {new Date(restored.savedAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}). Prices are as they were then.
            </span>
            <button type="button" className="secondary" onClick={() => setConfirmClear(true)}>
              <L>Start a new bill</L>
            </button>
          </div>
        )}
        <div className="scan">
          <label htmlFor="scan">
            <L>Scan barcode or type item name / code</L>
          </label>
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
                        <Name en={p.name} ur={p.name_ur} /> <small>{[p.code, p.category].filter(Boolean).join(" · ")}</small>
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
          <div className="scan-help">
            <p className="hint small">
              <kbd>Enter</kbd> add · <kbd>↑</kbd>
              <kbd>↓</kbd> choose
            </p>
            <button
              type="button"
              className="link"
              onClick={() => addFree(query.trim() || "")}
              title="Sell something that is not in the product list (Ctrl+Enter in the box)"
            >
              <L>+ Item not in list</L>
            </button>
          </div>
        </div>
        {notice && <p className="notice">{notice}</p>}

        {rows.length === 0 ? (
          <div className="empty-cart">
            <p>
              <L>No items yet.</L>
            </p>
            <p className="hint">Scan a barcode, or type part of a name and press Enter.</p>
          </div>
        ) : (
          <>
          <p className="cart-count" aria-live="polite">
            <strong>{cartCount(rows).lines}</strong> line{rows.length === 1 ? "" : "s"} · <strong>{cartCount(rows).pieces}</strong> piece
            {cartCount(rows).pieces === 1 ? "" : "s"}
          </p>
          <table className="cart">
            <thead>
              <tr>
                <th>
                  <L>Item</L>
                </th>
                <th>
                  <L>Qty</L>
                </th>
                <th>
                  <L>Unit</L>
                </th>
                <th>
                  <L>Price</L>
                </th>
                <th>
                  <L>Discount</L> <small className="th-hint">optional</small>
                </th>
                <th className="num">
                  <L>Amount</L>
                </th>
                <th aria-label="Remove" />
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => {
                const l = lines[i];
                return [
                  <tr
                    key={r.key}
                    className={[l.problem ? "row-error" : "", flash === r.key ? "just-added" : ""].filter(Boolean).join(" ")}
                    onAnimationEnd={() => setFlash(null)}
                  >
                    <td>
                      {r.product ? (
                        <strong>
                          <Name en={r.description} ur={r.product?.name_ur} />
                        </strong>
                      ) : (
                        <input
                          aria-label="Item name"
                          placeholder="Item name"
                          autoFocus={!r.description}
                          aria-invalid={!r.description.trim()}
                          value={r.description}
                          onChange={(e) => update(i, { description: e.target.value })}
                        />
                      )}
                    </td>
                    <td>
                      <QtyStepper label={`quantity of ${r.description || "item"}`} value={r.quantity} onChange={(v) => update(i, { quantity: v })} />
                    </td>
                    <td>
                      {r.product && r.product.pack_units.length > 0 ? (
                        <select
                          aria-label={`Unit of ${r.description}`}
                          value={r.unit}
                          onChange={(e) => {
                            const p = r.product as Product;
                            const pack = p.pack_units.find((u) => u.name === e.target.value) ?? null;
                            update(i, { ...productRow(p, pack, r.quantity), key: r.key, disc: r.disc, discUnit: r.discUnit });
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
                      <MoneyInput
                        aria-label={`Price of ${r.description || "item"}`}
                        aria-invalid={parseRupees(r.price) === null}
                        value={r.price}
                        onChange={(v) => update(i, { price: v })}
                      />
                    </td>
                    <td>
                      <DiscountInput
                        label={`Discount on ${r.description || "item"}`}
                        aria-invalid={!!l.problem && l.gross !== null}
                        value={r.disc}
                        unit={r.discUnit}
                        onChange={(v) => update(i, { disc: v })}
                        onUnit={(u) => update(i, { discUnit: u })}
                      />
                    </td>
                    <td className="num">
                      {l.gross === null ? (
                        "—"
                      ) : (
                        <>
                          {formatPaisa(l.gross - l.off)}
                          {l.off > 0 && <small className="was">was {formatPaisa(l.gross)}</small>}
                        </>
                      )}
                    </td>
                    <td>
                      <button type="button" className="icon-button" aria-label={`Remove ${r.description || "item"}`} title="Remove (you can undo)" onClick={() => remove(i)}>
                        ×
                      </button>
                    </td>
                  </tr>,
                  l.problem ? (
                    <tr key={`${r.key}-problem`} className="row-problem">
                      <td colSpan={7} role="alert">
                        ⚠ {r.description || "New item"}: {l.problem}
                      </td>
                    </tr>
                  ) : null,
                ];
              })}
            </tbody>
          </table>
          </>
        )}
      </section>

      <aside className="pos-pay card" aria-label="Payment">
        {saved && (
          <div className="saved" role="status">
            <strong>✓ Bill {saved.number} saved</strong>
            {saved.change > 0 && <span className="saved-change">Give back {formatPaisa(saved.change)}</span>}
            {saved.onAccount > 0 && <span>{formatPaisa(saved.onAccount)} added to udhaar</span>}
            <small>{saved.printed}</small>
            <button
              type="button"
              className="link"
              onClick={() =>
                api
                  .printReceipt(saved.id)
                  .then(() => setSaved({ ...saved, printed: "Printed (marked DUPLICATE if printed before)." }))
                  .catch((e) => setSaved({ ...saved, printed: `Did not print: ${friendly(e)}` }))
              }
            >
              Print this bill
            </button>
          </div>
        )}
        <CustomerPicker label={t("Customer (for udhaar)")} value={customer} onChange={setCustomer} />
        {!customer &&
          (walkIn ? (
            <div className="walk-in">
              <label>
                Buyer's name
                <input value={walkInName} onChange={(e) => setWalkInName(e.target.value)} />
              </label>
              <label>
                Buyer's phone (WhatsApp receipt)
                <input inputMode="tel" value={walkInPhone} onChange={(e) => setWalkInPhone(e.target.value.replace(/[^\d+\- ]/g, ""))} />
              </label>
            </div>
          ) : (
            <button type="button" className="link" onClick={() => setWalkIn(true)}>
              + Walk-in buyer's name / phone (optional)
            </button>
          ))}

        <dl className="sum">
          <div>
            <dt>
              <L>Items</L>
            </dt>
            <dd>{gross === null ? "—" : formatPaisa(gross)}</dd>
          </div>
          {itemDiscounts > 0 && (
            <div>
              <dt>Item discounts</dt>
              <dd>−{formatPaisa(itemDiscounts)}</dd>
            </div>
          )}
        </dl>
        <div className={`field bill-discount${billProblem ? " has-error" : ""}`}>
          <label htmlFor="bill-discount">
            <L>Discount on whole bill (optional)</L>
          </label>
          <div className="row-between">
            <DiscountInput
              id="bill-discount"
              label="Discount on whole bill"
              aria-invalid={!!billProblem}
              value={discount}
              unit={discountUnit}
              onChange={setDiscount}
              onUnit={setDiscountUnit}
            />
            <span className="num">{billOff ? `−${formatPaisa(billOff)}` : ""}</span>
          </div>
          {billProblem && (
            <small className="field-error" role="alert">
              {billProblem}
            </small>
          )}
        </div>
        <div className="grand" aria-live="polite">
          <span>
            <L>Total</L>
          </span>
          <strong>{net === null ? "—" : formatPaisa(net)}</strong>
        </div>

        <div className={`field${cashProblem ? " has-error" : ""}`}>
          <label htmlFor="cash">
            <L>Cash received</L> {customer && <small className="inline-hint">empty = all on udhaar</small>}
          </label>
          <MoneyInput
            id="cash"
            big
            aria-invalid={!!cashProblem}
            placeholder={customer ? "0" : cashDue === null ? "" : rupeeText(cashDue)}
            value={cash}
            onChange={setCash}
          />
          {cashProblem && <small className="field-error">{cashProblem}</small>}
        </div>
        <div className={`field${bankProblem ? " has-error" : ""}`}>
          <label htmlFor="bank">
            <L>Card / bank / JazzCash</L>
          </label>
          <MoneyInput id="bank" aria-invalid={!!bankProblem} placeholder="0" value={bank} onChange={(v) => setBank(cleanMoney(v))} />
          {bankProblem && <small className="field-error">{bankProblem}</small>}
        </div>
        {change > 0 && (
          <div className="change" aria-live="polite">
            <L>Give back</L> <strong>{formatPaisa(change)}</strong>
          </div>
        )}
        {onAccount !== null && onAccount > 0 && customer && (
          <div className="udhaar" aria-live="polite">
            <L>On udhaar:</L> <strong>{formatPaisa(onAccount)}</strong>
            <small>New balance {formatPaisa(customer.balance + onAccount)}</small>
          </div>
        )}

        {blocked.length > 0 && rows.length > 0 && (
          <ul className="blocked-reasons" aria-label="Before saving">
            {blocked.map((b) => (
              <li key={b}>{b}</li>
            ))}
          </ul>
        )}
        <button type="button" className="big-button" aria-disabled={busy || blocked.length > 0} disabled={busy || rows.length === 0} onClick={() => void save(false)}>
          {busy ? t("Saving…") : <L>Save bill</L>} <kbd>F10</kbd>
        </button>
        <div className="pay-actions">
          <button type="button" className="secondary" disabled={busy || rows.length === 0} onClick={() => void save(true)}>
            <L>Save & print</L> <kbd>Ctrl+P</kbd>
          </button>
          <button type="button" className="secondary" disabled={busy || rows.length === 0} onClick={onHold} title="Keep this bill aside and serve the next customer">
            <L>Hold bill</L>
          </button>
          <button type="button" className="secondary" disabled={rows.length === 0} onClick={() => setConfirmClear(true)}>
            <L>Clear bill</L>
          </button>
        </div>
      </aside>

      {confirmClear && (
        <Confirm
          title="Clear this bill?"
          confirmLabel="Yes, clear it"
          danger
          onCancel={() => setConfirmClear(false)}
          onConfirm={() => {
            reset();
            setConfirmClear(false);
            scanRef.current?.focus();
          }}
        >
          <p>
            {rows.length} item{rows.length === 1 ? "" : "s"} will be removed from the screen. Nothing has been saved for this bill yet.
          </p>
        </Confirm>
      )}
    </div>
  );
}
