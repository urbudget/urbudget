import { useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { CalendarPlus, Pencil, Plus, X } from "lucide-react";
import { TargetFields, targetOpening, useTargetOpening, type OpeningRequest, type TargetFieldValues, type TargetForm, type TargetMonthContext } from "./TargetFields";
import { fillPhrase, type Phrase } from "./guideState";
import { FormHelpButton } from "./GuideTour";
import { editableAmount, errorText, evaluateAmount, money, monthName } from "./format";
import { today, type Budget, type Category } from "./types";
import { t, tc, tn } from "./i18n";
import { api } from "./bridge";
import { workflow, type Step } from "./steps";
import type { Transform } from "./useBudget";
import { MonthInput, usePageData, useToast } from "./ui";
import { ReviewDeclined } from "./EditReview";
import { treatmentHelp, treatmentName, treatmentToSave, type ForecastTreatment, type TreatmentChoice } from "./forecastTreatment";
import { isLinked } from "./effectiveTarget";
import { useLoanActions } from "./Planning";
import { PrivateAmountInput } from "./ui/privacy";
import { LeaveGuard, Modal } from "./forms";
import { CancelButton, Unsaved, type Leaving } from "./Unsaved";
import {
  ordinaryTarget,
  removeTargetChange,
  setTarget,
  setTargetChange,
  targetChanges,
  targetSummary,
  versionIn,
} from "./targetChanges";
import { saveCategory } from "./budgetEdits";


/** The choice saved on a category: its `forecastTreatment`, absent as Automatic. */
export const savedTreatment = (c: Category): TreatmentChoice =>
  c.forecastTreatment === "everyday" || c.forecastTreatment === "setAside" ? c.forecastTreatment : "automatic";

/**
 * What the editor has open (Request 59): the target in effect in the month shown (the base or a
 * change), a change ahead opened from the list, or a new change from a later month.
 */
type View = { kind: "month" } | { kind: "ahead"; from: string } | { kind: "new" };

/** The engine's words for why a month can't be a new change's From, with the month written in. */
const refusalText = (refusal: Phrase) => fillPhrase(refusal, money, monthName).map((p) => p.text).join("");

/** Whether two sets of a target editor's fields are the same. */
export const sameFields = (a: TargetFieldValues, b: TargetFieldValues) =>
  (Object.keys({ ...a, ...b }) as (keyof TargetFieldValues)[]).every((k) => (a[k] ?? null) === (b[k] ?? null));

/**
 * Create, change or remove a category's target in the inspector. It holds the form's fields and
 * sends them (target_changes/form.rs): the engine builds the goal, so an unchanged kind and timing
 * keep the original (possibly imported) goal, an amount alone keeps a plain amount plain, and a new
 * target starts in the month shown. With `budget` it also offers how the Forecast counts the target
 * (F11), saved with it in one change through `setTarget`'s `treatment`.
 *
 * It edits the version in effect in the month shown (Request 59): the category's own target, or a
 * change from an earlier month, which only that change's save or removal touches. Under the fields
 * it lists the changes ahead, and offers a change from a later month, saved with the engine's
 * `setTargetChange` and removed with `removeTargetChange`.
 */
/**
 * Whether the editor would open whole: the engine's fields for the version of `category`'s target in
 * effect in `month` are in, or can't be read. Once it has, it stays so while it's open, whatever
 * changes in the budget meanwhile. No category asks for nothing.
 */
export function useTargetEditorReady(budget: Budget, category: Category | null, month: string): boolean {
  const wanted = category && !isLinked(category) ? { categoryId: category.id, month, from: versionIn(category, month).change?.from ?? null } : null;
  const read = useTargetOpening(budget, wanted);
  const key = wanted && `${wanted.categoryId} ${month}`;
  const [opened, setOpened] = useState<string | null>(null);
  // (With none wanted the key is null too: opened again, it's read again.)
  const ready = !wanted || !!read.opening || !!read.error;
  if (ready && opened !== key) setOpened(key);
  return ready || opened === key;
}

export function TargetEditor({
  category,
  budget,
  transform,
  open,
  onOpenChange,
  onSaved,
  month,
  currentMonth,
  beside,
  leaving,
}: {
  /** The open form's way out, for what's around it that would close it (LeaveGuard). */
  leaving?: RefObject<Leaving | null>;
  /** What stands beside its button while it's closed: the month's Snooze. */
  beside?: ReactNode;
  category: Category;
  budget: Budget;
  transform: Transform;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved: (message: string) => void;
} & TargetMonthContext) {
  const now = currentMonth ?? today().slice(0, 7);
  const shown = month ?? now;
  const [view, setView] = useState<View>({ kind: "month" });
  const [amount, setAmount] = useState("");
  // The fields as they opened and as they are (none until the engine's answer is in): what the
  // form sends. `request` is the version they're read for.
  const [fields, setFields] = useState<TargetFieldValues | null>(null);
  const [opened, setOpened] = useState<TargetFieldValues | null>(null);
  const [request, setRequest] = useState<OpeningRequest | null>(null);
  const [error, setError] = useState("");
  const [treatment, setTreatment] = useState<TreatmentChoice>("automatic");
  const [saving, setSaving] = useState(false);
  /** A new change's From month. */
  const [from, setFrom] = useState("");
  const [confirmRemove, setConfirmRemove] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  const loanActions = useLoanActions();
  const inMonth = versionIn(category, shown);
  const has = category.target > 0 || inMonth.target > 0;
  // A change from a later month is for an ordinary target the category already has.
  const changeable = has && ordinaryTarget(category);
  const aheadChange = view.kind === "ahead" ? targetChanges(category).find((c) => c.from === view.from) : undefined;
  const version = aheadChange ? { change: aheadChange, target: aheadChange.target, goal: aheadChange.goal ?? null } : inMonth;
  /** The month of the change being edited, or null for the category's own target. */
  const changeFrom = view.kind === "new" ? from : view.kind === "ahead" ? view.from : (inMonth.change?.from ?? null);
  /** Opens `next`; a new change from `start`, the engine's first free month after the one shown. */
  const fill = (next: View, start = "") => {
    const at = next.kind === "ahead" ? targetChanges(category).find((c) => c.from === next.from) : undefined;
    const v = at ? { target: at.target, goal: at.goal ?? null, change: at } : inMonth;
    setView(next);
    setAmount(v.target > 0 ? editableAmount(v.target) : "");
    // The fields are the engine's reading of the version (`targetFields`): a new change copies the
    // month's target; with none, a new target's, starting in the month shown.
    setRequest(
      next.kind === "new" ? { categoryId: category.id, month: shown, from: start, newChange: true }
        : next.kind === "ahead" ? { categoryId: category.id, month: next.from, from: next.from }
          : { categoryId: category.id, month: shown, from: v.change?.from ?? null },
    );
    setFields(null);
    setOpened(null);
    setError("");
    setTreatment(savedTreatment(category));
    if (next.kind === "new") setFrom(start);
  };
  const show = (next: View, start?: string) => {
    fill(next, start);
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
  // The version in effect in the month shown, as the engine reads it: its changes ahead, and the
  // From a new change opens on. It's the month view's own read.
  const monthRead = useTargetOpening(budget, open ? { categoryId: category.id, month: shown, from: inMonth.change?.from ?? null } : null);
  const ahead = monthRead.opening?.ahead ?? [];
  // The fields come in as the engine reads them, once for each version opened; then they're the person's.
  const fieldsRead = useTargetOpening(budget, open ? request : null);
  // Why the From picked can't be a new change's (a month not after the one shown, or one with a
  // change already, which saving would replace), as the engine says it.
  const fromRead = useTargetOpening(budget, open && view.kind === "new" && from ? { categoryId: category.id, month: shown, from, newChange: true } : null);
  const refusal = view.kind === "new" && fromRead.opening?.fromRefusal ? refusalText(fromRead.opening.fromRefusal) : "";
  const [filledFor, setFilledFor] = useState<OpeningRequest | null>(null);
  if (fieldsRead.opening && request && filledFor !== request) {
    setFilledFor(request);
    setFields(fieldsRead.opening.fields);
    setOpened(fieldsRead.opening.fields);
  }
  const loaded = fields !== null && opened !== null && filledFor === request;
  // The category's own target, edited in a month it's in effect: the Forecast treatment goes with it.
  const ownTarget = view.kind === "month" && !inMonth.change;
  /** The form for `value` (cents): what saving sends, and the treatment's preview reads. */
  const formFor = (value: number): TargetForm => ({
    fields: fields!,
    opened: opened!,
    amount: value,
    // A new change copies the version in effect in the month shown; a change ahead is its own month's.
    month: view.kind === "ahead" ? view.from : shown,
    from: changeFrom,
    newChange: view.kind === "new",
  });
  const untouched = loaded && sameFields(fields, opened);
  // The target as it would be saved, for the Forecast treatment's preview: none while the amount
  // is unfinished or nothing changed.
  const typed = (() => {
    try {
      return amount.trim() ? evaluateAmount(amount) : 0;
    } catch {
      return null;
    }
  })();
  const draft = !loaded || typed === null || typed <= 0 || (typed === category.target && untouched) ? null : formFor(typed);
  const read = useTreatmentRead(category.id, open && ownTarget ? budget : undefined, draft, amount);
  const removeChange = async (at: string, close: boolean) => {
    setSaving(true);
    try {
      await transform([workflow(removeTargetChange(category.id, at))]);
      if (close) onOpenChange(false);
      onSaved(t("The target for {name} no longer changes from {month}.", { name: category.name, month: monthName(at) }));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };
  // The whole target, and every change with it: an older UrBudget ignores them once it's gone. Its
  // Forecast treatment goes with it too, as the category dialog's removal resets it (H-13): a
  // choice left behind would come back on the next target.
  const removeTarget = async () => {
    setSaving(true);
    setConfirmRemove(false);
    try {
      await transform([workflow({ type: "removeTarget", categoryId: category.id })]);
      onOpenChange(false);
      onSaved(t("Removed the {amount} target from {name}.", { amount: money(category.target), name: category.name }));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };
  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (!loaded) return;
    try {
      const value = amount.trim() ? evaluateAmount(amount) : 0;
      if (value < 0) throw new Error(t("Targets can't be negative."));
      if (view.kind === "new") {
        // What the engine refuses besides (a month not after the current one or the target's
        // start), it says in its own words as the change is saved.
        const { fromRefusal } = await targetOpening(budget, { categoryId: category.id, month: shown, from, newChange: true });
        if (fromRefusal) throw new Error(refusalText(fromRefusal));
        if (!value) throw new Error(t("Enter an amount above zero."));
      }
      if (!value) throw new Error(changeFrom ? t("Enter a target amount, or remove this change.") : t("Enter a target amount, or remove the target."));
      const form = formFor(value);
      if (changeFrom) {
        setSaving(true);
        // A change saved as it was is left as it is. The engine builds its goal from the form, and
        // refuses one due before its month in its own words.
        if (view.kind === "new" || !untouched || value !== version.target)
          await transform([workflow(setTargetChange(category.id, form))]);
        onOpenChange(false);
        onSaved(
          view.kind === "new"
            ? t("The target for {name} changes from {month}.", { name: category.name, month: monthName(changeFrom) })
            : t("Updated the target for {name}.", { name: category.name }),
        );
        return;
      }
      const saved = savedTreatment(category);
      if (treatment !== saved || saved !== "automatic") {
        setSaving(true);
        // The target and its treatment as one change, so one Undo takes both back. What the
        // treatment becomes is worked out for the target as saved: a choice it can't keep goes.
        await transform((b) => saveWithTreatment(b, category.id, [], form, treatment));
      } else if (value !== category.target || !untouched) {
        setSaving(true);
        await transform([workflow(setTarget(category.id, form))]);
      }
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
    return carded && !beside ? null : (
      <div className="target-buttons">
        {!carded && (
          <button className="secondary" onClick={() => onOpenChange(true)}>
            <Pencil size={14} /> {t("Edit plan")}
          </button>
        )}
        {beside}
      </div>
    );
  }
  if (!open)
    return (
      <div className="target-buttons">
        <button className="secondary" onClick={() => onOpenChange(true)}>
          {has ? <Pencil size={14} /> : <Plus size={14} />} {has ? t("Edit target") : t("Create target")}
        </button>
        {beside}
      </div>
    );
  const changesId = `target-changes-${category.id}`;
  return (
    <LeaveGuard close={() => onOpenChange(false)} outside={leaving}>
    <Unsaved key={JSON.stringify([opening, view])} ready={loaded} draft={[amount, untouched, from, treatment]} />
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
              setError("");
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
      {loaded ? (
        <TargetFields
          fields={fields}
          opened={opened}
          startMonth={!changeFrom}
          onChange={setFields}
        />
      ) : (
        fieldsRead.error && (
          <p className="form-error" role="alert">
            {fieldsRead.error}{" "}
            <button type="button" className="link-button" onClick={fieldsRead.reload}>
              {t("Try again")}
            </button>
          </p>
        )
      )}
      <TreatmentField read={read} treatment={treatment} onChange={setTreatment} />
      {view.kind === "month" && changeable && monthRead.opening && (
        <section className="target-changes" data-form-stop="changes">
          {ahead.length > 0 && (
            <>
              <h4 id={changesId}>{t("Changes ahead")}</h4>
              <ul aria-labelledby={changesId}>
                {ahead.map((c) => (
                  <li key={c.from}>
                    <button type="button" className="link-button target-change" onClick={() => show({ kind: "ahead", from: c.from })}>
                      {t("From {month}: {target}", {
                        month: monthName(c.from),
                        target: targetSummary(c.amount, targetChanges(category).find((x) => x.from === c.from)?.goal),
                      })}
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
          <button type="button" className="link-button" onClick={() => show({ kind: "new" }, monthRead.opening?.defaultFrom)}>
            <CalendarPlus size={14} aria-hidden /> {t("Change from a later month…")}
          </button>
        </section>
      )}
      {(error || refusal) && (
        <p className="form-error" role="alert">
          {error || refusal}
        </p>
      )}
      <div className="target-actions">
        {changeFrom && view.kind !== "new" ? (
          <button type="button" className="link-button danger" disabled={saving} onClick={() => void removeChange(changeFrom, true)}>
            {t("Remove this change")}
          </button>
        ) : (
          view.kind === "month" && has && (
            <button
              type="button"
              className="link-button danger"
              // Until the changes ahead are read, it can't say whether removing takes them too.
              disabled={!monthRead.opening}
              onClick={() => (ahead.length ? setConfirmRemove(true) : removeTarget())}
            >
              {t("Remove target")}
            </button>
          )
        )}
        <CancelButton className="secondary small" onLeave={() => (view.kind === "month" ? onOpenChange(false) : show({ kind: "month" }))} />
        <button className="primary small" disabled={saving || !loaded}>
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
    </LeaveGuard>
  );
}

/** The category's notes, saved when the field loses focus (the engine's saveCategory). */
export function CategoryNotes({ category, transform }: { category: Category; transform: Transform }) {
  const toast = useToast();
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
          // An empty note removes it. Not saved, the field goes back to the saved note.
          transform([workflow(saveCategory(category.id, { note: text }))]).catch((e: unknown) => {
            setText(category.note ?? "");
            if (!(e instanceof ReviewDeclined)) toast({ message: errorText(e), tone: "error" });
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

/**
 * How the Forecast counts `categoryId`'s target (F11) as the target editor's form would save it
 * (`draft`, null when unchanged), read from the engine while `budget` is given, once typing the
 * amount (`typed`) pauses. While a changed amount's read comes in, the last one stays, so the field doesn't come
 * and go. The target editor and the category dialog both use it.
 */
export function useTreatmentRead(categoryId: string, budget: Budget | undefined, draft: TargetForm | null, typed: string) {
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

/**
 * The steps that make the category's other edits (`before`, the engine's saveCategory and the like)
 * on `b` and then its target from `form` (none, or an amount of 0: removed) with its Forecast
 * treatment, for one `transform`, so one Undo takes them all back. What the treatment becomes is
 * worked out for the target the form saves: a choice it can't keep goes.
 */
export async function saveWithTreatment(b: Budget, categoryId: string, before: Record<string, unknown>[], form: TargetForm | null, treatment: TreatmentChoice): Promise<Step[]> {
  const steps = before.map(workflow);
  if (!form?.amount) return [...steps, workflow({ type: "removeTarget", categoryId })];
  return [...steps, await targetStep(b, categoryId, form, treatment, steps)];
}

/** The step that saves the category's own target from `form` with its Forecast treatment, on `b` once `steps` are made. */
export async function targetStep(b: Budget, categoryId: string, form: TargetForm, treatment: TreatmentChoice, steps: Step[]): Promise<Step> {
  // The steps before it leave its treatment as it is.
  const category = b.categories.find((c) => c.id === categoryId);
  if (!category) throw new Error(t("Category not found."));
  const change = treatment !== "automatic" || savedTreatment(category) !== "automatic"
    ? treatmentToSave(await api.forecastTreatment(b, categoryId, today(), form, undefined, steps), treatment)
    : null;
  return workflow({ ...setTarget(categoryId, form), ...(change ? { treatment: change } : {}) });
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
