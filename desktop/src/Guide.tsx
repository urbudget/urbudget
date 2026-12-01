// The guide's pieces on desktop (docs/plans/learn-the-method.md): How it works, the tour of
// Budget, the tip card on Budget and the rows in Settings. Every piece is optional: nothing opens
// by itself, and each closes in one click.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowRight, BookOpen, Lightbulb, Map as MapIcon, X } from "lucide-react";
import { api } from "./bridge";
import { cloud } from "./cloud";
import { errorText, money, monthOnly, type NumberFormat } from "./format";
import { Modal } from "./forms";
import { fillTip, markSeen, onGuideOpen, openLesson, presentStops, SEEN_CHANGED, seenTips, startTour, type LessonCard, type Tip, type TourStop } from "./guideState";
import { usePref } from "./prefs";
import { SlowSpinner, useToast } from "./ui";
import { t, useLanguage } from "./i18n";
import { today, type Budget } from "./types";
import "./guide.css";

/** What the lesson's last button does: create a budget, start the tour, or just close. */
export type LessonFinish = { label: string; run: () => void };

/** How it works: the method in five cards, one at a time. `currency` is for a screen with no budget open. */
export function HowItWorks({
  finish,
  close,
  currency,
  numberFormat,
}: {
  finish?: LessonFinish;
  close: () => void;
  currency?: string;
  numberFormat?: Partial<NumberFormat>;
}) {
  const language = useLanguage();
  const toast = useToast();
  const [cards, setCards] = useState<LessonCard[] | null>(null);
  const [index, setIndex] = useState(0);
  const next = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    let live = true;
    api.guideLesson().then(
      (c) => live && setCards(c),
      (e) => {
        if (!live) return;
        toast({ message: errorText(e), tone: "error" });
        close();
      },
    );
    return () => {
      live = false;
    };
  }, [language]);
  useEffect(() => next.current?.focus(), [index, cards]);
  const card = cards?.[index];
  const last = !!cards && index === cards.length - 1;
  const show = (cents: number) => money(cents, { symbol: true, ...(currency ? { currency } : {}), ...(numberFormat ? { numberFormat } : {}) });
  const amount = (row: LessonCard["rows"][number]) => (
    <span className={`guide-amount${row.tone ? ` ${row.tone}` : ""}`}>
      {row.before !== undefined && (
        <>
          <span className="guide-before">{show(row.before)}</span>
          <ArrowRight className="guide-arrow" size={13} aria-label={t("to")} />
        </>
      )}
      {show(row.amount)}
    </span>
  );
  return (
    <Modal title={t("How budgeting works")} close={close} className="guide-lesson">
      {card ? (
        <div
          className="guide-card"
          onKeyDown={(e) => {
            // The arrows turn the cards, the way they point on the page.
            const rtl = getComputedStyle(e.currentTarget).direction === "rtl";
            const forward = e.key === (rtl ? "ArrowLeft" : "ArrowRight");
            const back = e.key === (rtl ? "ArrowRight" : "ArrowLeft");
            if (forward && !last) setIndex(index + 1);
            if (back && index > 0) setIndex(index - 1);
          }}
        >
          <p className="guide-count">{t("{step} of {total}", { step: index + 1, total: cards.length })}</p>
          <h3>{card.title}</h3>
          <p className="guide-text">{card.text}</p>
          <div className="guide-example" role="table" aria-label={card.title}>
            {card.rows.map((row, i) => (
              <div role="row" className="guide-row" key={i}>
                <span role="cell">{row.label}</span>
                <span role="cell">{amount(row)}</span>
              </div>
            ))}
            {card.total && (
              <div role="row" className="guide-row guide-total">
                <span role="cell">{card.total.label}</span>
                <span role="cell">{amount(card.total)}</span>
              </div>
            )}
          </div>
          <div className="guide-dots" aria-hidden>
            {cards.map((c, i) => (
              <span key={c.id} className={i === index ? "on" : undefined} />
            ))}
          </div>
          <div className="modal-actions guide-actions">
            {index > 0 && (
              <button className="secondary" onClick={() => setIndex(index - 1)}>
                {t("Back")}
              </button>
            )}
            <button
              ref={next}
              className="primary"
              onClick={() => {
                if (!last) return setIndex(index + 1);
                close();
                finish?.run();
              }}
            >
              {last ? (finish?.label ?? t("Done")) : t("Next")}
            </button>
          </div>
        </div>
      ) : (
        <SlowSpinner className="guide-loading" label={t("How budgeting works")} />
      )}
    </Modal>
  );
}

/** The first screen's way into How it works, whose last button starts the budget. */
export function HowItWorksLink({ finish, currency, numberFormat }: { finish: LessonFinish; currency?: string; numberFormat?: Partial<NumberFormat> }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="link-button guide-link" onClick={() => setOpen(true)}>
        <BookOpen size={14} aria-hidden /> {t("New to budgeting? See how it works")}
        <small>{t("1 min")}</small>
      </button>
      {open && <HowItWorks finish={finish} currency={currency} numberFormat={numberFormat} close={() => setOpen(false)} />}
    </>
  );
}

/** The tip a new budget is at, or null; asked again when the budget, the month or what's been seen changes. */
function useTip(budget: Budget, month: string, enabled: boolean) {
  const [tip, setTip] = useState<Tip | null>(null);
  const [seen, setSeen] = useState(seenTips);
  useEffect(() => {
    const changed = () => setSeen(seenTips());
    window.addEventListener(SEEN_CHANGED, changed);
    return () => window.removeEventListener(SEEN_CHANGED, changed);
  }, []);
  const language = useLanguage();
  useEffect(() => {
    if (!enabled) return setTip(null);
    const abort = new AbortController();
    (async () => {
      try {
        const found = await api.guideTip(budget, month, today(), seen, abort.signal);
        if (!abort.signal.aborted) setTip(found ?? null);
      } catch {
        // A tip is never worth an error: without one the page is as it was.
        if (!abort.signal.aborted) setTip(null);
      }
    })();
    return () => abort.abort();
  }, [budget, month, enabled, seen.join(","), language]);
  return tip;
}

/**
 * The tip card on Budget: one sentence at the moment it helps, shown once. Only in today's month,
 * with Settings' "Tips for new budgets" on, and not while the setup card has the place.
 */
export function GuideTipCard({
  budget,
  month,
  hidden,
  onCover,
  onAssign,
}: {
  budget: Budget;
  month: string;
  /** Another card has the place (the setup card). */
  hidden?: boolean;
  /** Opens moving money into an overspent category. */
  onCover: (categoryId: string) => void;
  /** Opens giving Unassigned its jobs. */
  onAssign: () => void;
}) {
  const [tips] = usePref("tips");
  const toast = useToast();
  const tip = useTip(budget, month, !!tips && !hidden && month === today().slice(0, 7));
  if (!tip) return null;
  const run = (action: Tip["action"]) => {
    markSeen(tip.id);
    if (action.kind === "lesson") openLesson("tour");
    else if (action.kind === "tour") startTour();
    else if (action.kind === "cover" && tip.categoryId) onCover(tip.categoryId);
    else if (action.kind === "assign") onAssign();
    else if (action.kind === "guide" && tip.path) void cloud.open(tip.path).catch((e) => toast({ message: errorText(e), tone: "error" }));
  };
  const parts = fillTip(tip.text, tip.amount === undefined ? "" : money(tip.amount, { symbol: true }), monthOnly(month));
  return (
    <section className="guide-tip" aria-label={tip.title}>
      <Lightbulb className="guide-tip-icon" size={18} aria-hidden />
      <div className="guide-tip-body">
        <strong>{tip.title}</strong>
        <p>{parts.map((p, i) => (p.bold ? <strong key={i}>{p.text}</strong> : p.text))}</p>
        <div className="guide-tip-actions">
          <button className="primary small" onClick={() => run(tip.action)}>
            {tip.action.label}
          </button>
          {tip.other && (
            <button className="link-button" onClick={() => run(tip.other!)}>
              {tip.other.label}
            </button>
          )}
        </div>
      </div>
      <button className="icon-button" title={t("Hide tip")} aria-label={t("Hide tip")} onClick={() => markSeen(tip.id)}>
        <X size={16} />
      </button>
    </section>
  );
}

/** Where the tour's bubble sits: under the target when there's room, otherwise over it. */
function place(rect: DOMRect, bubble: { width: number; height: number }) {
  const gap = 12;
  const margin = 12;
  const below = rect.bottom + gap + bubble.height + margin <= window.innerHeight;
  const top = below ? rect.bottom + gap : Math.max(margin, rect.top - gap - bubble.height);
  const left = Math.min(Math.max(margin, rect.left + rect.width / 2 - bubble.width / 2), window.innerWidth - bubble.width - margin);
  return { top, left, below };
}

/** The tour: each stop's control lit, the rest dimmed, and a bubble saying what it is. */
function Tour({ close }: { close: () => void }) {
  const [stops, setStops] = useState<{ stop: TourStop; element: HTMLElement }[] | null>(null);
  const [index, setIndex] = useState(0);
  const [rect, setRect] = useState<DOMRect | null>(null);
  const bubble = useRef<HTMLDivElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  const [size, setSize] = useState({ width: 320, height: 140 });
  // Budget may still be drawing when the tour starts (from Settings): look for a moment.
  useEffect(() => {
    let tries = 0;
    let timer = 0;
    const look = () => {
      const found = presentStops();
      if (found.length >= 3 || tries++ > 20) {
        if (!found.length) close();
        else setStops(found);
      } else timer = window.setTimeout(look, 100);
    };
    look();
    return () => window.clearTimeout(timer);
  }, []);
  const current = stops?.[index];
  useLayoutEffect(() => {
    if (!current) return;
    current.element.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    next.current?.focus();
  }, [current]);
  // The page can still be settling (opened from Settings, a card appearing, the window resized,
  // a column scrolled): the light follows its target each frame, redrawn only when it moved.
  useEffect(() => {
    if (!current) return;
    let frame = 0;
    let last = "";
    const follow = () => {
      if (current.element.isConnected) {
        const r = current.element.getBoundingClientRect();
        const key = `${r.top},${r.left},${r.width},${r.height}`;
        if (key !== last) {
          last = key;
          setRect(r);
        }
      }
      frame = requestAnimationFrame(follow);
    };
    follow();
    return () => cancelAnimationFrame(frame);
  }, [current]);
  useLayoutEffect(() => {
    if (bubble.current) setSize({ width: bubble.current.offsetWidth, height: bubble.current.offsetHeight });
  }, [current, rect]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, []);
  if (!stops || !current || !rect) return null;
  const pad = 6;
  const where = place(rect, size);
  const last = index === stops.length - 1;
  return (
    <div className="guide-tour" role="dialog" aria-modal="true" aria-label={t("Tour of the Budget page")}>
      <div className="guide-shade" onMouseDown={close} />
      <div
        className="guide-spot"
        style={{ top: rect.top - pad, left: rect.left - pad, width: rect.width + pad * 2, height: rect.height + pad * 2 }}
        aria-hidden
      />
      <div ref={bubble} className={`guide-bubble${where.below ? " below" : " above"}`} style={{ top: where.top, left: where.left }}>
        <p aria-live="polite">{t(current.stop.text)}</p>
        <div className="guide-bubble-foot">
          <span className="guide-count">{t("{step} of {total}", { step: index + 1, total: stops.length })}</span>
          <button className="link-button" onClick={close}>
            {t("Close")}
          </button>
          <button ref={next} className="primary small" onClick={() => (last ? close() : setIndex(index + 1))}>
            {last ? t("Done") : t("Next")}
          </button>
        </div>
      </div>
    </div>
  );
}

/**
 * Draws How it works and the tour when any page asks for them (openLesson, startTour). The tour
 * needs Budget, so `toBudget` goes there first.
 */
export function GuideHost({ toBudget }: { toBudget: () => void }) {
  const [lesson, setLesson] = useState<LessonFinish | null | false>(false);
  const [tour, setTour] = useState(0);
  useEffect(
    () =>
      onGuideOpen((detail) => {
        if (detail.open === "tour") {
          toBudget();
          setTour((n) => n + 1);
        } else
          setLesson(
            detail.end === "tour"
              ? { label: t("Show me around"), run: () => startTour() }
              : null,
          );
      }),
    [toBudget],
  );
  return (
    <>
      {lesson !== false && <HowItWorks finish={lesson ?? undefined} close={() => setLesson(false)} />}
      {tour > 0 && <Tour key={tour} close={() => setTour(0)} />}
    </>
  );
}

/** Settings › General: the lesson and the tour any time, and the switch for the tips. */
export function GuideRows() {
  const [tips, setTips] = usePref("tips");
  return (
    <>
      <div className="setting-row">
        <span>
          <strong>{t("How budgeting works")}</strong>
          <small>{t("The method in five cards, about a minute.")}</small>
        </span>
        <button className="secondary" onClick={() => openLesson("done")}>
          <BookOpen size={14} /> {t("Open")}
        </button>
      </div>
      <div className="setting-row">
        <span>
          <strong>{t("Tour of the Budget page")}</strong>
          <small>{t("Where things are on Budget, in five stops.")}</small>
        </span>
        <button className="secondary" onClick={startTour}>
          <MapIcon size={14} /> {t("Show me around")}
        </button>
      </div>
      <label className="setting-row toggle">
        <span>
          <strong>{t("Tips for new budgets")}</strong>
          <small>{t("A short tip on Budget at moments that matter, like your first overspending or a new month.")}</small>
        </span>
        <input type="checkbox" role="switch" checked={!!tips} onChange={(e) => setTips(e.target.checked)} />
      </label>
    </>
  );
}
