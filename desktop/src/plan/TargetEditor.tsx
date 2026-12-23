// A month's (or a span of months') target, changed in place on the Budget calendar and a category's
// Plan page. What's typed is tried at once: the page behind shows the plan with it as it's typed
// (Planner's trial), and the editor says what it does to the category's Available. Enter or a click
// elsewhere keeps it among the changes not applied yet; Escape takes it back. Snooze, for the month
// or months open, is kept among them at once.
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { editableAmount, evaluateAmount, monthName, monthOnly, shiftMonth } from "../format";
import { t, tn } from "../i18n";
import { ordinaryTarget, versionIn } from "../targetChanges";
import type { Category } from "../types";
import { Popover } from "../ui";
import { SnoozeButton, SnoozeNote } from "../Snooze";
import { useMoney } from "../ui/privacy";
import { Tick } from "./Tick";
import { AmountStepper, Outcome, QuickAmounts, tenPercent } from "./EditorParts";
import { cellState, cellWords, monthly, monthsBetween, notPlanned, rowOf, setTarget, type Draft, type Plan, type Span } from "./model";

/** Whether a category's target can be changed in a span of months: later ones, and a span only for a
 * target that asks for an amount each month (`plan`'s word for it). */
export function editable(category: Category, span: Span, current: string, plan: Plan) {
  if (!ordinaryTarget(category) || span.from <= current) return false;
  return span.from === span.through || monthly(plan, category.id, span.from);
}

export function TargetEditor({
  category,
  span,
  anchor,
  current,
  before,
  plan,
  working,
  onTrial,
  onKeep,
  onCancel,
  onRemove,
  onOpenPlan,
  onEditTarget,
  onSnooze,
}: {
  /** Snoozes the months open, or ends their snooze, keeping what's typed. */
  onSnooze?: (on: boolean) => void;
  /** The category as the changes already made leave it: what's typed changes it from there. */
  category: Category;
  span: Span;
  anchor: HTMLElement;
  current: string;
  /** The plan when the editor opened, and the plan shown now: with what's typed in it once it's worked out. */
  before: Plan;
  plan: Plan;
  /** What's typed is being worked out. */
  working: boolean;
  onTrial: (drafts: Draft[] | null) => void;
  onKeep: () => void;
  onCancel: () => void;
  /** Takes away the change that starts in this month. */
  onRemove?: (from: string) => void;
  /** Opens the category's Plan page at this month (from the calendar): not for a category with none (canPlan). */
  onOpenPlan?: () => void;
  /**
   * Leaves for the Budget page's target editor: this month's target, which the plan doesn't change
   * (its changes start next month), or a target for a category with none.
   */
  onEditTarget?: () => void;
}) {
  const money = useMoney();
  const single = span.from === span.through;
  // Whether the target then adds up month to month, as the plan was when the editor opened.
  const addsUp = monthly(before, category.id, span.from);
  const count = monthsBetween(span.from, span.through) + 1;
  const months = Array.from({ length: count }, (_, i) => shiftMonth(span.from, i));
  // Snooze while any month open still asks; once none does, that they're snoozed and the way out of
  // it, in the amount's place: there's nothing to change in a month that asks for nothing.
  const snoozes = months.map((m) => rowOf(before.months.find((x) => x.month === m), category.id));
  const snoozable = snoozes.some((r) => r?.snooze === "can");
  const asleep = !snoozable && snoozes.some((r) => r?.snooze === "on");
  const last = snoozes[snoozes.length - 1];
  const can = editable(category, span, current, before) && !(asleep && !last?.effectiveTarget);
  const version = versionIn(category, span.from);
  const base = version.target;
  const targets = months.map((m) => versionIn(category, m).target);
  const [text, setText] = useState(editableAmount(base));
  const starts = single && (category.targetChanges ?? []).some((x) => x.from === span.from);
  // A month where a change starts opens on that change (from it on); any other, on itself alone.
  const [mode, setMode] = useState<"only" | "on">(single && addsUp && !starts ? "only" : "on");
  const [problem, setProblem] = useState<string | null>(null);
  const value = useMemo(() => {
    try {
      return text.trim() ? Math.round(Math.abs(evaluateAmount(text))) : null;
    } catch {
      return null;
    }
  }, [text]);
  // What's typed, as drafts: nothing while it's the target already (or not an amount).
  const drafts = useMemo(() => {
    if (!can || value === null) return null;
    if (single && mode === "on") return value === base ? null : setTarget(category, span.from, null, value);
    if (targets.every((x) => x === value)) return null;
    return setTarget(category, span.from, span.through, value);
  }, [can, value, single, mode, base, category, span.from, span.through, targets.join()]);
  const trial = useRef(onTrial);
  trial.current = onTrial;
  const key = drafts ? JSON.stringify(drafts) : "";
  useEffect(() => trial.current(drafts), [key]);
  // Kept or taken back from the editor itself, focus goes back to the square it was opened from,
  // for the arrows to go on from there; a click elsewhere leaves it where that click puts it.
  const back = () => anchor.isConnected && anchor.focus({ preventScroll: true });
  const keep = (e?: FormEvent, outside = false) => {
    e?.preventDefault();
    if (can && text.trim() && value === null) return setProblem(t("Enter an amount."));
    if (!outside) back();
    onKeep();
  };
  const cancel = () => {
    back();
    onCancel();
  };
  const previous = versionIn(category, shiftMonth(span.from, -1)).target;
  const choices: { label: string; value: number }[] = can
    ? [
        ...(previous !== base ? [{ label: t("Same as {month}", { month: monthName(shiftMonth(span.from, -1), "short") }), value: previous }] : []),
        ...tenPercent(base),
      ]
    : [];

  // The category's figures in the month (one month), live; and what the change does to its Available.
  const row = rowOf(plan.months.find((m) => m.month === span.from), category.id);
  // This month's Available at its end, once the rest of what's expected is spent (plan.rs `ending`):
  // what the next month carries over.
  const ending = span.from === current ? plan.months.find((m) => m.month === current)?.ending?.[category.id] : undefined;
  const state = row ? cellState(category, row) : "empty";
  const planned = span.from > current;
  const trying = !!drafts;
  // This month's target, or a first one, is the Budget page's to change: a card's and a linked
  // loan's come from the card and the loan.
  const ownTarget = typeof category.paymentAccountId !== "string" && category.goal?.goal_type !== "LOAN";
  const editHere = !!onEditTarget && single && ownTarget && (span.from === current || !ordinaryTarget(category));
  const title = single ? monthName(span.from) : t("{from} to {through}", { from: monthName(span.from, "short"), through: monthName(span.through, "short") });
  // The same anchor from one keystroke to the next: a new one would have the popover take focus
  // back to the square and give it to the field again, selecting what's typed.
  const at = useMemo(() => ({ current: anchor }), [anchor]);

  return (
    <Popover
      open
      anchor={at}
      onClose={(reason) => (reason === "escape" ? cancel() : keep(undefined, true))}
      label={t("{name}, {months}", { name: category.name, months: title })}
      className="plan-popover month-editor"
    >
      <form onSubmit={keep}>
        <header className="editor-head">
          <div>
            <strong>{category.name}</strong>
            <span>
              {title}
              {!single && ` · ${tn(count, "{count} month", "{count} months")}`}
            </span>
          </div>
          {single && row && <span className={`state-pill ${state}`}>{cellWords(state, planned)}</span>}
        </header>
        {asleep && last && (
          <SnoozeNote row={last}>{onSnooze && <SnoozeButton on onClick={() => onSnooze(false)} className="secondary small" />}</SnoozeNote>
        )}
        {/* The month's target, then how its Available adds up, as the Budget page's month says it:
            what the month before left, what's assigned, less what's spent. */}
        {single && row && (
          <dl className="editor-figures">
            {/* The target once: here, or in its field below when it can be changed. */}
            {!can && (
              <div className="target">
                <dt>{t("Target")}</dt>
                <dd>
                  <Tick text={money(row.monthTarget)} />
                </dd>
              </div>
            )}
            <div>
              <dt title={t("From {month}", { month: monthOnly(shiftMonth(span.from, -1)) })}>{t("Carried over")}</dt>
              <dd>
                <Tick text={money(row.carried)} />
              </dd>
            </div>
            <div>
              <dt>{t("Assigned")}</dt>
              <dd>
                <Tick text={money(row.assigned)} />
              </dd>
            </div>
            {/* A card's payment category takes money in as the card is spent on: its Activity, as the Budget page has it. */}
            <div>
              <dt>{category.paymentAccountId ? t("Activity") : t("Spending")}</dt>
              <dd>
                <Tick text={money(category.paymentAccountId ? row.activity : -row.activity)} />
              </dd>
            </div>
            <div className={`total${row.available < 0 ? " negative" : ""}`}>
              <dt>{t("Available")}</dt>
              <dd>
                <Tick text={money(row.available)} />
              </dd>
            </div>
            {ending !== undefined && ending !== row.available && (
              <div className={`ending${ending < 0 ? " negative" : ""}`}>
                <dt>{t("Available at the end of {month}", { month: monthName(current, "short") })}</dt>
                <dd>
                  <Tick text={money(ending)} />
                </dd>
              </div>
            )}
          </dl>
        )}
        {can ? (
          <>
            <div className="editor-amount">
              <span>{single ? t("Target") : t("Target each month")}</span>
              <AmountStepper
                label={single ? t("Target") : t("Target each month")}
                text={text}
                value={value}
                from={base}
                autoFocus="popover"
                onText={(next) => {
                  setText(next);
                  setProblem(null);
                }}
              />
              {!single && new Set(targets).size > 1 && <small>{t("Now from {low} to {high}", { low: money(Math.min(...targets)), high: money(Math.max(...targets)) })}</small>}
            </div>
            <QuickAmounts
              choices={choices}
              value={value}
              onPick={(next) => {
                setText(editableAmount(next));
                setProblem(null);
              }}
            />
            {single && addsUp && (
              <div className="segmented" role="radiogroup" aria-label={t("Which months")}>
                <button type="button" role="radio" aria-checked={mode === "only"} className={mode === "only" ? "selected" : undefined} onClick={() => setMode("only")}>
                  {t("Only {month}", { month: monthName(span.from, "short") })}
                </button>
                <button type="button" role="radio" aria-checked={mode === "on"} className={mode === "on" ? "selected" : undefined} onClick={() => setMode("on")}>
                  {t("From {month} on", { month: monthName(span.from, "short") })}
                </button>
              </div>
            )}
            {problem && (
              <p className="planner-error" role="alert">
                {problem}
              </p>
            )}
            <Outcome category={category} current={current} before={before} plan={plan} trying={trying} working={working} idle={t("Type a target: the plan behind shows it as you type.")} />
          </>
        ) : asleep ? null : (
          <p className="plan-hint">
            {!ordinaryTarget(category)
              ? notPlanned(category)
              : span.from <= current
                ? t("What happened, or is happening now. Targets can change from {month}.", { month: monthName(shiftMonth(current, 1)) })
                : t("Its target saves up by a date, so it changes from a month on: open one month.")}
          </p>
        )}
        {snoozable && onSnooze && (
          <div className="editor-snooze">
            <SnoozeButton on={false} label={last?.effectiveTarget ? t("Snooze extra payment") : single ? t("Snooze this month") : t("Snooze these months")} onClick={() => onSnooze(true)} />
          </div>
        )}
        <div className="plan-popover-actions">
          {((starts && onRemove) || onOpenPlan || editHere) && (
            <span className="editor-links">
              {editHere && (
                <button type="button" className="link-button" onClick={onEditTarget}>
                  {ordinaryTarget(category) ? t("Edit target") : t("Create target")}
                </button>
              )}
              {starts && onRemove && (
                <button type="button" className="link-button" onClick={() => onRemove(span.from)}>
                  {t("Remove this month's change")}
                </button>
              )}
              {onOpenPlan && (
                <button type="button" className="link-button" onClick={onOpenPlan}>
                  {t("Open its plan")}
                </button>
              )}
            </span>
          )}
          {can ? (
            <>
              <button type="button" className="secondary" onClick={cancel}>
                {t("Cancel")}
              </button>
              <button type="submit" className="primary">
                {drafts ? t("Keep this change") : t("Done")}
              </button>
            </>
          ) : (
            <button type="button" className="secondary" onClick={cancel}>
              {t("Close")}
            </button>
          )}
        </div>
      </form>
    </Popover>
  );
}
