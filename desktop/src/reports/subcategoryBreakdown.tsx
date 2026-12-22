import { api } from "../bridge";
import { errorText, money } from "../format";
import { subcategoryIndex } from "../categories";
import type { SubcategorySelector } from "../categories";
import type { Budget } from "../types";
import { t } from "../i18n";
import { useToast } from "../ui";

/**
 * A category's spending by subcategory (Request 35), as `spending::breakdown` works it out in
 * Rust: the parent's total, a row per child and one for its own spending, signed (refunds are
 * negative). The lines the dialog lists are the engine's `reportDrill`, narrowed by the same
 * selector (TransactionsDialog's `detailsRequest`).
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
export type SubcategoryBreakdown = {
  parentCategoryId: string;
  from: string;
  to: string;
  total: number;
  transactionCount: number;
  lineCount: number;
  rows: SubcategoryRow[];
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
export const selectorOf = (row: { subcategoryId: string | null }): SubcategorySelector =>
  row.subcategoryId === null ? { mode: "none" } : { mode: "id", id: row.subcategoryId };

/** A row's name: the child's, with its place when another has the same name, or No subcategory. */
export function rowName(row: { subcategoryId: string | null; name?: string; ordinal?: number }) {
  if (row.subcategoryId === null) return t("No subcategory");
  const name = row.name ?? row.subcategoryId;
  return row.ordinal ? `${name} (${row.ordinal})` : name;
}

/** Saves a category's rows by month as CSV (all of them, or the one `request` chooses), and says where. */
export function useExportSubcategories(budget: Budget) {
  const toast = useToast();
  return async (request: SubcategoryRequest) => {
    const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
    try {
      const path = await api.exportSubcategories(budget, request);
      if (path) toast({ message: t("Report exported."), action: { label: t("Show in folder"), onClick: () => void api.reveal(path).catch(fail) } });
    } catch (e) {
      fail(e);
    }
  };
}

/**
 * The choice above a category's lines: All transactions, then each row, chosen like tabs; it
 * narrows the lines below. Held rows of an older snapshot can't be chosen; a failed read says so
 * with Retry.
 */
export function SubcategoryRows({
  data,
  current,
  error,
  selected,
  onSelect,
  onRetry,
}: {
  data: SubcategoryBreakdown | undefined;
  current: boolean;
  error: string | undefined;
  selected: SubcategorySelector | undefined;
  onSelect: (s: SubcategorySelector | undefined) => void;
  onRetry: () => void;
}) {
  const failed = error && (
    <p className="muted" role="status">{t("Couldn't work out the subcategories.")} <button className="link-button" onClick={onRetry}>{t("Retry")}</button></p>
  );
  if (!data) return <div className="subcategory-rows" aria-busy={!error || undefined}>{failed}</div>;
  const option = (key: string, label: string, amount: number, pressed: boolean, choose: () => void, archived = false) => (
    <button key={key} type="button" className="subcategory-row" aria-pressed={pressed} disabled={!current} onClick={choose}>
      <span className="subcategory-name">
        {label}
        {archived && <span className="muted"> · {t("Archived")}</span>}
      </span>
      <span className="subcategory-amount">{money(amount, { symbol: true })}</span>
    </button>
  );
  return (
    <div className="subcategory-rows" role="group" aria-label={t("Subcategories")} aria-busy={!current || undefined}>
      {option("all", t("All transactions"), data.total, !selected, () => onSelect(undefined))}
      {data.rows.map((row) => option(row.subcategoryId ?? "", rowName(row), row.amount, same(selected, row), () => onSelect(selectorOf(row)), row.archived))}
      {failed}
    </div>
  );
}
