import { createContext, useContext } from "react";
import { loanCapable } from "./accounts";
import { activeFormat } from "./format";
import { parseMoney, type Account, type Budget, type LoanTerms } from "./types";
import { msg, t } from "./i18n";
/** How often a schedule repeats, in English; show with t(). */
export const frequencies: Record<string, string> = {
  never: msg("Once"),
  daily: msg("Daily"),
  weekly: msg("Weekly"),
  everyOtherWeek: msg("Every other week"),
  twiceAMonth: msg("Twice a month"),
  every4Weeks: msg("Every four weeks"),
  monthly: msg("Monthly"),
  everyOtherMonth: msg("Every other month"),
  every3Months: msg("Every three months"),
  every4Months: msg("Every four months"),
  twiceAYear: msg("Twice a year"),
  yearly: msg("Yearly"),
  everyOtherYear: msg("Every other year"),
};

/*
 * Loans. A debt account's details (rate, payment, fees or escrow, payment category and dated
 * rate changes) live in `budget.loans`, one entry per account id; the account form edits them
 * (LoanDetails.tsx). The register shows where the loan stands (LoanHeader.tsx) and opens the
 * payoff planner (LoanPlanner.tsx) and its plan (LoanPlanForm.tsx). Every figure is the engine's
 * quote for today (loanQuote.ts: loan_reads.rs and loan_views.rs); nothing is worked out here.
 */

/** An account's saved loan details. */
export const loanTerms = (b: Pick<Budget, "loans">, accountId: string) =>
  b.loans?.find((t) => t.accountId === accountId);

/** Whether an account has loan details to show or add: a tracking debt, or any account with them saved. */
export const hasLoan = (b: Pick<Budget, "loans">, a: Account, balance?: number) => loanCapable(b, a, balance);

/** What's still owed on a loan account, from its balance. */
export const owedOn = (balance: number) => Math.max(0, -balance);

/** The annual rate in effect in a month (YYYY-MM), in thousandths of a percent, as loans.rs reads it. */
export function rateIn(t: LoanTerms, month: string) {
  const dated = (t.rateHistory ?? [])
    .filter((r) => r.month <= month)
    .sort((a, b) => b.month.localeCompare(a.month))[0];
  return dated ? dated.annualRateMilliPercent : t.annualRateBasisPoints * 10;
}
/** Thousandths of a percent as "5.25%". */
export const percent = (milli: number) => `${Number((milli / 1000).toFixed(3))}%`;

/** A rate as typed, with the budget's decimal mark ("5,25"), as written the usual way ("5.25"). */
const pointed = (text: string) => {
  const typed = text.trim().replace("%", "");
  return activeFormat().number.decimal === "," ? typed.replace(",", ".") : typed;
};
/** Basis points as someone would type the rate: "5.25", or "5,25" with a comma decimal mark. */
export const rateText = (basisPoints: number) => String(basisPoints / 100).replace(".", activeFormat().number.decimal);
/** A typed annual rate ("5.25") in basis points; two decimals at most, from 0 to 1,000%. */
export function parseRate(text: string) {
  let n: number;
  try {
    n = parseMoney(pointed(text));
  } catch {
    throw new Error(t("Enter the interest rate as a percentage, like 5.25."));
  }
  if (n < 0 || n > 100000) throw new Error(t("The interest rate must be from 0 to 1,000%."));
  return n;
}
/** A dated rate change ("5.125") in thousandths of a percent. */
export function parseRateChange(text: string) {
  const typed = pointed(text);
  if (!/^\d+(\.\d{1,3})?$/.test(typed)) throw new Error(t("Enter a rate with up to three decimals."));
  const [whole, fraction = ""] = typed.split(".");
  const n = Number(whole) * 1000 + Number(fraction.padEnd(3, "0"));
  if (n > 1000000) throw new Error(t("Rate must be between 0 and 1,000%."));
  return n;
}

/** What a loan's header, the inspector and the account menu can open. App provides them. */
export type LoanActions = {
  /** Records a payment to the loan (LoanPayment.tsx). */
  record: (a: Account) => void;
  /** Opens the account's register with its payoff planner. */
  plan: (a: Account) => void;
  /** Edits the account at its loan details. */
  details: (a: Account) => void;
  /** Opens the planner at the loan's payoff plan, to set it up or change it (brief 06). */
  setup?: (a: Account) => void;
  /** Runs a typed loan write (loan_writes.rs) with brief 01's review, then says `done` with Undo. */
  change?: (method: string, params: Record<string, unknown>, done: string) => Promise<void>;
  /** Compares paying several debts from one monthly amount (LoanCompare.tsx). */
  compare?: () => void;
  /** Reviews a planned loan payment's lines: costs split out, or combined back (LoanReshape.tsx). */
  reshape?: (transactionId: string, loanAccountId: string) => void;
  /** Splits a lender's charge that says no month into one installment's statement (LoanStatement). */
  statement?: (transactionId: string, loanAccountId: string) => void;
  /** Skips a plan's scheduled transfer that a payment already made stands in for. */
  skipOccurrence?: (scheduleId: string, scheduledDate: string) => Promise<void>;
  /** Runs several typed loan writes as one change (one review, one Undo), then says `done`. */
  writes?: (writes: { method: string; params: Record<string, unknown> }[], done: string) => Promise<void>;
  /** Removing a planned loan's estimated charge: asks first, and waives it when it's still needed. */
  removeEstimate?: (transactionId: string, loanAccountId: string) => void;
};
export const LoanActionsContext = createContext<LoanActions | null>(null);
export const useLoanActions = () => useContext(LoanActionsContext);
