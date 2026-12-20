import { FormEvent, useRef, useState } from "react";
import { api, Customer } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { formatPaisa, parseRupees, rupeeText } from "./money";

type Entry = { name: string; amount: number; method: "cash" | "bank"; balance: number };

/** Quick entry of money customers paid (at the shop or brought by an agent). */
export function AddRecovery({ onChanged }: { onChanged: () => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState<"cash" | "bank">("cash");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [entries, setEntries] = useState<Entry[]>([]);
  const amountRef = useRef<HTMLInputElement>(null);

  function choose(c: Customer | null) {
    setCustomer(c);
    setError(null);
    if (c) requestAnimationFrame(() => amountRef.current?.focus());
  }

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!customer) return setError("Choose the customer first.");
    const paisa = parseRupees(amount);
    if (paisa === null || paisa <= 0) return setError("Enter an amount like 1500 or 1500.50.");
    setBusy(true);
    try {
      await api.recordPaymentBy(customer.id, paisa, method);
      setEntries((list) => [{ name: customer.name, amount: paisa, method, balance: customer.balance - paisa }, ...list]);
      setCustomer(null);
      setAmount("");
      setError(null);
      onChanged();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const total = entries.reduce((s, e) => s + e.amount, 0);

  return (
    <div className="recovery-entry">
      <form className="card" onSubmit={save} aria-label="Add recovery">
        <CustomerPicker label="Customer" value={customer} onChange={choose} autoFocus />
        <label>
          Amount paid (Rs)
          <input
            ref={amountRef}
            className="num big-input"
            inputMode="decimal"
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            disabled={!customer}
          />
        </label>
        {customer && customer.balance > 0 && (
          <button type="button" className="link" onClick={() => setAmount(rupeeText(customer.balance))}>
            Full balance {formatPaisa(customer.balance)}
          </button>
        )}
        <div className="segmented" role="radiogroup" aria-label="Paid by">
          {(["cash", "bank"] as const).map((m) => (
            <button key={m} type="button" role="radio" aria-checked={method === m} className={method === m ? "on" : ""} onClick={() => setMethod(m)}>
              {m === "cash" ? "Cash" : "Card / bank / JazzCash"}
            </button>
          ))}
        </div>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <button type="submit" className="big-button" disabled={busy || !customer}>
          Save recovery <kbd>Enter</kbd>
        </button>
      </form>

      <div className="card">
        <h2>Entered now</h2>
        {entries.length === 0 ? (
          <p className="hint">Saved recoveries appear here. Each one also sends the customer a WhatsApp receipt when WhatsApp is set up.</p>
        ) : (
          <>
            <table>
              <thead>
                <tr>
                  <th>Customer</th>
                  <th className="num">Amount</th>
                  <th>By</th>
                  <th className="num">Balance now</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((e, i) => (
                  <tr key={i}>
                    <td>{e.name}</td>
                    <td className="num">{formatPaisa(e.amount)}</td>
                    <td>{e.method === "cash" ? "Cash" : "Card / bank"}</td>
                    <td className={`num ${e.balance > 0 ? "owes" : ""}`}>{formatPaisa(e.balance)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <p className="balance">
              Total: <strong>{formatPaisa(total)}</strong> from {entries.length} customer(s)
            </p>
          </>
        )}
      </div>
    </div>
  );
}
