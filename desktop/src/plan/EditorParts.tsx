// What the month editor (TargetEditor) and a category's plan tools (CategoryPlan's PlanTools) share,
// so a target is changed the same way wherever it's changed: the amount with − and + beside it, and
// what the change does to the category's Available, worked out as it's typed (Request 73).
import { ArrowRight, Minus, Plus } from "lucide-react";
import { useRef, type ReactNode } from "react";
import { editableAmount, monthName } from "../format";
import { ltr, t, tc } from "../i18n";
import type { Category } from "../types";
import { SlowSpinner } from "../ui";
import { PrivateAmountInput, useMoney } from "../ui/privacy";
import { Tick } from "./Tick";
import { rowOf, stepped, type Plan, type Shortfall } from "./model";

/**
 * An amount typed, or stepped by − and + (and the arrow keys) to the next round figure from `value`,
 * or from `from` while nothing's typed. Focused, its text is selected, to type over.
 */
export function AmountStepper({
  label,
  text,
  value,
  from,
  autoFocus,
  typed,
  onText,
}: {
  label: string;
  text: string;
  /** What's typed, as an amount: null when it isn't one. */
  value: number | null;
  /** Where − and + step from while nothing's typed. */
  from: number;
  /** "popover": the popover gives it focus (data-autofocus); "now": it takes focus itself. */
  autoFocus?: "popover" | "now";
  /** It opened with what was typed on its square: typing goes on from there, rather than over it. */
  typed?: boolean;
  onText: (text: string) => void;
}) {
  const touched = useRef(false);
  const step = (up: boolean) => onText(editableAmount(stepped(value ?? from, up)));
  return (
    <div className="stepper">
      <button type="button" className="icon-button bordered" aria-label={t("Less")} onClick={() => step(false)}>
        <Minus size={14} />
      </button>
      <PrivateAmountInput
        data-autofocus={autoFocus === "popover" ? true : undefined}
        autoFocus={autoFocus === "now"}
        aria-label={label}
        value={text}
        inputMode="decimal"
        placeholder={editableAmount(0)}
        onFocus={(e) => {
          const field = e.currentTarget;
          if (typed && !touched.current) field.setSelectionRange(field.value.length, field.value.length);
          else field.select();
          touched.current = true;
        }}
        onKeyDown={(e) => {
          if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
          e.preventDefault();
          step(e.key === "ArrowUp");
        }}
        onChange={(e) => onText(e.target.value)}
      />
      <button type="button" className="icon-button bordered" aria-label={tc("amount", "More")} onClick={() => step(true)}>
        <Plus size={14} />
      </button>
    </div>
  );
}

/** Ten percent more and less than a target, to whole units: the quick amounts both editors offer. */
export const tenPercent = (base: number) =>
  base > 0
    ? [
        { label: ltr("+10%"), value: Math.round((base * 1.1) / 100) * 100 },
        { label: ltr("−10%"), value: Math.round((base * 0.9) / 100) * 100 },
      ]
    : [];

/** Amounts a click away, under the amount: the one that's typed lit. */
export function QuickAmounts({ choices, value, onPick }: { choices: { label: string; value: number }[]; value: number | null; onPick: (value: number) => void }) {
  if (!choices.length) return null;
  return (
    <div className="editor-chips" role="group" aria-label={t("Quick amounts")}>
      {choices.map((c) => (
        <button key={c.label} type="button" className={value === c.value ? "on" : undefined} onClick={() => onPick(c.value)}>
          {c.label}
        </button>
      ))}
    </div>
  );
}

/** A figure going from one amount to another: the old one quiet, an arrow, the new one in bold. */
export function Change({ from, to }: { from: string; to: string }) {
  return (
    <span className="editor-change">
      <b className="from">{from}</b> <ArrowRight size={12} aria-hidden /> <Tick text={to} className="to" />
    </span>
  );
}

/** The words on a button that raises the target enough to cover `short`, for as long as it takes. */
export const coverWords = (short: Shortfall) =>
  short.from === short.month
    ? t("Cover it in {month}", { month: monthName(short.month, "short") })
    : t("Cover it, {from} to {month}", { from: monthName(short.from, "short"), month: monthName(short.month, "short") });

/** Where the category's Available ends up in the plan, and the first later month it ends short (the engine's, as the category's plan says it). */
const outcome = (p: Plan, category: Category, current: string) => {
  const rows = p.months.filter((m) => m.month > current).map((m) => ({ month: m.month, row: rowOf(m, category.id) })).filter((x) => x.row);
  return { end: rows[rows.length - 1], short: p.shortfalls.find((s) => s.categoryId === category.id) };
};

/**
 * What a change being tried does, under the fields: `lead` (what it changes, if the form says it)
 * and the category's Available at the plan's end before and after, with the month it would end
 * short, or the shortfall it covers. Quiet while nothing's tried: `idle`, or nothing at all.
 */
export function Outcome({
  category,
  current,
  before,
  plan,
  trying,
  working,
  idle,
  lead,
}: {
  category: Category;
  current: string;
  /** The plan before the change, and the plan shown now (with it, once it's worked out). */
  before: Plan;
  plan: Plan;
  /** A change is being tried. */
  trying: boolean;
  working: boolean;
  idle?: string;
  lead?: ReactNode;
}) {
  const money = useMoney();
  const was = outcome(before, category, current);
  const now = outcome(plan, category, current);
  return (
    <div className={`editor-outcome${trying ? " on" : ""}${trying && !working ? (now.short ? " short" : was.short ? " covers" : "") : ""}`} aria-live="polite">
      {!trying ? (
        idle && <span>{idle}</span>
      ) : (
        <>
          {lead}
          {working ? (
            <SlowSpinner className="working">{t("Working it out…")}</SlowSpinner>
          ) : (
            <>
              {was.end && now.end && (
                <span className="editor-line">
                  <span>{t("Available at the end of {month}", { month: monthName(now.end.month, "short") })}</span>
                  <Change from={money(was.end.row!.available)} to={money(now.end.row!.available)} />
                </span>
              )}
              {now.short ? (
                <span>{t("In {month}, Available would be {amount} short.", { month: monthName(now.short.month), amount: money(now.short.amount) })}</span>
              ) : (
                was.short && <span>{t("That covers the shortfall in {month}.", { month: monthName(was.short.month) })}</span>
              )}
            </>
          )}
        </>
      )}
    </div>
  );
}
