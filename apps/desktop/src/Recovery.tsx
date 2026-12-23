import { useCallback, useEffect, useState } from "react";
import { api, DueItem, RecoverySummary, StaffMember } from "./api";
import { formatPaisa, formatPhone } from "./money";
import { CustomerLink, useSort } from "./table";

const REASONS: Record<DueItem["reason"], string> = {
  schedule: "Credit schedule",
  installment: "Installment",
  promise: "Promised today",
};

type Period = "day" | "week" | "month" | "custom";

const iso = (d: Date) => d.toISOString().slice(0, 10);

function periodRange(period: Period): [string, string] {
  const now = new Date();
  const to = iso(now);
  if (period === "week") return [iso(new Date(now.getTime() - 6 * 86_400_000)), to];
  if (period === "month") return [iso(new Date(now.getFullYear(), now.getMonth(), 1, 12)), to];
  return [to, to];
}

/** Who to collect from today, and daily / weekly / monthly recovery totals. */
export function Recovery({ refreshKey }: { refreshKey: number }) {
  const [agents, setAgents] = useState<StaffMember[]>([]);
  const [agent, setAgent] = useState("");
  const [due, setDue] = useState<DueItem[]>([]);
  const [period, setPeriod] = useState<Period>("day");
  const [range, setRange] = useState<[string, string]>(periodRange("day"));
  const [summary, setSummary] = useState<RecoverySummary | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .online<StaffMember[]>("GET", "/v1/staff")
      .then((s) => setAgents(s.filter((x) => x.role === "agent" && x.active)))
      .catch(() => setAgents([]));
  }, []);

  const load = useCallback(() => {
    setError(null);
    api
      .online<DueItem[]>("GET", `/v1/recovery/today${agent ? `?agent_id=${agent}` : ""}`)
      .then(setDue)
      .catch((e) => setError(`${e} Recovery lists need an internet connection.`));
    api
      .online<RecoverySummary>("GET", `/v1/recovery/summary?from=${range[0]}&to=${range[1]}`)
      .then(setSummary)
      .catch(() => setSummary(null));
  }, [agent, range]);
  useEffect(load, [load, refreshKey]);

  function choose(p: Period) {
    setPeriod(p);
    if (p !== "custom") setRange(periodRange(p));
  }

  const agentName = (id: string | null) => agents.find((a) => a.id === id)?.name ?? "Unassigned";
  const total = due.reduce((sum, d) => sum + d.amount_due, 0);
  const [onlyLate, setOnlyLate] = useState(false);
  const dueSort = useSort(
    onlyLate ? due.filter((d) => d.days_late > 0) : due,
    {
      name: (d) => d.name,
      area: (d) => d.area,
      why: (d) => REASONS[d.reason],
      due: (d) => d.amount_due,
      late: (d) => d.days_late,
      balance: (d) => d.balance,
      agent: (d) => agentName(d.agent_id),
    },
    { key: "late", dir: "desc" },
  );
  const lateCount = due.filter((d) => d.days_late > 0).length;

  return (
    <section className="reports">
      {error && <p role="alert" className="error">{error}</p>}
      <div className="card wide">
        <h2>
          To collect today{" "}
          <select aria-label="Agent" value={agent} onChange={(e) => setAgent(e.target.value)}>
            <option value="">All agents</option>
            {agents.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </h2>
        <p>
          {due.length} visits, {formatPaisa(total)} due.{" "}
          {lateCount > 0 && (
            <label className="check inline-check">
              <input type="checkbox" checked={onlyLate} onChange={(e) => setOnlyLate(e.target.checked)} /> Only late ({lateCount})
            </label>
          )}
        </p>
        <table>
          <thead>
            <tr>
              {dueSort.th("name", "Customer")}
              {dueSort.th("area", "Area")}
              {dueSort.th("why", "Why")}
              {dueSort.th("due", "Due")}
              {dueSort.th("late", "Late")}
              {dueSort.th("balance", "Balance")}
              {dueSort.th("agent", "Agent")}
            </tr>
          </thead>
          <tbody>
            {dueSort.sorted.map((d) => (
              <tr key={`${d.customer_id}-${d.reason}`}>
                <td>
                  <CustomerLink id={d.customer_id}>{d.name}</CustomerLink>
                  {d.phone && <small> {formatPhone(d.phone)}</small>}
                </td>
                <td>{d.area ?? ""}</td>
                <td>{REASONS[d.reason]}</td>
                <td>{formatPaisa(d.amount_due)}</td>
                <td className={d.days_late > 0 ? "owes" : ""}>{d.days_late > 0 ? `${d.days_late} days` : "today"}</td>
                <td>{formatPaisa(d.balance)}</td>
                <td>{agentName(d.agent_id)}</td>
              </tr>
            ))}
            {due.length === 0 && (
              <tr>
                <td colSpan={7} className="empty">
                  Nothing due today.
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>

      <div className="card wide">
        <h2>Recovery report</h2>
        <div className="actions" role="group" aria-label="Period">
          {(["day", "week", "month", "custom"] as Period[]).map((p) => (
            <button key={p} className={period === p ? "" : "secondary"} onClick={() => choose(p)}>
              {{ day: "Today", week: "Last 7 days", month: "This month", custom: "Custom" }[p]}
            </button>
          ))}
        </div>
        {period === "custom" && (
          <div className="grid">
            <label>
              From
              <input type="date" value={range[0]} onChange={(e) => setRange([e.target.value, range[1]])} />
            </label>
            <label>
              To
              <input type="date" value={range[1]} onChange={(e) => setRange([range[0], e.target.value])} />
            </label>
          </div>
        )}
        {summary && (
          <>
            <p className="balance">
              Collected {summary.from === summary.to ? `on ${summary.from}` : `${summary.from} to ${summary.to}`}:{" "}
              <strong>{formatPaisa(summary.collected)}</strong>
            </p>
            <table>
              <thead>
                <tr>
                  <th>Collected by</th>
                  <th>Amount</th>
                  <th>Payments</th>
                  <th>Visits</th>
                  <th>Promises</th>
                </tr>
              </thead>
              <tbody>
                {summary.by_person.map((p) => (
                  <tr key={p.user_id}>
                    <td>
                      {p.name} <small>{p.role}</small>
                    </td>
                    <td>{formatPaisa(p.collected)}</td>
                    <td>{p.payments}</td>
                    <td>{p.visits}</td>
                    <td>{p.promises}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {summary.by_day.length > 1 && (
              <table>
                <thead>
                  <tr>
                    <th>Day</th>
                    <th>Collected</th>
                  </tr>
                </thead>
                <tbody>
                  {summary.by_day.map((d) => (
                    <tr key={d.date}>
                      <td>{d.date}</td>
                      <td>{formatPaisa(d.collected)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </>
        )}
      </div>
    </section>
  );
}
