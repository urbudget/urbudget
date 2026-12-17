import { useMemo } from "react";
import { ArrowRight } from "lucide-react";
import { Modal } from "../forms";
import { errorText, formatDate, money } from "../format";
import { api, read } from "../bridge";
import { usePageData, useToast } from "../ui";
import { subcategoryIndex, subcategoryName, subcategoryPath } from "../categories";
import type { SubcategorySelector } from "../search";
import { SubcategoryRows, type SubcategoryBreakdown, type SubcategoryRequest } from "./subcategoryBreakdown";
import { onBudget } from "../ActivityPopover";
import { TransactionLines, type ActivityLine } from "../TransactionLines";
import { newestFirst } from "../order";
import { effectivePayee, splitRole, UNCATEGORIZED_CATEGORY } from "../accounting";
import { NEEDS_CATEGORY } from "../uncategorized";
import type { Budget, Transaction } from "../types";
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
 * The tracking accounts Reports counts as investments (investments::invested_accounts): those
 * whose holdings have been valued, and those typed as an investment, retirement or other asset.
 * Money moved between them and the budget is neither spending nor income there, but invested.
 */
export function investedAccounts(b: Pick<Budget, "accounts" | "investments">): Set<string> {
  const valued = new Set((b.investments ?? []).filter((h) => h.values?.length).map((h) => h.accountId));
  const typed = (a: Budget["accounts"][number]) => {
    const type = a.accountType ?? a.source?.type;
    return type === "investment" || type === "retirement" || type === "otherAsset";
  };
  return new Set(b.accounts.filter((a) => !onBudget(a) && (valued.has(a.id) || typed(a))).map((a) => a.id));
}

/**
 * The lines behind a report figure: categorized and missing-category spending, or income to
 * Unassigned, including transfers across the budget boundary signed from the budget side.
 * Card payment categories and starting balances never count as period spending or income, nor
 * does money moved to or from an investment account (`investedAccounts`), as in the figures.
 */
function reportEntries(b: Budget, q: LineQuery) {
  const accounts = new Map(b.accounts.map((a) => [a.id, a]));
  const invested = investedAccounts(b);
  const categories = new Map(b.categories.map((c) => [c.id, c]));
  const index = subcategoryIndex(b);
  // A child chosen without its one category can't be told from another's: nothing, never more.
  if (q.subcategory && q.categoryIds?.size !== 1) return [];
  const name = (id: string | null | undefined) => accounts.get(id ?? "")?.name ?? "";
  const lines: { line: ActivityLine; t: Transaction }[] = [];
  for (const tx of b.transactions) {
    if (tx.date < q.from || tx.date > q.to) continue;
    const source = accounts.get(tx.accountId);
    tx.splits.forEach((s, i) => {
      const other = s.transferAccountId ?? tx.transferAccountId;
      let amount = s.amount,
        account = tx.accountId,
        payee = effectivePayee(tx, s) || t("No payee");
      if (other) {
        const fromBudget = onBudget(source);
        if (fromBudget === onBudget(accounts.get(other))) return;
        if (invested.has(fromBudget ? other : tx.accountId)) return;
        amount = fromBudget ? s.amount : -s.amount;
        account = fromBudget ? tx.accountId : other;
        payee = t("Transfer: {account}", { account: name(fromBudget ? other : tx.accountId) });
      } else if (!onBudget(source)) return;
      if (q.accountIds?.size && !q.accountIds.has(account)) return;
      if (q.payee !== undefined && effectivePayee(tx, s) !== q.payee) return;
      const category = s.categoryId ? categories.get(s.categoryId) : undefined;
      const role = splitRole(tx, s, amount);
      if (role === "opening") return;
      if (q.income) {
        if (role !== "income") return;
      } else {
        if (amount === 0) return;
        if (role === "income" || (role === "expense" && (!category || category.paymentAccountId))) return;
        const id = role === "uncategorized" ? UNCATEGORIZED_CATEGORY : category!.id;
        if (q.categoryIds && !q.categoryIds.has(id)) return;
      }
      // The child the line counts under (archived too); a reference that doesn't hold is plain.
      const resolved = index.resolve(tx, s);
      const child = resolved.kind === "valid" ? resolved.subcategory : undefined;
      if (q.subcategory && (q.subcategory.mode === "none" ? child : child?.id !== q.subcategory.id)) return;
      lines.push({
        t: tx,
        line: {
          key: `${tx.id}:${i}`,
          date: tx.date,
          payee,
          account: name(account),
          memo: s.memo || tx.memo,
          amount,
          category: role === "uncategorized" ? t(NEEDS_CATEGORY) : category ? (child ? subcategoryPath(category.name, subcategoryName(index, child)) : category.name) : t("Unassigned"),
        },
      });
    });
  }
  // Newest first, like the register.
  return lines;
}

export const reportLines = (b: Budget, q: LineQuery): ActivityLine[] =>
  newestFirst(reportEntries(b, q), (l) => l.t).map((l) => l.line);

/** Register navigation uses the same split, income and budget-side transfer rules as the figure. */
export const reportTransactionIds = (b: Budget, q: LineQuery) =>
  new Set(reportEntries(b, q).map((entry) => entry.t.id));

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
  const language = useLanguage();
  const toast = useToast();
  // Keyed by what they're of; the budget as it stands makes them out of date, and they're read again.
  const { subcategory: _, ...whole } = breakdown ?? ({} as Partial<SubcategoryRequest>);
  const rows = usePageData<SubcategoryBreakdown>(
    "subcategories",
    JSON.stringify(whole),
    breakdown ? (signal) => read<SubcategoryBreakdown>(budget, "subcategory_breakdown", { request: whole }, signal) : null,
    [budget],
  );
  const exportRows = async () => {
    const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
    try {
      // The rows chosen: all of them, or the one selected.
      const path = breakdown && (await api.exportSubcategories(budget, { ...whole, ...(query.subcategory ? { subcategory: query.subcategory } : {}) } as SubcategoryRequest));
      if (path) toast({ message: t("Report exported."), action: { label: t("Show in folder"), onClick: () => void api.reveal(path).catch(fail) } });
    } catch (e) {
      fail(e);
    }
  };
  const { lines, count } = useMemo(() => {
    const entries = reportEntries(budget, query);
    return {
      lines: newestFirst(entries, (entry) => entry.t).map((entry) => entry.line),
      count: new Set(entries.map((entry) => entry.t.id)).size,
    };
  }, [budget.transactions, budget.accounts, budget.categories, query, language]);
  const total = lines.reduce((n, l) => n + l.amount, 0);
  // Spending reads as a positive amount spent; income as received.
  const shown = query.income ? total : -total;
  return (
    <Modal title={title} close={onClose} wide>
      <div className="txn-dialog">
        <p className="muted txn-dialog-range">
          {query.from === query.to ? formatDate(query.from) : `${formatDate(query.from)} – ${formatDate(query.to)}`}
          {query.accountIds?.size ? ` · ${t("chosen accounts")}` : ""}
        </p>
        <dl className="txn-dialog-figures">
          <div>
            <dt>{query.income ? t("Received") : t("Spent")}</dt>
            <dd>{money(shown, { symbol: true })}</dd>
          </div>
          <div>
            <dt>{t("Transactions")}</dt>
            <dd>{count}</dd>
          </div>
          <div>
            <dt>{t("Average")}</dt>
            <dd>{count ? money(Math.round(shown / count), { symbol: true }) : "—"}</dd>
          </div>
        </dl>
        {breakdown && (
          <SubcategoryRows
            data={rows.data}
            current={rows.current}
            error={rows.error}
            selected={query.subcategory}
            onSelect={(s) => onSubcategory?.(s)}
            onRetry={rows.reload}
            onExport={() => void exportRows()}
          />
        )}
        {lines.length ? (
          <TransactionLines lines={lines} label={t("{title} transactions", { title })} showCategory maxHeight={440} />
        ) : (
          <p className="muted activity-empty">{t("No transactions.")}</p>
        )}
        <div className="modal-actions">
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
