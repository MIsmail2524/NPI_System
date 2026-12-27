import { L } from "./i18n";
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, Customer, Product } from "./api";
import { storeDraft } from "./BillForm";
import { CustomerPicker } from "./CustomerPicker";
import { Confirm, EmptyState, MoneyInput, QtyStepper } from "./fields";
import { formatPaisa, formatPhone, parseRupees, rupeeText } from "./money";
import { ProductFinder } from "./ProductFinder";
import { daysLeft, lineAmount, localToday, Quotation, quoteToDraft, quoteTotal, QUOTE_STATUS } from "./quotes";
import { openScreen } from "./table";
import { friendly, useToast } from "./toast";

type Filter = "active" | "billed" | "declined" | "all";
type Line = { key: number; product: Product | null; description: string; quantity: string; unit: string; price: string; discount: string };
let lineKey = 1;

const VALID_DAYS = [3, 7, 15, 30];

/** Estimates for contractors and builders: make, send, then bill at the quoted prices. */
export function Quotes({ refreshKey }: { refreshKey: number }) {
  const toast = useToast();
  const [filter, setFilter] = useState<Filter>("active");
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<Quotation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<Quotation | null>(null);
  const [making, setMaking] = useState<Line[] | null>(null);

  const load = useCallback(() => {
    api
      .online<Quotation[]>("GET", `/v1/quotations?status=${filter}`)
      .then((r) => {
        setRows(Array.isArray(r) ? r : []);
        setError(null);
      })
      .catch((e) => setError(`${friendly(e)} Quotations need an internet connection.`));
  }, [filter]);
  useEffect(load, [load, refreshKey]);

  const today = localToday();
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    const digits = q.replace(/\D/g, "").replace(/^0/, "");
    return rows.filter(
      (r) =>
        r.party_name.toLowerCase().includes(q) ||
        `q-${r.number}`.includes(q) ||
        String(r.number) === q ||
        (digits.length >= 3 && (r.party_phone ?? "").includes(digits)) ||
        r.lines.some((l) => l.description.toLowerCase().includes(q)),
    );
  }, [rows, query]);

  async function step(q: Quotation, status: Quotation["status"]) {
    try {
      await api.online("POST", `/v1/quotations/${q.id}/status`, { status });
      toast("ok", `Quotation Q-${q.number}: ${QUOTE_STATUS[status].toLowerCase()}.`);
      setOpen({ ...q, status });
      load();
    } catch (e) {
      toast("error", `Not changed: ${friendly(e)}`);
    }
  }

  async function send(q: Quotation) {
    try {
      await api.online("POST", `/v1/quotations/${q.id}/send`);
      toast("ok", `Quotation Q-${q.number} is going to ${formatPhone(q.party_phone)} on WhatsApp.`);
    } catch (e) {
      toast("error", `Not sent: ${friendly(e)}`);
    }
  }

  async function bill(q: Quotation) {
    // Find the same products (by id) so the sale moves stock as usual.
    const products = new Map<string, Product>();
    await Promise.all(
      q.lines
        .filter((l) => l.product_id)
        .map((l) =>
          api
            .findProducts(l.description, null)
            .then((found) => found.filter((p) => p.id === l.product_id).forEach((p) => products.set(p.id, p)))
            .catch(() => undefined),
        ),
    );
    const customer = q.customer_id ? await api.customer(q.customer_id).catch(() => null) : null;
    const { draft, missing } = quoteToDraft(q, products, customer);
    storeDraft(draft);
    if (missing > 0) toast("warn", `${missing} item(s) were renamed or removed; they go on the bill as items not in the list.`);
    openScreen("sale");
  }

  return (
    <section className="split quotes">
      <div className="list-pane">
        <div className="toolbar">
          <input type="search" placeholder="Name, phone, Q-number or item" aria-label="Find a quotation" value={query} onChange={(e) => setQuery(e.target.value)} />
          <button
            onClick={() => {
              setOpen(null);
              setMaking([]);
            }}
          >
            + New
          </button>
        </div>
        <div className="chips" role="group" aria-label="Show">
          {(
            [
              ["active", "Open & accepted"],
              ["billed", "Billed"],
              ["declined", "Declined"],
              ["all", "All"],
            ] as const
          ).map(([k, label]) => (
            <button key={k} type="button" className={`chip ${filter === k ? "on" : ""}`} aria-pressed={filter === k} onClick={() => setFilter(k)}>
              {label}
            </button>
          ))}
        </div>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <ul className="list">
          {shown.map((q) => {
            const left = daysLeft(q.valid_until, today);
            const expired = left < 0 && (q.status === "open" || q.status === "accepted");
            return (
              <li key={q.id} className={open?.id === q.id ? "open" : ""}>
                <button
                  onClick={() => {
                    setMaking(null);
                    setOpen(q);
                  }}
                >
                  <span>
                    <strong>
                      Q-{q.number} · {q.party_name}
                    </strong>
                    <small>
                      {q.lines.length} item{q.lines.length === 1 ? "" : "s"} · {q.created_at.slice(0, 10)}
                    </small>
                  </span>
                  <span>
                    {formatPaisa(q.total)}
                    <small className={`status-pill ${expired ? "failed" : q.status === "billed" ? "sent" : q.status === "declined" ? "" : "queued"}`}>
                      {expired ? "expired" : QUOTE_STATUS[q.status]}
                    </small>
                  </span>
                </button>
              </li>
            );
          })}
          {shown.length === 0 && !error && <li className="empty">{rows.length ? "No quotation matches." : "No quotations here yet. Press + New."}</li>}
        </ul>
      </div>
      <div className="detail-pane">
        {making && (
          <QuoteForm
            initial={making}
            onCancel={() => setMaking(null)}
            onSaved={(number) => {
              setMaking(null);
              toast("ok", `Quotation Q-${number} saved.`);
              setFilter("active");
              load();
            }}
          />
        )}
        {!making && open && (
          <QuoteDetail
            q={open}
            today={today}
            onStep={(s) => void step(open, s)}
            onSend={() => void send(open)}
            onBill={() => void bill(open)}
            onCopy={() => {
              setMaking(
                open.lines.map((l) => ({
                  key: lineKey++,
                  product: null,
                  description: l.description,
                  quantity: String(l.quantity),
                  unit: l.unit,
                  price: rupeeText(l.unit_price),
                  discount: l.discount ? rupeeText(l.discount) : "",
                })),
              );
              setOpen(null);
            }}
          />
        )}
        {!making && !open && (
          <EmptyState
            title="Quotations"
            text="Give a contractor or builder a priced list. Send it on WhatsApp, and when they agree, bill it at the same prices in one click."
            action={{ label: "New quotation", run: () => setMaking([]) }}
          />
        )}
      </div>
    </section>
  );
}

function QuoteDetail({
  q,
  today,
  onStep,
  onSend,
  onBill,
  onCopy,
}: {
  q: Quotation;
  today: string;
  onStep: (s: Quotation["status"]) => void;
  onSend: () => void;
  onBill: () => void;
  onCopy: () => void;
}) {
  const [declining, setDeclining] = useState(false);
  const left = daysLeft(q.valid_until, today);
  const live = q.status === "open" || q.status === "accepted";
  return (
    <div className="card quote-paper print-area">
      <div className="card-head">
        <h2>
          Quotation Q-{q.number}
        </h2>
        <span className={`status-pill ${q.status === "billed" ? "sent" : live && left < 0 ? "failed" : "queued"}`}>
          {live && left < 0 ? "expired" : QUOTE_STATUS[q.status]}
          {q.bill_number ? ` · ${q.bill_number}` : ""}
        </span>
      </div>
      <p>
        For <strong>{q.party_name}</strong>
        {q.party_phone ? ` · ${formatPhone(q.party_phone)}` : ""}
        <br />
        <small>
          Made {q.created_at.slice(0, 10)}
          {q.created_by_name ? ` by ${q.created_by_name}` : ""} · prices valid until {q.valid_until}
          {live && (left >= 0 ? ` (${left} day${left === 1 ? "" : "s"} left)` : " (expired: check prices before billing)")}
        </small>
      </p>
      <table>
        <thead>
          <tr>
            <th>Item</th>
            <th className="num">Qty</th>
            <th className="num">Price</th>
            <th className="num">Discount</th>
            <th className="num">Amount</th>
          </tr>
        </thead>
        <tbody>
          {q.lines.map((l, i) => (
            <tr key={i}>
              <td>{l.description}</td>
              <td className="num">
                {l.quantity} {l.unit}
              </td>
              <td className="num">{formatPaisa(l.unit_price)}</td>
              <td className="num">{l.discount ? formatPaisa(l.discount) : "—"}</td>
              <td className="num">{formatPaisa(l.amount)}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <td colSpan={4}>
              <strong>Total</strong>
            </td>
            <td className="num">
              <strong>{formatPaisa(q.total)}</strong>
            </td>
          </tr>
        </tfoot>
      </table>
      {q.note && <p className="hint">Note: {q.note}</p>}
      <div className="actions no-print">
        {live && (
          <button type="button" onClick={onBill} title="Open New sale with these items and prices">
            <L>Bill it</L>
          </button>
        )}
        {q.status === "open" && (
          <button type="button" className="secondary" onClick={() => onStep("accepted")}>
            <L>Customer agreed</L>
          </button>
        )}
        {live && (
          <button type="button" className="secondary" onClick={() => setDeclining(true)}>
            Declined
          </button>
        )}
        {q.status === "declined" && (
          <button type="button" className="secondary" onClick={() => onStep("open")}>
            Reopen
          </button>
        )}
        {q.party_phone && (
          <button type="button" className="secondary" onClick={onSend}>
            <L>Send on WhatsApp</L>
          </button>
        )}
        <button type="button" className="secondary" onClick={() => window.print()}>
          Print
        </button>
        <button type="button" className="secondary" onClick={onCopy} title="Start a new quotation with these items">
          <L>Copy as new</L>
        </button>
      </div>
      {declining && (
        <Confirm
          title={`Mark Q-${q.number} as declined?`}
          confirmLabel="Yes, declined"
          onCancel={() => setDeclining(false)}
          onConfirm={() => {
            setDeclining(false);
            onStep("declined");
          }}
        >
          <p>You can reopen it later if the customer comes back.</p>
        </Confirm>
      )}
    </div>
  );
}

function QuoteForm({ initial, onCancel, onSaved }: { initial: Line[]; onCancel: () => void; onSaved: (number: number) => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [tier, setTier] = useState<"retail" | "wholesale">("retail");
  const [lines, setLines] = useState<Line[]>(initial);
  const [days, setDays] = useState(7);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [id] = useState(() => crypto.randomUUID());

  const amounts = lines.map((l) => lineAmount(Number(l.quantity), parseRupees(l.price), l.discount.trim() ? parseRupees(l.discount) : 0));
  const total = quoteTotal(amounts);

  function add(p: Product) {
    const price = tier === "wholesale" && p.wholesale_price !== null ? p.wholesale_price : p.retail_price;
    setLines((ls) => [...ls, { key: lineKey++, product: p, description: p.name, quantity: "1", unit: p.base_unit, price: rupeeText(price), discount: "" }]);
  }
  const update = (i: number, patch: Partial<Line>) => setLines((ls) => ls.map((l, j) => (j === i ? { ...l, ...patch } : l)));

  async function save() {
    if (!customer && !name.trim()) return setProblem("Choose a customer or type the name.");
    if (lines.length === 0) return setProblem("Add at least one item.");
    const bad = amounts.findIndex((a) => a === null);
    if (bad >= 0) return setProblem(`Check line ${bad + 1}: quantity above zero, a price, and a discount not more than the line.`);
    if (lines.some((l) => !l.description.trim())) return setProblem("Every line needs an item name.");
    setProblem(null);
    setBusy(true);
    try {
      const r = await api.online<{ number: number }>("POST", "/v1/quotations", {
        id,
        customer_id: customer?.id ?? null,
        party_name: customer ? null : name.trim(),
        party_phone: customer ? null : phone.trim() || null,
        valid_days: days,
        note: note.trim() || null,
        lines: lines.map((l) => ({
          product_id: l.product?.id ?? null,
          description: l.description.trim(),
          quantity: Number(l.quantity),
          unit: l.unit.trim() || "pc",
          unit_price: parseRupees(l.price) ?? 0,
          discount: l.discount.trim() ? parseRupees(l.discount) ?? 0 : 0,
        })),
      });
      onSaved(r.number);
    } catch (e) {
      setProblem(`Not saved: ${friendly(e)}`);
      setBusy(false);
    }
  }

  return (
    <div className="card quote-form">
      <div className="card-head">
        <h2>
          <L>New quotation</L>
        </h2>
        <div className="segmented small" role="radiogroup" aria-label="Prices">
          {(["retail", "wholesale"] as const).map((t) => (
            <button key={t} type="button" role="radio" aria-checked={tier === t} className={tier === t ? "on" : ""} onClick={() => setTier(t)}>
              {t === "retail" ? "Retail prices" : "Wholesale prices"}
            </button>
          ))}
        </div>
      </div>
      <CustomerPicker label="Customer (or type a name below)" value={customer} onChange={setCustomer} />
      {!customer && (
        <div className="grid">
          <label>
            Name (contractor, builder, site)
            <input value={name} maxLength={200} onChange={(e) => setName(e.target.value)} />
          </label>
          <label>
            Phone (to send it on WhatsApp)
            <input inputMode="tel" placeholder="03xx xxxxxxx" value={phone} onChange={(e) => setPhone(e.target.value)} />
          </label>
        </div>
      )}
      <ProductFinder onPick={add} label="Add item: scan, or search name / code" />
      <button
        type="button"
        className="link"
        onClick={() => setLines((ls) => [...ls, { key: lineKey++, product: null, description: "", quantity: "1", unit: "pc", price: "", discount: "" }])}
      >
        + Item not in the list
      </button>
      {lines.length > 0 ? (
        <table className="cart">
          <thead>
            <tr>
              <th>Item</th>
              <th>Qty</th>
              <th>Unit</th>
              <th>Price (Rs)</th>
              <th>Discount (Rs)</th>
              <th className="num">Amount</th>
              <th aria-label="Remove" />
            </tr>
          </thead>
          <tbody>
            {lines.map((l, i) => (
              <tr key={l.key} className={amounts[i] === null ? "has-error" : ""}>
                <td>
                  {l.product ? (
                    <strong>{l.description}</strong>
                  ) : (
                    <input aria-label="Item name" placeholder="Item name" value={l.description} onChange={(e) => update(i, { description: e.target.value })} />
                  )}
                </td>
                <td>
                  <QtyStepper label={`quantity of ${l.description || "item"}`} value={l.quantity} onChange={(v) => update(i, { quantity: v })} />
                </td>
                <td>
                  <input className="short" aria-label="Unit" value={l.unit} onChange={(e) => update(i, { unit: e.target.value })} />
                </td>
                <td>
                  <MoneyInput aria-label={`Price of ${l.description || "item"}`} value={l.price} onChange={(v) => update(i, { price: v })} />
                </td>
                <td>
                  <MoneyInput aria-label={`Discount on ${l.description || "item"}`} placeholder="0" value={l.discount} onChange={(v) => update(i, { discount: v })} />
                </td>
                <td className="num">{amounts[i] === null ? "—" : formatPaisa(amounts[i] as number)}</td>
                <td>
                  <button type="button" className="icon-button" aria-label={`Remove ${l.description || "item"}`} onClick={() => setLines(lines.filter((_, j) => j !== i))}>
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
      <div className="quote-foot">
        <fieldset className="choices">
          <legend>Prices valid for</legend>
          <div className="chips">
            {VALID_DAYS.map((d) => (
              <button key={d} type="button" className={`chip ${days === d ? "on" : ""}`} aria-pressed={days === d} onClick={() => setDays(d)}>
                {d} days
              </button>
            ))}
          </div>
        </fieldset>
        <label>
          Note (site, delivery, payment terms)
          <input value={note} maxLength={500} onChange={(e) => setNote(e.target.value)} />
        </label>
        <p className="quote-total" aria-live="polite">
          Total <strong>{total === null ? "—" : formatPaisa(total)}</strong>
        </p>
      </div>
      {problem && (
        <p role="alert" className="error">
          ⚠ {problem}
        </p>
      )}
      <div className="actions">
        <button type="button" className="big-button" disabled={busy} onClick={() => void save()}>
          {busy ? "Saving…" : <L>Save quotation</L>}
        </button>
        <button type="button" className="secondary" onClick={onCancel}>
          Cancel
        </button>
      </div>
      <p className="hint small">Nothing is charged and no stock moves until the quotation is billed.</p>
    </div>
  );
}
