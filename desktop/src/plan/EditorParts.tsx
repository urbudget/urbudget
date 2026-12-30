// What the month editor (TargetEditor) and a category's plan tools (CategoryPlan's PlanTools) share,
// so a target is changed the same way wherever it's changed: the amount with − and + in its field, and
// what the change does to the category's Available, worked out as it's typed (Request 73). Nothing
// here comes, goes or changes size from one key to the next: a figure has its place before anything's
// typed, holds the last one worked out until the next is in, and changes where it stands.
import { ArrowRight, Minus, Plus } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { editableAmount, monthName } from "../format";
import { ltr, t, tc } from "../i18n";
import type { Category } from "../types";
import { PrivateAmountInput, useMoney } from "../ui/privacy";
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
      <button type="button" aria-label={t("Less")} onClick={() => step(false)}>
        <Minus size={14} />
      </button>
      <button type="button" aria-label={tc("amount", "More")} onClick={() => step(true)}>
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

/** One of an editor's figures: a line of its list (`.editor-figures`). `live`: read out as it changes, being what a change is made for. */
export function Line({ label, title, className, live, children }: { label: string; title?: string; className?: string; live?: boolean; children: ReactNode }) {
  return (
    <div className={className} aria-live={live ? "polite" : undefined} aria-atomic={live}>
      <dt title={title}>{label}</dt>
      <dd>{children}</dd>
    </div>
  );
}

/** A figure going from one amount to another: the old one quiet, an arrow, the new one in bold. Alone while it's the same. */
export function Change({ from, to }: { from: string; to: string }) {
  return (
    <>
      {from !== to && (
        <>
          <span className="from">{from}</span> <ArrowRight size={12} aria-hidden />{" "}
        </>
      )}
      <b>{to}</b>
    </>
  );
}

/** The words on a button that raises the target enough to cover `short`, for as long as it takes. */
export const coverWords = (short: Shortfall) =>
  short.from === short.month
    ? t("Cover it in {month}", { month: monthName(short.month, "short") })
    : t("Cover it, {from} to {month}", { from: monthName(short.from, "short"), month: monthName(short.month, "short") });

/** Where the category's Available ends up in the plan (its last month, if it's a later one), and the first later month it ends short (the engine's, as the category's plan says it). */
export function outcome(p: Plan, category: Category, current: string) {
  const last = p.months.filter((m) => m.month > current && rowOf(m, category.id)).at(-1);
  return { end: last && { month: last.month, available: rowOf(last, category.id)!.available }, short: p.shortfalls.find((s) => s.categoryId === category.id) };
}
type Short = ReturnType<typeof outcome>["short"];

/**
 * The later month a category ends short in, or that what's tried covers it, with the way out
 * (`children`) under it. Once it has shown, its room stays: a figure on its way to another passes
 * through amounts that run short, and what's under it doesn't jump each time.
 */
export function ShortNote({ was, now, children }: { was: Short; now: Short; children?: ReactNode }) {
  const money = useMoney();
  const box = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(0);
  useLayoutEffect(() => {
    const tall = box.current?.offsetHeight ?? 0;
    if (tall > room) setRoom(tall);
  });
  const words = now
    ? t("In {month}, Available would be {amount} short.", { month: monthName(now.month), amount: money(now.amount) })
    : was && t("That covers the shortfall in {month}.", { month: monthName(was.month) });
  return (
    <div className="editor-note-room" aria-live="polite" style={room ? { minHeight: room } : undefined}>
      {words && (
        <div ref={box} className={`editor-note ${now ? "short" : "covers"}`}>
          <span>{words}</span>
          {children}
        </div>
      )}
    </div>
  );
}

/**
 * What a change being tried does, under a plan tool's fields: `lead` (the target it changes) and the
 * category's Available at the plan's end, before and after, with the month it would end short.
 */
export function Outcome({
  category,
  current,
  before,
  plan,
  lead,
}: {
  category: Category;
  current: string;
  /** The plan before the change, and the plan shown now (with it, once it's worked out). */
  before: Plan;
  plan: Plan;
  lead?: ReactNode;
}) {
  const money = useMoney();
  const was = outcome(before, category, current);
  const now = outcome(plan, category, current);
  return (
    <>
      {(lead || now.end) && (
        <dl className="editor-figures">
          {lead}
          {was.end && now.end && (
            <Line label={t("Available at the end of {month}", { month: monthName(now.end.month, "short") })} className={now.end.available < 0 ? "negative" : undefined} live>
              <Change from={money(was.end.available)} to={money(now.end.available)} />
            </Line>
          )}
        </dl>
      )}
      <ShortNote was={was.short} now={now.short} />
    </>
  );
}
