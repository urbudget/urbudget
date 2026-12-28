import { createContext, useContext, useLayoutEffect, useRef, type ReactNode } from "react";
import { t } from "./i18n";

/** What a form's dialog (or LeaveGuard) offers it: `changed` says there's something to lose, and
 * `leave` goes ahead with a way out, asking first when there is. */
export type Leaving = { changed: { current: boolean }; leave: (go?: () => void) => void };
export const LeavingContext = createContext<Leaving | null>(null);

/**
 * A form's draft, put inside its dialog: once it isn't as it opened, Escape, a click outside, the
 * dialog's X and the form's Cancel ask before it's lost. `ready` is when the form has its opening
 * values, for one that reads them; `typed` a draft handed over with something typed already.
 */
export function Unsaved({ draft, ready = true, typed = false }: { draft: unknown; ready?: boolean; typed?: boolean }) {
  const leaving = useContext(LeavingContext);
  const now = JSON.stringify(draft);
  const opened = useRef<string | null>(null);
  if (ready && opened.current === null) opened.current = now;
  const changed = typed || (opened.current !== null && opened.current !== now);
  useLayoutEffect(() => {
    if (!leaving) return;
    leaving.changed.current = changed;
    return () => {
      leaving.changed.current = false;
    };
  }, [leaving, changed]);
  return null;
}

/** A form's own way out: closes its dialog (or runs `onLeave`), asking first when that loses something. */
export function CancelButton({ onLeave, disabled, className = "secondary", children }: { onLeave?: () => void; disabled?: boolean; className?: string; children?: ReactNode }) {
  const leaving = useContext(LeavingContext);
  return (
    <button type="button" className={className} disabled={disabled} onClick={() => (leaving ? leaving.leave(onLeave) : onLeave?.())}>
      {children ?? t("Cancel")}
    </button>
  );
}
