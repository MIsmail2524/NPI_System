import { L, Name, t } from "./i18n";
import { FormEvent, useEffect, useRef, useState } from "react";
import { OldBills } from "./OldBills";
import { api, Customer, Frequency, RecoveryPlan, StatementLine } from "./api";
import { checkPayment } from "./billMath";
import { Avatar, BalanceBadge, EmptyState, Field, MoneyInput } from "./fields";
import { formatPaisa, parseRupees, rupeeText, formatPhone } from "./money";
import { friendly, useToast } from "./toast";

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


/** A polite udhaar reminder to paste into WhatsApp from the shop's own phone. */
export function reminderText(lang: "en" | "ur", name: string, shop: string, balance: number, format: (p: number) => string): string {
  const amount = format(balance);
  const from = shop.trim() || (lang === "ur" ? "دکان" : "the shop");
  if (lang === "ur") {
    return `السلام علیکم ${name}،\n${from} کی طرف سے یاد دہانی: آپ کے ذمے ${amount} باقی ہیں۔\nبراہ کرم سہولت کے مطابق ادائیگی کر دیں۔ شکریہ`;
  }
  return `Assalam o Alaikum ${name},\nA friendly reminder from ${from}: ${amount} is due on your account.\nPlease pay when convenient. Thank you!`;
}

export function Customers({ refreshKey, onChanged, openId }: { refreshKey: number; onChanged: () => void; openId?: string }) {
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<Customer[]>([]);
  const [selected, setSelected] = useState<string | null>(openId ?? null);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.searchCustomers(query).then(setRows).catch((e) => setError(friendly(e)));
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
            onKeyDown={(e) => {
              if (e.key === "Enter" && rows[0]) {
                setSelected(rows[0].id);
                setAdding(false);
              }
            }}
          />
          <button onClick={() => setAdding(true)} title="Add a new customer">
            + New
          </button>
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
                <Avatar name={c.name} />
                <span className="grow">
                  <strong>
                    <Name en={c.name} ur={c.name_ur} />
                  </strong>
                  <small>{[formatPhone(c.phone), c.area].filter(Boolean).join(" · ")}</small>
                </span>
                <BalanceBadge balance={c.balance} />
              </button>
            </li>
          ))}
          {rows.length === 0 && (
            <li>
              <EmptyState
                title={query ? `No customer matches "${query}"` : "No customers yet"}
                text={query ? "Check the spelling, or add them as a new customer." : "Add your first customer, or import them from Candela."}
                action={{ label: "+ Add customer", run: () => setAdding(true) }}
              />
            </li>
          )}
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
          <EmptyState title={t("Choose a customer")} text="Their balance, statement and a quick payment box appear here. Search on the left, or press Enter for the first match." />
        )}
      </div>
    </section>
  );
}

function CustomerForm({ onSaved, onCancel }: { onSaved: (id: string) => void; onCancel: () => void }) {
  const [name, setName] = useState("");
  const [nameUr, setNameUr] = useState("");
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

  const phoneErr = (v: string) =>
    v.trim() && !/^\+?\d{10,13}$/.test(v.replace(/[\s-]/g, "")) ? "Phone must be like 03001234567" : null;
  const cnicErr = cnic.trim() && !/^\d{5}-?\d{7}-?\d$/.test(cnic.trim()) ? "CNIC must be like 35202-1234567-1" : null;
  const problems = [phoneErr(phone), phoneErr(phone2), cnicErr].filter(Boolean);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (problems.length > 0) {
      setError(`Fix the box marked in red: ${problems[0]}.`);
      return;
    }
    const amount = installment.trim() ? parseRupees(installment) : null;
    if (installment.trim() && (amount === null || amount <= 0)) {
      setError("Recovery amount must be like 500 or 500.50");
      return;
    }
    try {
      onSaved(
        await api.saveCustomer({
          name, phone, cnic, area, address, code, phone2, city,
          name_ur: nameUr.trim() || null,
          allow_credit: allowCredit,
          recovery_frequency: allowCredit ? frequency || null : null,
          recovery_amount: frequency ? amount : null,
          recovery_anchor: frequency ? new Date().toISOString().slice(0, 10) : null,
          marketing_opt_in: optIn,
        }),
      );
    } catch (err) {
      setError(friendly(err));
    }
  }

  return (
    <form className="card" onSubmit={submit}>
      <h2>
        <L>New customer</L>
      </h2>
      <p className="hint">Only the name is needed. Phone lets the shop send WhatsApp receipts.</p>
      <label>
        Name
        <input autoFocus required maxLength={200} value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label>
        <L>Name in Urdu</L> <small className="th-hint">optional</small>
        <input lang="ur" dir="rtl" maxLength={200} placeholder="مثلاً حمزہ ٹریڈرز" value={nameUr} onChange={(e) => setNameUr(e.target.value)} />
      </label>
      <Field label="Phone (for WhatsApp receipts)" error={phoneErr(phone)}>
        {(p) => <input {...p} inputMode="tel" placeholder="03001234567" value={phone} onChange={(e) => setPhone(e.target.value.replace(/[^\d+\- ]/g, ""))} />}
      </Field>
      <label>
        Area
        <input value={area} onChange={(e) => setArea(e.target.value)} />
      </label>

      <fieldset className="choices">
        <legend>Udhaar</legend>
        <label className="check">
          <input type="checkbox" checked={allowCredit} onChange={(e) => setAllowCredit(e.target.checked)} /> Allow credit
          (udhaar)
        </label>
        {allowCredit && (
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
        )}
        {allowCredit && frequency && (
          <label className="amount-label">
            Amount each time (blank = full balance)
            <MoneyInput value={installment} onChange={setInstallment} />
          </label>
        )}
      </fieldset>
      <label className="check">
        <input type="checkbox" checked={optIn} onChange={(e) => setOptIn(e.target.checked)} /> Agrees to offers on WhatsApp
      </label>

      <details className="more" open={!!(code || phone2 || city || cnic || address)}>
        <summary>More details (optional): customer number, second phone, city, CNIC, address</summary>
        <label>
          Customer number
          <input value={code} onChange={(e) => setCode(e.target.value)} />
        </label>
        <Field label="Second phone" error={phoneErr(phone2)}>
          {(p) => <input {...p} inputMode="tel" value={phone2} onChange={(e) => setPhone2(e.target.value.replace(/[^\d+\- ]/g, ""))} />}
        </Field>
        <label>
          City
          <input value={city} onChange={(e) => setCity(e.target.value)} />
        </label>
        <Field label="CNIC" error={cnicErr || null}>
          {(p) => <input {...p} placeholder="35202-1234567-1" value={cnic} onChange={(e) => setCnic(e.target.value.replace(/[^\d-]/g, "").slice(0, 15))} />}
        </Field>
        <label>
          Address
          <input value={address} onChange={(e) => setAddress(e.target.value)} />
        </label>
      </details>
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
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const amountRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setMessage(null);
    setAmount("");
  }, [id]);

  // The amount box exists once the customer is loaded; put the cursor there.
  const loadedId = customer?.id;
  useEffect(() => {
    if (loadedId === id) amountRef.current?.focus();
  }, [loadedId, id]);

  useEffect(() => {
    api.customer(id).then(setCustomer);
    api.statement(id).then(setLines);
  }, [id, refreshKey]);

  async function receive(e: FormEvent) {
    e.preventDefault();
    const check = checkPayment(amount, customer?.balance ?? 0);
    if (check.paisa === null) {
      setMessage({ ok: false, text: `${check.problem}.` });
      amountRef.current?.focus();
      return;
    }
    const paisa = check.paisa;
    try {
      await api.recordPaymentBy(id, paisa, method);
      setAmount("");
      setMessage({
        ok: true,
        text: `Received ${formatPaisa(paisa)} ${method === "cash" ? "in cash" : "by card / bank"}. New balance ${formatPaisa((customer?.balance ?? 0) - paisa)}.`,
      });
      onChanged();
    } catch (err) {
      setMessage({ ok: false, text: `Not saved: ${friendly(err)}` });
    }
  }

  if (!customer) return null;
  const typed = amount.trim() ? checkPayment(amount, customer.balance) : null;
  return (
    <div className="card">
      <div className="customer-head">
        <div>
          <h2>
            <Name en={customer.name} ur={customer.name_ur} />
          </h2>
          <UrduName id={customer.id} value={customer.name_ur ?? ""} onSaved={(v) => setCustomer({ ...customer, name_ur: v || null })} />
          <small>{[formatPhone(customer.phone), customer.area].filter(Boolean).join(" · ")}</small>
        </div>
        <div className="balance-box">
          <small>
            <L>{customer.balance > 0 ? "Owes" : customer.balance < 0 ? "Advance" : "Balance"}</L>
          </small>
          <strong className={customer.balance > 0 ? "owes" : ""}>{formatPaisa(Math.abs(customer.balance))}</strong>
        </div>
      </div>
      {customer.balance > 0 && <ReminderCopy name={customer.name} balance={customer.balance} />}

      <form className="receive" onSubmit={receive} aria-label="Receive payment">
        <h3>
          <L>Receive payment</L>
        </h3>
        <div className="receive-row">
          <label className="amount-label">
            Amount
            <MoneyInput big inputRef={amountRef} aria-invalid={!!typed?.problem} value={amount} onChange={setAmount} />
          </label>
          <div className="segmented" role="radiogroup" aria-label="Paid by">
            {(["cash", "bank"] as const).map((m) => (
              <button
                key={m}
                type="button"
                role="radio"
                aria-checked={method === m}
                className={method === m ? "on" : ""}
                onClick={() => setMethod(m)}
              >
                {m === "cash" ? "Cash" : "Card / bank"}
              </button>
            ))}
          </div>
          <button type="submit">Receive</button>
        </div>
        {customer.balance > 0 && (
          <button type="button" className="link" onClick={() => setAmount(rupeeText(customer.balance))}>
            Full balance {formatPaisa(customer.balance)}
          </button>
        )}
        {typed?.warning && typed.paisa !== null && <p className="warn-note">⚠ {typed.warning}</p>}
        {message && (
          <p role={message.ok ? "status" : "alert"} className={message.ok ? "ok" : "error"}>
            {message.ok ? "✓ " : "⚠ "}
            {message.text}
          </p>
        )}
      </form>

      <details className="more">
        <summary>Recovery schedule and WhatsApp offers</summary>
        <RecoverySchedule id={id} />
      </details>
      <details className="more">
        <summary>Old bills (from Candela)</summary>
        <OldBills customerId={id} />
      </details>
      <h3>
        <L>Statement</L>
      </h3>
      <table>
        <thead>
          <tr>
            <th>Date</th>
            <th>Entry</th>
            <th className="num">Amount</th>
            <th className="num">Balance</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {lines.map((l) => (
            <tr key={l.id}>
              <td>{l.occurred_at.slice(0, 10)}</td>
              <td>{KIND_LABEL[l.kind] ?? l.kind}</td>
              <td className="num">{formatPaisa(l.delta)}</td>
              <td className="num">{formatPaisa(l.running_balance)}</td>
              <td>{l.synced ? <span className="ok">Saved</span> : <span className="hint">Waiting to sync</span>}</td>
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

/** Collection schedule, retail / wholesale prices and marketing consent
 *  (owner/manager, online). */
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
      setMessage("Saved.");
    } catch (err) {
      setMessage(friendly(err));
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
      <label>
        Prices
        <select value={plan.price_tier ?? "retail"} onChange={(e) => setPlan({ ...plan, price_tier: e.target.value as "retail" | "wholesale" })}>
          <option value="retail">Retail</option>
          <option value="wholesale">Wholesale (trade customer)</option>
        </select>
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={plan.marketing_opt_in}
          onChange={(e) => setPlan({ ...plan, marketing_opt_in: e.target.checked })}
        />{" "}
        Marketing messages
      </label>
      <button type="submit" className="secondary">
        Save
      </button>
      {message && <span role="status">{message}</span>}
    </form>
  );
}

/** Khata-style reminder: pick English or Urdu, copy, paste in WhatsApp. */
function ReminderCopy({ name, balance }: { name: string; balance: number }) {
  const [lang, setLang] = useState<"en" | "ur">("ur");
  const [shop, setShop] = useState("");
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    api
      .settings()
      .then((s) => setShop((s.receipt_header ?? "").split("\n")[0] ?? ""))
      .catch(() => setShop(""));
  }, []);
  const text = reminderText(lang, name, shop, balance, formatPaisa);
  return (
    <details className="reminder-copy">
      <summary>
        <L>Remind on WhatsApp</L>
      </summary>
      <div className="segmented small" role="radiogroup" aria-label="Language">
        {(["ur", "en"] as const).map((l) => (
          <button key={l} type="button" role="radio" aria-checked={lang === l} className={lang === l ? "on" : ""} onClick={() => setLang(l)}>
            {l === "ur" ? "اردو" : "English"}
          </button>
        ))}
      </div>
      <p className="wa-bubble reminder-text" dir={lang === "ur" ? "rtl" : "ltr"} lang={lang}>
        {text}
      </p>
      <button
        type="button"
        className="secondary"
        onClick={() =>
          navigator.clipboard
            .writeText(text)
            .then(() => {
              setCopied(true);
              setTimeout(() => setCopied(false), 1800);
            })
            .catch(() => setCopied(false))
        }
      >
        <span aria-live="polite">{copied ? "✓ Copied: paste it in WhatsApp" : <L>Copy message</L>}</span>
      </button>
    </details>
  );
}

/** Give a customer an Urdu name (or change / clear it) without touching anything else. */
function UrduName({ id, value, onSaved }: { id: string; value: string; onSaved: (v: string) => void }) {
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(value);
  if (!editing)
    return (
      <button type="button" className="link urdu-name-edit" onClick={() => { setText(value); setEditing(true); }}>
        {value ? "✎ اردو نام" : <L>Add Urdu name</L>}
      </button>
    );
  return (
    <form
      className="urdu-name-form"
      onSubmit={(e) => {
        e.preventDefault();
        api
          .setCustomerUrduName(id, text)
          .then(() => {
            onSaved(text.trim());
            setEditing(false);
            toast("ok", text.trim() ? `Urdu name saved: ${text.trim()}` : "Urdu name removed.");
          })
          .catch((err) => toast("error", `Not saved: ${friendly(err)}`));
      }}
    >
      <input
        autoFocus
        lang="ur"
        dir="rtl"
        maxLength={200}
        aria-label="Name in Urdu"
        placeholder="مثلاً حمزہ ٹریڈرز"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && setEditing(false)}
      />
      <button type="submit">
        <L>Save</L>
      </button>
      <button type="button" className="secondary" onClick={() => setEditing(false)}>
        <L>Cancel</L>
      </button>
    </form>
  );
}
