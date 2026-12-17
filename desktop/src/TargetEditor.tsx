import { useRef, useState, type FormEvent } from "react";
import { Pencil, Plus } from "lucide-react";
import { produce } from "immer";
import { TargetFields, type TargetMonthContext } from "./TargetFields";
import { FormHelpButton } from "./GuideTour";
import { editableAmount, errorText, evaluateAmount, money } from "./format";
import { today, type Budget, type Category } from "./types";
import { t } from "./i18n";
import { api } from "./bridge";
import { usePageData } from "./ui";
import { treatmentHelp, treatmentName, treatmentToSave, type ForecastTreatment, type TreatmentChoice } from "./forecastTreatment";
import { isLinked } from "./effectiveTarget";
import { useLoanActions } from "./Planning";
import { PrivateAmountInput } from "./ui/privacy";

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
 * Create, change or remove a category's target in the inspector. Saves the same shape as the
 * category dialog: an unchanged amount and type keep the original (possibly imported) goal.
 * With `budget` and `transform` it also offers how the Forecast counts the target (F11), saved
 * with it in one change through the engine's `setForecastTreatment`.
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
  const [amount, setAmount] = useState("");
  const [goal, setGoal] = useState<Record<string, unknown>>({});
  const [changed, setChanged] = useState(false);
  const [error, setError] = useState("");
  const [treatment, setTreatment] = useState<TreatmentChoice>("automatic");
  const [saving, setSaving] = useState(false);
  const loanActions = useLoanActions();
  const has = category.target > 0;
  // Filled in as it opens, in the same render, so its first frame isn't an empty form.
  const [openedFor, setOpenedFor] = useState<string | null>(null);
  const opening = open ? category.id : null;
  if (openedFor !== opening) {
    setOpenedFor(opening);
    if (opening) {
      setAmount(has ? editableAmount(category.target) : "");
      setGoal(category.goal ?? newGoal());
      setChanged(false);
      setError("");
      setTreatment(savedTreatment(category));
    }
  }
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
  const read = useTreatmentRead(category.id, open && !!transform ? budget : undefined, draft, amount);
  const update = (fn: (c: Category) => void) =>
    edit((d) => {
      const c = d.categories.find((x) => x.id === category.id);
      if (c) fn(c);
    });
  const save = async (e: FormEvent) => {
    e.preventDefault();
    try {
      const value = amount.trim() ? evaluateAmount(amount) : 0;
      if (value < 0) throw new Error(t("Targets can't be negative."));
      if (!value) throw new Error(t("Enter a target amount, or remove the target."));
      const keep = value === category.target && !changed && category.goal;
      const apply = (c: Category) => {
        c.target = value;
        c.goal = keep ? category.goal : { ...goal, goal_target: value * 10 };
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
  return (
    <form className="target-editor" onSubmit={save} aria-label={t("Target for {name}", { name: category.name })}>
      <div className="target-editor-head">
        <h3>{has ? t("Edit target") : t("Create target")}</h3>
        <FormHelpButton form="target" />
      </div>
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
        month={month}
        currentMonth={currentMonth}
        paymentCategory={!!category.paymentAccountId}
        onChange={(g) => {
          setGoal(g);
          setChanged(true);
        }}
      />
      <TreatmentField read={read} treatment={treatment} onChange={setTreatment} />
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      <div className="target-actions">
        {has && (
          <button
            type="button"
            className="link-button danger"
            onClick={() => {
              update((c) => {
                c.target = 0;
                c.goal = null;
              });
              onOpenChange(false);
              onSaved(t("Removed the {amount} target from {name}.", { amount: money(category.target), name: category.name }));
            }}
          >
            {t("Remove target")}
          </button>
        )}
        <button type="button" className="secondary small" onClick={() => onOpenChange(false)}>
          {t("Cancel")}
        </button>
        <button className="primary small" disabled={saving}>
          {t("Save target")}
        </button>
      </div>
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
  if (read?.offer)
    return (
      <label>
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
    <div className="target-treatment" role="group" aria-label={t("Forecast treatment")}>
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
