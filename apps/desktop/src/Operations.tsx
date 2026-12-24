import { FormEvent, ReactNode, useEffect, useState } from "react";
import { api, Customer, Dashboard } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { Confirm, MoneyInput } from "./fields";
import { formatPaisa, parseRupees, rupeeText } from "./money";
import { countCash, DENOMINATIONS, varianceText } from "./cash";
import { friendly, useToast } from "./toast";

function today(): string {
  return new Date().toISOString().slice(0, 10);
}

function Panel({ title, children, onSubmit }: { title: string; children: ReactNode; onSubmit: (e: FormEvent) => void }) {
  return (
    <form className="card" onSubmit={onSubmit}>
      <h2>{title}</h2>
      {children}
    </form>
  );
}

/** Wrap a save action with validation and a status message. */
function useAction(onDone: () => void) {
  const [message, setMessage] = useState<string | null>(null);
  const toast = useToast();
  async function run(fn: () => Promise<unknown>, success: string): Promise<boolean> {
    try {
      await fn();
      setMessage(null);
      toast("ok", success);
      onDone();
      return true;
    } catch (err) {
      toast("error", `Not saved: ${friendly(err)}`);
      return false;
    }
  }
  return { message, setMessage, run };
}

function ExpenseForm({ onDone }: { onDone: () => void }) {
  const [category, setCategory] = useState("");
  const [amount, setAmount] = useState("");
  const [note, setNote] = useState("");
  const { message, setMessage, run } = useAction(onDone);
  return (
    <Panel
      title="Expense"
      onSubmit={(e) => {
        e.preventDefault();
        const paisa = parseRupees(amount);
        if (!category.trim() || paisa === null || paisa <= 0) return setMessage("Enter a category and an amount.");
        void run(() => api.recordExpense(category, paisa, note || null), `Expense of ${formatPaisa(paisa)} saved.`).then((ok) => {
          if (ok) {
            setAmount("");
            setNote("");
          }
        });
      }}
    >
      <label>
        Category
        <input list="expense-categories" value={category} onChange={(e) => setCategory(e.target.value)} />
        <datalist id="expense-categories">
          {["Electricity", "Rent", "Salary", "Tea", "Transport", "Repairs"].map((c) => (
            <option key={c} value={c} />
          ))}
        </datalist>
      </label>
      <label>
        Amount
        <MoneyInput value={amount} onChange={setAmount} />
      </label>
      <label>
        Note
        <input value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      {message && (
        <p role="alert" className="error">
          ⚠ {message}
        </p>
      )}
      <button type="submit">Save expense</button>
    </Panel>
  );
}

function ReturnForm({ onDone }: { onDone: () => void }) {
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [amount, setAmount] = useState("");
  const [refundCash, setRefundCash] = useState(false);
  const [reason, setReason] = useState("");
  const { message, setMessage, run } = useAction(onDone);
  return (
    <Panel
      title="Return"
      onSubmit={(e) => {
        e.preventDefault();
        const paisa = parseRupees(amount);
        if (paisa === null || paisa <= 0 || !reason.trim()) return setMessage("Enter an amount and a reason.");
        if (!refundCash && !customer) return setMessage("Choose the customer whose account is reduced.");
        void run(
          () => api.recordReturn(customer?.id ?? null, paisa, refundCash, reason),
          `Return of ${formatPaisa(paisa)} saved.`,
        );
      }}
    >
      <CustomerPicker label="Customer" value={customer} onChange={setCustomer} />
      <label>
        Amount
        <MoneyInput value={amount} onChange={setAmount} />
      </label>
      <label className="check">
        <input type="checkbox" checked={refundCash} onChange={(e) => setRefundCash(e.target.checked)} /> Refund cash
        (otherwise reduce the customer's account)
      </label>
      <label>
        Reason
        <input value={reason} onChange={(e) => setReason(e.target.value)} />
      </label>
      {message && (
        <p role="alert" className="error">
          ⚠ {message}
        </p>
      )}
      <button type="submit">Save return</button>
    </Panel>
  );
}

function HandoverForm({ onDone }: { onDone: () => void }) {
  const [agents, setAgents] = useState<Dashboard["agents"]>([]);
  const [agentId, setAgentId] = useState("");
  const [counted, setCounted] = useState("");
  const { message, setMessage, run } = useAction(onDone);
  useEffect(() => {
    api
      .dashboard()
      .then((d) => setAgents(d.agents))
      .catch(() => setMessage("Agent balances need a connection and a manager or owner login."));
  }, [setMessage]);
  const agent = agents.find((a) => a.agent_id === agentId);
  return (
    <Panel
      title="Agent cash handover"
      onSubmit={(e) => {
        e.preventDefault();
        const paisa = parseRupees(counted);
        if (!agent || paisa === null) return setMessage("Choose an agent and enter the cash received.");
        void run(() => api.recordHandover(agent.agent_id, paisa), `Received ${formatPaisa(paisa)} from ${agent.name}.`);
      }}
    >
      <label>
        Agent
        <select value={agentId} onChange={(e) => setAgentId(e.target.value)}>
          <option value="">Choose…</option>
          {agents.map((a) => (
            <option key={a.agent_id} value={a.agent_id}>
              {a.name} — holding {formatPaisa(a.holding)}
            </option>
          ))}
        </select>
      </label>
      <label>
        Cash counted
        <MoneyInput value={counted} onChange={setCounted} />
      </label>
      {agent && parseRupees(counted) !== null && (parseRupees(counted) as number) < agent.holding && (
        <p className="owes">Short by {formatPaisa(agent.holding - (parseRupees(counted) as number))} — only the owner can accept a shortage.</p>
      )}
      {message && (
        <p role="alert" className="error">
          ⚠ {message}
        </p>
      )}
      <button type="submit">Record handover</button>
    </Panel>
  );
}

function DayCloseForm({ onDone }: { onDone: () => void }) {
  const [date, setDate] = useState(today());
  const [counted, setCounted] = useState("");
  const [note, setNote] = useState("");
  const [expected, setExpected] = useState<number | null>(null);
  const { message, setMessage, run } = useAction(onDone);
  useEffect(() => {
    api.dayReport().then((r) => setExpected(r.cash_balance)).catch(() => setExpected(null));
  }, []);
  const [confirming, setConfirming] = useState(false);
  const [pieces, setPieces] = useState<Record<number, string>>({});
  const [counting, setCounting] = useState(false);
  const paisa = parseRupees(counted);
  const setPiece = (d: number, v: string) => {
    const next = { ...pieces, [d]: v.replace(/[^0-9]/g, "") };
    setPieces(next);
    setCounted(rupeeText(countCash(next)));
  };
  return (
    <Panel
      title="Day-end closing"
      onSubmit={(e) => {
        e.preventDefault();
        if (paisa === null) return setMessage("Count the drawer and enter the total.");
        setMessage(null);
        setConfirming(true);
      }}
    >
      {confirming && paisa !== null && (
        <Confirm
          title={`Close the day ${new Date(`${date}T12:00:00`).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" })}?`}
          confirmLabel="Yes, close the day"
          onCancel={() => setConfirming(false)}
          onConfirm={() => {
            setConfirming(false);
            void run(() => api.recordDayClose(date, paisa, note || null), `Day ${date} closed.`);
          }}
        >
          <p>
            Counted <strong>{formatPaisa(paisa)}</strong>
            {expected !== null && (
              <>
                {" "}
                against <strong>{formatPaisa(expected)}</strong> expected
                {paisa < expected && <> — <strong>{formatPaisa(expected - paisa)} short</strong></>}
                {paisa > expected && <> — <strong>{formatPaisa(paisa - expected)} extra</strong></>}
              </>
            )}
            . Closing records this count; it cannot be changed afterwards.
          </p>
        </Confirm>
      )}
      <label>
        Business date
        <input type="date" value={date} onChange={(e) => setDate(e.target.value)} />
      </label>
      <p>Expected in drawer: {expected === null ? "sync to see" : formatPaisa(expected)}</p>
      <label>
        Cash counted
        <MoneyInput value={counted} onChange={setCounted} />
      </label>
      <details className="cash-count" open={counting} onToggle={(e) => setCounting((e.target as HTMLDetailsElement).open)}>
        <summary>Count notes and coins for me</summary>
        <div className="cash-grid">
          {DENOMINATIONS.map((d) => {
            const n = Number(pieces[d] || 0);
            return (
              <label key={d} className={n > 0 ? "has" : ""}>
                <span className="note-face">Rs {d / 100}</span>
                <span aria-hidden="true">×</span>
                <input
                  inputMode="numeric"
                  aria-label={`Number of Rs ${d / 100} ${d >= 1000 ? "notes" : "coins"}`}
                  value={pieces[d] ?? ""}
                  placeholder="0"
                  onChange={(e) => setPiece(d, e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                      e.preventDefault();
                      setPiece(d, String(Math.max(0, n + (e.key === "ArrowUp" ? 1 : -1))));
                    }
                  }}
                />
                <output>{n > 0 ? formatPaisa(n * d) : ""}</output>
              </label>
            );
          })}
        </div>
        <p className="cash-total">
          Total <strong>{formatPaisa(countCash(pieces))}</strong>
          {expected !== null && <span className={countCash(pieces) === expected ? "ok" : "owes"}> · {varianceText(countCash(pieces), expected, formatPaisa)}</span>}
          <button type="button" className="secondary" onClick={() => { setPieces({}); setCounted(""); }}>
            Clear count
          </button>
        </p>
      </details>
      {expected !== null && paisa !== null && paisa === expected && <p className="ok">✓ Drawer matches the expected cash.</p>}
      {expected !== null && paisa !== null && paisa !== expected && (
        <p className="owes">
          ⚠ {paisa < expected ? `${formatPaisa(expected - paisa)} short` : `${formatPaisa(paisa - expected)} extra`}. Count again; if it is
          right, a manager or owner closes the day.
        </p>
      )}
      <label>
        Note
        <input value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      {message && (
        <p role="alert" className="error">
          ⚠ {message}
        </p>
      )}
      <button type="submit">Close day</button>
    </Panel>
  );
}

const TASKS = [
  { id: "expense", label: "Expense", hint: "Money paid out of the drawer: rent, tea, transport" },
  { id: "return", label: "Return", hint: "Goods brought back: refund cash or reduce udhaar" },
  { id: "handover", label: "Agent cash", hint: "Cash an agent hands over to the shop" },
  { id: "close", label: "Day end", hint: "Count the drawer and close the day" },
] as const;
type Task = (typeof TASKS)[number]["id"];

/** One job at a time: expense, return, agent cash or day end. */
export function Operations({ onChanged }: { onChanged: () => void }) {
  const [task, setTask] = useState<Task>("expense");
  const current = TASKS.find((t) => t.id === task) ?? TASKS[0];
  return (
    <section className="ops-one">
      <div className="segmented big" role="tablist" aria-label="Job">
        {TASKS.map((t) => (
          <button key={t.id} type="button" role="tab" aria-selected={task === t.id} className={task === t.id ? "on" : ""} onClick={() => setTask(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      <p className="hint">{current.hint}</p>
      <div role="tabpanel">
        {task === "expense" && <ExpenseForm onDone={onChanged} />}
        {task === "return" && <ReturnForm onDone={onChanged} />}
        {task === "handover" && <HandoverForm onDone={onChanged} />}
        {task === "close" && <DayCloseForm onDone={onChanged} />}
      </div>
    </section>
  );
}
