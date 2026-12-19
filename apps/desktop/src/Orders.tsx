import { useCallback, useEffect, useState } from "react";
import { api, Order } from "./api";

export function Orders({ refreshKey }: { refreshKey: number }) {
  const [orders, setOrders] = useState<Order[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const load = useCallback(() => {
    api.online<Order[]>("GET", "/v1/orders?status=open").then(setOrders).catch((e) => setMessage(String(e)));
  }, []);
  useEffect(load, [load, refreshKey]);

  async function setStatus(o: Order, status: "fulfilled" | "cancelled") {
    try {
      await api.online("POST", `/v1/orders/${o.id}/status`, { status });
      setMessage(`Order #${o.number} ${status}.`);
      load();
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <section className="reports">
      {message && <p role="status">{message}</p>}
      {orders.length === 0 && <p className="empty">No open orders.</p>}
      {orders.map((o) => (
        <div key={o.id} className="card">
          <h2>
            Order #{o.number} — {o.customer_name} <small>via {o.channel}, {o.created_at.slice(0, 16).replace("T", " ")}</small>
          </h2>
          <ul>
            {o.lines.map((l, i) => (
              <li key={i}>
                {l.quantity} {l.unit} {l.description}
              </li>
            ))}
          </ul>
          {o.note && <p>Note: {o.note}</p>}
          <div className="actions">
            <button onClick={() => void setStatus(o, "fulfilled")}>Mark fulfilled</button>
            <button className="secondary" onClick={() => void setStatus(o, "cancelled")}>
              Cancel
            </button>
          </div>
        </div>
      ))}
    </section>
  );
}
