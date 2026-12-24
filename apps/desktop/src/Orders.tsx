import { useCallback, useEffect, useState } from "react";
import { api, Order, OrderStatus } from "./api";
import { Confirm, FormDialog } from "./fields";
import { formatPhone } from "./money";
import { CustomerLink } from "./table";
import { ToolSpinner } from "./ToolMotion";
import { friendly, useToast } from "./toast";

type View = "active" | "delivered" | "fulfilled" | "cancelled";

const VIEWS: [View, string][] = [
  ["active", "To do"],
  ["fulfilled", "Ready for pickup"],
  ["delivered", "Delivered"],
  ["cancelled", "Cancelled"],
];

export const STATUS_LABEL: Record<OrderStatus, string> = {
  open: "New",
  confirmed: "Confirmed",
  dispatched: "On the way",
  delivered: "Delivered",
  fulfilled: "Ready for pickup",
  cancelled: "Cancelled",
};

const CHANNEL_LABEL: Record<string, string> = {
  agent: "agent",
  staff: "counter",
  customer: "customer app",
  website: "website",
};

/** The next steps an order can take, main step first. */
export function nextSteps(status: OrderStatus): OrderStatus[] {
  switch (status) {
    case "open":
      return ["confirmed", "fulfilled", "cancelled"];
    case "confirmed":
      return ["dispatched", "fulfilled", "cancelled"];
    case "dispatched":
      return ["delivered", "cancelled"];
    case "fulfilled":
      return ["delivered"];
    default:
      return [];
  }
}

const STEP_BUTTON: Record<OrderStatus, string> = {
  open: "",
  confirmed: "Confirm order",
  dispatched: "Send out (dispatch)…",
  delivered: "Mark delivered",
  fulfilled: "Ready for pickup",
  cancelled: "Cancel order…",
};

/** Orders from agents, the counter, the customer app and the website, from
 *  new to delivered. Each step sends the customer a WhatsApp message. */
export function Orders({ refreshKey }: { refreshKey: number }) {
  const toast = useToast();
  const [view, setView] = useState<View>("active");
  const [orders, setOrders] = useState<Order[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asking, setAsking] = useState<{ order: Order; step: "dispatched" | "cancelled" } | null>(null);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    setError(null);
    api
      .online<Order[]>("GET", `/v1/orders?status=${view}`)
      .then(setOrders)
      .catch((e) => {
        setOrders([]);
        setError(`${friendly(e)} Orders need an internet connection.`);
      });
  }, [view]);
  useEffect(load, [load, refreshKey]);

  async function move(o: Order, status: OrderStatus, text?: string) {
    setBusy(true);
    try {
      await api.online("POST", `/v1/orders/${o.id}/status`, { status, note: text?.trim() || null });
      toast("ok", `Order #${o.number}: ${STATUS_LABEL[status]}.${o.customer_phone ? " The customer gets a WhatsApp message." : ""}`);
      setAsking(null);
      setNote("");
      load();
    } catch (err) {
      toast("error", friendly(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="reports">
      <div className="actions" role="tablist" aria-label="Orders">
        {VIEWS.map(([v, label]) => (
          <button key={v} role="tab" aria-selected={view === v} className={view === v ? "" : "secondary"} onClick={() => setView(v)}>
            {label}
          </button>
        ))}
      </div>
      {error && (
        <p role="alert" className="error">
          ⚠ {error}
        </p>
      )}
      {orders === null && (
        <p className="empty">
          <ToolSpinner label="Loading orders…" />
        </p>
      )}
      {orders?.length === 0 && !error && (
        <p className="empty">
          {view === "active" ? "No orders waiting. New orders from agents, customers and the website appear here." : "Nothing here yet."}
        </p>
      )}
      {orders?.map((o) => {
        const steps = nextSteps(o.status);
        return (
          <article key={o.id} className="card">
            <h2>
              Order #{o.number} — <CustomerLink id={o.customer_id}>{o.customer_name}</CustomerLink>{" "}
              <span className={`badge status-${o.status}`}>{STATUS_LABEL[o.status]}</span>
            </h2>
            <p className="hint">
              From {CHANNEL_LABEL[o.channel] ?? o.channel}, {o.created_at.slice(0, 16).replace("T", " ")}
              {o.customer_phone && <> · {formatPhone(o.customer_phone)}</>}
            </p>
            <ul>
              {o.lines.map((l, i) => (
                <li key={i}>
                  <strong>
                    {l.quantity} {l.unit}
                  </strong>{" "}
                  {l.description}
                </li>
              ))}
            </ul>
            {o.delivery_address && <p>Deliver to: {o.delivery_address}</p>}
            {o.note && <p>Note: {o.note}</p>}
            {o.status_note && <p className="hint">{o.status === "cancelled" ? "Reason" : "Dispatch"}: {o.status_note}</p>}
            {steps.length > 0 && (
              <div className="actions">
                {steps.map((s, i) => (
                  <button
                    key={s}
                    disabled={busy}
                    className={s === "cancelled" ? "secondary danger-text" : i === 0 ? "" : "secondary"}
                    onClick={() => (s === "dispatched" || s === "cancelled" ? setAsking({ order: o, step: s }) : void move(o, s))}
                  >
                    {STEP_BUTTON[s]}
                  </button>
                ))}
              </div>
            )}
          </article>
        );
      })}
      {asking?.step === "dispatched" && (
        <FormDialog
          title={`Send out order #${asking.order.number}`}
          submitLabel="Dispatch and tell the customer"
          busy={busy}
          onSubmit={() => void move(asking.order, "dispatched", note)}
          onCancel={() => setAsking(null)}
        >
          <label>
            Vehicle and driver <small>(optional, sent to the customer)</small>
            <input autoFocus maxLength={300} placeholder="e.g. Loader rickshaw, driver Aslam 0300 1234567" value={note} onChange={(e) => setNote(e.target.value)} />
          </label>
        </FormDialog>
      )}
      {asking?.step === "cancelled" && (
        <Confirm
          title={`Cancel order #${asking.order.number}?`}
          confirmLabel="Cancel the order"
          danger
          onConfirm={() => void move(asking.order, "cancelled", note)}
          onCancel={() => setAsking(null)}
        >
          <label>
            Reason <small>(sent to the customer)</small>
            <input maxLength={300} placeholder="e.g. Item out of stock" value={note} onChange={(e) => setNote(e.target.value)} />
          </label>
        </Confirm>
      )}
    </section>
  );
}
