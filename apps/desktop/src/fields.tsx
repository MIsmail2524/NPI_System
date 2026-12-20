import { ChangeEvent, ReactNode, useEffect, useId, useRef } from "react";
import { formatPaisa } from "./money";

// Shared inputs that prevent wrong entries instead of complaining later:
// money boxes accept only digits and one point, quantities only whole
// numbers, and every field can show its own error next to it.

/** Keep digits and at most one decimal point with 2 places (commas dropped). */
export function cleanMoney(text: string): string {
  const t = text.replace(/,/g, "").replace(/[^\d.]/g, "");
  const [whole, ...rest] = t.split(".");
  if (rest.length === 0) return whole.slice(0, 10);
  return `${whole.slice(0, 10)}.${rest.join("").slice(0, 2)}`;
}

/** Keep digits only (whole quantities). */
export function cleanWhole(text: string): string {
  return text.replace(/\D/g, "").slice(0, 9);
}

/** Label + input area + hint + error, wired for screen readers. */
export function Field({
  label,
  hint,
  error,
  children,
  className,
}: {
  label: ReactNode;
  hint?: ReactNode;
  error?: string | null;
  children: (props: { id: string; "aria-invalid": boolean; "aria-describedby"?: string }) => ReactNode;
  className?: string;
}) {
  const id = useId();
  const describedBy = [hint ? `${id}-hint` : null, error ? `${id}-err` : null].filter(Boolean).join(" ") || undefined;
  return (
    <div className={`field${error ? " has-error" : ""}${className ? ` ${className}` : ""}`}>
      <label htmlFor={id}>{label}</label>
      {children({ id, "aria-invalid": !!error, "aria-describedby": describedBy })}
      {hint && !error && (
        <small id={`${id}-hint`} className="field-hint">
          {hint}
        </small>
      )}
      {error && (
        <small id={`${id}-err`} className="field-error" role="alert">
          {error}
        </small>
      )}
    </div>
  );
}

type InputProps = { id?: string; "aria-invalid"?: boolean; "aria-describedby"?: string };

/** Rupee amount box: digits and one point only, "Rs" shown in the box. */
export function MoneyInput({
  value,
  onChange,
  placeholder,
  big,
  autoFocus,
  inputRef,
  disabled,
  ...rest
}: InputProps & {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  big?: boolean;
  autoFocus?: boolean;
  inputRef?: React.Ref<HTMLInputElement>;
  disabled?: boolean;
}) {
  return (
    <div className={`affix${big ? " big" : ""}`}>
      <span className="affix-label" aria-hidden="true">
        Rs
      </span>
      <input
        {...rest}
        ref={inputRef}
        className="num"
        inputMode="decimal"
        autoComplete="off"
        autoFocus={autoFocus}
        disabled={disabled}
        placeholder={placeholder}
        value={value}
        onChange={(e: ChangeEvent<HTMLInputElement>) => onChange(cleanMoney(e.target.value))}
      />
    </div>
  );
}

/**
 * A discount box with its unit as a visible switch: "Rs" (amount off) or
 * "%" (percent off). The unit is part of the box so it is never missed.
 */
export function DiscountInput({
  value,
  unit,
  onChange,
  onUnit,
  label,
  ...rest
}: InputProps & {
  value: string;
  unit: "rs" | "percent";
  onChange: (v: string) => void;
  onUnit: (u: "rs" | "percent") => void;
  label: string;
}) {
  return (
    <div className="affix discount">
      <input
        {...rest}
        aria-label={rest.id ? undefined : label}
        className="num"
        inputMode="decimal"
        autoComplete="off"
        placeholder="0"
        value={value}
        onChange={(e) => {
          const v = cleanMoney(e.target.value);
          // A percent never needs more than three digits before the point.
          onChange(unit === "percent" ? v.replace(/^(\d{3})\d+/, "$1") : v);
        }}
      />
      <div className="unit-switch" role="radiogroup" aria-label={`${label}: in rupees or percent`}>
        {(["rs", "percent"] as const).map((u) => (
          <button
            key={u}
            type="button"
            role="radio"
            aria-checked={unit === u}
            className={unit === u ? "on" : ""}
            title={u === "rs" ? "Discount in rupees" : "Discount in percent"}
            onClick={() => onUnit(u)}
          >
            {u === "rs" ? "Rs" : "%"}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Whole-number quantity with large − and + buttons. */
export function QtyStepper({
  value,
  onChange,
  label,
  min = 1,
}: {
  value: string;
  onChange: (v: string) => void;
  label: string;
  min?: number;
}) {
  const n = Number(value) || 0;
  return (
    <div className="stepper" role="group" aria-label={label}>
      <button type="button" aria-label={`One less ${label}`} disabled={n <= min} onClick={() => onChange(String(Math.max(min, n - 1)))}>
        −
      </button>
      <input
        aria-label={label}
        className="num"
        inputMode="numeric"
        autoComplete="off"
        value={value}
        onFocus={(e) => e.target.select()}
        onChange={(e) => onChange(cleanWhole(e.target.value))}
        onBlur={() => {
          if (!value || Number(value) < min) onChange(String(min));
        }}
      />
      <button type="button" aria-label={`One more ${label}`} onClick={() => onChange(String(n + 1))}>
        +
      </button>
    </div>
  );
}

/** Ask before something that cannot be taken back. Enter confirms, Esc cancels. */
export function Confirm({
  title,
  children,
  confirmLabel,
  danger,
  onConfirm,
  onCancel,
}: {
  title: string;
  children?: ReactNode;
  confirmLabel: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const cancelRef = useRef<HTMLButtonElement>(null);
  const box = useDialogFocus<HTMLDivElement>();
  useEffect(() => {
    cancelRef.current?.focus();
  }, []);
  return (
    <div ref={box} className="overlay" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title" onKeyDown={(e) => e.key === "Escape" && onCancel()}>
      <div className="card dialog">
        <h2 id="confirm-title">{title}</h2>
        {children}
        <div className="actions">
          <button type="button" className={danger ? "danger" : ""} onClick={onConfirm}>
            {confirmLabel}
          </button>
          <button type="button" className="secondary" ref={cancelRef} onClick={onCancel}>
            Cancel <kbd>Esc</kbd>
          </button>
        </div>
      </div>
    </div>
  );
}

/** A small form in a dialog: Enter submits, Esc cancels. */
export function FormDialog({
  title,
  submitLabel,
  onSubmit,
  onCancel,
  busy,
  error,
  children,
}: {
  title: string;
  submitLabel: string;
  onSubmit: () => void;
  onCancel: () => void;
  busy?: boolean;
  error?: string | null;
  children: ReactNode;
}) {
  const box = useDialogFocus<HTMLDivElement>();
  return (
    <div ref={box} className="overlay" role="dialog" aria-modal="true" aria-labelledby="form-dialog-title" onKeyDown={(e) => e.key === "Escape" && onCancel()}>
      <form
        className="card dialog"
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit();
        }}
      >
        <h2 id="form-dialog-title">{title}</h2>
        {children}
        {error && (
          <p role="alert" className="error">
            ⚠ {error}
          </p>
        )}
        <div className="actions">
          <button type="submit" disabled={busy}>
            {busy ? "Saving…" : submitLabel}
          </button>
          <button type="button" className="secondary" onClick={onCancel}>
            Cancel <kbd>Esc</kbd>
          </button>
        </div>
      </form>
    </div>
  );
}

/** Cash or bank as two clear buttons. */
export function MethodChoice({ value, onChange }: { value: "cash" | "bank"; onChange: (m: "cash" | "bank") => void }) {
  return (
    <div className="segmented" role="radiogroup" aria-label="Paid by">
      {(["cash", "bank"] as const).map((m) => (
        <button key={m} type="button" role="radio" aria-checked={value === m} className={value === m ? "on" : ""} onClick={() => onChange(m)}>
          {m === "cash" ? "Cash" : "Bank / cheque / JazzCash"}
        </button>
      ))}
    </div>
  );
}

/** Initials in a coloured circle, the same colour for the same name. */
export function Avatar({ name }: { name: string }) {
  const initials = name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase())
    .join("");
  let hash = 0;
  for (const ch of name) hash = (hash * 31 + ch.charCodeAt(0)) % 360;
  return (
    <span className="avatar" aria-hidden="true" style={{ background: `hsl(${hash} 60% 32%)` }}>
      {initials || "?"}
    </span>
  );
}

/** What a customer owes, as a coloured badge with words (not colour alone). */
export function BalanceBadge({ balance }: { balance: number }) {
  if (balance > 0) return <span className="badge owes-badge">Owes {formatPaisa(balance)}</span>;
  if (balance < 0) return <span className="badge advance-badge">Advance {formatPaisa(-balance)}</span>;
  return <span className="badge clear-badge">Clear</span>;
}

/** Friendly empty list: what is missing and the next step. */
export function EmptyState({ title, text, action }: { title: string; text?: string; action?: { label: string; run: () => void } }) {
  return (
    <div className="empty-state">
      <div className="empty-icon" aria-hidden="true">
        ∅
      </div>
      <strong>{title}</strong>
      {text && <p>{text}</p>}
      {action && (
        <button type="button" onClick={action.run}>
          {action.label}
        </button>
      )}
    </div>
  );
}

/** Grey placeholder lines while something loads. */
export function Skeleton({ lines = 3 }: { lines?: number }) {
  return (
    <div className="skeleton" aria-busy="true" aria-label="Loading">
      {Array.from({ length: lines }, (_, i) => (
        <span key={i} style={{ width: `${90 - i * 15}%` }} />
      ))}
    </div>
  );
}

/**
 * Keyboard behaviour of a dialog: focus moves into it, Tab stays inside it,
 * and when it closes focus returns to the control that opened it.
 */
export function useDialogFocus<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    const box = ref.current;
    const focusables = () =>
      box
        ? [...box.querySelectorAll<HTMLElement>("button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])")].filter(
            (e) => !e.hasAttribute("disabled") && e.offsetParent !== null,
          )
        : [];
    if (box && !box.contains(document.activeElement)) focusables()[0]?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Tab" || !box) return;
      const list = focusables();
      if (list.length === 0) return;
      const first = list[0];
      const last = list[list.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      opener?.focus?.();
    };
  }, []);
  return ref;
}
