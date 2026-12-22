// Snoozing a target for a month (crates/urbudget-core/src/snooze.rs): it asks for nothing that
// month, then goes on as it was. One action and one look wherever a month's target is shown: the
// Budget page's target card and a category's menu save it at once, with Undo; the Budget calendar
// and a category's plan keep it among the changes not applied yet.
import { MoonStar, Sun } from "lucide-react";
import type { ReactNode } from "react";
import type { CategorySummary } from "./CategoryRow";
import { monthName } from "./format";
import { t } from "./i18n";

/** The engine's action: snoozes a category's target for a month (this one or a later one), or ends that. */
export const snoozeTarget = (categoryId: string, month: string, snoozed: boolean) => ({ type: "snoozeTarget", categoryId, month, snoozed });

/** A month's row as far as its snooze goes. A linked loan's is its plan's optional extra. */
type SnoozeRow = Pick<CategorySummary, "snooze" | "snoozedUntil" | "effectiveTarget" | "status">;

/** Snooze, or End snooze while it's on. */
export function SnoozeButton({ on, label, onClick, className = "secondary" }: { on: boolean; label?: string; onClick: () => void; className?: string }) {
  return (
    // Search's Snooze a target lands here (search/routes.ts).
    <button type="button" className={`${className} snooze-button`} data-search-anchor="snooze" title={on ? undefined : t("It asks for nothing that month, then goes on as it was.")} onClick={onClick}>
      {on ? <Sun size={14} aria-hidden /> : <MoonStar size={14} aria-hidden />} {on ? t("End snooze") : (label ?? t("Snooze"))}
    </button>
  );
}

/** That it's snoozed, and until when. */
export function snoozedWords(row: SnoozeRow): string {
  if (!row.snoozedUntil) return t("Snoozed");
  const month = monthName(row.snoozedUntil);
  return row.effectiveTarget ? t("Extra payment snoozed until {month}", { month }) : t("Snoozed until {month}", { month });
}

/** What a snoozed month still asks for: what's scheduled, and a loan's minimum payment, aren't snoozed with the target. */
const snoozedDetail = (row: SnoozeRow) =>
  row.effectiveTarget ? t("Only the minimum payment is asked for until then.")
    : row.status === "underfunded" ? t("Only what's scheduled still needs money.") : t("The target asks for nothing until then.");

/** That the month is snoozed and until when, with the way out of it (`children`) beside it. */
export function SnoozeNote({ row, children }: { row: SnoozeRow; children?: ReactNode }) {
  if (!row.snoozedUntil) return null;
  return (
    <div className="snooze-note" role="status">
      <span className="snooze-mark" aria-hidden>
        <MoonStar size={16} />
      </span>
      <span className="snooze-words">
        <strong>{snoozedWords(row)}</strong>
        <span>{snoozedDetail(row)}</span>
      </span>
      {children}
    </div>
  );
}
