// Choosing a span of a category's months, this one or later, on the Budget calendar and a category's Plan page:
// a click opens one month; dragging across a row, Shift-clicking from the month last opened, or
// Shift with the arrows marks several, and Enter or a click on one of them opens them together.
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { Span } from "./model";

type At = { categoryId: string; i: number };

export const sameSpan = (a: Span | null | undefined, b: Span) => !!a && a.categoryId === b.categoryId && a.from === b.from && a.through === b.through;

export function useSpans({ months, current, onOpen }: { months: string[]; current: string; onOpen: (span: Span, anchor: HTMLElement) => void }) {
  const [mark, setMark] = useState<Span | null>(null);
  const drag = useRef<{ categoryId: string; start: number; end: number; el: HTMLElement } | null>(null);
  const dragged = useRef(false);
  const pin = useRef<At | null>(null);
  const ahead = (i: number) => i >= 0 && i < months.length && months[i] >= current;
  const span = (categoryId: string, a: number, b: number): Span => ({ categoryId, from: months[Math.min(a, b)], through: months[Math.max(a, b)] });
  const open = (categoryId: string, a: number, b: number, anchor: HTMLElement) => {
    const next = span(categoryId, a, b);
    setMark(next.from === next.through ? null : next);
    onOpen(next, anchor);
  };
  const latest = useRef({ months, current, open, span });
  latest.current = { months, current, open, span };
  // A drag runs along the row it started in, from this month on, wherever the pointer goes.
  useEffect(() => {
    const move = (e: PointerEvent) => {
      const d = drag.current;
      if (!d) return;
      const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-cell]");
      if (!el || el.dataset.cat !== d.categoryId) return;
      const i = Number(el.dataset.i);
      const { months, current, span } = latest.current;
      if (i === d.end || !(months[i] >= current)) return;
      d.end = i;
      d.el = el;
      setMark(span(d.categoryId, d.start, d.end));
    };
    const up = () => {
      const d = drag.current;
      drag.current = null;
      if (!d || d.start === d.end) return;
      // The click that ends a drag lands on the row, not a square; one that does land is passed over.
      dragged.current = true;
      setTimeout(() => (dragged.current = false));
      pin.current = { categoryId: d.categoryId, i: d.start };
      latest.current.open(d.categoryId, d.start, d.end, d.el);
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
    addEventListener("pointercancel", up);
    return () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", up);
    };
  }, []);
  const inSpan = (s: Span | null, categoryId: string, month: string) => !!s && s.categoryId === categoryId && month >= s.from && month <= s.through;
  return {
    mark,
    clear: () => {
      setMark(null);
      drag.current = null;
    },
    inSpan,
    /** What a square needs: `can` whether it has anything to open. */
    cell: (categoryId: string, i: number, can: boolean) => ({
      "data-cell": true,
      "data-cat": categoryId,
      "data-i": i,
      onPointerDown: (e: ReactPointerEvent<HTMLElement>) => {
        if (e.button !== 0 || e.shiftKey || !can || !ahead(i)) return;
        drag.current = { categoryId, start: i, end: i, el: e.currentTarget };
      },
      onClick: (e: { currentTarget: HTMLElement; shiftKey: boolean }) => {
        if (dragged.current || !can) return;
        const anchor = e.currentTarget;
        const from = e.shiftKey && ahead(i) && pin.current?.categoryId === categoryId && ahead(pin.current.i) ? pin.current.i : null;
        if (from !== null && from !== i) return open(categoryId, from, i, anchor);
        if (mark && mark.from !== mark.through && inSpan(mark, categoryId, months[i])) return open(categoryId, months.indexOf(mark.from), months.indexOf(mark.through), anchor);
        pin.current = { categoryId, i };
        open(categoryId, i, i, anchor);
      },
    }),
    /**
     * Shift with an arrow from month `i` to month `to` in the same row: marks from where it began.
     * Without Shift (`extend` false) what's marked is let go.
     */
    key: (categoryId: string, i: number, to: number, extend: boolean) => {
      if (!extend) {
        pin.current = null;
        setMark(null);
        return;
      }
      if (!ahead(i) || !ahead(to)) return;
      if (!pin.current || pin.current.categoryId !== categoryId) pin.current = { categoryId, i };
      setMark(span(categoryId, pin.current.i, to));
    },
  };
}
