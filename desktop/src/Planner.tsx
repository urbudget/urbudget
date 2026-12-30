// A category's Plan page and the Budget calendar (Requests 72 and 73): a budget's months over any
// period, category by category. Months up to this one are what happened; later ones are rolled
// forward by the engine (plan.rs) from the targets, with scheduled transactions, bills and everyday
// spending as the Forecast expects them. The plan is the targets: what's changed here is a draft
// until Apply saves every draft (targetChanges.ts) in one step, with Undo: a later month's target,
// this month's, a category's first one, its kind and dates, all without leaving the page.
import { ArrowLeft, ChevronLeft, ChevronRight, Undo2, X } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { orderedGroups } from "./categories";
import { api } from "./bridge";
import { errorText, shiftMonth } from "./format";
import { Modal } from "./forms";
import { list, t, tn } from "./i18n";
import { BudgetCalendar, CalendarRoom } from "./plan/BudgetCalendar";
import { CategoryPlan } from "./plan/CategoryPlan";
import { workflow } from "./steps";
import type { Transform } from "./useBudget";
import { MAX_MONTHS, canPlan, coverAll, drafted, firstMonth, monthsBetween, presetPeriod, presetWords, snoozedMonths, spanMonths, usePlans, draftSteps, type Draft, type PlanFocus, type Preset, type SnoozeSpan, type Spending } from "./plan/model";
import { today, type Budget } from "./types";
import type { CategorySummary } from "./CategoryRow";
import { editorCategory } from "./targetChanges";
import { MonthInput, Placeholder, Steady, useBack } from "./ui";
import "./planner.css";

export { cellState } from "./plan/model";
export type { Expected, Plan, PlanFocus, PlanMonth, Shortfall } from "./plan/model";

const PRESETS: Preset[] = ["default", "next12", "thisYear", "nextYear", "last12"];

export type PlannerDrafts = { steps: Draft[][]; setSteps: Dispatch<SetStateAction<Draft[][]>> };

export function Planner({
  retained,
  summaries,
  budget,
  transform,
  onSaved,
  focus,
  onFocus,
  onClose,
}: {
  retained?: PlannerDrafts;
  summaries?: Map<string, CategorySummary>;
  budget: Budget;
  transform: Transform;
  onSaved: (message: string) => void;
  focus: PlanFocus;
  onFocus: (focus: PlanFocus) => void;
  onClose: () => void;
}) {
  const day = today();
  const current = day.slice(0, 7);
  // The months before the budget began have nothing to show: the default period starts no earlier.
  const [start] = useState(() => firstMonth(budget, current));
  const [preset, setPreset] = useState<Preset | "custom">("default");
  const [[from, to], setPeriod] = useState(() => presetPeriod("default", current, start));
  // Drafts in the steps they were made in, so the last step can be taken back.
  const [local, setLocal] = useState<Draft[][]>([]);
  const { steps, setSteps } = retained ?? { steps: local, setSteps: setLocal };
  const committed = useMemo(() => steps.flat(), [steps]);
  // A change being tried (TargetEditor, a tool's form): in the plan shown as it's typed, kept as a
  // step of its own, or taken back.
  const [trial, setTrial] = useState<Draft[] | null>(null);
  const drafts = useMemo(() => (trial ? [...committed, ...trial] : committed), [committed, trial]);
  // How later months count everyday spending: as targets ask, or as recent months went. One choice
  // for the calendar and every category's plan.
  const [spending, setSpending] = useState<Spending>("targets");
  const { saved, preview, shown: plans, switching } = usePlans(budget, day, from, to, drafts, trial ? JSON.stringify(trial) : undefined, spending);
  // Expected income, changed from the calendar: saved at once as one step with one Undo, as the
  // Budget page's is; the changes not applied yet stay as they are.
  const saveIncome = async (actions: Record<string, unknown>[]) => void (await transform(actions.map(workflow)));
  const tried = useRef(trial);
  tried.current = trial;
  const keepTrial = (now = tried.current) => {
    if (now?.length) setSteps((steps) => [...steps, now]);
    setTrial(null);
  };
  // Another category, or the calendar, takes back what was being tried on this one.
  useEffect(() => setTrial(null), [focus.categoryId]);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  // The bar below the page lines up with it: as wide as the page beside its scroll bar.
  const scroller = useRef<HTMLDivElement>(null);
  const [bar, setBar] = useState(0);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const measure = () => setBar(el.offsetWidth - el.clientWidth);
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    return () => observer.disconnect();
  }, []);
  // The calendar and a plan share the scroller: a plan opens at its top, and the calendar comes
  // back where it was left.
  const onPlan = !!focus.categoryId;
  const calendarAt = useRef(0);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = onPlan ? 0 : calendarAt.current;
  }, [onPlan]);
  const [error, setError] = useState<string | null>(null);
  // The budget as the views read it, each category with the engine's list of its changes; engine
  // calls get the budget itself.
  const editorBudget = useMemo(() => ({
    ...budget,
    categories: budget.categories.map(c => editorCategory(c, summaries?.get(c.id)?.targetVersions)),
  }), [budget, summaries]);
  const category = focus.categoryId ? editorBudget.categories.find((c) => c.id === focus.categoryId) : undefined;
  // The categories with a plan to switch to: not a card's, a linked loan's or a hidden one (canPlan).
  const order = useMemo(
    () =>
      orderedGroups(budget, { hidden: false })
        .map((g) => ({ ...g, categories: g.categories.filter((c) => canPlan(c) || c.id === focus.categoryId) }))
        .filter((g) => g.categories.length),
    [budget, focus.categoryId],
  );
  const flat = order.flatMap((g) => g.categories);
  const at = category ? flat.findIndex((c) => c.id === category.id) : -1;
  const names = [...new Set(committed.map((d) => d.categoryId))].map((id) => budget.categories.find((c) => c.id === id)?.name ?? "");

  const close = () => (steps.length ? setAsking(true) : onClose());
  // Back goes where the page was opened from: a category's plan opened on the calendar back to it,
  // anything else to the Budget page. The calendar's one way out is Back.
  const toCalendar = !!category && focus.origin === "calendar";
  const back = toCalendar ? () => onFocus({ month: focus.month }) : close;
  useBack(back);
  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await transform((b) => draftSteps(b, committed));
      onSaved(
        names.length === 1
          ? t("Applied the plan's changes to {name}.", { name: names[0] })
          : tn(names.length, "Applied the plan's changes to {count} category.", "Applied the plan's changes to {count} categories."),
      );
      setSteps([]);
      return true;
    } catch (err) {
      setError(errorText(err));
      return false;
    } finally {
      setBusy(false);
    }
  };
  // A period runs forwards and is up to three years: moving one end past the other brings it along.
  const pickFrom = (m: string) => {
    if (!m) return;
    setPreset("custom");
    setPeriod(([, end]) => [m, m > end || monthsBetween(m, end) >= MAX_MONTHS ? shiftMonth(m, Math.min(MAX_MONTHS - 1, Math.max(0, monthsBetween(m, end)))) : end]);
  };
  const pickTo = (m: string) => {
    if (!m) return;
    setPreset("custom");
    setPeriod(([begin]) => [m < begin || monthsBetween(begin, m) >= MAX_MONTHS ? shiftMonth(m, -Math.min(MAX_MONTHS - 1, Math.max(0, monthsBetween(begin, m)))) : begin, m]);
  };
  const shown = plans?.plan;
  const fresh = preview ? preview.current && !!preview.data : saved.current;
  // Takes away the changes from `froms` (a change for some months only goes with the one that puts
  // the target back, model.ts changeEntries): one made here goes with the whole step it was made in,
  // as Take back does; a saved one gets a draft that removes it, all of them one step.
  const removeChange = (categoryId: string, froms: string[]) => {
    setTrial(null);
    const saved = new Set((editorBudget.categories.find((c) => c.id === categoryId)?.targetChanges ?? []).map((x) => x.from));
    const made = (d: Draft) => d.categoryId === categoryId && "set" in d && froms.includes(d.set.from);
    const removes: Draft[] = froms.filter((from) => saved.has(from)).map((from) => ({ categoryId, remove: from }));
    setSteps((now) => {
      const kept = now.filter((step) => !step.some(made));
      return removes.length ? [...kept, removes] : kept;
    });
  };
  // Snoozing months, or waking them, is a step at once. Where taking away the step that did the
  // opposite is enough, that's all it does, rather than adding one that undoes it.
  const snoozeMonths = (categoryId: string, snooze: SnoozeSpan) =>
    setSteps((now) => {
      const saved = editorBudget.categories.find((c) => c.id === categoryId);
      const opposite = (d: Draft) => d.categoryId === categoryId && "snooze" in d && d.snooze.on !== snooze.on && d.snooze.from === snooze.from && d.snooze.through === snooze.through;
      const without = now.filter((step) => !step.every(opposite));
      if (saved && without.length < now.length) {
        const asleep = new Set(snoozedMonths(drafted(saved, without.flat()), current));
        if (spanMonths(snooze.from, snooze.through).every((m) => asleep.has(m) === snooze.on)) return without;
      }
      return [...now, [{ categoryId, snooze }]];
    });
  // Every category that runs short, covered as one step. What's changed while it's worked out wins.
  const latest = useRef(steps);
  latest.current = steps;
  const cover = async () => {
    if (!shown) return;
    setTrial(null);
    setError(null);
    const began = steps;
    try {
      const batch = await coverAll(editorBudget.categories, shown, committed, async (drafts) =>
        api.budgetPlan(budget, day, from, to, undefined, spending, await draftSteps(budget, [...committed, ...drafts])),
      );
      if (batch.length && latest.current === began) setSteps([...began, batch]);
    } catch (err) {
      setError(errorText(err));
    }
  };
  const trying = { trial, working: !!trial && !fresh, onTrial: setTrial, onKeep: keepTrial, onCancel: () => setTrial(null), onRemove: removeChange, onSnooze: snoozeMonths };
  return (
    <div className="planner">
      <div className="planner-scroll" ref={scroller} onScroll={(e) => { if (!onPlan && e.target === e.currentTarget) calendarAt.current = e.currentTarget.scrollTop; }}>
        <div className="planner-head">
          {category ? (
            <div className="planner-top">
              <button className="link-button planner-back" onClick={back}>
                <ArrowLeft size={15} aria-hidden /> {toCalendar ? t("Budget calendar") : t("Budget")}
              </button>
              {toCalendar && (
                <button className="icon-button" aria-label={t("Back to the budget")} title={t("Back to the budget")} onClick={close}>
                  <X size={16} />
                </button>
              )}
            </div>
          ) : (
            // Beside the title: the calendar's own controls need the room.
            <button className="icon-button bordered calendar-back" aria-label={t("Back to the budget")} title={t("Back to the budget")} onClick={back}>
              <ArrowLeft size={16} />
            </button>
          )}
          <div className="planner-title">
            <h2>{category ? t("Plan for {name}", { name: category.name }) : t("Budget calendar")}</h2>
            <p>{category ? category.group : t("Every category's targets and money, month by month")}</p>
          </div>
          {category && (
            <div className="plan-switch" role="group" aria-label={t("Category")}>
              <button
                className="icon-button bordered"
                aria-label={t("Previous category")}
                disabled={at <= 0}
                onClick={() => onFocus({ ...focus, categoryId: flat[at - 1].id })}
              >
                <ChevronLeft size={16} />
              </button>
              <select aria-label={t("Category")} value={category.id} onChange={(e) => onFocus({ ...focus, categoryId: e.target.value })}>
                {order.map((g) => (
                  <optgroup key={g.name} label={g.name}>
                    {g.categories.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name}
                      </option>
                    ))}
                  </optgroup>
                ))}
              </select>
              <button
                className="icon-button bordered"
                aria-label={t("Next category")}
                disabled={at < 0 || at >= flat.length - 1}
                onClick={() => onFocus({ ...focus, categoryId: flat[at + 1].id })}
              >
                <ChevronRight size={16} />
              </button>
            </div>
          )}
          <div className="planner-period" role="group" aria-label={t("Period")}>
            <select
              aria-label={t("Period")}
              value={preset}
              onChange={(e) => {
                const p = e.target.value as Preset | "custom";
                if (p === "custom") return;
                setPreset(p);
                setPeriod(presetPeriod(p, current, start));
              }}
            >
              {PRESETS.map((p) => (
                <option key={p} value={p}>
                  {presetWords(p)}
                </option>
              ))}
              {preset === "custom" && <option value="custom">{t("Months you chose")}</option>}
            </select>
            <label>
              {t("From")}
              <MonthInput label={t("From")} value={from} onChange={pickFrom} required />
            </label>
            <label>
              {t("Through")}
              <MonthInput label={t("Through")} value={to} onChange={pickTo} required />
            </label>
          </div>
        </div>
        {saved.error && (
          <p className="planner-error" role="alert">
            {saved.error}{" "}
            <button className="link-button" onClick={saved.reload}>
              {t("Try again")}
            </button>
          </p>
        )}
        {error && !steps.length && (
          <p className="planner-error" role="alert">
            {error}
          </p>
        )}
        {!plans ? (
          !saved.error && <Steady waiting room={category ? <Placeholder height={240} /> : <CalendarRoom budget={budget} months={spanMonths(from, to)} current={current} />}>{null}</Steady>
        ) : (
          <div
            key={category?.id ?? "calendar"}
            // Other months being read: the last ones, not to be pressed, but the switch just pressed keeps the keyboard.
            inert={(!fresh && !trial && !switching) || busy}
            className={`planner-body${switching ? " steady" : fresh || trial ? "" : " planner-held"}`}
            aria-busy={!fresh}
          >
              {category ? (
                <CategoryPlan
                  key={category.id}
                  budget={editorBudget}
                  category={category}
                  saved={plans.saved}
                  preview={preview ? plans.plan : null}
                  drafts={committed}
                  month={focus.month}
                  trying={trying}
                  spending={spending}
                  onSpending={setSpending}
                  onDraft={(batch) => {
                    setTrial(null);
                    setSteps((now) => [...now, batch]);
                  }}
                  onDrop={(match) => setSteps((now) => now.map((s) => s.filter((d) => !match(d))).filter((s) => s.length))}
                />
              ) : (
                <BudgetCalendar
                  budget={editorBudget}
                  plan={plans.plan}
                  saved={preview ? plans.saved : null}
                  drafts={committed}
                  trying={trying}
                  spending={spending}
                  onSpending={setSpending}
                  onIncome={saveIncome}
                  onCover={cover}
                  onMonth={(month) => onFocus({ month })}
                  onCategory={(categoryId, month) => onFocus({ categoryId, month, origin: "calendar" })}
                />
              )}
          </div>
        )}
      </div>
      {steps.length > 0 && (
        <div className="draft-dock" style={{ paddingInlineEnd: `calc(var(--gutter) + ${bar}px)` }}>
          <div className="draft-bar" role="region" aria-label={t("Changes not applied yet")}>
            <div className="draft-words">
              <strong>
                <i className="draft-mark" aria-hidden />
                {tn(steps.length, "{count} change not applied yet", "{count} changes not applied yet")}
              </strong>
              <span>{t("For {names}. The calendar and each category's plan show them.", { names: list(names) })}</span>
              {(preview?.error || error) && (
                <span className="planner-error" role="alert">
                  {t("This can't be applied: {reason}", { reason: preview?.error || error })}
                </span>
              )}
            </div>
            <button className="secondary" disabled={busy} onClick={() => setSteps((now) => now.slice(0, -1))} title={t("Take back the last change")}>
              <Undo2 size={15} aria-hidden /> {t("Take back the last one")}
            </button>
            <button className="secondary" disabled={busy} onClick={() => setSteps([])}>
              {t("Discard")}
            </button>
            <button className="primary" disabled={busy || !fresh || !!preview?.error} onClick={() => void apply()}>
              {t("Apply")}
            </button>
          </div>
        </div>
      )}
      {asking && (
        <Modal title={t("Apply your changes?")} close={() => setAsking(false)}>
          <p>{tn(steps.length, "{count} change to the plan isn't applied yet.", "{count} changes to the plan aren't applied yet.")}</p>
          <div className="modal-actions">
            <button
              className="secondary"
              onClick={() => {
                setSteps([]);
                setAsking(false);
                onClose();
              }}
            >
              {t("Discard")}
            </button>
            <button className="secondary" onClick={() => setAsking(false)}>
              {t("Keep planning")}
            </button>
            <button
              className="primary"
              disabled={busy || !fresh || !!preview?.error}
              onClick={async () => {
                if (await apply()) {
                  setAsking(false);
                  onClose();
                }
              }}
            >
              {t("Apply")}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
