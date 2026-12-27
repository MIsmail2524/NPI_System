import { friendly } from "./toast";
import { FormEvent, useCallback, useEffect, useMemo, useState } from "react";
import { api, MessageLog, Recipient } from "./api";
import { formatPhone } from "./money";
import { CopyTable, useSort } from "./table";

const EVENTS: Record<string, string> = {
  order_placed: "New order",
  payment_received: "Payment received",
  day_closed: "Day closed",
  low_stock: "Low stock",
  order_pending: "Order waiting (not confirmed)",
};

/** Message names in plain words (falls back to the template name). */
export const TEMPLATES: Record<string, string> = {
  order_received: "Order received",
  order_confirmed: "Order confirmed",
  order_dispatched: "Order on the way",
  order_delivered: "Order delivered",
  order_cancelled: "Order cancelled",
  order_ready: "Order ready to collect",
  order_pending: "Order waiting reminder",
  payment_received: "Payment receipt",
  payment_reminder: "Payment reminder",
  installment_due: "Installment due",
  day_closed: "Day closed",
  low_stock: "Low stock",
};
export const templateName = (t: string) => TEMPLATES[t] ?? t.replace(/_/g, " ");

export type LogFilter = "all" | "failed" | "queued" | "sent";

/** Log rows for a status chip and a search over message, number and error. */
export function filterLog(log: MessageLog[], status: LogFilter, query: string): MessageLog[] {
  const q = query.trim().toLowerCase();
  // "0333 987" finds "+92 333 987…": drop the local leading zero.
  const digits = q.replace(/\D/g, "").replace(/^0/, "");
  return log.filter((m) => {
    if (status === "failed" && m.status !== "failed") return false;
    if (status === "sent" && !["sent", "delivered", "read"].includes(m.status)) return false;
    if (status === "queued" && !["queued", "pending", "sending"].includes(m.status)) return false;
    if (!q) return true;
    return (
      templateName(m.template).toLowerCase().includes(q) ||
      m.template.includes(q) ||
      (digits.length >= 3 && m.recipient.replace(/\D/g, "").includes(digits)) ||
      (m.last_error ?? "").toLowerCase().includes(q)
    );
  });
}

/** WhatsApp number, who gets which message, and the message log. */
export function Messages() {
  const [phoneNumberId, setPhoneNumberId] = useState("");
  const [recipients, setRecipients] = useState<Recipient[]>([]);
  const [log, setLog] = useState<MessageLog[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [status, setStatus] = useState<LogFilter>("all");
  const [query, setQuery] = useState("");
  const [retrying, setRetrying] = useState(false);
  const shown = useMemo(() => filterLog(log, status, query), [log, status, query]);
  const counts = useMemo(
    () => ({
      all: log.length,
      failed: filterLog(log, "failed", "").length,
      queued: filterLog(log, "queued", "").length,
      sent: filterLog(log, "sent", "").length,
    }),
    [log],
  );
  const getters = useMemo(
    () => ({
      when: (m: MessageLog) => m.created_at,
      what: (m: MessageLog) => templateName(m.template),
      to: (m: MessageLog) => m.recipient,
      status: (m: MessageLog) => m.status,
      tries: (m: MessageLog) => m.attempts,
    }),
    [],
  );
  const { sorted, th } = useSort(shown, getters, { key: "when", dir: "desc" });

  async function retryAll() {
    const failed = log.filter((m) => m.status === "failed");
    if (!failed.length) return;
    setRetrying(true);
    let ok = 0;
    for (const m of failed) {
      try {
        await api.online("POST", `/v1/notifications/${m.id}/retry`);
        ok++;
      } catch {
        // keep going; the count below says how many went through
      }
    }
    setRetrying(false);
    setMessage(ok === failed.length ? `${ok} message(s) queued again.` : `${ok} of ${failed.length} queued again; try the rest later.`);
    load();
  }

  const load = useCallback(() => {
    api.online<Recipient[]>("GET", "/v1/notification-recipients").then(setRecipients).catch((e) => setMessage(friendly(e)));
    api.online<MessageLog[]>("GET", "/v1/notifications").then(setLog).catch(() => setLog([]));
  }, []);
  useEffect(load, [load]);

  async function run(fn: () => Promise<unknown>, done: string) {
    try {
      await fn();
      setMessage(done);
      load();
    } catch (err) {
      setMessage(friendly(err));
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
      <div className="card wide">
        <div className="card-head">
          <h2>Message log</h2>
          <CopyTable
            header={["When", "Message", "To", "Status", "Tries", "Error"]}
            rows={() => sorted.map((m) => [m.created_at.slice(0, 16).replace("T", " "), templateName(m.template), m.recipient, m.status, m.attempts, m.last_error])}
          />
        </div>
        <div className="chips" role="group" aria-label="Show">
          {(
            [
              ["all", "All"],
              ["failed", "Failed"],
              ["queued", "Waiting"],
              ["sent", "Sent"],
            ] as const
          ).map(([k, label]) => (
            <button key={k} type="button" className={`chip ${status === k ? "on" : ""} ${k === "failed" && counts.failed > 0 ? "warn" : ""}`} aria-pressed={status === k} onClick={() => setStatus(k)}>
              {label} <span className="chip-count">{counts[k]}</span>
            </button>
          ))}
          {counts.failed > 0 && (
            <button type="button" className="secondary" disabled={retrying} onClick={() => void retryAll()}>
              {retrying ? "Retrying…" : `↻ Retry all ${counts.failed} failed`}
            </button>
          )}
        </div>
        <label className="table-search">
          Find a message
          <input type="search" placeholder="Message, phone number or error…" value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <table>
          <thead>
            <tr>
              {th("when", "When")}
              {th("what", "Message")}
              {th("to", "To")}
              {th("status", "Status")}
              {th("tries", "Tries", "num")}
              <th aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {sorted.map((m) => (
              <tr key={m.id}>
                <td>{m.created_at.slice(0, 16).replace("T", " ")}</td>
                <td>
                  {templateName(m.template)}
                  {m.last_error && <small className="owes">{m.last_error}</small>}
                </td>
                <td>{formatPhone(m.recipient)}</td>
                <td>
                  <span className={`status-pill ${m.status}`}>{m.status}</span>
                </td>
                <td className="num">{m.attempts}</td>
                <td>
                  {m.status === "failed" && (
                    <button className="secondary" onClick={() => void run(() => api.online("POST", `/v1/notifications/${m.id}/retry`), "Queued again.")}>
                      Retry
                    </button>
                  )}
                </td>
              </tr>
            ))}
            {sorted.length === 0 && (
              <tr>
                <td colSpan={6} className="empty">
                  {log.length === 0 ? "No messages sent yet." : "No messages match."}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </section>
  );
}
