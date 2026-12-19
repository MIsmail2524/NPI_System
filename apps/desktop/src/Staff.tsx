import { FormEvent, useCallback, useEffect, useState } from "react";
import { api, Device, StaffMember } from "./api";

export function Staff() {
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [devices, setDevices] = useState<Device[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [form, setForm] = useState({ name: "", phone: "", role: "cashier", password: "" });

  const load = useCallback(() => {
    api.online<StaffMember[]>("GET", "/v1/staff").then(setStaff).catch((e) => setMessage(String(e)));
    api.online<Device[]>("GET", "/v1/devices").then(setDevices).catch(() => setDevices([]));
  }, []);
  useEffect(load, [load]);

  async function act(fn: () => Promise<unknown>, done: string) {
    try {
      await fn();
      setMessage(done);
      load();
    } catch (err) {
      setMessage(String(err));
    }
  }

  function add(e: FormEvent) {
    e.preventDefault();
    void act(() => api.online("POST", "/v1/staff", form), `${form.name} can now sign in.`).then(() =>
      setForm({ name: "", phone: "", role: "cashier", password: "" }),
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
                        onClick={() => {
                          const password = window.prompt(`New password for ${s.name} (at least 8 characters)`);
                          if (password) {
                            void act(() => api.online("POST", `/v1/staff/${s.id}/password`, { password }), "Password changed.");
                          }
                        }}
                      >
                        Reset password
                      </button>
                      <button
                        className="secondary"
                        onClick={() =>
                          void act(
                            () => api.online("POST", `/v1/staff/${s.id}/active`, { active: !s.active }),
                            s.active ? `${s.name} is signed out and disabled.` : `${s.name} is active again.`,
                          )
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
                        onClick={() => {
                          if (window.confirm(`Block ${d.name}? Anyone using it is signed out immediately.`)) {
                            void act(() => api.online("POST", `/v1/devices/${d.id}/revoke`), "Device blocked.");
                          }
                        }}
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
    </section>
  );
}
