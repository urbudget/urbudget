import { id, type Account, type Budget, type Category } from "./types";
import { msg, t } from "./i18n";

/** Account types: cash and credit accounts, then tracking assets and liabilities. The type sets the
 * kind; the first two groups are named as the sidebar's sections are. */
export const ACCOUNT_TYPES: { group: string; kind: Account["kind"]; types: [string, string][] }[] = [
  {
    group: msg("Cash"),
    kind: "cash",
    types: [
      ["checking", msg("Checking")],
      ["savings", msg("Savings")],
      ["cash", msg("Cash")],
    ],
  },
  {
    group: msg("Credit"),
    kind: "credit",
    types: [
      ["creditCard", msg("Credit card")],
      ["lineOfCredit", msg("Line of credit")],
    ],
  },
  {
    group: msg("Tracking assets"),
    kind: "tracking",
    types: [
      ["investment", msg("Investment")],
      ["retirement", msg("Retirement")],
      ["property", msg("Property")],
      ["vehicle", msg("Vehicle")],
      ["receivable", msg("Receivable (money owed to you)")],
      ["otherAsset", msg("Other asset")],
    ],
  },
  {
    group: msg("Tracking liabilities"),
    kind: "tracking",
    types: [
      ["mortgage", msg("Mortgage")],
      ["autoLoan", msg("Auto loan")],
      ["studentLoan", msg("Student loan")],
      ["personalLoan", msg("Personal loan")],
      ["medicalDebt", msg("Medical debt")],
      ["otherDebt", msg("Other debt")],
    ],
  },
];
const LIABILITIES = new Set(["creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt"]);
/** Balance-sheet headings for each type: keys reports compare, so translate them with t() when shown. */
const SECTIONS: Record<string, string> = {
  checking: msg("Cash and bank"),
  savings: msg("Cash and bank"),
  cash: msg("Cash and bank"),
  investment: msg("Investments"),
  retirement: msg("Investments"),
  property: msg("Property"),
  vehicle: msg("Vehicles"),
  receivable: msg("Receivables"),
  otherAsset: msg("Other assets"),
  creditCard: msg("Credit cards"),
  lineOfCredit: msg("Lines of credit"),
  mortgage: msg("Mortgages"),
  autoLoan: msg("Loans"),
  studentLoan: msg("Loans"),
  personalLoan: msg("Loans"),
  medicalDebt: msg("Other debts"),
  otherDebt: msg("Other debts"),
};
export const kindForType = (type: string): Account["kind"] =>
  ACCOUNT_TYPES.find((g) => g.types.some(([t]) => t === type))?.kind ?? "tracking";
/** An account type's name, in the language in use. */
export const typeName = (type: string) =>
  t(ACCOUNT_TYPES.flatMap((g) => g.types).find(([key]) => key === type)?.[1] ?? type);
export const isLiability = (type: string) => LIABILITIES.has(type);
/** Debts tracked outside the budget (mortgages, loans): the types with loan details and a payoff planner. */
export const isLoanType = (type: string) => isLiability(type) && kindForType(type) === "tracking";
export const sectionOf = (type: string) => SECTIONS[type] ?? (isLiability(type) ? msg("Other debts") : msg("Other assets"));

/**
 * An account's type: the one chosen, else YNAB's imported type, else a guess from its kind
 * (tracking accounts by the sign of `balance`).
 */
export function accountType(a: Account, balance = a.openingBalance): string {
  if (a.accountType && SECTIONS[a.accountType]) return a.accountType;
  const imported = typeof a.source?.type === "string" ? a.source.type : "";
  if (imported === "otherLiability") return "otherDebt";
  if (SECTIONS[imported]) return imported;
  if (a.kind === "credit") return "creditCard";
  if (a.kind === "cash") return "checking";
  return balance < 0 ? "otherDebt" : "otherAsset";
}
/** A card's payment category: named after the card, in its own group, as in YNAB (setup.rs makes the same). */
export const cardPaymentCategory = (account: Pick<Account, "id" | "name">): Category => ({
  id: id(),
  name: account.name,
  group: "Credit Card Payments",
  target: 0,
  paymentAccountId: account.id,
});
/** Whether the account's balance counts toward net worth (tracking accounts can opt out). */
export const inNetWorth = (a: Account) => a.netWorth !== false;
/** A credit account's limit in cents, or undefined when it has none (or one that doesn't read). */
export const creditLimitOf = (a: Account) =>
  a.kind === "credit" && Number.isSafeInteger(a.creditLimit) && a.creditLimit! > 0 ? a.creditLimit : undefined;
/**
 * What's left to spend on a credit account with a limit: the limit plus its balance, which is
 * negative while money is owed. Negative once the balance is past the limit.
 */
export function creditLeft(a: Account, balance: number): number | undefined {
  const limit = creditLimitOf(a);
  return limit === undefined ? undefined : limit + balance;
}

// ---------- What an account is for (brief 02; accounts.rs is the reference) ----------

/** Whether the account's money is in the budget: cash or credit, unless set outside it. */
export const onBudget = (a: Account) => a.kind !== "tracking" && a.onBudget !== false;
/** Where the sidebar lists an account: Closed when archived, else by its stored kind. */
export type NavSection = "cash" | "credit" | "tracking" | "closed";
export const NAV_SECTIONS: { key: NavSection; name: string }[] = [
  { key: "cash", name: msg("Cash") },
  { key: "credit", name: msg("Credit") },
  { key: "tracking", name: msg("Tracking") },
  { key: "closed", name: msg("Closed") },
];
export const navSection = (a: Account): NavSection => (a.archived ? "closed" : a.kind);
/** An open account whose money is in the budget: where an ordinary purchase can start. */
export const purchaseEligible = (a: Account) => !a.archived && onBudget(a);
/** An account a card can be paid from: open, cash and in the budget. */
export const paymentSource = (a: Account) => purchaseEligible(a) && a.kind === "cash";
/** A card the payment shortcut can pay: open, credit, in the budget and with its payment category. */
export const cardDestination = (b: Pick<Budget, "categories">, a: Account) =>
  purchaseEligible(a) && a.kind === "credit" && b.categories.some((c) => c.paymentAccountId === a.id);
/** Whether the account has saved loan details. */
export const hasTerms = (b: Pick<Budget, "loans">, accountId: string) => (b.loans ?? []).some((l) => l.accountId === accountId);
/**
 * Whether the account offers loan details: a tracked debt of a loan type, or any account with
 * details saved already. An imported tracking card or line of credit has none, and a negative
 * balance alone never makes a loan.
 */
export const loanCapable = (b: Pick<Budget, "loans">, a: Account, balance?: number) =>
  hasTerms(b, a.id) || (a.kind === "tracking" && isLoanType(accountType(a, balance)));

/**
 * The saved account order with `id` moved next to `neighbour` (after it when `after`), changing
 * only the places its own section's accounts hold. Null when it isn't a move: another section, an
 * unknown account, itself, no change, or (with `shown`) a section whose order has changed since the
 * move began.
 */
export function moveWithinSection(accounts: Account[], id: string, neighbour: string, after: boolean, shown?: string[]): string[] | null {
  if (id === neighbour) return null;
  const moving = accounts.find((a) => a.id === id);
  const next = accounts.find((a) => a.id === neighbour);
  if (!moving || !next || navSection(moving) !== navSection(next)) return null;
  const home = navSection(moving);
  const slots = accounts.flatMap((a, i) => (navSection(a) === home ? [i] : []));
  const current = slots.map((i) => accounts[i].id);
  if (shown && (shown.length !== current.length || shown.some((x, i) => x !== current[i]))) return null;
  const order = current.filter((x) => x !== id);
  order.splice(order.indexOf(neighbour) + (after ? 1 : 0), 0, id);
  if (order.every((x, i) => x === current[i])) return null;
  const ids = accounts.map((a) => a.id);
  slots.forEach((slot, i) => (ids[slot] = order[i]));
  return ids;
}
/** `accounts` in the order `ids` gives (from moveWithinSection). */
export const inOrder = (accounts: Account[], ids: string[]) => ids.map((x) => accounts.find((a) => a.id === x)!);

/** What a new transaction already says about its account, strongest first. */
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
/**
 * The account an ordinary purchase starts in: the record's own, a valid draft's, an explicit
 * scope's, then the one Save & add another just used; with none of those, the first open budget
 * account as the sections show them, Cash then Credit. Undefined when none qualifies: the person
 * chooses or adds one. Tracking, closed and off-budget accounts are never chosen silently.
 */
export function purchaseAccount(accounts: Account[], context: PurchaseContext = {}): string | undefined {
  if (context.existing && accounts.some((a) => a.id === context.existing)) return context.existing;
  const open = (x?: string) => (x && accounts.some((a) => a.id === x && !a.archived) ? x : undefined);
  return (
    open(context.draft) ??
    open(context.scope) ??
    open(context.previous) ??
    (accounts.find((a) => a.kind === "cash" && purchaseEligible(a)) ?? accounts.find((a) => a.kind === "credit" && purchaseEligible(a)))?.id
  );
}

/** What a new account's typed balance means: owed or a positive balance (its size), or signed as typed. */
export type BalanceMode = "owed" | "positive" | "signed";
/** A new account's opening balance in signed cents: owed is below zero and a positive balance above, whatever the typed sign. */
export function signedOpening(entered: number, mode: BalanceMode): number {
  if (mode === "owed") return -Math.abs(entered) || 0;
  if (mode === "positive") return Math.abs(entered);
  return entered;
}

/**
 * Report filters' account groups, apart from the sidebar's sections: Budget (open accounts whose
 * money is in the budget), Tracking (open ones outside it) and Closed. Chosen by `id`, never by
 * the name shown.
 */
export type ReportGroupId = "budget" | "tracking" | "closed";
export const reportGroupOf = (a: Account): ReportGroupId => (a.archived ? "closed" : onBudget(a) ? "budget" : "tracking");

/** A card payment as the engine takes it (accounts.rs `CardPayment`). */
export type CardPaymentRequest = {
  id: string;
  cardId: string;
  fromId: string;
  /** Above zero. */
  amount: number;
  date: string;
  memo?: string;
  status?: "cleared" | "uncleared" | "reconciled";
  /** A payment dated after this waits as a scheduled one. */
  through?: string;
  revision?: string;
};
/** A new account as the engine takes it (accounts.rs `NewAccount`). */
export type NewAccountRequest = {
  id: string;
  name: string;
  accountType: string;
  balance: number;
  balanceMode: BalanceMode;
  note?: string | null;
  netWorth?: boolean;
  creditLimit?: number | null;
  paymentCategoryId?: string;
};
/** An account edit (accounts.rs `AccountUpdate`): fields left out stay; `creditLimit: null` takes it away. */
export type AccountUpdateRequest = {
  id: string;
  name?: string;
  accountType?: string;
  note?: string;
  netWorth?: boolean;
  archived?: boolean;
  openingBalance?: number;
  creditLimit?: number | null;
};
export type AccountUpdateImpact = {
  paymentCategory?: [string, string];
  paymentCategoryAdded: boolean;
  loanCapableBefore: boolean;
  loanCapableAfter: boolean;
  loanTerms: boolean;
  schedules: string[];
};
/** What the account form changed, as an edit for the engine: only what differs from `before`. */
export function accountChange(before: Account, after: Account): AccountUpdateRequest {
  const change: AccountUpdateRequest = { id: before.id };
  if (after.name !== before.name) change.name = after.name;
  if (after.accountType && after.accountType !== before.accountType) change.accountType = after.accountType;
  if ((after.note ?? "") !== (before.note ?? "")) change.note = after.note ?? "";
  if ((after.netWorth !== false) !== (before.netWorth !== false)) change.netWorth = after.netWorth !== false;
  if (after.archived !== before.archived) change.archived = after.archived;
  if (after.openingBalance !== before.openingBalance) change.openingBalance = after.openingBalance;
  if (after.kind === "credit" && (after.creditLimit ?? null) !== (before.creditLimit ?? null)) change.creditLimit = after.creditLimit ?? null;
  return change;
}
