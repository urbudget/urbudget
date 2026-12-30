import { ExplainView, runAction, useExplained, type Explained } from "./Guide";
import { openLearn, useGuideActions } from "./guideState";
import { useEffect, useRef, useState, type RefObject } from "react";
import { CalendarRange, ChevronRight, CircleCheck, CreditCard, MessageSquareText, Settings2, Target, TriangleAlert, X } from "lucide-react";
import { CategoryNotes, TargetEditor, useTargetEditorReady } from "./TargetEditor";
import { SnoozeButton, SnoozeNote } from "./Snooze";
import { canPlan } from "./plan/model";
import { AUTO_ASSIGN, QuickAssign, type UnderfundedChoice } from "./QuickAssign";
import { MonthOverview, type MonthView } from "./MonthOverview";
import { editableAmount, evaluateAmount, formatDate, money, monthOnly, tone } from "./format";
import { AvailableMark, categoryState, followAmount, noFigures, progressAmounts, progressLabel, selectWhileFocused, targetLine, targetSentence, type CategorySummary } from "./CategoryRow";
import { MoveList, moveDay, useCategoryMoves } from "./MovesPopover";
import { CategoryLoans } from "./LoanHeader";
import { SubcategoryManager } from "./SubcategoryManager";
import type { Budget, Category, MoneyMove, Summary } from "./types";
import type { Transform } from "./useBudget";
import { accountIn, useAccountView } from "./accountView";
import { workflow, type Step } from "./steps";
import { useTargetKind, type TargetMonthContext } from "./TargetFields";
import { forMonth } from "./effectiveTarget";
import { editorCategory } from "./targetChanges";
import type { EffectiveTarget } from "./types";
import { Bar, Reveal, Steady, useToast } from "./ui";
import { PrivateAmountInput, useMasked } from "./ui/privacy";
import { t, tn } from "./i18n";
import type { Leaving } from "./Unsaved";

/**
 * History entries name a quick-assign option by its internal name; show its label. Older
 * entries say "Auto-assign" and "Ready to assign", so they read like new ones.
 */
const moveText = (text: string) =>
  text
    .replace(/^(?:Auto-assign|Quick assign): (\w+)/, (whole, mode: string) => {
      const option = AUTO_ASSIGN.find((a) => a.mode === mode);
      return option ? `Quick assign: ${option.label.toLowerCase()}` : whole.replace("Auto-assign", "Quick assign");
    })
    .replace(/\bReady to assign\b/g, "Unassigned");
/** "Quick assign: underfunded (38 categories)" as the change and its quieter detail. */
const moveParts = (text: string) => {
  const m = moveText(text).match(/^(.*?) \((\d+ categor(?:y|ies))\)$/);
  return m ? { what: m[1], detail: m[2] } : { what: moveText(text), detail: "" };
};
/**
 * Hide amounts (F16): a move's description is kept text with its figures written in (by this app
 * or the engine), so while they're hidden it's named by its kind instead, never filtered.
 */
const maskedMove = (m: MoneyMove) =>
  m.kind === "assign" ? t("Assigned") : m.kind === "move" ? t("Moved money") : m.kind === "merge" ? t("Merged categories") : m.kind === "quickAssign" ? t("Quick assign") : t("Change hidden while amounts are hidden");

/** An amount that can be left empty: math allowed, Enter or leaving saves, Escape puts it back. */
function OptionalAmountInput({
  id,
  amount,
  onSave,
}: {
  id: string;
  amount: number | undefined;
  onSave: (amount: number | undefined) => void;
}) {
  const shown = amount === undefined ? "" : money(amount);
  const editable = amount === undefined ? "" : editableAmount(amount);
  const [value, setValue] = useState(shown);
  const [focused, setFocused] = useState(false);
  const [invalid, setInvalid] = useState(false);
  /** Changed since it took focus: only then does leaving it save (AmountInput). */
  const typed = useRef(false);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!focused) setValue(shown);
    else if (!typed.current) followAmount(field.current, editable, setValue);
  }, [shown, editable, focused]);
  const commit = () => {
    if (!typed.current) return setInvalid(false);
    try {
      const parsed = value.trim() ? evaluateAmount(value) : undefined;
      if (parsed !== undefined && parsed < 0) throw new Error("Negative");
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
      id={id}
      className={`amount-input${invalid ? " invalid" : ""}`}
      aria-invalid={invalid}
      title={invalid ? t("Enter an amount like 5000, or math like 2500*2") : undefined}
      inputMode="decimal"
      placeholder={t("Add")}
      value={value}
      onFocus={(e) => {
        setFocused(true);
        setValue(editable);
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
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") {
          const input = e.currentTarget;
          typed.current = false;
          setValue(editable);
          setInvalid(false);
          requestAnimationFrame(() => input.blur());
        }
      }}
    />
  );
}

/**
 * The month's targets beside the income expected each month, as YNAB's Cost to Be Me compares
 * them. Each target's amount for the month comes from Rust (monthTarget): a refill's whole amount
 * and a yearly target's monthly share, with no carryover deducted.
 */
function TargetsAndIncome({
  funding,
  budget,
  month,
  edit,
}: {
  budget: Budget;
  month: string;
  /** The month's targets over the visible categories and what the month's expected income leaves
   * after them (domain.rs MonthFunding `monthTargets`, `leftAfterTargets`). */
  funding: Summary["monthFunding"];
  edit: (fn: (b: Budget) => void, steps?: Step[]) => void;
}) {
  // The field edits the budget's own expected income; the comparison is the month's, a later
  // month's change included (ahead.rs `expected_income_in`).
  const income = budget.expectedIncome;
  const targets = funding.monthTargets;
  const left = funding.leftAfterTargets;
  return (
    <section className="month-cost" aria-label={t("Targets and income")}>
      <dl className="detail-list">
        <div>
          <dt>{t("{month}'s targets", { month: monthOnly(month) })}</dt>
          <dd>{money(targets)}</dd>
        </div>
        <div>
          <dt>
            <label htmlFor="expected-income">{t("Expected income")}</label>
          </dt>
          <dd>
            <OptionalAmountInput
              id="expected-income"
              amount={income}
              onSave={(amount) =>
                edit((b) => {
                  if (amount === undefined) delete b.expectedIncome;
                  else b.expectedIncome = amount;
                }, [workflow({ type: "setForecast", expectedIncome: amount ?? null })])
              }
            />
          </dd>
        </div>
      </dl>
      {left === null ? (
        <p className="help">{t("The income you expect each month, to compare with what your targets ask for.")}</p>
      ) : (
        <p className={`target-status${left < 0 ? " short" : ""}`}>
          {left < 0 ? <TriangleAlert size={14} /> : <CircleCheck size={14} />}
          <span>
            {left < 0
              ? t("Targets are {amount} more than expected income", { amount: <strong>{money(-left)}</strong> })
              : t("{amount} left after targets", { amount: <strong>{money(left)}</strong> })}
          </span>
        </p>
      )}
    </section>
  );
}

export function BudgetInspector(props: Omit<Parameters<typeof InspectorPanel>[0], "explained" | "kind">) {
  const { budget, month, selected, summaries } = props;
  const only = selected.length === 1 ? selected[0] : null;
  const row = only && (summaries.get(only.id) ?? noFigures(only.id));
  const explained = useExplained(budget, month, only && { kind: "category", id: only.id });
  // Its kind of target this month, as the engine names it, for its own target's figures.
  const { kind, ready } = useTargetKind(budget, only && forMonth(only, row).target > 0 && !row!.effectiveTarget ? only.id : null, month);
  // A category just picked (or its next month) comes in one step with its target's kind and what's
  // said of it, which sit in the middle of the panel. An edit to the one on screen doesn't wait: it
  // shows as it's made. Its figures are in already, so they don't wait long for the words (`of`).
  const at = `${month} ${only?.id}`;
  const whole = useRef("");
  if (ready && !explained.waiting) whole.current = at;
  // Its target's editor opens with its fields in it, rather than growing as they come.
  const editable = useTargetEditorReady(budget, props.targetOpen && only ? editorCategory(only, row?.targetVersions) : null, month);
  return (
    <Steady waiting={!!only && (whole.current !== at || !editable)} of={at}>
      <InspectorPanel {...props} explained={explained} kind={kind} />
    </Steady>
  );
}

function InspectorPanel({
  explained,
  kind,
  budget,
  budgetId = "",
  summary,
  summaries,
  month,
  currentMonth,
  selected,
  visibleIds,
  onAutoAssign,
  onEditCategory,
  onClear,
  edit,
  transform,
  targetOpen,
  onTargetOpen,
  targetLeaving,
  onSaved,
  onAsk,
  onPayCard,
  onShowView,
  onPlan,
  onSnooze,
}: {
  /** What one selected category's figures mean, once it's in. */
  explained: Explained;
  /** Its kind of target in the month, in the engine's words. */
  kind: string | undefined;
  /** Snoozes a category's target for the month shown, or ends that: saved at once, with Undo. */
  onSnooze?: (category: Category, on: boolean) => void;
  /** Opens the category's Plan page: its months ahead, planned from its target (Request 72). */
  onPlan?: (categoryId: string) => void;
  /** Shows the budget's categories in one of its filter tabs (This month's links). */
  onShowView?: (view: MonthView) => void;
  /** Where a selection's remembered Quick assign limit is kept. */
  budgetId?: string;
  /** An engine change saved as one step: a target with its Forecast treatment, a category's note. */
  transform: Transform;
  /** Opens the assistant about the selected categories (by name). */
  onAsk?: (names: string[]) => void;
  /** Pays the credit card a payment category belongs to (by account id). */
  onPayCard?: (accountId: string) => void;
  edit: (fn: (b: Budget) => void) => void;
  /** Whether the single selected category's target editor is open. */
  targetOpen: boolean;
  onTargetOpen: (open: boolean) => void;
  /** The open target editor's way out, for what would close it from outside. */
  targetLeaving?: RefObject<Leaving | null>;
  onSaved: (message: string) => void;
  budget: Budget;
  summary: Summary;
  summaries: Map<string, CategorySummary>;
  month: string;
  selected: Category[];
  visibleIds: string[];
  onAutoAssign: (mode: string, label: string, ids: string[], all: boolean, change: number, asOfMonth: string, underfunded?: UnderfundedChoice) => void;
  onEditCategory: (c: Category) => void;
  onClear: () => void;
} & TargetMonthContext) {
  const [showMoves, setShowMoves] = useState(false);
  const [allCategoryMoves, setAllCategoryMoves] = useState(false);
  const masked = useMasked();
  const of = (c: Category) => summaries.get(c.id) ?? noFigures(c.id);
  // A single category's moves this month, read only when it has any (the engine's `categoryMoves`).
  const only = selected.length === 1 ? selected[0] : null;
  const oneMoves = useCategoryMoves(budget, only && of(only).moveCount ? only.id : null, month);
  // Whether a card payment category's card is one the Make a payment shortcut pays (the engine's).
  const accounts = useAccountView(budget);
  if (!selected.length) {
    const moves = [...(budget.moneyMoves ?? [])].filter((m) => m.month === month).reverse();
    return (
      <MonthOverview
        budget={budget}
        budgetId={budgetId}
        summary={summary}
        month={month}
        visibleIds={visibleIds}
        onAutoAssign={onAutoAssign}
        onShowView={onShowView}
        income={<TargetsAndIncome funding={summary.monthFunding} budget={budget} month={month} edit={edit} />}
        recent={
          <section className="recent-moves">
            <h3>{t("Recent changes")}</h3>
            {moves.length ? (
              <ul>
                {(showMoves ? moves : moves.slice(0, 4)).map((m, i) => {
                  const { what, detail } = masked ? { what: maskedMove(m), detail: "" } : moveParts(m.description);
                  return (
                    <li key={i}>
                      <time>{moveDay(m.at)}</time>
                      <span>
                        {what}
                        {detail && <small>{detail}</small>}
                      </span>
                    </li>
                  );
                })}
              </ul>
            ) : (
              <p className="help">{t("Assignments and moves you make this month appear here.")}</p>
            )}
            {moves.length > 4 && (
              <button className="link-button" onClick={() => setShowMoves(!showMoves)}>
                {showMoves ? t("Show fewer") : t("Show all {count}", { count: moves.length })}
              </button>
            )}
          </section>
        }
      />
    );
  }
  const ids = selected.map((c) => c.id);
  const totals = selected.reduce(
    (t, c) => {
      const s = of(c);
      return { assigned: t.assigned + s.assigned, activity: t.activity + s.activity, available: t.available + s.available, needed: t.needed + categoryState(s).needed };
    },
    { assigned: 0, activity: 0, available: 0, needed: 0 },
  );
  const one = selected.length === 1 ? selected[0] : null;
  const s = one ? of(one) : null;
  // Its target in this month: a change from an earlier month when one applies (Request 59).
  const oneInMonth = one ? forMonth(one, s) : null;
  const oneState = s ? categoryState(s) : null;
  // A single category's target as a sentence, with its deadline; it says what Still needed would.
  const oneTarget = s?.targetLine ?? null;
  const sentenceNeeded = oneTarget?.amount !== undefined && oneTarget.amount === totals.needed;
  const MOVES_SHOWN = 5;
  // What an assignment brings or takes away opens and folds; another selection simply shows its own.
  const chosen = ids.join(",");
  // It has a target to say something of: an amount in the month, or a linked loan's plan.
  const targeted = !!s?.effectiveTarget || (oneInMonth?.target ?? 0) > 0;
  /** The target's editor, or its buttons while it's closed: Edit target, and the month's Snooze. */
  const editor = (c: Category, row: CategorySummary | null) => (
    <TargetEditor
      category={editorCategory(c, row?.targetVersions)}
      budget={budget}
      month={month}
      currentMonth={currentMonth}
      transform={transform}
      open={targetOpen}
      onOpenChange={onTargetOpen}
      leaving={targetLeaving}
      onSaved={onSaved}
      beside={
        onSnooze && row?.snooze && (
          <SnoozeButton
            on={row.snooze === "on"}
            label={row.effectiveTarget ? t("Snooze extra payment") : undefined}
            onClick={() => onSnooze(c, row.snooze !== "on")}
          />
        )
      }
    />
  );
  return (
    <>
      <div className="inspector-head">
        <div>
          <h2>{one ? one.name : tn(selected.length, "{count} category", "{count} categories")}</h2>
          <p>{one ? one.group : t("Selected")}</p>
        </div>
        <span className="inspector-head-actions">
          {onAsk && (
            <button
              className="icon-button"
              aria-label={t("Ask the assistant")}
              title={t("Ask the assistant about this")}
              onClick={() => onAsk(selected.map((c) => c.name))}
            >
              <MessageSquareText size={16} />
            </button>
          )}
          <button className="icon-button" aria-label={t("Clear selection")} title={t("Clear selection (Esc)")} onClick={onClear}>
            <X size={16} />
          </button>
        </span>
      </div>
      <div className={`inspector-amount ${tone(totals.available)}`}>
        {money(totals.available, { symbol: true })} <small>{one?.paymentAccountId ? t("set aside for the card") : t("available")}</small>
      </div>
      {one?.paymentAccountId && onPayCard && accountIn(accounts, one.paymentAccountId)?.cardDestination && (
        <button className="primary pay-card" onClick={() => onPayCard(one.paymentAccountId!)}>
          <CreditCard size={15} aria-hidden /> {t("Make a payment")}
        </button>
      )}
      <dl className="detail-list">
        {s && (
          <div>
            <dt>{t("Carried from last month")}</dt>
            <dd>{money(s.carried)}</dd>
          </div>
        )}
        <div>
          <dt>{t("Assigned this month")}</dt>
          <dd>{money(totals.assigned)}</dd>
        </div>
        <div>
          <dt>{t("Activity this month")}</dt>
          <dd>{money(totals.activity)}</dd>
        </div>
        <Reveal key={chosen} open={totals.needed > 0 && !sentenceNeeded}>
          <div>
            <dt>{t("Still needed")}</dt>
            <dd className="warning-text">{money(totals.needed)}</dd>
          </div>
        </Reveal>
        {s && s.upcoming > 0 && (
          <div>
            <dt>{t("Upcoming this month")}</dt>
            <dd>{money(s.upcoming)}</dd>
          </div>
        )}
      </dl>
      {/* The category's target in one place: whether it's snoozed, what it is and how far along,
          what it still asks for, and what can be done with it. */}
      {one && (
        <section key={`target ${chosen}`} className={`target-card${targeted ? "" : " bare"}`} aria-label={t("Target")}>
          <Reveal open={!!s?.snoozedUntil}>{s?.snoozedUntil && <SnoozeNote row={s} />}</Reveal>
          {targeted && (
            <dl className="detail-list">
              {s?.effectiveTarget ? (
                <LinkedFunding target={s.effectiveTarget} budget={budget} progress={oneState?.progress ?? null} row={s} />
              ) : (
                <div className="target-figures">
                  <dt>
                    {kind}
                    {s && oneState?.progress != null && (
                      <small className="target-progress-label">{progressLabel(one, s, oneState.progress)}</small>
                    )}
                  </dt>
                  <dd>
                    {s?.targetPeriod && oneState?.progress != null && oneState.progress < 100
                      ? progressAmounts(s.targetPeriod)
                      : money(oneInMonth!.target)}
                  </dd>
                </div>
              )}
            </dl>
          )}
          <Reveal open={!!oneTarget} className="target-reveal">
            {oneTarget && (
              // A balance with no date isn't short this month: "more needed eventually" is no warning.
              <p className={`target-status${oneTarget.amount === undefined ? "" : oneState?.status === "underfunded" ? " short" : " later"}`}>
                {oneState?.indicator === "scheduled" || oneState?.indicator === "payment" || oneState?.indicator === "progress"
                  ? <AvailableMark indicator={oneState.indicator} progress={oneState.progress} />
                  : oneTarget.amount === undefined ? <CircleCheck size={14} /> : oneState?.status === "underfunded" ? <TriangleAlert size={14} /> : <Target size={14} />}
                <span>
                  {oneTarget.amount !== undefined
                    ? targetLine(oneTarget, <strong>{money(oneTarget.amount)}</strong>)
                    : targetSentence(oneTarget)}
                </span>
              </p>
            )}
          </Reveal>
          {!targetOpen && editor(one, s)}
          {/* Not for a card's, a linked loan's or a hidden category, as on the calendar (canPlan). */}
          {!targetOpen && onPlan && canPlan(one) && (
            <button className="plan-row" onClick={() => onPlan(one.id)}>
              <CalendarRange size={14} aria-hidden /> <span>{t("Open its plan")}</span> <ChevronRight size={14} aria-hidden />
            </button>
          )}
        </section>
      )}
      {one && targetOpen && editor(one, s)}
      {/* What one category's figures mean, from the engine (guide/explain.rs): overspending from
          cash and on a card say different things, and so does a card's payment category. */}
      {one ? (
        <CategoryExplain explained={explained} />
      ) : (
        <Reveal key={`overspent ${chosen}`} open={totals.available < 0}>
          <p className="notice error">{t("Overspent. Select the Available amount to cover it from another category.")}</p>
        </Reveal>
      )}
      {/* A loan's payment category: the loan it pays, and paying it (LoanHeader.tsx). */}
      {one && !targetOpen && (
        <CategoryLoans
          budget={budget}
          category={one}
          transform={transform}
          onSaved={onSaved}
          month={month}
        />
      )}
      {!targetOpen && (
        <QuickAssign
          budget={budget}
          month={month}
          ids={ids}
          all={false}
          readyToAssign={summary.readyToAssign}
          budgetId={budgetId}
          onApply={(mode, label, change, asOfMonth, underfunded) => onAutoAssign(mode, label, ids, false, change, asOfMonth, underfunded)}
        />
      )}
      <Reveal key={`moves ${chosen}`} open={!!one && oneMoves.length > 0}>
        {one && oneMoves.length > 0 && (
          <section className="recent-moves">
            <h3>{t("Moves this month")}</h3>
            <MoveList
              lines={allCategoryMoves ? oneMoves : oneMoves.slice(-MOVES_SHOWN)}
              label={t("{name} moves this month", { name: one.name })}
            />
            {oneMoves.length > MOVES_SHOWN && (
              <button className="link-button" onClick={() => setAllCategoryMoves(!allCategoryMoves)}>
                {allCategoryMoves ? t("Show fewer") : t("Show all {count}", { count: oneMoves.length })}
              </button>
            )}
          </section>
        )}
      </Reveal>
      {one && (
        <>
          <SubcategoryManager budget={budget} category={one} transform={transform} onSaved={onSaved} />
          <CategoryNotes category={one} transform={transform} />
          <button className="link-button" onClick={() => onEditCategory(one)}>
            <Settings2 size={14} /> {t("Name, group and visibility…")}
          </button>
        </>
      )}
    </>
  );
}

/** What a category's figures mean, in the engine's words, with its action and a lesson. */
function CategoryExplain({ explained: { explanation, waiting } }: { explained: Explained }) {
  const actions = useGuideActions();
  const toast = useToast();
  if (!explanation)
    return waiting ? (
      <div aria-hidden>
        <p className="guide-says"><Bar width="92%" /></p>
        <p className="guide-says"><Bar width="64%" /></p>
      </div>
    ) : null;
  return (
    <ExplainView
      explanation={explanation}
      lines={false}
      act={() => runAction(explanation.action!, explanation, actions, () => {}, (message) => toast({ message, tone: "error" }))}
      learn={() => openLearn(explanation.lesson)}
    />
  );
}

/**
 * A linked loan goal's month in the inspector (funding.rs): what the plan costs, and under it what
 * is paid and what is still open of it, minimums before the voluntary extra; then earlier months'
 * unpaid installments, asked for on top. A later month says what its money holds for earlier
 * months first.
 */
function LinkedFunding({ target: e, budget, progress, row }: { target: EffectiveTarget; budget: Budget; progress: number | null; row: CategorySummary }) {
  const loans = e.loanIds.map((id) => budget.accounts.find((a) => a.id === id)?.name ?? "").filter(Boolean);
  if (e.review === "membership")
    return <p className="notice warning" role="status">{t("The loans funded from this category don't match its target. Open the planner to review them.")}</p>;
  // No member's plan could be read: the engine asks for nothing and says so in the category's
  // explanation below (explain.rs), so no plan of 0.00 here (H-11).
  if (e.review === "unavailable") return null;
  return (
    <>
      <div className="target-figures">
        <dt>
          {tn(loans.length, "Loan plan", "Loan plans")}
          {progress !== null && <small className="target-progress-label">{t("Target {percent}% funded", { percent: progress })}</small>}
        </dt>
        <dd>{row.targetPeriod && progress !== null && progress < 100 ? progressAmounts(row.targetPeriod) : money(e.amount)}</dd>
      </div>
      {/* A6-F74: under the plan, its parts: paid, then what's open of it. They add up to the plan
          (less what an earlier month's transfer holds, said below). */}
      {e.paid > 0 && (
        <div>
          <dt>{t("Paid this month")}</dt>
          <dd>{money(e.paid)}</dd>
        </div>
      )}
      {e.required > 0 && (
        <div>
          <dt>{t("Minimum payment")}</dt>
          <dd>{money(e.required)}</dd>
        </div>
      )}
      {e.scheduledExtra > 0 && (
        <div>
          <dt>{t("Scheduled extra")}</dt>
          <dd>{money(e.scheduledExtra)}</dd>
        </div>
      )}
      {e.unscheduledExtra > 0 && (
        <div>
          <dt>{e.snoozed ? t("Extra payment (snoozed)") : t("Extra payment")}</dt>
          <dd>{money(e.unscheduledExtra)}</dd>
        </div>
      )}
      {/* Earlier months' unpaid installments aren't this month's plan: asked for on top of it. */}
      {e.arrears + e.earlierScheduledExtra > 0 && (
        <div className="target-figures">
          <dt>
            {t("Unpaid from earlier months")}
            <small className="target-progress-label">{t("On top of this month's plan")}</small>
          </dt>
          <dd className="warning-text">{money(e.arrears + e.earlierScheduledExtra)}</dd>
        </div>
      )}
      {e.heldForEarlier > 0 && e.heldUntil && (
        <p className="help">
          {t("{held} held for {date} · {free} free", { held: money(e.heldForEarlier), date: formatDate(e.heldUntil), free: money(Math.max(0, e.free)) })}
        </p>
      )}
      {/* A past-due minimum is said once, by the category's explanation below (guide/explain.rs
          `past_due`), with what to do about it (A6-F38). */}
    </>
  );
}
