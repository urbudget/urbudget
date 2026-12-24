import type { Account } from "./types";
import type { BalanceMode } from "./accountView";
import { msg, t } from "./i18n";

export const isSavingsAccount = (a: Account) => a.kind === "cash" && a.onBudget !== false && (a.accountType || a.source?.type) === "savings";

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
      ["termDeposit", msg("Term deposits")],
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
/** An account type's name, in the language in use. */
export const typeName = (type: string) =>
  t(ACCOUNT_TYPES.flatMap((g) => g.types).find(([key]) => key === type)?.[1] ?? type);

/** Whether the account's balance counts toward net worth (tracking accounts can opt out). */
export const inNetWorth = (a: Account) => a.netWorth !== false;
/** A credit account's limit in cents, or undefined when it has none (or one that doesn't read). */
export const creditLimitOf = (a: Account) =>
  a.kind === "credit" && Number.isSafeInteger(a.creditLimit) && a.creditLimit! > 0 ? a.creditLimit : undefined;

// ---------- What an account is for (brief 02; accounts.rs is the reference) ----------

/** Whether the account's money is in the budget: cash or credit, unless set outside it. */
export const onBudget = (a: Account) => a.kind === "tracking"
  ? a.accountType === "termDeposit" && a.onBudget === true
  : a.onBudget !== false;

/**
 * Report filters' account groups, apart from the sidebar's sections: Budget (open accounts whose
 * money is in the budget), Tracking (open ones outside it) and Closed. Chosen by `id`, never by
 * the name shown. The engine's `accountView` `reportGroup` (accounts.rs `report_group`), which the
 * phones read, kept here for the window's synchronous filters and checked against it
 * (engineParity.test.ts).
 */
export type ReportGroupId = "budget" | "tracking" | "closed";
export const reportGroupOf = (a: Account): ReportGroupId => (a.archived ? "closed" : onBudget(a) ? "budget" : "tracking");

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
  /** What `openingBalance` means, as for a new account; left out, signed as given. */
  balanceMode?: BalanceMode;
};
export type AccountUpdateImpact = {
  depositImpact?: string;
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
