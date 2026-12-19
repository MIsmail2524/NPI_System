import { FormEvent, KeyboardEvent, useMemo, useState } from "react";
import { api, Customer } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { formatPaisa, parseRupees } from "./money";

type Row = { description: string; quantity: string; unit: string; factor: string; price: string };
const emptyRow = (): Row => ({ description: "", quantity: "1", unit: "pc", factor: "1", price: "" });

function lineAmount(r: Row): number | null {
  const qty = Number(r.quantity);
  const price = parseRupees(r.price);
  if (!Number.isSafeInteger(qty) || qty <= 0 || price === null) return null;
  const amount = qty * price;
  return Number.isSafeInteger(amount) ? amount : null;
}

export function BillForm({ onSaved }: { onSaved: () => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [rows, setRows] = useState<Row[]>([emptyRow()]);
  const [discount, setDiscount] = useState("0");
  const [paid, setPaid] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [lastBill, setLastBill] = useState<{ id: string; number: string } | null>(null);
  const [preview, setPreview] = useState<string[] | null>(null);

  const gross = useMemo(() => {
    let sum = 0;
    for (const r of rows) {
      const amount = lineAmount(r);
      if (amount === null) return null;
      sum += amount;
    }
    return Number.isSafeInteger(sum) ? sum : null;
  }, [rows]);
  const discountPaisa = parseRupees(discount);
  const net = gross !== null && discountPaisa !== null ? gross - discountPaisa : null;
  // Empty "paid" means fully paid (cash sale).
  const paidPaisa = paid.trim() === "" ? net : parseRupees(paid);

  function update(i: number, field: keyof Row, value: string) {
    setRows((rs) => rs.map((r, j) => (j === i ? { ...r, [field]: value } : r)));
  }

  async function save(e?: FormEvent) {
    e?.preventDefault();
    if (gross === null || net === null || paidPaisa === null || discountPaisa === null || net < 0) {
      setMessage("Check quantities and amounts.");
      return;
    }
    if (paidPaisa < net && !customer) {
      setMessage("Choose a customer for a credit or partly paid bill.");
      return;
    }
    try {
      const created = await api.createBill({
        customer_id: customer?.id ?? null,
        lines: rows.map((r) => ({
          product_id: null,
          description: r.description.trim(),
          quantity: Number(r.quantity),
          unit: r.unit.trim() || "pc",
          unit_factor: Number(r.factor) || 1,
          unit_price: parseRupees(r.price) ?? 0,
        })),
        discount: discountPaisa,
        paid_now: paidPaisa,
      });
      setMessage(`Saved bill ${created.number}.`);
      setLastBill(created);
      setPreview(await api.receiptPreview(created.id));
      setRows([emptyRow()]);
      setDiscount("0");
      setPaid("");
      setCustomer(null);
      onSaved();
    } catch (err) {
      setMessage(String(err));
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Enter" && e.ctrlKey) {
      e.preventDefault();
      void save();
    }
  }

  return (
    <form className="card wide" onSubmit={save} onKeyDown={onKeyDown}>
      <h2>New bill</h2>
      <CustomerPicker label="Customer (optional for cash)" value={customer} onChange={setCustomer} />
      <table>
        <thead>
          <tr>
            <th>Item</th>
            <th className="num">Qty</th>
            <th>Unit</th>
            <th className="num">Pcs/unit</th>
            <th className="num">Price (Rs)</th>
            <th className="num">Amount</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => {
            const amount = lineAmount(r);
            return (
              <tr key={i}>
                <td>
                  <input aria-label="Item" required value={r.description} autoFocus={i === rows.length - 1} onChange={(e) => update(i, "description", e.target.value)} />
                </td>
                <td>
                  <input aria-label="Quantity" className="num" inputMode="numeric" value={r.quantity} onChange={(e) => update(i, "quantity", e.target.value)} />
                </td>
                <td>
                  <input aria-label="Unit" value={r.unit} onChange={(e) => update(i, "unit", e.target.value)} />
                </td>
                <td>
                  <input aria-label="Pieces per unit" className="num" inputMode="numeric" value={r.factor} onChange={(e) => update(i, "factor", e.target.value)} />
                </td>
                <td>
                  <input aria-label="Price" className="num" inputMode="decimal" value={r.price} onChange={(e) => update(i, "price", e.target.value)} />
                </td>
                <td className="num">{amount === null ? "—" : formatPaisa(amount)}</td>
                <td>
                  <button type="button" className="secondary" aria-label="Remove line" disabled={rows.length === 1} onClick={() => setRows((rs) => rs.filter((_, j) => j !== i))}>
                    ×
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <button type="button" className="secondary" onClick={() => setRows((rs) => [...rs, emptyRow()])}>
        Add line
      </button>
      <div className="totals">
        <span>Total: {gross === null ? "—" : formatPaisa(gross)}</span>
        <label>
          Discount (Rs)
          <input className="num" inputMode="decimal" value={discount} onChange={(e) => setDiscount(e.target.value)} />
        </label>
        <span>Net: {net === null ? "—" : formatPaisa(net)}</span>
        <label>
          Paid now (Rs, empty = full)
          <input className="num" inputMode="decimal" value={paid} onChange={(e) => setPaid(e.target.value)} />
        </label>
        {net !== null && paidPaisa !== null && paidPaisa < net && (
          <span className="owes">On account: {formatPaisa(net - paidPaisa)}</span>
        )}
      </div>
      {message && <p role="status">{message}</p>}
      <div className="actions">
        <button type="submit">Save bill (Ctrl+Enter)</button>
        {lastBill && (
          <>
            <button
              type="button"
              className="secondary"
              onClick={() =>
                api
                  .printReceipt(lastBill.id)
                  .then(() => setMessage(`Printed ${lastBill.number}.`))
                  .catch((e) => setMessage(String(e)))
              }
            >
              Print receipt
            </button>
            <button type="button" className="secondary" onClick={() => window.print()}>
              Print A4
            </button>
          </>
        )}
      </div>
      {preview && (
        <pre className="receipt-preview printable" aria-label="Receipt preview">
          {preview.join("\n")}
        </pre>
      )}
    </form>
  );
}
