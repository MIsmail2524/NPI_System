import { L } from "./i18n";
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, Customer, Supplier } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { Confirm, EmptyState, MoneyInput, QtyStepper } from "./fields";
import { formatPaisa, formatPhone, parseRupees } from "./money";
import { localToday, nextSpecialStep, SpecialOrder, SPECIAL_STEPS } from "./quotes";
import { CustomerLink } from "./table";
import { friendly, useToast } from "./toast";

const NEXT_LABEL: Record<string, string> = {
  ordered: "Ordered from supplier",
  arrived: "It has arrived",
  collected: "Customer collected it",
};

/** Items a customer wants that the shop does not stock: asked for → ordered → arrived → collected. */
export function SpecialOrders({ refreshKey }: { refreshKey: number }) {
  const toast = useToast();
  const [rows, setRows] = useState<SpecialOrder[]>([]);
  const [all, setAll] = useState(false);
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [suppliers, setSuppliers] = useState<Supplier[]>([]);
  const [ordering, setOrdering] = useState<SpecialOrder | null>(null);
  const [cancelling, setCancelling] = useState<SpecialOrder | null>(null);

  const load = useCallback(() => {
    api
      .online<SpecialOrder[]>("GET", `/v1/special-orders${all ? "?status=all" : ""}`)
      .then((r) => {
        setRows(Array.isArray(r) ? r : []);
        setError(null);
      })
      .catch((e) => setError(`${friendly(e)} Special orders need an internet connection.`));
  }, [all]);
  useEffect(load, [load, refreshKey]);
  useEffect(() => {
    api.suppliers().then(setSuppliers).catch(() => setSuppliers([]));
  }, []);

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    return rows.filter((r) => [r.party_name, r.item, r.supplier_name ?? "", `#${r.number}`].some((v) => v.toLowerCase().includes(q)));
  }, [rows, query]);
  const today = localToday();
  const columns = SPECIAL_STEPS.slice(0, 3).map((s) => ({ ...s, items: shown.filter((r) => r.status === s.id) }));
  const done = shown.filter((r) => r.status === "collected" || r.status === "cancelled");

  async function move(o: SpecialOrder, status: SpecialOrder["status"], extra: Record<string, unknown> = {}) {
    try {
      await api.online("POST", `/v1/special-orders/${o.id}/status`, { status, ...extra });
      const told = o.party_phone && (status === "ordered" || status === "arrived") ? " The customer gets a WhatsApp message." : "";
      toast("ok", `#${o.number} ${o.item}: ${status === "cancelled" ? "cancelled" : NEXT_LABEL[status]?.toLowerCase() ?? status}.${told}`);
      load();
    } catch (e) {
      toast("error", `Not changed: ${friendly(e)}`);
    }
  }

  return (
    <section className="reports special-orders">
      <div className="card wide">
        <div className="card-head">
          <h2>
            <L>Special orders</L>
          </h2>
          <div className="actions">
            <label className="check">
              <input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> Show old ones too
            </label>
            <button type="button" onClick={() => setAdding(true)}>
              <L>+ New special order</L>
            </button>
          </div>
        </div>
        <p className="hint">
          For things you do not keep in stock: write what the customer wants, order it from a supplier, and the customer hears on WhatsApp when it is ordered and when it
          arrives. Take any advance with Receive payment on the customer&apos;s screen; receive the goods in Purchases.
        </p>
        <label className="table-search">
          Find
          <input type="search" placeholder="Customer, item, supplier or #number" value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        {adding && (
          <NewSpecial
            suppliers={suppliers}
            onCancel={() => setAdding(false)}
            onSaved={(n) => {
              setAdding(false);
              toast("ok", `Special order #${n} saved.`);
              load();
            }}
          />
        )}
        <div className="board">
          {columns.map((c) => (
            <section key={c.id} className="board-col" aria-label={c.label}>
              <h3>
                <L>{c.label}</L> <span className="chip-count">{c.items.length}</span>
              </h3>
              {c.items.map((o) => {
                const next = nextSpecialStep(o.status);
                const late = o.status === "ordered" && o.expected_on !== null && o.expected_on < today;
                return (
                  <article key={o.id} className={`board-card ${late ? "late" : ""}`}>
                    <strong>
                      #{o.number} {o.item}
                    </strong>
                    <span>
                      {o.quantity} {o.unit}
                      {o.quoted_price !== null ? ` · ${formatPaisa(o.quoted_price)} each` : ""}
                    </span>
                    <span>
                      {o.customer_id ? <CustomerLink id={o.customer_id}>{o.party_name}</CustomerLink> : o.party_name}
                      {o.party_phone ? ` · ${formatPhone(o.party_phone)}` : " · no phone"}
                    </span>
                    {o.supplier_name && <small>From {o.supplier_name}</small>}
                    {o.expected_on && <small className={late ? "owes" : ""}>Expected {o.expected_on}{late ? " (late: call the supplier)" : ""}</small>}
                    {o.note && <small>{o.note}</small>}
                    <div className="actions">
                      {next && (
                        <button type="button" onClick={() => (next === "ordered" ? setOrdering(o) : void move(o, next))}>
                          <L>{NEXT_LABEL[next]}</L>
                        </button>
                      )}
                      <button type="button" className="secondary" onClick={() => setCancelling(o)}>
                        Cancel
                      </button>
                    </div>
                  </article>
                );
              })}
              {c.items.length === 0 && <p className="empty">None</p>}
            </section>
          ))}
        </div>
        {done.length > 0 && (
          <details className="more">
            <summary>
              Collected and cancelled ({done.length})
            </summary>
            <ul className="plain-list">
              {done.map((o) => (
                <li key={o.id}>
                  #{o.number} {o.item} · {o.party_name} · <span className={`status-pill ${o.status === "collected" ? "sent" : ""}`}>{o.status}</span>
                </li>
              ))}
            </ul>
          </details>
        )}
        {rows.length === 0 && !error && !adding && (
          <EmptyState title="No special orders" text="When a customer asks for something you do not stock, note it here." action={{ label: "New special order", run: () => setAdding(true) }} />
        )}
      </div>
      {ordering && (
        <OrderDialog
          order={ordering}
          suppliers={suppliers}
          onCancel={() => setOrdering(null)}
          onSave={(supplierId, expected) => {
            const o = ordering;
            setOrdering(null);
            void move(o, "ordered", { supplier_id: supplierId || null, expected_on: expected || null });
          }}
        />
      )}
      {cancelling && (
        <Confirm
          title={`Cancel special order #${cancelling.number}?`}
          confirmLabel="Yes, cancel it"
          danger
          onCancel={() => setCancelling(null)}
          onConfirm={() => {
            const o = cancelling;
            setCancelling(null);
            void move(o, "cancelled");
          }}
        >
          <p>
            {cancelling.item} for {cancelling.party_name}. If you took an advance, return it from the customer&apos;s screen.
          </p>
        </Confirm>
      )}
    </section>
  );
}

function OrderDialog({
  order,
  suppliers,
  onCancel,
  onSave,
}: {
  order: SpecialOrder;
  suppliers: Supplier[];
  onCancel: () => void;
  onSave: (supplierId: string, expected: string) => void;
}) {
  const [supplierId, setSupplierId] = useState(order.supplier_id ?? "");
  const [expected, setExpected] = useState("");
  return (
    <Confirm title={`Ordered #${order.number} from a supplier`} confirmLabel="Save" onCancel={onCancel} onConfirm={() => onSave(supplierId, expected)}>
      <label>
        Supplier
        <select value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
          <option value="">Not saying</option>
          {suppliers.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </label>
      <label>
        Expected on
        <input type="date" min={localToday()} value={expected} onChange={(e) => setExpected(e.target.value)} />
      </label>
      <p className="hint small">{order.party_phone ? "The customer gets a WhatsApp message with this date." : "No phone number, so no message goes out."}</p>
    </Confirm>
  );
}

function NewSpecial({ suppliers, onCancel, onSaved }: { suppliers: Supplier[]; onCancel: () => void; onSaved: (number: number) => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [item, setItem] = useState("");
  const [quantity, setQuantity] = useState("1");
  const [unit, setUnit] = useState("pc");
  const [price, setPrice] = useState("");
  const [supplierId, setSupplierId] = useState("");
  const [note, setNote] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [id] = useState(() => crypto.randomUUID());

  async function save() {
    const q = Number(quantity);
    if (!customer && !name.trim()) return setProblem("Choose a customer or type the name.");
    if (!item.trim()) return setProblem("Write what the customer wants (make, size, colour).");
    if (!Number.isInteger(q) || q <= 0) return setProblem("Quantity must be a whole number above zero.");
    const quoted = price.trim() ? parseRupees(price) : null;
    if (price.trim() && quoted === null) return setProblem("Price must be like 1850 or 1850.50.");
    setBusy(true);
    try {
      const r = await api.online<{ number: number }>("POST", "/v1/special-orders", {
        id,
        customer_id: customer?.id ?? null,
        party_name: customer ? null : name.trim(),
        party_phone: customer ? null : phone.trim() || null,
        item: item.trim(),
        quantity: q,
        unit: unit.trim() || "pc",
        quoted_price: quoted,
        supplier_id: supplierId || null,
        note: note.trim() || null,
      });
      onSaved(r.number);
    } catch (e) {
      setProblem(`Not saved: ${friendly(e)}`);
      setBusy(false);
    }
  }

  return (
    <div className="card special-form">
      <h3>New special order</h3>
      <CustomerPicker label="Customer (or type a name below)" value={customer} onChange={setCustomer} />
      <div className="grid">
        {!customer && (
          <>
            <label>
              Name
              <input value={name} maxLength={200} onChange={(e) => setName(e.target.value)} />
            </label>
            <label>
              Phone (for the WhatsApp updates)
              <input inputMode="tel" placeholder="03xx xxxxxxx" value={phone} onChange={(e) => setPhone(e.target.value)} />
            </label>
          </>
        )}
        <label className="wide-field">
          What they want (make, size, colour)
          <input autoFocus value={item} maxLength={200} placeholder="e.g. Grohe kitchen mixer, chrome" onChange={(e) => setItem(e.target.value)} />
        </label>
        <label>
          Quantity
          <QtyStepper label="quantity" value={quantity} onChange={setQuantity} />
        </label>
        <label>
          Unit
          <input value={unit} maxLength={20} onChange={(e) => setUnit(e.target.value)} />
        </label>
        <label>
          Price told to the customer (each, optional)
          <MoneyInput value={price} onChange={setPrice} placeholder="0" />
        </label>
        <label>
          Supplier (if known)
          <select value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
            <option value="">Not yet</option>
            {suppliers.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
        <label className="wide-field">
          Note
          <input value={note} maxLength={500} placeholder="e.g. needs it before Friday, advance Rs 2,000 taken" onChange={(e) => setNote(e.target.value)} />
        </label>
      </div>
      {problem && (
        <p role="alert" className="error">
          ⚠ {problem}
        </p>
      )}
      <div className="actions">
        <button type="button" disabled={busy} onClick={() => void save()}>
          {busy ? "Saving…" : "Save special order"}
        </button>
        <button type="button" className="secondary" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
