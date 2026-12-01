// What the guide (Guide.tsx) keeps and shares, for someone new to envelope budgeting (docs/plans/learn-the-method.md): How it works,
// the tour of Budget and the tips. The engine writes the cards and decides the tip (guide.rs);
// this keeps what the device has seen, and lets any page open the lesson or the tour.
import { msg } from "./i18n";

/** A line of a lesson card's example, in cents. */
export type ExampleRow = { label: string; amount: number; before?: number; tone?: "positive" | "negative" | "attention" };
export type LessonCard = { id: string; title: string; text: string; rows: ExampleRow[]; total?: ExampleRow };
export type TipAction = { kind: "lesson" | "tour" | "cover" | "assign" | "guide" | "done"; label: string };
export type Tip = {
  id: string;
  title: string;
  /** May hold `{amount}` and `{month}` for the app to fill in (fillTip). */
  text: string;
  action: TipAction;
  other?: TipAction;
  amount?: number;
  categoryId?: string;
  path?: string;
};

const SEEN_KEY = "lb:guide:seen";
const SEEN_EVENT = "lb:guide:seen";

/** The tips this device has shown, by id: about what the person has learned, so not per budget. */
export function seenTips(): string[] {
  try {
    return (localStorage.getItem(SEEN_KEY) ?? "").split(",").filter(Boolean);
  } catch {
    return [];
  }
}
export function markSeen(id: string) {
  const seen = seenTips();
  if (seen.includes(id)) return;
  try {
    localStorage.setItem(SEEN_KEY, [...seen, id].join(","));
  } catch {
    // Without storage the tip comes back next time the app opens.
  }
  window.dispatchEvent(new Event(SEEN_EVENT));
}
export const SEEN_CHANGED = SEEN_EVENT;

/** A tip's sentence with its amount and month written in, in pieces so the amount can be bold. */
export function fillTip(text: string, amount: string, month: string): { text: string; bold: boolean }[] {
  return text
    .split(/(\{amount\}|\{month\})/)
    .filter(Boolean)
    .map((part) => (part === "{amount}" ? { text: amount, bold: true } : part === "{month}" ? { text: month, bold: false } : { text: part, bold: false }));
}

/** Where How it works was opened, which decides its last button. */
export type LessonEnd = "create" | "tour" | "done";

const OPEN_EVENT = "lb:guide:open";
type Open = { open: "lesson"; end: LessonEnd } | { open: "tour" };
/** Opens How it works over whatever page is showing (GuideHost draws it). */
export const openLesson = (end: LessonEnd = "done") => window.dispatchEvent(new CustomEvent<Open>(OPEN_EVENT, { detail: { open: "lesson", end } }));
/** Starts the tour of Budget (GuideHost goes to Budget first). */
export const startTour = () => window.dispatchEvent(new CustomEvent<Open>(OPEN_EVENT, { detail: { open: "tour" } }));
export function onGuideOpen(listener: (detail: Open) => void) {
  const handler = (e: Event) => listener((e as CustomEvent<Open>).detail);
  window.addEventListener(OPEN_EVENT, handler);
  return () => window.removeEventListener(OPEN_EVENT, handler);
}

/** One stop of the tour: what it points at on the Budget page, and what it says. */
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

/** The stops whose target is on the page now, each with the element it points at. */
export function presentStops(root: ParentNode = document): { stop: TourStop; element: HTMLElement }[] {
  return TOUR_STOPS.flatMap((stop) => {
    const element = root.querySelector<HTMLElement>(stop.target);
    return element && element.getClientRects().length ? [{ stop, element }] : [];
  });
}
