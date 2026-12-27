import { useEffect, useRef, useState } from "react";
import { api, PaymentMethod, Product, Supplier } from "./api";
import { formatPaisa, parseRupees, rupeeText } from "./money";
import { FormDialog, MethodChoice, MoneyInput, QtyStepper } from "./fields";
import { ProductFinder } from "./ProductFinder";
import { friendly, useToast } from "./toast";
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
  const [dialog, setDialog] = useState<"supplier" | "pay" | null>(null);
  const [supplierMissing, setSupplierMissing] = useState(false);
  const supplierRef = useRef<HTMLSelectElement>(null);
  const needSupplier = () => {
    setSupplierMissing(true);
    supplierRef.current?.focus();
  };
  const toast = useToast();

  const loadSuppliers = () =>
    api
      .suppliers()
      .then(setSuppliers)
      .catch((e) => setMessage(friendly(e)));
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
    if (!supplierId) return needSupplier();
    if (lines.length === 0 || total === null || cash === null || bank === null) {
      return setMessage("Add items and check the quantities and amounts marked in red.");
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
      toast("ok", `Purchase saved: ${formatPaisa(total)}, still owed to supplier ${formatPaisa(total - cash - bank)}.`);
      setMessage(null);
      setLines([]);
      setInvoiceNo("");
      setPaidCash("");
      setPaidBank("");
      onChanged();
    } catch (err) {
      setMessage(`Not saved: ${friendly(err)}`);
    }
  }

  async function addSupplier(name: string, phone: string) {
    if (!name.trim()) throw new Error("Type the supplier's name");
    const id = await api.saveSupplier({
      id: NIL,
      name: name.trim(),
      phone: phone.trim() || null,
      address: null,
      code: null,
    });
    await loadSuppliers();
    setSupplierId(id);
    toast("ok", `Supplier ${name.trim()} added.`);
  }

  async function paySupplier(amountText: string, method: PaymentMethod) {
    const amount = parseRupees(amountText);
    if (amount === null || amount <= 0) throw new Error("Amount must be like 5000 or 5000.50");
    await api.recordSupplierPayment(supplierId, amount, method);
    toast(
      "ok",
      `Paid ${formatPaisa(amount)} to ${suppliers.find((x) => x.id === supplierId)?.name ?? "supplier"} (${method === "cash" ? "cash" : "bank"}).`,
    );
    onChanged();
  }

  return (
    <section className="card wide">
      <div className="grid">
        <label className={supplierMissing ? "has-error" : ""}>
          Supplier
          <select
            ref={supplierRef}
            aria-invalid={supplierMissing}
            value={supplierId}
            onChange={(e) => {
              setSupplierId(e.target.value);
              setSupplierMissing(false);
            }}
          >
            <option value="">Choose…</option>
            {suppliers.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
          {supplierMissing && <small className="field-error">Choose the supplier first</small>}
        </label>
        <label>
          Supplier invoice no.
          <input value={invoiceNo} onChange={(e) => setInvoiceNo(e.target.value)} />
        </label>
        <div className="actions">
          <button type="button" className="secondary" onClick={() => setDialog("supplier")}>
            New supplier
          </button>
          <button
            type="button"
            className="secondary"
            onClick={() => (supplierId ? setDialog("pay") : needSupplier())}
          >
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
                  <QtyStepper
                    label={`quantity of ${l.product.name}`}
                    value={l.quantity}
                    onChange={(v) => setLines(lines.map((x, j) => (j === i ? { ...x, quantity: v } : x)))}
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
                  <MoneyInput
                    aria-label={`Cost of ${l.product.name}`}
                    value={l.cost}
                    onChange={(v) => setLines(lines.map((x, j) => (j === i ? { ...x, cost: v } : x)))}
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
          Paid cash now
          <MoneyInput placeholder="0" value={paidCash} onChange={setPaidCash} />
        </label>
        <label>
          Paid by bank now
          <MoneyInput placeholder="0" value={paidBank} onChange={setPaidBank} />
        </label>
      </div>
      {total !== null && total > 0 && (
        <div className="pay-quick">
          <span>Pay now:</span>
          <button type="button" className="chip" onClick={() => { setPaidCash(rupeeText(total)); setPaidBank(""); }}>
            All in cash
          </button>
          <button type="button" className="chip" onClick={() => { setPaidBank(rupeeText(total)); setPaidCash(""); }}>
            All by bank
          </button>
          <button type="button" className="chip" onClick={() => { setPaidCash(""); setPaidBank(""); }}>
            Nothing (on credit)
          </button>
          {(() => {
            const paid = (parseRupees(paidCash) ?? 0) + (parseRupees(paidBank) ?? 0);
            const owed = total - paid;
            return (
              <strong aria-live="polite" className={owed < 0 ? "owes" : owed > 0 ? "" : "ok"}>
                {owed > 0 ? `Still owed to supplier: ${formatPaisa(owed)}` : owed === 0 ? "✓ Paid in full" : `Paying ${formatPaisa(-owed)} more than the bill`}
              </strong>
            );
          })()}
        </div>
      )}
      {message && <p role="status">{message}</p>}
      <button className="big-button purchase-save" onClick={() => void save()} disabled={lines.length === 0}>
        Save purchase
      </button>
      {dialog === "supplier" && (
        <SupplierDialog
          onCancel={() => setDialog(null)}
          onSave={async (n, p) => {
            await addSupplier(n, p);
            setDialog(null);
          }}
        />
      )}
      {dialog === "pay" && (
        <PayDialog
          supplier={suppliers.find((x) => x.id === supplierId)?.name ?? ""}
          onCancel={() => setDialog(null)}
          onSave={async (a, m) => {
            await paySupplier(a, m);
            setDialog(null);
          }}
        />
      )}
    </section>
  );
}

function SupplierDialog({
  onSave,
  onCancel,
}: {
  onSave: (name: string, phone: string) => Promise<void>;
  onCancel: () => void;
}) {
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <FormDialog
      title="New supplier"
      submitLabel="Add supplier"
      busy={busy}
      error={error}
      onCancel={onCancel}
      onSubmit={() => {
        setBusy(true);
        onSave(name, phone).catch((e) => {
          setError(friendly(e));
          setBusy(false);
        });
      }}
    >
      <label>
        Supplier name
        <input autoFocus required value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label>
        Phone (optional)
        <input inputMode="tel" value={phone} onChange={(e) => setPhone(e.target.value.replace(/[^\d+\- ]/g, ""))} />
      </label>
    </FormDialog>
  );
}

function PayDialog({
  supplier,
  onSave,
  onCancel,
}: {
  supplier: string;
  onSave: (amount: string, method: PaymentMethod) => Promise<void>;
  onCancel: () => void;
}) {
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState<PaymentMethod>("cash");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <FormDialog
      title={`Pay ${supplier}`}
      submitLabel="Save payment"
      busy={busy}
      error={error}
      onCancel={onCancel}
      onSubmit={() => {
        setBusy(true);
        onSave(amount, method).catch((e) => {
          setError(friendly(e));
          setBusy(false);
        });
      }}
    >
      <label className="amount-label">
        Amount paid
        <MoneyInput big autoFocus value={amount} onChange={setAmount} />
      </label>
      <MethodChoice value={method} onChange={setMethod} />
    </FormDialog>
  );
}
