import { msg, t } from "../i18n";
import { kindName } from "../holdings";
import type { Portfolio } from "../types";

// The balance sheet's sections, by the keys the engine gives them (reports/balance_sheet.rs), with
// what each is called. The kinds of holding keep the engine's names. The last section on each side
// holds accounts on the other side of zero from their type.
const NAMES: Record<string, string> = {
  cash: msg("Cash and bank"),
  brokerCash: msg("Cash at brokers"),
  accruedIncome: msg("Accrued income"),
  "Other investments": msg("Other investments"),
  property: msg("Property"),
  vehicles: msg("Vehicles"),
  receivables: msg("Receivables"),
  termDeposits: msg("Term deposits"),
  otherAssets: msg("Other assets"),
  inCredit: msg("Accounts in credit"),
  creditCards: msg("Credit cards"),
  linesOfCredit: msg("Lines of credit"),
  mortgages: msg("Mortgages"),
  loans: msg("Loans"),
  otherDebts: msg("Other debts"),
  overdrawn: msg("Overdrawn accounts"),
};
/** A section's name in the language in use. */
export const sectionName = (key: string) => (key in NAMES ? t(NAMES[key]) : kindName(key));

/**
 * A line of the statement (the `balanceSheet` read): a whole account, or one part of an investment
 * account (the holdings of a kind, its cash, its accrued income, what its balance has moved since
 * its prices, dated `asOf`, or what it has borrowed from its broker). Debts read as what's owed.
 * `start` is null where what the account held then isn't known.
 */
export type SheetLine = {
  key: string;
  accountId: string;
  section: string;
  part: "whole" | "kind" | "cash" | "accrued" | "rest" | "margin";
  asOf: string | null;
  start: number | null;
  end: number;
};
export type SectionTotal = { section: string; start: number | null; end: number };
type Span = { start: number; end: number };
/** How many months of the budget's spending its own cash covers: in tenths and whole months. */
export type Coverage = { tenths: number; months: number; moreThanTenYears: boolean };
/**
 * What you own and owe at the start and end of a report's range, as the engine works it out
 * (reports/balance_sheet.rs): the lines, the sections with a line in the statement's order, and
 * the totals, which come from the accounts' balances, so spreading an account never moves them.
 */
export type BalanceSheet = {
  from: string;
  to: string;
  assets: SheetLine[];
  debts: SheetLine[];
  /** Accounts left out of net worth, whole, in neither total. */
  apart: SheetLine[];
  sections: { assets: SectionTotal[]; debts: SectionTotal[] };
  /** Each account with an asset line, in their order: its balance plus what it owed its broker at the
   * start, what its lines come to at the end, and the change (balance_sheet.rs `by_account`). */
  byAccount: { accountId: string; start: number; end: number; change: number }[];
  totals: { assets: Span; debts: Span; netWorth: Span };
  /** Accounts whose start isn't known by part, and ones with holdings that couldn't be split. */
  startUnknown: string[];
  unsplit: string[];
  /** Accounts whose Stocks and Funds starts can't be told apart. */
  mixed: string[];
  /** What stocks and funds did together, where that is all that can be compared. */
  stocksAndFunds: number | null;
  /** An account is on the other side of zero from its type. */
  crossed: boolean;
  /** The cash on hand, by where it is; `showBroker`, whether broker cash is a row of its own. */
  cash: { liquid: number; budget: number; broker: number; other: number; showBroker: boolean; covered: Coverage | null };
  /** How the accounts with holdings changed; null when none here has holdings. */
  investments: {
    start: number;
    put: number;
    gain: number;
    end: number;
    /** Accounts first valued in the range, whose value then counts as money put in. */
    firstTracked: { accountId: string; joined: string }[];
    /** Their own balances' change on the statement, and how far that is from `put + gain`. */
    balances: number;
    difference: number;
  } | null;
  /** For a range that ends this month: the holdings (`portfolio.holdings` keys) a section lists in place of its accounts' lines of a kind. */
  held: Record<string, string[]>;
  /** The investments report over the accounts here with holdings. */
  portfolio: Portfolio | null;
};
