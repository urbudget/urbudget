// What the guide (Guide.tsx, Learn.tsx) keeps and shares, for someone new to envelope budgeting
// (docs/plans/learn-the-method.md and learn-the-method-2.md): How it works, the tours, the tips,
// Learn, practice, the first month and the weekly check-in. The engine writes what they say and
// decides when (guide.rs); this keeps what the device has seen and done, and lets any page open
// any of them.
import { createContext, useContext, useEffect, useState } from "react";
import { msg } from "./i18n";
import type { Budget } from "./types";
import { CHANGE_HELP } from "./targetChanges";

/** A line of a lesson card's example, in cents. */
export type ExampleRow = { label: string; amount: number; before?: number; tone?: "positive" | "negative" | "attention" };
export type LessonCard = { id: string; title: string; text: string; rows: ExampleRow[]; total?: ExampleRow };
export type ActionKind =
  | "lesson"
  | "learn"
  | "tour"
  | "cover"
  | "assign"
  | "fund"
  | "target"
  | "categorize"
  | "reconcile"
  | "add"
  | "import"
  | "addAccount"
  | "tick"
  | "guide"
  | "done";
export type TipAction = { kind: ActionKind; label: string };
/** A sentence with `{amount}`, `{amount2}`, `{amount3}` and `{month}`, `{month2}` to fill in (fillPhrase). */
export type Phrase = { text: string; amounts: number[]; months: string[] };
export type Tip = {
  id: string;
  title: string;
  /** Placeholders as a Phrase's; `{month}` with no `months` is the month shown. */
  text: string;
  action: TipAction;
  other?: TipAction;
  amount?: number;
  amounts?: number[];
  months?: string[];
  categoryId?: string;
  accountId?: string;
  lesson?: string;
  path?: string;
};
export type Question = { text: string; answers: string[]; right: number; why: string };
export type Lesson = { id: string; title: string; summary: string; cards: LessonCard[]; question?: Question; task?: string; tour?: PageTour };
export type Track = { id: string; title: string; lessons: Lesson[] };
export type Term = { id: string; term: string; text: string; lesson?: string };
export type PageTour = "budget" | "transactions" | "accounts" | "reports";
export type EngineTour = { page: PageTour; title: string; stops: { id: string; text: string }[] };
/** The forms with a tour of their fields: the transaction form, the account form, a category's target. */
export type FormTour = "transaction" | "account" | "target";
export type EngineFormTour = { page: FormTour; title: string; stops: { id: string; text: string }[] };
export type TaskWords = { id: string; title: string; hint: string; done: string };
export type Learn = { tracks: Track[]; glossary: Term[]; tours: EngineTour[]; forms: EngineFormTour[]; tasks: TaskWords[] };
export type ExplainSubject = { kind: "unassigned" } | { kind: "category"; id: string };
export type Explanation = {
  title: string;
  lines: { label: string; amount: number }[];
  total: { label: string; amount: number };
  says: Phrase[];
  action?: TipAction;
  lesson: string;
  categoryId?: string;
};
export type TaskState = { id: string; done: boolean };
export type Milestone = { id: string; title: string; text: string; done: boolean; action: TipAction; other?: TipAction; lesson?: string };
export type Journey = { milestones: Milestone[]; summary?: Phrase };
export type CheckinStep = {
  id: "spending" | "categorize" | "reconcile" | "cover" | "assign";
  title: string;
  detail: Phrase;
  done: boolean;
  action?: TipAction;
  other?: TipAction;
  accountId?: string;
  categoryId?: string;
};
export type Checkin = { steps: CheckinStep[]; closing: Phrase };

// What the device keeps: lists of ids, comma-separated, and a few single values. None of it is
// synced: it's about what this person has seen and done here.
const KEYS = {
  seen: "lb:guide:seen",
  lessons: "lb:guide:lessons",
  tasks: "lb:guide:tasks",
  milestones: "lb:guide:milestones",
  ticks: "lb:guide:ticks",
  /** The forms whose tour has started here (by itself or from their ?), so it starts by itself once. */
  forms: "lb:guide:forms",
} as const;
export type GuideList = keyof typeof KEYS;
/** The first month's lists are each budget's own; the rest are about the person. */
const PER_BUDGET: GuideList[] = ["milestones", "ticks"];
const keyOf = (list: GuideList, budgetId?: string | null) =>
  PER_BUDGET.includes(list) ? `${KEYS[list]}:${budgetId ?? ""}` : KEYS[list];
const CHANGED = "lb:guide:changed";

function get(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function set(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // Without storage the guide forgets it next time; nothing else depends on it.
  }
  window.dispatchEvent(new Event(CHANGED));
}

/** A list of ids; the first month's (milestones, ticks) are kept per budget. */
export function guideList(list: GuideList, budgetId?: string | null): string[] {
  return (get(keyOf(list, budgetId)) ?? "").split(",").filter(Boolean);
}
export function addToList(list: GuideList, id: string, budgetId?: string | null) {
  const ids = guideList(list, budgetId);
  if (!ids.includes(id)) set(keyOf(list, budgetId), [...ids, id].join(","));
}
export function clearList(list: GuideList, budgetId?: string | null) {
  set(keyOf(list, budgetId), null);
}
/** A list, kept current as it changes in this window. */
export function useGuideList(list: GuideList, budgetId?: string | null): string[] {
  const [ids, setIds] = useState(() => guideList(list, budgetId));
  useEffect(() => {
    const changed = () => setIds((now) => {
      const next = guideList(list, budgetId);
      return next.join(",") === now.join(",") ? now : next;
    });
    changed();
    window.addEventListener(CHANGED, changed);
    return () => window.removeEventListener(CHANGED, changed);
  }, [list, budgetId]);
  return ids;
}

/**
 * Whether money went from one category to another (the first month's "The plan bent"), read from
 * the budget's own log of moves: one that took from a category and gave to another, however it
 * was made (the cover popover, a tip's or the check-in's Cover, the assistant) and on whichever
 * device. The iPhone and Android apps read it the same way.
 */
export function movedBetweenCategories(budget: Pick<Budget, "moneyMoves">): boolean {
  return (budget.moneyMoves ?? []).some((m) => {
    const amounts = (m.changes ?? []).map((c) => c.amount);
    return m.kind === "move" && amounts.some((a) => a < 0) && amounts.some((a) => a > 0);
  });
}

/** The tips this device has shown, by id: about what the person has learned, so not per budget. */
export const seenTips = () => guideList("seen");
export const markSeen = (id: string) => addToList("seen", id);
/**
 * What the tips are asked with: those shown here, and "minuteDone" once How budgeting works was
 * finished here (its last card reached, or its question in Learn), so the welcome tip stops
 * offering the lesson first. Kept on the device, as the tips are.
 */
export function tipsSeen(): string[] {
  const seen = seenTips();
  return guideList("lessons").includes("minute") && !seen.includes("minuteDone") ? [...seen, "minuteDone"] : seen;
}
export const SEEN_CHANGED = CHANGED;

const PRACTICE = "lb:guide:practice";
const PRACTICE_FROM = "lb:guide:practiceFrom";
const PRACTICE_TASK = "lb:guide:practiceTask";
const JOURNEY_HIDDEN = "lb:guide:journeyHidden";
/** The practice budget's id, and the budget to go back to when leaving it. */
export const practice = {
  id: () => get(PRACTICE),
  from: () => get(PRACTICE_FROM),
  remember: (id: string, from: string | null) => {
    set(PRACTICE, id);
    set(PRACTICE_FROM, from);
  },
  forget: () => {
    set(PRACTICE, null);
    set(PRACTICE_FROM, null);
    set(PRACTICE_TASK, null);
  },
  /** The task picked (Try it, or from the list); otherwise the bar shows the first not done. */
  task: () => get(PRACTICE_TASK),
  pick: (task: string | null) => set(PRACTICE_TASK, task),
};
export function usePracticeId(): string | null {
  const [id, setId] = useState(practice.id);
  useEffect(() => {
    const changed = () => setId(practice.id());
    window.addEventListener(CHANGED, changed);
    return () => window.removeEventListener(CHANGED, changed);
  }, []);
  return id;
}
/** A budget's first-month card, hidden for good by the person (or once its summary was seen). */
export const journeyHidden = {
  get: (budgetId: string) => get(`${JOURNEY_HIDDEN}:${budgetId}`) === "1",
  hide: (budgetId: string) => set(`${JOURNEY_HIDDEN}:${budgetId}`, "1"),
};
export function useJourneyHidden(budgetId: string): boolean {
  const [hidden, setHidden] = useState(() => journeyHidden.get(budgetId));
  useEffect(() => {
    const changed = () => setHidden(journeyHidden.get(budgetId));
    changed();
    window.addEventListener(CHANGED, changed);
    return () => window.removeEventListener(CHANGED, changed);
  }, [budgetId]);
  return hidden;
}

/**
 * A sentence with its amounts and months written in, in pieces so the amounts can be bold.
 * `amount` formats cents and `month` names a "2026-10" month, each in the app's own way.
 */
export function fillPhrase(
  phrase: Pick<Phrase, "text"> & Partial<Pick<Phrase, "amounts" | "months">>,
  amount: (cents: number) => string,
  month: (yearMonth: string) => string,
): { text: string; bold: boolean }[] {
  const amounts = phrase.amounts ?? [];
  const months = phrase.months ?? [];
  return phrase.text
    .split(/(\{amount[23]?\}|\{month2?\})/)
    .filter(Boolean)
    .map((part) => {
      const slot = /^\{(amount|month)([23]?)\}$/.exec(part);
      if (!slot) return { text: part, bold: false };
      const index = slot[2] ? Number(slot[2]) - 1 : 0;
      if (slot[1] === "amount") return { text: amounts[index] === undefined ? "" : amount(amounts[index]), bold: true };
      return { text: months[index] === undefined ? "" : month(months[index]), bold: false };
    });
}

/** The first version's tip sentence: its amount and the month shown. */
export function fillTip(text: string, amount: string, month: string): { text: string; bold: boolean }[] {
  return fillPhrase({ text, amounts: [0], months: ["-"] }, () => amount, () => month);
}

/** Where How it works was opened, which decides its last button. */
export type LessonEnd = "create" | "tour" | "done";

const OPEN_EVENT = "lb:guide:open";
export type GuideOpen =
  | { open: "lesson"; end: LessonEnd }
  | { open: "tour"; page: PageTour }
  | { open: "learn"; lesson?: string; glossary?: boolean; practice?: boolean }
  | { open: "checkin" }
  | { open: "explain"; subject: ExplainSubject }
  | { open: "help"; page: PageTour };
const open = (detail: GuideOpen) => window.dispatchEvent(new CustomEvent<GuideOpen>(OPEN_EVENT, { detail }));
/** Opens How it works over whatever page is showing (GuideHost draws it). */
export const openLesson = (end: LessonEnd = "done") => open({ open: "lesson", end });
/** Starts a page's tour (GuideHost goes to the page first): Budget's unless another is named. */
export const startTour = (page: PageTour = "budget") => open({ open: "tour", page });
/**
 * Opens Learn, at a lesson or the glossary when one is named. `practice` false leaves Try it off
 * that lesson: Your first month's milestones are done in the person's own budget, not practice's.
 */
export const openLearn = (lesson?: string, glossary = false, practice = true) => open({ open: "learn", lesson, glossary, ...(practice ? {} : { practice: false }) });
export const openCheckin = () => open({ open: "checkin" });

/**
 * Back to the check-in after one of its steps: its button arms this, and whatever the button
 * opened (Reconcile, Add a transaction, an import, the cover or assign popover, the register of
 * what needs a category) calls `done` when it finishes or is put away, which opens the check-in
 * again, once, for the next step. Opening the check-in any other way disarms it.
 */
let backToCheckin = false;
export const checkinReturn = {
  arm: () => {
    backToCheckin = true;
  },
  done: () => {
    if (!backToCheckin) return;
    backToCheckin = false;
    openCheckin();
  },
  cancel: () => {
    backToCheckin = false;
  },
};
export const openExplain = (subject: ExplainSubject) => open({ open: "explain", subject });
export const openPageHelp = (page: PageTour) => open({ open: "help", page });
export function onGuideOpen(listener: (detail: GuideOpen) => void) {
  const handler = (e: Event) => listener((e as CustomEvent<GuideOpen>).detail);
  window.addEventListener(OPEN_EVENT, handler);
  return () => window.removeEventListener(OPEN_EVENT, handler);
}

/**
 * What the guide's buttons do that only the app around it can: open a dialog, a register or a
 * page. App.tsx provides them; Budget's own (cover, assign, fund, target) go to Budget
 * (requestBudgetAction).
 */
export type GuideActions = {
  categorize: () => void;
  reconcile: (accountId: string) => void;
  add: () => void;
  import: () => void;
  addAccount: () => void;
  /** Opens a budget from the library (practice). */
  openBudget: (id: string) => Promise<void>;
  /** The budget open now, to come back to after practice. */
  budgetId: string | null;
};
const none = () => {};
export const GuideActionsContext = createContext<GuideActions>({
  categorize: none,
  reconcile: none,
  add: none,
  import: none,
  addAccount: none,
  openBudget: async () => {},
  budgetId: null,
});
export const useGuideActions = () => useContext(GuideActionsContext);
/** Whether the budget open now is the practice budget. */
export function usePracticeOpen(): boolean {
  const id = usePracticeId();
  const { budgetId } = useGuideActions();
  return !!id && id === budgetId;
}

/** One stop of a tour: what it points at, and what it says. */
export type TourStop = { id: string; target: string; text: string };
export const TOUR_STOPS: TourStop[] = [
  {
    id: "unassigned",
    target: "[data-tour=unassigned]",
    text: msg("Unassigned is money without a job yet. Click it to give it one. When it says 0, all of your money has a job."),
  },
  {
    id: "assigned",
    // A spending category's, not a card payment's: that one fills itself as the card is used.
    target: ".budget-table .budget-row[data-category]:not([data-payment]) .assigned-cell",
    text: msg("Assigned is what you've put in this category this month. Click it to change it."),
  },
  {
    id: "available",
    target: ".budget-table .budget-row[data-category]:not([data-payment]) .available",
    text: msg("Available is what's left to spend. Green is fine; red means overspent: click it to move money over."),
  },
  {
    id: "accounts",
    target: "[data-tour=accounts]",
    text: msg("Your accounts are here. Open one to add what you spend, or import your bank's file. Each purchase comes out of its category."),
  },
  {
    id: "month",
    target: "[data-tour=month]",
    text: msg("Each month starts with what was left in every category. Come back when money comes in."),
  },
];

/** Where each of the engine's tour stops points on desktop. Accounts live in the sidebar. */
const TARGETS: Record<string, string> = {
  "transactions.add": "[data-tour=transactions-add]",
  "transactions.search": ".register-toolbar .search-box",
  "transactions.row": ".register-page [role=row][id^=reg-]",
  "accounts.list": "[data-tour=accounts]",
  "accounts.add": "[data-tour=accounts-add]",
  "reports.pick": ".reports-tabs",
  "reports.range": "[data-tour=reports-range]",
};
/** A page's stops: Budget's own, or the engine's with desktop's targets. */
export function tourStops(page: PageTour, tours: EngineTour[] = []): TourStop[] {
  if (page === "budget") return TOUR_STOPS;
  const tour = tours.find((t) => t.page === page);
  return (tour?.stops ?? []).flatMap((s) => {
    const target = TARGETS[`${page}.${s.id}`];
    return target ? [{ id: s.id, target, text: s.text }] : [];
  });
}

/** The stops whose target is on the page now, each with the element it points at. */
export function presentStops(root: ParentNode = document, stops: TourStop[] = TOUR_STOPS): { stop: TourStop; element: HTMLElement }[] {
  return stops.flatMap((stop) => {
    const element = root.querySelector<HTMLElement>(stop.target);
    return element && element.getClientRects().length ? [{ stop, element }] : [];
  });
}

/**
 * The engine's form stops desktop has a field for. Each form marks the field with
 * `data-form-stop`; "transfer" is the Transfer button at the top of the transaction form, and
 * "due" is the target's due date, or its day of the week or month for a weekly or monthly one.
 * "changes" is the target's changes from later months (Request 59): the list and its button, or
 * a new change's From month.
 */
const FORM_FIELDS: Record<FormTour, string[]> = {
  transaction: ["amount", "payee", "category", "transfer", "split", "cleared"],
  account: ["type", "balance", "netWorth"],
  target: ["behavior", "amount", "repeat", "due", "changes"],
};
/** Stops desktop words itself while the engine's tour has none for them: a target's changes (Request 59). */
const OWN_STOPS: Partial<Record<FormTour, { id: string; text: string }[]>> = {
  target: [{ id: "changes", text: CHANGE_HELP }],
};
/** A form's stops: the engine's, then desktop's own, each pointing at the field marked with its id. */
export function formStops(form: FormTour, forms: EngineFormTour[] = []): TourStop[] {
  const tour = forms.find((f) => f.page === form);
  const own = tour ? (OWN_STOPS[form] ?? []).filter((s) => !tour.stops.some((x) => x.id === s.id)) : [];
  return [...(tour?.stops ?? []), ...own].flatMap((s) =>
    FORM_FIELDS[form].includes(s.id) ? [{ id: s.id, target: `[data-form-stop="${s.id}"]`, text: s.text }] : [],
  );
}
/** Found stops in the order their fields are on the page, top to bottom, whatever the engine's order. */
export function inPageOrder<T extends { element: Element }>(found: T[]): T[] {
  return [...found].sort((a, b) =>
    a.element === b.element ? 0 : a.element.compareDocumentPosition(b.element) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1,
  );
}
/** Marks a form's tour started, so it doesn't start by itself again on this device. */
export const markFormToured = (form: FormTour) => addToList("forms", form);
/**
 * Whether a form's tour starts by itself as the form opens: the first time on this device, and
 * only when the guide opened the form (Add a transaction, Add an account) or in the practice
 * budget, with Settings' tips on. Ordinary opens never start it: it's there behind the ?.
 */
export function formTourStartsItself(form: FormTour, { guided, practicing, tips }: { guided: boolean; practicing: boolean; tips: boolean }) {
  return (guided || practicing) && tips && !guideList("forms").includes(form);
}

/** Each page's lessons and words, for its help (the ? beside its title). */
export const PAGE_HELP: Record<PageTour, { lessons: string[]; terms: string[] }> = {
  budget: { lessons: ["minute", "numbers", "unassigned", "overspend", "bills"], terms: ["unassigned", "assigned", "activity", "available", "carried", "overspent", "overspentCard", "payment", "target", "needed"] },
  transactions: { lessons: ["adding", "importing", "income", "repeating", "future"], terms: ["payee", "memo", "split", "cleared", "transfer", "refund", "income", "needsCategory", "scheduled"] },
  accounts: { lessons: ["accounts", "tracking", "cardDebt", "reconcile", "starting"], terms: ["budgetAccount", "trackingAccount", "reconciled", "adjustment"] },
  reports: { lessons: ["reports", "ahead"], terms: ["cashAge"] },
};
