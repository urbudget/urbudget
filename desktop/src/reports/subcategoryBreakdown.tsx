import { Download } from "lucide-react";
import { money } from "../format";
import { subcategoryIndex } from "../categories";
import type { SubcategorySelector } from "../categories";
import type { Budget } from "../types";
import { formatCount, t } from "../i18n";
import type { CSSProperties } from "react";

/**
 * A category's spending by subcategory (Request 35), as `spending::breakdown` works it out in
 * Rust: the parent's total, a row per child and one for its own spending, signed (refunds are
 * negative), with their contributing lines. Rows only: the lines the dialog lists are the
 * engine's `reportDetails`, narrowed by the same selector (TransactionsDialog's `detailsRequest`).
 */
export type SubcategoryRequest = {
  from: string;
  to: string;
  accountIds: string[];
  categoryIds: string[];
  parentCategoryId: string;
  subcategory?: SubcategorySelector;
};
export type SubcategoryRow = {
  /** Null for the category's own spending (No subcategory). */
  subcategoryId: string | null;
  name?: string;
  archived?: boolean;
  /** Its place among same-named children, when the name is shared. */
  ordinal?: number;
  amount: number;
  transactionCount: number;
  lineCount: number;
};
export type SubcategoryLine = {
  transactionId: string;
  lineKey: string;
  date: string;
  accountId: string;
  categoryId: string;
  subcategoryId: string | null;
  payee: string;
  memo: string;
  amount: number;
};
export type SubcategoryBreakdown = {
  parentCategoryId: string;
  from: string;
  to: string;
  total: number;
  transactionCount: number;
  lineCount: number;
  rows: SubcategoryRow[];
  lines: SubcategoryLine[];
  selected?: { detail: "all" | "plain" | "child"; subcategoryId: string | null; amount: number; transactionCount: number; lineCount: number };
};

/** Whether a category's detail is worth showing: it has children, or a line names one. */
export function hasDetail(b: Budget, categoryId: string) {
  const index = subcategoryIndex(b);
  return index.children(categoryId).length > 0 ||
    b.transactions.some((tx) => tx.splits.some((s) => s.categoryId === categoryId && typeof s.subcategoryId === "string"));
}

/**
 * The selector as it still reads in this budget: a child of `parent` (archived ones too), plain,
 * or nothing when the child is gone or belongs elsewhere now (the dialog falls back to the parent).
 */
export function currentSelector(b: Budget, parent: string, s: SubcategorySelector | undefined): SubcategorySelector | undefined {
  if (!s) return undefined;
  if (s.mode === "none") return s;
  return subcategoryIndex(b).get(s.id)?.categoryId === parent ? s : undefined;
}

const same = (a: SubcategorySelector | undefined, row: SubcategoryRow) =>
  !!a && (row.subcategoryId === null ? a.mode === "none" : a.mode === "id" && a.id === row.subcategoryId);
export const selectorOf = (row: SubcategoryRow): SubcategorySelector =>
  row.subcategoryId === null ? { mode: "none" } : { mode: "id", id: row.subcategoryId };

/** A row's name: the child's, with its place when another has the same name, or No subcategory. */
export function rowName(row: Pick<SubcategoryRow, "subcategoryId" | "name" | "ordinal">) {
  if (row.subcategoryId === null) return t("No subcategory");
  const name = row.name ?? row.subcategoryId;
  return row.ordinal ? `${name} (${row.ordinal})` : name;
}

/**
 * The breakdown above a category's lines: All transactions, then each row, chosen like tabs; the
 * choice narrows the lines below. Held rows of an older snapshot can't be chosen; a failed read
 * says so with Retry. Export saves the rows by month as CSV.
 */
export function SubcategoryRows({
  data,
  current,
  error,
  selected,
  onSelect,
  onRetry,
  onExport,
}: {
  data: SubcategoryBreakdown | undefined;
  current: boolean;
  error: string | undefined;
  selected: SubcategorySelector | undefined;
  onSelect: (s: SubcategorySelector | undefined) => void;
  onRetry: () => void;
  onExport: () => void;
}) {
  // Retry as the held rows' failure has it: a link after the words, not a button across the box.
  if (error && !data)
    return (
      <div className="subcategory-rows" role="status">
        <p className="muted">{t("Couldn't work out the subcategories.")} <button className="link-button" onClick={onRetry}>{t("Retry")}</button></p>
      </div>
    );
  if (!data) return <div className="subcategory-rows" aria-busy="true" />;
  // The counts' column as wide as the longest, for every row's to line up.
  const countWidth = `${Math.max(3, ...[data.transactionCount, ...data.rows.map((r) => r.transactionCount)].map((n) => formatCount(n).length))}ch`;
  const option = (key: string, label: string, amount: number, count: number | null, pressed: boolean, choose: () => void, archived = false) => (
    <button
      key={key}
      type="button"
      className={`subcategory-row${pressed ? " selected" : ""}`}
      aria-pressed={pressed}
      disabled={!current}
      onClick={choose}
    >
      <span className="subcategory-name">
        {label}
        {archived && <span className="muted"> · {t("Archived")}</span>}
      </span>
      <span className={`subcategory-amount${amount < 0 ? " negative" : ""}`}>{money(amount, { symbol: true })}</span>
      {count !== null && <span className="muted subcategory-count">{formatCount(count)}</span>}
    </button>
  );
  return (
    <div className="subcategory-rows" role="group" aria-label={t("Subcategories")} aria-busy={!current || undefined} style={{ "--count-width": countWidth } as CSSProperties}>
      {option("all", t("All transactions"), data.total, data.transactionCount, !selected, () => onSelect(undefined))}
      {data.rows.map((row) =>
        option(row.subcategoryId ?? "", rowName(row), row.amount, row.transactionCount, same(selected, row), () => onSelect(selectorOf(row)), row.archived),
      )}
      {error && <p className="muted" role="status">{t("Couldn't work out the subcategories.")} <button className="link-button" onClick={onRetry}>{t("Retry")}</button></p>}
      <button type="button" className="secondary subcategory-export" onClick={onExport} disabled={!current}>
        <Download size={14} /> {t("Export CSV")}
      </button>
    </div>
  );
}
