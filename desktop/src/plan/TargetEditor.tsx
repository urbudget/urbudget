// A month's (or a span of months') target, changed in place on the Budget calendar and a category's
// Plan page: a later month's, this month's, or a category's first. What's typed is tried at once:
// the page behind shows the plan with it as it's typed (Planner's trial), and the editor says what
// it does to the category's Available. Its kind and dates open under the amount, the Budget page's
// own fields. Enter or a click elsewhere keeps it among the changes not applied yet; Escape takes
// it back. Snooze, for the month or months open, is kept among them at once.
//
// It holds still while an amount is typed: everything that answers it has its place from the start,
// and the panel keeps where it opened (Popover's `hold`).
import { ChartNoAxesColumn, ChevronDown, Repeat, Trash2, Undo2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { editableAmount, errorText, evaluateAmount, monthName, monthOnly, shiftMonth } from "../format";
import { t, tn } from "../i18n";
import { PhraseText } from "../Guide";
import { SnoozeButton, SnoozeNote } from "../Snooze";
import { sameFields } from "../TargetEditor";
import { TargetFields, paramsOf, targetGoal, targetOpening, type OpeningRequest, type TargetFieldValues, type TargetForm } from "../TargetFields";
import { ordinaryTarget, versionIn } from "../targetChanges";
import type { Budget, Category } from "../types";
import { Popover, usePageData } from "../ui";
import { useMoney } from "../ui/privacy";
import { AmountStepper, Line, QuickAmounts, ShortNote, coverWords, outcome, tenPercent } from "./EditorParts";
import { cellState, cellWords, draftSteps, monthly, monthsBetween, notPlanned, ownsTarget, raise, rowOf, setTarget, targetStart, type Draft, type Plan, type Span } from "./model";
import { usualTarget } from "./Recent";

/**
 * Whether a category's target can be set in a span of months: from this one on, once it has
 * started, and several at once only where it asks for an amount each month (`plan`'s word for it).
 * One with no target gets its first, whichever months are open.
 */
export function editable(category: Category, span: Span, current: string, plan: Plan) {
  if (!ownsTarget(category) || span.from < current) return false;
  if (!ordinaryTarget(category)) return true;
  if ((targetStart(category) ?? "") > span.from) return false;
  return span.from === span.through || monthly(plan, category.id, span.from);
}

/** What a shortfall's note takes, two lines of it: it can show as an amount is typed. */
const NOTE_ROOM = 68;

export function TargetEditor({
  budget,
  category,
  drafts: earlier,
  span,
  anchor,
  typed,
  current,
  before,
  plan,
  onTrial,
  onKeep,
  onCancel,
  onRemove,
  onOpenPlan,
  onSnooze,
}: {
  budget: Budget;
  /** The category as the changes already made (`drafts`) leave it: what's typed changes it from there. */
  category: Category;
  drafts: Draft[];
  span: Span;
  anchor: HTMLElement;
  /** What was typed on the square to open it: the amount starts with it. */
  typed?: string;
  current: string;
  /** The plan when the editor opened, and the plan shown now: with what's typed in it once it's worked out, the last one until then. */
  before: Plan;
  plan: Plan;
  onTrial: (drafts: Draft[] | null) => void;
  /** Keeps `drafts` among the changes not applied yet: none, and nothing is. */
  onKeep: (drafts: Draft[]) => void;
  onCancel: () => void;
  /** Takes away the change that starts in this month. */
  onRemove?: (from: string) => void;
  /** Opens the category's Plan page at this month (from the calendar): not for a category with none (canPlan). */
  onOpenPlan?: () => void;
  /** Snoozes the months open, or ends their snooze, keeping what's typed. */
  onSnooze?: (on: boolean) => void;
}) {
  const money = useMoney();
  const single = span.from === span.through;
  // A category with no target yet: what's typed is its first, from the month open.
  const first = !ordinaryTarget(category);
  // Whether the target then adds up month to month, as the plan was when the editor opened.
  const addsUp = first || monthly(before, category.id, span.from);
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
  const [text, setText] = useState(can && typed ? typed : base ? editableAmount(base) : "");
  const starts = single && span.from > current && (category.targetChanges ?? []).some((x) => x.from === span.from);
  // The change this month is on: the one that starts in it, or this month the one in force.
  const removes = onRemove && single ? (starts ? span.from : span.from === current ? version.change?.from : undefined) : undefined;
  // The category's own target rather than a change of it: a first one, this month's, or the month it starts.
  const own = first || (!version.change && (span.from === current || targetStart(category) === span.from));
  // A month where a change starts opens on that change (from it on), and this month on the target
  // itself; any other, on itself alone.
  const [mode, setMode] = useState<"only" | "on">(single && addsUp && !starts && !own && span.from > current ? "only" : "on");
  const [problem, setProblem] = useState<string | null>(null);
  const value = useMemo(() => {
    try {
      return text.trim() ? Math.round(Math.abs(evaluateAmount(text))) : null;
    } catch {
      return null;
    }
  }, [text]);

  // Its kind and dates, as the engine reads the version that's edited, with the changes made so far.
  const request: OpeningRequest = own
    ? { categoryId: category.id, month: span.from }
    : version.change && (starts || span.from === current)
      ? { categoryId: category.id, month: version.change.from, from: version.change.from }
      : { categoryId: category.id, month: span.from, from: span.from, newChange: true };
  const asked = can && single;
  const opening = usePageData(
    "planTargetFields",
    asked ? [paramsOf(request), earlier] : null,
    asked ? async (signal) => targetOpening(budget, request, signal, await draftSteps(budget, earlier)) : null,
    [budget],
  ).data;
  const [details, setDetails] = useState(false);
  const [fields, setFields] = useState<TargetFieldValues | null>(null);
  const opened = opening?.fields;
  // Changed, they go with the amount as the target editor's form, from this month on.
  const touched = !!fields && !!opened && !sameFields(fields, opened);
  const form = useMemo(
    (): TargetForm | null => (touched && value ? { fields: fields!, opened: opened!, amount: value, month: request.month, from: request.from ?? null, newChange: !!request.newChange } : null),
    [touched, value, fields, opened, request.month, request.from, request.newChange],
  );
  const goalOf = async (form: TargetForm, signal?: AbortSignal) => targetGoal(budget, category.id, form, signal, await draftSteps(budget, earlier));
  const read = usePageData("planTargetGoal", form && [category.id, form, earlier], form ? (signal) => goalOf(form, signal) : null, [budget], { typed: form ? JSON.stringify(form) : undefined });
  const formed = (form: TargetForm, goal: Record<string, unknown> | null): Draft[] =>
    own
      ? [{ categoryId: category.id, own: { target: form.amount, goal, form } }]
      : [{ categoryId: category.id, set: { from: form.from!, target: form.amount, goal: goal ?? undefined }, form }];
  const pending = !!form && !read.current && !read.error;

  // What's typed, as drafts: nothing while it's the target already (or not an amount).
  const drafts = useMemo(() => {
    if (!can || value === null || (own && !value)) return null;
    if (form) return read.current && read.data ? formed(form, read.data.goal) : null;
    if (single && mode === "on") return value === base ? null : setTarget(category, span.from, null, value, current);
    if (targets.every((x) => x === value)) return null;
    return setTarget(category, span.from, span.through, value, current);
  }, [can, value, own, form, read.current, read.data, single, mode, base, category, span.from, span.through, current, targets.join()]);
  const trial = useRef(onTrial);
  trial.current = onTrial;
  const key = drafts ? JSON.stringify(drafts) : "";
  // While the engine builds the goal, what was tried last stays.
  useEffect(() => {
    if (!pending) trial.current(drafts);
  }, [key, pending]);
  // Kept or taken back from the editor itself, focus goes back to the square it was opened from,
  // for the arrows to go on from there; a click elsewhere leaves it where that click puts it.
  const back = () => anchor.isConnected && anchor.focus({ preventScroll: true });
  const keep = async (e?: FormEvent, outside = false) => {
    e?.preventDefault();
    if (can && text.trim() && value === null) return setProblem(t("Enter an amount."));
    // The category's own target is never nothing: it's removed (its kind and dates), or snoozed.
    if (can && !value && ((own && !first && text.trim()) || touched)) return setProblem(t("Enter an amount above zero."));
    // What the editor has now, whether or not the plan behind has caught up with it.
    let made = drafts ?? [];
    if (form) {
      if (read.error) return setProblem(read.error);
      if (pending)
        try {
          made = formed(form, (await goalOf(form)).goal);
        } catch (err) {
          return setProblem(errorText(err));
        }
    }
    if (!outside) back();
    onKeep(made);
  };
  const take = (drafts: Draft[]) => {
    back();
    onKeep(drafts);
  };
  const cancel = () => {
    back();
    onCancel();
  };
  const previous = versionIn(category, shiftMonth(span.from, -1)).target;
  const usual = before.usual?.find((u) => u.categoryId === category.id);
  const usually = usual ? usualTarget(usual.amount) : 0;
  const choices: { label: string; value: number }[] = can
    ? [
        ...(!first && span.from > current && previous !== base ? [{ label: t("Same as {month}", { month: monthName(shiftMonth(span.from, -1), "short") }), value: previous }] : []),
        ...(usually > 0 && usually !== base ? [{ label: t("As usually spent: {amount}", { amount: money(usually) }), value: usually }] : []),
        ...tenPercent(base),
      ]
    : [];
  // Where its Available ends up in the plan, and a later month it would end short with the raise that
  // covers it: offered until something's typed.
  const was = outcome(before, category, current);
  const now = outcome(plan, category, current);
  const cover = !first && was.short && was.short.perMonth > 0 ? was.short : undefined;

  // The category's figures in the month (one month), live; and what the change does to its Available.
  const row = rowOf(plan.months.find((m) => m.month === span.from), category.id);
  // Nothing to add up for a first target in a month the category has never been used in: the plan
  // behind says it all.
  const opens = snoozes[0];
  const bare = first && can && !opens?.carried && !opens?.assigned && !opens?.activity;
  const figures = single && !!row && !bare;
  const end = can && !bare && now.end?.month !== span.from ? now.end : undefined;
  // This month's Available at its end, once the rest of what's expected is spent (plan.rs `ending`):
  // what the next month carries over.
  const ending = span.from === current ? plan.months.find((m) => m.month === current)?.ending?.[category.id] : undefined;
  const state = row ? cellState(category, row) : "empty";
  const planned = span.from > current;
  const start = targetStart(category);
  const title = single ? monthName(span.from) : t("{from} to {through}", { from: monthName(span.from, "short"), through: monthName(span.through, "short") });
  // The same anchor from one keystroke to the next: a new one would have the popover take focus
  // back to the square and give it to the field again, selecting what's typed.
  const at = useMemo(() => ({ current: anchor }), [anchor]);
  const amountLabel = single && !first ? t("Target") : t("Target each month");
  // Its kind in words: with its fields changed, the last read until the next one's in.
  const reads = useRef(opening?.words);
  if (form && read.data?.words) reads.current = read.data.words;
  const words = (touched && reads.current) || opening?.words;

  return (
    <Popover
      open
      anchor={at}
      onClose={(reason) => (reason === "escape" ? cancel() : void keep(undefined, true))}
      label={t("{name}, {months}", { name: category.name, months: title })}
      className="plan-popover month-editor"
      focusNow={!!typed}
      hold={NOTE_ROOM}
    >
      <form onSubmit={(e) => void keep(e)}>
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
            what the month before left, what's assigned, less what's spent; then where the plan ends. */}
        {(figures || end) && (
          <dl className="editor-figures">
            {figures && (
              <>
                {/* The target once: here, or in its field below when it can be changed. */}
                {!can && (
                  <Line label={t("Target")} className="target">
                    {money(row.monthTarget)}
                  </Line>
                )}
                <Line label={t("Carried over")} title={t("From {month}", { month: monthOnly(shiftMonth(span.from, -1)) })}>
                  {money(row.carried)}
                </Line>
                <Line label={t("Assigned")}>{money(row.assigned)}</Line>
                {/* A card's payment category takes money in as the card is spent on: its Activity, as the Budget page has it. */}
                <Line label={category.paymentAccountId ? t("Activity") : t("Spending")}>{money(category.paymentAccountId ? row.activity : -row.activity)}</Line>
                <Line label={t("Available")} className={`total${row.available < 0 ? " negative" : ""}`}>
                  {money(row.available)}
                </Line>
                {ending !== undefined && (can || ending !== row.available) && (
                  <Line label={t("Available at the end of {month}", { month: monthName(current, "short") })} className={`ending${ending < 0 ? " negative" : ""}`}>
                    {money(ending)}
                  </Line>
                )}
              </>
            )}
            {end && (
              <Line label={t("Available at the end of {month}", { month: monthName(end.month, "short") })} className={`ending${end.available < 0 ? " negative" : ""}`} live>
                {money(end.available)}
              </Line>
            )}
          </dl>
        )}
        {can ? (
          <>
            <div className="editor-amount">
              <span>{amountLabel}</span>
              <AmountStepper
                label={amountLabel}
                text={text}
                value={value}
                from={base}
                autoFocus="popover"
                typed={!!typed}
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
            {/* Another kind of target is that kind from its month on, never for one month alone. */}
            {single && addsUp && (
              <div className="segmented" role="radiogroup" aria-label={t("Which months")}>
                {(["only", "on"] as const).map((m) => {
                  const chosen = (touched ? "on" : mode) === m;
                  return (
                    <button key={m} type="button" role="radio" aria-checked={chosen} disabled={touched && !chosen} className={chosen ? "selected" : undefined} onClick={() => setMode(m)}>
                      {m === "only" ? t("Only {month}", { month: monthName(span.from, "short") }) : t("From {month} on", { month: monthName(span.from, "short") })}
                    </button>
                  );
                })}
              </div>
            )}
            {single && (
              <div className={`editor-kind${details ? " open" : ""}`}>
                <button type="button" className="editor-kind-toggle" title={t("Target behavior")} aria-expanded={details} disabled={!opened} onClick={() => setDetails(!details)}>
                  <Repeat size={15} aria-hidden />
                  <span>{words && <PhraseText phrase={words} />}</span>
                  <ChevronDown size={15} aria-hidden className="editor-kind-chevron" />
                </button>
                {details && opened && (
                  <div className="editor-fields">
                    <TargetFields
                      fields={fields ?? opened}
                      opened={opened}
                      startMonth={own}
                      onChange={(next) => {
                        setFields(next);
                        setProblem(null);
                      }}
                    />
                    {own && !first && (
                      <button type="button" className="link-button danger" onClick={() => take([{ categoryId: category.id, own: null }])}>
                        <Trash2 size={14} aria-hidden /> {t("Remove target")}
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}
            {(problem || (form?.fields.due && read.error)) && (
              <p className="planner-error" role="alert">
                {problem || read.error}
              </p>
            )}
          </>
        ) : asleep ? null : (
          <p className="plan-hint">
            {!ownsTarget(category)
              ? notPlanned(category)
              : span.from < current
                ? t("This month is over. Its target can change from {month}.", { month: monthName(current) })
                : start && start > span.from
                  ? t("Its target starts in {month}.", { month: monthName(start) })
                  : t("Its target saves up by a date, so it changes from a month on: open one month.")}
          </p>
        )}
        {/* What else there is to do with the month: each a button of its own, apart from its target. */}
        {((snoozable && onSnooze) || onOpenPlan || removes) && (
          <div className="editor-tools">
            {snoozable && onSnooze && (
              <SnoozeButton
                on={false}
                className="secondary small"
                label={last?.effectiveTarget ? t("Snooze extra payment") : single ? t("Snooze this month") : t("Snooze these months")}
                onClick={() => onSnooze(true)}
              />
            )}
            {onOpenPlan && (
              <button type="button" className="secondary small" onClick={onOpenPlan}>
                <ChartNoAxesColumn size={14} aria-hidden /> {t("Open its plan")}
              </button>
            )}
            {removes && (
              <button type="button" className="secondary small" onClick={() => onRemove!(removes)}>
                <Undo2 size={14} aria-hidden /> {starts ? t("Remove this month's change") : t("Remove this change")}
              </button>
            )}
          </div>
        )}
        {can && (
          <ShortNote was={was.short} now={now.short}>
            {cover && (
              <button type="button" className="secondary small" disabled={!!drafts || pending} onClick={() => take(raise(category, cover.from, cover.month, cover.perMonth))}>
                {coverWords(cover)}
              </button>
            )}
          </ShortNote>
        )}
        <div className="plan-popover-actions">
          {can ? (
            <>
              <button type="button" className="secondary" onClick={cancel}>
                {t("Cancel")}
              </button>
              <button type="submit" className="primary">
                {t("Done")}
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
