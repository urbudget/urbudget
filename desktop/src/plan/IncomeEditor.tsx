// The income expected in a month, changed from the Budget calendar's Income row (the engine's
// ahead.rs `setExpectedIncome`). The current month's is the budget's own figure, which every month
// without a change expects; a later month's changes it for that month only, or from then on, as a
// month's target does. Saved at once, with Undo, as the Budget page's expected income is.
import { Undo2 } from "lucide-react";
import { useMemo, useState, type FormEvent } from "react";
import { editableAmount, errorText, evaluateAmount, monthName, shiftMonth } from "../format";
import { t } from "../i18n";
import type { Budget } from "../types";
import { Popover } from "../ui";
import { AmountStepper } from "./EditorParts";

type Changes = NonNullable<Budget["expectedIncomeChanges"]>;
const sorted = (b: Budget): Changes => [...(b.expectedIncomeChanges ?? [])].sort((x, y) => x.from.localeCompare(y.from));

/** The income expected in `month`: the latest change from then or before, else the budget's own figure. */
export function incomeIn(b: Budget, month: string): number | null {
  let value = b.expectedIncome ?? null;
  for (const c of sorted(b)) if (c.from <= month) value = c.amount;
  return value;
}

/** Walk entries in order so selecting either end of a temporary change removes the same pair. */
export function incomeChangesWith(b: Budget, month: string): string[] {
  const list = sorted(b);
  let before = b.expectedIncome ?? null;
  for (let i = 0; i < list.length; i++) {
    const current = list[i];
    const next = list[i + 1];
    if (next && before !== null && next.amount === before && current.amount !== before) {
      if (month === current.from || month === next.from) return [current.from, next.from];
      i++;
    } else {
      if (month === current.from) return [current.from];
      before = current.amount;
    }
  }
  return [];
}

/** The actions that expect `amount` in `month` only, or from it on; the current month's is the budget's figure. */
export function incomeActions(b: Budget, month: string, current: string, amount: number, only: boolean): Record<string, unknown>[] {
  if (month <= current) return [{ type: "setExpectedIncome", amount }];
  const actions: Record<string, unknown>[] = [{ type: "setExpectedIncome", from: month, amount }];
  if (!only) return actions;
  const after = shiftMonth(month, 1);
  if (!sorted(b).some((c) => c.from === after)) actions.push({ type: "setExpectedIncome", from: after, amount: incomeIn(b, after) ?? 0 });
  return actions;
}

export function IncomeEditor({
  budget,
  month,
  current,
  anchor,
  onSave,
  onClose,
}: {
  budget: Budget;
  month: string;
  current: string;
  anchor: HTMLElement;
  /** Saves the actions, in order, as one step with one Undo. */
  onSave: (actions: Record<string, unknown>[]) => Promise<void>;
  onClose: () => void;
}) {
  const later = month > current;
  const was = incomeIn(budget, month);
  const starts = later && sorted(budget).some((c) => c.from === month);
  const [text, setText] = useState(was === null ? "" : editableAmount(was));
  // A change for that month only (one the month after puts back) opens as one.
  const [only, setOnly] = useState(later && (!starts || incomeChangesWith(budget, month).length > 1));
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const value = useMemo(() => {
    try {
      return text.trim() ? Math.round(Math.abs(evaluateAmount(text))) : null;
    } catch {
      return null;
    }
  }, [text]);
  const at = useMemo(() => ({ current: anchor }), [anchor]);
  const back = () => anchor.isConnected && anchor.focus({ preventScroll: true });
  const close = () => {
    onClose();
    back();
  };
  const run = async (actions: Record<string, unknown>[]) => {
    setBusy(true);
    setProblem(null);
    try {
      await onSave(actions);
      close();
    } catch (err) {
      setProblem(errorText(err));
    } finally {
      setBusy(false);
    }
  };
  const save = (e?: FormEvent) => {
    e?.preventDefault();
    if (value === null) return setProblem(t("Enter an amount."));
    if (value === was) return close();
    void run(incomeActions(budget, month, current, value, only));
  };
  const title = later ? t("Income expected in {month}", { month: monthName(month) }) : t("Expected income");

  return (
    <Popover open anchor={at} onClose={(reason) => (reason === "escape" ? close() : onClose())} label={title} className="plan-popover month-editor income-editor" hold={0}>
      <form onSubmit={save}>
        <header className="editor-head">
          <div>
            <strong>{title}</strong>
            {!later && <span>{t("The income you expect each month, to compare with what your targets ask for.")}</span>}
          </div>
        </header>
        <div className="editor-field">
          <AmountStepper
            label={title}
            text={text}
            value={value}
            from={was ?? 0}
            autoFocus="popover"
            onText={(next) => {
              setText(next);
              setProblem(null);
            }}
          />
        </div>
        {later && (
          <div className="segmented" role="radiogroup" aria-label={t("Which months")}>
            <button type="button" role="radio" aria-checked={only} className={only ? "selected" : undefined} onClick={() => setOnly(true)}>
              {t("Only {month}", { month: monthName(month, "short") })}
            </button>
            <button type="button" role="radio" aria-checked={!only} className={!only ? "selected" : undefined} onClick={() => setOnly(false)}>
              {t("From {month} on", { month: monthName(month, "short") })}
            </button>
          </div>
        )}
        {problem && (
          <p className="planner-error" role="alert">
            {problem}
          </p>
        )}
        {starts && (
          <div className="editor-tools">
            <button
              type="button"
              className="secondary small"
              disabled={busy}
              onClick={() => void run(incomeChangesWith(budget, month).map((from) => ({ type: "setExpectedIncome", from, amount: null })))}
            >
              <Undo2 size={14} aria-hidden /> {t("Remove this month's change")}
            </button>
          </div>
        )}
        <div className="plan-popover-actions">
          <button type="button" className="secondary" onClick={close}>
            {t("Cancel")}
          </button>
          <button type="submit" className="primary" disabled={busy}>
            {t("Save")}
          </button>
        </div>
      </form>
    </Popover>
  );
}
