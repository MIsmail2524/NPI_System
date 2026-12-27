import { L, t } from "./i18n";
import { useEffect, useState } from "react";
import { api, Dashboard, DayTotals, DueItem, Order, Session } from "./api";
import { Skeleton } from "./fields";
import { formatPaisa } from "./money";
import { Icon } from "./Icon";
import { allItems, Icon as IconName, Screen } from "./nav";

const TASKS: Screen[] = ["sale", "addRecovery", "sales", "customers", "products", "stock"];
const TASK_ICON: Partial<Record<Screen, IconName>> = {
  sale: "cart",
  addRecovery: "wallet",
  sales: "chart",
  customers: "users",
  products: "box",
  stock: "box",
};

function greeting() {
  const h = new Date().getHours();
  return h < 12 ? "Good morning" : h < 17 ? "Good afternoon" : "Good evening";
}

/** Start screen: the daily jobs as big buttons, and today's figures. */
export function Home({ session, refreshKey, go }: { session: Session; refreshKey: number; go: (s: Screen) => void }) {
  const manager = session.role === "owner" || session.role === "manager";
  const counter = manager || session.role === "cashier";
  const [today, setToday] = useState<DayTotals | null>(null);
  const [dash, setDash] = useState<Dashboard | null>(null);
  const [due, setDue] = useState<DueItem[] | null>(null);
  const [orders, setOrders] = useState<Order[] | null>(null);
  const [offline, setOffline] = useState(false);

  useEffect(() => {
    setOffline(false);
    const fail = () => setOffline(true);
    if (manager) api.dashboard().then((d) => { setDash(d); setToday(d.today); }).catch(fail);
    else if (counter) api.dayReport().then((d) => setToday(d.totals)).catch(fail);
    api.online<DueItem[]>("GET", "/v1/recovery/today").then(setDue).catch(() => setDue(null));
    if (counter) api.online<Order[]>("GET", "/v1/orders?status=active").then(setOrders).catch(() => setOrders(null));
  }, [manager, counter, refreshKey]);

  const items = allItems(session.role);
  const tasks = TASKS.map((id) => items.find((i) => i.id === id)).filter((i) => i !== undefined);
  const dueTotal = due?.reduce((s, d) => s + d.amount_due, 0) ?? 0;

  const attention: { text: string; screen: Screen }[] = [];
  if (orders && orders.length > 0) attention.push({ text: `${orders.length} order(s) to confirm or send out`, screen: "orders" });
  if (due && due.length > 0) attention.push({ text: `${due.length} customer(s) to collect from today: ${formatPaisa(dueTotal)}`, screen: "recovery" });
  if (dash && dash.plans_overdue > 0) attention.push({ text: `${dash.plans_overdue} installment plan(s) overdue: ${formatPaisa(dash.overdue)}`, screen: "recovery" });
  if (dash && dash.broken_promises > 0) attention.push({ text: `${dash.broken_promises} broken promise(s)`, screen: "recovery" });

  return (
    <div className="home">
      <h1>
        {t(greeting())}, {session.user_name.split(" ")[0]}
      </h1>
      <p className="hint">
        {new Date().toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })} · counter {session.bill_prefix}
      </p>

      <section aria-label="Daily jobs" className="task-grid">
        {tasks.map((task) => (
          <button key={task.id} className="task" onClick={() => go(task.id)}>
            {TASK_ICON[task.id] && (
              <span className="task-icon" aria-hidden="true">
                <Icon name={TASK_ICON[task.id] as IconName} />
              </span>
            )}
            <span className="task-label">
              <L>{task.label}</L>
            </span>
            <span className="task-hint">
              <L>{task.hint}</L>
            </span>
            {task.key && <kbd>{task.key}</kbd>}
          </button>
        ))}
      </section>

      {attention.length > 0 && (
        <section className="card attention" aria-label="Needs attention">
          <h2>
            <L>Needs attention</L>
          </h2>
          <ul>
            {attention.map((a) => (
              <li key={a.text}>
                <button className="link" onClick={() => go(a.screen)}>
                  {a.text} →
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {counter && (
        <section aria-label="Today" className="card">
          <h2>
            <L>Today</L>
          </h2>
          {offline && !today ? (
            <p className="hint">Today's figures need an internet connection. Sales and payments still save on this computer.</p>
          ) : today ? (
            <div className="tiles">
              <Figure label="Sales" value={today.sales} />
              <Figure label="Udhaar given" value={today.credit_given} />
              <Figure label="Collected" value={today.collected_at_shop + today.collected_by_agents} />
              <Figure label="Expenses" value={today.expenses} />
              {dash && <Figure label="Customers owe" value={dash.receivable} sub={`${dash.customers_owing} customers`} />}
              {dash && <Figure label="Cash in drawer" value={dash.cash_in_drawer} />}
            </div>
          ) : (
            <Skeleton lines={2} />
          )}
        </section>
      )}
    </div>
  );
}

function Figure({ label, value, sub }: { label: string; value: number; sub?: string }) {
  return (
    <div className="tile">
      <small>
        <L>{label}</L>
      </small>
      <strong>{formatPaisa(value)}</strong>
      {sub && <small>{sub}</small>}
    </div>
  );
}
