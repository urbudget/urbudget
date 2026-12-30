import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";

/** Whether this window draws motion: not where it asks for less, nor where it can't (tests). */
export const moving = () => typeof matchMedia === "function" && !matchMedia("(prefers-reduced-motion: reduce)").matches;

const Subject = createContext("");
/**
 * What a part of a page is of (its month): the reveals in it (Reveal) show another one's as they
 * are, in the same step as its figures. Only what changes within it opens and folds.
 */
export const RevealsOf = Subject.Provider;

/**
 * Opens and folds what's in it, rather than it appearing or vanishing at once and what's below
 * jumping: a notice that comes or goes with a change, a row that one brings or takes away.
 * While it folds it keeps what it last showed, out of reach of the keyboard and of screen readers.
 * What's open when it first shows is simply there: only later changes move. In a container that
 * spaces its children with a gap, give the reveal `--reveal-gap` (ui.css), so the gap folds with it.
 */
export function Reveal({ open, children, className = "" }: { open: boolean; children: ReactNode; className?: string }) {
  const last = useRef(children);
  if (open) last.current = children;
  const [present, setPresent] = useState(open);
  const [expanded, setExpanded] = useState(open);
  // Another month's notices, say, are its own: there or not from its first frame.
  const subject = useContext(Subject);
  const [of, setOf] = useState(subject);
  if (of !== subject) {
    setOf(subject);
    setPresent(open);
    setExpanded(open);
  }
  useEffect(() => {
    if (!moving()) {
      setPresent(open);
      setExpanded(open);
      return;
    }
    if (!open) {
      setExpanded(false);
      return;
    }
    setPresent(true);
    // A frame folded first, so it has somewhere to open from.
    const frame = requestAnimationFrame(() => setExpanded(true));
    return () => cancelAnimationFrame(frame);
  }, [open]);
  if (!open && !present) return null;
  if (!moving()) return open ? <>{children}</> : null;
  return (
    <div
      className={`reveal${expanded ? " open" : ""}${className ? ` ${className}` : ""}`}
      inert={!open || undefined}
      aria-hidden={!open || undefined}
      onTransitionEnd={(e) => {
        if (!open && e.target === e.currentTarget && e.propertyName === "grid-template-rows") setPresent(false);
      }}
    >
      <div>{open ? children : last.current}</div>
    </div>
  );
}

/**
 * Whether something on its way out is still on screen: true while `open`, and for `ms` after, for
 * a way out to be drawn (none where the window asks for less motion, or can't animate).
 */
export function useExit(open: boolean, ms = 180): boolean {
  const [held, setHeld] = useState(open);
  useEffect(() => {
    if (open || !moving()) {
      setHeld(open);
      return;
    }
    const timer = setTimeout(() => setHeld(false), ms);
    return () => clearTimeout(timer);
  }, [open, ms]);
  return open || held;
}
