// The guide's tours (docs/plans/learn-the-method.md and learn-the-method-2.md): a page's, which
// GuideHost starts, and a form's, from the ? in the form's title (FormHelpButton). Here rather
// than in Guide.tsx so the forms can have their tour without importing the dialogs that use them.
import { useEffect, useLayoutEffect, useRef, useState, type SyntheticEvent } from "react";
import { createPortal } from "react-dom";
import { CircleHelp } from "lucide-react";
import { api } from "./bridge";
import { formStops, formTourStartsItself, inPageOrder, markFormToured, presentStops, usePracticeOpen, type FormTour, type Learn, type TourStop } from "./guideState";
import { usePref } from "./prefs";
import { t } from "./i18n";
import "./guide.css";

/** Where the tour's bubble sits: under the target when there's room, otherwise over it. */
function place(rect: DOMRect, bubble: { width: number; height: number }) {
  const gap = 12;
  const margin = 12;
  const below = rect.bottom + gap + bubble.height + margin <= window.innerHeight;
  const top = below ? rect.bottom + gap : Math.max(margin, rect.top - gap - bubble.height);
  const left = Math.min(Math.max(margin, rect.left + rect.width / 2 - bubble.width / 2), window.innerWidth - bubble.width - margin);
  return { top, left, below };
}

/** The element scrolling `el`, if any. */
function scroller(el: HTMLElement): HTMLElement | null {
  for (let node = el.parentElement; node; node = node.parentElement) {
    if (/(auto|scroll)/.test(getComputedStyle(node).overflowY) && node.scrollHeight > node.clientHeight) return node;
  }
  return null;
}
/** What's pinned over a point of the page (a sticky header), not counting the tour or `el` itself. */
function pinnedOver(el: HTMLElement, x: number, y: number): DOMRect | null {
  const top = document.elementsFromPoint?.(x, y).find((n) => !n.closest(".guide-tour"));
  if (!top || el.contains(top) || top.contains(el)) return null;
  for (let node: Element | null = top; node && node !== document.body; node = node.parentElement) {
    if (/(sticky|fixed)/.test(getComputedStyle(node).position)) return node.getBoundingClientRect();
  }
  return null;
}
/**
 * Brings a stop into sight: into its scroller, then out from under anything pinned over it.
 * Budget's summary and its table's header stay put while the rows scroll beneath them, so a row
 * the browser counts as in view can be hidden.
 */
function reveal(el: HTMLElement) {
  el.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  const box = scroller(el);
  if (!box) return;
  for (let tries = 0; tries < 3; tries++) {
    const r = el.getBoundingClientRect();
    const x = r.left + Math.min(r.width / 2, 24);
    const above = pinnedOver(el, x, r.top + 2);
    const below = above ? null : pinnedOver(el, x, r.bottom - 2);
    if (above) box.scrollTop -= above.bottom - r.top + 12;
    else if (below) box.scrollTop += r.bottom - below.top + 12;
    else return;
  }
}

/** Keeps the tour's clicks and keys to itself, not the form or page it's drawn over. */
const own = (e: SyntheticEvent) => e.stopPropagation();

/**
 * A tour: each stop's control lit, the rest dimmed, and a bubble saying what it is. `within` is a
 * form's: only its fields are looked for, and they're shown in the order they're on the form.
 * Drawn over everything, dialogs too; Escape and a click outside close the tour alone, and focus
 * goes back to where it was.
 */
export function Tour({ stops: wanted, title, close, within }: { stops: TourStop[]; title: string; close: () => void; within?: HTMLElement }) {
  const [stops, setStops] = useState<{ stop: TourStop; element: HTMLElement }[] | null>(null);
  const [index, setIndex] = useState(0);
  const [rect, setRect] = useState<DOMRect | null>(null);
  const bubble = useRef<HTMLDivElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  const [size, setSize] = useState({ width: 320, height: 140 });
  const closeRef = useRef(close);
  closeRef.current = close;
  // The page may still be drawing when the tour starts (from Settings or Learn): look for a moment.
  // A form is drawn by then, and some of its stops are for other states of it (a tracking
  // account's net worth, say): one found is enough.
  // Some stops aren't on every view of a page (Reports' months, not on its overview): once what's
  // found stops changing for a moment, the tour starts with those, rather than waiting it out.
  useEffect(() => {
    let tries = 0;
    let timer = 0;
    let last = -1;
    let steady = 0;
    const enough = within ? 1 : Math.min(wanted.length, 3);
    const look = () => {
      const found = presentStops(within ?? document, wanted);
      steady = found.length === last ? steady + 1 : 0;
      last = found.length;
      if (found.length >= enough || (found.length > 0 && steady >= 3) || tries++ > 20) {
        if (!found.length) closeRef.current();
        else setStops(within ? inPageOrder(found) : found);
      } else timer = window.setTimeout(look, 100);
    };
    look();
    return () => window.clearTimeout(timer);
  }, []);
  // Focus goes back where it was (in a form, its field or its ?) when the tour ends.
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    return () => {
      if (before && before !== document.body && before.isConnected) before.focus();
      else within?.querySelector<HTMLElement>("input, select, textarea")?.focus();
    };
  }, []);
  const current = stops?.[index];
  useLayoutEffect(() => {
    if (current) reveal(current.element);
  }, [current]);
  // Next has focus at each stop, from the first, once the bubble is drawn.
  const drawn = !!rect;
  useLayoutEffect(() => {
    if (current && drawn) next.current?.focus();
  }, [current, drawn]);
  // The page can still be settling (a card appearing, the window resized, a column scrolled): the
  // light follows its target each frame, redrawn only when it moved.
  useEffect(() => {
    if (!current) return;
    let frame = 0;
    let last = "";
    let gone = 0;
    const follow = () => {
      if (current.element.isConnected) {
        gone = 0;
        const r = current.element.getBoundingClientRect();
        const key = `${r.top},${r.left},${r.width},${r.height}`;
        if (key !== last) {
          last = key;
          setRect(r);
        }
      } else if (++gone > 10) {
        // The page it was showing went away (another page opened): the tour ends with it,
        // rather than lighting up the empty place where the control was.
        return closeRef.current();
      }
      frame = requestAnimationFrame(follow);
    };
    follow();
    return () => cancelAnimationFrame(frame);
  }, [current]);
  useLayoutEffect(() => {
    if (bubble.current) setSize({ width: bubble.current.offsetWidth, height: bubble.current.offsetHeight });
  }, [current, rect]);
  // Escape and Tab are the tour's while it's open, before a dialog under it sees them: Escape
  // ends the tour, not the form, and Tab stays in the bubble.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        closeRef.current();
      } else if (e.key === "Tab" && bubble.current) {
        e.preventDefault();
        e.stopPropagation();
        const buttons = [...bubble.current.querySelectorAll<HTMLElement>("button")];
        const at = buttons.indexOf(document.activeElement as HTMLElement);
        const to = at < 0 ? buttons.length - 1 : (at + (e.shiftKey ? -1 : 1) + buttons.length) % buttons.length;
        buttons[to]?.focus();
      }
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, []);
  if (!stops || !current || !rect) return null;
  const pad = 6;
  const where = place(rect, size);
  const last = index === stops.length - 1;
  return createPortal(
    <div className="guide-tour" role="dialog" aria-modal="true" aria-label={title} onMouseDown={own} onClick={own} onKeyDown={own} onPointerDown={own}>
      <div
        className="guide-shade"
        onMouseDown={(e) => {
          // Keeps focus off the page under it, so it goes back to where it was.
          e.preventDefault();
          close();
        }}
      />
      <div
        className="guide-spot"
        style={{ top: rect.top - pad, left: rect.left - pad, width: rect.width + pad * 2, height: rect.height + pad * 2 }}
        aria-hidden
      />
      <div ref={bubble} className={`guide-bubble${where.below ? " below" : " above"}`} style={{ top: where.top, left: where.left }}>
        <p aria-live="polite">{t(current.stop.text)}</p>
        <div className="guide-bubble-foot">
          <span className="guide-count">{t("{step} of {total}", { step: index + 1, total: stops.length })}</span>
          <button type="button" className="link-button" onClick={close}>
            {t("Close")}
          </button>
          <button type="button" ref={next} className="primary small" onClick={() => (last ? close() : setIndex(index + 1))}>
            {last ? t("Done") : t("Next")}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

/** How long a form is given to settle (its dialog coming in) before its tour starts by itself. */
export const FORM_SETTLE_MS = 400;

/**
 * A form's ? beside its title, and the form's tour: the engine's stops for it (Learn's `forms`),
 * lit over the form in the order its fields are in. The ? starts it any time; it starts by itself
 * the first time the form opens from the guide (`guided`) or in practice (formTourStartsItself).
 */
export function FormHelpButton({ form, guided = false }: { form: FormTour; guided?: boolean }) {
  const button = useRef<HTMLButtonElement>(null);
  const [tour, setTour] = useState<{ title: string; stops: TourStop[]; within: HTMLElement; n: number } | null>(null);
  const practicing = usePracticeOpen();
  const [tips] = usePref("tips");
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const start = async () => {
    let learn: Learn;
    try {
      learn = await api.guideLearn();
    } catch {
      // Without the engine's words there's no tour; the form is as it was.
      return;
    }
    const within = button.current?.closest<HTMLElement>(".modal, .target-editor");
    const stops = formStops(form, learn.forms);
    if (!live.current || !within || !stops.length) return;
    markFormToured(form);
    const title = learn.forms.find((f) => f.page === form)?.title ?? t("Help with this form");
    setTour((now) => ({ title, stops, within, n: (now?.n ?? 0) + 1 }));
  };
  const startRef = useRef(start);
  startRef.current = start;
  // Asked once, as the form opens: a form already open doesn't start it later.
  useEffect(() => {
    if (!formTourStartsItself(form, { guided, practicing, tips: !!tips })) return;
    const timer = window.setTimeout(() => void startRef.current(), FORM_SETTLE_MS);
    return () => window.clearTimeout(timer);
  }, []);
  return (
    <>
      <button
        ref={button}
        type="button"
        className="icon-button form-help"
        title={t("Help with this form")}
        aria-label={t("Help with this form")}
        onClick={() => void start()}
      >
        <CircleHelp size={16} />
      </button>
      {tour && <Tour key={tour.n} stops={tour.stops} title={tour.title} within={tour.within} close={() => setTour(null)} />}
    </>
  );
}
