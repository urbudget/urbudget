import type { Budget } from "./types";

/**
 * The category an editor fills in for a payee, and what the editor did with it (B01, B04).
 *
 * The engine works out every suggestion once per budget revision (`payeeChoices`,
 * crates/urbudget-core/src/payee_choice.rs); editors only look a payee up in it. Each editor keeps
 * its category with where it came from, so a suggestion nobody touched follows the payee (and
 * clears when the new payee has none) while a choice made on purpose stays: one picked, Unassigned
 * picked, the record's own, a split's lines, a widget's or an import's.
 *
 * Every step here is checked against `shared/fixtures/payee-choices.json`, as the phones' are.
 */

/** Unassigned, as the pickers and saved defaults write it. */
export const UNASSIGNED = "__rta";

export type PayeeChoice = {
  source: "default" | "history";
  /** A parent category's id, or UNASSIGNED. */
  categoryId: string;
  /** Only from a saved default whose child is active under `categoryId`. */
  subcategoryId?: string;
  /** Taken as read: the inline editor's Tab goes past it. */
  settled: boolean;
  /** The saved default's child is no longer under its parent. */
  childUnavailable?: boolean;
};
export type Direction = "outflow" | "inflow";
/** The engine's answer (`payeeChoices`): by account context, direction and normalized payee. */
export type PayeeChoices = {
  version: number;
  contexts: Record<string, Record<Direction, Record<string, PayeeChoice>>>;
};

/** Where the editor's category came from. Only `none` and `suggested` follow the payee. */
export type Provenance = "none" | "suggested" | "manual" | "existing" | "split" | "preset";
export type CategoryChoice = {
  categoryId: string | null;
  subcategoryId?: string | null;
  provenance: Provenance;
  /** The lookup (lookupKey) that decided a `none` or `suggested` choice. */
  key?: string;
  /** A lookup still waiting for the engine's answer. */
  pending?: string;
  settled?: boolean;
  childUnavailable?: boolean;
};

/** What an editor keeps of its choice in a recovery checkpoint or a carried draft. */
export type ChoiceDraft = Pick<CategoryChoice, "categoryId" | "subcategoryId" | "provenance" | "key">;

/** A payee as the engine groups them (`workflows::normalize_payee`): letters and digits in lower
 * case, everything else one space between words. */
export function normalizePayee(text: string) {
  let out = "";
  for (const c of text) {
    if (/[\p{Alphabetic}\p{N}]/u.test(c)) out += c.toLowerCase();
    else if (out && !out.endsWith(" ")) out += " ";
  }
  return out.trimEnd();
}

/** The account context the engine has suggestions for. Off the budget, and in a transfer, there are none. */
export const BUDGET_CONTEXT = "budget";
export const contextOf = (b: Pick<Budget, "accounts">, accountId: string | null | undefined, transfer?: string | null) => {
  if (transfer) return "transfer";
  const account = b.accounts.find((a) => a.id === accountId);
  return account && (account.kind === "tracking" || account.onBudget === false) ? "offBudget" : BUDGET_CONTEXT;
};
export const lookupKey = (context: string, direction: Direction, payee: string) =>
  `${context}|${direction}|${normalizePayee(payee)}`;
function find(choices: PayeeChoices, key: string): PayeeChoice | undefined {
  const [context, direction, ...rest] = key.split("|");
  return choices.contexts[context]?.[direction as Direction]?.[rest.join("|")];
}

const NONE: CategoryChoice = { categoryId: null, provenance: "none" };
/** The choice the engine gives for `key`: its suggestion, or none. */
function resolve(choices: PayeeChoices, key: string): CategoryChoice {
  const found = find(choices, key);
  if (!found) return { ...NONE, key };
  return {
    categoryId: found.categoryId,
    subcategoryId: found.subcategoryId ?? null,
    provenance: "suggested",
    key,
    settled: found.settled,
    ...(found.childUnavailable ? { childUnavailable: true } : {}),
  };
}
const follows = (c: CategoryChoice) => c.provenance === "none" || c.provenance === "suggested";
const withoutPending = ({ pending: _, ...c }: CategoryChoice): CategoryChoice => c;

/** A payee committed (chosen in the list, typed and left, or about to be saved): an untouched
 * suggestion follows it, or clears when it has none. Until the engine answers, the lookup waits. */
export function committed(c: CategoryChoice, key: string, choices: PayeeChoices | null): CategoryChoice {
  if (!follows(c)) return withoutPending(c);
  if (!choices) return { ...c, pending: key };
  return resolve(choices, key);
}
/** The engine's answer arrived: it settles the lookup still waiting, and nothing else. An answer
 * for a lookup since replaced, or one after a choice made by hand, changes nothing. */
export function answered(c: CategoryChoice, key: string, choices: PayeeChoices): CategoryChoice {
  if (!follows(c) || c.pending !== key) return c;
  return resolve(choices, key);
}
/** The payee's text changed: what was being looked up no longer applies. */
export const typed = (c: CategoryChoice): CategoryChoice => withoutPending(c);
/** A category chosen by hand, even the one already showing, is kept from then on. */
export const picked = (categoryId: string | null, subcategoryId: string | null = null): CategoryChoice => ({
  categoryId,
  subcategoryId,
  provenance: "manual",
});
/** Cleared by hand: stays cleared. */
export const cleared = (): CategoryChoice => picked(null);
/**
 * A new transaction as saved: with its category cleared on purpose it says so (`keepCategory`,
 * brief 03b's hint, which the engine reads once and never stores), so a payee rule doesn't fill
 * the category in on save. A rule may still rename the payee.
 */
export function keepingCleared<T extends object>(t: T, c: CategoryChoice, isNew: boolean): T {
  return isNew && c.provenance === "manual" && !c.categoryId ? { ...t, keepCategory: true } : t;
}
/** A record without the save-time hint: a schedule's template never keeps it. */
export function withoutHint<T extends object>(t: T): T {
  if (!("keepCategory" in t)) return t;
  const { keepCategory: _, ...rest } = t as T & { keepCategory?: unknown };
  return rest as T;
}
/** The direction, the account or a transfer changed: an untouched suggestion is looked up again
 * for the payee committed last. */
export function reevaluated(c: CategoryChoice, key: string, choices: PayeeChoices | null): CategoryChoice {
  if (!follows(c) || !(c.key || c.pending)) return c;
  return committed(c, key, choices);
}
/** Before saving: an untouched suggestion must answer the payee as it is now. Without the engine's
 * answer it can't, and isn't saved. */
export function saving(c: CategoryChoice, key: string, choices: PayeeChoices | null): CategoryChoice {
  if (!follows(c) || (c.key === key && !c.pending)) return withoutPending(c);
  if (choices) return resolve(choices, key);
  return { ...NONE, key };
}
/** Save & add another, or a fresh form. */
export const reset = (): CategoryChoice => NONE;

/** What an editor opens with: a new record's preset (a widget's, an import's or another editor's
 * category), a saved record's own category (even none: a payee changed on it suggests nothing),
 * or its split. */
export function opening(
  record: { splits: unknown[] } | null | undefined,
  preset?: string | null,
  own?: string | null,
  /** The saved line's subcategory, kept as it is (even one that no longer holds) until changed. */
  ownChild?: string | null,
): CategoryChoice {
  if (!record) return preset ? { categoryId: preset, provenance: "preset" } : NONE;
  if (record.splits.length > 1) return { categoryId: null, provenance: "split" };
  return { categoryId: own ?? null, ...(ownChild ? { subcategoryId: ownChild } : {}), provenance: "existing" };
}
/** A single category again, after a split's lines are taken back to one: the line left keeps
 * its subcategory. */
export const collapsed = (categoryId: string | null, subcategoryId?: string | null): CategoryChoice =>
  categoryId ? { categoryId, ...(subcategoryId ? { subcategoryId } : {}), provenance: "manual" } : NONE;

/** What a checkpoint keeps. */
export const draftOf = (c: CategoryChoice): ChoiceDraft => ({
  categoryId: c.categoryId,
  ...(c.subcategoryId ? { subcategoryId: c.subcategoryId } : {}),
  provenance: c.provenance,
  ...(c.key ? { key: c.key } : {}),
});
/** A draft restored. One kept before choices had a source is taken as chosen on purpose when it
 * has a category; an untouched suggestion is checked again once the engine answers. */
export function restored(d: Partial<ChoiceDraft> | null | undefined): CategoryChoice {
  const categoryId = d?.categoryId ?? null;
  const provenance = d?.provenance;
  if (!provenance) return categoryId ? { categoryId, provenance: "manual" } : NONE;
  if (provenance === "suggested" && d?.key) return { categoryId, subcategoryId: d.subcategoryId ?? null, provenance, key: d.key, pending: d.key };
  if (provenance === "none" || provenance === "suggested") return categoryId ? { categoryId, provenance: "manual" } : NONE;
  return { categoryId, subcategoryId: d?.subcategoryId ?? null, provenance };
}
// A new transaction's choice handed from the inline editor to the full form ("More options"),
// by the draft's id, so the form knows a suggestion from a choice made by hand. Only the latest
// is kept; reading it leaves it (a form's first render may run twice).
let handed: { id: string; draft: ChoiceDraft } | null = null;
export const handChoice = (transactionId: string, c: CategoryChoice) => void (handed = { id: transactionId, draft: draftOf(c) });
export const takeChoice = (transactionId: string | undefined) =>
  handed && transactionId !== undefined && handed.id === transactionId ? handed.draft : undefined;
/** The inline editor's Tab goes past a category the payee settled, but stops at one with a child to
 * confirm or a default whose child has gone. */
export const passes = (c: CategoryChoice) =>
  c.provenance === "suggested" && !!c.settled && !c.subcategoryId && !c.childUnavailable;

/** The engine as tests stand it in (payeeChoice.fixture.ts): an answer at once, or a promise.
 * usePayeeChoices asks the engine itself when there's none. */
export let standIn: ((b: Budget) => PayeeChoices | Promise<PayeeChoices>) | null = null;
export function standInPayeeChoices(fn: typeof standIn) {
  standIn = fn;
}
