import { useMemo } from "react";
import { api } from "./bridge";
import { msg } from "./i18n";
import { usePageData } from "./ui/page";
import type { Account, Budget } from "./types";

/**
 * What every account is for, as the engine works it out (accounts.rs, the `accountView` read): its
 * type, its section, whether its money is in the budget, whether it pays or receives a card
 * payment, whether a purchase starts in it and whether it can have loan details. The app shows
 * these; it doesn't decide them.
 */

/** Where the sidebar lists an account: Closed when archived, else by its stored kind. */
export type AccountSection = "cash" | "credit" | "tracking" | "closed";
/** The sidebar's section names, by key; show with t(). */
export const SECTION_NAMES: Record<AccountSection, string> = {
  cash: msg("Cash"),
  credit: msg("Credit"),
  tracking: msg("Tracking"),
  closed: msg("Closed"),
};
export type AccountView = {
  id: string;
  /** Its type: the one chosen, else an import's, else a guess from its kind (a tracking account by its balance's sign). */
  accountType: string;
  kind: Account["kind"];
  section: AccountSection;
  archived: boolean;
  onBudget: boolean;
  inNetWorth: boolean;
  /** Open, cash and in the budget: a card can be paid from it. */
  paymentSource: boolean;
  /** Open, credit, in the budget and with its payment category: the card payment shortcut pays it. */
  cardDestination: boolean;
  /** Open and in the budget: an ordinary purchase can start in it. */
  purchaseEligible: boolean;
  /** It offers loan details: a tracked debt of a loan type, or any account with details saved. */
  loanCapable: boolean;
  /** Its balance now, dated-ahead transactions included. */
  balance: number;
  /** The type its form opens on: `accountType` when that type is of its kind, else the guess from its kind alone. */
  editingType: string;
  /** It has saved loan details. */
  hasTerms: boolean;
};
/** One of the 17 types: the kind it makes an account, whether it's money owed, and whether it can have loan details. */
export type TypeView = { type: string; kind: Account["kind"]; liability: boolean; loan: boolean };
export type AccountsView = {
  /** In the saved order. */
  accounts: AccountView[];
  /** Cash, Credit, Tracking, Closed, each in the saved order; one without accounts is left out.
   * `total` counts only accounts in net worth. */
  sections: { section: AccountSection; total: number; accountIds: string[] }[];
  includedTotal: number;
  /** Where an ordinary purchase starts, for the context the read was given; null when none qualifies. */
  purchaseDefault: string | null;
  types: TypeView[];
};
/** What a new transaction already says about its account, strongest first (accounts.rs `PurchaseContext`). */
export type PurchaseContext = {
  /** The transaction being edited: it keeps its account, whatever it is. */
  existing?: string;
  /** A restored draft's account. */
  draft?: string;
  /** An explicit register, widget, import or payment the form was opened for. */
  scope?: string;
  /** The account the last transaction of a Save & add another run used. */
  previous?: string;
};
/** What a new account's typed balance means: owed or a positive balance (its size), or signed as typed (accounts.rs). */
export type BalanceMode = "owed" | "positive" | "signed";

/** The engine answered at once, as tests have it (testSetup.ts); null for the engine through the bridge. */
let standIn: ((b: Budget, purchase?: PurchaseContext) => AccountsView) | null = null;
export function standInAccountView(view: typeof standIn) {
  standIn = view;
}

/** Only the parts of a context that say something, so `{}` and none read as one. */
const contextOf = (purchase?: PurchaseContext): PurchaseContext | undefined => {
  const given = Object.entries(purchase ?? {}).filter(([, id]) => !!id);
  return given.length ? (Object.fromEntries(given) as PurchaseContext) : undefined;
};

/**
 * The accounts as the engine reads them for this revision of the budget, with where a purchase in
 * `purchase` starts; undefined until it's in. One read per revision and context, shared by every
 * page that asks; while a new revision is read, the last one's answer is shown.
 */
export function useAccountView(budget: Budget | null | undefined, purchase?: PurchaseContext): AccountsView | undefined {
  const now = standIn;
  const context = contextOf(purchase);
  const page = usePageData<AccountsView>(
    "accountView",
    context ?? null,
    now || !budget ? null : (signal) => api.engineRead<AccountsView>(budget, "accountView", context ? { purchase: context } : {}, signal),
    [budget],
  );
  const key = JSON.stringify(context ?? null);
  const standing = useMemo(() => (now && budget ? now(budget, context) : undefined), [now, budget, key]);
  return standing ?? page.data;
}

/** The engine's reading of one account, when the view has it. */
export const accountIn = (view: AccountsView | undefined, id: string | null | undefined) =>
  id ? view?.accounts.find((a) => a.id === id) : undefined;
/** One of the 17 types, when it's one. */
export const typeIn = (view: AccountsView | undefined, type: string) => view?.types.find((t) => t.type === type);
