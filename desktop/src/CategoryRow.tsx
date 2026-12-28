import { createElement, Fragment, memo, useEffect, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { CalendarDays, ChevronDown, CircleAlert, CircleCheck, CreditCard, History, MoonStar, MoreHorizontal, Plus } from "lucide-react";
import { deadline, editableAmount, evaluateAmount, money } from "./format";
import type { Category, Summary, TargetLine } from "./types";
import { NEEDS_CATEGORY } from "./uncategorized";
import { HIDDEN_GROUP } from "./categories";
import { formatCount, t, tn, useLanguage } from "./i18n";
import { startEdge } from "./ui/Popover";
import { useChanged } from "./ui/page";
import { forMonth } from "./effectiveTarget";
import { snoozedWords } from "./Snooze";
import { PrivateAmountInput, useAmountsHidden } from "./ui/privacy";

export type CategorySummary = Summary["categories"][number];
/** A category the month's figures don't have yet (one added since they were worked out): no
 * money and no target figures until the engine's are in. */
export const noFigures = (id: string): CategorySummary => ({
  id, assigned: 0, activity: 0, available: 0, carried: 0, creditOverspending: 0, needed: 0, upcoming: 0, removableSurplus: 0,
  targetFundingRequired: 0, targetFundingFunded: 0, availableIndicator: "none", monthTarget: 0,
  status: "zero", eventually: 0, stillNeeded: 0, scheduledGap: 0, hasTarget: false, moveCount: 0, moved: false,
});
export type Drop = "before" | "after" | "into" | null;
/** Drag-and-drop handlers shared by every row (one stable object, so rows stay memoized). */
export type Dnd = {
  start: (kind: "category" | "group", id: string, e: DragEvent) => void;
  over: (kind: "category" | "group", id: string, e: DragEvent) => void;
  drop: (e: DragEvent) => void;
  end: () => void;
};

/**
 * A row's state from the engine's figures (engine.rs): colour follows this month's commitments
 * (`status`), the sector the entire target. Nothing here is worked out again.
 */
export function categoryState(s: CategorySummary) {
  const snoozed = !!s.snoozed;
  // No progress from the engine: the target is inactive or snoozed, not 100% funded.
  const progress = !s.hasTarget || snoozed ? null : (s.targetProgress ?? null);
  return {
    // What the month still needs, overspending included, as the month's total counts it.
    needed: s.stillNeeded,
    // An undated balance's "more needed eventually".
    eventually: s.eventually,
    snoozed,
    progress,
    status: s.status,
    indicator: s.availableIndicator,
    required: s.targetFundingRequired,
    funded: s.targetFundingFunded,
  };
}

type RowState = ReturnType<typeof categoryState>;

/** A single, non-interactive mark inside the existing Move funds button. */
export function AvailableMark({ indicator, progress }: Pick<RowState, "indicator" | "progress">) {
  // A mark that turns into another (funded, overspent) pops in; the first one shown just shows.
  const changed = useChanged(indicator);
  if (indicator === "none") return null;
  const mark = () => {
    switch (indicator) {
      case "cash": return <CircleAlert size={14} />;
      case "payment": return <CreditCard size={14} />;
      case "credit": return (
        <svg width="16" height="14" viewBox="0 0 18 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
          <rect x="1" y="3" width="11" height="10" rx="1.6" />
          <path d="M1 6.5h11M16 3v6m0 3.5v.2" />
        </svg>
      );
      case "scheduled": return <CalendarDays size={14} />;
      case "snoozed": return <MoonStar size={14} />;
      case "met": return <CircleCheck size={14} />;
      case "progress": return (
        <svg width="14" height="14" viewBox="0 0 16 16" className="available-progress" fill="none" stroke="currentColor">
          <circle cx="8" cy="8" r="7" strokeWidth="1.6" />
          <circle className="sector" cx="8" cy="8" r="2.5" strokeWidth="5" pathLength="100" strokeDasharray={`${progress ?? 0} 100`} />
        </svg>
      );
    }
  };
  return (
    <span key={indicator} className={`available-indicator${changed ? " changed" : ""}`} aria-hidden="true" data-indicator={indicator}>
      {mark()}
    </span>
  );
}

export function progressAmounts(period: NonNullable<CategorySummary["targetPeriod"]>) {
  return t("{done} of {total}", { done: money(period.funded), total: money(period.total) });
}

export function progressLabel(category: Category, s: CategorySummary, progress: number) {
  const c = forMonth(category, s);
  if (c.goal?.goal_type === "TB" || (c.goal?.goal_type === "TBD" && s.targetProgress !== undefined))
    return progress >= 100 ? t("Target balance reached") : t("{percent}% of target balance", { percent: progress });
  if (s.targetProgress !== undefined) return t("Target {percent}% funded", { percent: progress });
  return progress >= 100 ? t("This month's target funding is complete") : t("{percent}% of this month's target funding", { percent: progress });
}

/** A target line's text in pieces: `{amount}` as `amount`, `{date}` as a deadline. The engine wrote
 * the rest in the language in use, isolating the two in Arabic itself. */
const lineParts = (line: TargetLine, amount: ReactNode): ReactNode[] =>
  line.text
    .split(/(\{amount\}|\{date\})/)
    .filter(Boolean)
    .map((part) => (part === "{amount}" ? amount : part === "{date}" ? (line.date ? deadline(line.date) : "") : part));
/** A row's target line as one string, for a tooltip or a screen reader: "120.00 needed by the 31st". */
export const targetSentence = (line: TargetLine) => lineParts(line, line.amount === undefined ? "" : money(line.amount)).join("");
/** A row's target line with its amount shown as `amount` (bold in a row, strong in the inspector). */
export const targetLine = (line: TargetLine, amount: ReactNode) => createElement(Fragment, null, ...lineParts(line, amount));

/**
 * Selects a just-focused amount's text a frame later, once it shows the raw number, if it still has
 * focus. In WebKit and Blink select() also focuses the field, so without that check two fields
 * focused in the same frame would take focus back from each other every frame, forever.
 */
export const selectWhileFocused = (input: HTMLInputElement) =>
  requestAnimationFrame(() => {
    if (input.ownerDocument.activeElement === input) input.select();
  });

/** Shows the budget's currency format; switches to the raw number while focused. Accepts math. Enter moves down. */
export function AmountInput({
  amount,
  onSave,
  label,
}: {
  amount: number;
  onSave: (amount: number) => void;
  label: string;
}) {
  const formatted = money(amount);
  const [value, setValue] = useState(formatted);
  const [focused, setFocused] = useState(false);
  const [invalid, setInvalid] = useState(false);
  /**
   * The text was changed since the field took focus. Only then does leaving it save: a field
   * left as it was saves nothing, so it never puts back an amount the budget changed while it
   * had focus. (That was a change nobody made, and it took an applied card's Undo away.)
   */
  const typed = useRef(false);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!focused) setValue(formatted);
    else if (!typed.current) followAmount(field.current, editableAmount(amount), setValue);
  }, [amount, formatted, focused]);
  const commit = () => {
    if (!typed.current) return setInvalid(false);
    try {
      const parsed = evaluateAmount(value);
      setInvalid(false);
      if (parsed !== amount) onSave(parsed);
    } catch {
      setInvalid(true);
    }
  };
  return (
    // Hide amounts (F16): masked until chosen, and hidden again once left.
    <PrivateAmountInput
      remaskOnBlur
      ref={field}
      className={`amount-input${invalid ? " invalid" : ""}`}
      aria-label={label}
      aria-invalid={invalid}
      title={invalid ? t("Enter an amount like 12.50, or math like 10+2.50") : label}
      inputMode="decimal"
      value={value}
      onFocus={(e) => {
        setFocused(true);
        setValue(editableAmount(amount));
        selectWhileFocused(e.currentTarget);
      }}
      onChange={(e) => {
        typed.current = true;
        setValue(e.target.value);
      }}
      onBlur={() => {
        commit();
        typed.current = false;
        setFocused(false);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          const inputs = [...document.querySelectorAll<HTMLInputElement>(".amount-input")];
          const next = inputs[inputs.indexOf(e.currentTarget) + (e.shiftKey ? -1 : 1)];
          if (next) next.focus();
          else e.currentTarget.blur();
        }
        if (e.key === "Escape") {
          typed.current = false;
          setValue(editableAmount(amount));
          setInvalid(false);
          requestAnimationFrame(() => (e.target as HTMLInputElement).blur());
        }
      }}
    />
  );
}

/**
 * A focused amount field nobody has typed in shows the budget's amount as it is now (an
 * assistant's card applied, say), still selected to type over: never the one it took focus with.
 */
export const followAmount = (input: HTMLInputElement | null, text: string, show: (text: string) => void) => {
  if (!input || input.value === text) return;
  show(text);
  selectWhileFocused(input);
};

/** A name field: Enter or blur saves, Escape cancels. */
export function NameInput({
  value,
  label,
  onDone,
  placeholder,
}: {
  value: string;
  label: string;
  onDone: (name: string | null) => void;
  placeholder?: string;
}) {
  const [text, setText] = useState(value);
  const done = useRef(false);
  const finish = (name: string | null) => {
    if (done.current) return;
    done.current = true;
    onDone(name && name.trim() && name.trim() !== value ? name.trim() : null);
  };
  return (
    <input
      className="name-input"
      aria-label={label}
      autoFocus
      placeholder={placeholder}
      maxLength={200}
      value={text}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setText(e.target.value)}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(text);
        if (e.key === "Escape") finish(null);
      }}
      onBlur={() => finish(text)}
    />
  );
}

const moveFocus = (e: KeyboardEvent<HTMLElement>, delta: number) => {
  const all = [...document.querySelectorAll<HTMLElement>(".budget-table [data-row-focus]")];
  all[all.indexOf(e.currentTarget) + delta]?.focus();
};

export const CategoryRow = memo(function CategoryRow({
  category,
  showTargetBars = true,
  showNeeded = true,
  summary: s,
  selected,
  renaming,
  drop,
  dragging,
  dnd,
  onSelect,
  onAssign,
  onRename,
  onStartRename,
  onMenu,
  onMoveMoney,
  onActivity,
  onMoves,
  onStep,
  subcategories,
  subcategoryCount = 0,
  onToggleSubcategories,
}: {
  category: Category;
  showTargetBars?: boolean;
  showNeeded?: boolean;
  summary: CategorySummary;
  selected: boolean;
  renaming: boolean;
  drop: Drop;
  dragging: boolean;
  dnd: Dnd | null;
  onSelect: (id: string, e: { ctrl: boolean; shift: boolean }) => void;
  onAssign: (id: string, amount: number) => void;
  onRename: (id: string, name: string | null) => void;
  onStartRename: (id: string) => void;
  onMenu: (c: Category, x: number, y: number) => void;
  onMoveMoney: (c: Category, anchor: HTMLElement) => void;
  /** Shows the transactions behind the Activity amount. */
  onActivity: (c: Category, anchor: HTMLElement) => void;
  /** The month's itemised moves (`moveCount`), offered beside Assigned. */
  onMoves: (c: Category, anchor: HTMLElement) => void;
  onStep: (id: string, delta: -1 | 1) => void;
  /** Its subcategory rows under it (Request 35): "open" or "closed" when it has any to show, none
   * otherwise. Closed, the name says how many (`subcategoryCount`). */
  subcategories?: "open" | "closed";
  subcategoryCount?: number;
  onToggleSubcategories?: (id: string) => void;
}) {
  // Memoized: follow a change of language too, and of Hide amounts.
  useLanguage();
  useAmountsHidden();
  const state = categoryState(s);
  const target = s.targetLine;
  // What it holds beyond its target shows even where what targets need doesn't.
  const extra = target?.kind === "moreThanNeeded";
  const progressText = state.progress === null ? "" : [
    progressLabel(category, s, state.progress),
    s.targetPeriod && state.progress < 100 && progressAmounts(s.targetPeriod),
  ].filter(Boolean).join(" · ");
  const reason = state.indicator === "scheduled" ? [
    t("Scheduled transaction"),
    s.scheduledGap > 0 && s.scheduledGap < state.needed && t("{amount} more needed this month", { amount: money(s.scheduledGap) }),
  ].filter(Boolean).join(" · ")
    : state.indicator === "payment" ? t("set aside for the card")
    : state.indicator === "snoozed" ? snoozedWords(s)
    : state.indicator === "cash" ? t("Overspent: cover it from another category")
    : state.indicator === "credit" ? t("Overspent on a credit card: this becomes card debt unless you cover it") : "";
  const description = [reason, progressText, target && targetSentence(target)].filter(Boolean).join("\n");
  // Set on every press in the row, so a press on the checkbox never starts a drag.
  const pressedBox = useRef(false);
  const menu = (e: MouseEvent) => {
    e.preventDefault();
    onMenu(category, e.clientX, e.clientY);
  };
  const statusId = `target-${category.id}`;
  const canDrag = !!dnd && !renaming;
  const dragStart = (e: DragEvent) => {
    if (pressedBox.current) e.preventDefault();
    else dnd?.start("category", category.id, e);
  };
  // Overspending and scheduled commitments remain visible when a target is snoozed.
  const status = state.status === "negative" ? (
    <span className="row-status over">
      {t("{amount} overspent", { amount: <b>{money(-s.available)}</b> })}
    </span>
  ) : state.status === "credit" ? (
    <span className="row-status">
      {t("{amount} overspent on a card", { amount: <b>{money(-s.available)}</b> })}
    </span>
  ) : (showNeeded || extra) && target?.amount !== undefined ? (
    // Only this month's need is a warning; a balance with no date is needed "eventually".
    <span className={`row-status${state.status === "underfunded" ? "" : " later"}`} title={targetSentence(target)}>
      {targetLine(target, <b>{money(target.amount)}</b>)}
    </span>
  ) : state.indicator === "snoozed" ? (
    // Snoozed isn't something a target still needs: it shows whether or not those do, as it always has.
    <span className="snoozed" title={snoozedWords(s)}>
      <MoonStar size={11} aria-hidden /> {t("Snoozed")}
    </span>
  ) : showNeeded && target ? (
    <span className="row-status">{targetSentence(target)}</span>
  ) : (
    <span className="row-status" />
  );
  return (
    <div
      role="row"
      aria-selected={selected}
      data-category={category.id}
      data-payment={category.paymentAccountId ? "" : undefined}
      className={`budget-row${selected ? " selected" : ""}${dragging ? " dragging" : ""}${drop ? ` drop-${drop}` : ""}`}
      onClick={(e) => onSelect(category.id, { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey })}
      onContextMenu={menu}
      onDragOver={dnd ? (e) => dnd.over("category", category.id, e) : undefined}
      onDrop={dnd?.drop}
      onPointerDown={(e) => (pressedBox.current = (e.target as HTMLElement).classList.contains("row-select"))}
    >
      {/* The gutter holds the selection box. It drags the row, as the name does. */}
      <div
        role="gridcell"
        className="row-gutter"
        draggable={canDrag}
        onDragStart={canDrag ? dragStart : undefined}
        onDragEnd={dnd?.end}
      >
        {/* Out of the tab order (Space on the name toggles instead), so rows keep one stop each. */}
        <input
          type="checkbox"
          className="row-select"
          tabIndex={-1}
          aria-label={t("Select {name}", { name: category.name })}
          checked={selected}
          // Focus stays where it was, so Escape and the arrow keys keep working after a click.
          onMouseDown={(e) => e.preventDefault()}
          onClick={(e) => e.stopPropagation()}
          // A checkbox's change comes from a click, so Shift still selects a range.
          onChange={(e) => onSelect(category.id, { ctrl: true, shift: (e.nativeEvent as globalThis.MouseEvent).shiftKey })}
        />
      </div>
      {/* The whole name cell drags too, so a category can be picked up by its name. */}
      <div
        role="gridcell"
        className="category-cell"
        draggable={canDrag}
        onDragStart={canDrag ? dragStart : undefined}
        onDragEnd={dnd?.end}
      >
        {renaming ? (
          <NameInput value={category.name} label={t("Rename {name}", { name: category.name })} onDone={(name) => onRename(category.id, name)} />
        ) : (
          <>
            <span className="name-slot">
              <button
                className="category-name"
                data-row-focus
                aria-describedby={statusId}
                onDoubleClick={() => !category.paymentAccountId && onStartRename(category.id)}
                onKeyDown={(e) => {
                  if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
                    e.preventDefault();
                    onStep(category.id, e.key === "ArrowUp" ? -1 : 1);
                  } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                    e.preventDefault();
                    moveFocus(e, e.key === "ArrowUp" ? -1 : 1);
                  } else if (e.key === " ") {
                    // Space toggles the row in the selection, as its checkbox does; Enter selects it alone.
                    e.preventDefault();
                    onSelect(category.id, { ctrl: true, shift: e.shiftKey });
                  } else if (e.key === "F2" && !category.paymentAccountId) onStartRename(category.id);
                  else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
                    e.preventDefault();
                    const r = e.currentTarget.getBoundingClientRect();
                    onMenu(category, startEdge(r), r.bottom);
                  }
                }}
                title={category.note ? `${category.name}\n${category.note}` : category.name}
              >
                <span className="name">
                  {category.name}
                  {/* "Dining Out · 2": a closed category's subcategory rows, counted. */}
                  {subcategories === "closed" && <span className="subcategory-count"> · {formatCount(subcategoryCount)}</span>}
                </span>
              </button>
              {/* After the name, as a group's is, so every name starts at the same edge: shows or
                  hides the subcategory rows. */}
              {subcategories && (
                <button
                  type="button"
                  className="subcategory-toggle"
                  aria-expanded={subcategories === "open"}
                  aria-label={
                    subcategories === "open"
                      ? t("Hide subcategories of {name}", { name: category.name })
                      : t("Show subcategories of {name}", { name: category.name })
                  }
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleSubcategories?.(category.id);
                  }}
                >
                  <ChevronDown size={14} aria-hidden />
                </button>
              )}
            </span>
            {/* What its target asks for, over how far along it is: the table's Target column. */}
            <span className="target-cell" id={statusId}>
              {status}
              {showTargetBars && state.progress !== null ? (
                <span
                  className={`target-bar${state.status === "negative" ? " over" : state.needed ? "" : state.eventually ? " optional" : " funded"}`}
                  title={progressText}
                >
                  <i style={{ width: `${state.progress}%` }} />
                </span>
              ) : (
                <span className="target-bar none" />
              )}
            </span>
          </>
        )}
      </div>
      <div
        role="gridcell"
        className={`assigned-cell${s.moveCount ? " has-moves" : ""}${s.moved ? " moved" : ""}${s.assigned ? "" : " zero"}`}
        onClick={(e) => e.stopPropagation()}
      >
        {s.moveCount > 0 && (
          <button
            className="moves-button"
            aria-label={tn(s.moveCount, "{count} move in {name} this month", "{count} moves in {name} this month", { name: category.name })}
            title={s.moved ? t("Money moved this month. Show moves") : t("Show this month's moves")}
            onClick={(e) => onMoves(category, e.currentTarget)}
          >
            <History size={13} />
          </button>
        )}
        <AmountInput label={t("Assigned to {name}", { name: category.name })} amount={s.assigned} onSave={(v) => onAssign(category.id, v)} />
      </div>
      <div role="gridcell" className={`num muted activity-cell${s.activity ? "" : " zero"}`}>
        {s.activity ? (
          <button
            className="activity-button"
            aria-label={t("{amount} activity in {name}. Show transactions", { amount: money(s.activity), name: category.name })}
            title={category.paymentAccountId ? t("Open this card's transactions for the month") : t("Show these transactions")}
            onClick={(e) => {
              e.stopPropagation();
              onActivity(category, e.currentTarget);
            }}
          >
            {money(s.activity)}
          </button>
        ) : (
          money(s.activity)
        )}
      </div>
      <div role="gridcell" className="num">
        <button
          className={`available ${state.status}`}
          aria-label={
            state.status === "credit"
              ? t("{amount} available in {name}, overspent on a credit card. Move funds", { amount: money(s.available), name: category.name })
              : state.status === "underfunded" && target
                ? t("{amount} available in {name}, {target}. Move funds", { amount: money(s.available), name: category.name, target: targetSentence(target) })
                : t("{amount} available in {name}. Move funds", { amount: money(s.available), name: category.name })
          }
          aria-description={state.status === "underfunded" ? [reason, progressText].filter(Boolean).join(" · ") || undefined : description || undefined}
          title={description ? `${description}\n${t("Move funds")}` : t("Move funds")}
          onClick={(e) => {
            e.stopPropagation();
            onMoveMoney(category, e.currentTarget);
          }}
        >
          <AvailableMark indicator={state.indicator} progress={state.progress} />
          {money(s.available)}
        </button>
      </div>
      {/* The row's menu, in a column of its own at the end, so nothing floats over the name. */}
      <div role="gridcell" className="row-actions">
        <button
          className="icon-button"
          aria-label={t("Actions for {name}", { name: category.name })}
          onClick={(e) => {
            e.stopPropagation();
            const r = e.currentTarget.getBoundingClientRect();
            onMenu(category, startEdge(r), r.bottom);
          }}
        >
          <MoreHorizontal size={16} />
        </button>
      </div>
    </div>
  );
});

/** Whether this month's uncategorized spending is debt on a card or cash, as a category's overspending. */
export const uncategorizedStatus = (activity: number, credit: number) => (credit > 0 && credit >= -activity ? "credit" : "negative");

/**
 * This month's spending with no category, as YNAB's Uncategorized row: overspending until it has
 * one. It isn't a category, so nothing is assigned to it; it opens those transactions.
 */
export function UncategorizedRow({ activity, credit, onReview }: { activity: number; credit: number; onReview?: () => void }) {
  const status = uncategorizedStatus(activity, credit);
  return (
    <div role="row" className="budget-row uncategorized-row">
      <div role="gridcell" className="row-gutter" />
      <div role="gridcell" className="category-cell">
        <span className="name-slot">
          <button className="category-name" data-row-focus onClick={onReview} title={t("Show this month's spending that needs a category")}>
            <span className="name">{t("Uncategorized")}</span>
          </button>
        </span>
        <span className="target-cell">
          <span className="row-status">{t(NEEDS_CATEGORY)}</span>
          <span className="target-bar none" />
        </span>
      </div>
      <div role="gridcell" className="num muted zero">
        {money(0)}
      </div>
      <div role="gridcell" className="num muted activity-cell">
        {money(activity)}
      </div>
      <div role="gridcell" className="num">
        <button
          className={`available ${status}`}
          aria-label={
            status === "credit"
              ? t("{amount} uncategorized this month, overspent on a credit card. Show transactions", { amount: money(activity) })
              : t("{amount} uncategorized this month. Show transactions", { amount: money(activity) })
          }
          title={
            status === "credit"
              ? t("Spent on a card with no category: this is card debt until it has one")
              : t("Spent with no category: like overspending, it comes out of next month's Unassigned")
          }
          onClick={onReview}
        >
          {status === "credit" && <CreditCard size={12} />}
          {money(activity)}
        </button>
      </div>
      <div role="gridcell" className="row-actions" />
    </div>
  );
}

export function GroupRow({
  name,
  count,
  totals,
  open,
  editable,
  renaming,
  drop,
  dragging,
  dnd,
  movable,
  onToggle,
  onRename,
  onStartRename,
  onAdd,
  onMenu,
  onStep,
}: {
  name: string;
  count: number;
  totals: { assigned: number; activity: number; available: number };
  open: boolean;
  editable: boolean;
  renaming: boolean;
  drop: Drop;
  dragging: boolean;
  dnd: Dnd | null;
  /** Whether the group itself can be dragged (categories can still be dropped into it). */
  movable: boolean;
  onToggle: () => void;
  onRename: (name: string | null) => void;
  onStartRename: () => void;
  onAdd: () => void;
  onMenu: (x: number, y: number) => void;
  onStep: (delta: -1 | 1) => void;
}) {
  const canDrag = !!dnd && movable && !renaming;
  return (
    <div
      role="row"
      aria-expanded={open}
      className={`group-row${dragging ? " dragging" : ""}${drop ? ` drop-${drop}` : ""}`}
      onDragOver={dnd ? (e) => dnd.over("group", name, e) : undefined}
      onDrop={dnd?.drop}
      onContextMenu={(e) => {
        if (!editable) return;
        e.preventDefault();
        onMenu(e.clientX, e.clientY);
      }}
    >
      {/* Drags the group, as the name does. */}
      <div
        role="gridcell"
        className="row-gutter"
        draggable={canDrag}
        onDragStart={canDrag ? (e) => dnd.start("group", name, e) : undefined}
        onDragEnd={dnd?.end}
      />
      <div
        role="rowheader"
        className="group-cell"
        draggable={canDrag}
        onDragStart={canDrag ? (e) => dnd.start("group", name, e) : undefined}
        onDragEnd={dnd?.end}
        // The band past the name folds the group too.
        onClick={(e) => e.target === e.currentTarget && onToggle()}
      >
        {renaming ? (
          <NameInput value={name} label={t("Rename group {name}", { name })} onDone={onRename} />
        ) : (
          <button
            className="group-name"
            data-row-focus
            aria-expanded={open}
            onClick={onToggle}
            onDoubleClick={() => editable && onStartRename()}
            onKeyDown={(e) => {
              if (e.altKey && editable && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
                e.preventDefault();
                onStep(e.key === "ArrowUp" ? -1 : 1);
              } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                e.preventDefault();
                moveFocus(e, e.key === "ArrowUp" ? -1 : 1);
              } else if (e.key === "F2" && editable) onStartRename();
            }}
          >
            <span>{name === HIDDEN_GROUP ? t(HIDDEN_GROUP) : name}</span>
            <small className="group-count">{count}</small>
            <ChevronDown className="group-chevron" size={14} aria-hidden />
          </button>
        )}
        {editable && !renaming && (
          <button className="icon-button group-add" aria-label={t("Add a category to {name}", { name })} title={t("Add category")} onClick={onAdd}>
            <Plus size={14} />
          </button>
        )}
      </div>
      <div role="gridcell" className={`num${totals.assigned ? "" : " zero"}`}>
        {money(totals.assigned)}
      </div>
      <div role="gridcell" className={`num activity-cell${totals.activity ? "" : " zero"}`}>
        {money(totals.activity)}
      </div>
      <div role="gridcell" className={`num${totals.available ? "" : " zero"}`}>
        {money(totals.available)}
      </div>
      <div role="gridcell" className="row-actions">
        {editable && !renaming && (
          <button
            className="icon-button"
            aria-label={t("Actions for group {name}", { name })}
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              onMenu(startEdge(r), r.bottom);
            }}
          >
            <MoreHorizontal size={16} />
          </button>
        )}
      </div>
    </div>
  );
}
