import { useRef, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { CalendarPlus, Pencil, Plus, X } from "lucide-react";
import { produce } from "immer";
import { TargetFields, type TargetMonthContext } from "./TargetFields";
import { FormHelpButton } from "./GuideTour";
import { editableAmount, errorText, evaluateAmount, money, monthName } from "./format";
import { today, type Budget, type Category, type TargetChange } from "./types";
import { t, tc, tn } from "./i18n";
import { api } from "./bridge";
import { MonthInput, usePageData } from "./ui";
import { treatmentHelp, treatmentName, treatmentToSave, type ForecastTreatment, type TreatmentChoice } from "./forecastTreatment";
import { isLinked } from "./effectiveTarget";
import { useLoanActions } from "./Planning";
import { PrivateAmountInput } from "./ui/privacy";
import { Modal } from "./forms";
import {
  changeFloor,
  changesAfter,
  dropChange,
  firstFreeMonth,
  fromProblem,
  ordinaryTarget,
  putChange,
  removeTargetChange,
  setTargetChange,
  targetChanges,
  targetSummary,
  versionIn,
} from "./targetChanges";

type Edit = (fn: (b: Budget) => void) => void;
const newGoal = (): Record<string, unknown> => ({
  goal_type: "NEED",
  goal_cadence: 1,
  goal_cadence_frequency: 1,
  goal_needs_whole_amount: true,
  goal_creation_month: `${today().slice(0, 7)}-01`,
});

/** The choice saved on a category: its `forecastTreatment`, absent as Automatic. */
export const savedTreatment = (c: Category): TreatmentChoice =>
  c.forecastTreatment === "everyday" || c.forecastTreatment === "setAside" ? c.forecastTreatment : "automatic";

/**
 * What the editor has open (Request 59): the target in effect in the month shown (the base or a
 * change), a change ahead opened from the list, or a new change from a later month.
 */
type View = { kind: "month" } | { kind: "ahead"; from: string } | { kind: "new" };

/**
 * Create, change or remove a category's target in the inspector. Saves the same shape as the
 * category dialog: an unchanged amount and type keep the original (possibly imported) goal.
 * With `budget` and `transform` it also offers how the Forecast counts the target (F11), saved
 * with it in one change through the engine's `setForecastTreatment`.
 *
 * It edits the version in effect in the month shown (Request 59): the category's own target, or a
 * change from an earlier month, which only that change's save or removal touches. Under the fields
 * it lists the changes ahead, and offers a change from a later month, saved with the engine's
 * `setTargetChange` and removed with `removeTargetChange`.
 */
export function TargetEditor({
  category,
  budget,
  edit,
  transform,
  open,
  onOpenChange,
  onSaved,
  month,
  currentMonth,
}: {
  category: Category;
  budget?: Budget;
  edit: Edit;
  transform?: (fn: (b: Budget) => Promise<Budget>) => Promise<void>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved: (message: string) => void;
} & TargetMonthContext) {
  const now = currentMonth ?? today().slice(0, 7);
  const shown = month ?? now;
  const [view, setView] = useState<View>({ kind: "month" });
  const [amount, setAmount] = useState("");
  const [goal, setGoal] = useState<Record<string, unknown>>({});
  const [changed, setChanged] = useState(false);
  const [error, setError] = useState("");
  const [treatment, setTreatment] = useState<TreatmentChoice>("automatic");
  const [saving, setSaving] = useState(false);
  /** A new change's From month. */
  const [from, setFrom] = useState("");
  const [confirmRemove, setConfirmRemove] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  const loanActions = useLoanActions();
  const inMonth = versionIn(category, shown);
  const ahead = changesAfter(category, shown);
  const has = category.target > 0 || inMonth.target > 0;
  // A change from a later month is for an ordinary target the category already has.
  const changeable = has && ordinaryTarget(category);
  const opened = view.kind === "ahead" ? targetChanges(category).find((c) => c.from === view.from) : undefined;
  const version = opened ? { change: opened, target: opened.target, goal: opened.goal ?? null } : inMonth;
  /** The month of the change being edited, or null for the category's own target. */
  const changeFrom = view.kind === "new" ? from : view.kind === "ahead" ? view.from : (inMonth.change?.from ?? null);
  const fill = (next: View) => {
    const at = next.kind === "ahead" ? targetChanges(category).find((c) => c.from === next.from) : undefined;
    const v = at ? { target: at.target, goal: at.goal ?? null } : inMonth;
    setView(next);
    setAmount(v.target > 0 ? editableAmount(v.target) : "");
    // A new change starts from the month's target, without a snooze that was only for its month.
    const { goal_snoozed_at: _, ...unsnoozed } = v.goal ?? newGoal();
    setGoal(next.kind === "new" ? unsnoozed : (v.goal ?? newGoal()));
    setChanged(next.kind === "new");
    setError("");
    setTreatment(savedTreatment(category));
    if (next.kind === "new") setFrom(firstFreeMonth(category, shown, now));
  };
  const show = (next: View) => {
    fill(next);
    // Its first field, as when the editor opens.
    requestAnimationFrame(() => form.current?.querySelector<HTMLElement>("input")?.focus());
  };
  // Filled in as it opens, in the same render, so its first frame isn't an empty form. Another
  // month fills it again: its target may be another version.
  const [openedFor, setOpenedFor] = useState<string | null>(null);
  const opening = open ? `${category.id} ${shown}` : null;
  if (openedFor !== opening) {
    setOpenedFor(opening);
    if (opening) fill({ kind: "month" });
  }
  // The months a new change can't start in that the editor refuses itself: up to the month shown,
  // when that's after the current month. The engine refuses a month not after the current one or
  // the target's start, in its own words, as the change is saved; with no engine, the editor does.
  const fromAfter = transform ? (shown > now ? shown : "") : changeFloor(category, shown, now);
  // The category's own target, edited in a month it's in effect: the Forecast treatment goes with it.
  const ownTarget = view.kind === "month" && !inMonth.change;
  // The target as it would be saved, for the Forecast treatment's preview: none while the amount
  // is unfinished or unchanged.
  const typed = (() => {
    try {
      return amount.trim() ? evaluateAmount(amount) : 0;
    } catch {
      return null;
    }
  })();
  const draft =
    typed === null || typed <= 0 || (typed === category.target && !changed) ? null : { target: typed, goal: { ...goal, goal_target: typed * 10 } };
  const read = useTreatmentRead(category.id, open && !!transform && ownTarget ? budget : undefined, draft, amount);
  const update = (fn: (c: Category) => void) =>
    edit((d) => {
      const c = d.categories.find((x) => x.id === category.id);
      if (c) fn(c);
    });
  /** Saves a change through the engine, or straight into the budget without one. */
  const putTheChange = async (change: TargetChange) => {
    if (transform) await transform((b) => api.action(b, setTargetChange(category.id, change)));
    else edit((d) => putChange(d, category.id, change));
  };
  const removeChange = async (at: string, close: boolean) => {
    setSaving(true);
    try {
      if (transform) await transform((b) => api.action(b, removeTargetChange(category.id, at)));
      else edit((d) => dropChange(d, category.id, at));
      if (close) onOpenChange(false);
      onSaved(t("The target for {name} no longer changes from {month}.", { name: category.name, month: monthName(at) }));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };
  // The whole target, and every change with it: an older UrBudget ignores them once it's gone.
  const removeTarget = () => {
    setConfirmRemove(false);
    update((c) => {
      c.target = 0;
      c.goal = null;
      delete c.targetChanges;
    });
    onOpenChange(false);
    onSaved(t("Removed the {amount} target from {name}.", { amount: money(category.target), name: category.name }));
  };
  const save = async (e: FormEvent) => {
    e.preventDefault();
    try {
      const value = amount.trim() ? evaluateAmount(amount) : 0;
      if (value < 0) throw new Error(t("Targets can't be negative."));
      if (view.kind === "new") {
        const problem = fromProblem(category, from, fromAfter);
        if (problem) throw new Error(problem);
        if (!value) throw new Error(t("Enter an amount above zero."));
      }
      if (!value) throw new Error(changeFrom ? t("Enter a target amount, or remove this change.") : t("Enter a target amount, or remove the target."));
      if (changeFrom) {
        const keep = view.kind !== "new" && value === version.target && !changed && version.goal;
        const saved = keep ? version.goal! : { ...goal, goal_target: value * 10 };
        setSaving(true);
        await putTheChange({ from: changeFrom, target: value, goal: { ...saved, goal_creation_month: `${changeFrom}-01` } });
        onOpenChange(false);
        onSaved(
          view.kind === "new"
            ? t("The target for {name} changes from {month}.", { name: category.name, month: monthName(changeFrom) })
            : t("Updated the target for {name}.", { name: category.name }),
        );
        return;
      }
      const keep = value === category.target && !changed && category.goal;
      const apply = (c: Category) => {
        c.target = value;
        c.goal = keep ? category.goal : { ...goal, goal_target: value * 10 };
        // Changes left from a target that's gone (removed on an older UrBudget) don't come back with a new one.
        if (!ordinaryTarget(category)) delete c.targetChanges;
      };
      const saved = savedTreatment(category);
      if (transform && (treatment !== saved || saved !== "automatic")) {
        setSaving(true);
        // The target and its treatment as one change, so one Undo takes both back. What the
        // treatment becomes is worked out for the target as saved: a choice it can't keep goes.
        await saveWithTreatment(transform, category.id, (d) => {
          const c = d.categories.find((x) => x.id === category.id);
          if (c) apply(c);
        }, treatment);
      } else update(apply);
      onOpenChange(false);
      onSaved(has ? t("Updated the target for {name}.", { name: category.name }) : t("Set the target for {name}.", { name: category.name }));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };
  // A linked loan goal's target is its plan: edited in the planner, never as an amount here.
  if (isLinked(category)) {
    if (open) return <LinkedTarget category={category} budget={budget} onClose={() => onOpenChange(false)} />;
    // Each loan it's linked to has its card above, with that loan's Edit plan: one control for
    // the plan, not a second "Edit plan" that goes somewhere else (A6-F39).
    const linked: unknown[] = Array.isArray(category.goal?.loanAccountIds) ? category.goal!.loanAccountIds as unknown[] : [];
    const carded = !!loanActions && linked.length > 0 &&
      linked.every((id) => budget?.loans?.some((l) => l.accountId === id && l.categoryId === category.id));
    return carded ? null : (
      <button className="secondary" onClick={() => onOpenChange(true)}>
        <Pencil size={14} /> {t("Edit plan")}
      </button>
    );
  }
  if (!open)
    return (
      <button className="secondary" onClick={() => onOpenChange(true)}>
        {has ? <Pencil size={14} /> : <Plus size={14} />} {has ? t("Edit target") : t("Create target")}
      </button>
    );
  const changesId = `target-changes-${category.id}`;
  return (
    <form ref={form} className="target-editor" onSubmit={save} aria-label={t("Target for {name}", { name: category.name })}>
      <div className="target-editor-head">
        <h3>{view.kind === "new" ? t("Change from a later month") : has ? t("Edit target") : t("Create target")}</h3>
        <FormHelpButton form="target" />
      </div>
      {view.kind === "new" ? (
        <label data-form-stop="changes">
          {tc("target change", "From")}
          <MonthInput
            label={t("First month of the change")}
            required
            value={from}
            onChange={(m) => {
              setFrom(m);
              setError(m ? (fromProblem(category, m, fromAfter) ?? "") : "");
            }}
          />
        </label>
      ) : (
        changeFrom && <p className="target-from">{tc("target change", "From {month}", { month: monthName(changeFrom) })}</p>
      )}
      <label data-form-stop="amount">
        {t("Amount")}
        <PrivateAmountInput
          autoFocus
          inputMode="decimal"
          placeholder={editableAmount(0)}
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
          title={t("You can type math, like 1200/12")}
        />
      </label>
      <TargetFields
        goal={goal}
        // A change ahead's snooze would be for its own first month, not this one.
        month={view.kind === "month" ? shown : (changeFrom ?? shown)}
        currentMonth={now}
        paymentCategory={!!category.paymentAccountId}
        startMonth={!changeFrom}
        onChange={(g) => {
          setGoal(g);
          setChanged(true);
        }}
      />
      <TreatmentField read={read} treatment={treatment} onChange={setTreatment} />
      {view.kind === "month" && changeable && (
        <section className="target-changes" data-form-stop="changes">
          {ahead.length > 0 && (
            <>
              <h4 id={changesId}>{t("Changes ahead")}</h4>
              <ul aria-labelledby={changesId}>
                {ahead.map((c) => (
                  <li key={c.from}>
                    <button type="button" className="link-button target-change" onClick={() => show({ kind: "ahead", from: c.from })}>
                      {t("From {month}: {target}", { month: monthName(c.from), target: targetSummary(c.target, c.goal) })}
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={t("Remove the change from {month}", { month: monthName(c.from) })}
                      title={t("Remove")}
                      disabled={saving}
                      onClick={() => void removeChange(c.from, false)}
                    >
                      <X size={14} aria-hidden />
                    </button>
                  </li>
                ))}
              </ul>
            </>
          )}
          <button type="button" className="link-button" onClick={() => show({ kind: "new" })}>
            <CalendarPlus size={14} aria-hidden /> {t("Change from a later month…")}
          </button>
        </section>
      )}
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      <div className="target-actions">
        {changeFrom && view.kind !== "new" ? (
          <button type="button" className="link-button danger" disabled={saving} onClick={() => void removeChange(changeFrom, true)}>
            {t("Remove this change")}
          </button>
        ) : (
          view.kind === "month" && has && (
            <button type="button" className="link-button danger" onClick={() => (ahead.length ? setConfirmRemove(true) : removeTarget())}>
              {t("Remove target")}
            </button>
          )
        )}
        <button type="button" className="secondary small" onClick={() => (view.kind === "month" ? onOpenChange(false) : show({ kind: "month" }))}>
          {t("Cancel")}
        </button>
        <button className="primary small" disabled={saving}>
          {t("Save target")}
        </button>
      </div>
      {confirmRemove &&
        createPortal(
          <Modal title={t("Remove the target for {name}?", { name: category.name })} close={() => setConfirmRemove(false)}>
            <p>{tn(ahead.length, "Its {count} change ahead is removed too.", "Its {count} changes ahead are removed too.")}</p>
            <div className="modal-actions">
              <button type="button" className="secondary" onClick={() => setConfirmRemove(false)}>
                {t("Cancel")}
              </button>
              <button type="button" className="danger" onClick={removeTarget}>
                {t("Remove target")}
              </button>
            </div>
          </Modal>,
          document.body,
        )}
    </form>
  );
}

/** The category's notes, saved when the field loses focus. */
export function CategoryNotes({ category, edit }: { category: Category; edit: Edit }) {
  const [text, setText] = useState(category.note ?? "");
  // Another category's notes replace these in the same render, never a frame later.
  const [shownFor, setShownFor] = useState({ id: category.id, note: category.note });
  if (shownFor.id !== category.id || shownFor.note !== category.note) {
    setShownFor({ id: category.id, note: category.note });
    setText(category.note ?? "");
  }
  return (
    <label className="category-notes">
      {t("Notes")}
      <textarea
        rows={3}
        placeholder={t("Anything to remember about this category")}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => {
          if (text === (category.note ?? "")) return;
          edit((d) => {
            const c = d.categories.find((x) => x.id === category.id);
            if (c) c.note = text || null;
          });
        }}
      />
    </label>
  );
}

/** A linked loan goal in the target editor's place: its target is the loans' plans, so this opens the planner. */
function LinkedTarget({ category, budget, onClose }: { category: Category; budget?: Budget; onClose: () => void }) {
  const actions = useLoanActions();
  const ids: string[] = Array.isArray(category.goal?.loanAccountIds) ? (category.goal!.loanAccountIds as string[]) : [];
  const accounts = (budget?.accounts ?? []).filter((a) => ids.includes(a.id));
  return (
    <section className="target-editor" aria-label={t("Target for {name}", { name: category.name })}>
      <div className="target-editor-head">
        <h3>{t("Edit plan")}</h3>
      </div>
      <p className="help">{t("This category's target comes from its loan payment plan. Change the plan to change what it asks for.")}</p>
      <div className="button-row">
        {actions && accounts.map((a) => (
          <button key={a.id} className="primary" onClick={() => { onClose(); (actions.setup ?? actions.plan)(a); }}>
            {accounts.length > 1 ? t("Open planner for {account}", { account: a.name }) : t("Open planner")}
          </button>
        ))}
        <button className="secondary" onClick={onClose}>{t("Close")}</button>
      </div>
    </section>
  );
}

type Draft = { target: number; goal: Record<string, unknown> } | null;

/**
 * How the Forecast counts `categoryId`'s target (F11) as it would be saved (`draft`, null when
 * unchanged), read from the engine while `budget` is given, once typing the amount (`typed`)
 * pauses. While a changed amount's read comes in, the last one stays, so the field doesn't come
 * and go. The target editor and the category dialog both use it.
 */
export function useTreatmentRead(categoryId: string, budget: Budget | undefined, draft: Draft, typed: string) {
  const forecast = usePageData<ForecastTreatment>(
    "forecastTreatment",
    [categoryId, draft],
    budget ? (signal) => api.forecastTreatment(budget, categoryId, today(), draft, signal) : null,
    [budget],
    { typed },
  );
  const lastRead = useRef<ForecastTreatment | undefined>(undefined);
  if (forecast.data) lastRead.current = forecast.data;
  return budget ? (forecast.data ?? (lastRead.current?.categoryId === categoryId ? lastRead.current : undefined)) : undefined;
}

/** Saves a target change and its Forecast treatment as one change, so one Undo takes both back.
 * What the treatment becomes is worked out for the target as saved: a choice it can't keep goes. */
export async function saveWithTreatment(
  transform: (fn: (b: Budget) => Promise<Budget>) => Promise<void>,
  categoryId: string,
  apply: (d: Budget) => void,
  treatment: TreatmentChoice,
) {
  await transform(async (b) => {
    const next = produce(b, apply);
    const change = treatmentToSave(await api.forecastTreatment(next, categoryId, today(), null), treatment);
    return change ? api.action(next, { type: "setForecastTreatment", categoryId, treatment: change }) : next;
  });
}

/** The Forecast treatment's choice, or a dormant or stale one said and reset on Save. */
export function TreatmentField({ read, treatment, onChange }: { read: ForecastTreatment | undefined; treatment: TreatmentChoice; onChange: (t: TreatmentChoice) => void }) {
  // Search's Forecast treatment lands on it (search/routes.ts).
  if (read?.offer)
    return (
      <label data-search-anchor="forecastTreatment">
        {t("Forecast treatment")}
        <select aria-label={t("Forecast treatment")} value={treatment} onChange={(e) => onChange(e.target.value as TreatmentChoice)}>
          <option value="automatic">{t("Automatic: {choice}", { choice: treatmentName(read.automatic ?? "everyday") })}</option>
          <option value="everyday">{t("Everyday spending")}</option>
          <option value="setAside">{t("Money set aside")}</option>
        </select>
        <span className="help">{treatmentHelp(read, treatment)}</span>
      </label>
    );
  if (!read || !(read.stale || (read.saved && read.suppressed))) return null;
  return (
    <div className="target-treatment" role="group" aria-label={t("Forecast treatment")} data-search-anchor="forecastTreatment">
      {t("Forecast treatment")}
      <span className="help">
        {read.stale
          ? t("Saving removes the Forecast treatment: the Forecast counts this target on its own dates, or not at all.")
          : treatment === "automatic"
            ? t("Saving resets it to Automatic.")
            : treatmentHelp(read, treatment)}
      </span>
      {!read.stale && treatment !== "automatic" && (
        <button type="button" className="link-button" onClick={() => onChange("automatic")}>
          {t("Reset to Automatic")}
        </button>
      )}
    </div>
  );
}
