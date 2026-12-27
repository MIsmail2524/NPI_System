import { ReactNode, useMemo, useState } from "react";

export type SortDir = "asc" | "desc";
type Getter<T> = (row: T) => string | number | null | undefined;

/** Rows ordered by one column; empty values always last. */
export function sortRows<T>(rows: T[], get: Getter<T>, dir: SortDir): T[] {
  const sign = dir === "asc" ? 1 : -1;
  return [...rows].sort((a, b) => {
    const x = get(a);
    const y = get(b);
    if (x === null || x === undefined || x === "") return y === null || y === undefined || y === "" ? 0 : 1;
    if (y === null || y === undefined || y === "") return -1;
    if (typeof x === "number" && typeof y === "number") return (x - y) * sign;
    return String(x).localeCompare(String(y), undefined, { numeric: true, sensitivity: "base" }) * sign;
  });
}

/** Click a column heading to sort by it; click again to reverse. Numbers
 *  start biggest first, words A–Z. */
export function useSort<T>(rows: T[], getters: Record<string, Getter<T>>, initial?: { key: string; dir: SortDir }) {
  const [sort, setSort] = useState(initial ?? null);
  const sorted = useMemo(() => (sort ? sortRows(rows, getters[sort.key], sort.dir) : rows), [rows, sort, getters]);
  const th = (key: string, label: ReactNode, className?: string) => {
    const on = sort?.key === key;
    const next = () => {
      if (on) setSort({ key, dir: sort!.dir === "asc" ? "desc" : "asc" });
      else {
        const sample = rows.map(getters[key]).find((v) => v !== null && v !== undefined);
        setSort({ key, dir: typeof sample === "number" ? "desc" : "asc" });
      }
    };
    return (
      <th className={className} aria-sort={on ? (sort!.dir === "asc" ? "ascending" : "descending") : "none"}>
        <button type="button" className="sort-th" onClick={next}>
          {label}
          <span aria-hidden="true" className="sort-mark">
            {on ? (sort!.dir === "asc" ? "▲" : "▼") : "↕"}
          </span>
        </button>
      </th>
    );
  };
  return { sorted, th };
}

/** Open a customer or a day's report from anywhere (App listens). */
export function openCustomer(id: string) {
  window.dispatchEvent(new CustomEvent("retailos:open", { detail: { customer: id } }));
}
export function openScreen(screen: string) {
  window.dispatchEvent(new CustomEvent("retailos:open", { detail: { screen } }));
}
export function openDay(date: string) {
  window.dispatchEvent(new CustomEvent("retailos:open", { detail: { day: date } }));
}

export function CustomerLink({ id, children }: { id: string; children: ReactNode }) {
  return (
    <button type="button" className="link-button" onClick={() => openCustomer(id)} title="Open this customer">
      {children}
    </button>
  );
}

/** Rows as tab-separated text: pastes straight into Excel or Google Sheets. */
export function toTsv(header: string[], rows: (string | number | null | undefined)[][]): string {
  const cell = (v: string | number | null | undefined) => String(v ?? "").replace(/[\t\r\n]+/g, " ").trim();
  return [header, ...rows].map((r) => r.map(cell).join("\t")).join("\n");
}

/** "Copy for Excel": puts the table on the clipboard, says so for a moment. */
export function CopyTable({ header, rows }: { header: string[]; rows: () => (string | number | null | undefined)[][] }) {
  const [state, setState] = useState<"idle" | "done" | "failed">("idle");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(toTsv(header, rows()));
      setState("done");
    } catch {
      setState("failed");
    }
    setTimeout(() => setState("idle"), 1800);
  };
  return (
    <button type="button" className="secondary copy-table" onClick={() => void copy()} title="Copy this table, then paste into Excel">
      <span aria-live="polite">{state === "done" ? "✓ Copied" : state === "failed" ? "Copy failed" : "Copy for Excel"}</span>
    </button>
  );
}

/** Quick date ranges for registers: today, last 7 days, this month… */
export function rangeFor(preset: "today" | "7d" | "30d" | "month", now = new Date()): { from: string; to: string } {
  const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  const to = iso(now);
  const back = (n: number) => iso(new Date(now.getFullYear(), now.getMonth(), now.getDate() - n));
  switch (preset) {
    case "today":
      return { from: to, to };
    case "7d":
      return { from: back(6), to };
    case "30d":
      return { from: back(29), to };
    case "month":
      return { from: iso(new Date(now.getFullYear(), now.getMonth(), 1)), to };
  }
}

/** "just now", "5 min ago", "3 h ago", "2 days ago", or the date. */
export function timeAgo(iso: string | null | undefined, now = Date.now()): string {
  if (!iso) return "never";
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return "never";
  const min = Math.floor((now - t) / 60000);
  if (min < 1) return "just now";
  if (min < 60) return `${min} min ago`;
  const h = Math.floor(min / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.floor(h / 24);
  if (d < 30) return `${d} day${d === 1 ? "" : "s"} ago`;
  return iso.slice(0, 10);
}
