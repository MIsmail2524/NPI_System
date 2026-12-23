import { useEffect, useState } from "react";
import { api, CustomerFigure, Insights as InsightsData, ProductSales } from "./api";
import { CustomerLink, openDay, useSort } from "./table";
import { formatPaisa, formatPhone } from "./money";

/** What sells, what does not, who buys, who owes and who stopped coming. */
export function Insights({ refreshKey }: { refreshKey: number }) {
  const [days, setDays] = useState(30);
  const [data, setData] = useState<InsightsData | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setError(null);
    api
      .online<InsightsData>("GET", `/v1/reports/insights?days=${days}`)
      .then(setData)
      .catch((e) => setError(`${e} Insights need an internet connection and a manager or owner login.`));
  }, [days, refreshKey]);

  const salesTotal = data?.sales_by_day.reduce((s, d) => s + d.amount, 0) ?? 0;
  const bills = data?.sales_by_day.reduce((s, d) => s + d.bills, 0) ?? 0;
  const best = Math.max(1, ...(data?.sales_by_day.map((d) => d.amount) ?? [1]));

  return (
    <section className="reports">
      <div className="toolbar">
        <label>
          Period{" "}
          <select value={days} onChange={(e) => setDays(Number(e.target.value))}>
            <option value={7}>Last 7 days</option>
            <option value={30}>Last 30 days</option>
            <option value={90}>Last 90 days</option>
            <option value={365}>Last year</option>
          </select>
        </label>
      </div>
      {error && <p role="alert" className="error">{error}</p>}
      {data && (
        <>
          <div className="card wide">
            <div className="tiles">
              <Tile label="Sales" value={formatPaisa(salesTotal)} sub={`${bills} bills`} />
              <Tile label="Average bill" value={formatPaisa(bills ? Math.round(salesTotal / bills) : 0)} />
              <Tile label="Stock value (cost)" value={formatPaisa(data.stock_value)} />
              <Tile label="New customers" value={String(data.new_customers)} />
              <Tile label="Low stock items" value={String(data.low_stock.length)} />
            </div>
            {data.sales_by_day.length > 0 && (
              <div className="bars" aria-label="Sales by day">
                {data.sales_by_day.map((d) => (
                  <button
                    type="button"
                    key={d.date}
                    className="bar-btn"
                    title={`${d.date}: ${formatPaisa(d.amount)}, ${d.bills} bills · click for the day report`}
                    aria-label={`${d.date}: ${formatPaisa(d.amount)}, ${d.bills} bills. Open the day report.`}
                    onClick={() => openDay(d.date)}
                  >
                    <span style={{ height: `${Math.max(2, (d.amount / best) * 100)}%` }} />
                    <em className="bar-tip" aria-hidden="true">
                      {formatPaisa(d.amount)}
                    </em>
                  </button>
                ))}
              </div>
            )}
          </div>
          <div className="two-col">
            <Products title="Best selling" rows={data.top_products} empty="No product sales in this period." />
            <Products title="Not selling (in stock, no sales)" rows={data.not_selling} empty="Everything in stock sold something." idle />
          </div>
          <div className="card wide">
            <h2>Low stock</h2>
            <table>
              <thead>
                <tr>
                  <th>Item</th>
                  <th>In stock</th>
                  <th>Reorder level</th>
                </tr>
              </thead>
              <tbody>
                {data.low_stock.map((p) => (
                  <tr key={p.product_id}>
                    <td>{p.name}</td>
                    <td className="owes">{p.stock}</td>
                    <td>{p.reorder_level}</td>
                  </tr>
                ))}
                {data.low_stock.length === 0 && (
                  <tr>
                    <td colSpan={3} className="empty">
                      Nothing below its reorder level. Set reorder levels on products to get alerts.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
          <div className="two-col">
            <Customers title="Top customers" rows={data.top_customers} valueLabel="Bought" money />
            <Customers title="Owe the most" rows={data.top_debtors} valueLabel="Owes" money />
          </div>
          <Customers
            title={`Stopped coming (nothing for ${days}+ days)`}
            rows={data.inactive_customers}
            valueLabel="Days since last visit"
          />
        </>
      )}
    </section>
  );
}

export function Tile({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="tile">
      <small>{label}</small>
      <strong>{value}</strong>
      {sub && <small>{sub}</small>}
    </div>
  );
}

function Products({ title, rows, empty, idle }: { title: string; rows: ProductSales[]; empty: string; idle?: boolean }) {
  const { sorted, th } = useSort(rows, {
    item: (p) => p.name,
    sold: (p) => p.quantity,
    amount: (p) => p.amount,
    stock: (p) => p.stock,
  });
  return (
    <div className="card">
      <h2>{title}</h2>
      <table>
        <thead>
          <tr>
            {th("item", "Item")}
            {!idle && th("sold", "Sold")}
            {!idle && th("amount", "Amount")}
            {th("stock", "In stock")}
          </tr>
        </thead>
        <tbody>
          {sorted.map((p) => (
            <tr key={p.product_id}>
              <td>
                {p.name} {p.category && <small>{p.category}</small>}
              </td>
              {!idle && <td>{p.quantity}</td>}
              {!idle && <td>{formatPaisa(p.amount)}</td>}
              <td>{p.stock}</td>
            </tr>
          ))}
          {rows.length === 0 && (
            <tr>
              <td colSpan={4} className="empty">
                {empty}
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

function Customers({ title, rows, valueLabel, money }: { title: string; rows: CustomerFigure[]; valueLabel: string; money?: boolean }) {
  const { sorted, th } = useSort(rows, {
    name: (c) => c.name,
    area: (c) => c.area,
    value: (c) => c.value,
    balance: (c) => c.balance,
  });
  return (
    <div className="card wide">
      <h2>{title}</h2>
      <table>
        <thead>
          <tr>
            {th("name", "Customer")}
            {th("area", "Area")}
            {th("value", valueLabel)}
            {th("balance", "Balance")}
          </tr>
        </thead>
        <tbody>
          {sorted.map((c) => (
            <tr key={c.customer_id}>
              <td>
                <CustomerLink id={c.customer_id}>{c.name}</CustomerLink> {c.phone && <small>{formatPhone(c.phone)}</small>}
              </td>
              <td>{c.area ?? ""}</td>
              <td>{money ? formatPaisa(c.value) : c.value}</td>
              <td className={c.balance > 0 ? "owes" : ""}>{formatPaisa(c.balance)}</td>
            </tr>
          ))}
          {rows.length === 0 && (
            <tr>
              <td colSpan={4} className="empty">
                Nobody here.
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}
