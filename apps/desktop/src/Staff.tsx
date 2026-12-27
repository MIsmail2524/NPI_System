import { FormEvent, useCallback, useEffect, useMemo, useState } from "react";
import { api, Device, StaffMember } from "./api";
import { Confirm, Field, FormDialog } from "./fields";
import { formatPhone } from "./money";
import { timeAgo } from "./table";
import { friendly, useToast } from "./toast";

/** What each role can do, in plain words (matches the server's RBAC). */
export const ROLES = [
  { id: "cashier", label: "Cashier", can: "Sales, payments, stock in / out, day end" },
  { id: "agent", label: "Recovery agent", can: "Phone app: route, collect payments, orders" },
  { id: "manager", label: "Manager", can: "Everything except WhatsApp and owner settings" },
] as const;
const ROLE_LABEL: Record<string, string> = { owner: "Owner", cashier: "Cashier", agent: "Recovery agent", manager: "Manager" };

/** 0 (too short) to 4 (strong): length first, then variety. */
export function passwordStrength(pw: string): { score: 0 | 1 | 2 | 3 | 4; label: string } {
  if (pw.length < 8) return { score: 0, label: "Too short" };
  let score = 1;
  if (pw.length >= 12) score++;
  if (pw.length >= 16) score++;
  const kinds = [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((r) => r.test(pw)).length;
  if (kinds >= 3) score++;
  if (/^(.)\1+$/.test(pw) || /^(?:12345678|password|qwerty)/i.test(pw)) score = 1;
  const s = Math.min(4, score) as 1 | 2 | 3 | 4;
  return { score: s, label: ["", "Weak", "Fair", "Good", "Strong"][s] };
}

const WORDS = ["kursi", "pani", "chai", "sadak", "bijli", "darwaza", "pankha", "kitab", "bazaar", "rang", "mitti", "chabi", "taala", "pech", "keel", "naal"];
/** Easy-to-say password: four words and two digits, picked with crypto. */
export function makePassword(rand: (n: number) => number = (n) => crypto.getRandomValues(new Uint32Array(1))[0] % n): string {
  const w = () => WORDS[rand(WORDS.length)];
  return `${w()}-${w()}-${w()}-${w()}-${10 + rand(90)}`;
}

function StrengthMeter({ password }: { password: string }) {
  if (!password) return null;
  const { score, label } = passwordStrength(password);
  return (
    <span className={`strength s${score}`} aria-live="polite">
      <span className="strength-bar" aria-hidden="true">
        {[1, 2, 3, 4].map((i) => (
          <i key={i} className={i <= score ? "on" : ""} />
        ))}
      </span>
      {label}
    </span>
  );
}

export function Staff() {
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [devices, setDevices] = useState<Device[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [form, setForm] = useState({ name: "", phone: "", role: "cashier", password: "" });
  const [resetFor, setResetFor] = useState<StaffMember | null>(null);
  const [blocking, setBlocking] = useState<Device | null>(null);
  const [disabling, setDisabling] = useState<StaffMember | null>(null);
  const [query, setQuery] = useState("");
  const [showPw, setShowPw] = useState(false);
  const toast = useToast();
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const digits = q.replace(/\D/g, "");
    return staff.filter((s) => !q || s.name.toLowerCase().includes(q) || (ROLE_LABEL[s.role] ?? s.role).toLowerCase().includes(q) || (digits.length >= 3 && (s.phone ?? "").includes(digits)));
  }, [staff, query]);
  const activeCount = staff.filter((s) => s.active).length;

  const load = useCallback(() => {
    api.online<StaffMember[]>("GET", "/v1/staff").then(setStaff).catch((e) => setMessage(friendly(e)));
    api.online<Device[]>("GET", "/v1/devices").then(setDevices).catch(() => setDevices([]));
  }, []);
  useEffect(load, [load]);

  async function act(fn: () => Promise<unknown>, done: string): Promise<boolean> {
    try {
      await fn();
      toast("ok", done);
      load();
      return true;
    } catch (err) {
      toast("error", `Not done: ${friendly(err)}`);
      return false;
    }
  }

  function add(e: FormEvent) {
    e.preventDefault();
    void act(() => api.online("POST", "/v1/staff", form), `${form.name} can now sign in.`).then(
      (ok) => ok && setForm({ name: "", phone: "", role: "cashier", password: "" }),
    );
  }

  return (
    <section className="reports">
      {message && <p role="status">{message}</p>}
      <div className="card wide">
        <div className="card-head">
          <h2>Staff</h2>
          <span className="hint">
            {activeCount} active{staff.length > activeCount ? ` · ${staff.length - activeCount} disabled` : ""}
          </span>
        </div>
        {staff.length > 5 && (
          <label className="table-search">
            Find staff
            <input type="search" placeholder="Name, phone or role" value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
        )}
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>Phone</th>
              <th>Role</th>
              <th>Status</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {shown.map((s) => (
              <tr key={s.id} className={s.active ? "" : "muted-row"}>
                <td>
                  <span className="staff-avatar" aria-hidden="true">
                    {s.name.trim().charAt(0).toUpperCase()}
                  </span>
                  {s.name}
                </td>
                <td>{formatPhone(s.phone)}</td>
                <td>
                  <span className={`role-badge ${s.role}`}>{ROLE_LABEL[s.role] ?? s.role}</span>
                </td>
                <td>
                  <span className={`status-pill ${s.active ? "sent" : "failed"}`}>{s.active ? "active" : "disabled"}</span>
                </td>
                <td className="actions">
                  {s.role !== "owner" && (
                    <>
                      <button
                        className="secondary"
                        onClick={() => setResetFor(s)}
                      >
                        Reset password
                      </button>
                      <button
                        className="secondary"
                        onClick={() =>
                          s.active
                            ? setDisabling(s)
                            : void act(() => api.online("POST", `/v1/staff/${s.id}/active`, { active: true }), `${s.name} is active again.`)
                        }
                      >
                        {s.active ? "Disable" : "Enable"}
                      </button>
                    </>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <form className="staff-add" onSubmit={add}>
          <h3>Add a staff member</h3>
          <fieldset className="role-cards">
            <legend>What will they do?</legend>
            {ROLES.map((r) => (
              <label key={r.id} className={`role-card ${form.role === r.id ? "on" : ""}`}>
                <input type="radio" name="role" value={r.id} checked={form.role === r.id} onChange={() => setForm({ ...form, role: r.id })} />
                <strong>{r.label}</strong>
                <small>{r.can}</small>
              </label>
            ))}
          </fieldset>
          <div className="grid">
            <label>
              Name
              <input required value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} />
            </label>
            <label>
              Phone (they sign in with it)
              <input required inputMode="tel" placeholder="03xx xxxxxxx" value={form.phone} onChange={(e) => setForm({ ...form, phone: e.target.value })} />
            </label>
            <label>
              First password
              <span className="pw-row">
                <input
                  required
                  type={showPw ? "text" : "password"}
                  minLength={8}
                  autoComplete="new-password"
                  value={form.password}
                  onChange={(e) => setForm({ ...form, password: e.target.value })}
                />
                <button type="button" className="secondary" aria-pressed={showPw} onClick={() => setShowPw(!showPw)}>
                  {showPw ? "Hide" : "Show"}
                </button>
                <button
                  type="button"
                  className="secondary"
                  title="Make an easy-to-say password"
                  onClick={() => {
                    setForm({ ...form, password: makePassword() });
                    setShowPw(true);
                  }}
                >
                  Make one
                </button>
              </span>
              <StrengthMeter password={form.password} />
            </label>
          </div>
          <div className="actions">
            <button type="submit">Add {ROLE_LABEL[form.role]?.toLowerCase() ?? "staff member"}</button>
          </div>
        </form>
      </div>
      {devices.length > 0 && (
        <div className="card">
          <h2>Devices</h2>
          <table>
            <thead>
              <tr>
                <th>Device</th>
                <th>Bill range</th>
                <th>Last used by</th>
                <th>Last seen</th>
                <th>Status</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {devices.map((d) => (
                <tr key={d.id}>
                  <td>{d.name}</td>
                  <td>{d.bill_prefix}</td>
                  <td>{d.last_user ?? "—"}</td>
                  <td title={d.last_seen_at ?? ""}>{timeAgo(d.last_seen_at)}</td>
                  <td>
                    <span className={`status-pill ${d.revoked ? "failed" : "sent"}`}>{d.revoked ? "blocked" : "active"}</span>
                  </td>
                  <td>
                    {!d.revoked && (
                      <button
                        className="secondary"
                        onClick={() => setBlocking(d)}
                      >
                        Block (lost or stolen)
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {resetFor && <PasswordDialog member={resetFor} onCancel={() => setResetFor(null)} onDone={(text) => { setResetFor(null); toast("ok", text); }} />}
      {blocking && (
        <Confirm
          title={`Block ${blocking.name}?`}
          confirmLabel="Yes, block it"
          danger
          onCancel={() => setBlocking(null)}
          onConfirm={() => {
            const d = blocking;
            setBlocking(null);
            void act(() => api.online("POST", `/v1/devices/${d.id}/revoke`), `${d.name} is blocked.`);
          }}
        >
          <p>Anyone using it is signed out at once and it cannot sign in again. Use this for a lost or stolen phone or computer.</p>
        </Confirm>
      )}
      {disabling && (
        <Confirm
          title={`Disable ${disabling.name}?`}
          confirmLabel="Yes, disable"
          danger
          onCancel={() => setDisabling(null)}
          onConfirm={() => {
            const m = disabling;
            setDisabling(null);
            void act(() => api.online("POST", `/v1/staff/${m.id}/active`, { active: false }), `${m.name} is signed out and disabled.`);
          }}
        >
          <p>They are signed out on every device. You can enable them again later; their past work stays.</p>
        </Confirm>
      )}
    </section>
  );
}

function PasswordDialog({ member, onDone, onCancel }: { member: StaffMember; onDone: (text: string) => void; onCancel: () => void }) {
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const short = password.length > 0 && password.length < 8;
  const mismatch = again.length > 0 && again !== password;
  return (
    <FormDialog
      title={`New password for ${member.name}`}
      submitLabel="Set password"
      busy={busy}
      error={error}
      onCancel={onCancel}
      onSubmit={() => {
        if (password.length < 8) return setError("Use at least 8 characters.");
        if (again !== password) return setError("The two passwords are not the same.");
        setBusy(true);
        api
          .online("POST", `/v1/staff/${member.id}/password`, { password })
          .then(() => onDone(`Password changed. ${member.name} is signed out everywhere and signs in with the new one.`))
          .catch((e) => {
            setError(friendly(e));
            setBusy(false);
          });
      }}
    >
      <Field label="New password" hint="At least 8 characters. A short sentence is easy to remember." error={short ? "Too short" : null}>
        {(p) => <input {...p} type="password" autoFocus autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} />}
      </Field>
      <StrengthMeter password={password} />
      <Field label="Type it again" error={mismatch ? "Not the same as above" : null}>
        {(p) => <input {...p} type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} />}
      </Field>
    </FormDialog>
  );
}
