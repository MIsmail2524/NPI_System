import { FormEvent, useState } from "react";
import { api, Session } from "./api";

const REMEMBER = "retailos.login";

type Remembered = { shopCode: string; phone: string; name?: string };

function remembered(): Remembered | null {
  try {
    const raw = localStorage.getItem(REMEMBER);
    return raw ? (JSON.parse(raw) as Remembered) : null;
  } catch {
    return null;
  }
}

/** Sign in. The shop and the last person are remembered on this computer, so
 * day to day only the password is typed. */
export function Login({ onLogin }: { onLogin: (s: Session) => void }) {
  const saved = remembered();
  const [known, setKnown] = useState(saved !== null);
  const [shopCode, setShopCode] = useState(saved?.shopCode ?? "");
  const [phone, setPhone] = useState(saved?.phone ?? "");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const session = await api.login(shopCode.trim(), phone.trim(), password);
      try {
        localStorage.setItem(REMEMBER, JSON.stringify({ shopCode: shopCode.trim(), phone: phone.trim(), name: session.user_name }));
      } catch {
        // Storage can be unavailable; signing in still works.
      }
      onLogin(session);
    } catch (err) {
      const text = String(err);
      setError(
        /invalid|credential|401/i.test(text)
          ? "Shop code, phone or password is not right. Check them and try again."
          : /lock/i.test(text)
            ? "Too many wrong tries. Wait a few minutes, then try again."
            : /network|connect|offline|error sending/i.test(text)
              ? "Cannot reach the server. Check the internet connection. (Signing in for the first time on a computer needs internet.)"
              : text,
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="login">
      <form onSubmit={submit} className="card login-card" aria-labelledby="login-title">
        <div className="brand big" id="login-title">
          RetailOS
        </div>
        {known ? (
          <div className="who-box">
            <p>
              Signing in as <strong>{saved?.name ?? phone}</strong>
              <small>
                Shop {shopCode} · {phone}
              </small>
            </p>
            <button type="button" className="link" onClick={() => { setKnown(false); setPhone(""); }}>
              Not you?
            </button>
          </div>
        ) : (
          <>
            <label>
              Shop code
              <input autoFocus required autoComplete="organization" value={shopCode} onChange={(e) => setShopCode(e.target.value)} />
            </label>
            <label>
              Your phone number
              <input required inputMode="tel" autoComplete="username" placeholder="03001234567" value={phone} onChange={(e) => setPhone(e.target.value)} />
            </label>
          </>
        )}
        <label>
          Password
          <input
            required
            autoFocus={known}
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <button type="submit" className="big-button" disabled={busy}>
          {busy ? "Signing in…" : "Sign in"}
        </button>
      </form>
    </main>
  );
}
