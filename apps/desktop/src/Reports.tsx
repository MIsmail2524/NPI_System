import { useEffect, useState } from "react";
import { api, Dashboard, DayReport, Promise_ } from "./api";
import { formatPaisa } from "./money";

export function Reports({ refreshKey }: { refreshKey: number }) {
  const [date, setDate] = useState(new Date().toISOString().slice(0, 10));
  const [day, setDay] = useState<DayReport | null>(null);
  const [dash, setDash] = useState<Dashboard | null>(null);
  const [promises, setPromises] = useState<Promise_[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setError(null);
    api.dayReport(date).then(setDay).catch((e) => setError(String(e)));
    api.dashboard().then(setDash).catch(() => setDash(null));
    api.promises().then(setPromises).catch(() => setPromises([]));
  }, [date, refreshKey]);

  const t = day?.totals;
  return (
    <section className="reports">
      {error && <p role="alert" className="error">{error} Reports need an internet connection.</p>}
      {dash && (
        <div className="card">
          <h2>Owner dashboard</h2>
          <div className="tiles">
            <Tile label="Customers owe" value={formatPaisa(dash.receivable)} sub={`${dash.customers_owing} customers`} />
            <Tile label="Overdue installments" value={formatPaisa(dash.overdue)} sub={`${dash.plans_overdue} plans`} />
            <Tile label="Cash in drawer" value={formatPaisa(dash.cash_in_drawer)} />
            <Tile label="Broken promises" value={String(dash.broken_promises)} />
          </div>
          <h3>Agents holding cash</h3>
          <ul>
            {dash.agents.map((a) => (
              <li key={a.agent_id}>
                {a.name}: {formatPaisa(a.holding)}
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="card">
        <h2>
          Day report{" "}
          <input type="date" aria-label="Report date" value={date} onChange={(e) => setDate(e.target.value)} />
        </h2>
        {t && (
          <table>
            <tbody>
              <Row label="Sales" value={t.sales} />
              <Row label="Discounts" value={t.discounts} />
              <Row label="Credit given" value={t.credit_given} />
              <Row label="Collected at shop" value={t.collected_at_shop} />
              <Row label="Collected by agents" value={t.collected_by_agents} />
              <Row label="Agent handovers" value={t.agent_handovers} />
              <Row label="Expenses" value={t.expenses} />
              <Row label="Returns" value={t.returns} />
              <Row label="Cash movement" value={t.cash_movement} />
            </tbody>
          </table>
        )}
        {day && day.closings.length > 0 && (
          <p>
            Closed {day.closings.length} time(s); last variance {formatPaisa(day.closings[day.closings.length - 1].variance)}.
          </p>
        )}
      </div>
      <div className="card">
        <h2>Promises</h2>
        <table>
          <thead>
            <tr>
              <th>Customer</th>
              <th>Date</th>
              <th className="num">Promised</th>
              <th className="num">Paid since</th>
              <th>Status</th>
            </tr>
          </thead>
          <tbody>
            {promises.map((p) => (
              <tr key={p.visit_id}>
                <td>{p.customer_name}</td>
                <td>{p.promise_date}</td>
                <td className="num">{p.promise_amount === null ? "—" : formatPaisa(p.promise_amount)}</td>
                <td className="num">{formatPaisa(p.paid_since)}</td>
                <td className={p.status === "broken" ? "owes" : ""}>{p.status}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

function Tile({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="tile">
      <small>{label}</small>
      <strong>{value}</strong>
      {sub && <small>{sub}</small>}
    </div>
  );
}

function Row({ label, value }: { label: string; value: number }) {
  return (
    <tr>
      <td>{label}</td>
      <td className="num">{formatPaisa(value)}</td>
    </tr>
  );
}
