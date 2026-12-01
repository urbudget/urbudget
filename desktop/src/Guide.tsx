// The guide's pieces on desktop (docs/plans/learn-the-method.md and learn-the-method-2.md): the
// lesson player and How it works, the tip card on Budget, "How it adds up", the tours of each
// page with their help, and the rows in Settings. Learn, practice, the first month and the
// weekly check-in are in GuideLearn.tsx and GuideHabit.tsx. Every piece is optional: nothing
// opens by itself, and each closes in one click.
import { Fragment, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ArrowRight, BookOpen, CalendarCheck, Check, CircleHelp, GraduationCap, Lightbulb, Map as MapIcon, X } from "lucide-react";
import { api } from "./bridge";
import { cloud } from "./cloud";
import { errorText, money, monthName, monthOnly, type NumberFormat } from "./format";
import { Modal } from "./forms";
import {
  addToList,
  fillPhrase,
  markSeen,
  onGuideOpen,
  openCheckin,
  openLearn,
  openLesson,
  openPageHelp,
  PAGE_HELP,
  presentStops,
  SEEN_CHANGED,
  seenTips,
  startTour,
  tourStops,
  useGuideActions,
  type ExplainSubject,
  type Explanation,
  type GuideActions,
  type Learn,
  type LessonCard,
  type PageTour,
  type Phrase,
  type Question,
  type Tip,
  type TipAction,
  type TourStop,
} from "./guideState";
import { LearnDialog } from "./GuideLearn";
import { CheckinDialog } from "./GuideHabit";
import { usePref } from "./prefs";
import { SlowSpinner, useToast } from "./ui";
import { msg, t, useLanguage } from "./i18n";
import { today, type Budget } from "./types";
import "./guide.css";

/** What the lesson's last button does: create a budget, start the tour, or just close. */
export type LessonFinish = { label: string; run: () => void };

/** A month as a sentence names it: "December", or "December 2025" in another year. */
export function phraseMonth(month: string) {
  return month.slice(0, 4) === today().slice(0, 4) ? monthOnly(month) : monthName(month);
}

/** A phrase with its amounts (bold) and months written in. */
export function PhraseText({ phrase, money: show = (c) => money(c, { symbol: true }) }: { phrase: Pick<Phrase, "text"> & Partial<Phrase>; money?: (cents: number) => string }) {
  return (
    <>
      {fillPhrase(phrase, show, phraseMonth).map((p, i) => (p.bold ? <strong key={i}>{p.text}</strong> : <Fragment key={i}>{p.text}</Fragment>))}
    </>
  );
}

/** A card's example: its rows, "before → amount" where one changed, and the total under a line. */
function Example({ card, show }: { card: LessonCard; show: (cents: number) => string }) {
  if (!card.rows.length && !card.total) return null;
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
  );
}

/** The question a lesson ends with: three answers, and once one is chosen, which is right and why. */
function QuestionCard({ question, chosen, choose }: { question: Question; chosen: number | null; choose: (i: number) => void }) {
  return (
    <div className="guide-question">
      <p className="guide-count">{t("Check yourself")}</p>
      <h3>{question.text}</h3>
      <div className="guide-answers" role="radiogroup" aria-label={question.text}>
        {question.answers.map((answer, i) => {
          const state = chosen === null ? "" : i === question.right ? " right" : i === chosen ? " wrong" : "";
          return (
            <button
              key={i}
              type="button"
              role="radio"
              aria-checked={chosen === i}
              className={`guide-answer${state}`}
              disabled={chosen !== null}
              onClick={() => choose(i)}
            >
              <span>{answer}</span>
              {chosen !== null && i === question.right && <Check size={15} aria-hidden />}
              {chosen === i && i !== question.right && <X size={15} aria-hidden />}
            </button>
          );
        })}
      </div>
      {chosen !== null && (
        <p className={`guide-why${chosen === question.right ? " right" : ""}`} aria-live="polite">
          <strong>{chosen === question.right ? t("That's right") : t("Not quite")}.</strong> {question.why}
        </p>
      )}
    </div>
  );
}

/**
 * A lesson's cards one at a time, then its question. The last step's buttons are `extra` (Try it,
 * Show me around) and `finish` (or Done). `onFinished` runs once the last step is reached.
 */
export function LessonBody({
  cards,
  question,
  finish,
  extra,
  close,
  currency,
  numberFormat,
  onFinished,
}: {
  cards: LessonCard[];
  question?: Question;
  finish?: LessonFinish;
  extra?: LessonFinish;
  close: () => void;
  currency?: string;
  numberFormat?: Partial<NumberFormat>;
  onFinished?: () => void;
}) {
  const [index, setIndex] = useState(0);
  const [chosen, setChosen] = useState<number | null>(null);
  const next = useRef<HTMLButtonElement>(null);
  const steps = cards.length + (question ? 1 : 0);
  const last = index === steps - 1;
  const card = cards[index];
  const finished = useRef(false);
  useEffect(() => {
    if (last && !finished.current) {
      finished.current = true;
      onFinished?.();
    }
  }, [last]);
  useEffect(() => next.current?.focus(), [index]);
  const show = (cents: number) => money(cents, { symbol: true, ...(currency ? { currency } : {}), ...(numberFormat ? { numberFormat } : {}) });
  return (
    <div
      className="guide-card"
      onKeyDown={(e) => {
        // The arrows turn the cards, the way they point on the page.
        if ((e.target as HTMLElement).closest(".guide-answers")) return;
        const rtl = getComputedStyle(e.currentTarget).direction === "rtl";
        if (e.key === (rtl ? "ArrowLeft" : "ArrowRight") && !last) setIndex(index + 1);
        if (e.key === (rtl ? "ArrowRight" : "ArrowLeft") && index > 0) setIndex(index - 1);
      }}
    >
      {card ? (
        <>
          <p className="guide-count">{t("{step} of {total}", { step: index + 1, total: steps })}</p>
          <h3>{card.title}</h3>
          <p className="guide-text">{card.text}</p>
          <Example card={card} show={show} />
        </>
      ) : (
        question && <QuestionCard question={question} chosen={chosen} choose={setChosen} />
      )}
      <div className="guide-dots" aria-hidden>
        {Array.from({ length: steps }, (_, i) => (
          <span key={i} className={i === index ? "on" : undefined} />
        ))}
      </div>
      <div className="modal-actions guide-actions">
        {index > 0 && (
          <button className="secondary" onClick={() => setIndex(index - 1)}>
            {t("Back")}
          </button>
        )}
        {last && extra && (
          <button
            className="secondary"
            onClick={() => {
              close();
              extra.run();
            }}
          >
            {extra.label}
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
  );
}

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
  return (
    <Modal title={t("How budgeting works")} close={close} className="guide-lesson">
      {cards ? (
        <LessonBody cards={cards} finish={finish} close={close} currency={currency} numberFormat={numberFormat} onFinished={() => addToList("lessons", "minute")} />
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

// Budget's own actions (cover, assign, fund, target) wait for Budget when another page asks for them.
export type BudgetAction = { kind: "cover" | "assign" | "fund" | "target"; categoryId?: string };
const BUDGET_ACTION = "lb:guide:budget-action";
let pending: BudgetAction | null = null;
/** Asks Budget to cover, assign or fund; kept until Budget is there to take it. */
export function requestBudgetAction(action: BudgetAction) {
  pending = action;
  window.dispatchEvent(new Event(BUDGET_ACTION));
}
/** Budget takes what was asked of it, now and whenever it's asked again. */
export function useBudgetActions(run: (action: BudgetAction) => void) {
  const ref = useRef(run);
  ref.current = run;
  useEffect(() => {
    const take = () => {
      if (!pending) return;
      const action = pending;
      pending = null;
      ref.current(action);
    };
    take();
    window.addEventListener(BUDGET_ACTION, take);
    return () => window.removeEventListener(BUDGET_ACTION, take);
  }, []);
}

/** What a guide button does, wherever it is. `toBudget` goes to Budget for Budget's own actions. */
export function runAction(
  action: TipAction,
  about: { categoryId?: string; accountId?: string; lesson?: string; path?: string },
  actions: GuideActions,
  toBudget: () => void,
  failed: (message: string) => void,
) {
  switch (action.kind) {
    case "lesson":
      return openLesson("tour");
    case "learn":
      return openLearn(about.lesson);
    case "tour":
      return startTour();
    case "cover":
    case "assign":
    case "fund":
    case "target":
      toBudget();
      return requestBudgetAction({ kind: action.kind, categoryId: about.categoryId });
    case "categorize":
      return actions.categorize();
    case "reconcile":
      return about.accountId && actions.reconcile(about.accountId);
    case "add":
      return actions.add();
    case "import":
      return actions.import();
    case "addAccount":
      return actions.addAccount();
    case "tick":
      return addToList("ticks", "accounts", actions.budgetId);
    case "guide":
      return about.path && void cloud.open(about.path).catch((e) => failed(errorText(e)));
    case "done":
      return;
  }
}

/** The tip a budget is at, or null; asked again when the budget, the month or what's been seen changes. */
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
  onFund,
}: {
  budget: Budget;
  month: string;
  /** Another card has the place (the setup card). */
  hidden?: boolean;
  /** Opens moving money into an overspent category. */
  onCover: (categoryId: string) => void;
  /** Opens giving Unassigned its jobs. */
  onAssign: () => void;
  /** Opens assigning to a category. */
  onFund?: (categoryId: string) => void;
}) {
  const [tips] = usePref("tips");
  const toast = useToast();
  const actions = useGuideActions();
  const tip = useTip(budget, month, !!tips && !hidden && month === today().slice(0, 7));
  if (!tip) return null;
  const run = (action: TipAction) => {
    markSeen(tip.id);
    if (action.kind === "cover" && tip.categoryId) onCover(tip.categoryId);
    else if (action.kind === "assign") onAssign();
    else if (action.kind === "fund" && tip.categoryId) (onFund ?? onCover)(tip.categoryId);
    else runAction(action, tip, actions, () => {}, (message) => toast({ message, tone: "error" }));
  };
  // The first version's tips have one amount and the month shown.
  const phrase: Phrase = { text: tip.text, amounts: tip.amounts ?? (tip.amount === undefined ? [] : [tip.amount]), months: tip.months?.length ? tip.months : [month] };
  return (
    <section className="guide-tip" aria-label={tip.title}>
      <Lightbulb className="guide-tip-icon" size={18} aria-hidden />
      <div className="guide-tip-body">
        <strong>{tip.title}</strong>
        <p>
          <PhraseText phrase={phrase} />
        </p>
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

/** How a number adds up: the lines, the total, what it means, and what to do. */
export function ExplainView({ explanation, act, learn, lines = true }: { explanation: Explanation; act?: () => void; learn: () => void; lines?: boolean }) {
  const show = (cents: number) => money(cents, { symbol: true });
  return (
    <div className="guide-explain">
      {lines && (
        <div className="guide-example" role="table" aria-label={explanation.title}>
          {explanation.lines.map((line, i) => (
            <div role="row" className="guide-row" key={i}>
              <span role="cell">{line.label}</span>
              <span role="cell" className="guide-amount">{show(line.amount)}</span>
            </div>
          ))}
          <div role="row" className="guide-row guide-total">
            <span role="cell">{explanation.total.label}</span>
            <span role="cell" className={`guide-amount${explanation.total.amount < 0 ? " negative" : ""}`}>{show(explanation.total.amount)}</span>
          </div>
        </div>
      )}
      {explanation.says.map((phrase, i) => (
        <p key={i} className="guide-says">
          <PhraseText phrase={phrase} />
        </p>
      ))}
      <div className="guide-explain-actions">
        {explanation.action && act && (
          <button className="primary small" onClick={act}>
            {explanation.action.label}
          </button>
        )}
        <button className="link-button" onClick={learn}>
          <GraduationCap size={14} aria-hidden /> {t("Learn more")}
        </button>
      </div>
    </div>
  );
}

/** Fetches an explanation; null while it comes, or when it can't. */
export function useExplanation(budget: Budget, month: string, subject: ExplainSubject | null) {
  const [found, setFound] = useState<Explanation | null>(null);
  const language = useLanguage();
  const key = subject ? JSON.stringify(subject) : "";
  useEffect(() => {
    if (!subject) return setFound(null);
    const abort = new AbortController();
    (async () => {
      try {
        const e = await api.guideExplain(budget, month, subject, abort.signal);
        if (!abort.signal.aborted) setFound(e);
      } catch {
        if (!abort.signal.aborted) setFound(null);
      }
    })();
    return () => abort.abort();
  }, [budget, month, key, language]);
  return found;
}

/** "How it adds up" in a dialog: for Unassigned, from Budget. */
function ExplainDialog({ budget, month, subject, close, toBudget }: { budget: Budget; month: string; subject: ExplainSubject; close: () => void; toBudget: () => void }) {
  const explanation = useExplanation(budget, month, subject);
  const actions = useGuideActions();
  const toast = useToast();
  return (
    <Modal title={explanation?.title ?? t("How it adds up")} close={close} className="guide-lesson">
      {explanation ? (
        <ExplainView
          explanation={explanation}
          act={() => {
            close();
            runAction(explanation.action!, explanation, actions, toBudget, (message) => toast({ message, tone: "error" }));
          }}
          learn={() => {
            close();
            openLearn(explanation.lesson);
          }}
        />
      ) : (
        <SlowSpinner className="guide-loading" label={t("How it adds up")} />
      )}
    </Modal>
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

/** A tour: each stop's control lit, the rest dimmed, and a bubble saying what it is. */
function Tour({ stops: wanted, title, close }: { stops: TourStop[]; title: string; close: () => void }) {
  const [stops, setStops] = useState<{ stop: TourStop; element: HTMLElement }[] | null>(null);
  const [index, setIndex] = useState(0);
  const [rect, setRect] = useState<DOMRect | null>(null);
  const bubble = useRef<HTMLDivElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  const [size, setSize] = useState({ width: 320, height: 140 });
  // The page may still be drawing when the tour starts (from Settings or Learn): look for a moment.
  useEffect(() => {
    let tries = 0;
    let timer = 0;
    const enough = Math.min(wanted.length, 3);
    const look = () => {
      const found = presentStops(document, wanted);
      if (found.length >= enough || tries++ > 20) {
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
        return close();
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
    <div className="guide-tour" role="dialog" aria-modal="true" aria-label={title}>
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

/** Learn's content, asked once per language; null until it comes (or if it can't). */
export function useLearn(): Learn | null {
  const language = useLanguage();
  const [learn, setLearn] = useState<Learn | null>(null);
  useEffect(() => {
    let live = true;
    (async () => {
      try {
        const l = await api.guideLearn();
        if (live) setLearn(l);
      } catch {
        if (live) setLearn(null);
      }
    })();
    return () => {
      live = false;
    };
  }, [language]);
  return learn;
}

const TOUR_TITLES: Record<PageTour, string> = {
  budget: msg("Tour of the Budget page"),
  transactions: msg("Tour of Transactions"),
  accounts: msg("Tour of Accounts"),
  reports: msg("Tour of Reports"),
};

/** A page's help: its tour, its lessons and its words. */
function PageHelp({ page, close }: { page: PageTour; close: () => void }) {
  const learn = useLearn();
  const help = PAGE_HELP[page];
  const lessons = learn ? help.lessons.flatMap((id) => learn.tracks.flatMap((track) => track.lessons).filter((l) => l.id === id)) : [];
  const terms = learn ? help.terms.flatMap((id) => learn.glossary.filter((term) => term.id === id)) : [];
  const tourTitle = learn?.tours.find((tour) => tour.page === page)?.title ?? t(TOUR_TITLES[page]);
  return (
    <Modal title={t("Help with this page")} close={close} className="guide-help">
      <button
        className="guide-help-tour"
        onClick={() => {
          close();
          startTour(page);
        }}
      >
        <MapIcon size={16} aria-hidden />
        <span>
          <strong>{t("Tour of this page")}</strong>
          <small>{tourTitle}</small>
        </span>
      </button>
      {learn ? (
        <>
          <h3 className="guide-help-head">{t("Lessons")}</h3>
          <ul className="guide-help-list">
            {lessons.map((lesson) => (
              <li key={lesson.id}>
                <button
                  className="link-button"
                  onClick={() => {
                    close();
                    openLearn(lesson.id);
                  }}
                >
                  {lesson.title}
                </button>
                <small>{lesson.summary}</small>
              </li>
            ))}
          </ul>
          <h3 className="guide-help-head">{t("Words on this page")}</h3>
          <dl className="guide-terms">
            {terms.map((term) => (
              <div key={term.id}>
                <dt>{term.term}</dt>
                <dd>{term.text}</dd>
              </div>
            ))}
          </dl>
        </>
      ) : (
        <SlowSpinner className="guide-loading" label={t("Help with this page")} />
      )}
    </Modal>
  );
}

/** The ? beside a page's title, for its help. */
export function PageHelpButton({ page }: { page: PageTour }) {
  return (
    <button className="icon-button page-help" title={t("Help with this page")} aria-label={t("Help with this page")} onClick={() => openPageHelp(page)}>
      <CircleHelp size={16} />
    </button>
  );
}

/**
 * Draws the guide's dialogs and tours when any page asks for them (openLesson, startTour,
 * openLearn, openCheckin, openExplain, openPageHelp). A tour needs its page, so `toPage` goes
 * there first.
 */
export function GuideHost({ toPage, budget, month }: { toPage: (page: PageTour) => void; budget?: Budget; month?: string }) {
  const [lesson, setLesson] = useState<LessonFinish | null | false>(false);
  const [tour, setTour] = useState<{ page: PageTour; n: number } | null>(null);
  const [learn, setLearn] = useState<{ lesson?: string; glossary?: boolean } | null>(null);
  const [checkin, setCheckin] = useState(false);
  const [explain, setExplain] = useState<ExplainSubject | null>(null);
  const [help, setHelp] = useState<PageTour | null>(null);
  const content = useLearn();
  const toPageRef = useRef(toPage);
  toPageRef.current = toPage;
  useEffect(
    () =>
      onGuideOpen((detail) => {
        if (detail.open === "tour") {
          toPageRef.current(detail.page);
          setTour((now) => ({ page: detail.page, n: (now?.n ?? 0) + 1 }));
        } else if (detail.open === "lesson") setLesson(detail.end === "tour" ? { label: t("Show me around"), run: () => startTour() } : null);
        else if (detail.open === "learn") setLearn({ lesson: detail.lesson, glossary: detail.glossary });
        else if (detail.open === "checkin") setCheckin(true);
        else if (detail.open === "explain") setExplain(detail.subject);
        else if (detail.open === "help") setHelp(detail.page);
      }),
    [],
  );
  const toBudget = () => toPageRef.current("budget");
  const stops = tour ? tourStops(tour.page, content?.tours) : [];
  const title = tour ? (content?.tours.find((x) => x.page === tour.page)?.title ?? t(TOUR_TITLES[tour.page])) : "";
  return (
    <>
      {lesson !== false && <HowItWorks finish={lesson ?? undefined} close={() => setLesson(false)} />}
      {tour && stops.length > 0 && <Tour key={tour.n} stops={stops} title={title} close={() => setTour(null)} />}
      {learn && <LearnDialog start={learn} close={() => setLearn(null)} budget={budget} />}
      {checkin && budget && <CheckinDialog budget={budget} close={() => setCheckin(false)} toBudget={toBudget} />}
      {explain && budget && month && <ExplainDialog budget={budget} month={month} subject={explain} close={() => setExplain(null)} toBudget={toBudget} />}
      {help && <PageHelp page={help} close={() => setHelp(null)} />}
    </>
  );
}

/** A row of Settings › General's Help. */
function HelpRow({ title, detail, children }: { title: string; detail: string; children: ReactNode }) {
  return (
    <div className="setting-row">
      <span>
        <strong>{title}</strong>
        <small>{detail}</small>
      </span>
      {children}
    </div>
  );
}

/** Settings › General: Learn, the tour and the check-in any time, and the switch for the tips. */
export function GuideRows() {
  const [tips, setTips] = usePref("tips");
  return (
    <>
      <HelpRow title={t("Learn how budgeting works")} detail={t("Lessons on the method, cards and debt, and the app.")}>
        <button className="secondary" onClick={() => openLearn()}>
          <GraduationCap size={14} /> {t("Learn")}
        </button>
      </HelpRow>
      <HelpRow title={t("Tour of the Budget page")} detail={t("Where things are on Budget, in five stops.")}>
        <button className="secondary" onClick={() => startTour()}>
          <MapIcon size={14} /> {t("Show me around")}
        </button>
      </HelpRow>
      <HelpRow title={t("Weekly check-in")} detail={t("Five steps, about ten minutes.")}>
        <button className="secondary" onClick={openCheckin}>
          <CalendarCheck size={14} /> {t("Open")}
        </button>
      </HelpRow>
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
