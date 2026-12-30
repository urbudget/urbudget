import type { SubcategorySelector } from "../categories";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { money, plusMoney } from "../format";
import { ltr, t, tn } from "../i18n";
import { textWidth, useColumns } from "../ui/columns";
import { Bar } from "../ui/page";
import type { Budget } from "../types";
import type { RegisterFilter } from "../Register";
import { UNCATEGORIZED_CATEGORY } from "../accounting";
import { NEEDS_CATEGORY } from "../uncategorized";

export type Month = {
  month: string;
  income: number;
  spending: number;
  netIncome: number;
  assets: number;
  debt: number;
  netWorth: number;
  /** What markets changed the investment accounts by that month: their generated Market change lines. */
  market: number;
  /**
   * Money moved into investment accounts less what came back out of them. It counts as neither
   * spending nor income; it is here instead.
   */
  invested: number;
  /** Money into budget accounts from outside them. */
  inflow: number;
  /** Money out of budget accounts, as a positive amount. */
  outflow: number;
  categories: Record<string, number>;
  incomeSources: Record<string, number>;
  accounts: Record<string, number>;
  /**
   * What each investment account owed its broker at the month's end (cash below zero there, a
   * margin loan). It is in `debt`, and in `assets` on top of the account's balance, which is net of it.
   */
  margin: Record<string, number>;
  /** Spending by group, keyed as `groupLabel` reads it, from the engine as the rest of the month's figures (reports/figures.rs `MonthFigures`). */
  groups: Record<string, number>;
  /** `inflow − outflow`, and its running total from the range's first month. */
  netFlow: number;
  runningNetFlow: number;
  /** The running total of `netIncome` from the range's first month. */
  runningNetIncome: number;
  /** `netIncome` as a share of `income`, in thousandths of a percent; null without income. */
  surplusRate: number | null;
  /** Net worth's change from the month before (the opening net worth for the first), and the part markets didn't make. */
  netWorthChange: number;
  otherChange: number;
};
/** One row of the last month against the months before it: the change, and the average it is against. */
export type Change = { change: number; average: number };
/**
 * A category's spending by subcategory over the range (reports/figures.rs `Subcategories`), most
 * spent first and No subcategory last; they add up to the category's. `slot` is its colour, kept
 * from one period to the next: null for one folded into Other, and for No subcategory.
 */
export type SubcategoryFigures = {
  rows: {
    subcategoryId: string | null;
    name?: string;
    archived?: boolean;
    ordinal?: number;
    slot: number | null;
    amount: number;
    /** In the report's months' order, and a month over them. */
    months: number[];
    average: number;
    /** `changes`' month against the average before it, when it changed. */
    change?: Change;
  }[];
  averagePerDay: number | null;
  other: { keys: string[]; amount: number; months: number[]; average?: number } | null;
};
/**
 * The figures the engine works out beside a report's totals (reports/figures.rs `Figures`). Money
 * in cents, rates in thousandths of a percent (25000 is 25%), averages rounded half up.
 */
export type ReportFigures = {
  groups: Record<string, number>;
  netIncome: number;
  surplusRate: number | null;
  surplusMonths: number;
  bestMonth: string | null;
  inflow: number;
  outflow: number;
  netFlow: number;
  flowMonths: number;
  openingNetWorth: number;
  netWorthChange: number;
  market: number;
  otherChange: number;
  /** `netWorthChange` as a share of the opening net worth, when that was above zero. */
  netWorthChangeRate: number | null;
  /** What markets made as a share of `netWorthChange`, when the two went the same way. */
  marketShare: number | null;
  /** Each account's range over the months; `idle`, closed with nothing in it all along. */
  accountsRange: { accountId: string; start: number; end: number; change: number; low: number; high: number; idle: boolean }[];
  biggestMover: string | null;
  incomeReceived: number;
  incomeTakenOut: number;
  biggestSource: string | null;
  incomeMonths: number;
  /** How many months every monthly average is over: the ones shown that the budget was in use. */
  averageMonths: number;
  spendingPerMonth: number;
  /** Income, the surplus (`netIncome`) and the net flow a month, over the same months. */
  incomePerMonth: number;
  surplusPerMonth: number;
  netFlowPerMonth: number;
  inflowPerMonth: number;
  outflowPerMonth: number;
  /** A month of each group (`__uncategorized` included), category and income source; groups a day too (empty without days). */
  averages: { groups: Record<string, number>; categories: Record<string, number>; incomeSources: Record<string, number>; groupsPerDay: Record<string, number> };
  /** The month with the most spending, and the one with the least among those already over. */
  highestMonth: string | null;
  lowestMonth: string | null;
  /** Over the days so far (`calendar.days`); null without days. */
  spendingPerDay: number | null;
  categoriesWithSpending: number;
  biggestCategory: string | null;
  groupsWithSpending: number;
  biggestGroup: string | null;
  payeeSpending: number;
  payeeRefunds: number;
  topFivePayees: number;
  averagePerTransaction: number | null;
  /** The last `months` months' average spending against the `months` before them; `direction`, the
   * later half's spending against the earlier half's. */
  trend: { months: number; recent: number; earlier: number; change: number | null; direction: "up" | "down" | "same" } | null;
  /**
   * The range's days through today. `weekdays`: the average spent on each, Sunday first.
   * `biggestDays`: up to ten, most first, `biggestDay` the first. `from` and `to`: the days the
   * heat map draws, at most about ten years from the first.
   */
  calendar: {
    days: number;
    average: number | null;
    noSpendDays: number;
    biggestDay: { date: string; amount: number } | null;
    weekdays: number[];
    biggestDays: { date: string; amount: number }[];
    from: string | null;
    to: string | null;
  };
  /** `month` against the `months` before it; only rows that changed. */
  changes: { month: string; months: number; groups: Record<string, Change>; categories: Record<string, Change> } | null;
  cashAge: { change: number | null; highest: number | null; lowest: number | null };
  incomeLead: "nothing" | "about" | "spendingMore" | "spendingLess";
  /** The spending groups and income sources as the charts show them: the first seven each with a
   * colour `slot`, the rest folded into one Other (figures.rs `folds`). */
  folds: { groups: Fold; incomeSources: Fold };
  /** The categories with subcategories and spending in the range, by id. */
  subcategories: Record<string, SubcategoryFigures>;
};
/**
 * A list folded for the charts (figures.rs `Fold`): every part, in its order (the groups' budget
 * order, the sources' largest first), with its colour slot (null: in Other), what it comes to over
 * the range and each month, and a group's average a month; `other` adds up the folded ones, or is
 * null when none is.
 */
export type Fold = {
  parts: { key: string; slot: number | null; amount: number; months: number[]; average?: number }[];
  other: { keys: string[]; amount: number; months: number[]; average?: number } | null;
};
export type ReportData = ReportFigures & {
  months: Month[];
  categories: Record<string, number>;
  incomeSources: Record<string, number>;
  /** Spending by payee, how many transactions it took and their average. */
  payees: Record<string, { amount: number; count: number; average: number }>;
  /** Unique saved transactions contributing spending, including refunds, across all payees. */
  transactionCount: number;
  /** Spending on each day that had any. */
  days: Record<string, number>;
  income: number;
  spending: number;
  /**
   * Money moved into investment accounts less what came back out of them. It counts as neither
   * spending nor income; it is here instead.
   */
  invested: number;
  ageOfMoney: number | null;
  ageOfMoneyByMonth: Record<string, number | null>;
  /** Balances just before the range starts. */
  openingAccounts: Record<string, number>;
  /** What each investment account owed its broker just before the range starts. */
  openingMargin: Record<string, number>;
};

/**
 * What a group of the engine's figures reads as: spending that needs a category has a key of its
 * own (`__uncategorized`), named for it in the language in use, and any other key is a group's
 * name. Figures stay keyed by the engine's key, so a group named "Needs a category" stays apart.
 */
export const groupLabel = (key: string) => (key === UNCATEGORIZED_CATEGORY ? t(NEEDS_CATEGORY) : key);
/** How many months a monthly average is over, said when that's fewer than the months shown. */
export const averagedOver = (data: ReportData) =>
  data.averageMonths > 0 && data.averageMonths < data.months.length ? tn(data.averageMonths, "over {count} month", "over {count} months") : undefined;
/** An amount a month, as a figure's note, and over how many when that needs saying: "1,200 a month · over 3 months".
 * For the first of a page's figures: the others are over the same months. */
export const aMonth = (data: ReportData, amount: string) => [t("{amount} a month", { amount }), averagedOver(data)].filter(Boolean).join(" · ");
/** A rate in thousandths of a percent (the engine's) as a percentage with `digits` decimals; `signed` puts + before a rise: "+12%". */
export const rateText = (rate: number, digits = 1, signed = false) => ltr(`${signed && rate >= 0 ? "+" : ""}${(rate / 1000).toFixed(digits)}%`);

/** Everything a report needs: the data, the budget, the filters and a way into the register. */
export type Scope = {
  /** Opens an account's own page; `back` names where Back returns to when that isn't the report (a dialog in it). */
  onOpenAccount?: (id: string, back?: string) => void;
  data: ReportData;
  budget: Budget;
  /** The range, as months. */
  from: string;
  to: string;
  /** Chosen accounts; empty means all. */
  accounts: Set<string>;
  /** Whether only some categories are chosen. */
  someCategories: boolean;
  groupOf: Map<string, string>;
  nameOf: Map<string, string>;
  /** Groups that hold spending, in budget order. */
  spendingGroups: string[];
  /** A group's colour: the first seven groups in budget order have their own. */
  colorOf: (group: string) => string;
  /** Opens the register on these transactions (dates default to the range). */
  inspect: (filter: RegisterFilter) => void;
  /** Lists the transactions behind a figure in a dialog (dates default to the range). */
  show: (figure: Figure) => void;
};
/**
 * A figure whose transactions can be listed: a payee, a category, an income source or a day. A
 * category's can keep a subcategory chosen in its dialog, by id, for Back to return to.
 */
export type Figure = { title: string; payee?: string; categoryId?: string; income?: boolean; from?: string; to?: string; subcategory?: SubcategorySelector };

/** What is open on the Category view: a group, a category with subcategories in it, or a category
 * from the list of every category (`group` null). */
export type Opened = { group: string | null; category: string | null };
export const NOTHING_OPEN: Opened = { group: null, category: null };

export const SERIES = (i: number) => `var(--series-${i + 1})`;
export const OTHER = "var(--series-other)";
export const fmt = (n: number) => money(n, { symbol: true });
export const sum = (values: number[]) => values.reduce((n, v) => n + v, 0);
export const share = (n: number, total: number) => (total > 0 ? ltr(`${((n / total) * 100).toFixed(1)}%`) : "—");
// The sign stays with the amount in Arabic too.
export const signed = (n: number) => plusMoney(n);
/** How a signed figure is tinted: gains and growth green, losses red. */
export const toned = (n: number): Tile["tone"] => (n < 0 ? "negative" : n > 0 ? "positive" : undefined);
export const firstDay = (month: string) => `${month}-01`;
export const lastDay = (month: string) => {
  const [y, m] = month.split("-").map(Number);
  return `${month}-${String(new Date(y, m, 0).getDate()).padStart(2, "0")}`;
};

/**
 * Colours for a ranked list: the first seven items have their own colour; the rest share
 * "Other" and are folded into one item for charts.
 */
export function ranked<T extends { key: string; label: string; value: number }>(items: T[], otherLabel = t("Other")) {
  const coloured = items.map((item, i) => ({ ...item, color: i < 7 ? SERIES(i) : OTHER }));
  const rest = coloured.slice(7);
  const folded = rest.length
    ? [
        ...coloured.slice(0, 7),
        { key: "__other", label: otherLabel, value: sum(rest.map((r) => r.value)), color: OTHER },
      ]
    : coloured;
  return { coloured, folded };
}

/**
 * Holds a report table. It grows with the page, and its header sticks to the top of the report
 * as you scroll; only a table too wide for its panel scrolls in a box of its own, about a window
 * tall. `wide` keeps the first column in view while scrolling sideways.
 */
export function ReportTable({ wide = false, children }: { wide?: boolean; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [scrolls, setScrolls] = useState(false);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const check = () => setScrolls(el.scrollWidth > el.clientWidth + 1);
    check();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(check);
    observer.observe(el);
    if (el.firstElementChild) observer.observe(el.firstElementChild);
    return () => observer.disconnect();
  }, []);
  return (
    <div ref={box} className={`report-table${wide ? " wide" : ""}${scrolls ? " scrolls" : ""}`}>
      {children}
    </div>
  );
}

/**
 * A heading row inside a report table. The label sits in the first column, so it stays in view
 * with the names when a wide table scrolls sideways.
 */
export function SectionRow({ title, columns }: { title: string; columns: number }) {
  return (
    <tr className="section-row">
      <th scope="rowgroup">{title}</th>
      <td colSpan={columns - 1} />
    </tr>
  );
}

/** The room a column heading needs to read in full: small capitals, spaced, with the cell's padding. */
export const headingWidth = (text: string) => Math.ceil(textWidth(text.toUpperCase(), 11, 600) + text.length * 0.44 + 26);

/**
 * Widths for a report table: a label column, and value columns that share the rest of the panel
 * evenly, so a table of any number of columns reaches both of its edges. `label` and `value` are
 * the least they are wide, where the panel is too narrow and the table scrolls: `value` for headings
 * longer than the amounts. The first `words` value columns hold words, not amounts (the Forecast's
 * payee, account and category): the amounts then keep to their width, and the words have the rest,
 * most of it the first's, whose rows say more than a name.
 */
export function useReportColumns(id: string, values: number, label = 170, value = 112, words = 0) {
  const group = useRef<HTMLTableColElement>(null);
  const [contentWidth, setContentWidth] = useState(value);
  useLayoutEffect(() => {
    const table = group.current?.parentElement;
    if (!table) return;
    // Scan strings, not cell geometry. Body and footer may use different font sizes, so
    // measure their longest values separately using the actual responsive font and padding.
    let next = value;
    for (const section of ["tbody", "tfoot"]) {
      let longest = "";
      let widest: Element | undefined;
      for (const cell of table.querySelectorAll(`${section} td.num, ${section} th.num`)) {
        const text = cell.textContent?.trim() ?? "";
        if (text.length > longest.length) {
          longest = text;
          widest = cell;
        }
      }
      if (!widest) continue;
      const style = getComputedStyle(widest);
      const pixels = (value: string) => Number.parseFloat(value) || 0;
      const size = pixels(style.fontSize) || 13;
      // A subtotal with the same number of digits can be heavier than the chosen body cell.
      const weight = Math.max(650, pixels(style.fontWeight));
      const padding = pixels(style.paddingLeft) + pixels(style.paddingRight);
      const borders = pixels(style.borderLeftWidth) + pixels(style.borderRightWidth);
      const spacing = Math.max(0, pixels(style.letterSpacing)) * longest.length;
      next = Math.max(next, Math.ceil(textWidth(longest, size, weight, true) + padding + borders + spacing + 2));
    }
    if (next !== contentWidth) setContentWidth(next);
  });
  const columns = useColumns(`report-${id}`, { label, value: contentWidth }, { value: contentWidth });
  const { label: first, value: each } = columns.widths;
  // A percentage inside max() counts for nothing on a column, so the panel's width is `.report-table`'s cqi.
  const spare = `(100cqi - ${first + (values - words) * each}px)`;
  const widths: (number | string | undefined)[] = words
    ? [first, undefined,
        ...Array<string>(words - 1).fill(`max(${each}px, min(160px, ${spare} / ${words + 1}), ${spare} / ${words + 2})`),
        ...Array<number>(values - words).fill(each)]
    // The label is half as wide again as a value, until it is dragged to a width of its own.
    : [first === label ? `max(${first}px, min(100cqi - ${values * each}px, ${(150 / (values + 1.5)).toFixed(2)}cqi))` : first,
        ...Array<undefined>(values).fill(undefined)];
  return {
    grip: columns.grip,
    cols: <colgroup ref={group}>{widths.map((width, index) => <col key={index} style={{ width }} />)}</colgroup>,
    style: { minWidth: first + values * each },
  };
}

export type Tile = { label: string; value: ReactNode; note?: ReactNode; tone?: "negative" | "positive" };
/** The headline figures of a report. */
export function Tiles({ items }: { items: Tile[] }) {
  return (
    <dl className="report-tiles">
      {items.map((t) => (
        <div key={t.label}>
          <dt>{t.label}</dt>
          <dd className={t.tone}>{t.value}</dd>
          {t.note && <dd className="tile-note">{t.note}</dd>}
        </div>
      ))}
    </dl>
  );
}

/** How each view opens: how many figures it has over it, and how tall its first panel is. */
const ROOMS: Record<string, [tiles: number, panel: number]> = {
  categories: [4, 331],
  payees: [4, 410],
  trends: [4, 520],
  calendar: [4, 386],
  incomeExpense: [5, 366],
  sources: [4, 282],
  cashflow: [4, 410],
  networth: [4, 366],
  balances: [3, 404],
  balance: [3, 166],
  performance: [5, 440],
  allocation: [3, 380],
  earnings: [4, 366],
  deposits: [4, 366],
  savingsDeposits: [2, 342],
  liquidity: [3, 366],
  age: [4, 420],
};
/** A report's figures before they're in: the cards they come in, with nothing to read yet. */
export function TilesRoom({ count }: { count: number }) {
  return (
    <dl className="report-tiles" aria-hidden>
      {Array.from({ length: count }, (_, i) => (
        <div key={i}>
          <dt><Bar width={88} /></dt>
          <dd><Bar width={112} /></dd>
          <dd className="tile-note"><Bar width={124} /></dd>
        </div>
      ))}
    </dl>
  );
}
/** A report before any of its figures are in, laid out as `view` opens, so they come where it is. */
export function ReportRoom({ view }: { view: string }) {
  const [tiles, height] = ROOMS[view] ?? [4, 380];
  const panel = (
    <section className="panel report-panel" style={{ height }}>
      <div className="panel-title"><h2><Bar width={148} /></h2></div>
    </section>
  );
  return (
    <div className="report-body" aria-hidden>
      <TilesRoom count={tiles} />
      {/* What's owned beside what's owed, under the switch for how they're grouped. */}
      {view === "balance" ? <><div className="report-points" style={{ height: 32 }} /><div className="report-pair">{panel}{panel}</div></> : panel}
    </div>
  );
}

export type FigureRow = { label: string; value: ReactNode; tone?: "negative" | "positive" };
/**
 * A panel's few figures as the rows of a small table, each a name and its amount, as a report's
 * tables have them; `total` last, as their total rows are (bold, over a rule).
 */
export function FigureRows({ label, rows, total }: { label: string; rows: FigureRow[]; total?: FigureRow }) {
  return (
    <div className="report-table figure-rows">
      <table aria-label={label}>
        <tbody>
          {rows.map((r) => (
            <tr key={r.label}>
              <td>{r.label}</td>
              <td className={`num${r.tone ? ` ${r.tone}` : ""}`}>{r.value}</td>
            </tr>
          ))}
          {total && (
            <tr className="total-row">
              <td>{total.label}</td>
              <td className={`num${total.tone ? ` ${total.tone}` : ""}`}>{total.value}</td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

/** A titled panel inside a report. */
export function Panel({
  title,
  aside,
  links,
  children,
  className = "",
}: {
  title: ReactNode;
  /** A figure or a choice of view at the title's end. */
  aside?: ReactNode;
  /** Ways from here to other pages, at the title's end: words, not figures, and what they open. */
  links?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`panel report-panel ${className}`}>
      <div className="panel-title">
        <h2>{title}</h2>
        {aside && <span className="num">{aside}</span>}
        {links && <span className="point-links">{links}</span>}
      </div>
      {children}
    </section>
  );
}
