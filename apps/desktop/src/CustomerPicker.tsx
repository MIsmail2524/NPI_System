import { Name } from "./i18n";
import { useEffect, useState } from "react";
import { api, Customer } from "./api";
import { formatPaisa, formatPhone } from "./money";

/** Search-as-you-type customer selector. */
export function CustomerPicker({
  value,
  onChange,
  label,
  autoFocus,
}: {
  value: Customer | null;
  onChange: (c: Customer | null) => void;
  label: string;
  autoFocus?: boolean;
}) {
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<Customer[]>([]);
  const [highlight, setHighlight] = useState(0);

  useEffect(() => {
    if (value || query.trim() === "") {
      setRows([]);
      return;
    }
    api.searchCustomers(query).then((r) => {
      setRows(r.slice(0, 8));
      setHighlight(0);
    });
  }, [query, value]);

  if (value) {
    return (
      <div className="picked">
        <span>
          <small>{label}</small>
          <strong>{value.name}</strong>
          <small className={value.balance > 0 ? "owes" : ""}>
            {value.balance > 0 ? `Owes ${formatPaisa(value.balance)}` : value.balance < 0 ? `Advance ${formatPaisa(-value.balance)}` : "Nothing owed"}
          </small>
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
          autoFocus={autoFocus}
          placeholder="Search customer"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setHighlight((h) => Math.min(h + 1, Math.max(0, rows.length - 1)));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setHighlight((h) => Math.max(h - 1, 0));
            } else if (e.key === "Enter" && rows[highlight]) {
              e.preventDefault();
              onChange(rows[highlight]);
              setQuery("");
            } else if (e.key === "Escape") {
              setQuery("");
            }
          }}
          role="combobox"
          aria-expanded={rows.length > 0}
          aria-autocomplete="list"
        />
      </label>
      {rows.length > 0 && (
        <ul className="suggestions" role="listbox">
          {rows.map((c, i) => (
            <li key={c.id} role="option" aria-selected={i === highlight}>
              <button
                type="button"
                tabIndex={-1}
                className={i === highlight ? "hl" : ""}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  onChange(c);
                  setQuery("");
                }}
              >
                <span>
                  <Name en={c.name} ur={c.name_ur} /> <small>{[formatPhone(c.phone), c.area].filter(Boolean).join(" · ")}</small>
                </span>
                <span className={c.balance > 0 ? "owes" : ""}>{formatPaisa(c.balance)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
