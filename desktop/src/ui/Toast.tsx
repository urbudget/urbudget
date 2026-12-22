import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { X } from "lucide-react";
import { t } from "../i18n";
import { moving } from "./Reveal";

export type ToastInput = {
  message: string;
  tone?: "info" | "success" | "error";
  /** E.g. Undo, or Show in folder. */
  action?: { label: string; onClick: () => void };
  /** A next step offered before the action, such as asking the assistant. The toast stays longer. */
  offer?: { label: string; onClick: () => void };
  /** Milliseconds; errors and offers stay longer by default. */
  duration?: number;
  /** Takes the toast away early once aborted, e.g. when what it says is no longer so. */
  signal?: AbortSignal;
};
type Item = ToastInput & { id: number; leaving?: boolean };
const Context = createContext<(toast: ToastInput) => void>(() => {});
/** Shows a short message at the bottom of the window that goes away on its own. */
export const useToast = () => useContext(Context);

function ToastItem({ item, dismiss }: { item: Item; dismiss: (id: number) => void }) {
  const [paused, setPaused] = useState(false);
  // The pointer over a toast pauses it.
  const remaining = useRef(item.duration ?? (item.tone === "error" || item.offer ? 9000 : 5000));
  useEffect(() => {
    if (paused) return;
    const started = Date.now();
    const timer = setTimeout(() => dismiss(item.id), remaining.current);
    return () => {
      clearTimeout(timer);
      remaining.current -= Date.now() - started;
    };
  }, [paused, item.id, dismiss]);
  useEffect(() => {
    const signal = item.signal;
    if (!signal) return;
    const leave = () => dismiss(item.id);
    if (signal.aborted) return leave();
    signal.addEventListener("abort", leave);
    return () => signal.removeEventListener("abort", leave);
  }, [item.signal, item.id, dismiss]);
  return (
    <div
      className={`toast ${item.tone ?? "info"}${item.leaving ? " leaving" : ""}`}
      role={item.tone === "error" ? "alert" : "status"}
      inert={item.leaving || undefined}
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
    >
      <span>{item.message}</span>
      {item.offer && (
        <button
          className="toast-action"
          onClick={() => {
            item.offer!.onClick();
            dismiss(item.id);
          }}
        >
          {item.offer.label}
        </button>
      )}
      {item.action && (
        <button
          className="toast-action"
          onClick={() => {
            item.action!.onClick();
            dismiss(item.id);
          }}
        >
          {item.action.label}
        </button>
      )}
      <button className="icon-button" aria-label={t("Dismiss")} onClick={() => dismiss(item.id)}>
        <X size={14} />
      </button>
    </div>
  );
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<Item[]>([]);
  const next = useRef(0);
  // A toast that's done fades away rather than vanishing (where the window draws motion).
  const dismiss = useCallback((id: number) => {
    if (!moving()) return setItems((list) => list.filter((t) => t.id !== id));
    setItems((list) => list.map((t) => (t.id === id ? { ...t, leaving: true } : t)));
    setTimeout(() => setItems((list) => list.filter((t) => t.id !== id)), 160);
  }, []);
  const push = useCallback((toast: ToastInput) => {
    // Nothing to say (errorText of a declined review): no toast.
    if (!toast.message && !toast.action) return;
    const id = ++next.current;
    // Newest last; keep at most three on screen (any on their way out make room at once).
    setItems((list) => [...list.filter((t) => !t.leaving).slice(-2), { ...toast, id }]);
  }, []);
  return (
    <Context.Provider value={push}>
      {children}
      <div className="toasts">
        {items.map((item) => (
          <ToastItem key={item.id} item={item} dismiss={dismiss} />
        ))}
      </div>
    </Context.Provider>
  );
}
