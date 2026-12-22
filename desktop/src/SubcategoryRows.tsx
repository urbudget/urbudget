// Request 35 (docs/plans/2026-12-17-implementation/subcategory-budget-rows.md): a category's
// subcategories as rows under it in the budget. They describe spending and nothing else: only the
// category is funded, so a row has its name and its Activity this month, never Assigned,
// Available, a target, a status or a selection box. The figures are the engine's breakdown for
// the budget month, the one the Activity popover reads (one read per category, month and
// revision, shared with it); a read that fails or isn't in yet shows no rows, never a guess.
import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { MoreHorizontal, Plus } from "lucide-react";
import { engineRead } from "./bridge";
import { BREAKDOWN_PAGE, breakdownDeps, monthBreakdownRequest, type MonthBreakdown } from "./ActivityPopover";
import { NameInput } from "./CategoryRow";
import { ReviewDeclined } from "./EditReview";
import { subcategoryIndex, subcategoryName, type SubcategoryIndex, type SubcategorySelector } from "./categories";
import { errorText, money, monthName } from "./format";
import { rowName } from "./reports/subcategoryBreakdown";
import { startEdge } from "./ui/Popover";
import { usePageData } from "./ui";
import { useAmountsHidden } from "./ui/privacy";
import { t } from "./i18n";
import type { Budget, Category, Subcategory } from "./types";

/** One row under an open category: a child (archived ones only with spending), or No subcategory. */
export type SubcategoryBudgetRow =
  | {
      kind: "child";
      id: string;
      name: string;
      archived: boolean;
      /** Its Activity this month, signed as the category's is (spending negative, refunds positive). */
      activity: number;
      /** Its definition, for its menu (null for a row the index no longer places). */
      subcategory: Subcategory | null;
    }
  | { kind: "none"; activity: number };

/** A breakdown's Spending (positive) as Activity (spending negative): `0 -` keeps a zero unsigned. */
const asActivity = (spending: number) => 0 - spending;

/**
 * The rows under an open category, in order (section 2): its active subcategories as the
 * Subcategories section lists them (creation order), even with nothing spent; then archived ones
 * with spending this month, marked Archived; then No subcategory, when the category has spending of
 * its own and a row above shows. None without a breakdown of this category.
 *
 * No subcategory is the engine's `own`: the category's Activity less what its subcategories spent,
 * so it also takes what Spending leaves out (money moved to or from investments, which only the
 * category's own lines carry) and the rows add up to the category's Activity.
 */
export function budgetSubcategoryRows(
  index: SubcategoryIndex,
  categoryId: string,
  data: MonthBreakdown | undefined,
): SubcategoryBudgetRow[] {
  if (!data || data.parentCategoryId !== categoryId) return [];
  const spent = new Map(data.rows.flatMap((r) => (r.subcategoryId === null ? [] : [[r.subcategoryId, r] as const])));
  const children = index.children(categoryId);
  const child = (s: Subcategory): SubcategoryBudgetRow => ({
    kind: "child",
    id: s.id,
    name: subcategoryName(index, s),
    archived: !!s.archived,
    activity: asActivity(spent.get(s.id)?.amount ?? 0),
    subcategory: s,
  });
  const rows: SubcategoryBudgetRow[] = [
    ...children.filter((s) => !s.archived).map(child),
    ...children.filter((s) => s.archived && spent.has(s.id)).map(child),
  ];
  // A child the breakdown counted that the index doesn't place (a revision apart) still counts.
  const placed = new Set(children.map((s) => s.id));
  for (const [id, r] of spent)
    if (!placed.has(id)) rows.push({ kind: "child", id, name: rowName(r), archived: !!r.archived, activity: asActivity(r.amount), subcategory: null });
  if (!rows.length) return [];
  const plain = data.rows.find((r) => r.subcategoryId === null);
  // A breakdown with an account or category filter has no `own`: its plain row is the same less
  // what Spending leaves out.
  const none = asActivity(data.own ?? plain?.amount ?? 0);
  if ((plain && plain.lineCount > 0) || none !== 0) rows.push({ kind: "none", activity: none });
  return rows;
}

export type SubcategoryRowsProps = {
  budget: Budget;
  category: Category;
  month: string;
  /** The category shows its rows (it has some, and they're open): they're read and shown. */
  open: boolean;
  /** It can have subcategories: the rows end with Add subcategory. */
  canAdd: boolean;
  /** Add subcategory's field is open under it. */
  adding: boolean;
  onAdding: (categoryId: string | null) => void;
  /** Adds a subcategory as the Subcategories section does (useAddSubcategory); throws on a failure. */
  add: (category: Category, name: string) => Promise<void>;
  /** The subcategory being renamed in its row. */
  renaming: string | null;
  onStartRename: (s: Subcategory) => void;
  onRename: (s: Subcategory, name: string | null) => void;
  /** Opens the month's transactions of a child, or the category's own (No subcategory). */
  onOpen: (category: Category, selector: SubcategorySelector) => void;
  /** A child row's menu (Rename, Archive or Restore). */
  onMenu: (category: Category, s: Subcategory, x: number, y: number) => void;
};

/**
 * What shows under a category in the budget: its subcategory rows while it's open, and at their
 * end Add subcategory, which turns into a name field (Enter adds, Escape cancels). The field also
 * shows for a category with none yet when its menu's Add subcategory… opened it.
 */
export function SubcategoryRows({
  budget,
  category,
  month,
  open,
  canAdd,
  adding,
  onAdding,
  add,
  renaming,
  onStartRename,
  onRename,
  onOpen,
  onMenu,
}: SubcategoryRowsProps) {
  useAmountsHidden();
  const request = open ? monthBreakdownRequest(category.id, month) : null;
  const spending = usePageData<MonthBreakdown>(
    BREAKDOWN_PAGE,
    JSON.stringify(request),
    request ? (signal) => engineRead<MonthBreakdown>(budget, "subcategoryBreakdown", request, signal) : null,
    breakdownDeps(budget),
  );
  const index = subcategoryIndex(budget);
  const rows = open ? budgetSubcategoryRows(index, category.id, spending.data) : [];
  // Add subcategory waits for the rows it ends (or a read that failed), so they don't arrive above it.
  const settled = open && (spending.data !== undefined || !!spending.error);
  // Once one is added, the keyboard goes back to Add subcategory (when it's there again) for the next.
  const addButton = useRef<HTMLButtonElement>(null);
  const [refocus, setRefocus] = useState(false);
  useEffect(() => {
    if (refocus && !adding && addButton.current) {
      addButton.current.focus();
      setRefocus(false);
    }
  }, [refocus, adding, settled]);
  if (!rows.length && !adding && !(canAdd && settled)) return null;
  const when = monthName(month);
  const row = (r: SubcategoryBudgetRow) => {
    const name = r.kind === "none" ? t("No subcategory") : r.name;
    const selector: SubcategorySelector = r.kind === "none" ? { mode: "none" } : { mode: "id", id: r.id };
    const s = r.kind === "child" ? r.subcategory : null;
    const renamingThis = !!s && renaming === s.id;
    const menu = (x: number, y: number) => s && onMenu(category, s, x, y);
    const keys = (e: KeyboardEvent<HTMLButtonElement>) => {
      if (!s) return;
      if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
        e.preventDefault();
        const box = e.currentTarget.getBoundingClientRect();
        menu(startEdge(box), box.bottom);
      } else if (e.key === "F2" && !s.archived) onStartRename(s);
    };
    return (
      <div
        key={r.kind === "none" ? "none" : r.id}
        role="row"
        className={`budget-row budget-subrow${r.kind === "child" && r.archived ? " archived" : ""}`}
        data-subcategory={r.kind === "none" ? "none" : r.id}
        onClick={() => !renamingThis && onOpen(category, selector)}
        onContextMenu={(e: MouseEvent) => {
          if (!s || renamingThis) return;
          e.preventDefault();
          menu(e.clientX, e.clientY);
        }}
      >
        <div role="gridcell" className="row-gutter" />
        <div role="gridcell" className="category-cell">
          {s && renamingThis ? (
            <NameInput value={s.name} label={t("Rename {name}", { name })} onDone={(next) => onRename(s, next)} />
          ) : (
            <button
              type="button"
              className="subcategory-row-name"
              aria-label={t("{name}, {amount} in {month}, subcategory of {category}", {
                name,
                amount: money(r.activity),
                month: when,
                category: category.name,
              })}
              aria-description={r.kind === "child" && r.archived ? t("Archived") : undefined}
              title={t("Show these transactions")}
              onClick={(e) => {
                e.stopPropagation();
                onOpen(category, selector);
              }}
              onKeyDown={keys}
            >
              <span className="name">
                {name}
                {r.kind === "child" && r.archived && <span className="muted"> · {t("Archived")}</span>}
              </span>
            </button>
          )}
        </div>
        <div role="gridcell" />
        <div role="gridcell" className={`num muted${r.activity ? "" : " zero"}`}>
          {money(r.activity)}
        </div>
        <div role="gridcell" />
        <div role="gridcell" className="row-actions">
          {s && (
            <button
              type="button"
              className="icon-button"
              aria-label={t("Actions for {name}", { name })}
              onClick={(e) => {
                e.stopPropagation();
                const box = e.currentTarget.getBoundingClientRect();
                menu(startEdge(box), box.bottom);
              }}
            >
              <MoreHorizontal size={16} />
            </button>
          )}
        </div>
      </div>
    );
  };
  return (
    <div className="subcategory-rows-group" aria-busy={(open && !spending.current) || undefined}>
      {rows.map(row)}
      {canAdd && (adding || settled) && (
        <div role="row" className={`budget-row budget-subrow subcategory-add${adding ? " adding" : ""}`}>
          <div role="gridcell" className="row-gutter" />
          <div role="gridcell" className="category-cell">
            {adding ? (
              <AddSubcategoryField
                category={category}
                add={add}
                onDone={(added, escaped) => {
                  // After Escape too the keyboard goes back to Add subcategory; or, where it won't
                  // be (rows closed, from the category's menu), to the category's name.
                  if (added || (escaped && settled)) setRefocus(true);
                  else if (escaped) document.querySelector<HTMLElement>(`[data-category="${CSS.escape(category.id)}"] [data-row-focus]`)?.focus();
                  onAdding(null);
                }}
              />
            ) : (
              <button ref={addButton} type="button" className="link-button subcategory-add-button" onClick={() => onAdding(category.id)}>
                <Plus size={13} aria-hidden /> {t("Add subcategory")}
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/**
 * Add subcategory's name field: Enter adds it with the Subcategories section's own action and
 * rules (an empty name adds nothing; the engine refuses a name the category already has, and the
 * field says why), Escape cancels, and leaving it empty closes it. A change declined at a review
 * saves nothing, and the name stays to try again.
 */
export function AddSubcategoryField({
  category,
  add,
  onDone,
}: {
  category: Category;
  add: (category: Category, name: string) => Promise<void>;
  /** `escaped`: closed with Escape, so the keyboard has somewhere to go back to (not a blur). */
  onDone: (added: boolean, escaped?: boolean) => void;
}) {
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const live = useRef(true);
  useEffect(() => () => void (live.current = false), []);
  const submit = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    setError("");
    try {
      await add(category, name);
      onDone(true);
    } catch (e) {
      // Declined at the review: not an error to show (the window says it wasn't saved).
      if (live.current && !(e instanceof ReviewDeclined)) setError(errorText(e));
    } finally {
      if (live.current) setBusy(false);
    }
  };
  const errorId = `subcategory-add-error-${category.id}`;
  return (
    <>
      <input
        className="name-input"
        autoFocus
        aria-label={t("New subcategory of {category}", { category: category.name })}
        placeholder={t("New subcategory")}
        maxLength={200}
        value={name}
        aria-invalid={!!error || undefined}
        aria-describedby={error ? errorId : undefined}
        readOnly={busy}
        onChange={(e) => {
          setName(e.target.value);
          setError("");
        }}
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") {
            e.preventDefault();
            void submit();
          } else if (e.key === "Escape") {
            e.preventDefault();
            if (!busy) onDone(false, true);
          }
        }}
        onBlur={() => {
          if (!name.trim() && !busy) onDone(false);
        }}
      />
      {error && (
        <span id={errorId} className="form-error subcategory-add-error" role="alert">
          {error}
        </span>
      )}
    </>
  );
}
