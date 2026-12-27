import { friendly } from "./toast";
import { useEffect, useState } from "react";
import { api, Dashboard, DayReport, Promise_ } from "./api";
import { formatPaisa } from "./money";
import { CustomerLink, useSort } from "./table";

const today = () => new Date().toISOString().slice(0, 10);
/** "2027-01-15" moved by n days. */
export function shiftDay(date: string, n: number): string {
  const d = new Date(`${date}T12:00:00Z`);
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
}

export function Reports({ refreshKey, initialDate }: { refreshKey: number; initialDate?: string }) {
  const [date, setDate] = useState(initialDate && /^\d{4}-\d{2}-\d{2}$/.test(initialDate) ? initialDate : today());
  const [day, setDay] = useState<DayReport | null>(null);
  const [dash, setDash] = useState<Dashboard | null>(null);
  const [promises, setPromises] = useState<Promise_[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setError(null);
    api.dayReport(date).then(setDay).catch((e) => setError(friendly(e)));
    api.dashboard().then(setDash).catch(() => setDash(null));
    api.promises().then(setPromises).catch(() => setPromises([]));
  }, [date, refreshKey]);

  // Alt + ← / → steps through days.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey) return;
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        setDate((d) => shiftDay(d, -1));
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        setDate((d) => (d < today() ? shiftDay(d, 1) : d));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const promiseSort = useSort(promises, {
    customer: (p) => p.customer_name,
    date: (p) => p.promise_date,
    promised: (p) => p.promise_amount,
    paid: (p) => p.paid_since,
    status: (p) => p.status,
  });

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
          Day report
        </h2>
        <div className="day-nav" role="group" aria-label="Choose day">
          <button type="button" className="secondary" onClick={() => setDate((d) => shiftDay(d, -1))} title="Day before (Alt + ←)">
            ‹ Day before
          </button>
          <input type="date" aria-label="Report date" value={date} max={today()} onChange={(e) => e.target.value && setDate(e.target.value)} />
          <button type="button" className="secondary" disabled={date >= today()} onClick={() => setDate((d) => shiftDay(d, 1))} title="Next day (Alt + →)">
            Next day ›
          </button>
          {date !== today() && (
            <button type="button" className="secondary" onClick={() => setDate(today())}>
              Today
            </button>
          )}
        </div>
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
              {promiseSort.th("customer", "Customer")}
              {promiseSort.th("date", "Date")}
              {promiseSort.th("promised", "Promised", "num")}
              {promiseSort.th("paid", "Paid since", "num")}
              {promiseSort.th("status", "Status")}
            </tr>
          </thead>
          <tbody>
            {promiseSort.sorted.map((p) => (
              <tr key={p.visit_id}>
                <td>
                  <CustomerLink id={p.customer_id}>{p.customer_name}</CustomerLink>
                </td>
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
