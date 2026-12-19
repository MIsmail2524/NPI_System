import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, Audience, Campaign, Settings, StaffMember, Task } from "./api";

type AudienceKind = Audience["kind"];

const AUDIENCES: Record<AudienceKind, string> = {
  all: "All customers who agreed",
  area: "Customers in an area",
  category: "Bought from a category",
  inactive: "Not seen for some days",
};

/** Payment reminders, WhatsApp campaigns and staff follow-ups. */
export function Marketing({ refreshKey }: { refreshKey: number }) {
  const [message, setMessage] = useState<string | null>(null);
  return (
    <section className="reports">
      {message && <p role="status">{message}</p>}
      <Reminders onMessage={setMessage} />
      <Campaigns refreshKey={refreshKey} onMessage={setMessage} />
      <Tasks refreshKey={refreshKey} onMessage={setMessage} />
    </section>
  );
}

function Reminders({ onMessage }: { onMessage: (m: string) => void }) {
  const [settings, setSettings] = useState<Settings | null>(null);

  useEffect(() => {
    api.settings().then(setSettings).catch(() => setSettings(null));
  }, []);

  async function save(next: Settings) {
    try {
      setSettings(await api.saveSettings(next));
      onMessage("Reminder settings saved.");
    } catch (err) {
      onMessage(String(err));
    }
  }

  async function runNow() {
    try {
      const r = await api.online<{ queued: number }>("POST", "/v1/reminders/run");
      onMessage(`${r.queued} payment reminder(s) queued for WhatsApp.`);
    } catch (err) {
      onMessage(String(err));
    }
  }

  if (!settings) return null;
  return (
    <div className="card wide">
      <h2>Payment reminders</h2>
      <p className="hint">
        Customers with a recovery schedule or installment due get a WhatsApp reminder on the due day, then every third day
        while it stays unpaid. Reminders are about their own account, so they do not need marketing consent.
      </p>
      <div className="grid">
        <label className="check">
          <input
            type="checkbox"
            checked={settings.payment_reminders}
            onChange={(e) => void save({ ...settings, payment_reminders: e.target.checked })}
          />{" "}
          Send reminders automatically
        </label>
        <label>
          Send after
          <select value={settings.reminder_hour} onChange={(e) => void save({ ...settings, reminder_hour: Number(e.target.value) })}>
            {Array.from({ length: 24 }, (_, h) => (
              <option key={h} value={h}>
                {String(h).padStart(2, "0")}:00
              </option>
            ))}
          </select>
        </label>
      </div>
      <div className="actions">
        <button className="secondary" onClick={() => void runNow()}>
          Send today's reminders now
        </button>
      </div>
    </div>
  );
}

function Campaigns({ refreshKey, onMessage }: { refreshKey: number; onMessage: (m: string) => void }) {
  const [campaigns, setCampaigns] = useState<Campaign[]>([]);
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("new_arrival");
  const [params, setParams] = useState("{name}, ");
  const [kind, setKind] = useState<AudienceKind>("all");
  const [value, setValue] = useState("");
  const [count, setCount] = useState<number | null>(null);

  const load = useCallback(() => {
    api.online<Campaign[]>("GET", "/v1/campaigns").then(setCampaigns).catch(() => setCampaigns([]));
  }, []);
  useEffect(load, [load, refreshKey]);

  function audience(): Audience {
    switch (kind) {
      case "area":
        return { kind, area: value };
      case "category":
        return { kind, category: value };
      case "inactive":
        return { kind, days: Number(value) || 60 };
      default:
        return { kind: "all" };
    }
  }

  async function send(e: FormEvent, dryRun: boolean) {
    e.preventDefault();
    const body = {
      id: crypto.randomUUID(),
      name,
      template: template.trim(),
      params: params.split(",").map((p) => p.trim()).filter(Boolean),
      audience: audience(),
      dry_run: dryRun,
    };
    try {
      const r = await api.online<{ audience: number; queued: number }>("POST", "/v1/campaigns", body);
      if (dryRun) {
        setCount(r.audience);
      } else {
        onMessage(`Campaign queued to ${r.queued} customer(s).`);
        setName("");
        setCount(null);
        load();
      }
    } catch (err) {
      onMessage(String(err));
    }
  }

  return (
    <div className="card wide">
      <h2>WhatsApp campaigns</h2>
      <p className="hint">
        New arrivals, offers and greetings go only to customers who agreed to receive them (tick "Marketing messages" on the
        customer). The template must be approved in Meta first. Customers can reply STOP to opt out. In parameters,{" "}
        <code>{"{name}"}</code> becomes the customer's name.
      </p>
      <form onSubmit={(e) => void send(e, false)}>
        <div className="grid">
          <label>
            Campaign name
            <input required maxLength={120} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <label>
            Template
            <input required pattern="[a-z0-9_]{1,64}" value={template} onChange={(e) => setTemplate(e.target.value)} />
          </label>
          <label>
            Parameters (comma separated)
            <input value={params} onChange={(e) => setParams(e.target.value)} />
          </label>
          <label>
            Send to
            <select value={kind} onChange={(e) => setKind(e.target.value as AudienceKind)}>
              {Object.entries(AUDIENCES).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </label>
          {kind !== "all" && (
            <label>
              {kind === "inactive" ? "Days without a visit" : kind === "area" ? "Area" : "Category"}
              <input required value={value} inputMode={kind === "inactive" ? "numeric" : "text"} onChange={(e) => setValue(e.target.value)} />
            </label>
          )}
        </div>
        {count !== null && <p>This campaign would reach {count} customer(s).</p>}
        <div className="actions">
          <button type="button" className="secondary" onClick={(e) => void send(e, true)}>
            Count recipients
          </button>
          <button type="submit">Send campaign</button>
        </div>
      </form>
      <table>
        <thead>
          <tr>
            <th>Date</th>
            <th>Campaign</th>
            <th>Template</th>
            <th>Queued</th>
            <th>Sent</th>
            <th>Failed</th>
          </tr>
        </thead>
        <tbody>
          {campaigns.map((c) => (
            <tr key={c.id}>
              <td>{c.created_at.slice(0, 10)}</td>
              <td>{c.name}</td>
              <td>{c.template}</td>
              <td>{c.queued}</td>
              <td>{c.sent}</td>
              <td className={c.failed > 0 ? "owes" : ""}>{c.failed}</td>
            </tr>
          ))}
          {campaigns.length === 0 && (
            <tr>
              <td colSpan={6} className="empty">
                No campaigns yet.
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

function Tasks({ refreshKey, onMessage }: { refreshKey: number; onMessage: (m: string) => void }) {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [title, setTitle] = useState("");
  const [due, setDue] = useState(new Date().toISOString().slice(0, 10));
  const [assignee, setAssignee] = useState("");

  const load = useCallback(() => {
    api.online<Task[]>("GET", "/v1/tasks").then(setTasks).catch(() => setTasks([]));
  }, []);
  useEffect(load, [load, refreshKey]);
  useEffect(() => {
    api.online<StaffMember[]>("GET", "/v1/staff").then((s) => setStaff(s.filter((x) => x.active))).catch(() => setStaff([]));
  }, []);

  async function add(e: FormEvent) {
    e.preventDefault();
    try {
      await api.online("POST", "/v1/tasks", {
        id: crypto.randomUUID(),
        title,
        due_date: due,
        customer_id: null,
        assigned_to: assignee || null,
      });
      setTitle("");
      load();
    } catch (err) {
      onMessage(String(err));
    }
  }

  async function done(t: Task) {
    try {
      await api.online("POST", `/v1/tasks/${t.id}/done`);
      load();
    } catch (err) {
      onMessage(String(err));
    }
  }

  const today = new Date().toISOString().slice(0, 10);
  return (
    <div className="card wide">
      <h2>Follow-ups</h2>
      <form className="inline" onSubmit={add}>
        <label>
          Task
          <input required maxLength={300} placeholder="Call Bilal about the new taps" value={title} onChange={(e) => setTitle(e.target.value)} />
        </label>
        <label>
          Due
          <input type="date" value={due} onChange={(e) => setDue(e.target.value)} />
        </label>
        {staff.length > 0 && (
          <label>
            For
            <select value={assignee} onChange={(e) => setAssignee(e.target.value)}>
              <option value="">Anyone</option>
              {staff.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <button type="submit">Add</button>
      </form>
      <ul className="list">
        {tasks.map((t) => (
          <li key={t.id}>
            <span>
              <strong className={t.due_date < today ? "owes" : ""}>{t.due_date}</strong> {t.title}
              {t.customer_name && <small> · {t.customer_name}</small>}
              {t.assigned_name && <small> · {t.assigned_name}</small>}
            </span>
            <button className="secondary" onClick={() => void done(t)}>
              Done
            </button>
          </li>
        ))}
        {tasks.length === 0 && <li className="empty">No open follow-ups.</li>}
      </ul>
    </div>
  );
}
