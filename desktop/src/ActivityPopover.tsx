import { useEffect, useMemo, useState, type RefObject } from "react";
import { ArrowRight } from "lucide-react";
import { Popover, useOpenWhenReady, usePageData, warmPage } from "./ui";
import { money, monthName, shiftMonth } from "./format";
import { engineRead } from "./bridge";
import { TransactionLines, type ActivityLine } from "./TransactionLines";
import type { Budget } from "./types";
import { subcategoryIndex, type SubcategorySelector } from "./categories";
import { rowName, selectorOf, type SubcategoryRow } from "./reports/subcategoryBreakdown";
import { t, tn, useLanguage } from "./i18n";

export type { ActivityLine };

/**
 * A line of a category's Activity as the engine counts it (category_activity.rs): categorized money
 * in a budget account, or a line of a transfer between a budget and a tracking account, signed from
 * the budget side. `accountId` is the budget side and `transferAccountId` the other.
 */
export type CategoryActivityLine = {
  transactionId: string;
  splitIndex: number;
  date: string;
  /** The line's payee, else the transaction's; empty when neither has one. */
  payee: string;
  accountId: string;
  transferAccountId?: string;
  memo: string;
  amount: number;
};

/**
 * The transactions behind a category's Activity for a month, newest first, the engine's
 * (`categoryActivity`): undefined until they're in. Not for a card payment category, whose activity
 * is the card's spending and payments.
 */
function useCategoryActivity(budget: Budget, categoryId: string, month: string) {
  const page = usePageData<{ lines: CategoryActivityLine[] }>(
    "category-activity",
    { categoryId, month },
    (signal) => engineRead<{ lines: CategoryActivityLine[] }>(budget, "categoryActivity", { categoryId, month }, signal),
    [budget.transactions, budget.accounts, budget.categories],
  );
  return { lines: page.data?.lines, error: page.error, reload: page.reload };
}

/**
 * What the budget's subcategory rows need from a month's lines, in one pass (Request 35): the
 * archived children a line of the month resolves to (archived ones show only with spending). Null
 * when the budget has no subcategories, so a budget without them pays nothing.
 */
export type MonthDetail = { archivedSpent: Map<string, Set<string>> };
export function monthDetail(b: Budget, month: string): MonthDetail | null {
  const index = subcategoryIndex(b);
  if (!index.list.length) return null;
  const archivedSpent = new Map<string, Set<string>>();
  if (!index.list.some((s) => s.archived)) return { archivedSpent };
  for (const tx of b.transactions) {
    if (!tx.date.startsWith(month)) continue;
    for (const s of tx.splits) {
      if (!s.categoryId || typeof s.subcategoryId !== "string" || !s.amount) continue;
      const found = index.resolve(tx, s);
      if (found.kind !== "valid" || !found.subcategory.archived) continue;
      const set = archivedSpent.get(s.categoryId) ?? new Set<string>();
      set.add(found.subcategory.id);
      archivedSpent.set(s.categoryId, set);
    }
  }
  return { archivedSpent };
}

/** A category's spending by subcategory in a budget month beside its Activity (breakdown.rs
 * `CategoryActivity`): every eligible account and no report's exclusions. */
export type CategorySpending = {
  total: number;
  rows: SubcategoryRow[];
  /** The category's budget Activity (spending negative). */
  activity: number;
  /** What Activity counts that Spending leaves out (money moved to or from investments): `activity + total`. */
  excluded: number;
  /** The category's own row beside its subcategories, as spending: its Activity less what they spent. */
  own: number;
};
export type MonthSpending = { month: string; categories: Record<string, CategorySpending> };
/**
 * The month's spending by subcategory of every category that has any (Request 35, plan section
 * 4.2): one read (`subcategoryActivity`), shared by the budget's rows and the Activity popover
 * however many categories are open. Read again when what it's worked out from changes: not
 * assignments, so typing an amount reads nothing. No month reads nothing.
 */
export const useMonthSpending = (budget: Budget, month: string | null) =>
  usePageData<MonthSpending>("subcategory-activity", month, month === null ? null : readSpending(budget, month), spendingOf(budget));
const readSpending = (budget: Budget, month: string) => (signal: AbortSignal) => engineRead<MonthSpending>(budget, "subcategoryActivity", { month }, signal);
const spendingOf = (budget: Budget) => [budget.transactions, budget.accounts, budget.categories, budget.subcategories, budget.investments];
/** Works out the months either side ahead while rows are open (`on`), so going to one finds them. */
export function useMonthSpendingAhead(budget: Budget, month: string, on: boolean) {
  const deps = spendingOf(budget);
  useEffect(() => {
    if (!on) return;
    const stops = [-1, 1].map((step) => shiftMonth(month, step)).map((m) => warmPage("subcategory-activity", m, readSpending(budget, m), deps, { after: 300 }));
    return () => stops.forEach((stop) => stop());
    // `deps` are the budget's own.
  }, [on, month, ...deps]);
}

/**
 * The Activity a category's budget figure links to: its lines and total as the budget counts them,
 * unchanged. With subcategories, its **Spending** by child as well, which is narrower: money moved
 * to or from investments is Activity, not Spending, and the difference is said. A child chosen
 * there is what View in register opens on (`onOpenRegister`'s selector); nothing here shows a
 * child's available, assigned or progress, which are the category's alone.
 */
export function ActivityPopover({
  budget,
  categoryId,
  categoryName,
  month,
  anchor,
  onClose,
  onOpenRegister,
}: {
  budget: Budget;
  categoryId: string;
  categoryName: string;
  month: string;
  anchor: RefObject<HTMLElement | null>;
  onClose: () => void;
  onOpenRegister: (subcategory?: SubcategorySelector) => void;
}) {
  const activity = useCategoryActivity(budget, categoryId, month);
  // "No payee" and "Transfer: …" are in the language in use. A transfer shows the account on the
  // other side as its payee, under the budget account.
  const language = useLanguage();
  const lines = useMemo(() => {
    const name = (id?: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
    return activity.lines?.map(
      (l): ActivityLine => ({
        key: `${l.transactionId}:${l.splitIndex}`,
        date: l.date,
        payee: l.transferAccountId ? t("Transfer: {account}", { account: name(l.transferAccountId) }) : l.payee || t("No payee"),
        account: name(l.accountId),
        memo: l.memo,
        amount: l.amount,
      }),
    );
  }, [activity.lines, budget.accounts, language]);
  const total = lines?.reduce((n, l) => n + l.amount, 0) ?? 0;
  const detailed = subcategoryIndex(budget).children(categoryId).length > 0;
  const spending = useMonthSpending(budget, detailed ? month : null);
  const [selected, setSelected] = useState<SubcategorySelector | undefined>(undefined);
  const data = spending.data?.categories[categoryId];
  // A child that's gone from the rows (relabeled meanwhile) falls back to the whole category.
  const chosen = selected && data?.rows.some((r) => same(selected, r.subcategoryId)) ? selected : undefined;
  // What Activity counts that Spending leaves out (money moved to or from investments), the engine's.
  const excluded = data?.excluded ?? 0;
  // It opens with its lines, as tall as they make it, rather than empty and then growing.
  const ready = (!!lines || !!activity.error) && (!detailed || !!spending.data || !!spending.error);
  if (!useOpenWhenReady(ready)) return null;
  return (
    <Popover open onClose={onClose} anchor={anchor} placement="bottom-end" label={t("{name} activity", { name: categoryName })} className="activity-popover">
      <div className="activity-head">
        <strong>{categoryName}</strong>
        <span className="muted">{t("Activity in {month}", { month: monthName(month) })}</span>
      </div>
      {detailed && (
        <ActivitySpending
          data={data}
          current={spending.current}
          error={spending.error}
          excluded={excluded}
          selected={chosen}
          onSelect={setSelected}
          onRetry={spending.reload}
        />
      )}
      {!lines ? (
        activity.error ? (
          <p className="muted activity-empty" role="status">
            {activity.error} <button className="link-button" onClick={activity.reload}>{t("Retry")}</button>
          </p>
        ) : (
          <div className="activity-list" aria-busy="true" />
        )
      ) : lines.length ? (
        <TransactionLines lines={lines} label={t("{name} transactions", { name: categoryName })} />
      ) : (
        <p className="muted activity-empty">{t("No transactions in this category this month.")}</p>
      )}
      <div className="activity-foot">
        <span>
          {lines && tn(lines.length, "{count} transaction · {amount}", "{count} transactions · {amount}", { amount: <strong>{money(total)}</strong> })}
        </span>
        <button className="link-button" data-autofocus onClick={() => onOpenRegister(chosen)}>
          {t("View in register")} <ArrowRight size={13} />
        </button>
      </div>
    </Popover>
  );
}

const same = (s: SubcategorySelector | undefined, child: string | null) =>
  !!s && (child === null ? s.mode === "none" : s.mode === "id" && s.id === child);

/** The Spending rows: the subtotal, a row per child and No subcategory, each chosen like a tab. */
function ActivitySpending({
  data,
  current,
  error,
  excluded,
  selected,
  onSelect,
  onRetry,
}: {
  data: CategorySpending | undefined;
  current: boolean;
  error: string | undefined;
  excluded: number;
  selected: SubcategorySelector | undefined;
  onSelect: (s: SubcategorySelector | undefined) => void;
  onRetry: () => void;
}) {
  if (error && !data)
    return (
      <div className="activity-spending" role="status">
        <p className="muted">
          {t("Couldn't work out the subcategories.")} <button className="link-button" onClick={onRetry}>{t("Retry")}</button>
        </p>
      </div>
    );
  if (!data) return <div className="activity-spending" aria-busy="true" />;
  const option = (key: string, label: string, amount: number, pressed: boolean, choose: () => void, archived = false) => (
    <button key={key} type="button" className={`activity-spending-row${pressed ? " selected" : ""}`} aria-pressed={pressed} disabled={!current} onClick={choose}>
      <span className="activity-spending-name">
        {label}
        {archived && <span className="muted"> · {t("Archived")}</span>}
      </span>
      <span className="num">{money(amount)}</span>
    </button>
  );
  return (
    <div className="activity-spending" role="group" aria-label={t("Spending by Subcategory")} aria-busy={!current || undefined}>
      {option("all", t("Spending"), data.total, !selected, () => onSelect(undefined))}
      {data.rows.map((row) =>
        option(row.subcategoryId ?? "", rowName(row), row.amount, same(selected, row.subcategoryId), () => onSelect(same(selected, row.subcategoryId) ? undefined : selectorOf(row)), row.archived),
      )}
      {excluded !== 0 && (
        <p className="muted activity-spending-note">
          {/* Unsigned: the words already say "to or from". */}
          {t("Activity also counts {amount} moved to or from investments, which Spending leaves out.", { amount: money(Math.abs(excluded)) })}
        </p>
      )}
      {error && (
        <p className="muted" role="status">
          {t("Couldn't work out the subcategories.")} <button className="link-button" onClick={onRetry}>{t("Retry")}</button>
        </p>
      )}
    </div>
  );
}
