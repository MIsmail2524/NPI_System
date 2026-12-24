import { useEffect, useState } from "react";
import { api } from "./api";
import { formatPaisa, formatPhone } from "./money";
import { ToolSpinner } from "./ToolMotion";

export type OldBill = {
  id: string;
  invoice_no: string | null;
  sold_at: string;
  customer_id: string | null;
  customer_name: string | null;
  walk_in_name: string | null;
  walk_in_phone: string | null;
  gross: number;
  discount: number;
  net: number;
  cash: number;
  card: number;
  credit: number;
  voided: boolean;
  lines: { description: string; code: string | null; quantity_milli: number; unit_price: number; discount: number; amount: number; is_return: boolean }[];
};

/** 12000 → "12", 1500 → "1.5". */
export function quantityText(milli: number): string {
  return (milli / 1000).toLocaleString("en-PK", { maximumFractionDigits: 3 });
}

/** Bills from the old Candela system: view only, never part of balances. */
export function OldBills({ customerId }: { customerId?: string }) {
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState("");
  const [bills, setBills] = useState<OldBill[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setError(null);
    const q = encodeURIComponent(search.trim());
    const path = customerId ? `/v1/customers/${customerId}/history` : `/v1/history/sales?q=${q}`;
    api
      .online<OldBill[]>("GET", path)
      .then((r) => setBills(Array.isArray(r) ? r : []))
      .catch(() => {
        setBills([]);
        setError("Old bills need an internet connection.");
      });
  }, [customerId, search]);

  return (
    <div className="old-bills">
      {!customerId && (
        <form
          className="inline"
          onSubmit={(e) => {
            e.preventDefault();
            setSearch(query);
          }}
        >
          <label>
            Find an old bill
            <input maxLength={100} placeholder="Bill number, name or phone" value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
          <button type="submit" className="secondary">
            Search
          </button>
        </form>
      )}
      {error && <p className="hint">{error}</p>}
      {bills === null && <ToolSpinner label="Loading old bills…" />}
      {bills?.length === 0 && !error && <p className="hint">No old bills{search ? " found" : ""}.</p>}
      {bills?.map((b) => (
        <details key={b.id} className="card">
          <summary>
            <strong>Bill {b.invoice_no ?? "—"}</strong> · {b.sold_at.slice(0, 10)} · {b.customer_name ?? b.walk_in_name ?? "Walk-in"}
            {b.walk_in_phone && <> · {formatPhone(b.walk_in_phone)}</>} · <strong>{formatPaisa(b.net)}</strong>
            {b.voided && <span className="badge status-cancelled"> Voided</span>}
          </summary>
          <table>
            <thead>
              <tr>
                <th>Item</th>
                <th>Qty</th>
                <th>Price</th>
                <th>Amount</th>
              </tr>
            </thead>
            <tbody>
              {b.lines.map((l, i) => (
                <tr key={i}>
                  <td>
                    {l.description}
                    {l.is_return && <small> (returned)</small>}
                  </td>
                  <td>{quantityText(l.quantity_milli)}</td>
                  <td>{formatPaisa(l.unit_price)}</td>
                  <td>{formatPaisa(l.amount)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="hint">
            {b.discount > 0 && <>Discount {formatPaisa(b.discount)} · </>}
            Cash {formatPaisa(b.cash)}
            {b.card > 0 && <> · Card {formatPaisa(b.card)}</>}
            {b.credit > 0 && <> · On account {formatPaisa(b.credit)}</>}
          </p>
        </details>
      ))}
    </div>
  );
}
