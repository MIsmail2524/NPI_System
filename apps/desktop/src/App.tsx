import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, Rejected, Session, Status } from "./api";
import { BillForm } from "./BillForm";
import { Customers } from "./Customers";
import { InstallmentForm } from "./InstallmentForm";
import { Insights } from "./Insights";
import { Marketing } from "./Marketing";
import { Recovery } from "./Recovery";
import { Stock } from "./Stock";
import { Login } from "./Login";
import { Messages } from "./Messages";
import { Orders } from "./Orders";
import { Products } from "./Products";
import { Purchases } from "./Purchases";
import { Staff } from "./Staff";
import { Operations } from "./Operations";
import { Reports } from "./Reports";
import { SettingsPage } from "./SettingsPage";
import "./App.css";

type Tab =
  | "customers"
  | "bill"
  | "installment"
  | "products"
  | "purchases"
  | "stock"
  | "recovery"
  | "insights"
  | "marketing"
  | "orders"
  | "operations"
  | "reports"
  | "staff"
  | "messages"
  | "settings";
const TABS: { id: Tab; label: string; key: string }[] = [
  { id: "customers", label: "Customers", key: "1" },
  { id: "bill", label: "New bill", key: "2" },
  { id: "installment", label: "Installment sale", key: "3" },
  { id: "products", label: "Products", key: "4" },
  { id: "purchases", label: "Purchases", key: "5" },
  { id: "stock", label: "Stock in/out", key: "s" },
  { id: "recovery", label: "Recovery", key: "r" },
  { id: "insights", label: "Insights", key: "i" },
  { id: "marketing", label: "Reminders & marketing", key: "m" },
  { id: "orders", label: "Orders", key: "6" },
  { id: "operations", label: "Cash & returns", key: "7" },
  { id: "reports", label: "Reports", key: "8" },
  { id: "staff", label: "Staff", key: "9" },
  { id: "messages", label: "WhatsApp", key: "0" },
  { id: "settings", label: "Settings", key: "-" },
];

function App() {
  const [session, setSession] = useState<Session | null>(null);
  const [tab, setTab] = useState<Tab>("customers");
  const [status, setStatus] = useState<Status | null>(null);
  const [syncMessage, setSyncMessage] = useState<string | null>(null);
  const [rejected, setRejected] = useState<Rejected[]>([]);
  const [refreshKey, setRefreshKey] = useState(0);

  const refresh = useCallback(() => {
    setRefreshKey((k) => k + 1);
    api.status().then(setStatus).catch(() => undefined);
    api.rejected().then(setRejected).catch(() => undefined);
  }, []);

  const syncNow = useCallback(async () => {
    setSyncMessage("Syncing…");
    try {
      const r = await api.syncNow();
      setSyncMessage(`Synced: sent ${r.pushed}, received ${r.pulled}${r.rejected ? `, ${r.rejected} rejected` : ""}.`);
    } catch (err) {
      setSyncMessage(String(err));
    }
    refresh();
  }, [refresh]);

  useEffect(() => {
    if (!session) return;
    void syncNow();
    const unlisten = [
      listen("synced", () => refresh()),
      listen<string>("sync-error", (e) => setSyncMessage(e.payload)),
    ];
    const onKey = (e: KeyboardEvent) => {
      const t = TABS.find((x) => e.altKey && x.key === e.key);
      if (t) {
        e.preventDefault();
        setTab(t.id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten.forEach((p) => p.then((f) => f()));
    };
  }, [session, refresh, syncNow]);

  if (!session) return <Login onLogin={setSession} />;

  return (
    <div className="shell">
      <header>
        <strong>NPI System</strong>
        <nav aria-label="Sections">
          {TABS.map((t) => (
            <button
              key={t.id}
              className={tab === t.id ? "active" : ""}
              aria-current={tab === t.id ? "page" : undefined}
              onClick={() => setTab(t.id)}
              title={`Alt+${t.key}`}
            >
              {t.label}
            </button>
          ))}
        </nav>
        <div className="sync" role="status">
          <span>{status ? (status.pending > 0 ? `${status.pending} waiting to sync` : "All synced") : ""}</span>
          <button className="secondary" onClick={() => void syncNow()}>
            Sync now
          </button>
          <span className="who">
            {session.user_name} · {session.role} · {session.bill_prefix}
          </span>
          <button
            className="secondary"
            onClick={async () => {
              await api.logout();
              setSession(null);
            }}
          >
            Log out
          </button>
        </div>
      </header>
      {syncMessage && <p className="sync-message">{syncMessage}</p>}
      {rejected.length > 0 && (
        <details className="rejected">
          <summary>{rejected.length} change(s) were refused by the server — review</summary>
          <ul>
            {rejected.map((r) => (
              <li key={r.idempotency_key}>
                {r.kind}: {r.reason}
              </li>
            ))}
          </ul>
        </details>
      )}
      <main>
        {tab === "customers" && <Customers refreshKey={refreshKey} onChanged={refresh} />}
        {tab === "bill" && <BillForm onSaved={refresh} />}
        {tab === "installment" && <InstallmentForm onSaved={refresh} />}
        {tab === "operations" && <Operations onChanged={refresh} />}
        {tab === "reports" && <Reports refreshKey={refreshKey} />}
        {tab === "settings" && <SettingsPage />}
        {tab === "orders" && <Orders refreshKey={refreshKey} />}
        {tab === "products" && <Products refreshKey={refreshKey} onChanged={refresh} />}
        {tab === "purchases" && <Purchases onChanged={refresh} />}
        {tab === "staff" && <Staff />}
        {tab === "messages" && <Messages />}
        {tab === "stock" && <Stock refreshKey={refreshKey} onChanged={refresh} />}
        {tab === "recovery" && <Recovery refreshKey={refreshKey} />}
        {tab === "insights" && <Insights refreshKey={refreshKey} />}
        {tab === "marketing" && <Marketing refreshKey={refreshKey} />}
      </main>
    </div>
  );
}

export default App;
