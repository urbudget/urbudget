import { ExplainView, runAction, useExplanation } from "./Guide";
import { openExplain, openLearn, useGuideActions } from "./guideState";
import { useEffect, useRef, useState } from "react";
import { CircleCheck, CircleHelp, CreditCard, MessageSquareText, Settings2, Target, TriangleAlert, X } from "lucide-react";
import { CategoryNotes, TargetEditor } from "./TargetEditor";
import { AUTO_ASSIGN, QuickAssign, type UnderfundedChoice } from "./QuickAssign";
import { editableAmount, evaluateAmount, formatDate, money, monthOnly, shiftMonth, tone } from "./format";
import { AvailableMark, categoryState, followAmount, progressAmounts, progressLabel, selectWhileFocused, targetLine, targetSentence, targetText, type CategorySummary } from "./CategoryRow";
import { MoveList, moveDay } from "./MovesPopover";
import { categoryMoves } from "./moves";
import { CategoryLoans } from "./LoanHeader";
import { SubcategoryManager } from "./SubcategoryManager";
import type { Budget, Category, MoneyMove, Summary } from "./types";
import { cardDestination } from "./accounts";
import type { TargetMonthContext } from "./TargetFields";
import { forMonth, hasTarget } from "./effectiveTarget";
import type { EffectiveTarget } from "./types";
import { Reveal, useToast } from "./ui";
import { PrivateAmountInput, useMasked } from "./ui/privacy";
import { t, tn } from "./i18n";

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
/** A sign column for the month's sum, so the amounts line up as one addition. */
const Op = ({ n }: { n: number }) => <span className="op">{n < 0 ? "−" : "+"}</span>;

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
  budget,
  month,
  summaries,
  edit,
}: {
  budget: Budget;
  month: string;
  summaries: Map<string, CategorySummary>;
  edit: (fn: (b: Budget) => void) => void;
}) {
  const targets = budget.categories.reduce((n, c) => n + (c.hidden ? 0 : (summaries.get(c.id)?.monthTarget ?? 0)), 0);
  const income = budget.expectedIncome;
  const gap = income === undefined ? 0 : targets - income;
  return (
    <section className="month-cost">
      <h3>{t("Targets and income")}</h3>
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
                })
              }
            />
          </dd>
        </div>
      </dl>
      {income === undefined ? (
        <p className="help">{t("The income you expect each month, to compare with what your targets ask for.")}</p>
      ) : (
        <p className={`target-status${gap > 0 ? " short" : ""}`}>
          {gap > 0 ? <TriangleAlert size={14} /> : <CircleCheck size={14} />}
          <span>
            {gap > 0
              ? t("Targets are {amount} more than expected income", { amount: <strong>{money(gap)}</strong> })
              : t("{amount} left after targets", { amount: <strong>{money(-gap)}</strong> })}
          </span>
        </p>
      )}
    </section>
  );
}

export function BudgetInspector({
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
  onSaved,
  onAsk,
  onPayCard,
}: {
  /** Where a selection's remembered Quick assign limit is kept. */
  budgetId?: string;
  /** An engine change saved as one step: a target with its Forecast treatment. */
  transform?: (fn: (b: Budget) => Promise<Budget>) => Promise<void>;
  /** Opens the assistant about the selected categories (by name). */
  onAsk?: (names: string[]) => void;
  /** Pays the credit card a payment category belongs to (by account id). */
  onPayCard?: (accountId: string) => void;
  edit: (fn: (b: Budget) => void) => void;
  /** Whether the single selected category's target editor is open. */
  targetOpen: boolean;
  onTargetOpen: (open: boolean) => void;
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
  const blank = (c: Category): CategorySummary => ({ id: c.id, assigned: 0, activity: 0, available: 0, carried: 0, needed: c.target });
  const of = (c: Category) => summaries.get(c.id) ?? blank(c);
  if (!selected.length) {
    const visible = budget.categories.filter((c) => !c.hidden);
    const carried = summary.categories.reduce((n, c) => n + c.carried, 0);
    // Uncategorized has no carryover or assignment; its current spending belongs in both
    // displayed totals. Keep category details and funding calculations on their own balances.
    const activity = summary.activity + (summary.uncategorized ?? 0);
    const available = summary.available + (summary.uncategorized ?? 0);
    const underfunded = visible.reduce((n, c) => {
      const st = categoryState(c, of(c), month);
      return n + st.needed;
    }, 0);
    const hasTargets = visible.some((c) => hasTarget(c, summaries.get(c.id)));
    const moves = [...(budget.moneyMoves ?? [])].filter((m) => m.month === month).reverse();
    return (
      <>
        <div className="inspector-head">
          <div>
            <h2>{t("This month")}</h2>
            <p>{t("Select categories to see their details.")}</p>
          </div>
        </div>
        <dl className="month-flow" aria-label={t("How Available adds up")}>
          <div>
            <dt title={t("From {month}", { month: monthOnly(shiftMonth(month, -1)) })}>{t("Carried over")}</dt>
            <dd>{money(carried)}</dd>
          </div>
          <div>
            <dt>{t("Assigned")}</dt>
            <dd>
              <Op n={summary.assigned} />
              {money(Math.abs(summary.assigned))}
            </dd>
          </div>
          <div>
            <dt title={t("Includes uncategorized spending and movements into and out of credit-card payment reserves.")}>{t("Activity")}</dt>
            <dd>
              <Op n={activity} />
              {money(Math.abs(activity))}
            </dd>
          </div>
          <div className="total">
            <dt>{t("Available")}</dt>
            <dd className={available < 0 ? "negative" : ""}>{money(available)}</dd>
          </div>
        </dl>
        {budget.categories.some((c) => c.paymentAccountId) && (
          <p className="help">{t("Activity includes credit-card payment reserves. See Reports for purchases and refunds.")}</p>
        )}
        <button className="link-button inspector-explain" onClick={() => openExplain({ kind: "unassigned" })}>
          <CircleHelp size={14} aria-hidden /> {t("How Unassigned adds up")}
        </button>
        {(hasTargets || underfunded > 0) && (
          <p className={`target-status${underfunded ? " short" : ""}`}>
            {underfunded ? <TriangleAlert size={14} /> : <CircleCheck size={14} />}
            <span>
              {underfunded
                ? t("{amount} still needed this month", { amount: <strong>{money(underfunded)}</strong> })
                : t("This month's funding is complete")}
            </span>
          </p>
        )}
        <QuickAssign
          budget={budget}
          month={month}
          ids={visibleIds}
          all
          summaries={summaries}
          readyToAssign={summary.readyToAssign}
          onApply={(mode, label, change, asOfMonth, underfunded) => onAutoAssign(mode, label, visibleIds, true, change, asOfMonth, underfunded)}
        />
        <TargetsAndIncome budget={budget} month={month} summaries={summaries} edit={edit} />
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
      </>
    );
  }
  const ids = selected.map((c) => c.id);
  const totals = selected.reduce(
    (t, c) => {
      const s = of(c);
      return { assigned: t.assigned + s.assigned, activity: t.activity + s.activity, available: t.available + s.available, needed: t.needed + categoryState(c, s, month).needed };
    },
    { assigned: 0, activity: 0, available: 0, needed: 0 },
  );
  const one = selected.length === 1 ? selected[0] : null;
  const s = one ? of(one) : null;
  // Its target in this month: a change from an earlier month when one applies (Request 59).
  const oneInMonth = one ? forMonth(one, s) : null;
  const oneState = one && s ? categoryState(one, s, month) : null;
  // A single category's target as a sentence, with its deadline; it says what Still needed would.
  const oneTarget = one && s && oneState ? targetText(one, s, oneState) : null;
  const sentenceNeeded = oneTarget?.amount != null && oneTarget.amount === totals.needed;
  const oneMoves = one && s ? categoryMoves(budget, one.id, month, s.assigned) : [];
  const MOVES_SHOWN = 5;
  // What an assignment brings or takes away opens and folds; another selection simply shows its own.
  const chosen = ids.join(",");
  return (
    <>
      <div className="inspector-head">
        <div>
          <h2>{one ? one.name : tn(selected.length, "{count} categories", "{count} categories")}</h2>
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
      {one?.paymentAccountId && onPayCard && budget.accounts.some((a) => a.id === one.paymentAccountId && cardDestination(budget, a)) && (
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
        {one && s?.effectiveTarget && <LinkedFunding target={s.effectiveTarget} budget={budget} progress={oneState?.progress ?? null} row={s} />}
        {one && oneInMonth && oneInMonth.target > 0 && !s?.effectiveTarget && (
          <div className="target-figures">
            <dt>
              {oneInMonth.goal?.goal_type === "DEBT"
                ? t("Loan payment target")
                : oneInMonth.goal?.goal_type === "TB" || oneInMonth.goal?.goal_type === "TBD"
                  ? t("Balance target")
                  : oneInMonth.goal?.goal_needs_whole_amount === false
                    ? t("Refill up to")
                    : t("Set aside")}
              {s && oneState?.progress != null && (
                <small className="target-progress-label">{progressLabel(one, s, oneState.progress)}</small>
              )}
            </dt>
            <dd>
              {s?.targetPeriod && oneState?.progress != null && oneState.progress < 100
                ? progressAmounts(s.targetPeriod)
                : money(oneInMonth.target)}
            </dd>
          </div>
        )}
        <Reveal key={chosen} open={totals.needed > 0 && !sentenceNeeded}>
          <div>
            <dt>{t("Still needed")}</dt>
            <dd className="warning-text">{money(totals.needed)}</dd>
          </div>
        </Reveal>
        {s && (s.upcoming ?? 0) > 0 && (
          <div>
            <dt>{t("Upcoming this month")}</dt>
            <dd>{money(s.upcoming ?? 0)}</dd>
          </div>
        )}
      </dl>
      <Reveal key={`target ${chosen}`} open={!!oneTarget} className="target-reveal">
        {oneTarget && (
          // A balance with no date isn't short this month: "more needed eventually" is no warning.
          <p className={`target-status${oneTarget.amount === null ? "" : oneState?.status === "underfunded" ? " short" : " later"}`}>
            {oneState?.indicator === "scheduled" || oneState?.indicator === "payment" || oneState?.indicator === "progress"
              ? <AvailableMark indicator={oneState.indicator} progress={oneState.progress} />
              : oneTarget.amount === null ? <CircleCheck size={14} /> : oneState?.status === "underfunded" ? <TriangleAlert size={14} /> : <Target size={14} />}
            <span>
              {oneTarget.amount !== null
                ? targetLine(oneTarget, <strong>{money(oneTarget.amount)}</strong>)
                : targetSentence(oneTarget)}
            </span>
          </p>
        )}
      </Reveal>
      {/* What one category's figures mean, from the engine (guide/explain.rs): overspending from
          cash and on a card say different things, and so does a card's payment category. */}
      {one ? (
        <CategoryExplain budget={budget} month={month} id={one.id} />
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
          balances={new Map(summary.accounts.map((a) => [a.id, a.balance]))}
          edit={edit}
          onSaved={onSaved}
        />
      )}
      {one && (
        <TargetEditor
          category={one}
          budget={budget}
          month={month}
          currentMonth={currentMonth}
          edit={edit}
          transform={transform}
          open={targetOpen}
          onOpenChange={onTargetOpen}
          onSaved={onSaved}
        />
      )}
      {!targetOpen && (
        <QuickAssign
          budget={budget}
          month={month}
          ids={ids}
          all={false}
          summaries={summaries}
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
          {transform && <SubcategoryManager budget={budget} category={one} transform={transform} onSaved={onSaved} />}
          <CategoryNotes category={one} edit={edit} />
          <button className="link-button" onClick={() => onEditCategory(one)}>
            <Settings2 size={14} /> {t("Name, group and visibility…")}
          </button>
        </>
      )}
    </>
  );
}

/** What a category's figures mean, in the engine's words, with its action and a lesson. */
function CategoryExplain({ budget, month, id }: { budget: Budget; month: string; id: string }) {
  const explanation = useExplanation(budget, month, { kind: "category", id });
  const actions = useGuideActions();
  const toast = useToast();
  if (!explanation) return null;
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
