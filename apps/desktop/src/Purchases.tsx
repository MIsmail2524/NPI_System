import { useEffect, useState } from "react";
import { api, PaymentMethod, Product, Supplier } from "./api";
import { formatPaisa, parseRupees, rupeeText } from "./money";
import { ProductFinder } from "./ProductFinder";
import { NIL } from "./Products";

type Line = { product: Product; quantity: string; factor: number; cost: string };

export function Purchases({ onChanged }: { onChanged: () => void }) {
  const [suppliers, setSuppliers] = useState<Supplier[]>([]);
  const [supplierId, setSupplierId] = useState("");
  const [invoiceNo, setInvoiceNo] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [paidCash, setPaidCash] = useState("");
  const [paidBank, setPaidBank] = useState("");
  const [message, setMessage] = useState<string | null>(null);

  const loadSuppliers = () =>
    api
      .suppliers()
      .then(setSuppliers)
      .catch((e) => setMessage(String(e)));
  useEffect(() => {
    void loadSuppliers();
  }, []);

  function addLine(product: Product) {
    const pack = product.pack_units[0];
    setLines((ls) => [
      ...ls,
      {
        product,
        quantity: "1",
        factor: pack ? pack.factor : 1,
        cost: product.cost_price ? rupeeText(product.cost_price * (pack ? pack.factor : 1)) : "",
      },
    ]);
  }

  const lineTotal = (l: Line) => {
    const q = Number(l.quantity);
    const c = parseRupees(l.cost);
    return Number.isInteger(q) && q > 0 && c !== null ? q * c : null;
  };
  const total = lines.reduce<number | null>(
    (sum, l) => (sum === null || lineTotal(l) === null ? null : sum + (lineTotal(l) as number)),
    0,
  );

  async function save() {
    const cash = paidCash.trim() ? parseRupees(paidCash) : 0;
    const bank = paidBank.trim() ? parseRupees(paidBank) : 0;
    if (!supplierId || lines.length === 0 || total === null || cash === null || bank === null) {
      return setMessage("Choose a supplier, add items and check amounts.");
    }
    try {
      await api.recordPurchase({
        purchase_id: NIL,
        supplier_id: supplierId,
        invoice_no: invoiceNo.trim() || null,
        lines: lines.map((l) => ({
          product_id: l.product.id,
          quantity: Number(l.quantity),
          unit_factor: l.factor,
          unit_cost: parseRupees(l.cost) ?? 0,
        })),
        paid_cash: cash,
        paid_bank: bank,
      });
      setMessage(`Purchase saved: ${formatPaisa(total)}, owed ${formatPaisa(total - cash - bank)}.`);
      setLines([]);
      setInvoiceNo("");
      setPaidCash("");
      setPaidBank("");
      onChanged();
    } catch (err) {
      setMessage(String(err));
    }
  }

  async function addSupplier() {
    const name = window.prompt("Supplier name");
    if (!name) return;
    const phone = window.prompt("Phone (optional)") || null;
    try {
      const id = await api.saveSupplier({ id: NIL, name, phone, address: null, code: null });
      await loadSuppliers();
      setSupplierId(id);
    } catch (err) {
      setMessage(String(err));
    }
  }

  async function paySupplier() {
    if (!supplierId) return setMessage("Choose the supplier first.");
    const amount = parseRupees(window.prompt("Amount paid (Rs)") ?? "");
    if (amount === null || amount <= 0) return;
    const method: PaymentMethod = window.confirm("Paid by bank / cheque? (Cancel = cash)") ? "bank" : "cash";
    try {
      await api.recordSupplierPayment(supplierId, amount, method);
      setMessage(`Paid ${formatPaisa(amount)} (${method}).`);
      onChanged();
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <section className="card wide">
      <div className="grid">
        <label>
          Supplier
          <select value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
            <option value="">Choose…</option>
            {suppliers.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Supplier invoice no.
          <input value={invoiceNo} onChange={(e) => setInvoiceNo(e.target.value)} />
        </label>
        <div className="actions">
          <button type="button" className="secondary" onClick={() => void addSupplier()}>
            New supplier
          </button>
          <button type="button" className="secondary" onClick={() => void paySupplier()}>
            Pay supplier
          </button>
        </div>
      </div>
      <ProductFinder onPick={addLine} label="Item: scan, or search name / code" showPrice={false} />
      {lines.length === 0 ? (
        <div className="empty-cart small">No items yet. Search or scan above.</div>
      ) : (
        <table>
          <thead>
            <tr>
              <th>Item</th>
              <th className="num">Qty</th>
              <th>Unit</th>
              <th className="num">Cost per unit (Rs)</th>
              <th className="num">Amount</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {lines.map((l, i) => (
              <tr key={i}>
                <td>{l.product.name}</td>
                <td>
                  <input
                    className="num"
                    aria-label="Quantity"
                    value={l.quantity}
                    onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, quantity: e.target.value } : x)))}
                  />
                </td>
                <td>
                  <select
                    value={l.factor}
                    onChange={(e) =>
                      setLines(lines.map((x, j) => (j === i ? { ...x, factor: Number(e.target.value) } : x)))
                    }
                  >
                    <option value={1}>{l.product.base_unit}</option>
                    {l.product.pack_units.map((u) => (
                      <option key={u.name} value={u.factor}>
                        {u.name}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <input
                    className="num"
                    aria-label="Cost"
                    value={l.cost}
                    onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, cost: e.target.value } : x)))}
                  />
                </td>
                <td className="num">{lineTotal(l) === null ? "—" : formatPaisa(lineTotal(l) as number)}</td>
                <td>
                  <button className="secondary" onClick={() => setLines(lines.filter((_, j) => j !== i))}>
                    ×
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <div className="totals">
        <span>Total: {total === null ? "—" : formatPaisa(total)}</span>
        <label>
          Paid cash (Rs)
          <input className="num" inputMode="decimal" value={paidCash} onChange={(e) => setPaidCash(e.target.value)} />
        </label>
        <label>
          Paid by bank (Rs)
          <input className="num" inputMode="decimal" value={paidBank} onChange={(e) => setPaidBank(e.target.value)} />
        </label>
      </div>
      {message && <p role="status">{message}</p>}
      <button className="big-button purchase-save" onClick={() => void save()} disabled={lines.length === 0}>
        Save purchase
      </button>
    </section>
  );
}
