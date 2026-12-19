import { useEffect, useState } from "react";
import { api, Customer } from "./api";
import { formatPaisa } from "./money";

/** Search-as-you-type customer selector. */
export function CustomerPicker({
  value,
  onChange,
  label,
}: {
  value: Customer | null;
  onChange: (c: Customer | null) => void;
  label: string;
}) {
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<Customer[]>([]);

  useEffect(() => {
    if (value || query.trim() === "") {
      setRows([]);
      return;
    }
    api.searchCustomers(query).then((r) => setRows(r.slice(0, 8)));
  }, [query, value]);

  if (value) {
    return (
      <div className="picked">
        <span>
          {label}: <strong>{value.name}</strong> ({formatPaisa(value.balance)})
        </span>
        <button type="button" className="secondary" onClick={() => onChange(null)}>
          Change
        </button>
      </div>
    );
  }
  return (
    <div className="picker">
      <label>
        {label}
        <input
          type="search"
          placeholder="Search customer"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </label>
      {rows.length > 0 && (
        <ul className="suggestions" role="listbox">
          {rows.map((c) => (
            <li key={c.id}>
              <button type="button" role="option" aria-selected={false} onClick={() => onChange(c)}>
                {c.name} <small>{c.phone}</small>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
