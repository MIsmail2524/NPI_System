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
