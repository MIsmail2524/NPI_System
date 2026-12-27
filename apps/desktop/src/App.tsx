import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, inTauri, Rejected, Session, Status } from "./api";
import { AddRecovery } from "./AddRecovery";
import { BillForm } from "./BillForm";
import { Customers } from "./Customers";
import { DisplayMenu, useClosingMenu } from "./DisplayMenu";
import { useDialogFocus } from "./fields";
import { Home } from "./Home";
import { Icon } from "./Icon";
import { Insights } from "./Insights";
import { Login } from "./Login";
import { Marketing } from "./Marketing";
import { Messages } from "./Messages";
import { allItems, HOME, menuFor, Screen, screenForKey } from "./nav";
import { L, t } from "./i18n";
import { Palette, PaletteChoice } from "./Palette";
import { Operations } from "./Operations";
import { Orders } from "./Orders";
import { Quotes } from "./Quotes";
import { SpecialOrders } from "./SpecialOrders";
import { Products } from "./Products";
import { Purchases } from "./Purchases";
import { Recovery } from "./Recovery";
import { Reports } from "./Reports";
import { Sales } from "./Sales";
import { SettingsPage } from "./SettingsPage";
import { Staff } from "./Staff";
import { Stock } from "./Stock";
import "./App.css";

type SyncState = { kind: "ok" | "busy" | "offline"; text: string };

function App() {
  const [session, setSession] = useState<Session | null>(null);
  const [screen, setScreen] = useState<Screen>("home");
  const [status, setStatus] = useState<Status | null>(null);
  const [sync, setSync] = useState<SyncState>({ kind: "busy", text: "Connecting…" });
  const [rejected, setRejected] = useState<Rejected[]>([]);
  const [refreshKey, setRefreshKey] = useState(0);
  const [help, setHelp] = useState(false);
  const [palette, setPalette] = useState(false);
  // What the palette asked a screen to open (a customer, or a product search).
  const [focus, setFocus] = useState<{ customer?: string; product?: string; day?: string; n: number }>({ n: 0 });
  const mainRef = useRef<HTMLElement>(null);
  const userMenu = useClosingMenu();

  const refresh = useCallback(() => {
    setRefreshKey((k) => k + 1);
    api.status().then(setStatus).catch(() => undefined);
    api.rejected().then(setRejected).catch(() => undefined);
  }, []);

  const syncNow = useCallback(async () => {
    setSync({ kind: "busy", text: "Syncing…" });
    try {
      await api.syncNow();
      setSync({ kind: "ok", text: `Synced ${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}` });
    } catch {
      setSync({ kind: "offline", text: "Offline — work is saved on this computer" });
    }
    refresh();
  }, [refresh]);

  const go = useCallback((s: Screen) => {
    setScreen(s);
    setHelp(false);
    document.querySelectorAll("details.user-menu[open]").forEach((d) => d.removeAttribute("open"));
    window.scrollTo(0, 0);
    // Keyboard users land on the new screen. A screen that focuses its own
    // first box (the scan box on New sale) keeps that focus.
    requestAnimationFrame(() => {
      const main = mainRef.current;
      if (main && !main.contains(document.activeElement)) main.focus();
    });
  }, []);

  useEffect(() => {
    if (!session) return;
    void syncNow();
    const unlisten = inTauri
      ? [
          listen("synced", () => {
            setSync({ kind: "ok", text: `Synced ${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}` });
            refresh();
          }),
          listen<string>("sync-error", () => setSync({ kind: "offline", text: "Offline — work is saved on this computer" })),
        ]
      : [];
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
        return;
      }
      if (e.key === "F1") {
        e.preventDefault();
        setHelp((h) => !h);
        return;
      }
      if (e.key === "Escape") {
        setHelp(false);
        setPalette(false);
      }
      if (e.key === "F5") {
        e.preventDefault();
        void syncNow();
        return;
      }
      const target = screenForKey(session.role, e);
      if (target) {
        e.preventDefault();
        go(target);
      }
    };
    // Any screen can open a customer or a day's report (see table.tsx).
    const onOpen = (e: Event) => {
      const d = (e as CustomEvent<{ customer?: string; day?: string; screen?: Screen }>).detail;
      if (d.screen) {
        go(d.screen);
      } else if (d.customer) {
        setFocus((f) => ({ customer: d.customer, n: f.n + 1 }));
        go("customers");
      } else if (d.day) {
        setFocus((f) => ({ day: d.day, n: f.n + 1 }));
        go("reports");
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("retailos:open", onOpen);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("retailos:open", onOpen);
      unlisten.forEach((p) => p.then((f) => f()));
    };
  }, [session, refresh, syncNow, go]);

  if (!session) return <Login onLogin={setSession} />;

  const menu = menuFor(session.role);
  const current = allItems(session.role).find((i) => i.id === screen) ?? HOME;
  document.title = `${t(current.label)} · RetailOS`;
  const pending = status?.pending ?? 0;
  const syncKind = sync.kind === "ok" && pending > 0 ? "busy" : sync.kind;
  const syncText = sync.kind === "ok" && pending > 0 ? `${pending} waiting to sync` : sync.text;

  return (
    <div className="shell">
      <button type="button" className="skip-link" onClick={() => mainRef.current?.focus()}>
        Skip to content
      </button>
      <aside className="sidebar" aria-label="Main menu">
        <div className="brand">RetailOS</div>
        <nav>
          <MenuButton item={HOME} icon="home" active={screen === "home"} onClick={() => go("home")} />
          {menu.map((g) => (
            <div key={g.label} className="group">
              <div className="group-label">
                <Icon name={g.icon} />
                <L>{g.label}</L>
              </div>
              {g.items.map((i) => (
                <MenuButton key={i.id} item={i} active={screen === i.id} onClick={() => go(i.id)} />
              ))}
            </div>
          ))}
        </nav>
        <button className="help-link" onClick={() => setHelp(true)}>
          <L>Keyboard keys</L> <kbd>F1</kbd>
        </button>
      </aside>

      <div className="workspace">
        <header className="topbar">
          <div>
            <h1 id="page-title" className="page-title">
              <L>{current.label}</L>
            </h1>
            {current.id !== "home" && (
              <p className="page-hint">
                <L>{current.hint}</L>
              </p>
            )}
          </div>
          <div className="topbar-right">
            <button type="button" className="find-anything" onClick={() => setPalette(true)} aria-keyshortcuts="Control+K">
              🔍 <L>Find anything</L> <kbd>Ctrl K</kbd>
            </button>
            <button className={`sync-pill ${syncKind}`} onClick={() => void syncNow()} title="Sync now (F5)">
              <span className="dot" aria-hidden="true" />
              <span role="status">{syncText}</span>
            </button>
            <DisplayMenu />
            <details className="user-menu" ref={userMenu}>
              <summary>
                {session.user_name} <small>{session.role}</small>
              </summary>
              <div className="menu-pop">
                <p>
                  Counter <strong>{session.bill_prefix}</strong>
                </p>
                <button
                  className="secondary"
                  onClick={async () => {
                    await api.logout();
                    setSession(null);
                    setScreen("home");
                  }}
                >
                  <L>Log out</L>
                </button>
              </div>
            </details>
          </div>
        </header>

        {syncKind === "offline" && (
          <div className="banner offline" role="status">
            <strong>Offline.</strong> Sales, payments and stock are saved on this computer and are sent when the internet is
            back. Reports and WhatsApp wait until then.
            <button type="button" className="secondary" onClick={() => void syncNow()}>
              Try again <kbd>F5</kbd>
            </button>
          </div>
        )}
        {rejected.length > 0 && (
          <details className="banner danger">
            <summary>
              {rejected.length} change(s) were refused by the server. Open to see why.
            </summary>
            <ul>
              {rejected.map((r) => (
                <li key={r.idempotency_key}>
                  {r.kind}: {r.reason}
                </li>
              ))}
            </ul>
          </details>
        )}

        <main ref={mainRef} tabIndex={-1} aria-labelledby="page-title">
          {screen === "home" && <Home session={session} refreshKey={refreshKey} go={go} />}
          {screen === "sale" && <BillForm onSaved={refresh} />}
          {screen === "sales" && <Sales refreshKey={refreshKey} onChanged={refresh} />}
          {screen === "addRecovery" && <AddRecovery onChanged={refresh} />}
          {screen === "orders" && <Orders refreshKey={refreshKey} />}
          {screen === "quotes" && <Quotes refreshKey={refreshKey} />}
          {screen === "special" && <SpecialOrders refreshKey={refreshKey} />}
          {screen === "customers" && <Customers key={`c${focus.n}`} refreshKey={refreshKey} onChanged={refresh} openId={focus.customer} />}
          {screen === "recovery" && <Recovery refreshKey={refreshKey} />}
          {screen === "products" && <Products key={`p${focus.n}`} refreshKey={refreshKey} onChanged={refresh} initialQuery={focus.product} />}
          {screen === "stock" && <Stock refreshKey={refreshKey} onChanged={refresh} />}
          {screen === "purchases" && <Purchases onChanged={refresh} />}
          {screen === "money" && <Operations onChanged={refresh} />}
          {screen === "reports" && <Reports key={`r${focus.n}`} refreshKey={refreshKey} initialDate={focus.day} />}
          {screen === "insights" && <Insights refreshKey={refreshKey} />}
          {screen === "marketing" && <Marketing refreshKey={refreshKey} />}
          {screen === "staff" && <Staff />}
          {screen === "whatsapp" && <Messages />}
          {screen === "settings" && <SettingsPage owner={session.role === "owner"} />}
        </main>
      </div>

      {palette && (
        <Palette
          items={allItems(session.role)}
          onClose={() => setPalette(false)}
          onChoose={(c: PaletteChoice) => {
            setPalette(false);
            if (c.kind === "screen") go(c.screen);
            else if (c.kind === "sync") void syncNow();
            else if (c.kind === "customer") {
              setFocus((f) => ({ customer: c.id, n: f.n + 1 }));
              go("customers");
            } else {
              setFocus((f) => ({ product: c.query, n: f.n + 1 }));
              go("products");
            }
          }}
        />
      )}
      {help && <KeysHelp role={session.role} onClose={() => setHelp(false)} />}
    </div>
  );
}

function MenuButton({
  item,
  icon,
  active,
  onClick,
}: {
  item: { label: string; key?: string };
  icon?: "home";
  active: boolean;
  onClick: () => void;
}) {
  return (
    <button
      className={`menu-item${active ? " active" : ""}`}
      aria-current={active ? "page" : undefined}
      aria-keyshortcuts={item.key}
      onClick={onClick}
    >
      {icon && <Icon name={icon} />}
      <span>
        <L>{item.label}</L>
      </span>
      {item.key && <kbd>{item.key}</kbd>}
    </button>
  );
}

function KeysHelp({ role, onClose }: { role: string; onClose: () => void }) {
  const order = (k: string) => (k.startsWith("F") ? Number(k.slice(1)) : 0);
  const keyed = allItems(role)
    .filter((i) => i.key)
    .sort((a, b) => order(a.key ?? "") - order(b.key ?? ""));
  const box = useDialogFocus<HTMLDivElement>();
  return (
    <div ref={box} className="overlay" role="dialog" aria-modal="true" aria-labelledby="keys-title" onClick={onClose}>
      <div className="card dialog" onClick={(e) => e.stopPropagation()}>
        <h2 id="keys-title">Keyboard keys</h2>
        <table>
          <tbody>
            {keyed.map((i) => (
              <tr key={i.id}>
                <td>
                  <kbd>{i.key}</kbd>
                </td>
                <td>
                  <L>{i.label}</L>
                </td>
              </tr>
            ))}
            <tr>
              <td>
                <kbd>F5</kbd>
              </td>
              <td>
                <L>Sync now</L>
              </td>
            </tr>
            <tr>
              <td>
                <kbd>Ctrl</kbd> + <kbd>K</kbd>
              </td>
              <td>Find anything: a screen, customer, phone or product</td>
            </tr>
            <tr>
              <td>
                <kbd>F1</kbd>
              </td>
              <td>Show or hide this list</td>
            </tr>
            <tr>
              <td>
                <kbd>Tab</kbd> / <kbd>Enter</kbd>
              </td>
              <td>Move between boxes / press the focused button</td>
            </tr>
          </tbody>
        </table>
        <div className="actions">
          <button autoFocus onClick={onClose}>
            Close <kbd>Esc</kbd>
          </button>
        </div>
      </div>
    </div>
  );
}

export default App;
