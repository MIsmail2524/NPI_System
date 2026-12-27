import { OldBills } from "./OldBills";
import { CustomerLink } from "./table";
import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, SaleRow } from "./api";
import { checkPayment } from "./billMath";
import { MoneyInput, useDialogFocus } from "./fields";
import { formatPaisa, rupeeText } from "./money";
import { friendly, useToast } from "./toast";

/** All bills, newest first, with what is still owed; payments are added here. */
export function Sales({ refreshKey, onChanged }: { refreshKey: number; onChanged: () => void }) {
  const [query, setQuery] = useState("");
  const [unpaidOnly, setUnpaidOnly] = useState(false);
  const [rows, setRows] = useState<SaleRow[]>([]);
  const [paying, setPaying] = useState<SaleRow | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const toast = useToast();

  const load = useCallback(() => {
    api.sales(query, unpaidOnly).then(setRows).catch((e) => setMessage(friendly(e)));
  }, [query, unpaidOnly]);
  useEffect(load, [load, refreshKey]);

  const owed = rows.reduce((s, r) => s + r.remaining, 0);

  return (
    <section className="reports">
      <div className="toolbar filters">
        <input
          autoFocus
          type="search"
          aria-label="Search bills"
          placeholder="Search bill number or customer"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <div className="segmented" role="radiogroup" aria-label="Show">
          {[
            [false, "All bills"],
            [true, "Still owed"],
          ].map(([v, label]) => (
            <button
              key={String(v)}
              type="button"
              role="radio"
              aria-checked={unpaidOnly === v}
              className={unpaidOnly === v ? "on" : ""}
              onClick={() => setUnpaidOnly(v as boolean)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
      {message && <p role="status">{message}</p>}
      {unpaidOnly && rows.length > 0 && (
        <p className="hint">
          {rows.length} bill(s) still owed: <strong className="owes">{formatPaisa(owed)}</strong>
        </p>
      )}
      <div className="card wide">
        <table>
          <thead>
            <tr>
              <th>Date</th>
              <th>Bill</th>
              <th>Customer</th>
              <th className="num">Total</th>
              <th className="num">Paid at sale</th>
              <th className="num">Still owed</th>
              <th aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id}>
                <td>{r.occurred_at.slice(0, 10)}</td>
                <td>
                  {r.number}
                  {!r.synced && <small className="hint">waiting to sync</small>}
                </td>
                <td>
                  {r.customer_id && r.customer_name ? (
                    <CustomerLink id={r.customer_id}>{r.customer_name}</CustomerLink>
                  ) : r.walk_in_name ? (
                    `${r.walk_in_name} (walk-in)`
                  ) : (
                    "Walk-in"
                  )}
                </td>
                <td className="num">{formatPaisa(r.total)}</td>
                <td className="num">{formatPaisa(r.paid_at_sale)}</td>
                <td className="num">
                  {r.remaining > 0 ? (
                    <span className="badge owes-badge">{formatPaisa(r.remaining)}</span>
                  ) : (
                    <span className="badge clear-badge">Paid</span>
                  )}
                </td>
                <td className="row-actions">
                  {r.remaining > 0 && r.customer_id && (
                    <button type="button" onClick={() => setPaying(r)}>
                      Add payment
                    </button>
                  )}
                  <button
                    type="button"
                    className="secondary"
                    onClick={() =>
                      api
                        .printReceipt(r.id)
                        .then(() => toast("ok", `Printed ${r.number} (marked DUPLICATE).`))
                        .catch((e) => toast("error", `Did not print: ${friendly(e)}`))
                    }
                  >
                    Print
                  </button>
                </td>
              </tr>
            ))}
            {rows.length === 0 && (
              <tr>
                <td colSpan={7} className="empty">
                  {unpaidOnly ? "Nothing is owed on any bill." : "No bills yet. Make one with New sale (F2)."}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
      <details className="card more">
        <summary>Old bills (from Candela)</summary>
        <OldBills />
      </details>
      {paying && (
        <PaymentDialog
          sale={paying}
          onClose={() => setPaying(null)}
          onSaved={(text) => {
            setPaying(null);
            toast("ok", text);
            onChanged();
          }}
        />
      )}
    </section>
  );
}

function PaymentDialog({ sale, onClose, onSaved }: { sale: SaleRow; onClose: () => void; onSaved: (text: string) => void }) {
  const [amount, setAmount] = useState(rupeeText(sale.remaining));
  const [method, setMethod] = useState<"cash" | "bank">("cash");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function save(e: FormEvent) {
    e.preventDefault();
    const check = checkPayment(amount, sale.remaining);
    if (check.paisa === null) return setError(`${check.problem}.`);
    const paisa = check.paisa;
    if (!sale.customer_id) return;
    setBusy(true);
    try {
      await api.recordPaymentBy(sale.customer_id, paisa, method);
      onSaved(`Received ${formatPaisa(paisa)} from ${sale.customer_name ?? "customer"} for bill ${sale.number}.`);
    } catch (err) {
      setError(`Not saved: ${friendly(err)}`);
      setBusy(false);
    }
  }

  const box = useDialogFocus<HTMLDivElement>();
  return (
    <div ref={box} className="overlay" role="dialog" aria-modal="true" aria-labelledby="pay-title" onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <form className="card dialog" onSubmit={save}>
        <h2 id="pay-title">Add payment</h2>
        <p>
          <strong>{sale.customer_name}</strong> · bill {sale.number}
          <small>Still owed on this bill: {formatPaisa(sale.remaining)}</small>
        </p>
        <label className="amount-label">
          Amount received
          <MoneyInput big autoFocus value={amount} onChange={setAmount} />
        </label>
        {checkPayment(amount, sale.remaining).warning && (
          <p className="warn-note">⚠ More than still owed on this bill. The extra goes to the customer's oldest other bills, then advance.</p>
        )}
        <div className="segmented" role="radiogroup" aria-label="Paid by">
          {(["cash", "bank"] as const).map((m) => (
            <button key={m} type="button" role="radio" aria-checked={method === m} className={method === m ? "on" : ""} onClick={() => setMethod(m)}>
              {m === "cash" ? "Cash" : "Card / bank"}
            </button>
          ))}
        </div>
        <p className="hint small">The payment goes to the customer's account; it settles their oldest bills first.</p>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <div className="actions">
          <button type="submit" disabled={busy}>
            Save payment
          </button>
          <button type="button" className="secondary" onClick={onClose}>
            Cancel <kbd>Esc</kbd>
          </button>
        </div>
      </form>
    </div>
  );
}
