import { supportsPlans } from "./budgetFeatures";
import { LockedStat } from "./Liquidity";
import { backsBudget } from "./deposits";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type DragEvent, type RefObject } from "react";
import {
  Archive,
  ArchiveRestore,
  CalendarRange,
  ChevronsDownUp,
  ChevronsUpDown,
  EyeOff,
  Eye,
  FolderPlus,
  History,
  ListPlus,
  MoonStar,
  Pencil,
  Plus,
  Rows2,
  Rows3,
  Sun,
  Target,
  Trash2,
  TriangleAlert,
} from "lucide-react";
import { api } from "./bridge";
import { workflow } from "./steps";
import type { Edit, Transform } from "./useBudget";
import { CommitInput, Modal } from "./forms";
import { HIDDEN_GROUP, groupNames, orderedGroups, subcategoryIndex, type SubcategorySelector } from "./categories";
import { errorText, money, monthName, shiftMonth, tone } from "./format";
import { useNeedsCategory } from "./needsCategory";
import { NeedsYou } from "./NeedsYou";
import { CategoryRow, GroupRow, NameInput, UncategorizedRow, categoryState, noFigures, type CategorySummary, type Dnd, type Drop } from "./CategoryRow";
import { BudgetInspector } from "./BudgetInspector";
import { Planner, type PlanFocus, type PlannerDrafts } from "./Planner";
import { snoozeTarget } from "./Snooze";
import { SetupCard, setupCardKind, useSetupMark } from "./SetupWalkthrough";
import { GuideTipCard, PageHelpButton, useBudgetActions, type BudgetAction, type BudgetPageState, type BudgetView } from "./Guide";
import { JourneyCard } from "./GuideHabit";
import { addToList, checkinReturn, openExplain, usePracticeId } from "./guideState";
import type { KeepRoute } from "./setup";
import { autoAssignAction, type UnderfundedChoice } from "./QuickAssign";
import { MoveMoneyPopover } from "./MoneyPopovers";
import { ActivityPopover, monthDetail, useMonthSpending, useMonthSpendingAhead } from "./ActivityPopover";
import { SubcategoryRows } from "./SubcategoryRows";
import { archiveSubcategory, renameSubcategory, useAddSubcategory } from "./SubcategoryManager";
import { ReviewDeclined } from "./EditReview";
import { MovesPopover } from "./MovesPopover";
import { DeleteCategory } from "./CategoryReplacement";
import { usePref } from "./prefs";
import {
  addGroup,
  assignAmount,
  deleteGroup,
  moveGroup,
  organizeCategory,
  renameGroup,
  saveCategory,
  stepCategory,
  type WorkflowAction,
} from "./budgetEdits";
import {
  HeaderSlot,
  Menu,
  READY_TO_ASSIGN,
  Reveal,
  RevealsOf,
  useOpenWhenReady,
  SlowSpinner,
  Tabs,
  useHeldView,
  useMeanwhile,
  usePageData,
  usePinnedBars,
  useToast,
  warmPage,
  type Anchor,
  type MenuItem,
} from "./ui";
import { id as newId, type Budget, type Category, type Subcategory, type Summary } from "./types";
import { isLinked, overfunded } from "./effectiveTarget";
import { textWidth } from "./ui/columns";
import { useAmountsHidden } from "./ui/privacy";
import { t, tn } from "./i18n";
import type { Leaving } from "./Unsaved";
import "./budget.css";

/** The last day of a month ("2026-02" → "2026-02-28"). */
const monthEnd = (month: string) => {
  const [y, m] = month.split("-").map(Number);
  return `${month}-${String(new Date(y, m, 0).getDate()).padStart(2, "0")}`;
};

const AGE = "ageOfMoney";
const readAge = (budget: Budget, month: string) => async (signal: AbortSignal) =>
  (await api.reports(budget, { from: month, to: month, accountIds: [], categoryIds: [] }, signal)).ageOfMoney;

/**
 * Age of money for the month, worked out again after transactions change (assigning doesn't
 * change it): the last figure for the month stays meanwhile, and after a failure; another month's
 * never stands in. Once it's in, the months either side are worked out ahead. Its `data` is
 * undefined until there's a figure, and null when there's none to give.
 */
function useAgeOfMoney(budget: Budget, month: string, enabled: boolean) {
  const deps = [budget.transactions, budget.accounts];
  const age = usePageData<number | null>(AGE, month, enabled ? readAge(budget, month) : null, deps);
  useEffect(() => {
    if (!enabled || !age.current) return;
    const stops = [-1, 1].map((step) => warmPage(AGE, shiftMonth(month, step), readAge(budget, shiftMonth(month, step)), deps, { after: 0 }));
    return () => stops.forEach((stop) => stop());
    // `deps` are the budget's transactions and accounts.
  }, [enabled, age.current, month, budget.transactions, budget.accounts]);
  // Another month's stays until this one's is in, rather than blinking out and back.
  return { ...age, data: useMeanwhile(age) };
}

type View = BudgetView;
const blank = (c: Category) => noFigures(c.id);
const store = {
  get(key: string): string[] | null {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "null");
    } catch {
      return null;
    }
  },
  set(key: string, value: string[]) {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      /* not remembered */
    }
  },
};

function MonthNote({ budget, month, edit }: { budget: Budget; month: string; edit: Edit }) {
  const saved = budget.ynabMonths?.find((m) => m.month.startsWith(month))?.note ?? "";
  return (
    <CommitInput
      className="month-note"
      aria-label={t("Month note")}
      placeholder={t("Note for {month}…", { month: monthName(month, "short") })}
      value={saved}
      onCommit={(note) =>
        edit(
          (d) => {
            d.ynabMonths ??= [];
            const entry = d.ynabMonths.find((m) => m.month.startsWith(month));
            if (entry) entry.note = note;
            else d.ynabMonths.push({ month: `${month}-01`, note });
          },
          [workflow({ type: "setBudgetPlanning", month, note })],
        )
      }
    />
  );
}

/** Which categories' subcategory rows are closed, on this device. */
const closedRowsKey = (budgetId: string) => `lb:budget:subcategories-closed:${budgetId}`;

export function BudgetPage(props: Parameters<typeof BudgetTable>[0]) {
  const { budget, budgetId = "", month } = props;
  // The table opens with the rows of its open categories: a moment later than without them, rather
  // than spreading apart as they come in. From then on the rows read their own.
  const opened = useRef(false);
  const [rowed] = useState(() => {
    const closed = new Set(store.get(closedRowsKey(budgetId)) ?? []);
    const shown = new Set(budget.categories.filter((c) => !c.hidden && !closed.has(c.id)).map((c) => c.id));
    return !!budget.subcategories?.some((s) => !s.archived && shown.has(s.categoryId));
  });
  const { data, error } = useMonthSpending(budget, rowed && !opened.current ? month : null);
  opened.current = useOpenWhenReady(!rowed || !!data || !!error);
  return opened.current ? <BudgetTable {...props} /> : null;
}

function BudgetTable({
  planDrafts,
  budget,
  budgetId = "",
  summary,
  month,
  edit,
  transform,
  undo,
  targetLeaving: outerLeaving,
  onEditorChange,
  onEditCategory,
  onSetup,
  onKeepUp,
  onOpenLiquidity,
  onOpenRegister,
  onAsk,
  onSelection,
  onState,
  onPayCard,
  onPlanner,
  onMonth,
}: {
  planDrafts?: PlannerDrafts;
  /** Told whether the Budget calendar or a category's plan is open in place of the table: the month header has nothing to do there. */
  onPlanner?: (open: boolean) => void;
  /** Shows another month (the planner's way to this month's target editor). */
  onMonth?: (month: string) => void;
  /** Opens the assistant about these categories (by name). */
  onAsk?: (names: string[]) => void;
  /** Told the category selected when it is the only one (null otherwise, and when the page is left): what's in view. */
  onSelection?: (categoryId: string | null) => void;
  /** Told the view (its tab, an attention group's members) and the selection whenever they change:
   * what search's Back brings back (a "restore" action). */
  onState?: (state: BudgetPageState) => void;
  /** Pays a credit card (by account id), from its payment category in the inspector. */
  onPayCard?: (accountId: string) => void;
  /** Opens a register (an account, or "all") filtered to a category and dates, or to spending
   * that needs a category. */
  onOpenRegister?: (target: { accountId: string; category?: string; subcategory?: SubcategorySelector; from?: string; to?: string; uncategorized?: boolean; needsCategoryOn?: string }) => void;
  budget: Budget;
  budgetId?: string;
  summary: Summary;
  month: string;
  edit: Edit;
  transform: Transform;
  undo?: () => void;
  onEditorChange: (open: boolean) => void;
  /** The open target editor's way out, for the page around this one: another month closes it too. */
  targetLeaving?: RefObject<Leaving | null>;
  onEditCategory: (c: Category) => void;
  /** Opens the setup walkthrough at a step (the setup card's Continue). */
  onSetup?: (step: number) => void;
  /** Starts what the walkthrough's last choice needs (the line a finished walkthrough leaves on Budget). */
  onKeepUp?: (route: KeepRoute) => void;
  /** Reports, at what the budget can spend while certificates lock some of it. */
  onOpenLiquidity?: () => void;
}) {
  const toast = useToast();
  const collapsedKey = `lb:budget:collapsed:${budgetId}`;
  // Categories whose subcategory rows are closed (Request 35): open by default, remembered per
  // category on this device, like the groups. A local preference, never part of the budget.
  const closedSubcategoriesKey = closedRowsKey(budgetId);
  const [closedSubcategories, setClosedSubcategories] = useState<Set<string>>(() => new Set(store.get(closedSubcategoriesKey) ?? []));
  /** The category whose Add subcategory field is open, and the subcategory renamed in its row. */
  const [addingSubcategory, setAddingSubcategory] = useState<string | null>(null);
  const [renamingSubcategory, setRenamingSubcategory] = useState<string | null>(null);
  const [view, setView] = useState<View>("all");
  /** Search's (Request 57): exactly an attention group's categories, in the view and month it opened. */
  const [members, setMembers] = useState<{ view: View; month: string; ids: Set<string> } | null>(null);
  /** Choosing the view that's open looks again (useHeldView). */
  const [looks, setLooks] = useState(0);
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set(store.get(collapsedKey) ?? [HIDDEN_GROUP]));
  const [selected, setSelected] = useState<string[]>([]);
  const anchor = useRef<string | null>(null);
  const [renaming, setRenaming] = useState<{ kind: "category" | "group"; id: string } | null>(null);
  const [adding, setAdding] = useState<string | null>(null);
  const [addingGroup, setAddingGroup] = useState(false);
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[]; label: string } | null>(null);
  const [mover, setMover] = useState<{
    source: string;
    name: string;
    available: number;
    anchor: RefObject<HTMLElement | null>;
    /** Giving the category money rather than moving its own (the guide's Assign). */
    into?: boolean;
  } | null>(null);
  const [deleting, setDeleting] = useState<
    { kind: "category"; category: Category } | { kind: "group"; name: string } | null
  >(null);
  const [dragging, setDragging] = useState<string | null>(null);
  const [targetFor, setTargetFor] = useState<string | null>(null);
  const [activity, setActivity] = useState<{ category: Category; anchor: RefObject<HTMLElement | null> } | null>(null);
  const [moves, setMoves] = useState<{ category: Category; anchor: Anchor } | null>(null);
  const [showAgeOfMoney] = usePref("showAgeOfMoney");
  const [showTargetBars, setShowTargetBars] = usePref("showTargetBars");
  const [showNeeded] = usePref("showNeeded");
  const ageOfMoney = useAgeOfMoney(budget, month, showAgeOfMoney);
  const [drop, setDrop] = useState<{ kind: "category" | "group"; id: string; where: Drop } | null>(null);

  useEffect(() => setCollapsed(new Set(store.get(collapsedKey) ?? [HIDDEN_GROUP])), [collapsedKey]);
  useEffect(() => setClosedSubcategories(new Set(store.get(closedSubcategoriesKey) ?? [])), [closedSubcategoriesKey]);
  const editing = !!(renaming || adding || addingGroup || mover || deleting || targetFor || addingSubcategory || renamingSubcategory);
  useEffect(() => {
    onEditorChange(editing);
    return () => onEditorChange(false);
  }, [editing, onEditorChange]);

  const summaries = useMemo(() => new Map(summary.categories.map((c) => [c.id, c])), [summary.categories]);
  // Subcategory rows (Request 35). The month's lines once per revision, and nothing for a budget
  // without subcategories: the archived children spent in this month. Not assignments: typing an
  // amount works nothing out again.
  const detail = useMemo(
    () => monthDetail(budget, month),
    [budget.transactions, budget.accounts, budget.categories, budget.subcategories, budget.investments, month],
  );
  const subcategories = subcategoryIndex(budget);
  /** The categories with subcategory rows to show, and how many: active children, and archived ones
   * spent in this month. A hidden category shows none (it hides its rows). */
  const withRows = useMemo(() => {
    const counts = new Map<string, number>();
    if (!detail) return counts;
    for (const c of budget.categories) {
      if (c.hidden) continue;
      const spent = detail.archivedSpent.get(c.id);
      const count = subcategories.children(c.id).filter((s) => !s.archived || spent?.has(s.id)).length;
      if (count) counts.set(c.id, count);
    }
    return counts;
  }, [detail, budget.categories, subcategories]);
  useMonthSpendingAhead(budget, month, withRows.size > 0);
  const available = useMemo(() => new Map(summary.categories.map((c) => [c.id, c.available])), [summary.categories]);
  const groups = useMemo(
    () => orderedGroups(budget, { empty: true }),
    [budget.categories, budget.categoryOrder, budget.groupOrder],
  );
  // Each group's month totals as the engine adds them up (domain.rs `GroupSummary`): its categories
  // that aren't hidden, whichever of them a view shows; the hidden entry totals Hidden categories.
  const groupTotals = useMemo(
    () => new Map(summary.groups.map((g) => [g.hidden ? HIDDEN_GROUP : g.name, g])),
    [summary.groups],
  );
  const totalsOf = (name: string) => groupTotals.get(name) ?? { assigned: 0, activity: 0, available: 0 };
  const matches = useCallback(
    (c: Category, v: View) => {
      if (v === "all") return true;
      const s = summaries.get(c.id) ?? blank(c);
      const st = categoryState(s);
      return v === "underfunded"
        ? st.status === "underfunded"
        : v === "overfunded"
          ? overfunded(c, s)
          : v === "available"
            ? s.available > 0
            : v === "overspent"
              ? s.available < 0
              : st.snoozed;
    },
    [summaries, month],
  );
  const counts = useMemo(() => {
    const visible = budget.categories.filter((c) => !c.hidden);
    const count = (v: View) => visible.filter((c) => matches(c, v)).length;
    return {
      underfunded: count("underfunded"),
      overfunded: count("overfunded"),
      available: count("available"),
      overspent: count("overspent"),
      snoozed: count("snoozed"),
    };
  }, [budget.categories, matches]);
  // A view keeps the categories it showed while it's open: one funded in Underfunded stays put.
  const groupOnly = members && members.view === view && members.month === month ? members.ids : null;
  const matching = useMemo(
    () => (groupOnly ? groupOnly : view === "all" ? null : new Set(budget.categories.filter((c) => matches(c, view)).map((c) => c.id))),
    [budget.categories, matches, view, groupOnly],
  );
  const held = useHeldView(`${budgetId}\n${month}\n${view}\n${looks}${groupOnly ? "\nmembers" : ""}`, matching);
  const shown = useMemo(
    () => groups
      .map((g) => ({ ...g, categories: held ? g.categories.filter((c) => held.has(c.id)) : g.categories }))
      .filter((g) => !held || g.categories.length),
    [groups, held],
  );
  // The engine keeps Uncategorized separate from category balances for RTA accounting, and adds
  // it to the whole month's Activity and Available totals (`activityWithUncategorized`, …).
  const monthUncategorized = summary.uncategorized;
  const monthActivity = summary.activityWithUncategorized;
  const monthAvailable = summary.availableWithUncategorized;
  // Hide amounts: the columns fit the mask while it shows (no width that gives a figure's size away).
  const hidden = useAmountsHidden();
  const amountColumns = useMemo(() => {
    const keys = ["assigned", "activity", "available"] as const;
    const low = { assigned: 0, activity: 0, available: 0 };
    const high = { assigned: 0, activity: 0, available: 0 };
    const include = (values: Pick<CategorySummary, (typeof keys)[number]>) => {
      for (const key of keys) {
        low[key] = Math.min(low[key], values[key]);
        high[key] = Math.max(high[key], values[key]);
      }
    };
    include({ assigned: summary.assigned, activity: monthActivity, available: monthAvailable });
    include({ assigned: 0, activity: monthUncategorized, available: monthUncategorized });
    for (const group of groups)
      for (const category of group.categories) {
        const values = summaries.get(category.id);
        if (values) include(values);
      }
    for (const totals of summary.groups) include(totals);
    // Over every category, not just the view's, so choosing a view doesn't move the columns.
    // Only the extremes need measuring: tabular digits have equal width. Each cell's room around
    // its amount is budget.css's (--assigned-room and the others).
    return Object.fromEntries(keys.map((key) => [
      `--${key}-width`,
      `${Math.max(textWidth(money(low[key]), 13, 650, true), textWidth(money(high[key]), 13, 650, true))}px`,
    ])) as CSSProperties;
  }, [groups, summaries, summary.groups, summary.assigned, monthActivity, monthAvailable, monthUncategorized, budget.currency, budget.numberFormat, hidden]);
  // The month's figures share the widest one's width, so a figure gaining a digit doesn't push
  // the others along.
  const statWidth = {
    "--stat-width": `${Math.max(...[summary.assigned, monthActivity, monthAvailable].map((n) => textWidth(money(n), 16, 600, true)))}px`,
  } as CSSProperties;
  const visibleOrder = shown.flatMap((g) => (collapsed.has(g.name) ? [] : g.categories.map((c) => c.id)));
  const visibleIds = useMemo(
    () => budget.categories.filter((c) => !c.hidden).map((c) => c.id),
    [budget.categories],
  );
  const realGroups = groupNames(budget, { empty: true });
  const allChosen = visibleOrder.length > 0 && visibleOrder.every((id) => selected.includes(id));

  const persistCollapsed = (next: Set<string>) => {
    setCollapsed(next);
    store.set(collapsedKey, [...next]);
  };
  const toggle = (group: string) => {
    // Folded from the place its name keeps at the top, part of the way through its categories: the
    // page goes back to where the group starts, so its name stays under the pointer.
    const card = [...document.querySelectorAll<HTMLElement>(".budget-group")].find((g) => g.dataset.group === group);
    const passed = card ? card.firstElementChild!.getBoundingClientRect().top - card.getBoundingClientRect().top : 0;
    if (passed > 0) card!.closest(".budget-main")?.scrollBy(0, -passed);
    const next = new Set(collapsed);
    if (!next.delete(group)) next.add(group);
    persistCollapsed(next);
  };
  const closedSubcategoriesKeyRef = useRef(closedSubcategoriesKey);
  closedSubcategoriesKeyRef.current = closedSubcategoriesKey;
  /** Opens or closes a category's subcategory rows (`open` to say which), kept on this device. */
  const toggleSubcategories = useCallback((categoryId: string, open?: boolean) => {
    setClosedSubcategories((current) => {
      const next = new Set(current);
      if (open === undefined ? !next.delete(categoryId) : !open) next.add(categoryId);
      else next.delete(categoryId);
      if (next.size === current.size && [...next].every((id) => current.has(id))) return current;
      store.set(closedSubcategoriesKeyRef.current, [...next]);
      return next;
    });
  }, []);
  const undoToast = (message: string) =>
    toast({ message, action: undo ? { label: t("Undo"), onClick: undo } : undefined });
  // A category's own changes are the engine's (budgetEdits.ts), each one Undo step through
  // `transform`, queued so a quick second one (Alt+Arrow held) waits for the first rather than
  // being refused. `plan` is read from the budget the change applies to: nothing to do, no change.
  const queueRef = useRef<Promise<unknown>>(Promise.resolve());
  const act = useCallback(
    (plan: (b: Budget) => WorkflowAction | WorkflowAction[] | null) => {
      const list = (b: Budget) => [plan(b)].flat().filter((a): a is WorkflowAction => !!a);
      if (!list(budgetRef.current).length) return Promise.resolve(false);
      const run = queueRef.current.then(() => transformRef.current((b) => list(b).map(workflow)));
      queueRef.current = run.catch(() => {});
      return run.then(
        () => true,
        // Declined at its review: the window says it wasn't saved.
        (e: unknown) => {
          if (!(e instanceof ReviewDeclined)) toast({ message: errorText(e), tone: "error" });
          return false;
        },
      );
    },
    [toast],
  );
  // The Budget calendar, or a category's Plan page, in place of the table (Requests 72 and 73).
  const [planner, setPlanner] = useState<PlanFocus | null>(() => planDrafts?.steps.length ? {} : null);
  const planning = !!planner;
  useEffect(() => onPlanner?.(planning), [planning, onPlanner]);
  useEffect(() => () => onPlanner?.(false), [onPlanner]);

  // Stable callbacks, so memoized rows only re-render when their own data changes.
  const monthRef = useRef(month);
  monthRef.current = month;
  const orderRef = useRef(visibleOrder);
  orderRef.current = visibleOrder;
  // Another selection, or the calendar, closes the target editor beside the list: with something
  // typed in it, it asks first, as its own Cancel does.
  const selectedRef = useRef(selected);
  selectedRef.current = selected;
  const ownLeaving = useRef<Leaving | null>(null);
  const targetLeaving = outerLeaving ?? ownLeaving;
  const leaveTarget = useCallback((go: () => void) => {
    const then = () => {
      setTargetFor(null);
      go();
    };
    if (targetLeaving.current) targetLeaving.current.leave(then);
    else then();
  }, [targetLeaving]);
  const targetForRef = useRef(targetFor);
  targetForRef.current = targetFor;
  /** Selects a category with its target editor open; one open on it already stays as it is. */
  const editTarget = useCallback((id: string) => {
    const now = selectedRef.current;
    if (targetForRef.current === id && now.length === 1 && now[0] === id) return;
    leaveTarget(() => {
      setSelected([id]);
      setTargetFor(id);
    });
  }, [leaveTarget]);
  const select = useCallback((id: string, e: { ctrl: boolean; shift: boolean }) => {
    const current = selectedRef.current;
    if (e.shift && anchor.current) {
      const order = orderRef.current;
      const [a, b] = [order.indexOf(anchor.current), order.indexOf(id)].sort((x, y) => x - y);
      return leaveTarget(() => setSelected(a < 0 ? [id] : order.slice(a, b + 1)));
    }
    if (!e.ctrl && current.length === 1 && current[0] === id) {
      anchor.current = id;
      return;
    }
    leaveTarget(() => {
      anchor.current = id;
      setSelected(!e.ctrl ? [id] : current.includes(id) ? current.filter((x) => x !== id) : [...current, id]);
    });
  }, [leaveTarget]);
  const assign = useCallback(
    (categoryId: string, amount: number) => {
      const month = monthRef.current;
      // More for an overspent category covers it, as the cover popover does (moveMoney).
      const before = summariesRef.current.get(categoryId);
      const assigned = assignAmount(month, categoryId, amount);
      edit(assigned.update, assigned.steps);
      if (before && before.available < 0 && amount > before.assigned) addToList("ticks", "moved", budgetId);
    },
    [edit, budgetId],
  );
  const rename = useCallback(
    (id: string, name: string | null) => {
      setRenaming(null);
      if (name?.trim()) void act(() => saveCategory(id, { name }));
    },
    [act],
  );
  const startRename = useCallback((id: string) => setRenaming({ kind: "category", id }), []);
  const step = useCallback(
    (id: string, delta: -1 | 1) => {
      void act((b) => stepCategory(b, id, delta)).then(() =>
        requestAnimationFrame(() =>
          document.querySelector<HTMLElement>(`[data-category="${id}"] [data-row-focus]`)?.focus(),
        ),
      );
    },
    [act],
  );
  const undoRef = useRef(undo);
  undoRef.current = undo;
  // Snoozes a category's target for the month shown, or ends that: its card's button and its menu.
  const snooze = async (c: Category, on: boolean) => {
    if (!(await act(() => snoozeTarget(c.id, month, on)))) return;
    toast({
      message: !on ? t("{name} is no longer snoozed for {month}.", { name: c.name, month: monthName(month) })
        : summariesRef.current.get(c.id)?.effectiveTarget ? t("The extra payment for {name} is snoozed for {month}.", { name: c.name, month: monthName(month) })
        : t("{name} is snoozed for {month}.", { name: c.name, month: monthName(month) }),
      action: undoRef.current ? { label: t("Undo"), onClick: undoRef.current } : undefined,
    });
  };
  const snoozeRef = useRef(snooze);
  snoozeRef.current = snooze;
  const categoryMenu = useCallback(
    (c: Category, x: number, y: number) => {
      const withUndo = (message: string) =>
        toast({ message, action: undoRef.current ? { label: t("Undo"), onClick: undoRef.current } : undefined });
      // The month's row: its target may be a change from an earlier month, or a linked loan goal's.
      const s = summariesRef.current.get(c.id);
      const items: MenuItem[] = [
        ...(!c.paymentAccountId
          ? [{ label: t("Rename"), icon: <Pencil size={14} />, hint: "F2", onSelect: () => setRenaming({ kind: "category", id: c.id }) }]
          : []),
        {
          label: isLinked(c, s) ? t("Edit plan…") : s?.hasTarget ? t("Edit target…") : t("Create target…"),
          icon: <Target size={14} />,
          onSelect: () => editTarget(c.id),
        },
        ...(s?.snooze
          ? [{
              label: s.snooze === "on" ? t("End snooze") : s.effectiveTarget ? t("Snooze extra payment") : t("Snooze this month"),
              icon: s.snooze === "on" ? <Sun size={14} /> : <MoonStar size={14} />,
              onSelect: () => snoozeRef.current(c, s.snooze !== "on"),
            }]
          : []),
        // Request 35: how a category gets its first subcategory from the budget, and more after it.
        ...(!c.hidden && supportsPlans(budgetRef.current) && subcategoryIndex(budgetRef.current).canHaveChildren(c.id)
          ? [{ label: t("Add subcategory…"), icon: <ListPlus size={14} />, onSelect: () => startAddingSubcategory(c.id) }]
          : []),
        ...(s?.moveCount
          ? [{ label: t("Show moves"), icon: <History size={14} />, onSelect: () => setMoves({ category: c, anchor: { x, y } }) }]
          : []),
        c.hidden
          ? { label: t("Show category"), icon: <Eye size={14} />, onSelect: () => void act(() => saveCategory(c.id, { hidden: false })) }
          : {
              label: t("Hide category"),
              icon: <EyeOff size={14} />,
              onSelect: () =>
                void act(() => saveCategory(c.id, { hidden: true })).then(
                  (done) => done && withUndo(t("{name} is hidden. Find it under Hidden categories.", { name: c.name })),
                ),
            },
        ...(!c.paymentAccountId
          ? ([
              "separator",
              { label: t("Delete…"), icon: <Trash2 size={14} />, danger: true, onSelect: () => setDeleting({ kind: "category", category: c }) },
            ] as MenuItem[])
          : []),
      ];
      setMenu({ x, y, items, label: t("Actions for {name}", { name: c.name }) });
    },
    [act, toast, editTarget],
  );
  const openRegisterRef = useRef(onOpenRegister);
  openRegisterRef.current = onOpenRegister;
  const showActivity = useCallback((c: Category, el: HTMLElement) => {
    const m = monthRef.current;
    // A card payment category's activity is the card's spending and payments: show the card.
    if (c.paymentAccountId) openRegisterRef.current?.({ accountId: c.paymentAccountId, from: `${m}-01`, to: monthEnd(m) });
    else setActivity({ category: c, anchor: { current: el } });
  }, []);
  const summariesRef = useRef(summaries);
  summariesRef.current = summaries;
  const openMover = useCallback(
    (c: Category, el: HTMLElement) =>
      setMover({ source: c.id, name: c.name, available: summariesRef.current.get(c.id)?.available ?? 0, anchor: { current: el } }),
    [],
  );
  const showMoves = useCallback((c: Category, el: HTMLElement) => setMoves({ category: c, anchor: { current: el } }), []);
  // Subcategory rows (Request 35): Add, Rename and Archive or Restore are the Subcategories
  // section's own actions (SubcategoryManager), each one Undo step through `transform`.
  const transformRef = useRef(transform);
  transformRef.current = transform;
  const savedToast = useCallback(
    (message: string) => toast({ message, action: undoRef.current ? { label: t("Undo"), onClick: undoRef.current } : undefined }),
    [toast],
  );
  const addSubcategory = useAddSubcategory(
    useCallback<Transform>((work) => transformRef.current(work), []),
    savedToast,
  );
  const changeSubcategory = useCallback(
    (change: { action: Record<string, unknown>; message: string }) =>
      void transformRef.current([workflow(change.action)]).then(
        () => savedToast(change.message),
        // Declined at its review: the window says it wasn't saved.
        (e: unknown) => {
          if (!(e instanceof ReviewDeclined)) toast({ message: errorText(e), tone: "error" });
        },
      ),
    [savedToast, toast],
  );
  const startAddingSubcategory = useCallback(
    (categoryId: string) => {
      toggleSubcategories(categoryId, true);
      setAddingSubcategory(categoryId);
    },
    [toggleSubcategories],
  );
  const renameSubcategoryTo = useCallback(
    (s: Subcategory, name: string | null) => {
      setRenamingSubcategory(null);
      if (name) changeSubcategory(renameSubcategory(s, name));
    },
    [changeSubcategory],
  );
  const subcategoryMenu = useCallback(
    (_c: Category, s: Subcategory, x: number, y: number) => {
      const items: MenuItem[] = s.archived
        ? [{ label: t("Restore"), icon: <ArchiveRestore size={14} />, onSelect: () => changeSubcategory(archiveSubcategory(s, false)) }]
        : [
            { label: t("Rename"), icon: <Pencil size={14} />, hint: "F2", onSelect: () => setRenamingSubcategory(s.id) },
            { label: t("Archive"), icon: <Archive size={14} />, onSelect: () => changeSubcategory(archiveSubcategory(s, true)) },
          ];
      setMenu({ x, y, items, label: t("Actions for {name}", { name: s.name }) });
    },
    [changeSubcategory],
  );
  const openSubcategory = useCallback((c: Category, subcategory: SubcategorySelector) => {
    const m = monthRef.current;
    openRegisterRef.current?.({ accountId: "all", category: c.id, subcategory, from: `${m}-01`, to: monthEnd(m) });
  }, []);
  // The guide's buttons that act on Budget (a tip, the first-month card, the check-in, "How it
  // adds up"): the popover opens beside the category, brought into view first.
  const guideAction = (action: BudgetAction) => {
    const c = action.categoryId ? budgetRef.current.categories.find((x) => x.id === action.categoryId) : undefined;
    const row = c ? document.querySelector<HTMLElement>(`.budget-row[data-category="${CSS.escape(c.id)}"] .available`) : null;
    row?.scrollIntoView?.({ block: "nearest" });
    const el = row ?? rtaButton.current;
    // Search's Back (Request 57): the view and selection as they were, of categories still there.
    if (action.kind === "restore") {
      const { view: was, members: held, selected: chosen } = action.state;
      const there = new Set(budgetRef.current.categories.map((x) => x.id));
      setMembers(held ? { view: held.view, month: held.month, ids: new Set(held.ids) } : null);
      setView(was);
      setSelected(chosen.filter((id) => there.has(id)));
      return;
    }
    if (action.kind === "table") return;
    // Search's (Request 57): a view of the list, the category selected, or its Activity or moves.
    if (action.kind === "view") {
      setMembers(action.categoryIds ? { view: action.view, month: action.month ?? month, ids: new Set(action.categoryIds) } : null);
      return setView(action.view);
    }
    if (action.kind === "select" || action.kind === "activity" || action.kind === "moves") {
      if (!c) return;
      if (only !== c.id) leaveTarget(() => setSelected([c.id]));
      if (row && action.kind === "activity") showActivity(c, row);
      else if (row && action.kind === "moves") showMoves(c, row);
      return;
    }
    if (action.kind === "assign" || !c) {
      if (rtaButton.current) setMover({ source: READY_TO_ASSIGN, name: t("Unassigned"), available: rtaRef.current, anchor: rtaButton });
    } else if (action.kind === "target") {
      editTarget(c.id);
    } else if (el) {
      setMover({ source: c.id, name: c.name, available: summariesRef.current.get(c.id)?.available ?? 0, anchor: { current: el }, into: action.kind === "fund" });
    }
  };
  // These act on the table: asked for over the Budget calendar or a plan, it comes back first. What
  // isn't applied yet stays for when the planner opens again.
  const [onTable, setOnTable] = useState<BudgetAction | null>(null);
  useBudgetActions((action) => {
    if (action.kind === "calendar") return leaveTarget(() => setPlanner({}));
    if (!planning || action.kind === "restore") return guideAction(action);
    setPlanner(null);
    setOnTable(action);
  });
  useEffect(() => {
    if (!onTable || planning) return;
    setOnTable(null);
    guideAction(onTable);
    // guideAction is new each render; it reads the page through refs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [onTable, planning]);
  // A check-in step's Cover it or Assign: back to the check-in once the popover closes, moved or not.
  const moving = !!mover;
  const wasMoving = useRef(moving);
  useEffect(() => {
    if (wasMoving.current && !moving) checkinReturn.done();
    wasMoving.current = moving;
  }, [moving]);

  // Drag and drop: categories within and across groups, groups among groups.
  const dragRef = useRef<{ kind: "category" | "group"; id: string } | null>(null);
  const dropRef = useRef(drop);
  dropRef.current = drop;
  const budgetRef = useRef(budget);
  budgetRef.current = budget;
  const dnd: Dnd = useMemo(
    () => ({
      start: (kind, id, e) => {
        dragRef.current = { kind, id };
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", id);
        const row = (e.target as HTMLElement).closest("[role=row]");
        if (row) e.dataTransfer.setDragImage(row, 16, 16);
        setDragging(id);
      },
      over: (kind, id, e: DragEvent) => {
        const d = dragRef.current;
        if (!d || (d.kind === "group" && kind !== "group") || d.id === id || id === HIDDEN_GROUP) return;
        if (kind === "category" && budgetRef.current.categories.find((c) => c.id === id)?.hidden) return;
        e.preventDefault();
        const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
        const where: Drop =
          d.kind === "category" && kind === "group" ? "into" : e.clientY > r.top + r.height / 2 ? "after" : "before";
        if (dropRef.current?.id !== id || dropRef.current.where !== where) setDrop({ kind, id, where });
      },
      drop: (e) => {
        e.preventDefault();
        const d = dragRef.current,
          target = dropRef.current;
        if (d?.kind === "group" && target)
          edit((draft) => {
            const order = groupNames(draft, { empty: true }).filter((g) => g !== d.id);
            const before = target.where === "before" ? target.id : (order[order.indexOf(target.id) + 1] ?? null);
            moveGroup(draft, d.id, before);
          });
        else if (d && target)
          // A category goes before the one it's dropped on or after, or last in a group: the engine's move.
          void act((b) => {
            const over = target.kind === "group" ? null : b.categories.find((c) => c.id === target.id);
            const group = over ? over.group : target.id;
            const shown = orderedGroups(b).find((g) => g.name === group)?.categories ?? [];
            const siblings = shown.filter((c) => c.id !== d.id);
            const next = over && siblings[siblings.findIndex((c) => c.id === over.id) + 1];
            const before = !over ? null : target.where === "before" ? over.id : (next?.id ?? null);
            // Dropped where it already is: nothing changes.
            const at = shown.findIndex((c) => c.id === d.id);
            if (at >= 0 && (shown[at + 1]?.id ?? null) === before) return null;
            return organizeCategory(d.id, group, before);
          });
        dragRef.current = null;
        setDrop(null);
        setDragging(null);
      },
      end: () => {
        dragRef.current = null;
        setDrop(null);
        setDragging(null);
      },
    }),
    [edit, act],
  );

  const only = selected.length === 1 ? selected[0] : null;
  useEffect(() => {
    onSelection?.(only);
  }, [only]);
  useEffect(() => () => onSelection?.(null), []);
  useEffect(() => {
    onState?.({ view, members: members && { view: members.view, month: members.month, ids: [...members.ids] }, selected });
  }, [view, members, selected]);
  useEffect(() => {
    if (!selected.length) return;
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !(e.target as HTMLElement).closest?.("input,select,textarea,.modal,.popover"))
        leaveTarget(() => setSelected([]));
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [selected.length]);

  const moveMoney = async (from: string, to: string, amount: number) => {
    const covering = (available.get(to) ?? 0) < 0;
    await transform([workflow({ type: "moveMoney", month, from, to, amount })]);
    // The plan bent: money moved between categories, or an overspent one was covered (the
    // first month's milestone, GuideHabit.tsx).
    // The same for covering by its Assigned (assign) or with Quick assign (autoAssign).
    if (from !== READY_TO_ASSIGN || covering) addToList("ticks", "moved", budgetId);
    const name = (id: string) =>
      id === READY_TO_ASSIGN ? t("Unassigned") : (budget.categories.find((c) => c.id === id)?.name ?? id);
    undoToast(t("Moved {amount} from {from} to {to}.", { amount: money(amount, { symbol: true }), from: name(from), to: name(to) }));
  };
  const autoAssign = async (mode: string, label: string, ids: string[], all: boolean, change: number, asOfMonth: string, underfunded?: UnderfundedChoice) => {
    try {
      const before = summariesRef.current;
      // Every category's Quick assign is limited to Unassigned; a selection's Underfunded only when
      // chosen. Underfunded applies only as its preview showed.
      const limit = all || (mode === "underfunded" && !!underfunded?.limit);
      const action = autoAssignAction(mode, month, ids, limit, asOfMonth, underfunded?.expectedChanges, underfunded?.asOfDate, underfunded?.expectedUnassignedAfter, underfunded?.expectedFunding);
      const after = await transform([workflow(action)]);
      // Underfunded and the resets give overspent categories money: that's covering them too.
      const given = (next: Budget) => (id: string) => next.assignments.find((a) => a.categoryId === id && a.month === month)?.amount ?? 0;
      if (after && [...before].some(([id, s]) => s.available < 0 && given(after)(id) > s.assigned)) addToList("ticks", "moved", budgetId);
      const amount = money(Math.abs(change), { symbol: true });
      undoToast(change >= 0 ? t("{label}: assigned {amount}.", { label, amount }) : t("{label}: removed {amount}.", { label, amount }));
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    }
  };

  const rta = summary.readyToAssign;
  const practiceId = usePracticeId();
  // The guide's tip showing under Needs you (GuideTipCard): undefined until it's known.
  const [tipShown, setTipShown] = useState<string | null | undefined>(undefined);
  // One guide card at a time: in practice only its bar (App), no tips; otherwise a tip when one
  // is due, and the setup card or the first-month card only when none is.
  const inPractice = !!practiceId && budgetId === practiceId;
  const cardsFree = tipShown === null;
  const rtaRef = useRef(rta);
  rtaRef.current = rta;
  // Spending with no category yet: overspending until it has one, as in YNAB.
  // How many, and how much: the one Needs-a-category set through today (needsCategory.ts).
  const needs = useNeedsCategory(budget);
  // The Overspent view's categories, and what covers them all.
  const overspentBy = useMemo(
    () => budget.categories.reduce((n, c) => n - (c.hidden ? 0 : Math.min(0, summaries.get(c.id)?.available ?? 0)), 0),
    [budget.categories, summaries],
  );
  // Money given to later months is no problem: Unassigned says it holds some back. A month that is
  // short says so itself (NeedsYou), and a past month's later assignments may be from later money.
  const setAside = !summary.futureShortfalls.length && summary.futureAssigned > 0 && summary.futureReadyToAssign + summary.futureAssigned >= 0
    ? summary.futureAssigned : 0;
  // The tips that say what a row of Needs you, or Unassigned's own line, says already. They wait
  // rather than being put away: one still due comes once its row has gone.
  const saidAlready = [
    ...(counts.overspent ? ["overspent", "overspendCarried", "cardOverspent"] : []),
    ...(needs?.count === 0 ? [] : ["toCategorize"]),
    ...(setAside || summary.futureShortfalls.length ? ["ahead"] : []),
  ];
  // This month's share, as YNAB's Uncategorized row, in the views overspending shows in.
  const showUncategorized = monthUncategorized < 0 && (view === "all" || view === "overspent");
  const reviewUncategorized = onOpenRegister
    ? () => onOpenRegister({ accountId: "all", uncategorized: true, from: `${month}-01`, to: monthEnd(month) })
    : undefined;
  const rtaButton = useRef<HTMLButtonElement>(null);
  const bars = usePinnedBars();
  const selectedCategories = selected
    .map((id) => budget.categories.find((c) => c.id === id))
    .filter((c): c is Category => !!c);

  // A budget the walkthrough made and didn't finish gets the way back into it.
  const setupCard = onSetup && <SetupCard budget={budget} budgetId={budgetId} unassigned={rta} onContinue={onSetup} onKeepUp={onKeepUp} />;
  // The setup card has the place while it shows; the tips wait for it.
  const setupMark = useSetupMark(budgetId);
  const setupShown = !!onSetup && !!setupCardKind(budget, rta, setupMark, !!onKeepUp);
  const groupMenu = (name: string, categories: Category[]): MenuItem[] => [
    {
      label: t("Rename group"),
      icon: <Pencil size={14} />,
      hint: "F2",
      onSelect: () => setRenaming({ kind: "group", id: name }),
    },
    { label: t("Add category"), icon: <Plus size={14} />, onSelect: () => setAdding(name) },
    ...(categories.length
      ? [
          {
            label: t("Hide all categories"),
            icon: <EyeOff size={14} />,
            onSelect: () => void act(() => categories.map((c) => saveCategory(c.id, { hidden: true }))),
          },
        ]
      : []),
    "separator",
    {
      label: t("Delete group…"),
      icon: <Trash2 size={14} />,
      danger: true,
      onSelect: () => setDeleting({ kind: "group", name }),
    },
  ];
  const renameGroupTo = (name: string, to: string | null) => {
    setRenaming(null);
    if (!to?.trim() || to.trim() === name) return;
    const merging = realGroups.includes(to);
    void act(() => renameGroup(name, to)).then((done) => done && merging && undoToast(t("Merged {name} into {to}.", { name, to })));
  };
  const addCategoryTo = (group: string, name: string | null) => {
    setAdding(null);
    // A new one goes last in its group (the engine's saveCategory).
    const created = newId();
    if (name?.trim()) void act(() => saveCategory(created, { name, group }));
  };
  const addGroupNamed = (name: string | null) => {
    setAddingGroup(false);
    if (!name) return;
    // The engine refuses a taken or reserved name; a refusal is shown as act's error.
    void act(() => addGroup(name)).then((done) => done && setAdding(name));
  };

  const tabs: { id: View; label: string; count?: number }[] = [
    { id: "all", label: t("All") },
    { id: "underfunded", label: t("Underfunded"), count: counts.underfunded },
    { id: "overfunded", label: t("Overfunded"), count: counts.overfunded },
    { id: "available", label: t("Money available"), count: counts.available },
    { id: "overspent", label: t("Overspent"), count: counts.overspent },
    { id: "snoozed", label: t("Snoozed"), count: counts.snoozed },
  ];
  // A view is offered while it has categories; once offered it stays for the month, at 0, so
  // funding the last underfunded category doesn't pull the tabs along under the pointer.
  const offered = useRef({ key: "", views: new Set<View>() });
  if (offered.current.key !== `${budgetId}\n${month}`) offered.current = { key: `${budgetId}\n${month}`, views: new Set() };
  const listedTabs = tabs.filter((tab) => tab.id === "all" || tab.id === view || tab.count || offered.current.views.has(tab.id));
  for (const tab of listedTabs) offered.current.views.add(tab.id);
  // One toggle: collapse every group, or expand them all once they're collapsed.
  const foldable = groups.filter((g) => g.name !== HIDDEN_GROUP);
  const folded = foldable.length > 0 && foldable.every((g) => collapsed.has(g.name));
  const foldAll = () => persistCollapsed(new Set(folded ? [HIDDEN_GROUP] : groups.map((g) => g.name)));
  if (planner)
    return (
      <div className="budget-layout">
        <Planner
          summaries={summaries}
          retained={planDrafts}
          budget={budget}
          transform={transform}
          onSaved={undoToast}
          focus={planner}
          onFocus={setPlanner}
          onClose={() => setPlanner(null)}
        />
      </div>
    );
  return (
    // The notices are the month's: another month shows its own in one step with its figures.
    <RevealsOf value={month}>
    <div className="budget-layout">
      {/* The column scrolls as one, so its scrollbar runs from the top; the summary and toolbar
          (its bars) stay at the top, and under them the table's header and the name of the group
          that's passing, while the rest scrolls. */}
      <div className="budget-main" ref={bars}>
        {/* Beside the month it's about, in the page header. */}
        <HeaderSlot>
          <MonthNote budget={budget} month={month} edit={edit} />
        </HeaderSlot>
        <div className="budget-sheet" style={amountColumns}>
          <div className="budget-bar summary-strip" data-bar>
            {/* Its own bar where the page is too narrow to keep the month's figures beside it. */}
            <div className="budget-bar rta-bar" data-bar>
              <button
                ref={rtaButton}
                data-tour="unassigned"
                className={`rta ${tone(rta)}`}
                title={rta >= 0 ? t("Assign this money") : t("Take money back from categories")}
                onClick={() => setMover({ source: READY_TO_ASSIGN, name: t("Unassigned"), available: rta, anchor: rtaButton })}
              >
                <span className="rta-figure">
                  <span>{t("Unassigned")}</span>
                  <strong>{money(rta, { symbol: true })}</strong>
                </span>
                <small className="rta-hint">
                  {rta < 0
                    ? t("More is assigned than you have")
                    : setAside
                    ? t("{amount} is set aside for later months", { amount: money(setAside, { symbol: true }) })
                    : rta === 0
                      ? budget.accounts.length
                        ? t("All of it is assigned")
                        : t("No money in yet")
                      : t("Select to assign")}
                </small>
              </button>
            </div>
            <dl className="stats" style={statWidth}>
              <div>
                <dt>{t("Assigned")}</dt>
                <dd>{money(summary.assigned)}</dd>
              </div>
              <div>
                <dt title={t("Changes to category balances, including uncategorized spending and credit-card payment reserves. See Reports for spending totals.")}>{t("Activity")}</dt>
                <dd>{money(monthActivity)}</dd>
              </div>
              <div>
                <dt>{t("Available")}</dt>
                <dd>{money(monthAvailable)}</dd>
              </div>
              {showAgeOfMoney && (
                <div title={t("How long your money waits before you spend it: the average age, in days, of the money in your last 10 payments from cash accounts, spending the oldest money first. Until there are 10, the missing ones count as 0 days. An estimate.")}>
                  <dt>{t("Cash Age")}</dt>
                  <dd>
                    {ageOfMoney.data === undefined ? (
                      ageOfMoney.error ? "—" : <SlowSpinner size={12} label={t("Cash Age")} />
                    ) : ageOfMoney.data === null ? (
                      "—"
                    ) : (
                      // Another month's, or from before an edit, says so once this one's is slow.
                      <span className={ageOfMoney.slow ? "held-late" : undefined}>{tn(ageOfMoney.data, "{count} day", "{count} days")}</span>
                    )}
                    {/* Working it out (again) failed: the last figure stays, and a mark says why, to try again. */}
                    {ageOfMoney.error && (
                      <button className="icon-button age-problem" title={ageOfMoney.error} aria-label={t("Try again")} onClick={ageOfMoney.reload}>
                        <TriangleAlert size={12} aria-hidden />
                      </button>
                    )}
                  </dd>
                </div>
              )}
              {backsBudget(budget) && <LockedStat budget={budget} onOpen={onOpenLiquidity} />}
            </dl>
          </div>
          {/* These scroll away with the rows: the bars keep the room for the categories. */}
          <div className="budget-notices">
            <NeedsYou
              overspent={{ count: counts.overspent, amount: overspentBy }}
              needs={needs}
              shortfalls={summary.futureShortfalls}
              cash={backsBudget(budget) ? { budget, onOpen: onOpenLiquidity } : null}
              onOverspent={() => {
                setMembers(null);
                setView("overspent");
              }}
              onCategorize={onOpenRegister && (() => onOpenRegister({ accountId: "all", needsCategoryOn: needs?.asOfDate }))}
              onMonth={onMonth}
            />
            {cardsFree && setupCard}
            <GuideTipCard
              budget={budget}
              month={month}
              hidden={inPractice}
              covered={saidAlready}
              onShown={setTipShown}
              onCover={(id) => {
                const c = budget.categories.find((x) => x.id === id);
                const row = document.querySelector<HTMLElement>(`.budget-row[data-category="${CSS.escape(id)}"] .available`);
                // The popover opens beside the category, so it's brought into view first.
                row?.scrollIntoView?.({ block: "nearest" });
                const el = row ?? rtaButton.current;
                if (c && el) openMover(c, el);
              }}
              onAssign={() => setMover({ source: READY_TO_ASSIGN, name: t("Unassigned"), available: rta, anchor: rtaButton })}
              onFund={(id) => guideAction({ kind: "fund", categoryId: id })}
            />
            {/* Not on the sample or practice budgets: their milestones aren't anyone's. */}
            {cardsFree && !setupShown && !budget.sample && !inPractice && <JourneyCard budget={budget} budgetId={budgetId} month={month} />}
          </div>
          <div className="budget-bar budget-toolbar" data-bar>
            <Tabs<View>
              label={t("Show categories")}
              value={view}
              onChange={(next) => {
                if (next === view) setLooks((n) => n + 1);
                setMembers(null);
                setView(next);
              }}
              tabs={listedTabs}
            />
            <span className="toolbar-buttons">
              <button
                className="icon-button bordered target-bars-toggle"
                title={showTargetBars ? t("Hide target progress bars") : t("Show target progress bars")}
                aria-label={t("Show target progress bars")}
                aria-pressed={showTargetBars}
                onClick={() => setShowTargetBars(!showTargetBars)}
              >
                {showTargetBars ? <Rows2 size={16} /> : <Rows3 size={16} />}
              </button>
              <button
                className="secondary"
                title={folded ? t("Show every group's categories") : t("Show only group totals")}
                onClick={foldAll}
              >
                {folded ? <ChevronsUpDown size={15} /> : <ChevronsDownUp size={15} />}
                <span className="toolbar-label">{folded ? t("Expand all") : t("Collapse all")}</span>
              </button>
              <button className="secondary" title={t("Every category's targets and money, month by month")} onClick={() => leaveTarget(() => setPlanner({}))}>
                <CalendarRange size={15} /> {t("Calendar")}
              </button>
              <button className="secondary" data-search-anchor="newGroup" title={t("Add a group")} onClick={() => setAddingGroup(true)}>
                <FolderPlus size={15} /> <span className="toolbar-label">{t("Group")}</span>
              </button>
              <PageHelpButton page="budget" />
            </span>
          </div>
          <div
            className="budget-table"
            role="grid"
            aria-label={t("Monthly plan")}
            aria-multiselectable
          >
            <div className="budget-head" role="row">
              <span role="columnheader" className="row-gutter">
                {/* Selects every category on screen; a dash when only some are selected. */}
                <input
                  type="checkbox"
                  className="row-select"
                  aria-label={t("Select all categories")}
                  checked={allChosen}
                  disabled={!visibleOrder.length}
                  ref={(el) => {
                    if (el) el.indeterminate = selected.length > 0 && !allChosen;
                  }}
                  onChange={() => leaveTarget(() => setSelected(allChosen ? [] : visibleOrder))}
                />
              </span>
              <span role="columnheader" className="category-cell">
                <span className="name-slot">{t("Category")}</span>
                <span className="target-cell">{showNeeded && <span className="row-status">{t("Target")}</span>}</span>
              </span>
              <span role="columnheader" className="num">
                {t("Assigned")}
              </span>
              <span role="columnheader" className="num activity-cell">
                {t("Activity")}
              </span>
              <span role="columnheader" className="num">
                {t("Available")}
              </span>
              <span aria-hidden className="row-actions" />
            </div>
            {addingGroup && (
              <div className="group-row adding" role="row">
                <span className="row-gutter" />
                <div className="group-cell">
                  <NameInput value="" label={t("New group name")} placeholder={t("New group name")} onDone={addGroupNamed} />
                </div>
              </div>
            )}
            {/* It comes and goes as spending gets its categories: the rows below ease to their place. */}
            <Reveal key={view} open={showUncategorized}>
              <UncategorizedRow activity={monthUncategorized} credit={summary.uncategorizedCredit} onReview={reviewUncategorized} />
            </Reveal>
            {shown.map(({ name, categories }) => {
              const totals = totalsOf(name);
              const real = name !== HIDDEN_GROUP;
              const closed = collapsed.has(name);
              return (
                <div key={name} className="budget-group" role="rowgroup" data-group={name}>
                  <GroupRow
                    name={name}
                    count={categories.length}
                    totals={totals}
                    open={!closed}
                    editable={real}
                    renaming={renaming?.kind === "group" && renaming.id === name}
                    drop={drop?.kind === "group" && drop.id === name ? drop.where : null}
                    dragging={dragging === name}
                    dnd={real && view === "all" ? dnd : null}
                    movable={real}
                    onToggle={() => toggle(name)}
                    onStartRename={() => setRenaming({ kind: "group", id: name })}
                    onRename={(to) => renameGroupTo(name, to)}
                    onAdd={() => {
                      if (closed) toggle(name);
                      setAdding(name);
                    }}
                    onStep={(delta) => {
                      const i = realGroups.indexOf(name);
                      if (delta < 0 && i <= 0) return;
                      const before = delta < 0 ? realGroups[i - 1] : (realGroups[i + 2] ?? null);
                      edit((d) => moveGroup(d, name, before));
                    }}
                    onMenu={(x, y) => setMenu({ x, y, label: t("Actions for group {name}", { name }), items: groupMenu(name, categories) })}
                  />
                  {!closed &&
                    categories.map((c) => {
                      const count = withRows.get(c.id) ?? 0;
                      const open = count > 0 && !closedSubcategories.has(c.id);
                      const addingHere = addingSubcategory === c.id;
                      return (
                        <div key={c.id} data-category={c.id}>
                          <CategoryRow
                            category={c}
                            showTargetBars={showTargetBars}
                            showNeeded={showNeeded}
                            summary={summaries.get(c.id) ?? blank(c)}
                            selected={selected.includes(c.id)}
                            renaming={renaming?.kind === "category" && renaming.id === c.id}
                            drop={drop?.kind === "category" && drop.id === c.id ? drop.where : null}
                            dragging={dragging === c.id}
                            dnd={view === "all" && real ? dnd : null}
                            onSelect={select}
                            onAssign={assign}
                            onRename={rename}
                            onStartRename={startRename}
                            onMenu={categoryMenu}
                            onMoveMoney={openMover}
                            onActivity={showActivity}
                            onMoves={showMoves}
                            onStep={step}
                            subcategories={count ? (open ? "open" : "closed") : undefined}
                            subcategoryCount={count}
                            onToggleSubcategories={toggleSubcategories}
                          />
                          {(open || addingHere) && (
                            <SubcategoryRows
                              budget={budget}
                              category={c}
                              month={month}
                              open={open}
                              canAdd={supportsPlans(budget) && subcategories.canHaveChildren(c.id)}
                              adding={addingHere}
                              onAdding={setAddingSubcategory}
                              add={addSubcategory}
                              renaming={renamingSubcategory}
                              onStartRename={(s) => setRenamingSubcategory(s.id)}
                              onRename={renameSubcategoryTo}
                              onOpen={openSubcategory}
                              onMenu={subcategoryMenu}
                            />
                          )}
                        </div>
                      );
                    })}
                  {adding === name && (
                    <div className="budget-row adding" role="row">
                      <span className="row-gutter" />
                      <div className="category-cell">
                        <NameInput
                          value=""
                          label={t("New category in {name}", { name })}
                          placeholder={t("New category name")}
                          onDone={(categoryName) => addCategoryTo(name, categoryName)}
                        />
                      </div>
                    </div>
                  )}
                  {real && !closed && !categories.length && adding !== name && view === "all" && (
                    <div className="group-empty" role="row">
                      <button className="link-button" onClick={() => setAdding(name)}>
                        <Plus size={13} /> {t("Add a category")}
                      </button>
                    </div>
                  )}
                </div>
              );
            })}
            {!shown.length && (
              <div className="empty-state compact">
                {view === "all" ? (
                  <>
                    <p>{t("Create a group, then categories for rent, groceries, saving, or anything you care about.")}</p>
                    <button className="secondary" onClick={() => setAddingGroup(true)}>
                      {t("Add a group")}
                    </button>
                  </>
                ) : (
                  <p>{t("No categories match this view this month.")}</p>
                )}
              </div>
            )}
            <div className="budget-total" role="row">
              <span className="row-gutter" />
              <span role="rowheader" className="category-cell">
                {t("Total")}
              </span>
              <span role="gridcell" className="num">
                {money(summary.assigned)}
              </span>
              <span role="gridcell" className="num activity-cell">
                {money(monthActivity)}
              </span>
              <span role="gridcell" className="num">
                {money(monthAvailable)}
              </span>
              <span className="row-actions" />
            </div>
          </div>
        </div>
      </div>
      <aside className={`inspector${selected.length ? " open" : ""}`} aria-label={t("Details")}>
        <BudgetInspector
          budget={budget}
          summary={summary}
          summaries={summaries}
          month={month}
          selected={selectedCategories}
          visibleIds={visibleIds}
          onAutoAssign={(mode, label, ids, all, change, asOfMonth, underfunded) => void autoAssign(mode, label, ids, all, change, asOfMonth, underfunded)}
          budgetId={budgetId}
          transform={transform}
          onEditCategory={onEditCategory}
          onAsk={onAsk}
          onPayCard={onPayCard}
          onClear={() => leaveTarget(() => setSelected([]))}
          edit={edit}
          targetOpen={!!targetFor && selected.length === 1 && selected[0] === targetFor}
          onTargetOpen={(open) => setTargetFor(open && selected.length === 1 ? selected[0] : null)}
          targetLeaving={targetLeaving}
          onSaved={undoToast}
          onPlan={(id) => setPlanner({ categoryId: id, month })}
          onSnooze={(c, on) => void snooze(c, on)}
          onShowView={(next) => {
            setMembers(null);
            setView(next);
          }}
        />
      </aside>
      {activity && (
        <ActivityPopover
          budget={budget}
          categoryId={activity.category.id}
          categoryName={activity.category.name}
          month={month}
          anchor={activity.anchor}
          onClose={() => setActivity(null)}
          onOpenRegister={(subcategory) => {
            setActivity(null);
            onOpenRegister?.({ accountId: "all", category: activity.category.id, ...(subcategory ? { subcategory } : {}), from: `${month}-01`, to: monthEnd(month) });
          }}
        />
      )}
      {moves && (
        <MovesPopover
          budget={budget}
          categoryId={moves.category.id}
          categoryName={moves.category.name}
          month={month}
          assigned={summaries.get(moves.category.id)?.assigned ?? 0}
          anchor={moves.anchor}
          onClose={() => setMoves(null)}
          onMoveFunds={() => {
            const c = moves.category;
            setMoves(null);
            // Moving funds starts from the category's Available, as it does in the row.
            const pill = document.querySelector<HTMLElement>(`[data-category="${c.id}"] .available`);
            if (pill) openMover(c, pill);
          }}
        />
      )}

      {menu && (
        <Menu open onClose={() => setMenu(null)} anchor={{ x: menu.x, y: menu.y }} items={menu.items} label={menu.label} />
      )}
      {mover && (
        <MoveMoneyPopover
          budget={budget}
          anchor={mover.anchor}
          source={mover.source}
          sourceName={mover.name}
          available={mover.available}
          balances={available}
          readyToAssign={rta}
          onMove={moveMoney}
          onClose={() => setMover(null)}
          into={mover.into}
          onExplain={
            mover.source === READY_TO_ASSIGN
              ? () => {
                  setMover(null);
                  openExplain({ kind: "unassigned" });
                }
              : undefined
          }
        />
      )}
      {deleting?.kind === "category" && (
        <DeleteCategory
          budget={budget}
          category={deleting.category}
          available={available}
          transform={transform}
          close={() => setDeleting(null)}
          done={(message) => {
            const c = deleting.category;
            setSelected((s) => s.filter((id) => id !== c.id));
            setDeleting(null);
            undoToast(message);
          }}
        />
      )}
      {deleting?.kind === "group" && (
        <DeleteGroup
          name={deleting.name}
          count={budget.categories.filter((c) => c.group === deleting.name).length}
          groups={realGroups.filter((g) => g !== deleting.name)}
          close={() => setDeleting(null)}
          confirm={(moveTo) => {
            const name = deleting.name;
            setDeleting(null);
            void act(() => deleteGroup(name, moveTo)).then(
              (done) => done && undoToast(moveTo ? t("Deleted {name}; its categories moved to {group}.", { name, group: moveTo }) : t("Deleted {name}.", { name })),
            );
          }}
        />
      )}
    </div>
    </RevealsOf>
  );
}

function DeleteGroup({
  name,
  count,
  groups,
  close,
  confirm,
}: {
  name: string;
  count: number;
  groups: string[];
  close: () => void;
  confirm: (moveTo?: string) => void;
}) {
  const [moveTo, setMoveTo] = useState(groups[0] ?? "");
  return (
    <Modal title={t("Delete {name}?", { name })} close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          confirm(count ? moveTo : undefined);
        }}
      >
        {count ? (
          groups.length ? (
            <label>
              {tn(count, "Move its {count} category to", "Move its {count} categories to")}
              <select value={moveTo} onChange={(e) => setMoveTo(e.target.value)}>
                {groups.map((g) => (
                  <option key={g}>{g}</option>
                ))}
              </select>
            </label>
          ) : (
            <p>{t("This is the only group. Create another group first, or delete its categories.")}</p>
          )
        ) : (
          <p>{t("The group is empty.")}</p>
        )}
        <div className="modal-actions">
          <button type="button" className="secondary" onClick={close}>
            {t("Cancel")}
          </button>
          <button className="danger" disabled={!!count && !groups.length}>
            {t("Delete group")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
