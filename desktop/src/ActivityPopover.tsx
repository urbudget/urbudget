import { useMemo, useState, type RefObject } from "react";
import { ArrowRight } from "lucide-react";
import { Popover, usePageData } from "./ui";
import { money, monthName } from "./format";
import { read } from "./bridge";
import { TransactionLines, type ActivityLine } from "./TransactionLines";
import { newestFirst } from "./order";
import type { Account, Budget, Transaction } from "./types";
import { onBudget as inBudget } from "./accounts";
import { subcategoryIndex, type SubcategorySelector } from "./categories";
import { hasDetail, rowName, selectorOf, type SubcategoryBreakdown, type SubcategoryRequest } from "./reports/subcategoryBreakdown";
import { t, tn, useLanguage } from "./i18n";

export type { ActivityLine };
export const onBudget = (a?: Account) => !!a && inBudget(a);

/**
 * A line's part of its category's Activity, counted the way the budget engine counts it: categorized
 * money in a budget account, or a transfer between a budget and a tracking account (signed from the
 * budget side). Null for a line Activity leaves out.
 */
function activityPart(
  accounts: Map<string, Account>,
  tx: Transaction,
  s: Transaction["splits"][number],
): { amount: number; transfer: { from: boolean; other: string } | null } | null {
  const other = s.transferAccountId ?? tx.transferAccountId;
  if (other) {
    // Only transfers that cross into or out of the budget carry a category.
    const fromBudget = onBudget(accounts.get(tx.accountId));
    if (fromBudget === onBudget(accounts.get(other))) return null;
    return { amount: fromBudget ? s.amount : -s.amount, transfer: { from: fromBudget, other } };
  }
  return onBudget(accounts.get(tx.accountId)) ? { amount: s.amount, transfer: null } : null;
}

/**
 * The transactions behind a category's Activity for a month, counted the way the budget
 * engine counts them: categorized money in budget accounts, plus transfers between a budget
 * and a tracking account (signed from the budget side). Not for credit card payment
 * categories, whose activity is the card's spending and payments.
 */
export function categoryActivity(b: Budget, categoryId: string, month: string): ActivityLine[] {
  const accounts = new Map(b.accounts.map((a) => [a.id, a]));
  const name = (id: string | null | undefined) => accounts.get(id ?? "")?.name ?? "";
  const lines: { line: ActivityLine; t: Transaction }[] = [];
  for (const tx of b.transactions) {
    if (!tx.date.startsWith(month)) continue;
    tx.splits.forEach((s, i) => {
      if (s.categoryId !== categoryId) return;
      const part = activityPart(accounts, tx, s);
      if (!part) return;
      let payee = s.payee || tx.payee || t("No payee"),
        account = name(tx.accountId);
      if (part.transfer) {
        const { from, other } = part.transfer;
        payee = t("Transfer: {account}", { account: name(from ? other : tx.accountId) });
        account = name(from ? tx.accountId : other);
      }
      lines.push({ t: tx, line: { key: `${tx.id}:${i}`, date: tx.date, payee, account, memo: s.memo || tx.memo, amount: part.amount } });
    });
  }
  // Newest first, like the register.
  return newestFirst(lines, (l) => l.t).map((l) => l.line);
}

/**
 * What the budget's subcategory rows need from a month's lines, in one pass (Request 35): each
 * category's Activity as `categoryActivity` adds it up, and the archived children a line of the
 * month resolves to (archived ones show only with spending). Null when the budget has no
 * subcategories, so a budget without them pays nothing.
 */
export type MonthDetail = { activity: Map<string, number>; archivedSpent: Map<string, Set<string>> };
export function monthDetail(b: Budget, month: string): MonthDetail | null {
  const index = subcategoryIndex(b);
  if (!index.list.length) return null;
  const accounts = new Map(b.accounts.map((a) => [a.id, a]));
  const activity = new Map<string, number>();
  const archivedSpent = new Map<string, Set<string>>();
  const archived = index.list.some((s) => s.archived);
  for (const tx of b.transactions) {
    if (!tx.date.startsWith(month)) continue;
    for (const s of tx.splits) {
      if (!s.categoryId) continue;
      const part = activityPart(accounts, tx, s);
      if (part) activity.set(s.categoryId, (activity.get(s.categoryId) ?? 0) + part.amount);
      if (!archived || typeof s.subcategoryId !== "string" || !s.amount) continue;
      const found = index.resolve(tx, s);
      if (found.kind !== "valid" || !found.subcategory.archived) continue;
      const set = archivedSpent.get(s.categoryId) ?? new Set<string>();
      set.add(found.subcategory.id);
      archivedSpent.set(s.categoryId, set);
    }
  }
  return { activity, archivedSpent };
}

/** The read behind a category's Activity by subcategory for a budget month (plan section 4.2):
 * the engine's `subcategoryBreakdown` for that month, every eligible account and no report's
 * exclusions. The Activity popover and the budget's subcategory rows share it, one read per
 * category, month and revision (`BREAKDOWN_PAGE`, `breakdownDeps`). */
export const monthBreakdownRequest = (categoryId: string, month: string): SubcategoryRequest =>
  ({ from: month, to: month, accountIds: [], categoryIds: [], parentCategoryId: categoryId });
export const BREAKDOWN_PAGE = "activity-subcategories";
/** What a breakdown is worked out from: not assignments, so typing an amount reads nothing again. */
export const breakdownDeps = (b: Budget): readonly unknown[] => [b.transactions, b.accounts, b.categories, b.subcategories, b.investments];

/**
 * What an ordinary category's Activity reads by subcategory for a budget month (Request 35, plan
 * section 4.2): `monthBreakdownRequest`. Null for a card payment category, or one with no
 * subcategory detail.
 */
export function activityRequest(b: Budget, categoryId: string, month: string): SubcategoryRequest | null {
  const category = b.categories.find((c) => c.id === categoryId);
  if (!category || category.paymentAccountId || !subcategoryIndex(b).canHaveChildren(categoryId) || !hasDetail(b, categoryId)) return null;
  return monthBreakdownRequest(categoryId, month);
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
  // "No payee" and "Transfer: …" are in the language in use.
  const language = useLanguage();
  const lines = useMemo(() => categoryActivity(budget, categoryId, month), [budget.transactions, budget.accounts, categoryId, month, language]);
  const total = lines.reduce((n, l) => n + l.amount, 0);
  const request = useMemo(() => activityRequest(budget, categoryId, month), [budget, categoryId, month]);
  const spending = usePageData<SubcategoryBreakdown>(
    BREAKDOWN_PAGE,
    JSON.stringify(request),
    request ? (signal) => read<SubcategoryBreakdown>(budget, "subcategory_breakdown", { request }, signal) : null,
    breakdownDeps(budget),
  );
  const [selected, setSelected] = useState<SubcategorySelector | undefined>(undefined);
  const data = request ? spending.data : undefined;
  // A child that's gone from the rows (relabeled meanwhile) falls back to the whole category.
  const chosen = selected && data?.rows.some((r) => same(selected, r.subcategoryId)) ? selected : undefined;
  // Spending is positive and Activity signed as the budget counts it: what's left over is movement
  // Spending leaves out (money moved to or from investments).
  const excluded = data && spending.current ? total + data.total : 0;
  return (
    <Popover open onClose={onClose} anchor={anchor} placement="bottom-end" label={t("{name} activity", { name: categoryName })} className="activity-popover">
      <div className="activity-head">
        <strong>{categoryName}</strong>
        <span className="muted">{t("Activity in {month}", { month: monthName(month) })}</span>
      </div>
      {request && (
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
      {lines.length ? (
        <TransactionLines lines={lines} label={t("{name} transactions", { name: categoryName })} />
      ) : (
        <p className="muted activity-empty">{t("No transactions in this category this month.")}</p>
      )}
      <div className="activity-foot">
        <span>
          {tn(lines.length, "{count} transaction · {amount}", "{count} transactions · {amount}", { amount: <strong>{money(total)}</strong> })}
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
  data: SubcategoryBreakdown | undefined;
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
      <span>{money(amount)}</span>
    </button>
  );
  return (
    <div className="activity-spending" role="group" aria-label={t("Spending by subcategory")} aria-busy={!current || undefined}>
      {option("all", t("Spending"), data.total, !selected, () => onSelect(undefined))}
      {data.rows.map((row) =>
        option(row.subcategoryId ?? "", rowName(row), row.amount, same(selected, row.subcategoryId), () => onSelect(same(selected, row.subcategoryId) ? undefined : selectorOf(row)), row.archived),
      )}
      {excluded !== 0 && (
        <p className="muted activity-spending-note">
          {t("Activity also counts {amount} moved to or from investments, which Spending leaves out.", { amount: money(excluded) })}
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
