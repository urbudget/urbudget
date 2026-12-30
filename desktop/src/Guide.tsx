// The guide's pieces on desktop (docs/plans/learn-the-method.md and learn-the-method-2.md): the
// lesson player and How it works, the tip card on Budget, "How it adds up", the tours of each
// page with their help, and the rows in Settings. Learn, practice, the first month and the
// weekly check-in are in GuideLearn.tsx and GuideHabit.tsx. Every piece is optional: nothing
// opens by itself, and each closes in one click.
import { Fragment, useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowRight, BookOpen, Check, CircleHelp, GraduationCap, Lightbulb, Map as MapIcon, Search as SearchIcon, X } from "lucide-react";
import { api } from "./bridge";
import { cloud } from "./cloud";
import { errorText, money, monthName, monthOnly, type NumberFormat } from "./format";
import { Modal } from "./forms";
import {
  addToList,
  fillPhrase,
  markSeen,
  onGuideOpen,
  openLearn,
  openLesson,
  openPageHelp,
  SEEN_CHANGED,
  tipsSeen,
  checkinReturn,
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
} from "./guideState";
import { Tour } from "./GuideTour";
import { LessonDialog } from "./GuideLearn";
import { CheckinDialog } from "./GuideHabit";
import { usePref } from "./prefs";
import { SlowSpinner, usePageData, useToast } from "./ui";
import { useAmountsHidden } from "./ui/privacy";
import { msg, t, useLanguage } from "./i18n";
import { today, type Budget } from "./types";
import "./guide.css";
import { requestSearch } from "./search/requests";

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

/** Whether a card's rows are the parts of its total, so a bar can show each one's share of it. */
const isSplit = ({ rows, total }: LessonCard) =>
  !!total && rows.length > 1 && rows.every((r) => r.amount > 0 && r.before === undefined) && rows.reduce((sum, r) => sum + r.amount, 0) === total.amount;

/** A card's example: its rows, "before → amount" where one changed, and the total under a line.
 * Rows that make up the total are drawn as its parts too, in a bar above them. */
export function Example({ card, show }: { card: LessonCard; show: (cents: number) => string }) {
  if (!card.rows.length && !card.total) return null;
  const split = isSplit(card);
  const color = (i: number) => ({ background: `var(--series-${(i % 8) + 1})` });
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
      {split && (
        <div className="guide-split" aria-hidden>
          {card.rows.map((row, i) => (
            <i key={i} style={{ ...color(i), flexGrow: row.amount }} />
          ))}
        </div>
      )}
      {card.rows.map((row, i) => (
        <div role="row" className="guide-row" key={i}>
          <span role="cell">
            {split && <i className="guide-key" style={color(i)} aria-hidden />}
            {row.label}
          </span>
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

/** A lesson's example figures are made up, not the budget's: shown even while amounts are hidden. */
export const exampleMoney = (cents: number, currency?: string, numberFormat?: Partial<NumberFormat>) =>
  money(cents, { symbol: true, exact: true, ...(currency ? { currency } : {}), ...(numberFormat ? { numberFormat } : {}) });

/** The question a lesson ends with: three answers, and once one is chosen, which is right and why. */
function QuestionCard({ question, chosen, choose }: { question: Question; chosen: number | null; choose: (i: number) => void }) {
  return (
    <div className="guide-question">
      <p className="guide-kicker">{t("Check yourself")}</p>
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
      {/* Its room is kept until an answer is chosen, so the buttons don't move when it comes. */}
      <div aria-live="polite">
        <p className={`guide-why${chosen === question.right ? " right" : ""}`} style={chosen === null ? { visibility: "hidden" } : undefined}>
          <strong>{chosen === question.right ? t("That's right") : t("Not quite")}.</strong> {question.why}
        </p>
      </div>
    </div>
  );
}

/**
 * A lesson's cards one at a time, then its question, all laid out in one place so the dialog is as
 * tall as the tallest of them and its buttons stay put from card to card. The last step's buttons are `extra` (Try it,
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
  const finished = useRef(false);
  useEffect(() => {
    if (last && !finished.current) {
      finished.current = true;
      onFinished?.();
    }
  }, [last]);
  useEffect(() => next.current?.focus(), [index]);
  const show = (cents: number) => exampleMoney(cents, currency, numberFormat);
  /** One step in its place: the others keep their room, out of sight and out of reach. */
  const step = (i: number, children: ReactNode) => (
    <div key={i} className="guide-step" inert={i !== index} aria-hidden={i !== index || undefined} style={i === index ? undefined : { visibility: "hidden" }}>
      {children}
    </div>
  );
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
      <div className="guide-progress">
        <span className="guide-meter" aria-hidden>
          {Array.from({ length: steps }, (_, i) => (
            <span key={i} className={i <= index ? "on" : undefined} />
          ))}
        </span>
        <p className="guide-count">{t("{step} of {total}", { step: index + 1, total: steps })}</p>
      </div>
      <div className="guide-stack">
        {cards.map((card, i) =>
          step(
            i,
            <>
              <h3>{card.title}</h3>
              <p className="guide-text">{card.text}</p>
              <Example card={card} show={show} />
            </>,
          ),
        )}
        {question && step(cards.length, <QuestionCard question={question} chosen={chosen} choose={setChosen} />)}
      </div>
      <div className="modal-actions guide-actions">
        {index > 0 && (
          <button className="secondary guide-previous" onClick={() => setIndex(index - 1)}>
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

/** Budget's list views (its tabs). */
export type BudgetView = "all" | "underfunded" | "overfunded" | "available" | "overspent" | "snoozed";
/** What Budget shows that a trip through search brings back (App.tsx): its view, an attention
 * group's members in it, and the selection. */
export type BudgetPageState = { view: BudgetView; members: { view: BudgetView; month: string; ids: string[] } | null; selected: string[] };
// Budget's own actions (cover, assign, fund, target) wait for Budget when another page asks for them.
export type BudgetAction =
  | { kind: "cover" | "assign" | "fund" | "target"; categoryId?: string }
  // Search's (Request 57): select a category, open its Activity or moves, or show a view of the list.
  | { kind: "select" | "activity" | "moves"; categoryId: string }
  // A view, or exactly an attention group's categories (the shared read's members) for its month.
  | { kind: "view"; view: "overspent" | "underfunded"; categoryIds?: string[]; month?: string; categoryId?: undefined }
  // Search's Back (Request 57): the page as it was when search was opened over it.
  | { kind: "restore"; state: BudgetPageState; categoryId?: undefined }
  // The table itself, from the Budget calendar or a category's plan; or the calendar.
  | { kind: "table" | "calendar"; categoryId?: undefined };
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

/**
 * The tip due now: undefined until the engine has first answered, null for none; asked again when
 * the budget, the month or what's been seen changes.
 */
function useTip(budget: Budget, month: string, enabled: boolean): Tip | null | undefined {
  const [seen, setSeen] = useState(tipsSeen);
  useEffect(() => {
    const changed = () => setSeen(tipsSeen());
    window.addEventListener(SEEN_CHANGED, changed);
    return () => window.removeEventListener(SEEN_CHANGED, changed);
  }, []);
  useLanguage();
  const read = usePageData("guideTip", month, enabled ? (signal) => api.guideTip(budget, month, today(), seen, signal).then((found) => found ?? null) : null, [budget, seen.join(",")]);
  // A tip is never worth an error: without one the page is as it was.
  return !enabled || read.error ? null : read.data;
}

/**
 * The tip card on Budget: one sentence at the moment it helps, shown once. Only in today's month,
 * with Settings' "Tips for new budgets" on, and not in practice. While it shows, Budget's other
 * guide cards wait (BudgetPage).
 */
export function GuideTipCard({
  budget,
  month,
  hidden,
  covered = [],
  onCover,
  onAssign,
  onFund,
  onShown,
}: {
  budget: Budget;
  month: string;
  /** No tips here (the practice budget, whose bar has the place). */
  hidden?: boolean;
  /** Tips the page says already (Needs you): none of these shows, and none counts as seen for it. */
  covered?: string[];
  /**
   * Which tip shows now, null for none, undefined until that's known: the page shows its other
   * guide cards only when there's no tip.
   */
  onShown?: (id: string | null | undefined) => void;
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
  const due = useTip(budget, month, !!tips && !hidden && month === today().slice(0, 7));
  const tip = due && covered.includes(due.id) ? null : due;
  const shown = tip === undefined ? undefined : (tip?.id ?? null);
  useEffect(() => onShown?.(shown), [shown]);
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
        <p>
          <strong>{tip.title}</strong> <span><PhraseText phrase={phrase} /></span>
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
  const hidden = useAmountsHidden();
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
            <span role="cell" className={`guide-amount${explanation.total.amount < 0 && !hidden ? " negative" : ""}`}>{show(explanation.total.amount)}</span>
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
export function useExplanation(budget: Budget, month: string, subject: ExplainSubject | null): Explanation | null {
  return useExplained(budget, month, subject).explanation;
}

/** The same, saying when it's still on its way (`waiting`; not once it has failed). */
export type Explained = { explanation: Explanation | null; waiting: boolean };
export function useExplained(budget: Budget, month: string, subject: ExplainSubject | null): Explained {
  useLanguage();
  const read = usePageData("guideExplain", subject && { month, subject }, subject ? (signal) => api.guideExplain(budget, month, subject, signal) : null, [budget]);
  return { explanation: read.error ? null : (read.data ?? null), waiting: !!subject && read.data === undefined && !read.error };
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

/** Learn's content, asked once per language; null until it comes (or if it can't). */
export function useLearn(): Learn | null {
  useLanguage();
  const read = usePageData("guideLearn", null, () => api.guideLearn(), []);
  return read.error ? null : (read.data ?? null);
}

const TOUR_TITLES: Record<PageTour, string> = {
  budget: msg("Tour of the Budget page"),
  transactions: msg("Tour of Transactions"),
  accounts: msg("Tour of Accounts"),
  reports: msg("Tour of Reports"),
};

/** A page's help: its tour, its lessons and its words. */
function PageHelp({ page, close, toLearn }: { page: PageTour; close: () => void; toLearn?: () => void }) {
  const learn = useLearn();
  const help = learn?.pageHelp.find((h) => h.page === page) ?? { lessons: [], terms: [] };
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
          {/* Search Learn (Request 57): this page's lessons and words come first. */}
          <button
            className="link-button guide-help-more"
            onClick={() => {
              close();
              requestSearch({ scope: "learn", helpPage: page });
            }}
          >
            <SearchIcon size={14} aria-hidden /> {t("Search Learn")}
          </button>
          {toLearn && (
            <button
              className="link-button guide-help-more"
              onClick={() => {
                close();
                toLearn();
              }}
            >
              <GraduationCap size={14} aria-hidden /> {t("More in Learn")}
            </button>
          )}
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
export function GuideHost({ toPage, toLearn, budget, month }: { toPage: (page: PageTour) => void; toLearn?: (glossary: boolean) => void; budget?: Budget; month?: string }) {
  const [lesson, setLesson] = useState<LessonFinish | null | false>(false);
  const [tour, setTour] = useState<{ page: PageTour; n: number } | null>(null);
  const [learn, setLearn] = useState<{ lesson: string; practice?: boolean } | null>(null);
  const [checkin, setCheckin] = useState(false);
  const [explain, setExplain] = useState<ExplainSubject | null>(null);
  const [help, setHelp] = useState<PageTour | null>(null);
  const content = useLearn();
  const toPageRef = useRef(toPage);
  toPageRef.current = toPage;
  const toLearnRef = useRef(toLearn);
  toLearnRef.current = toLearn;
  useEffect(
    () =>
      onGuideOpen((detail) => {
        if (detail.open === "tour") {
          toPageRef.current(detail.page);
          setTour((now) => ({ page: detail.page, n: (now?.n ?? 0) + 1 }));
        } else if (detail.open === "lesson") setLesson(detail.end === "tour" ? { label: t("Show me around"), run: () => startTour() } : null);
        // A lesson plays over the page that asked; Learn itself, or its glossary, is a page.
        else if (detail.open === "learn") {
          if (detail.lesson) setLearn({ lesson: detail.lesson, practice: detail.practice });
          else toLearnRef.current?.(!!detail.glossary);
        }
        else if (detail.open === "checkin") {
          checkinReturn.cancel();
          setCheckin(true);
        }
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
      {learn && <LessonDialog lesson={learn.lesson} practice={learn.practice} close={() => setLearn(null)} budget={budget} />}
      {checkin && budget && <CheckinDialog budget={budget} close={() => setCheckin(false)} toBudget={toBudget} />}
      {explain && budget && month && <ExplainDialog budget={budget} month={month} subject={explain} close={() => setExplain(null)} toBudget={toBudget} />}
      {help && <PageHelp page={help} close={() => setHelp(null)} toLearn={toLearn && (() => toLearnRef.current?.(false))} />}
    </>
  );
}

/** Settings › General: the switch for the tips. Lessons, tours and the check-in are on the Learn page. */
export function GuideRows() {
  const [tips, setTips] = usePref("tips");
  return (
    <>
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
