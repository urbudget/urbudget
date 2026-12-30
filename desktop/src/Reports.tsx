import { supportsDeposits } from "./budgetFeatures";
import { PageHelpButton } from "./Guide";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  ChartPie,
  ChartSpline,
  ChevronDown,
  Download,
  EyeOff,
  Landmark,
  PiggyBank,
  Scale,
  SlidersHorizontal,
  Telescope,
  TrendingUp,
  X,
  type LucideIcon,
} from "lucide-react";
import { api, engineRead, type ReportFilter } from "./bridge";
import { errorText, money, shiftMonth } from "./format";
import { UNCATEGORIZED_CATEGORY } from "./accounting";
import { NEEDS_CATEGORY } from "./uncategorized";
import { groupNames } from "./categories";
import { HeaderSlot, PageHidden, PageProgress, Popover, Steady, Tabs, useBack, usePageData, useToast, warmPage, type WarmOptions } from "./ui";
import { today, type Budget } from "./types";
import { isSavingsAccount, reportGroupOf } from "./accounts";
import type { RegisterFilter } from "./Register";
import { NOTHING_OPEN, OTHER, SERIES, ReportRoom, firstDay, fmt, groupLabel, lastDay, type Figure, type ReportData, type Scope } from "./reports/shared";
import { TransactionsDialog, type LineQuery } from "./reports/TransactionsDialog";
import { currentSelector, hasDetail, useExportSubcategories, type SubcategoryRequest } from "./reports/subcategoryBreakdown";
import { hasSubcategories } from "./reports/Subcategories";
import { ByCategory, ByPayee, OverTime, SpendingCalendar } from "./reports/Spending";
import { CashFlow, IncomeBreakdown, IncomeExpense } from "./reports/Income";
import { AgeOfMoney, BalanceSheet, Balances, NetWorth, useBalanceSheet, warmBalanceSheet } from "./reports/Wealth";
import { Forecast } from "./reports/Forecast";
import { backsBudget, warmLiquidity, warmSavingsReport } from "./deposits";
import { Liquidity } from "./Liquidity";
import { DepositsPart, DepositsReport, SavingsDeposits } from "./reports/SavingsDeposits";
import { Investing, type InvestmentsReport } from "./reports/Investing";
import { Overview, warmOverviewCards } from "./reports/Overview";
import { holdingAccounts, warmPortfolio } from "./reports/portfolio";
import { chosen, hiddenIn, useHidden } from "./reports/filters";
import { MonthStrip, PeriodBar } from "./reports/PeriodBar";
import { customPeriod, defaultPeriod, period as periodOf, showsStrip, stepPeriod, stripWindow, type Period } from "./reports/period";
import { msg, t, tn, tnc, useLanguage } from "./i18n";
import "./reports.css";

// Reports, each answering one question. A report's views are the report bodies that answer
// it in different ways; the switch under its title chooses among them.

/** A report body: one of a report's views. */
type ViewId =
  | "categories"
  | "payees"
  | "trends"
  | "calendar"
  | "incomeExpense"
  | "sources"
  | "cashflow"
  | "networth"
  | "balances"
  | "balance"
  | "savingsDeposits"
  | "liquidity"
  | "deposits"
  | "performance"
  | "allocation"
  | "earnings"
  | "forecast"
  | "age";
export type ReportKey = "spending" | "income" | "networth" | "balance" | "investments" | "savingsDeposits" | "forecast";
/** Where Reports is: on the overview, or in a report. */
type Place = "overview" | ReportKey;
type ViewInfo = {
  id: ViewId;
  /** Its name on the report's switch. */
  label: string;
  blurb: string;
  /** The Categories filter applies. */
  categories?: boolean;
  /** It reads its own figures, so the shared report isn't asked for. */
  own?: boolean;
  /** It has no months to choose: it looks ahead from today, or at today alone. */
  dateless?: boolean;
  /** It's of the whole budget, so nothing is left out of it, and there's no file of it. */
  whole?: boolean;
};
type ReportInfo = {
  id: ReportKey;
  /** The report's name: its tab, its card and its page heading. */
  label: string;
  /** The question it answers, under its name. */
  question: string;
  icon: LucideIcon;
  /** The first is the one it opens on. */
  views: ViewInfo[];
};
// Names, questions and blurbs are translated when shown.
const REPORTS: ReportInfo[] = [
  {
    id: "spending",
    label: msg("Spending"),
    question: msg("Where did my money go?"),
    icon: ChartPie,
    views: [
      {
        id: "categories",
        label: msg("Categories"),
        blurb: msg("Where your money went, by group and category, and how last month compares."),
        categories: true,
      },
      { id: "payees", label: msg("Payees"), blurb: msg("Who you pay most, and how often."), categories: true },
      { id: "trends", label: msg("Over Time"), blurb: msg("Spending month by month, by group or in total."), categories: true },
      {
        id: "calendar",
        label: msg("Calendar"),
        blurb: msg("Spending day by day: busy days, quiet days and weekdays."),
        categories: true,
      },
    ],
  },
  {
    id: "income",
    label: msg("Income"),
    question: msg("Am I spending less than I earn?"),
    icon: Scale,
    views: [
      {
        id: "incomeExpense",
        label: msg("Income vs. Spending"),
        blurb: msg("Income, spending and the surplus left in your budget."),
        categories: true,
      },
      { id: "sources", label: msg("Sources"), blurb: msg("Where your income comes from, and how steady it is.") },
      {
        id: "cashflow",
        label: msg("Cash Flow"),
        blurb: msg("Account movements across your budget boundary, including credit purchases."),
        categories: true,
      },
    ],
  },
  {
    id: "networth",
    label: msg("Net Worth"),
    question: msg("What am I worth, and why did it change?"),
    icon: TrendingUp,
    views: [
      { id: "networth", label: msg("Over Time"), blurb: msg("What you own minus what you owe, month by month.") },
      { id: "balances", label: msg("By Account"), blurb: msg("Each account's balance at the end of every month.") },
    ],
  },
  {
    id: "balance",
    label: msg("Balance Sheet"),
    question: msg("What do I own and owe?"),
    icon: Landmark,
    views: [{ id: "balance", label: msg("Balance Sheet"), blurb: msg("Assets and debts by type, with the ratios that matter.") }],
  },
  {
    id: "investments",
    label: msg("Investments"),
    question: msg("How are my investments doing?"),
    icon: ChartSpline,
    views: [
      {
        id: "performance",
        label: msg("Performance"),
        blurb: msg("How your investments did: their value, what you put in, and what they gained."),
        own: true,
      },
      {
        id: "allocation",
        label: msg("Allocation"),
        blurb: msg("What your investments are in today, across all your accounts."),
        own: true,
        dateless: true,
      },
      {
        id: "earnings",
        label: msg("Income & Fees"),
        blurb: msg("Dividends and interest earned, and the tax and fees paid."),
        own: true,
      },
    ],
  },
  {
    id: "savingsDeposits",
    label: msg("Savings & Deposits"),
    question: msg("How are my savings doing?"),
    icon: PiggyBank,
    views: [
      { id: "savingsDeposits", label: msg("Balances"), blurb: msg("Available balances, term deposits and earnings."), own: true },
      {
        id: "liquidity",
        label: msg("Liquidity"),
        blurb: msg("What your whole budget can spend today, and what's locked in certificates."),
        own: true,
        dateless: true,
        whole: true,
      },
    ],
  },
  {
    id: "forecast",
    label: msg("Forecast"),
    question: msg("What's coming up?"),
    icon: Telescope,
    views: [
      {
        id: "forecast",
        label: msg("Projected Balances"),
        blurb: msg("Where your cash and card balances are heading, from what's scheduled."),
        own: true,
        dateless: true,
      },
      { id: "age", label: msg("Cash Age"), blurb: msg("How long money waits in your accounts before you spend it.") },
    ],
  },
];
/** Where the person was in Reports, as a view's id or "overview", for as long as the app runs. */
const PLACE_KEY = "lb:reports:place";
/** The view last used in each report. */
const VIEWS_KEY = "lb:reports:views";
// Before reports had views, each view was a report of its own: the last one opened and the last
// in each group were remembered by their ids, which are the views' ids but for the income sources.
const OLD_VIEW_KEY = "lb:reports:view",
  OLD_GROUP_VIEWS_KEY = "lb:reports:groupViews";
const OLD_IDS: Record<string, ViewId> = { income: "sources" };
type Views = Partial<Record<ReportKey, ViewId>>;

/**
 * The report an id names, and the view when it names one: a report's own id, a view's, or with
 * `old` the id of a report from before reports had views.
 */
export function placeOf(id: unknown, old = false): { report: ReportKey; view?: ViewId } | null {
  if (typeof id !== "string") return null;
  if (id === "deposits") return { report: "investments", view: "deposits" };
  const report = old ? undefined : REPORTS.find((r) => r.id === id);
  if (report) return { report: report.id };
  const view = (old && OLD_IDS[id]) || id;
  const owner = REPORTS.find((r) => r.views.some((v) => v.id === view));
  return owner ? { report: owner.id, view: view as ViewId } : null;
}

/** The remembered view of each report; the first time, from what was remembered before reports had views. */
function loadViews(): Views {
  const views: Views = {};
  const keep = (ids: unknown[], old: boolean) => {
    for (const id of ids) {
      const at = placeOf(id, old);
      if (at?.view) views[at.report] = at.view;
    }
  };
  try {
    const saved = localStorage.getItem(VIEWS_KEY);
    if (saved) keep(Object.values(JSON.parse(saved) ?? {}), false);
    else {
      keep([...Object.values(JSON.parse(localStorage.getItem(OLD_GROUP_VIEWS_KEY) ?? "{}") ?? {}), localStorage.getItem(OLD_VIEW_KEY)], true);
      localStorage.setItem(VIEWS_KEY, JSON.stringify(views));
      localStorage.removeItem(OLD_VIEW_KEY);
      localStorage.removeItem(OLD_GROUP_VIEWS_KEY);
    }
  } catch {
    // No storage, or nothing that reads: every report opens on its first view.
  }
  return views;
}

type FilterGroup = { name: string; items: { id: string; label: string }[] };

/** A report's figures for `filter`, as Reports keeps them (usePageData): by the filter, of the budget as it stands. */
const FIGURES = "reports";
// With today, the calendar's days end on it and its month, still going, isn't compared (figures.rs).
const readFigures = (budget: Budget, key: string) => (signal: AbortSignal) =>
  engineRead<ReportData>(budget, "reports", { ...JSON.parse(key), today: today() }, signal);

/** The accounts reports can cover, in their groups, before the groups' names are put in the language in use. */
function accountGroupsOf(budget: Budget, investing: boolean, forecasting: boolean, held: Set<string>) {
  // By budget membership (accounts.ts), not the sidebar's sections: an account set outside the
  // budget is with Tracking, and the forecast keeps the Budget group by its id.
  return ([
    { id: "budget", name: msg("Budget") },
    { id: "tracking", name: msg("Tracking") },
    { id: "closed", name: msg("Closed") },
  ] as const)
    .map((g) => ({ ...g, items: budget.accounts.filter((a) => reportGroupOf(a) === g.id && (!forecasting || a.accountType !== "termDeposit")) }))
    // The forecast is of budget accounts, and the investment views of accounts with holdings.
    .map((g) => ({ ...g, items: g.items.filter((a) => !investing || held.has(a.id)) }))
    .filter((g) => g.items.length && (!forecasting || g.id === "budget"));
}

/** What each kind of report is of: accounts with holdings, certificates, and savings with them. */
const accountsHeld = (budget: Budget) => new Set(holdingAccounts(budget).map((a) => a.id));
const depositAccounts = (budget: Budget) => new Set(budget.accounts.filter((a) => a.accountType === "termDeposit").map((a) => a.id));
const savingsAccounts = (budget: Budget) => new Set([...depositAccounts(budget), ...budget.accounts.filter(isSavingsAccount).map((a) => a.id)]);
/** The accounts a report's view can cover, in their groups. */
function groupsFor(budget: Budget, report?: ReportKey, view?: ViewId) {
  const savings = report === "savingsDeposits";
  const of = savings ? savingsAccounts(budget) : view === "deposits" ? depositAccounts(budget) : new Set([...accountsHeld(budget), ...depositAccounts(budget)]);
  return accountGroupsOf(budget, report === "investments" || savings, view === "forecast", of);
}

/**
 * Groups that can hold spending, in budget order, with spending that has no category as a group of
 * its own: the engine's key for it (`__uncategorized`), never its name, so a group someone named
 * "Needs a category" stays apart from it. `groupLabel` says what a group reads as.
 */
function spendingGroupsOf(budget: Budget) {
  return [...groupNames(budget).filter((g) => budget.categories.some((c) => c.group === g && !c.paymentAccountId)), UNCATEGORIZED_CATEGORY];
}
const withUncategorized = (budget: Budget, needsCategory: string): Budget["categories"] => [
  ...budget.categories,
  { id: UNCATEGORIZED_CATEGORY, name: needsCategory, group: UNCATEGORIZED_CATEGORY, target: 0 },
];
const categoryIdsOf = (budget: Budget, needsCategory: string) => {
  const all = withUncategorized(budget, needsCategory);
  return spendingGroupsOf(budget).flatMap((g) => all.filter((c) => c.group === g && !c.paymentAccountId).map((c) => c.id));
};

/**
 * Works Reports out ahead (App, once the window settles), so it opens on its figures and so does
 * each report from its tab: the overview's, then those every report opens on, under what the
 * budget's reports leave out and with the budget's `month` (or the months `picked`). Returns what
 * stops it.
 */
export function warmReports(budget: Budget, budgetId: string, month: string, options?: WarmOptions, picked?: Period | null): () => void {
  const hidden = hiddenIn(budgetId);
  const thisMonth = today().slice(0, 7);
  const accounts = (report?: ReportKey, view?: ViewId) =>
    [...chosen(hidden.accounts, groupsFor(budget, report, view).flatMap((g) => g.items.map((a) => a.id)))];
  const all = accounts();
  const categories = [...chosen(hidden.categories, categoryIdsOf(budget, t(NEEDS_CATEGORY)))];
  const months = ({ from, to }: { from: string; to: string }) => ({ from, to });
  // Where the strip of months is over a report it opens on one month, under its twelve; else on twelve.
  const one = months(picked ?? defaultPeriod(month, thisMonth, true)),
    year = months(picked ?? defaultPeriod(month, thisMonth, false));
  const figures = [
    { from: shiftMonth(thisMonth, -5), to: thisMonth, categoryIds: categories },
    { ...one, categoryIds: categories },
    { ...stripWindow(one.from, one.to, thisMonth), categoryIds: categories },
    { ...year, categoryIds: categories },
    { ...year, categoryIds: [] },
  ].map(({ from, to, categoryIds }) => JSON.stringify({ from, to, accountIds: all, categoryIds } satisfies ReportFilter));
  const [overview, ...others] = [...new Set(figures)].map((key) => () => warmPage(FIGURES, key, readFigures(budget, key), [budget], options));
  const saved = savingsAccounts(budget).size > 0;
  const stops = [
    overview(),
    ...warmOverviewCards(budget, hidden, options),
    ...others.map((warm) => warm()),
    warmBalanceSheet(budget, { ...year, accountIds: all }, options),
    ...(accountsHeld(budget).size || depositAccounts(budget).size ? [warmPortfolio(budget, { ...year, accountIds: accounts("investments") }, options)] : []),
    ...(saved ? [warmSavingsReport(budget, { ...year, accountIds: accounts("savingsDeposits") }, options)] : []),
    ...(saved && locks(budget) ? [warmLiquidity(budget, options)] : []),
  ];
  return () => stops.forEach((stop) => stop());
}
/** Certificates back the budget, so there's a Liquidity report. */
const locks = (budget: Budget) => supportsDeposits(budget) && backsBudget(budget);

/**
 * The one control for which accounts and categories the reports cover. Its label says what is in
 * force ("All accounts · 3 categories"), and it opens the two filters to change them. The months
 * are beside it on the page (PeriodBar).
 */
function Filters({ label, narrowed, children }: { label: string; narrowed: boolean; children: ReactNode }) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        ref={button}
        className={`secondary filter-button report-filters${narrowed ? " active" : ""}`}
        aria-expanded={open}
        aria-label={`${t("Filters")}: ${label}`}
        onClick={() => setOpen(!open)}
      >
        <SlidersHorizontal size={15} aria-hidden /> <span className="filter-summary">{label}</span> <ChevronDown size={14} />
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchor={button} label={t("Filters")} className="report-filter-panel">
        {children}
      </Popover>
    </>
  );
}
/** What a filter shows, in a few words: all of it, the one thing, or how many. */
function shown(groups: FilterGroup[], hidden: Set<string>, all: string, count: (n: number) => string) {
  const items = groups.flatMap((g) => g.items);
  const on = items.filter((i) => !hidden.has(i.id));
  return on.length === items.length ? all : on.length === 1 ? on[0].label : count(on.length);
}

/**
 * A filter button with a searchable, grouped checklist of what reports show. It changes what is
 * hidden; hidden ids it doesn't list (tracking accounts in the forecast) stay hidden.
 */
function MultiFilter({
  label,
  allLabel,
  searchLabel,
  countLabel,
  hiddenLabel,
  groups,
  hidden,
  onChange,
}: {
  label: string;
  allLabel: string;
  /** The search field's placeholder, such as "Search accounts". */
  searchLabel: string;
  /** How several chosen items read, such as "3 accounts". */
  countLabel: (count: number) => string;
  /** How a few hidden items read, such as "2 hidden". */
  hiddenLabel: (count: number) => string;
  groups: FilterGroup[];
  hidden: Set<string>;
  onChange: (hidden: Set<string>) => void;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const all = groups.flatMap((g) => g.items);
  const on = all.filter((i) => !hidden.has(i.id));
  const off = all.length - on.length;
  const shown = groups
    .map((g) => ({ ...g, items: g.items.filter((i) => i.label.toLowerCase().includes(query.toLowerCase())) }))
    .filter((g) => g.items.length);
  const summary = !off
    ? allLabel
    : !on.length
      ? t("None")
      : on.length === 1
        ? on[0].label
        : off <= on.length
          ? hiddenLabel(off)
          : countLabel(on.length);
  const show = (ids: string[], visible: boolean) => {
    const next = new Set(hidden);
    for (const id of ids) {
      if (visible) next.delete(id);
      else next.add(id);
    }
    onChange(next);
  };
  const isOn = (id: string) => !hidden.has(id);
  return (
    <>
      <button
        ref={button}
        className={`secondary filter-button${off ? " active" : ""}`}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <span className="muted">{label}:</span> <span className="filter-summary">{summary}</span> <ChevronDown size={14} />
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchor={button} label={label} className="filter-popover">
        <div className="filter-popover-head">
          <input
            placeholder={searchLabel}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button className="link-button" onClick={() => show(all.map((i) => i.id), true)}>
            {t("All")}
          </button>
          <button className="link-button" onClick={() => show(all.map((i) => i.id), false)}>
            {t("None")}
          </button>
        </div>
        <div className="filter-popover-list">
          {shown.map((g) => {
            const ids = g.items.map((i) => i.id);
            const every = ids.every(isOn);
            return (
              <fieldset key={g.name}>
                <label className="checkbox-label group">
                  <input type="checkbox" checked={every} onChange={() => show(ids, !every)} />
                  {g.name}
                </label>
                {g.items.map((i) => (
                  <label key={i.id} className="checkbox-label">
                    <input type="checkbox" checked={isOn(i.id)} onChange={(e) => show([i.id], e.target.checked)} />
                    {i.label}
                  </label>
                ))}
              </fieldset>
            );
          })}
        </div>
        <p className="filter-popover-foot">{t("What you clear here stays left out of reports for this budget, on this computer.")}</p>
      </Popover>
    </>
  );
}

/** At most this many names in a "left out" line; the rest are counted. */
const NAMED = 6;

/**
 * Says what a report leaves out, right under the filters, so a total is never read as everything:
 * the hidden items, each with a way back in, or the few still shown when most are hidden.
 */
function LeftOut({
  kind,
  groups,
  hidden,
  onChange,
  note,
}: {
  kind: "accounts" | "categories";
  groups: FilterGroup[];
  hidden: Set<string>;
  onChange: (hidden: Set<string>) => void;
  /** Something else the figures leave out, said in words: it can't be put back. */
  note?: ReactNode;
}) {
  const all = groups.flatMap((g) => g.items);
  const off = all.filter((i) => hidden.has(i.id));
  if (!off.length)
    return note ? (
      <div className="report-left-out">
        <EyeOff size={14} aria-hidden />
        <span className="report-left-out-note">{note}</span>
      </div>
    ) : null;
  const on = all.filter((i) => !hidden.has(i.id));
  const showAll = () => onChange(new Set([...hidden].filter((id) => !all.some((i) => i.id === id))));
  // Name the smaller side: what is left out, or the few still shown.
  const only = off.length > on.length;
  const named = (only ? on : off).slice(0, NAMED);
  const more = (only ? on : off).length - named.length;
  const accounts = kind === "accounts";
  return (
    <div className="report-left-out">
      <EyeOff size={14} aria-hidden />
      <span>
        {!on.length
          ? accounts ? t("No accounts are shown.") : t("No categories are shown.")
          : only
            ? accounts ? t("Only these accounts:") : t("Only these categories:")
            : accounts ? t("Accounts left out:") : t("Categories left out:")}
      </span>
      {named.map((i) =>
        only ? (
          <span key={i.id} className="chip chip-text" title={i.label}>
            <span className="chip-label">{i.label}</span>
          </span>
        ) : (
          <span key={i.id} className="chip" title={i.label}>
            <span className="chip-label">{i.label}</span>
            <button
              className="chip-remove"
              aria-label={t("Show {name} in reports", { name: i.label })}
              title={t("Show {name} in reports", { name: i.label })}
              onClick={() => onChange(new Set([...hidden].filter((id) => id !== i.id)))}
            >
              <X size={12} aria-hidden />
            </button>
          </span>
        ),
      )}
      {more > 0 && <span className="muted">{tn(more, "+{count} more", "+{count} more")}</span>}
      <button className="link-button" onClick={showAll}>
        {accounts ? t("Show all accounts") : t("Show all categories")}
      </button>
      {note && <span className="report-left-out-note">{note}</span>}
    </div>
  );
}

export function Reports({
  budget,
  budgetId,
  month,
  onInspect,
  onOpenAccount,
  edit,
  away = false,
  open,
}: {
  budget: Budget;
  /** Keys what the reports leave out, which each budget remembers. */
  budgetId: string;
  month: string;
  /** Opens the register on these transactions; `back` names where Back returns to (a report, or a dialog in it). */
  onInspect: (filter: RegisterFilter, back: string) => void;
  /** Opens an account's own page, its Holdings view for one with holdings; `back` as for onInspect. */
  onOpenAccount?: (accountId: string, back: string) => void;
  /** Changes the budget: what the Forecast assumes is kept with it. */
  edit?: (fn: (b: Budget) => void) => void;
  /**
   * Out of sight under a page opened from it: kept just as it was (the report, its view, what is
   * open in it and any dialog), to come back to with its scroll positions and focus.
   */
  away?: boolean;
  /**
   * Search's way in (Request 57): a report, its view and a period, applied each time `key` changes.
   * With a category (an answer's "spent on Groceries"), Spending by category opens on that
   * category's group with its transactions listed, as choosing it there would.
   */
  open?: { key: number; place: string; view?: string; from?: string; to?: string; month?: string; categoryId?: string; subcategoryId?: string };
}) {
  const toast = useToast();
  // Groups' and categories' names are shown in the language in use.
  useLanguage();
  const earliest = useMemo(
    () => budget.transactions.reduce((m, t) => (t.date < m ? t.date : m), today()).slice(0, 7),
    [budget.transactions],
  );
  // The months chosen carry from one report to the next; until some are chosen, each view opens on its own.
  const [chosenPeriod, setPeriod] = useState<Period | null>(null);
  // The group or category open on the Category view: the strip of months over it shows its spending.
  const [opened, setOpened] = useState(NOTHING_OPEN);
  const [hidden, setHidden] = useHidden(budgetId);
  // The Investments report is there once an account has holdings.
  const held = useMemo(() => accountsHeld(budget), [budget.accounts, budget.investments]);
  const depositIds = useMemo(() => depositAccounts(budget), [budget.accounts]);
  const savingsIds = useMemo(() => savingsAccounts(budget), [budget.accounts]);
  const reports = useMemo(() => {
    const visible = REPORTS.flatMap(r => r.id !== "savingsDeposits" ? [r] : !savingsIds.size ? [] : [locks(budget) ? r : { ...r, views: r.views.filter(v => v.id !== "liquidity") }]);
    if (!depositIds.size) return held.size ? visible : visible.filter(r => r.id !== "investments");
    const deposits: ViewInfo = { id: "deposits", label: msg("Term deposits"), blurb: msg("Upcoming maturities and deposit earnings."), own: true };
    return visible.map(r => r.id !== "investments" ? r : { ...r, views: held.size ? [...r.views, deposits] : [deposits] });
  }, [held, depositIds, savingsIds, budget.accounts, budget.schemaVersion]);
  // Reports opens on the overview when the app starts, and afterwards where the person was.
  const [at, setAt] = useState<{ place: Place; views: Views }>(() => {
    const views = loadViews();
    try {
      const was = placeOf(sessionStorage.getItem(PLACE_KEY));
      if (was) return { place: was.report, views: was.view ? { ...views, [was.report]: was.view } : views };
    } catch {
      // No storage: the overview.
    }
    return { place: "overview", views };
  });
  // A report remembered from a budget with holdings isn't there in one without.
  const report = reports.find((r) => r.id === at.place) ?? null;
  const view = report && (report.views.find((v) => v.id === at.views[report.id]) ?? report.views[0]);
  const root = useRef<HTMLDivElement>(null);
  const main = () => root.current?.querySelector<HTMLElement>(".report-main") ?? null;
  // Each place keeps where it was scrolled to while Reports is open; one opened afresh starts at its top.
  const scrolled = useRef(new Map<Place, number>());
  // The category search opened Spending by category on, until its figures are in (below).
  const [opening, setOpening] = useState<{ categoryId: string; subcategoryId?: string } | null>(null);
  // A report opened from the overview's card goes back to the overview (Back), scrolled as it was.
  const [cameFrom, setCameFrom] = useState<Place | null>(null);
  const go = (place: Place, to?: ViewId, from?: Place) => {
    const views = to && place !== "overview" ? { ...at.views, [place]: to } : at.views;
    const scroller = main();
    if (scroller) scrolled.current.set(at.place, scroller.scrollTop);
    if (place !== at.place) setCameFrom(from ?? null);
    setAt({ place, views });
    try {
      const opened = REPORTS.find((r) => r.id === place);
      sessionStorage.setItem(PLACE_KEY, opened ? (views[opened.id] ?? opened.views[0].id) : "overview");
      localStorage.setItem(VIEWS_KEY, JSON.stringify(views));
    } catch {
      // Remembered for this visit only.
    }
  };
  useLayoutEffect(() => {
    const scroller = main();
    if (scroller) scroller.scrollTop = scrolled.current.get(at.place) ?? 0;
  }, [at.place]);
  useBack(!away && report && cameFrom ? () => go(cameFrom) : null);
  useEffect(() => {
    if (!open) return;
    const to = REPORTS.find((r) => r.id === open.place);
    go(to ? (to.id as Place) : "overview", to?.views.find((v) => v.id === open.view)?.id);
    if (open.from && open.to) setPeriod(customPeriod(open.from.slice(0, 7), open.to.slice(0, 7)));
    else if (open.month) setPeriod(customPeriod(open.month, open.month));
    setOpening(open.categoryId ? { categoryId: open.categoryId, subcategoryId: open.subcategoryId } : null);
  }, [open?.key]);

  // What was in view when a page was opened from here (the scroll of the report, a dialog and a
  // wide table, and the control the keyboard was on), put back when Back returns.
  const left = useRef<{ scrolls: [Element, number, number][]; focus: Element | null } | null>(null);
  const leave = (open: () => void) => {
    const el = root.current;
    left.current = el
      ? {
          scrolls: [el, ...el.querySelectorAll("*")].filter((n) => n.scrollTop || n.scrollLeft).map((n) => [n, n.scrollTop, n.scrollLeft]),
          focus: document.activeElement,
        }
      : null;
    open();
  };
  useLayoutEffect(() => {
    if (away || !left.current) return;
    const { scrolls, focus } = left.current;
    left.current = null;
    for (const [n, top, start] of scrolls) {
      if (!n.isConnected) continue;
      n.scrollTop = top;
      n.scrollLeft = start;
    }
    if (focus instanceof HTMLElement && focus.isConnected && root.current?.contains(focus)) focus.focus({ preventScroll: true });
  }, [away]);
  // Back from a page opened here names the report, or the dialog in it the page was opened from.
  const here = report ? t(report.label) : t("Reports");
  const openAccount = onOpenAccount && ((id: string, back?: string) => leave(() => onOpenAccount(id, back ?? here)));

  const investing = report?.id === "investments";
  const savings = report?.id === "savingsDeposits";
  const forecasting = view?.id === "forecast";
  // The overview's first cards are of spending by category too, over its own six months.
  const byCategory = !view || !!view.categories;
  const own = !!view?.own;

  // Groups that can hold spending, in budget order; colours follow the group, not its rank.
  // Spending with no category reads as its own group, in the language in use.
  const needsCategory = t(NEEDS_CATEGORY);
  const reportCategories = useMemo(() => withUncategorized(budget, needsCategory), [budget.categories, needsCategory]);
  const groupOf = useMemo(() => new Map(reportCategories.map((c) => [c.id, c.group])), [reportCategories]);
  const nameOf = useMemo(() => new Map(reportCategories.map((c) => [c.id, c.name])), [reportCategories]);
  const spendingGroups = useMemo(() => spendingGroupsOf(budget), [budget.categories, budget.groupOrder]);
  const accountGroups: FilterGroup[] = groupsFor(budget, report?.id, view?.id)
    .map((g) => ({ name: t(g.name), items: g.items.map((a) => ({ id: a.id, label: a.name })) }));
  const categoryGroups: FilterGroup[] = spendingGroups.map((g) => ({
    name: groupLabel(g),
    items: reportCategories
      .filter((c) => c.group === g && !c.paymentAccountId)
      .map((c) => ({ id: c.id, label: c.name })),
  }));
  // What reports leave out is remembered; the filter sends what they show. Ids of deleted
  // accounts and categories are dropped when the choice next changes.
  const accounts = chosen(hidden.accounts, accountGroups.flatMap((g) => g.items.map((i) => i.id)));
  const categoryIds = categoryGroups.flatMap((g) => g.items.map((i) => i.id));
  const categories = byCategory ? chosen(hidden.categories, categoryIds) : new Set<string>();
  const hideAccounts = (next: Set<string>) =>
    setHidden({ accounts: new Set([...next].filter((id) => budget.accounts.some((a) => a.id === id))) });
  const hideCategories = (next: Set<string>) => setHidden({ categories: new Set([...next].filter((id) => categoryIds.includes(id))) });

  // The overview covers the last six months; a view, the months chosen, or until some are, the
  // budget's month where the strip of months is over it and the twelve ending with it elsewhere.
  // Views that don't split by category ignore the Categories filter.
  const thisMonth = today().slice(0, 7);
  const strips = !!view && showsStrip(view.id);
  const picked = chosenPeriod ?? defaultPeriod(month, thisMonth, strips);
  // All dates runs from the first month with anything in it to this one, whatever has been added since it was chosen.
  const period: Period = picked.kind === "all" ? { kind: "all", from: earliest, to: thisMonth } : picked;
  const filter: ReportFilter = {
    from: view ? period.from : shiftMonth(thisMonth, -5),
    to: view ? period.to : thisMonth,
    accountIds: [...accounts],
    categoryIds: byCategory ? [...categories] : [],
  };
  const key = JSON.stringify(filter);
  // The figures for this request: what Reports last showed for it at once, even of the budget
  // before an edit (held, and inert until they're worked out again); never another request's.
  const figures = usePageData(FIGURES, key, own ? null : readFigures(budget, key), [budget]);
  const data = figures.data ?? null;
  const error = figures.error;
  // Figures of the budget before an edit, held while they're worked out again, or after that
  // failed (the error says so above them, with Retry): they can't be used or read out.
  const stale = !own && !figures.current;
  // Once these are in, the periods either side are worked out ahead, so the arrows step without waiting.
  useEffect(() => {
    if (own || !figures.current || !view || view.dateless) return;
    const stops = ([-1, 1] as const)
      .map((delta) => stepPeriod(period, delta, thisMonth, earliest))
      .map((next) => next && JSON.stringify({ ...filter, from: next.from, to: next.to }))
      .filter((next): next is string => !!next)
      .map((next) => warmPage(FIGURES, next, readFigures(budget, next), [budget], { after: 0 }));
    return () => stops.forEach((stop) => stop());
    // The filter and period are in the key.
  }, [budget, key, own, figures.current, view?.id]);
  // The other reports are then worked out ahead for the same months, so their tabs open on theirs.
  const settled = own || figures.current;
  useEffect(() => {
    if (away || !settled) return;
    return warmReports(budget, budgetId, month, { after: 200 }, chosenPeriod && period);
    // What's hidden is in the key, and nothing is read for a request that has been already.
  }, [budgetId, month, period.from, period.to, key, settled, away]);
  // The balance sheet is read with them, side by side: the page waits once for both.
  const sheet = useBalanceSheet(budget, filter, view?.id === "balance");
  const arriving = (!data && !error) || (view?.id === "balance" && !sheet.data && !sheet.error);

  // The strip's twelve months, under the report's own filters: the report's own figures when they
  // are those months. It is an extra: where they can't be had, the report shows without it.
  const stripKey = JSON.stringify({ ...filter, ...stripWindow(filter.from, filter.to, thisMonth) });
  const ownStrip = stripKey === key;
  // Stepping through the months on the strip asks for nothing new: its twelve months stay the same.
  const strip = usePageData(FIGURES, stripKey, strips && !ownStrip ? readFigures(budget, stripKey) : null, [budget]);
  const stripMonths = ownStrip ? data?.months : strip.data?.months;
  const stripCurrent = ownStrip ? figures.current : strip.current;
  // Another view, or another budget, opens on its groups.
  useEffect(() => setOpened(NOTHING_OPEN), [view?.id, budgetId]);
  // A category search opened (after the reset above): its group, or its subcategories when it has
  // some, and its transactions' dialog for
  // the period opened, once that period's figures are the ones shown. Another report drops it.
  useEffect(() => {
    if (!opening) return;
    if (view?.id !== "categories") return setOpening(null);
    if (!data) return;
    setOpening(null);
    const g = groupOf.get(opening.categoryId);
    if (g) setOpened({ group: g, category: hasSubcategories(data, opening.categoryId) ? opening.categoryId : null });
    setFigure({
      title: nameOf.get(opening.categoryId) ?? opening.categoryId,
      categoryId: opening.categoryId,
      ...(opening.subcategoryId ? { subcategory: { mode: "id" as const, id: opening.subcategoryId } } : {}),
    });
    // The figure is for this key, the period just opened.
  }, [opening, view?.id, key, data]);
  // What is open is still in the budget: a deleted category's falls back to the groups.
  const inside = view?.id !== "categories" || (opened.category !== null && !nameOf.has(opened.category)) ? NOTHING_OPEN : opened;
  // The open group's or category's spending each month, as the engine adds it up.
  const stripShown = inside.category !== null ? stripMonths?.map((m) => ({ month: m.month, spending: m.categories[inside.category!] ?? 0 }))
    : inside.group !== null ? stripMonths?.map((m) => ({ month: m.month, spending: m.groups[inside.group!] ?? 0 }))
    : stripMonths;
  const stripOf = inside.category !== null ? nameOf.get(inside.category) : inside.group !== null ? groupLabel(inside.group) : undefined;

  // A group's colour: its slot among the engine's folded groups (figures.rs `folds`), else Other's.
  const slots = new Map((data?.folds.groups.parts ?? []).map((p) => [p.key, p.slot]));
  const colorOf = (group: string) => {
    const slot = slots.get(group);
    return slot === undefined || slot === null ? OTHER : SERIES(slot);
  };
  const inspect = (f: RegisterFilter, back?: string) =>
    leave(() => onInspect({ ...f, from: f.from ?? firstDay(filter.from), to: f.to ?? lastDay(filter.to) }, back ?? here));
  // The figure whose transactions are listed in a dialog, and the query that finds them. It's kept
  // by what it is (the budget's id and the filters), not by one revision of the budget: Back from
  // an edit made in the register finds it open, worked out again from the budget as it is now.
  const [selection, setSelection] = useState<{ budget: string; key: string; figure: Figure } | null>(null);
  const figure = data && view && !own && selection?.budget === budgetId && selection.key === key ? selection.figure : null;
  const setFigure = (figure: Figure | null) => setSelection(figure ? { budget: budgetId, key, figure } : null);
  const chosenCategories = byCategory && categories.size ? new Set([...categories].filter(Boolean)) : undefined;
  // A child chosen in a category's dialog, while it's still that category's; else the whole category.
  const parent = figure?.categoryId && !figure.income && !figure.payee ? figure.categoryId : undefined;
  const subcategory = parent ? currentSelector(budget, parent, figure?.subcategory) : undefined;
  const lineQuery: LineQuery | null = figure && {
    from: figure.from ?? firstDay(filter.from),
    to: figure.to ?? lastDay(filter.to),
    payee: figure.payee,
    income: figure.income,
    accountIds: accounts,
    categoryIds: figure.categoryId ? new Set([figure.categoryId]) : figure.income ? undefined : chosenCategories,
    ...(subcategory ? { subcategory } : {}),
  };
  // Its rows by subcategory, for the same months, accounts and categories as the figure (an empty
  // choice is all of them, as for the figures). None chosen (filters.ts `chosen`) asks for nothing.
  const none = accounts.has("") || (byCategory && categories.has(""));
  const breakdown: SubcategoryRequest | null = parent && lineQuery && !none && hasDetail(budget, parent)
    ? { from: lineQuery.from.slice(0, 7), to: lineQuery.to.slice(0, 7), accountIds: [...accounts], categoryIds: filter.categoryIds, parentCategoryId: parent }
    : null;

  const exportSubcategories = useExportSubcategories(budget);
  const exportCsv = async () => {
    // A category open on its subcategories saves those, by month: what's shown.
    if (inside.category !== null && !none) return exportSubcategories({ ...filter, parentCategoryId: inside.category });
    const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
    try {
      const path = savings ? await api.exportInvestments(budget, filter, true) : await (investing ? api.exportInvestments : api.exportReports)(budget, filter);
      if (path) toast({ message: t("Report exported."), action: { label: t("Show in folder"), onClick: () => void api.reveal(path).catch(fail) } });
    } catch (e) {
      fail(e);
    }
  };

  const scope: Scope | null = data && {
    onOpenAccount: openAccount,
    data,
    budget,
    from: filter.from,
    to: filter.to,
    accounts,
    someCategories: byCategory ? categories.size > 0 : false,
    groupOf,
    nameOf,
    spendingGroups,
    colorOf,
    inspect,
    show: setFigure,
  };
  const body = (s: Scope) => {
    switch (view?.id) {
      case "categories":
        return <ByCategory scope={s} opened={inside} onOpen={setOpened} />;
      case "payees":
        return <ByPayee scope={s} />;
      case "trends":
        return <OverTime scope={s} />;
      case "calendar":
        return <SpendingCalendar scope={s} />;
      case "incomeExpense":
        return <IncomeExpense scope={s} />;
      case "sources":
        return <IncomeBreakdown scope={s} />;
      case "cashflow":
        return <CashFlow scope={s} />;
      case "networth":
        return <NetWorth scope={s} />;
      case "balance":
        return <BalanceSheet scope={s} />;
      case "balances":
        return <Balances scope={s} />;
      case "age":
        return <AgeOfMoney scope={s} />;
      default:
        return null;
    }
  };
  // What is in force, for the filter's label: the accounts, and the categories once some are left out.
  const narrowedAccounts = accountGroups.some((g) => g.items.some((i) => hidden.accounts.has(i.id)));
  const narrowedCategories = byCategory && categoryGroups.some((g) => g.items.some((i) => hidden.categories.has(i.id)));
  const inForce = [
    shown(accountGroups, hidden.accounts, forecasting ? t("All budget accounts") : t("All accounts"), (n) => tn(n, "{count} account", "{count} accounts")),
    narrowedCategories ? shown(categoryGroups, hidden.categories, "", (n) => tn(n, "{count} category", "{count} categories")) : "",
  ]
    .filter(Boolean)
    .join(" · ");
  // Money moved into or out of investment accounts is neither spending nor income: the reports
  // on those say how much of it they leave out.
  const invested = data && (report?.id === "spending" || report?.id === "income") ? data.invested : 0;
  const investedNote =
    invested > 0
      ? t("{amount} moved into investments isn't counted here.", { amount: fmt(invested) })
      : invested < 0
        ? t("{amount} taken out of investments isn't counted here.", { amount: fmt(-invested) })
        : undefined;
  const leftOut = (
    <>
      <LeftOut kind="accounts" groups={accountGroups} hidden={hidden.accounts} onChange={hideAccounts} note={report ? undefined : investedNote} />
      {byCategory && <LeftOut kind="categories" groups={categoryGroups} hidden={hidden.categories} onChange={hideCategories} />}
      {error && !own && <p className="form-error" role="alert">{error} <button className="link-button" onClick={figures.reload}>{t("Retry report")}</button></p>}
    </>
  );

  return (
    <PageHidden.Provider value={away}>
    <div className="page reports-page" ref={root} hidden={away}>
      {/* Figures on their way, or being worked out again in place, when that's slow. */}
      <PageProgress active={figures.slow || strip.slow} />
      <div className="reports-layout">
        {/* The overview and the reports are one row of tabs in the page header. */}
        <HeaderSlot>
          <Tabs<Place>
            className="reports-tabs"
            label={t("Reports")}
            tabs={[{ id: "overview", label: t("Overview") }, ...reports.map((r) => ({ id: r.id, label: t(r.label) }))]}
            value={report?.id ?? "overview"}
            onChange={(place) => go(place)}
          />
          <PageHelpButton page="reports" />
        </HeaderSlot>
        {!report || !view ? (
          <div className="report-main">
            {leftOut}
            <Overview
              cards={reports}
              budget={budget}
              data={data}
              current={figures.current}
              failed={!!error && !data}
              from={filter.from}
              to={filter.to}
              hidden={hidden.accounts}
              open={(id) => go(id, undefined, "overview")}
            />
          </div>
        ) : (
        <div className="report-main">
          <header className="report-head">
            <h1>{t(report.label)}</h1>
            <p>{t(report.question)}</p>
          </header>
          {/* The report's views, and what the one chosen shows. */}
          <div className="report-view-row">
            {report.views.length > 1 && (
              <Tabs<ViewId>
                key={report.id}
                label={t("View")}
                tabs={report.views.map((v) => ({ id: v.id, label: t(v.label) }))}
                value={view.id}
                onChange={(id) => go(report.id, id)}
              />
            )}
            {/* What it leaves out comes and goes with the period: here it has room, and moves nothing. */}
            <p className="report-blurb">
              <span>{t(view.blurb)}</span>
              {!view.whole && investedNote && <span className="report-blurb-note"><EyeOff size={13} aria-hidden />{investedNote}</span>}
            </p>
          </div>
          {!view.whole && <div className="report-filter-row">
            {!view.dateless && <PeriodBar period={period} today={thisMonth} earliest={earliest} onChange={setPeriod} />}
            <Filters label={inForce} narrowed={narrowedAccounts || narrowedCategories}>
              <MultiFilter
                label={t("Accounts")}
                allLabel={forecasting ? t("All budget accounts") : t("All accounts")}
                searchLabel={t("Search accounts")}
                countLabel={(n) => tn(n, "{count} account", "{count} accounts")}
                hiddenLabel={(n) => tnc("accounts", n, "{count} hidden", "{count} hidden")}
                groups={accountGroups}
                hidden={hidden.accounts}
                onChange={hideAccounts}
              />
              {view.categories && (
                <MultiFilter
                  label={t("Categories")}
                  allLabel={t("All categories")}
                  searchLabel={t("Search categories")}
                  countLabel={(n) => tn(n, "{count} category", "{count} categories")}
                  hiddenLabel={(n) => tnc("categories", n, "{count} hidden", "{count} hidden")}
                  groups={categoryGroups}
                  hidden={hidden.categories}
                  onChange={hideCategories}
                />
              )}
            </Filters>
            <span className="spacer" />
            {!forecasting && (
              <button className="secondary export-button" onClick={() => void exportCsv()}>
                <Download size={15} /> {t("Export CSV")}
              </button>
            )}
          </div>}
          {/* Another twelve months' columns can't stand in for these: until they're in, their room is kept. */}
          {strips && (
            <Steady waiting={!stripShown && !(ownStrip ? error : strip.error)}>
            <div className="month-strip-room">
              {stripShown && (
                <MonthStrip
                  months={stripShown}
                  label={stripOf !== undefined ? t("Spending in {group}", { group: stripOf }) : t("Spending by Month")}
                  from={filter.from}
                  to={filter.to}
                  today={thisMonth}
                  stale={!stripCurrent}
                  slow={ownStrip ? figures.slow : strip.slow}
                  onPick={(picked) => setPeriod(periodOf("month", picked, thisMonth))}
                />
              )}
            </div>
            </Steady>
          )}
          {!view.whole && leftOut}
          {figure && lineQuery && (
          <TransactionsDialog
            budget={budget}
            title={figure.title}
            query={lineQuery}
            breakdown={breakdown}
            onSubcategory={(s) => setFigure({ ...figure, subcategory: s })}
            onClose={() => setFigure(null)}
            // The dialog stays open under the register, for Back to return to.
            onOpenRegister={() => inspect({ reportQuery: lineQuery, from: lineQuery.from, to: lineQuery.to }, figure.title)}
          />
        )}
        {forecasting ? (
            <Forecast key={budgetId} budget={budget} accounts={accounts} inspect={inspect} edit={edit} />
          ) : view.id === "liquidity" ? (
            <Liquidity budget={budget} />
          ) : savings ? (
            <SavingsDeposits budget={budget} filter={filter} onOpenAccount={openAccount} />
          ) : view.id === "deposits" ? (
            <DepositsReport budget={budget} filter={filter} onOpenAccount={openAccount} />
          ) : investing ? (<>
            {(!filter.accountIds.length || filter.accountIds.some(id => held.has(id))) && <Investing
              key={budgetId}
              report={view.id as InvestmentsReport}
              budget={budget}
              filter={{ from: filter.from, to: filter.to, accountIds: filter.accountIds }}
              onOpenAccount={openAccount}
            />}
            {depositIds.size > 0 && <DepositsPart budget={budget} filter={filter} view={view.id} onOpenAccount={openAccount} />}
          </>) : (
          // Another period's figures take the last one's place in one step; another view's, and the
          // first, take the place of its layout.
          <Steady waiting={arriving} of={view.id} room={<ReportRoom view={view.id} />}>
          {scope && (
            // Figures held from before an edit can't be used or read out until they're worked out again.
            <div className={`report-body${figures.slow ? " loading" : ""}`} key={JSON.stringify([budgetId, view.id, filter.accountIds, filter.categoryIds])} inert={stale || undefined} aria-hidden={stale || undefined}>
              {!!scope.data.categories[UNCATEGORIZED_CATEGORY] && view.categories && (
                <p className="notice">
                  {t("{amount} of spending still needs a category. It is included in these totals.", {
                    amount: money(scope.data.categories[UNCATEGORIZED_CATEGORY], { symbol: true }),
                  })}{" "}
                  <button className="link-button" onClick={() => setFigure({ title: needsCategory, categoryId: UNCATEGORIZED_CATEGORY })}>{t("Review transactions")}</button>
                </p>
              )}
              {body(scope)}
            </div>
          )}
          </Steady>
          )}
        </div>
        )}
      </div>
    </div>
    </PageHidden.Provider>
  );
}
