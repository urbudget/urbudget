// Savings and certificates of deposit as the engine reports them (urbudget-core deposits/ and
// savings/): facts in cents and ISO dates, which the pages here and in Reports put into words.
import { engineRead } from "./bridge";
import { activeFormat, formatDate, money, shiftMonth } from "./format";
import { formatCount, ltr, t, tn } from "./i18n";
import { today, type Budget } from "./types";
import { usePageData, warmPage, type WarmOptions } from "./ui";
import { isSavingsAccount } from "./accounts";
import { supportsDeposits } from "./budgetFeatures";

/** How a certificate changes; `payout` is profit paid before it matures. */
export type DepositMode =
  | "open" | "existing" | "edit" | "payout" | "partial" | "redeem" | "renewPrincipal" | "renewAll" | "batch"
  | "link" | "unlink" | "includeBudget" | "excludeBudget";
export type SavingsMode = "configure" | "credit" | "goal" | "removeRate" | "unlinkGoal" | "unlinkCredit";
/** What a form is opened for: the certificate, category or dated entry, and a bank entry it settles. */
export type FormRequest = { accountId: string; id?: string; categoryId?: string; match?: string } & (
  | { command: "termDeposit"; mode: DepositMode }
  | { command: "savings"; mode: SavingsMode }
);

type DepositPlan = "review" | "redeem" | "renewPrincipal" | "renewAll";
export type Certificate = {
  id: string; accountId: string; bank: string; start: string; maturity: string; principal: number;
  /** What the bank calls it, and what it's called where it stands on its own ("Certificate 0007"). */
  reference: string; name: string;
  destination: string; profitDestination?: string; plan: DepositPlan; interval: number;
  /** Its rate a year in millionths: 41250 is 4.125%. (`rate` is the same to the nearest basis point.) */
  ratePpm: number | null;
  onBudget: boolean; closed: string | null; outstanding: number; estimatedProfit: number | null;
  /** Profit recorded less fees. */
  earned: number;
  /** Through its term, 0 to 100, and the days to its maturity (below zero once past). */
  progress: number; daysLeft: number;
  /** Its first payment not recorded; `actions` is what settles it once the day has come. */
  next: { date: string; principal: number; profit: number; cash: number; maturity: boolean; due: boolean; soon: boolean; unknown: boolean; actions: DepositMode[] } | null;
  links?: { id: string; amount: number; name: string | null }[];
};
export type Receipt = { accountId: string; name: string | null; amount: number; income: number };
export type Upcoming = { id: string; accountId: string; bank: string; reference: string; name: string; date: string; receipts: Receipt[]; principal: number; profit: number; cash: number; renewing: number; unknown: boolean; due: boolean; maturity: boolean; plan: DepositPlan };
export type DepositMonth = { month: string; balance: number; placed: number; returned: number; retained: number; distributed: number; earned: number; fees: number; gain: number };
export type DepositReport = {
  today: string; from: string; to: string;
  totals: { opening: number; placed: number; returned: number; distributed: number; retained: number; fees: number; earned: number; closing: number; gain: number; otherChange: number; balance: number; principal: number; difference: number; onBudgetPrincipal: number; offBudgetPrincipal: number };
  /** `gain` is what its certificates earned over the months, less their fees; `certificates` how many are open today. */
  allocation: { accountId: string; name: string; balance: number; gain: number; certificates: number; principal: number; difference: number; archived: boolean; onBudget: boolean }[];
  months: DepositMonth[];
  upcoming: Upcoming[];
  activity: { date: string; accountId: string; id: string; reference: string; name: string; mode: DepositMode; receivingAccount?: string | null; principal: number; profit: number; fee: number }[];
  certificates: Certificate[];
  /** Bank entries that look like a certificate's, on one account's own page. */
  matches: { transactionId: string; accountId: string; payee: string; date: string; amount: number; actions: { mode: DepositMode; id?: string; reference?: string }[] }[];
};
export type RateTerms = {
  /** The day it takes effect. */
  id: string;
  /** Millionths: 42000 is 4.2%. */
  ratePpm: number;
  /** Months between payments: 1, 3, 6 or 12. */
  frequency: number;
  destination: string;
};
type SavingsTotals = { balance: number; opening: number; closing: number; growth: number; netContributions: number; average: number; retained: number; distributed: number; earned: number; yieldPercent: number | null; linked: number };
export type SavingsGoal = { accountId: string; account: string; categoryId: string; category: string; available: number; target: number | null; remaining: number | null; progress: number | null };
export type SavingsReport = {
  balancesOnly: boolean;
  today: string; from: string; to: string; through: string;
  /** The forecast couldn't cover everything. */
  incomplete: boolean;
  combined: { liquid: number; locked: number; onBudgetPrincipal: number; offBudgetPrincipal: number; depositBalance: number; unallocated: number; balance: number; growth: number; netEarnings: number; projectedInterest: number };
  savings: SavingsTotals;
  accounts: (SavingsTotals & { accountId: string; name: string; archived: boolean; terms: RateTerms[]; current: RateTerms | null; history?: { id: string; date: string; amount: number; destination: string; transactionId: string }[] })[];
  credits: { accountId: string; name: string; id: string; date: string; amount: number; destination: string }[];
  goals: SavingsGoal[];
  months: { month: string; liquid: number; locked: number; combined: number; growth: number; interest: number; depositGain: number; netEarnings: number }[];
  estimates: { accountId: string; date: string; destination: string; amount: number }[];
  deposits: DepositReport;
};
export type LiquidityReport = {
  today: string; through: string; liquid: number; locked: number; linked: number; unlinked: number;
  categories: { categoryId: string; name: string; available: number; locked: number; accessible: number; fundingGap: number }[];
  nextMaturity: string | null; nextName: string | null; nextReceipt: string | null;
  incomplete?: boolean; forecastError?: string;
  /** From the forecast; missing when it couldn't be worked out. */
  /** The least cash gets to, with or without usual spending; and once that's below zero, how much is missing and from which day. */
  lowest?: { amount: number; date: string }; gap?: { amount: number; date: string } | null;
  /** A balance a day from today: with what's scheduled or entered alone, and with what the forecast assumes. */
  known?: number[]; line?: number[];
};

type Filter = { from: string; to: string; accountIds: string[] };
/** The twelve months through this one: what an account's own page looks back over. */
const lastYear = (accountId: string) => ({ accountId, from: shiftMonth(today().slice(0, 7), -11), to: today().slice(0, 7) });
const reading = <T,>(budget: Budget, method: string, params: Record<string, unknown>) => {
  const scope = { ...params, today: today() };
  return [method, JSON.stringify(scope), (signal: AbortSignal) => engineRead<T>(budget, method, scope, signal), [budget]] as const;
};
const useReport = <T,>(budget: Budget, method: string, params: Record<string, unknown>, on = true) => {
  const [name, scope, load, deps] = reading<T>(budget, method, params);
  return usePageData<T>(name, scope, on ? load : null, deps);
};
/** Only what these reports are of, in one order: they have no categories, and the same request reads as the same scope. */
const only = ({ from, to, accountIds }: Filter): Filter => ({ from, to, accountIds });
export const useDepositReport = (budget: Budget, filter: Filter) => useReport<DepositReport>(budget, "termDepositReport", only(filter));
export const useDepositAccount = (budget: Budget, accountId: string) => useReport<DepositReport>(budget, "termDepositReport", lastYear(accountId));
export const useSavingsReport = (budget: Budget, filter: Filter, on = true) => useReport<SavingsReport>(budget, "savingsReport", only(filter), on);
/** Works the savings report and Liquidity out ahead (Reports' warmReports). */
export const warmSavingsReport = (budget: Budget, filter: Filter, options?: WarmOptions) =>
  warmPage(...reading<SavingsReport>(budget, "savingsReport", only(filter)), options);
export const warmLiquidity = (budget: Budget, options?: WarmOptions) => warmPage(...reading<LiquidityReport>(budget, "liquidityReport", {}), options);
export const useSavingsAccount = (budget: Budget, accountId: string) => useReport<SavingsReport>(budget, "savingsReport", lastYear(accountId));
/** Works the savings and term deposit accounts' own pages out ahead (the App shell), the first few. */
export const warmDepositAccounts = (budget: Budget, options?: WarmOptions) =>
  budget.accounts
    .filter((a) => !a.archived && (a.accountType === "termDeposit" || (supportsDeposits(budget) && isSavingsAccount(a))))
    .slice(0, 8)
    .map((a) => warmPage(...reading(budget, a.accountType === "termDeposit" ? "termDepositReport" : "savingsReport", lastYear(a.id)), options));
/** Whether certificates back the budget, so part of its money is locked. */
export const backsBudget = (budget: Budget) => budget.accounts.some((a) => a.accountType === "termDeposit" && a.onBudget === true);
export const useLiquidity = (budget: Budget) => useReport<LiquidityReport>(budget, "liquidityReport", {});
/** When cash runs short while certificates hold some of it: by how much, and from which day. */
export const shortfall = (gap: NonNullable<LiquidityReport["gap"]>) =>
  t("Cash could run {amount} short from {date}", { amount: money(gap.amount), date: formatDate(gap.date) });

/** A percentage with two decimals, and up to `most` when the rate has them ("4.25%", "4.1375%"). */
const rate = (value: number, most: number) =>
  ltr(`${value.toFixed(most).replace(/(\.\d\d\d*?)0+$/, "$1").replace(".", activeFormat().number.decimal)}%`);
export const savingsRate = (ppm: number) => rate(ppm / 10_000, 4);
export const yieldText = (percent: number | null) => (percent === null ? "—" : rate(percent, 2));
/** How far a day ahead is: "3 days left", "Today". */
export const daysText = (days: number) => (days > 0 ? tn(days, "{count} day left", "{count} days left", { count: formatCount(days) }) : t("Today"));
/** Where a certificate stands: matured, a payment that's due, or how far its last day is. */
export const certificateStanding = (c: Certificate) =>
  c.next?.due ? (c.next.maturity ? t("Matured") : t("Payment due")) : daysText(c.daysLeft);
/** What happens to a certificate when it matures, and where its money goes then. */
export const outcomeText = (c: Certificate, into: string): { what: string; note?: string } =>
  c.plan === "redeem" ? { what: t("Cash out"), note: into && t("Into {account}", { account: into }) }
    : c.plan === "renewPrincipal" ? { what: t("Renew"), note: t("Profit paid out") }
      : c.plan === "renewAll" ? { what: t("Renew"), note: t("With the profit") }
        : { what: t("Decide then") };
/** How often interest is paid. */
export const frequencyText = (months: number) =>
  months === 3 ? t("Every three months") : months === 6 ? t("Twice a year") : months === 12 ? t("Yearly") : t("Monthly");
/** A recorded step in a certificate's life. */
export const stepText = (mode: DepositMode) =>
  mode === "open" || mode === "existing" ? t("Opened")
    : mode === "payout" ? t("Profit paid")
      : mode === "partial" ? t("Partial withdrawal")
        : mode === "redeem" ? t("Cashed out")
          : t("Renewed");
export const accountName = (budget: Budget, id: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
/** Principal not linked to a category yet, on a certificate that backs the budget. */
export const unlinked = (c: Certificate) => c.outstanding - (c.links ?? []).reduce((n, l) => n + l.amount, 0);
