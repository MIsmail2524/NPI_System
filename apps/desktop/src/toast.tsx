import { createContext, ReactNode, useCallback, useContext, useEffect, useRef, useState } from "react";

// One place for short messages after an action: success, warning or error,
// optionally with an action such as Undo. Announced to screen readers.

export type ToastKind = "ok" | "warn" | "error";
type Toast = { id: number; kind: ToastKind; text: string; action?: { label: string; run: () => void } };

type Show = (kind: ToastKind, text: string, action?: Toast["action"]) => void;
const ToastContext = createContext<Show>(() => undefined);

export function useToast(): Show {
  return useContext(ToastContext);
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const next = useRef(1);

  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const show = useCallback<Show>((kind, text, action) => {
    const id = next.current++;
    // The same message again replaces the old one instead of stacking.
    setToasts((t) => [...t.filter((x) => x.text !== text).slice(-2), { id, kind, text, action }]);
  }, []);

  return (
    <ToastContext.Provider value={show}>
      {children}
      <div className="toasts" aria-live="polite" aria-atomic="false">
        {toasts.map((t) => (
          <ToastView key={t.id} toast={t} onClose={() => dismiss(t.id)} />
        ))}
      </div>
    </ToastContext.Provider>
  );
}

function ToastView({ toast, onClose }: { toast: Toast; onClose: () => void }) {
  // Errors stay until closed; others fade after a while (longer with an action).
  useEffect(() => {
    if (toast.kind === "error") return;
    const t = setTimeout(onClose, toast.action ? 8000 : 5000);
    return () => clearTimeout(t);
  }, [toast, onClose]);
  return (
    <div className={`toast ${toast.kind}`} role={toast.kind === "error" ? "alert" : "status"}>
      <span className="toast-icon" aria-hidden="true">
        {toast.kind === "ok" ? (
          // A tick that draws itself: the save is done.
          <svg className="toast-tick" viewBox="0 0 24 24">
            <path d="M6.5 12.5l3.6 3.6L17.5 8.7" />
          </svg>
        ) : toast.kind === "warn" ? (
          "!"
        ) : (
          "✕"
        )}
      </span>
      <span className="toast-text">{toast.text}</span>
      {toast.action && (
        <button
          type="button"
          className="toast-action"
          onClick={() => {
            toast.action?.run();
            onClose();
          }}
        >
          {toast.action.label}
        </button>
      )}
      <button type="button" className="toast-close" aria-label="Close message" onClick={onClose}>
        ×
      </button>
    </div>
  );
}

/** Turn technical errors into plain words with what to do next. */
export function friendly(err: unknown): string {
  // Server words come as "invalid request: …" or "conflict: …"; show just the words.
  let text = String(err)
    .replace(/^Error:\s*/, "")
    .replace(/^(invalid request|conflict):\s*/i, "");
  text = text.charAt(0).toUpperCase() + text.slice(1);
  if (/network|connect|offline|error sending|timed? ?out|dns/i.test(text))
    return "Cannot reach the server (is the internet off?).";
  if (/401|unauthori[sz]ed|session|log ?in again/i.test(text)) return "You have been signed out. Sign in again; nothing you saved is lost.";
  if (/manager|owner/i.test(text)) return text;
  if (/403|forbidden|not allowed/i.test(text)) return "You are not allowed to do this. Ask a manager or the owner.";
  if (/^not found$|server error 404/i.test(text)) return "Not found. It may have been removed; refresh and try again.";
  if (/internal error|server error 5\d\d/i.test(text)) return "Something went wrong on the server. Try again in a minute; if it keeps happening, tell the owner.";
  if (/too many tries/i.test(text)) return "Too many tries. Wait a minute and try again.";
  return text;
}
