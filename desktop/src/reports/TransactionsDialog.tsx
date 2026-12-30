import { useMemo } from "react";
import { ArrowRight, Download } from "lucide-react";
import { Modal } from "../forms";
import { formatDate, money } from "../format";
import { engineRead } from "../bridge";
import { Steady, useOpenWhenReady, usePageData } from "../ui";
import { subcategoryIndex, subcategoryName, subcategoryPath, type SubcategorySelector } from "../categories";
import { SubcategoryRows, useExportSubcategories, type SubcategoryBreakdown, type SubcategoryRequest } from "./subcategoryBreakdown";
import { TransactionLines, type ActivityLine } from "../TransactionLines";
import { UNCATEGORIZED_CATEGORY } from "../accounting";
import { NEEDS_CATEGORY } from "../uncategorized";
import type { Budget } from "../types";
import { t, useLanguage } from "../i18n";

/** Which transactions a report figure is made of. Dates are ISO days, inclusive. */
export type LineQuery = {
  from: string;
  to: string;
  payee?: string;
  /** Only these categories (spending). */
  categoryIds?: Set<string>;
  /** Income: money to Ready to Assign instead of spending. */
  income?: boolean;
  /** Only these budget accounts; empty means all. */
  accountIds?: Set<string>;
  /**
   * With exactly one category: only its plain lines (`none`) or one child's, matched on the line
   * itself. Never applies to more than one category: such a query finds nothing.
   */
  subcategory?: SubcategorySelector;
};

/**
 * A report figure's line as the engine lists it (reports.rs `Contribution`): spending positive,
 * refunds negative; an income source's, money received positive and its category empty.
 */
export type Contribution = {
  /** The saved record to open, even for a transfer's leg. */
  transactionId: string;
  date: string;
  /** The budget account the line is in. */
  accountId: string;
  categoryId: string;
  payee: string;
  memo: string;
  amount: number;
  /** The saved record's id and the split's position in it. */
  lineKey: string;
  /** The subcategory the line counts under, absent for the parent's own. */
  subcategoryId?: string;
};

/** A report figure's lines with what they add up to (reports.rs `Drill`, the `reportDrill` read). */
export type Drill = {
  /** Newest first, as the register lists them. */
  items: Contribution[];
  /** Spending positive, or an income source's money received. */
  total: number;
  /** Distinct saved transactions among the lines. */
  transactionCount: number;
  /** `total` a transaction, rounded half up; null without lines. */
  average: number | null;
  /** With a subcategory chosen, the whole category's total beside it. */
  whole?: number;
};

/**
 * What the engine's `reportDetails` and `reportDrill` reads are asked for a figure (commands.rs):
 * the report filter for the months `from` to `to`, and the figure's dimension and key. An income
 * source's figure is the source (its payee), whatever categories are chosen; a payee's the payee;
 * a day's (`from` and `to` the same day) the day; one category's the category, with the
 * subcategory chosen in it. Null when nothing can match: no categories chosen, a child chosen
 * without its one category, or a figure the engine has no dimension for.
 */
export function detailsRequest(q: LineQuery, months = { from: q.from.slice(0, 7), to: q.to.slice(0, 7) }): Record<string, unknown> | null {
  if (q.income) {
    if (q.payee === undefined || q.subcategory) return null;
    return { ...months, accountIds: [...(q.accountIds ?? [])], categoryIds: [], dimension: "income", key: q.payee };
  }
  if (q.categoryIds && !q.categoryIds.size) return null;
  const single = q.categoryIds?.size === 1 ? [...q.categoryIds][0] : undefined;
  const of = q.payee !== undefined ? { dimension: "payee", key: q.payee }
    : q.from === q.to ? { dimension: "day", key: q.from }
    : single !== undefined ? { dimension: "category", key: single }
    : null;
  if (!of || (q.subcategory && of.dimension !== "category")) return null;
  return {
    ...months,
    accountIds: [...(q.accountIds ?? [])],
    categoryIds: of.dimension === "category" ? [] : [...(q.categoryIds ?? [])],
    ...of,
    ...(q.subcategory ? { subcategory: q.subcategory } : {}),
  };
}

const readDetails = (budget: Budget, params: Record<string, unknown>, signal?: AbortSignal) =>
  engineRead<Contribution[]>(budget, "reportDetails", params, signal);
const readDrill = (budget: Budget, params: Record<string, unknown>, signal?: AbortSignal) =>
  engineRead<Drill>(budget, "reportDrill", params, signal);
/** What a figure nothing can match is made of. */
const NO_LINES: Drill = { items: [], total: 0, transactionCount: 0, average: null };

/**
 * The engine's lines as the dialog lists them, newest first as the engine gives them (and as the
 * register lists them): names, and amounts signed from the budget's side, as the register shows
 * them (`income`: money received is money in, and Unassigned's).
 */
function engineLines(b: Budget, lines: readonly Contribution[], income: boolean): ActivityLine[] {
  const accounts = new Map(b.accounts.map((a) => [a.id, a.name]));
  const categories = new Map(b.categories.map((c) => [c.id, c.name]));
  const transactions = new Map(b.transactions.map((tx) => [tx.id, tx]));
  const index = subcategoryIndex(b);
  return lines.map((c) => {
    const tx = transactions.get(c.transactionId);
    const split = tx?.splits[Number(c.lineKey.slice(c.lineKey.lastIndexOf(":") + 1))];
    // Money moved across the budget's edge reads as a transfer, named for the account on the other side.
    const other = split?.transferAccountId ?? tx?.transferAccountId;
    const peer = other && tx ? (c.accountId === tx.accountId ? other : tx.accountId) : undefined;
    const child = c.subcategoryId ? index.get(c.subcategoryId) : undefined;
    const category = categories.get(c.categoryId) ?? "";
    return {
      key: c.lineKey,
      date: c.date,
      payee: peer ? t("Transfer: {account}", { account: accounts.get(peer) ?? "" }) : c.payee || t("No payee"),
      account: accounts.get(c.accountId) ?? "",
      memo: c.memo,
      amount: income ? c.amount : -c.amount,
      category: income ? t("Unassigned")
        : c.categoryId === UNCATEGORIZED_CATEGORY ? t(NEEDS_CATEGORY) : child ? subcategoryPath(category, subcategoryName(index, child)) : category,
    };
  });
}

/**
 * The transactions a report figure is made of, for the register it opens (`reportQuery`), within
 * the register's own months (blank: from the budget's first transaction to its last), as the
 * engine lists them (`reportDetails`). A day's figure stays that day's. Undefined until the
 * engine's answer is in.
 */
export function useReportTransactionIds(budget: Budget, q: LineQuery | undefined, from: string, to: string): Set<string> | undefined {
  const months = useMemo(() => {
    if (!q || (from && to)) return { from: (from || q?.from || "").slice(0, 7), to: (to || q?.to || "").slice(0, 7) };
    let first = q.from, last = q.to;
    for (const tx of budget.transactions) {
      if (tx.date < first) first = tx.date;
      if (tx.date > last) last = tx.date;
    }
    return { from: (from || first).slice(0, 7), to: (to || last).slice(0, 7) };
  }, [budget.transactions, q, from, to]);
  const params = q ? detailsRequest(q, months) : null;
  const page = usePageData<Contribution[]>("reportDetails", params, params ? (signal) => readDetails(budget, params, signal) : null, [budget]);
  const lines = !q ? null : !params ? NO_LINES.items : page.data;
  return useMemo(() => (lines ? new Set(lines.map((c) => c.transactionId)) : undefined), [lines]);
}

/**
 * The transactions behind a report figure, with their total, and a way into the register. A
 * category's figure with subcategories (`breakdown`) lists its rows above the lines; choosing one
 * narrows the lines, the tiles and the register it opens to that row.
 */
export function TransactionsDialog({
  budget,
  title,
  query,
  onClose,
  onOpenRegister,
  breakdown,
  onSubcategory,
}: {
  budget: Budget;
  title: string;
  query: LineQuery;
  onClose: () => void;
  onOpenRegister: () => void;
  /** The category's rows to read, or null when the figure has none to show. */
  breakdown?: SubcategoryRequest | null;
  onSubcategory?: (s: SubcategorySelector | undefined) => void;
}) {
  const exportRows = useExportSubcategories(budget);
  // Keyed by what they're of; the budget as it stands makes them out of date, and they're read again.
  const { subcategory: _, ...whole } = breakdown ?? ({} as Partial<SubcategoryRequest>);
  const rows = usePageData<SubcategoryBreakdown>(
    "subcategories",
    JSON.stringify(whole),
    breakdown ? (signal) => engineRead<SubcategoryBreakdown>(budget, "subcategoryBreakdown", whole, signal) : null,
    [budget],
  );
  // The figure's lines, their total, count and average, as the engine works them out
  // (`reportDrill`): spending as a positive amount spent, income as received.
  const params = detailsRequest(query);
  const drill = usePageData<Drill>("reportDrill", params, params ? (signal) => readDrill(budget, params, signal) : null, [budget]);
  const language = useLanguage();
  const figures = !params ? NO_LINES : drill.data;
  const lines = useMemo(() => (figures ? engineLines(budget, figures.items, !!query.income) : null), [budget, figures, query.income, language]);
  const error = params ? drill.error : undefined;
  const reload = drill.reload;
  // It opens with its figures, and another subcategory's take the last one's place in one step.
  const waiting = !figures && !error;
  if (!useOpenWhenReady(!waiting)) return null;
  return (
    <Modal title={title} close={onClose} wide>
      <div className="txn-dialog">
        <p className="muted txn-dialog-range">
          {query.from === query.to ? formatDate(query.from) : `${formatDate(query.from)} – ${formatDate(query.to)}`}
          {query.accountIds?.size ? ` · ${t("chosen accounts")}` : ""}
        </p>
        <Steady waiting={waiting}>
        <dl className="txn-dialog-figures">
          <div>
            <dt>{query.income ? t("Received") : t("Spent")}</dt>
            <dd>{figures ? money(figures.total, { symbol: true }) : "—"}</dd>
          </div>
          <div>
            <dt>{t("Transactions")}</dt>
            <dd>{figures ? figures.transactionCount : "—"}</dd>
          </div>
          <div>
            <dt>{t("Average")}</dt>
            <dd>{figures?.average != null ? money(figures.average, { symbol: true }) : "—"}</dd>
          </div>
        </dl>
        </Steady>
        {breakdown && (
          <SubcategoryRows
            data={rows.data}
            current={rows.current}
            error={rows.error}
            selected={query.subcategory}
            onSelect={(s) => onSubcategory?.(s)}
            onRetry={rows.reload}
          />
        )}
        <Steady waiting={waiting}>
        {error && !lines ? (
          <p className="form-error" role="alert">
            {error}{" "}
            <button type="button" className="link-button" onClick={reload}>{t("Try again")}</button>
          </p>
        ) : !lines ? null : lines.length ? (
          <TransactionLines lines={lines} label={t("{title} transactions", { title })} showCategory maxHeight={440} />
        ) : (
          <p className="muted activity-empty">{t("No transactions.")}</p>
        )}
        </Steady>
        <div className="modal-actions">
          {breakdown && (
            // The rows chosen: all of them, or the one selected.
            <button className="secondary start" disabled={!rows.current}
              onClick={() => void exportRows({ ...breakdown, ...(query.subcategory ? { subcategory: query.subcategory } : {}) })}>
              <Download size={14} /> {t("Export CSV")}
            </button>
          )}
          <button className="secondary" onClick={onOpenRegister}>
            {t("Open in register")} <ArrowRight size={14} />
          </button>
          <button className="primary" onClick={onClose}>
            {t("Done")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
