import { friendly } from "./toast";
import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, Audience, Campaign, Settings, StaffMember, Task } from "./api";

type AudienceKind = Audience["kind"];

const AUDIENCES: Record<AudienceKind, string> = {
  all: "All customers who agreed",
  area: "Customers in an area",
  category: "Bought from a category",
  inactive: "Not seen for some days",
};

/** Ready ideas: the template to approve in Meta and what its blanks mean. */
export const CAMPAIGN_IDEAS = [
  { template: "new_arrival", label: "New stock arrived", params: "{name}, Bosch drill machines", blanks: ["customer name", "what arrived"] },
  { template: "special_offer", label: "Offer / discount", params: "{name}, 10% off all paints, 31 December", blanks: ["customer name", "the offer", "last day"] },
  { template: "festival_greeting", label: "Eid / festival greeting", params: "{name}, Eid Mubarak", blanks: ["customer name", "greeting"] },
  { template: "we_miss_you", label: "Haven't seen you", params: "{name}", blanks: ["customer name"] },
] as const;

/** Parameters as the first customer would see them. */
export function previewParams(params: string, sampleName: string): string[] {
  return params
    .split(",")
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => p.replace(/\{name\}/g, sampleName));
}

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
      onMessage(friendly(err));
    }
  }

  async function runNow() {
    try {
      const r = await api.online<{ queued: number }>("POST", "/v1/reminders/run");
      onMessage(`${r.queued} payment reminder(s) queued for WhatsApp.`);
    } catch (err) {
      onMessage(friendly(err));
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
  const [counting, setCounting] = useState(false);

  // Count who it would reach as soon as the audience changes (a dry run, nothing is sent).
  useEffect(() => {
    if (kind !== "all" && !value.trim()) {
      setCount(null);
      return;
    }
    let stale = false;
    setCounting(true);
    const t = setTimeout(() => {
      api
        .online<{ audience: number }>("POST", "/v1/campaigns", {
          id: crypto.randomUUID(),
          name: "count",
          template: "count_only",
          params: [],
          audience: kind === "area" ? { kind, area: value } : kind === "category" ? { kind, category: value } : kind === "inactive" ? { kind, days: Number(value) || 60 } : { kind: "all" },
          dry_run: true,
        })
        .then((r) => !stale && setCount(r.audience))
        .catch(() => !stale && setCount(null))
        .finally(() => !stale && setCounting(false));
    }, 500);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [kind, value]);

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
      onMessage(friendly(err));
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
      <div className="chips" role="group" aria-label="Campaign ideas">
        {CAMPAIGN_IDEAS.map((i) => (
          <button
            key={i.template}
            type="button"
            className={`chip ${template === i.template ? "on" : ""}`}
            aria-pressed={template === i.template}
            onClick={() => {
              setTemplate(i.template);
              setParams(i.params);
              if (!name.trim()) setName(i.label);
            }}
          >
            {i.label}
          </button>
        ))}
      </div>
      <form onSubmit={(e) => void send(e, false)} className="campaign-form">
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
        <div className="wa-preview" aria-label="Message preview">
          <div className="wa-bubble">
            <small className="wa-template">{template || "template"}</small>
            {previewParams(params, "Ali Raza").map((p, i) => (
              <span key={i} className="wa-param">
                <em>{CAMPAIGN_IDEAS.find((x) => x.template === template)?.blanks[i] ?? `blank ${i + 1}`}:</em> {p}
              </span>
            ))}
            {previewParams(params, "").length === 0 && <span className="hint">No parameters.</span>}
            <small className="wa-foot">Reply STOP to stop offers · 10:30 ✓✓</small>
          </div>
          <p aria-live="polite" className="reach">
            {counting ? "Counting…" : count === null ? "Fill in who to send to." : <>Reaches <strong>{count}</strong> customer{count === 1 ? "" : "s"} who agreed to offers.</>}
          </p>
        </div>
        <div className="actions">
          <button type="submit" disabled={count === 0}>Send campaign{count ? ` to ${count}` : ""}</button>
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
            <th>Delivered</th>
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
              <td>
                <span className="mini-bar" role="img" aria-label={`${c.queued ? Math.round((c.sent / c.queued) * 100) : 0}% sent`}>
                  <span style={{ width: `${c.queued ? Math.round((c.sent / c.queued) * 100) : 0}%` }} />
                </span>
              </td>
            </tr>
          ))}
          {campaigns.length === 0 && (
            <tr>
              <td colSpan={7} className="empty">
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
      onMessage(friendly(err));
    }
  }

  async function done(t: Task) {
    try {
      await api.online("POST", `/v1/tasks/${t.id}/done`);
      load();
    } catch (err) {
      onMessage(friendly(err));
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
