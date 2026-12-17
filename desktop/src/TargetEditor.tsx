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
const savedTreatment = (c: Category): TreatmentChoice =>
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
  const offered = open && !!budget && !!transform;
  const forecast = usePageData<ForecastTreatment>(
    "forecastTreatment",
    [category.id, draft],
    offered ? (signal) => api.forecastTreatment(budget, category.id, today(), draft, signal) : null,
    [budget],
  );
  // While a changed amount's read comes in, the last one stays, so the field doesn't come and go.
  const lastRead = useRef<ForecastTreatment | undefined>(undefined);
  if (forecast.data) lastRead.current = forecast.data;
  const read = offered ? (forecast.data ?? (lastRead.current?.categoryId === category.id ? lastRead.current : undefined)) : undefined;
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
        await transform(async (b) => {
          const next = produce(b, (d) => {
            const c = d.categories.find((x) => x.id === category.id);
            if (c) apply(c);
          });
          const change = treatmentToSave(await api.forecastTreatment(next, category.id, today(), null), treatment);
          return change ? api.action(next, { type: "setForecastTreatment", categoryId: category.id, treatment: change }) : next;
        });
      } else update(apply);
      onOpenChange(false);
      onSaved(has ? t("Updated the target for {name}.", { name: category.name }) : t("Set the target for {name}.", { name: category.name }));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };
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
      {read?.offer && (
        <label>
          {t("Forecast treatment")}
          <select aria-label={t("Forecast treatment")} value={treatment} onChange={(e) => setTreatment(e.target.value as TreatmentChoice)}>
            <option value="automatic">{t("Automatic: {choice}", { choice: treatmentName(read.automatic ?? "everyday") })}</option>
            <option value="everyday">{t("Everyday spending")}</option>
            <option value="setAside">{t("Money set aside")}</option>
          </select>
          <span className="help">{treatmentHelp(read, treatment)}</span>
        </label>
      )}
      {read && !read.offer && (read.stale || (read.saved && read.suppressed)) && (
        // A choice that's dormant now, or that this target can't keep: said, and reset on Save.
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
            <button type="button" className="link-button" onClick={() => setTreatment("automatic")}>
              {t("Reset to Automatic")}
            </button>
          )}
        </div>
      )}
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
