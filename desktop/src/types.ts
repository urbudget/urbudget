import type { DepositReport } from "./deposits";
import { t } from "./i18n";

export type Status = "uncleared" | "cleared" | "reconciled";
export type Account = {
  id: string;
  name: string;
  kind: "cash" | "credit" | "tracking";
  onBudget?: boolean;
  /** Checking, mortgage, receivable… (see accounts.ts). */
  accountType?: string;
  /** False to leave a tracking account's balance out of net worth. */
  netWorth?: boolean;
  /** A credit account's limit in cents, positive; left out for none (the engine's `creditLeft` is what's left of it). */
  creditLimit?: number;
  note?: string | null;
  source?: Record<string, unknown>;
  openingBalance: number;
  archived: boolean;
  /** The SimpleFIN Bridge account this one syncs with (see BankSync.tsx). */
  simplefin?: SimpleFinLink;
  /** How this account's bank files read, kept when one is imported (bank_csv.rs). */
  fileImport?: BankFileSettings;
  /** F05: changes to its reconciled entries are reviewed first (reconciled.rs). Set with the
   * workflow action setReconciledProtection, never directly. */
  confirmReconciledChanges?: boolean;
};
/** Which of a CSV's columns hold what, by their header text. A column left out isn't read. */
export type BankColumns = {
  date?: string | null;
  payee?: string | null;
  memo?: string | null;
  /** One column for money in and out, negative for out. */
  amount?: string | null;
  outflow?: string | null;
  inflow?: string | null;
  /** An explicit destination account ID for a transfer. */
  transferAccountId?: string | null;
  /** The bank's own id for each transaction. */
  id?: string | null;
};
export type BankFileSettings = {
  /** Without them, the columns are found by their names. */
  columns?: BankColumns | null;
  dateFormat?: string | null;
  /** Someone confirmed that date order, for files whose dates don't settle it. */
  dateConfirmed?: boolean | null;
  flipSigns?: boolean | null;
  /** A workbook's sheet, by its name. */
  sheet?: string | null;
  /** The account in files with several, by its label. */
  source?: string | null;
};
export type SimpleFinLink = {
  /** The SimpleFIN account's id. */
  id: string;
  /** Its name and bank, to show before SimpleFIN has listed the accounts. */
  name?: string;
  org?: string;
  /** The first day the first sync brings in. */
  from: string;
  /** The day of the last sync imported; the next starts a week before it. */
  lastSync?: string;
  /** For a bank that sends a card's purchases as money in. */
  flipSigns?: boolean;
};
export type Category = {
  id: string;
  name: string;
  group: string;
  target: number;
  paymentAccountId?: string | null;
  hidden?: boolean;
  note?: string | null;
  goal?: Record<string, unknown> | null;
  /** How the Forecast counts the target (forecastTreatment.ts); absent is Automatic. */
  forecastTreatment?: "everyday" | "setAside";
  /** The target from later months (Request 59), sorted by `from`; read with targetChanges.ts. */
  targetChanges?: TargetChange[];
  /** The months its target is snoozed in, besides the one its goal keeps (snooze.rs). */
  targetSnoozes?: Record<string, boolean>;
  source?: Record<string, unknown>;
};
/**
 * A category's target from a later month (Request 59): `target` and `goal` mean what the
 * category's own do, and apply from `from` ("YYYY-MM") until the next change. No `goal` is a plain
 * amount each month.
 */
/** A target from a later month on. `purchase`: what a raise saves up for, which the plan spends by
 * the end of its month (the engine's target_changes.rs `PURCHASE`); null takes it away. */
export type TargetChange = { from: string; target: number; goal?: Record<string, unknown> | null; purchase?: { amount: number; month: string } | null };
export type Split = {
  transferAccountId?: string | null;
  transferStatus?: Status;
  transferSource?: Record<string, unknown> | null;
  categoryId: string | null;
  /** Left without a category on purpose, so its money goes to or comes from Unassigned. Spending
   * with no category and without this needs one (uncategorized.ts). */
  unassigned?: boolean;
  amount: number;
  id?: string;
  memo?: string | null;
  payee?: string | null;
  source?: Record<string, unknown>;
  /** The expense this line pays back, by its id: money that came back for it (reimbursements.ts). */
  reimburses?: string | null;
  /** True for money recorded as a new reimbursement, false for an existing deposit. */
  reimbursementDeposit?: boolean;
  /** Optional detail under the line's category: a `Subcategory` id. Read it with
   * `subcategoryIndex` (categories.ts); one that doesn't resolve counts as the parent's own. */
  subcategoryId?: string | null;
};
/** Optional detail under an ordinary category (subcategories.rs). Money stays the parent's. */
export type Subcategory = {
  /** `sc-` and an opaque id for new ones; older ones are read as they are. */
  id: string;
  /** The parent, which never changes. */
  categoryId: string;
  name: string;
  /** Kept on past lines and schedules, but not offered for new ones. */
  archived?: boolean;
};
export type Transaction = {
  id: string;
  date: string;
  accountId: string;
  payee: string;
  memo: string;
  amount: number;
  status: Status;
  splits: Split[];
  transferAccountId: string | null;
  transferStatus: Status | null;
  flag?: string | null;
  approved?: boolean;
  /** The payee as the bank file wrote it, kept when the payee rules rename it. */
  importedPayee?: string;
  /**
   * When it was added (ISO-8601 UTC with milliseconds), which orders transactions on the same
   * date (order.ts). Rust sets it once, when it's entered, imported or copied; edits keep it.
   * Ones from before the app kept it, and YNAB's, have none.
   */
  createdAt?: string;
  /**
   * Written from a broker's values (investments.rs): the account's starting value, a month's
   * market change, or a month's money moved at the broker that the budget doesn't have yet.
   */
  investment?: "start" | "change" | "moved";
  // An import's own copy of the transaction (`source`) stays with Rust: the window never gets it.
  /** Derived by Rust so edits retain imported future entries in the ledger. */
  hasImportSource?: boolean;
  /** An imported opening entry; only excluded while its original payee/category role is kept. */
  startingBalance?: boolean;
  transferSource?: Record<string, unknown> | null;
};
export type Schedule = {
  id: string;
  nextDate: string | null;
  anchorDate: string;
  frequency: string;
  paused: boolean;
  transaction: Transaction;
};
export type LoanTerms = {
  rateHistory?: { month: string; annualRateMilliPercent: number }[];
  accountId: string;
  categoryId: string;
  annualRateBasisPoints: number;
  monthlyPayment: number;
  monthlyFees: number;
};
export type LoanProjection = {
  months: number;
  totalInterest: number;
  totalFees: number;
  /** What paying it off costs in all (loans.rs): what's owed at the start, plus every payment's interest and fees. */
  totalCost: number;
  payoffDate: string;
  schedule: {
    date: string;
    payment: number;
    interest: number;
    fees: number;
    principal: number;
    balance: number;
  }[];
};
export type ImportResult = {
  reviewId?: string | null;
  /** Changes made both here and in YNAB. `about` and `field` name them in words. */
  conflicts?: {
    path: string;
    local: unknown;
    remote: unknown;
    about?: string | null;
    field?: string | null;
    /** Each side in words, where the raw value is a record or a list of split lines. */
    localText?: string | null;
    remoteText?: string | null;
  }[];
  snapshot: Snapshot;
  elapsedMs: number;
  backup: string | null;
  incremental: boolean;
  unchanged: boolean;
  /** Totals that came out different from YNAB's; with `reviewId`, the import waits until they're accepted. */
  differences?: ImportDifference[];
  /** The saved token this import remembered. */
  savedToken?: string | null;
};
/** A total that came out different from YNAB's when importing (cents). */
export type ImportDifference = {
  kind: "account" | "category" | "readyToAssign";
  account?: string;
  category?: string;
  month?: string;
  /** balance, cleared_balance or uncleared_balance; budgeted, activity or balance for a category. */
  field?: string;
  expected: number;
  actual: number;
};
/** One YNAB import, as the import form asks for it: a pasted token, or a saved one by id. */
export type YnabImportRequest = {
  token: string;
  planId: string;
  replace: boolean;
  /** Remember the pasted token. */
  remember?: boolean;
  savedToken?: string;
  /** The names of the plans the token reads, which a saved token is named by. */
  tokenLabel?: string;
};
/** A YNAB token kept on this device. Its value never leaves Rust. */
export type SavedYnabToken = { id: string; label: string; hint: string; savedAt: string; lastUsed: string | null };
/** A plan a YNAB token can read, as the import form offers it. */
export type YnabPlan = { id: string; name: string; lastModifiedOn: string | null };
/** A change to a month's assignments, as the month's recent changes and each category's moves list it. */
export type MoneyMove = {
  at: string;
  month: string;
  description: string;
  /** How it came about. Entries made before moves were itemised have no kind or changes. */
  kind?: "assign" | "move" | "quickAssign" | "merge";
  /** The quick-assign option, or the merged (deleted) category's name. */
  detail?: string;
  /** What it did to each category's Assigned (minor units). */
  changes?: { categoryId: string; amount: number }[];
};
/** One month (and category, for underfunded amounts) where the import differs from YNAB's screen.
 * Amounts are minor units, age of money is days; null is nothing shown. */
export type YnabScreenDifference = { month: string; category?: string; expected: number | null; actual: number | null };
/** Something an investment account holds, as its broker reported it. */
export type Holding = {
  symbol: string;
  name: string;
  /** The broker's asset category (STK, FUND, BOND, OPT). */
  kind: string;
  currency: string;
  /** As the broker wrote them: shown, never calculated with. */
  quantity: string;
  price: string;
  /** In the budget's currency, in cents. */
  value: number;
  cost: number | null;
  gain: number | null;
  exchange?: string;
};
/** One investment account's holdings (investments.rs), in the budget's `investments`. */
export type Holdings = {
  accountId: string;
  /** Where they come from: "ibkr". */
  source: string;
  /** The account at the broker (U1234567). */
  sourceAccount: string;
  /** The day the holdings and prices are from. */
  asOf: string;
  /** The broker account's own currency, and one unit of it in the budget's on `asOf`. */
  currency: string;
  rate: string;
  manualRate?: string;
  /** The account's value in the budget's currency, in cents. */
  total: number;
  positions: Holding[];
  cash: { currency: string; amount: string; value: number }[];
  /** Value that is neither a position nor cash: dividends and interest accrued but not paid. */
  other?: number;
  /** The account's value at the end of each day, oldest first. */
  values: [string, number][];
  /**
   * Money put in (positive) or taken out on each day it happened, as the broker recorded it.
   * Left out of holdings brought in before UrBudget kept it; the engine then reads it from the
   * budget's own transfers (investment_stats.rs `flows_of`).
   */
  flows?: [string, number][];
  /** The days among `flows` that are an estimate: the value jumped with nothing listed to explain it. */
  estimated?: string[];
  /** What it earned and was charged month by month: received is positive, paid negative. */
  income?: { month: string; dividends?: number; interest?: number; tax?: number; fees?: number; other?: number }[];
  /** Commissions on trades over a statement's period. */
  commissions?: { from: string; to: string; amount: number };
  syncedAt: string;
  /** Sections the broker's statement left out. */
  missing?: string[];
  /** What it held at the end of each month it was brought in during, one entry a month, oldest first. */
  snapshots?: HoldingsSnapshot[];
};
/** What an investment account held at a month's end: its kinds (keys as `kindGroup` names them), cash and accrued income. */
export type HoldingsSnapshot = {
  month: string;
  asOf: string;
  total: number;
  byKind: Record<string, number>;
  cash: number;
  other: number;
  cost: number | null;
  unrealised: number | null;
};
/** A day and an amount on it. */
type DayAmount = { date: string; amount: number };
/** A holding named for a fact about it, with the share or return that makes it one. */
type NamedRate = { name: string; rate: number };
/**
 * Everything an investment account's page shows, as the engine works it out
 * (investment_stats.rs `page`). Amounts are cents in the budget's currency; rates and shares are
 * fractions; a figure that can't be known is null.
 */
export type HoldingsPage = {
  accountId: string;
  source: string;
  sourceAccount: string;
  asOf: string;
  total: number;
  /**
   * Every valued day, the value on it, and the gain since the first of them: a period's running
   * gain is this from its `first` day on, less the figure on that day.
   */
  days: string[];
  values: number[];
  gains: number[];
  /** "1m", "3m", "ytd", "1y" and "all", in that order; empty before the account was ever valued. */
  periods: {
    period: string;
    /** Where the period starts among `days`. */
    first: number;
    from: string;
    to: string;
    start: number;
    end: number;
    /** Money put in less money taken out after `from`, and what the value changed by beyond it. */
    put: number;
    gain: number;
    /** The gain as a share of the money at work (Modified Dietz); null with nothing at work. */
    rate: number | null;
    /** The running gain over its days (`days` from `first` on): 0 on the first, `gain` on the last. */
    gains: number[];
    /** Its ups and downs, when it has more than two valued days. */
    swings: {
      best: DayAmount | null;
      worst: DayAmount | null;
      /** The days it ended up, among the days it moved at all. */
      up: number;
      moved: number;
      /** The furthest the gain fell back from a high, and that as a share of the high. */
      drop: { amount: number; from: string; to: string; rate: number | null } | null;
    } | null;
  }[];
  /** The last valued day's change beyond money put in that day, and the day it's measured from. */
  dayChange: { amount: number; since: string } | null;
  /** The last twelve months the account was valued in, each with its gain. */
  monthly: { month: string; gain: number }[];
  totals: {
    /** What the positions cost and have gained, over the ones the broker gives a cost for. */
    cost: number | null;
    unrealised: number | null;
    unrealisedRate: number | null;
    cash: number;
    /** By kind (the engine's group names, "Cash", "Accrued") and by currency, largest first. */
    byInstrument?: PortfolioPart[];
    byKind: PortfolioPart[];
    byCurrency: PortfolioPart[];
  };
  holdings: {
    key?: string;
    cost?: number | null;
    symbol: string;
    /** Its name, or its symbol when the source gives none. */
    name: string;
    /** What a group of its kind is called, and one of them ("Stocks", "Stock"). */
    group: string;
    one: string;
    /** What it is, more exactly ("ETF", "Call option"): an English key; left out by older engines. */
    instrument?: string;
    currency: string;
    /** What it is worth in its own currency, as the source wrote it; null when unknown. */
    amount?: string | null;
    /** As the broker wrote them: shown, never calculated with. */
    quantity: string;
    price: string;
    value: number;
    gain: number | null;
    /** Its gain as a share of what it cost, and its value as a share of the account. */
    rate: number | null;
    share: number | null;
  }[];
  cash: { currency: string; amount: string; value: number; share: number | null }[];
  /** Dividends and interest earned but not yet paid, when enough to show; else 0. */
  accrued: number;
  /** The largest single line among holdings, cash and accrued: what the share bars are drawn against. */
  largest: number;
  /** The parts above zero added up, which shares are of; cash's and accrued income's shares of it, null when nothing is above zero (accrued's also when there is none). */
  positive: number;
  cashShare: number | null;
  accruedShare: number | null;
  /** The "all" period's gain; null until the account was valued on two days. */
  gain: number | null;
  biggest: NamedRate | null;
  /** The holdings that gained most and least against their cost, when two or more have one. */
  best: NamedRate | null;
  worst: NamedRate | null;
  /** What it earned and was charged over the twelve months to its prices' month, by kind. */
  earned: {
    from: string;
    to: string;
    dividends: number;
    interest: number;
    tax: number;
    fees: number;
    other: number;
    commissions: { from: string; to: string; amount: number } | null;
    /** Dividends and interest; fees, tax and the statement's commissions (negative when paid); each as a share of the account's value, null when that isn't above 0 or the amount is 0. */
    income: number;
    costs: number;
    incomeShare: number | null;
    costsShare: number | null;
  } | null;
  /** The days counted as money moved on an estimate, with what was counted. */
  estimated: DayAmount[];
  /** Sections the broker's statement left out, by the name the broker shows. */
  missing: string[];
};
/**
 * A named part of a whole, and its share of the positive parts' total (0.31 is 31%). A currency's
 * part also has what it comes to in that currency, as a decimal; null when some of it isn't known.
 */
/** `parentShare`: a type's share of its kind (`parent`), where both are above zero. */
export type PortfolioPart = { parent?: string; parentShare?: number; positive: number; negative: number; key: string; value: number; share: number; amount?: string | null };
/** Cash in one currency: as the source wrote it in that currency, and its value in the budget's. */
export type CashAmount = { currency: string; amount: string; value: number };
/**
 * What an account's balance was made of at a month's end: its holdings by kind, cash, accrued
 * income, and `rest`, what the balance has moved since those prices. They add up to the balance.
 */
export type PortfolioParts = {
  funds?: boolean;
  coverage?: string;
  moved?: number;
  month: string;
  asOf: string;
  byKind: { key: string; value: number }[];
  cash: number;
  accrued: number;
  rest: number;
};
/** One account in the investments report. */
export type PortfolioAccount = {
  accountId: string;
  source: string;
  sourceAccount: string;
  asOf: string;
  /** Its first valued day: its value then counts as money put in. */
  joined: string;
  start: number;
  end: number;
  put: number;
  gain: number;
  rate: number | null;
  /** Days whose jump in value was counted as money moved, with nothing listed to explain it. */
  /** Gains realised on its trades in the range; null where its trades aren't known. */
  realised: number | null;
  estimatedDays: number;
  missing: string[];
  /** Valued only when it is updated, so a gain lands in the month of the next update. */
  sparse: boolean;
  /** The balance's parts just before the range and at its end; null where what it held then isn't kept. */
  startParts: PortfolioParts | null;
  endParts: PortfolioParts | null;
  /** Today's cash by currency; left out by older engines. */
  cash?: CashAmount[];
};
/** A holding as all the accounts hold it together. */
export type PortfolioHolding = {
  /** One row per account that holds it; `rate` its gain as a share of its cost, `share` its value as a share of the positive total. */
  byAccount?: {accountId: string; asOf: string; amount: string | null; currency: string; value: number; cost: number | null; gain: number | null; rate: number | null; share: number}[];
  key: string;
  symbol: string;
  name: string;
  /** Its kind's heading ("Stocks") and what one of it is ("Stock"). */
  group: string;
  one: string;
  /** What it is, more exactly ("ETF", "Call option"): an English key; left out by older engines. */
  instrument?: string;
  currency: string;
  /** What it is worth in its own currency, as a decimal; null when not every account holding it says. */
  amount?: string | null;
  value: number;
  cost: number | null;
  gain: number | null;
  rate: number | null;
  share: number;
  accounts: string[];
};
/**
 * The investment accounts together (investment_stats.rs `portfolio`): how they did over a range
 * of months, what they hold today, and what they earned and were charged. Amounts are cents in
 * the budget's currency; rates and shares are fractions; a figure that can't be known is null.
 */
export type Portfolio = {
  /** The term deposits' own report for the same months, with what they come to beside the brokerage accounts. */
  termDeposits?: DepositReport & { combined: { brokerAccounts: number; brokerBalance: number; balance: number; brokerNetIncome: number; netIncome: number } };
  from: string;
  to: string;
  total: { start: number; end: number; put: number; gain: number; rate: number | null; yearly: number | null; days: number; realised: number | null };
  /**
   * One row per month of the range; `byAccount` lists an account from the month it joins.
   * `start` is the value before the month, `putIn` the money put in by its end (the range's
   * start and every month's `put` so far) and `cumulativeGain` every month's gain so far.
   */
  months: { month: string; rate?: number | null; split?: Partial<Record<string, { start: number; put: number; gain: number }>>; value: number; gain: number; put: number; realised: number | null; byAccount: Partial<Record<string, number>>; start: number; putIn: number; cumulativeGain: number }[];
  accounts: PortfolioAccount[];
  /** Today's positions across the accounts, whatever the range. */
  allocation: {
    net: number;
    /** The accounts' balance, and that less `net` (`balance − net`). */
    balance: number;
    difference: number;
    balanceOn?: string;
    latest?: string;
    /** Each account's statement, ledger and moved figures, and `ledger − statement − moved`. */
    reconcile: { accountId: string; asOf: string; statement: number; ledger: number; moved: number; difference: number }[];
    positiveTotal: number;
    margin?: number;
    shortValue?: number;
    valueOnly?: number;
    components?: {accountId: string; holdingKey: string | null; kind: string; instrument: string; currency: string; source: string; value: number}[];
    asOf: string;
    total: number;
    count: number;
    cash: number;
    accrued: number;
    cost: number | null;
    unrealised: number | null;
    unrealisedRate: number | null;
    largestShare: number | null;
    topFiveShare: number | null;
    byInstrument?: PortfolioPart[];
    byKind: PortfolioPart[];
    byAccount: PortfolioPart[];
    byCurrency: PortfolioPart[];
    /** `byKind` as the reports show it: "Holdings" and "Other holdings" as one "Other investments"; largest `positive` first. */
    kinds: PortfolioPart[];
    /** Cash's parts above zero as a share of `positiveTotal`; null when nothing is above zero. */
    cashShare: number | null;
  };
  /** Merged across accounts, largest first. */
  holdings: PortfolioHolding[];
  income: {
    /**
     * `commissions` are the month's commissions on trades, null where they aren't known by month;
     * `earned` its dividends and interest, `costs` its tax, fees and commissions, `net` all of it with `other`.
     */
    months: { month: string; dividends: number; interest: number; tax: number; fees: number; other: number; commissions: number | null; earned: number; costs: number; net: number }[];
    /** Dividends in the range by holding, largest first; `value` is today's where it is still held. */
    untied?: number;
    byHolding: { payments?: {accountId: string; month: string; dividends: number; tax: number}[]; key: string; symbol: string; name: string; dividends: number; tax: number; value: number | null; yield: number | null;
      /** The same by month, where it paid anything. */
      byMonth: { month: string; dividends: number; tax: number; yield: number | null }[] }[];
    /**
     * The same over the range by account: one row for each of `reporting`, in its order.
     * `commissions` are its trades' in the range: by month where known, else its statement's
     * total, else null. `costs` and `net` leave a statement's one figure out, as the totals' do.
     */
    byAccount: { months: Portfolio["income"]["months"]; incomeReported?: boolean; untied?: number; accountId: string; dividends: number; interest: number; tax: number; fees: number; other: number; commissions: number | null; earned: number; costs: number; net: number }[];
    dividends: number;
    interest: number;
    tax: number;
    fees: number;
    other: number;
    /** Dividends and interest over the average value of the accounts that report income. */
    yield: number | null;
    /** Commissions over a statement's period, for the accounts whose commissions aren't known by month. */
    commissions: { accountId: string; from: string; to: string; amount: number }[];
    /**
     * The months' commissions added up, null when no month lists any; dividends and interest;
     * tax, fees and those commissions (a statement's one figure is left out); and all with `other`.
     */
    commissionsByMonth: number | null;
    earned: number;
    costs: number;
    net: number;
    /** The accounts with any income rows, and the rest. */
    reporting: string[];
    silent: string[];
  };
  /** Open investment or retirement accounts that nothing fills. */
  unfilled: string[];
};
/** A set of categories a new budget can start with (budget_templates.rs), in the language in use. */
export type BudgetTemplate = {
  id: string;
  name: string;
  description: string;
  /** The groups and how many categories, ready to show; the description when there are none. */
  summary: string;
  groups: { name: string; categories: string[] }[];
};
export type Budget = {
  /** The bank names payees go by (see bankNames.ts). */
  payeeRules?: {
    id: string;
    match: string;
    payee: string;
    categoryId: string | null;
    subcategoryId?: string | null;
  }[];
  /** Subcategories in their saved order (subcategories.rs). */
  subcategories?: Subcategory[];
  moneyMoves?: MoneyMove[];
  categoryOrder?: string[];
  groupOrder?: string[];
  schedules?: Schedule[];
  loans?: LoanTerms[];
  /** What brokers report each investment account holds (investments.rs), one entry per account. */
  investments?: Holdings[];
  /** Each savings account's rates and recorded interest, by the account's id (the engine's own, savings/). */
  savingsPlans?: { id: string; terms?: unknown[] }[];
  schemaVersion: number;
  ynabPlanId?: string;
  importedAt?: string;
  /** "ynabFiles" when the budget came from YNAB's export files rather than its API. */
  importedFrom?: string;
  importAudit?: {
    source?: string;
    accountChecks: number;
    categoryMonthChecks: number;
    monthChecks: number;
    accountDifferences: unknown[];
    categoryDifferences: unknown[];
    readyToAssignDifferences: unknown[];
    /** Differences the person chose to import with. */
    acceptedDifferences?: ImportDifference[];
    /** Differences from what YNAB's screens show. They don't stop an import; older imports lack them. */
    shownReadyToAssignDifferences?: YnabScreenDifference[];
    ageOfMoneyDifferences?: YnabScreenDifference[];
    underfundedDifferences?: YnabScreenDifference[];
  };
  importCounts?: {
    sourceTransactions: number;
    transferPairs: number;
    localTransactions: number;
    splits: number;
  };
  sourceExport?: unknown;
  /** Known payees. `categoryId` is a default category for new transactions ("__rta" for Ready to Assign). */
  payees?: { id: string; name: string; categoryId?: string | null; subcategoryId?: string | null }[];
  ynabMonths?: { month: string; note: string }[];
  /** Set on the sample budget the welcome screen opens; `from` is the budget it was opened from. */
  sample?: { from?: string };
  /** The income expected each month (minor units), set beside the month's targets in the budget
   * page. YNAB's API doesn't export its expected income, so imports leave it unset. */
  expectedIncome?: number;
  /** Expected income that changes from a later month on, sorted by month (the engine's ahead.rs
   * `setExpectedIncome`): a month with no pay is 0; a bonus month is a pair, there and back. */
  expectedIncomeChanges?: { from: string; amount: number }[];
  /** Everyday spending a month the Forecast assumes, when typed there (the engine's ahead.rs). */
  forecastEveryday?: number;
  /** The day of the month income arrives, chosen on the Forecast. */
  payday?: number;
  /** This budget's names for the flag colors ("red": "Reimburse"); a color without one goes by its color. */
  flagNames?: Record<string, string>;
  /** Short notes the assistant keeps for this budget and is sent with every message; absent when there are none. */
  assistantNotes?: string[];
  name: string;
  currency: string;
  numberFormat?: import("./format").NumberFormat;
  dateFormat?: import("./format").DateFormat;
  accounts: Account[];
  categories: Category[];
  transactions: Transaction[];
  assignments: { month: string; categoryId: string; amount: number }[];
};
export type DatabaseStatus = {
  token: string;
  savedAt: string;
  databasePath: string;
};
export type Snapshot = DatabaseStatus & { budget: Budget };
export type Summary = {
  monthFunding: {
    required: number; funded: number; targets: number; met: number; needed: number;
    overspent: number; overspentCount: number; extra: number; extraCount: number; monthTargets: number;
    /** How much of what the targets ask is funded, rounded down; 100 when they ask nothing. */
    percent: number;
    /** The income expected this month (the month's own, else the budget's); null when none is set. */
    expectedIncome: number | null;
    /** Expected income less the month's targets, below zero when they ask for more; null without expected income. */
    leftAfterTargets: number | null;
  };
  readyToAssign: number;
  futureAssigned: number;
  futureReadyToAssign: number;
  futureShortfalls: { month: string; amount: number }[];
  assigned: number;
  activity: number;
  available: number;
  income: number;
  depositTransfers?: number;
  depositIncome?: number;
  /** Spending this month with no category (negative): overspending, as YNAB's Uncategorized row.
   * Its cash comes out of Ready to Assign the month after. */
  uncategorized: number;
  /** Of that, what cards spent beyond their own cash: debt, like credit overspending. */
  uncategorizedCredit: number;
  netWorth: number;
  accounts: {
    id: string;
    balance: number;
    cleared: number;
    clearedThroughToday?: number;
    uncleared: number;
    /** A credit account's credit left (its limit plus its balance, below zero over the limit); null without a limit. */
    creditLeft: number | null;
  }[];
  categories: {
    id: string;
    assigned: number;
    activity: number;
    available: number;
    carried: number;
    creditOverspending: number;
    needed: number;
    removableSurplus: number;
    targetFundingRequired: number;
    targetFundingFunded: number;
    /** Whole active period, separate from this month's funding requirement. */
    targetProgress?: number;
    targetPeriod?: { funded: number; total: number };
    availableIndicator: "none" | "cash" | "credit" | "scheduled" | "snoozed" | "payment" | "progress" | "met";
    /** What the target asks for this month before carryover and this month's assignment. */
    monthTarget: number;
    /** When this month's target funding is due: every month on this day ("by the 31st"), or a
     * date in this month ("by October 1st"). Absent when it's needed over the month. */
    targetDue?: { date: string; monthly: boolean };
    upcoming: number;
    /** In a later month than today's: what earlier months' bills, not entered yet, will still take
     * of the money it carries in. Counted with `upcoming`. */
    earlierScheduled?: number;
    /** A linked loan goal's target, which its stored amount (0) can't say (funding.rs). */
    effectiveTarget?: EffectiveTarget;
    /** The month's target when it comes from a change (Request 59): read it with effectiveTarget.ts's forMonth. */
    targetChange?: TargetChange;
    targetVersions?: TargetChange[];
    /** The Available pill's state (domain.rs CategoryStatus). */
    status: "credit" | "negative" | "underfunded" | "positive" | "zero";
    /** An undated balance target's amount still to save beyond this month; 0 otherwise, or while snoozed. */
    eventually: number;
    /** What the row still needs this month, overspending included: max(0, needed, −available). */
    stillNeeded: number;
    /** What scheduled payments still to come take beyond Available: "scheduled, not covered". */
    scheduledGap: number;
    /** The month's target is snoozed: a linked loan goal's while nothing it protects is left
     * uncovered, another target's when it asks for an amount and its snooze is in this month. */
    snoozed?: boolean;
    /** What its Snooze button does (snooze.rs): the month's target, or a loan plan's optional extra,
     * can be snoozed, or is and that can be ended. Absent for neither, and in a month gone by. */
    snooze?: "can" | "on";
    /** While it's snoozed, the month it asks again. */
    snoozedUntil?: string;
    /** The month's target asks for something: an amount, or a linked loan goal. */
    hasTarget: boolean;
    /** How many of the month's money moves changed its Assigned. */
    moveCount: number;
    /** One of them moved money between it and another category, which the row marks. */
    moved: boolean;
    /** Its target in words (funding/row_words.rs); none for overspending, which `status` words. */
    targetLine?: TargetLine;
  }[];
  /** What every category carried in from the month before, hidden ones too. */
  carried: number;
  /** Available with the spending that still needs a category (`available + uncategorized`). */
  availableWithUncategorized: number;
  /** Activity with the spending that still needs a category (`activity + uncategorized`). */
  activityWithUncategorized: number;
  /** Each group's totals over its categories that aren't hidden, in Budget's group order; a last
   * entry marked `hidden` (its name empty) totals the hidden categories, when there are any. */
  groups: { name: string; hidden: boolean; assigned: number; activity: number; available: number }[];
  /** The Accounts sections' totals, over accounts in net worth; closed ones on their own. */
  accountTotals: { cash: number; credit: number; tracking: number; closed: number };
};
/**
 * A row's target in words (domain.rs `TargetLine`): what's needed and by when, an undated balance's
 * rest, what it holds beyond its target, or how a funded target stands. `text` is in the engine's
 * language with `{amount}` (cents in `amount`) and `{date}` (an ISO day in `date`) left for the app's
 * own formats; a monthly due day is written in already.
 */
export type TargetLine = {
  kind: "needed" | "eventually" | "moreThanNeeded" | "onTrack" | "funded" | "fullySpent";
  text: string;
  amount?: number;
  date?: string;
};
/** Part of a linked goal's queue: an earlier unpaid minimum, this month's minimum, a scheduled extra or the plan's unscheduled extra. */
export type FundingPart = "arrears" | "required" | "scheduledExtra" | "extra";
/** A linked loan goal's month (crates/urbudget-core/src/funding.rs EffectiveTarget). */
export type EffectiveTarget = {
  kind: "loan";
  /** This month's installments, capped at payoff, kept after payment. */
  amount: number;
  loanIds: string[];
  active: boolean;
  snoozed: boolean;
  edit: "plan";
  /** Paid toward this month's installments. With `required`, `scheduledExtra` and `unscheduledExtra`, the parts of `amount`. */
  paid: number;
  /** Earlier months' unpaid minimums, asked for on top of `amount`. */
  arrears: number;
  required: number;
  scheduledExtra: number;
  unscheduledExtra: number;
  /** Earlier months' still-open scheduled transfers beyond their minimums, also on top of `amount`. */
  earlierScheduledExtra: number;
  otherScheduled: number;
  /** A later month: what its money holds for earlier months, the first of their due dates, and what's free. */
  heldForEarlier: number;
  heldUntil?: string;
  free: number;
  unmetRequired: number;
  unmetOptional: number;
  overdue: boolean;
  queue: { loanAccountId: string; dueDate: string; part: FundingPart; amount: number; reserved: number }[];
  loans: { loanAccountId: string; dueDate?: string; cost: number; paid: number; open: number; reserved: number; paidOff: boolean }[];
  /** Only for the month asked for. */
  removableSurplus?: number;
  review?: "membership" | "unavailable";
  incomplete?: boolean;
};
export const id = () => crypto.randomUUID();
export const today = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
/**
 * Whether `t` is a scheduled transaction rather than one in the register: dated after today,
 * not yet cleared on any side, and not from a bank file (which says when it happened). It
 * waits in Scheduled and is entered on its date; schedule_future in schedules.rs draws the
 * same line for transactions saved before.
 */
export const scheduledAhead = (t: Transaction) =>
  t.date > today() &&
  !t.hasImportSource &&
  !("source" in t) &&
  !t.id.startsWith("scheduled:") &&
  !t.id.startsWith("loan-interest:") &&
  !t.id.startsWith("loan-charge:") &&
  !("loanCharge" in t) && !("loanInterest" in t && t.loanInterest === true) &&
  !t.splits.some((s) => "loanCharge" in s) &&
  t.status === "uncleared" &&
  (t.transferStatus ?? "uncleared") === "uncleared" &&
  t.splits.every((s) => !s.transferAccountId || (s.transferStatus ?? "uncleared") === "uncleared") &&
  !("bankImportIds" in t);
export const parseMoney = (text: string): number => {
  const cleaned = text.trim().replace(/,/g, "");
  if (!/^-?\d+(\.\d{0,2})?$/.test(cleaned))
    throw new Error(t("Enter an amount with at most two decimal places."));
  const [whole, decimal = ""] = cleaned.replace("-", "").split(".");
  const amount =
    (Number(whole) * 100 + Number(decimal.padEnd(2, "0"))) *
    (cleaned.startsWith("-") ? -1 : 1);
  if (!Number.isSafeInteger(amount) || Math.abs(amount) > 1_000_000_000_000)
    throw new Error(t("Amount is too large."));
  return amount;
};
