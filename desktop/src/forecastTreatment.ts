import { money } from "./format";
import { t } from "./i18n";

/** "everyday" or "setAside"; absent is Automatic. */
export type Treatment = "everyday" | "setAside";
/** A choice in the editor: Automatic or one of the two. */
export type TreatmentChoice = "automatic" | Treatment;

/** How the Forecast counts a category's target (forecast_treatment.rs `Read`). */
export type ForecastTreatment = {
  categoryId: string;
  /** A choice applies to this target (the one being edited, when it differs). */
  eligible: boolean;
  shape?: "plain" | "monthly" | "weekly";
  monthly: number;
  automatic?: Treatment;
  automaticReason?: "savingsGroup" | "spendingGroup" | "need";
  /** The choice saved on the category. */
  saved?: Treatment;
  effective?: Treatment;
  contribution: number;
  oneOff: number;
  /** Why the target counts for nothing whatever the choice; a saved choice then waits. */
  suppressed?: "schedule" | "loan" | "hidden";
  /** What sets everyday spending instead of targets. */
  supersededBy?: "typed" | "history";
  /** A saved choice this target can't have: saving the target removes it. */
  stale: boolean;
  /** The choices can be offered. */
  offer: boolean;
  options: { treatment: TreatmentChoice; contribution: number; suggested: number; delta: number }[];
  suggested: number;
  everyday: number;
  everydayTyped: boolean;
  historyMonths: number;
};

export const treatmentName = (treatment: Treatment) => (treatment === "everyday" ? t("Everyday spending") : t("Money set aside"));

/** What the saved choice becomes when the target is saved with `choice`: null for no change. */
export function treatmentToSave(read: ForecastTreatment | null | undefined, choice: TreatmentChoice): TreatmentChoice | null {
  if (!read) return null;
  // A choice the target can't keep goes with the old target.
  if (read.stale) return "automatic";
  // A dormant choice can only be reset.
  if (!read.offer) return read.saved && choice === "automatic" ? "automatic" : null;
  return choice === (read.saved ?? "automatic") ? null : choice;
}

/** Why Automatic counts the target as it does, then what the choice does now. */
export function treatmentHelp(read: ForecastTreatment, choice: TreatmentChoice): string {
  if (read.suppressed && read.saved) {
    const name = treatmentName(read.saved);
    if (read.suppressed === "schedule")
      return t("Kept as {choice}, but not used now: a repeating schedule in this category already counts in the Forecast.", { choice: name });
    if (read.suppressed === "loan")
      return t("Kept as {choice}, but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.", { choice: name });
    return t("Kept as {choice}, but not used now: the Forecast leaves out hidden categories.", { choice: name });
  }
  const why =
    read.automaticReason === "savingsGroup"
      ? t("Automatic counts it as money set aside, because its group is named for saving.")
      : read.automaticReason === "spendingGroup"
        ? t("Automatic counts it as everyday spending, because its group isn't named for saving.")
        : t("Automatic counts it as everyday spending.");
  if (read.supersededBy === "history")
    return `${why} ${t("Your last three months of spending set the Forecast now, so this choice doesn't change it.")}`;
  const option = read.options.find((o) => o.treatment === choice);
  if (read.supersededBy === "typed")
    return `${why} ${t("You typed everyday spending of {amount} a month on the Forecast, which it uses instead.", { amount: money(read.everyday) })}`;
  if (!option || option.delta === 0) return why;
  return `${why} ${t("Suggested everyday spending becomes {amount} a month.", { amount: money(option.suggested) })}`;
}
