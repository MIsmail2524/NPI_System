import { FormEvent, useEffect, useState } from "react";
import { api, Customer, Frequency, RecoveryPlan, StatementLine } from "./api";
import { formatPaisa, parseRupees, rupeeText } from "./money";

const FREQUENCIES: [Frequency, string][] = [
  ["daily", "Daily"],
  ["weekly", "Weekly"],
  ["fortnightly", "Every 15 days"],
  ["monthly", "Monthly"],
];

const KIND_LABEL: Record<string, string> = {
  bill: "Bill",
  payment: "Payment",
  installment_sale: "Installment sale",
  installment_payment: "Installment payment",
};

export function Customers({ refreshKey, onChanged }: { refreshKey: number; onChanged: () => void }) {
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<Customer[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.searchCustomers(query).then(setRows).catch((e) => setError(String(e)));
  }, [query, refreshKey]);

  return (
    <section className="split">
      <div className="list-pane">
        <div className="toolbar">
          <input
            autoFocus
            type="search"
            placeholder="Search name, phone or area"
            aria-label="Search customers"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button onClick={() => setAdding(true)}>New customer</button>
        </div>
        {error && <p role="alert" className="error">{error}</p>}
        <ul className="list" role="listbox" aria-label="Customers">
          {rows.map((c) => (
            <li key={c.id}>
              <button
                role="option"
                aria-selected={selected === c.id}
                className={selected === c.id ? "selected" : ""}
                onClick={() => {
                  setSelected(c.id);
                  setAdding(false);
                }}
              >
                <span>
                  <strong>{c.name}</strong>
                  <small>{[c.phone, c.area].filter(Boolean).join(" · ")}</small>
                </span>
                <span className={c.balance > 0 ? "owes" : ""}>{formatPaisa(c.balance)}</span>
              </button>
            </li>
          ))}
          {rows.length === 0 && <li className="empty">No customers found.</li>}
        </ul>
      </div>
      <div className="detail-pane">
        {adding ? (
          <CustomerForm
            onSaved={(id) => {
              setAdding(false);
              setSelected(id);
              onChanged();
            }}
            onCancel={() => setAdding(false)}
          />
        ) : selected ? (
          <CustomerDetail id={selected} refreshKey={refreshKey} onChanged={onChanged} />
        ) : (
          <p className="empty">Select a customer to see their statement.</p>
        )}
      </div>
    </section>
  );
}

function CustomerForm({ onSaved, onCancel }: { onSaved: (id: string) => void; onCancel: () => void }) {
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [cnic, setCnic] = useState("");
  const [area, setArea] = useState("");
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  const [phone2, setPhone2] = useState("");
  const [city, setCity] = useState("");
  const [allowCredit, setAllowCredit] = useState(true);
  const [frequency, setFrequency] = useState<Frequency | "">("");
  const [installment, setInstallment] = useState("");
  const [optIn, setOptIn] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    const amount = installment.trim() ? parseRupees(installment) : null;
    if (installment.trim() && (amount === null || amount <= 0)) {
      setError("Recovery amount must be like 500 or 500.50");
      return;
    }
    try {
      onSaved(
        await api.saveCustomer({
          name, phone, cnic, area, address, code, phone2, city,
          allow_credit: allowCredit,
          recovery_frequency: frequency || null,
          recovery_amount: frequency ? amount : null,
          recovery_anchor: frequency ? new Date().toISOString().slice(0, 10) : null,
          marketing_opt_in: optIn,
        }),
      );
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <form className="card" onSubmit={submit}>
      <h2>New customer</h2>
      <label>
        Name
        <input autoFocus required maxLength={200} value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label>
        Phone
        <input inputMode="tel" value={phone} onChange={(e) => setPhone(e.target.value)} />
      </label>
      <label>
        Customer number
        <input value={code} onChange={(e) => setCode(e.target.value)} />
      </label>
      <label>
        Second phone
        <input inputMode="tel" value={phone2} onChange={(e) => setPhone2(e.target.value)} />
      </label>
      <label>
        City
        <input value={city} onChange={(e) => setCity(e.target.value)} />
      </label>
      <label className="check">
        <input type="checkbox" checked={allowCredit} onChange={(e) => setAllowCredit(e.target.checked)} /> Allow credit
        (udhaar)
      </label>
      <label>
        Recovery
        <select value={frequency} onChange={(e) => setFrequency(e.target.value as Frequency | "")}>
          <option value="">No fixed schedule</option>
          {FREQUENCIES.map(([f, label]) => (
            <option key={f} value={f}>
              {label}
            </option>
          ))}
        </select>
      </label>
      {frequency && (
        <label>
          Amount each time (Rs, blank = full balance)
          <input inputMode="decimal" value={installment} onChange={(e) => setInstallment(e.target.value)} />
        </label>
      )}
      <label className="check">
        <input type="checkbox" checked={optIn} onChange={(e) => setOptIn(e.target.checked)} /> Agrees to marketing
        messages on WhatsApp
      </label>
      <label>
        CNIC
        <input placeholder="12345-1234567-1" value={cnic} onChange={(e) => setCnic(e.target.value)} />
      </label>
      <label>
        Area
        <input value={area} onChange={(e) => setArea(e.target.value)} />
      </label>
      <label>
        Address
        <input value={address} onChange={(e) => setAddress(e.target.value)} />
      </label>
      {error && <p role="alert" className="error">{error}</p>}
      <div className="actions">
        <button type="submit">Save</button>
        <button type="button" className="secondary" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}

function CustomerDetail({ id, refreshKey, onChanged }: { id: string; refreshKey: number; onChanged: () => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [lines, setLines] = useState<StatementLine[]>([]);
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState<"cash" | "bank">("cash");
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    api.customer(id).then(setCustomer);
    api.statement(id).then(setLines);
  }, [id, refreshKey]);

  async function receive(e: FormEvent) {
    e.preventDefault();
    const paisa = parseRupees(amount);
    if (paisa === null || paisa <= 0) {
      setMessage("Enter an amount like 1500 or 1500.50");
      return;
    }
    try {
      await api.recordPaymentBy(id, paisa, method);
      setAmount("");
      setMessage(`Received ${formatPaisa(paisa)}.`);
      onChanged();
    } catch (err) {
      setMessage(String(err));
    }
  }

  if (!customer) return null;
  return (
    <div className="card">
      <h2>{customer.name}</h2>
      <p className="balance">
        Balance: <strong className={customer.balance > 0 ? "owes" : ""}>{formatPaisa(customer.balance)}</strong>
      </p>
      <form className="inline" onSubmit={receive}>
        <label>
          Receive payment (Rs)
          <input inputMode="decimal" value={amount} onChange={(e) => setAmount(e.target.value)} />
        </label>
        <label>
          Method
          <select value={method} onChange={(e) => setMethod(e.target.value as "cash" | "bank")}>
            <option value="cash">Cash</option>
            <option value="bank">Card / bank / JazzCash</option>
          </select>
        </label>
        <button type="submit">Receive</button>
      </form>
      {message && <p role="status">{message}</p>}
      <RecoverySchedule id={id} />
      <table>
        <thead>
          <tr>
            <th>Date</th>
            <th>Entry</th>
            <th className="num">Amount</th>
            <th className="num">Balance</th>
            <th>Synced</th>
          </tr>
        </thead>
        <tbody>
          {lines.map((l) => (
            <tr key={l.id}>
              <td>{l.occurred_at.slice(0, 10)}</td>
              <td>{KIND_LABEL[l.kind] ?? l.kind}</td>
              <td className="num">{formatPaisa(l.delta)}</td>
              <td className="num">{formatPaisa(l.running_balance)}</td>
              <td>{l.synced ? "✓" : "pending"}</td>
            </tr>
          ))}
          {lines.length === 0 && (
            <tr>
              <td colSpan={5} className="empty">
                No entries yet.
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

/** Collection schedule and marketing consent (owner/manager, online). */
function RecoverySchedule({ id }: { id: string }) {
  const [plan, setPlan] = useState<RecoveryPlan | null>(null);
  const [amount, setAmount] = useState("");
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    setMessage(null);
    api
      .online<RecoveryPlan>("GET", `/v1/customers/${id}/recovery`)
      .then((p) => {
        setPlan(p);
        setAmount(rupeeText(p.amount));
      })
      .catch(() => setPlan(null));
  }, [id]);

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!plan) return;
    const paisa = amount.trim() ? parseRupees(amount) : null;
    if (amount.trim() && (paisa === null || paisa <= 0)) return setMessage("Amount must be like 500 or 500.50");
    try {
      const saved = await api.online<RecoveryPlan>("PUT", `/v1/customers/${id}/recovery`, {
        ...plan,
        amount: plan.frequency ? paisa : null,
        anchor: plan.frequency ? (plan.anchor ?? new Date().toISOString().slice(0, 10)) : null,
      });
      setPlan(saved);
      setMessage("Schedule saved.");
    } catch (err) {
      setMessage(String(err));
    }
  }

  if (!plan) return null;
  return (
    <form className="inline" onSubmit={save}>
      <label>
        Recovery
        <select
          value={plan.frequency ?? ""}
          onChange={(e) => setPlan({ ...plan, frequency: (e.target.value || null) as Frequency | null })}
        >
          <option value="">No fixed schedule</option>
          {FREQUENCIES.map(([f, label]) => (
            <option key={f} value={f}>
              {label}
            </option>
          ))}
        </select>
      </label>
      {plan.frequency && (
        <>
          <label>
            Amount (Rs)
            <input inputMode="decimal" placeholder="full balance" value={amount} onChange={(e) => setAmount(e.target.value)} />
          </label>
          <label>
            Starting
            <input type="date" value={plan.anchor ?? ""} onChange={(e) => setPlan({ ...plan, anchor: e.target.value || null })} />
          </label>
        </>
      )}
      <label className="check">
        <input
          type="checkbox"
          checked={plan.marketing_opt_in}
          onChange={(e) => setPlan({ ...plan, marketing_opt_in: e.target.checked })}
        />{" "}
        Marketing messages
      </label>
      <button type="submit" className="secondary">
        Save schedule
      </button>
      {message && <span role="status">{message}</span>}
    </form>
  );
}
