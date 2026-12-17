import type { SubcategorySelector } from "../categories";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { money, plusMoney } from "../format";
import { ltr, t } from "../i18n";
import { tableWidth, textWidth, useColumns } from "../ui/columns";
import { useChanged } from "../ui/page";
import type { Budget } from "../types";
import type { RegisterFilter } from "../Register";

export type Month = {
  month: string;
  income: number;
  spending: number;
  netIncome: number;
  assets: number;
  debt: number;
  netWorth: number;
  /** What markets changed the investment accounts by that month: their generated Market change lines. */
  market?: number;
  /**
   * Money moved into investment accounts less what came back out of them. It counts as neither
   * spending nor income; it is here instead.
   */
  invested?: number;
  /** Money into budget accounts from outside them. */
  inflow?: number;
  /** Money out of budget accounts, as a positive amount. */
  outflow?: number;
  categories: Record<string, number>;
  incomeSources: Record<string, number>;
  accounts: Record<string, number>;
  /**
   * What each investment account owed its broker at the month's end (cash below zero there, a
   * margin loan). It is in `debt`, and in `assets` on top of the account's balance, which is net of it.
   */
  margin?: Record<string, number>;
};
export type ReportData = {
  months: Month[];
  categories: Record<string, number>;
  incomeSources: Record<string, number>;
  /** Spending by payee, and how many transactions it took. */
  payees?: Record<string, { amount: number; count: number }>;
  /** Unique saved transactions contributing spending, including refunds, across all payees. */
  transactionCount?: number;
  /** Spending on each day that had any. */
  days?: Record<string, number>;
  income: number;
  spending: number;
  /**
   * Money moved into investment accounts less what came back out of them. It counts as neither
   * spending nor income; it is here instead.
   */
  invested?: number;
  ageOfMoney: number | null;
  ageOfMoneyByMonth: Record<string, number | null>;
  /** Balances just before the range starts. */
  openingAccounts?: Record<string, number>;
  /** What each investment account owed its broker just before the range starts. */
  openingMargin?: Record<string, number>;
};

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

export const SERIES = (i: number) => `var(--series-${i + 1})`;
export const OTHER = "var(--series-other)";
export const fmt = (n: number) => money(n, { symbol: true });
export const sum = (values: number[]) => values.reduce((n, v) => n + v, 0);
export const share = (n: number, total: number) => (total > 0 ? ltr(`${((n / total) * 100).toFixed(1)}%`) : "—");
// The sign stays with the amount in Arabic too.
export const signed = (n: number) => plusMoney(n);
/** How a signed figure is tinted: gains and growth green, losses red. */
export const toned = (n: number) => (n < 0 ? "negative" : n > 0 ? "positive" : undefined);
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
 * Fixed widths for a report table: a label column, value columns sharing one width, and spare
 * room. `value` is the least a value column is wide, for headings longer than the amounts. With
 * `grow`, that value column (0 the first) takes the spare room instead, never narrower than the
 * others: a text column whose rows say more than a name (the Forecast's payee and its notes).
 */
export function useReportColumns(id: string, values: number, label = 170, value = 112, grow?: number) {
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
  const widths: (number | null)[] = [columns.widths.label, ...Array<number>(values).fill(columns.widths.value)];
  if (grow === undefined) widths.push(null);
  else widths[grow + 1] = null;
  return {
    grip: columns.grip,
    cols: <colgroup ref={group}>{widths.map((width, index) => <col key={index} style={width === null ? undefined : { width }} />)}</colgroup>,
    style: { minWidth: tableWidth(widths) + (grow === undefined ? 0 : columns.widths.value) },
  };
}

export type Tile = { label: string; value: ReactNode; note?: ReactNode; tone?: "negative" | "positive" };
/** The headline figures of a report. */
export function Tiles({ items }: { items: Tile[] }) {
  // The first figures simply show; later ones fade in.
  const changed = useChanged(items.map((t) => (typeof t.value === "string" || typeof t.value === "number" ? t.value : "")).join("\u0001"));
  return (
    <dl className="report-tiles">
      {items.map((t) => (
        <div key={t.label}>
          <dt>{t.label}</dt>
          {/* A new figure fades in over the last one's place. */}
          <dd key={typeof t.value === "string" || typeof t.value === "number" ? t.value : undefined} className={`${changed ? "fresh " : ""}${t.tone ?? ""}`}>
            {t.value}
          </dd>
          {t.note && <dd className="tile-note">{t.note}</dd>}
        </div>
      ))}
    </dl>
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
  children,
  className = "",
}: {
  title: ReactNode;
  aside?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`panel report-panel ${className}`}>
      <div className="panel-title">
        <h2>{title}</h2>
        {aside && <span className="num">{aside}</span>}
      </div>
      {children}
    </section>
  );
}
