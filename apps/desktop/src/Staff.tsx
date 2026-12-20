import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, Device, StaffMember } from "./api";
import { Confirm, Field, FormDialog } from "./fields";
import { friendly, useToast } from "./toast";

export function Staff() {
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [devices, setDevices] = useState<Device[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [form, setForm] = useState({ name: "", phone: "", role: "cashier", password: "" });
  const [resetFor, setResetFor] = useState<StaffMember | null>(null);
  const [blocking, setBlocking] = useState<Device | null>(null);
  const [disabling, setDisabling] = useState<StaffMember | null>(null);
  const toast = useToast();

  const load = useCallback(() => {
    api.online<StaffMember[]>("GET", "/v1/staff").then(setStaff).catch((e) => setMessage(String(e)));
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
      <div className="card">
        <h2>Staff</h2>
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
            {staff.map((s) => (
              <tr key={s.id}>
                <td>{s.name}</td>
                <td>{s.phone}</td>
                <td>{s.role}</td>
                <td>{s.active ? "active" : "disabled"}</td>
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
        <form className="grid" onSubmit={add}>
          <label>
            Name
            <input required value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} />
          </label>
          <label>
            Phone
            <input required inputMode="tel" value={form.phone} onChange={(e) => setForm({ ...form, phone: e.target.value })} />
          </label>
          <label>
            Role
            <select value={form.role} onChange={(e) => setForm({ ...form, role: e.target.value })}>
              <option value="cashier">Cashier</option>
              <option value="agent">Recovery agent</option>
              <option value="manager">Manager</option>
            </select>
          </label>
          <label>
            First password
            <input
              required
              type="password"
              minLength={8}
              value={form.password}
              onChange={(e) => setForm({ ...form, password: e.target.value })}
            />
          </label>
          <div className="actions">
            <button type="submit">Add staff member</button>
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
                  <td>{d.revoked ? "blocked" : "active"}</td>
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
      <Field label="Type it again" error={mismatch ? "Not the same as above" : null}>
        {(p) => <input {...p} type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} />}
      </Field>
    </FormDialog>
  );
}
