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
      {/* The tools from the opening scene drift quietly behind the card. */}
      <svg className="login-tools" viewBox="0 0 1200 800" aria-hidden="true" preserveAspectRatio="xMidYMid slice">
        <g className="lt lt1" transform="translate(180 170) rotate(-25)">
          <circle r="34" className="lt-ring" />
          <rect x="-9" y="30" width="18" height="110" rx="9" />
        </g>
        <g className="lt lt2" transform="translate(1000 230) rotate(20)">
          <rect x="0" y="-8" width="140" height="16" rx="8" />
          <rect x="-30" y="-24" width="56" height="44" rx="8" />
        </g>
        <g className="lt lt3" transform="translate(960 620) rotate(-35)">
          <rect x="-6" y="-120" width="12" height="80" />
          <rect x="-18" y="-190" width="36" height="74" rx="14" />
        </g>
        <g className="lt lt4" transform="translate(230 620)">
          <polygon points="0,-30 26,-15 26,15 0,30 -26,15 -26,-15" />
        </g>
      </svg>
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
