import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, MessageLog, Recipient } from "./api";

const EVENTS: Record<string, string> = {
  order_placed: "New order",
  payment_received: "Payment received",
  day_closed: "Day closed",
  low_stock: "Low stock",
  order_pending: "Order waiting (not confirmed)",
};

/** WhatsApp number, who gets which message, and the message log. */
export function Messages() {
  const [phoneNumberId, setPhoneNumberId] = useState("");
  const [recipients, setRecipients] = useState<Recipient[]>([]);
  const [log, setLog] = useState<MessageLog[]>([]);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(() => {
    api.online<Recipient[]>("GET", "/v1/notification-recipients").then(setRecipients).catch((e) => setMessage(String(e)));
    api.online<MessageLog[]>("GET", "/v1/notifications").then(setLog).catch(() => setLog([]));
  }, []);
  useEffect(load, [load]);

  async function run(fn: () => Promise<unknown>, done: string) {
    try {
      await fn();
      setMessage(done);
      load();
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <section className="reports">
      {message && <p role="status">{message}</p>}
      <form
        className="card"
        onSubmit={(e: FormEvent) => {
          e.preventDefault();
          void run(() => api.online("PUT", "/v1/settings/whatsapp", { phone_number_id: phoneNumberId }), "WhatsApp number saved.");
        }}
      >
        <h2>WhatsApp</h2>
        <label>
          Phone number ID (from Meta WhatsApp Manager, see docs/WHATSAPP.md)
          <input inputMode="numeric" value={phoneNumberId} onChange={(e) => setPhoneNumberId(e.target.value)} />
        </label>
        <button type="submit">Save</button>
      </form>
      <div className="card">
        <h2>Who gets which message</h2>
        <table>
          <tbody>
            {recipients.map((r, i) => (
              <tr key={i}>
                <td>
                  <select
                    value={r.event}
                    onChange={(e) => setRecipients(recipients.map((x, j) => (j === i ? { ...x, event: e.target.value } : x)))}
                  >
                    {Object.entries(EVENTS).map(([k, v]) => (
                      <option key={k} value={k}>
                        {v}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <input
                    aria-label="Phone"
                    value={r.phone}
                    onChange={(e) => setRecipients(recipients.map((x, j) => (j === i ? { ...x, phone: e.target.value } : x)))}
                  />
                </td>
                <td>
                  <input
                    aria-label="Label"
                    placeholder="e.g. Counter, Owner"
                    value={r.label}
                    onChange={(e) => setRecipients(recipients.map((x, j) => (j === i ? { ...x, label: e.target.value } : x)))}
                  />
                </td>
                <td>
                  <button className="secondary" onClick={() => setRecipients(recipients.filter((_, j) => j !== i))}>
                    Remove
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="actions">
          <button
            className="secondary"
            onClick={() => setRecipients([...recipients, { event: "order_placed", phone: "", label: "" }])}
          >
            Add recipient
          </button>
          <button onClick={() => void run(() => api.online("PUT", "/v1/notification-recipients", recipients), "Recipients saved.")}>
            Save recipients
          </button>
        </div>
      </div>
      <div className="card">
        <h2>Message log</h2>
        <table>
          <thead>
            <tr>
              <th>When</th>
              <th>Message</th>
              <th>To</th>
              <th>Status</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {log.map((m) => (
              <tr key={m.id}>
                <td>{m.created_at.slice(0, 16).replace("T", " ")}</td>
                <td>{m.template}</td>
                <td>{m.recipient}</td>
                <td title={m.last_error ?? ""} className={m.status === "failed" ? "owes" : ""}>
                  {m.status}
                </td>
                <td>
                  {m.status === "failed" && (
                    <button className="secondary" onClick={() => void run(() => api.online("POST", `/v1/notifications/${m.id}/retry`), "Queued again.")}>
                      Retry
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
