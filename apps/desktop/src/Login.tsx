import { FormEvent, useState } from "react";
import { api, Session } from "./api";

export function Login({ onLogin }: { onLogin: (s: Session) => void }) {
  const [shopCode, setShopCode] = useState("");
  const [phone, setPhone] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      onLogin(await api.login(shopCode, phone, password));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="login">
      <form onSubmit={submit} className="card" aria-labelledby="login-title">
        <h1 id="login-title">NPI System</h1>
        <label>
          Shop code
          <input autoFocus required value={shopCode} onChange={(e) => setShopCode(e.target.value)} />
        </label>
        <label>
          Phone
          <input required inputMode="tel" value={phone} onChange={(e) => setPhone(e.target.value)} />
        </label>
        <label>
          Password
          <input
            required
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        {error && <p role="alert" className="error">{error}</p>}
        <button type="submit" disabled={busy}>
          {busy ? "Signing in…" : "Sign in"}
        </button>
      </form>
    </main>
  );
}
