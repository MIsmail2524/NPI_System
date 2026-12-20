import { FormEvent, ReactNode, useEffect, useState } from "react";
import { api, Customer, Dashboard } from "./api";
import { CustomerPicker } from "./CustomerPicker";
import { formatPaisa, parseRupees } from "./money";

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
  async function run(fn: () => Promise<unknown>, success: string) {
    try {
      await fn();
      setMessage(success);
      onDone();
    } catch (err) {
      setMessage(String(err));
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
        void run(() => api.recordExpense(category, paisa, note || null), `Expense of ${formatPaisa(paisa)} saved.`).then(() => {
          setAmount("");
          setNote("");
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
        Amount (Rs)
        <input inputMode="decimal" value={amount} onChange={(e) => setAmount(e.target.value)} />
      </label>
      <label>
        Note
        <input value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      {message && <p role="status">{message}</p>}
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
          "Return saved. Managers and owners only — a cashier's return is refused by the server.",
        );
      }}
    >
      <CustomerPicker label="Customer" value={customer} onChange={setCustomer} />
      <label>
        Amount (Rs)
        <input inputMode="decimal" value={amount} onChange={(e) => setAmount(e.target.value)} />
      </label>
      <label className="check">
        <input type="checkbox" checked={refundCash} onChange={(e) => setRefundCash(e.target.checked)} /> Refund cash
        (otherwise reduce the customer's account)
      </label>
      <label>
        Reason
        <input value={reason} onChange={(e) => setReason(e.target.value)} />
      </label>
      {message && <p role="status">{message}</p>}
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
        Cash counted (Rs)
        <input inputMode="decimal" value={counted} onChange={(e) => setCounted(e.target.value)} />
      </label>
      {agent && parseRupees(counted) !== null && (parseRupees(counted) as number) < agent.holding && (
        <p className="owes">Short by {formatPaisa(agent.holding - (parseRupees(counted) as number))} — only the owner can accept a shortage.</p>
      )}
      {message && <p role="status">{message}</p>}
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
  const paisa = parseRupees(counted);
  return (
    <Panel
      title="Day-end closing"
      onSubmit={(e) => {
        e.preventDefault();
        if (paisa === null) return setMessage("Count the drawer and enter the total.");
        void run(() => api.recordDayClose(date, paisa, note || null), "Day closed.");
      }}
    >
      <label>
        Business date
        <input type="date" value={date} onChange={(e) => setDate(e.target.value)} />
      </label>
      <p>Expected in drawer: {expected === null ? "sync to see" : formatPaisa(expected)}</p>
      <label>
        Cash counted (Rs)
        <input inputMode="decimal" value={counted} onChange={(e) => setCounted(e.target.value)} />
      </label>
      {expected !== null && paisa !== null && paisa !== expected && (
        <p className="owes">Difference {formatPaisa(paisa - expected)} — needs a manager or owner.</p>
      )}
      <label>
        Note
        <input value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      {message && <p role="status">{message}</p>}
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
