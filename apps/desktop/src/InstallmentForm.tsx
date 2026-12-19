import { FormEvent, useEffect, useState } from "react";
import { api, Customer, Due, Frequency, PlanAmounts } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { formatPaisa, parsePercent, parseRupees } from "./money";

function nextMonth(): string {
  const d = new Date();
  d.setMonth(d.getMonth() + 1);
  return d.toISOString().slice(0, 10);
}

export function InstallmentForm({ onSaved }: { onSaved: () => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [price, setPrice] = useState("");
  const [markup, setMarkup] = useState("20");
  const [advance, setAdvance] = useState("");
  const [count, setCount] = useState("10");
  const [frequency, setFrequency] = useState<Frequency>("monthly");
  const [firstDue, setFirstDue] = useState(nextMonth());
  const [preview, setPreview] = useState<Due[]>([]);
  const [message, setMessage] = useState<string | null>(null);

  const cashPrice = parseRupees(price);
  const markupBps = parsePercent(markup);
  const advancePaisa = advance.trim() === "" ? 0 : parseRupees(advance);
  const installments = Number(count);
  const [amounts, setAmounts] = useState<PlanAmounts | null>(null);
  // Amounts come from the shared Rust rules, never from JavaScript maths.
  useEffect(() => {
    if (cashPrice === null || cashPrice <= 0 || markupBps === null || advancePaisa === null) {
      setAmounts(null);
      return;
    }
    api.planAmounts(cashPrice, markupBps, advancePaisa).then(setAmounts).catch(() => setAmounts(null));
  }, [cashPrice, markupBps, advancePaisa]);
  const financed = amounts?.financed ?? null;

  useEffect(() => {
    if (financed === null || financed <= 0 || !Number.isInteger(installments) || installments < 1) {
      setPreview([]);
      return;
    }
    api.previewSchedule(financed, installments, frequency, firstDue).then(setPreview).catch(() => setPreview([]));
  }, [financed, installments, frequency, firstDue]);

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!customer || cashPrice === null || markupBps === null || advancePaisa === null || preview.length === 0) {
      setMessage("Choose a customer and check the amounts.");
      return;
    }
    try {
      await api.createInstallmentSale({
        customer_id: customer.id,
        cash_price: cashPrice,
        markup: { kind: "percent", value: markupBps },
        advance: advancePaisa,
        installments,
        frequency,
        first_due: firstDue,
      });
      setMessage(`Installment sale saved for ${customer.name}.`);
      setCustomer(null);
      setPrice("");
      setAdvance("");
      onSaved();
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <form className="card wide" onSubmit={save}>
      <h2>Installment sale</h2>
      <CustomerPicker label="Customer" value={customer} onChange={setCustomer} />
      <div className="grid">
        <label>
          Cash price (Rs)
          <input required inputMode="decimal" value={price} onChange={(e) => setPrice(e.target.value)} />
        </label>
        <label>
          Markup %
          <input inputMode="decimal" value={markup} onChange={(e) => setMarkup(e.target.value)} />
        </label>
        <label>
          Advance (Rs)
          <input inputMode="decimal" value={advance} onChange={(e) => setAdvance(e.target.value)} />
        </label>
        <label>
          Installments
          <input inputMode="numeric" value={count} onChange={(e) => setCount(e.target.value)} />
        </label>
        <label>
          Frequency
          <select value={frequency} onChange={(e) => setFrequency(e.target.value as Frequency)}>
            <option value="daily">Daily</option>
            <option value="weekly">Weekly</option>
            <option value="fortnightly">Every 15 days</option>
            <option value="monthly">Monthly</option>
          </select>
        </label>
        <label>
          First due date
          <input type="date" value={firstDue} onChange={(e) => setFirstDue(e.target.value)} />
        </label>
      </div>
      <p>
        Markup: {amounts === null ? "—" : formatPaisa(amounts.markup)} · Financed:{" "}
        {financed === null ? "—" : formatPaisa(financed)}
      </p>
      {preview.length > 0 && (
        <table>
          <thead>
            <tr>
              <th>#</th>
              <th>Due date</th>
              <th className="num">Amount</th>
            </tr>
          </thead>
          <tbody>
            {preview.map((d) => (
              <tr key={d.seq}>
                <td>{d.seq}</td>
                <td>{d.date}</td>
                <td className="num">{formatPaisa(d.amount)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {message && <p role="status">{message}</p>}
      <div className="actions">
        <button type="submit" disabled={preview.length === 0}>
          Save installment sale
        </button>
      </div>
    </form>
  );
}
