import { today } from "./types";
import { DateInput, MonthInput } from "./ui";
import { ordinal } from "./format";
import { getLanguage, msg, t, tn } from "./i18n";

const WEEKDAYS = [msg("Sunday"), msg("Monday"), msg("Tuesday"), msg("Wednesday"), msg("Thursday"), msg("Friday"), msg("Saturday")];

export type TargetMonthContext = {
  /** The budget month being edited. Defaults to the current month for standalone forms. */
  month?: string;
  currentMonth?: string;
};
/** Preserve imported metadata, but never carry hidden timing fields into another behavior. */
export function updateTarget(goal: Record<string, unknown>, values: Record<string, unknown>) {
  const next = { ...goal, ...values };
  const clearDates = () => { delete next.goal_target_date; delete next.goal_target_month; };
  if (values.goal_type !== undefined && values.goal_type !== goal.goal_type) {
    delete next.goal_day;
    next.goal_cadence = values.goal_type === "NEED" ? 1 : 0;
    next.goal_cadence_frequency = 1;
    if (values.goal_type !== "TBD" || goal.goal_cadence === 2) clearDates();
  }
  if (values.goal_cadence !== undefined && values.goal_cadence !== goal.goal_cadence) {
    delete next.goal_day;
    next.goal_cadence_frequency = 1;
    if (values.goal_cadence === 2 || goal.goal_cadence === 2) clearDates();
  }
  if (values.goal_day !== undefined && next.goal_cadence === 2) clearDates();
  // A plain monthly target has no due-date field, and a hidden later date would spread its amount.
  const monthly = (g: Record<string, unknown>) =>
    Number(g.goal_cadence ?? 1) === 1 && Number(g.goal_cadence_frequency ?? 1) === 1;
  if (next.goal_type === "NEED" && monthly(next) && !monthly(goal)) clearDates();
  // Its day of the month goes with it when it stops being plain monthly: the date takes over.
  if (values.goal_cadence_frequency !== undefined && next.goal_type === "NEED" && Number(next.goal_cadence ?? 1) !== 2 && !monthly(next))
    delete next.goal_day;
  return next;
}
export function TargetFields({
  goal,
  onChange,
  currentMonth = today().slice(0, 7),
  month = currentMonth,
  paymentCategory = false,
  startMonth = true,
}: {
  goal: Record<string, unknown>;
  onChange: (g: Record<string, unknown>) => void;
  paymentCategory?: boolean;
  /** Off for a change from a later month (Request 59): it starts in its From month. */
  startMonth?: boolean;
} & TargetMonthContext) {
  const change = (values: Record<string, unknown>) =>
    onChange(updateTarget(goal, values));
  const type = String(goal.goal_type ?? "NEED");
  const cadence = Number(goal.goal_cadence ?? 1);
  // Due on a day of every month: a plain monthly target. Without one it's due on the last day.
  const monthly = type === "NEED" && cadence === 1 && Number(goal.goal_cadence_frequency ?? 1) === 1;
  const day = goal.goal_day == null ? 0 : Math.min(31, Math.max(1, Number(goal.goal_day)));
  const behavior =
    type === "NEED"
      ? goal.goal_needs_whole_amount === false
        ? "refill"
        : "set"
      : type;
  return (
    <>
      <label data-form-stop="behavior">
        {t("Target behavior")}
        <select
          aria-label={t("Target behavior")}
          value={behavior}
          onChange={(e) => {
            const value = e.target.value;
            change({
              goal_type: value === "set" || value === "refill" ? "NEED" : value,
              goal_needs_whole_amount:
                value === "refill" ? false : value === "set" ? true : null,
            });
          }}
        >
          <option value="set">{t("Set aside each period")}</option>
          <option value="refill">{t("Refill up to each period")}</option>
          <option value="TB">{t("Maintain a category balance")}</option>
          <option value="TBD">{t("Reach a balance by a date")}</option>
          {type === "MF" && <option value="MF">{t("Monthly funding (imported target)")}</option>}
          {type === "DEBT" && <option value="DEBT">{t("Monthly debt payment")}</option>}
        </select>
      </label>
      {type === "NEED" && (
        <div className="form-grid">
          <label data-form-stop="repeat">
            {t("Repeats")}
            <select
              aria-label={t("Target cadence")}
              value={cadence}
              onChange={(e) => change({ goal_cadence: Number(e.target.value) })}
            >
              <option value={0}>{t("Once by a date")}</option>
              <option value={1}>{t("Monthly")}</option>
              <option value={2}>{t("Weekly")}</option>
              <option value={13}>{t("Yearly")}</option>
              {Array.from({ length: 10 }, (_, i) => (
                <option key={i} value={i + 3}>
                  {tn(i + 2, "Every {count} months", "Every {count} months")}
                </option>
              ))}
              <option value={14}>{t("Every two years")}</option>
            </select>
          </label>
          {[1, 2, 13].includes(cadence) && (
            <label>
              {t("Every (number of periods)")}
              <input
                type="number"
                aria-label={t("Target interval")}
                min={1}
                max={100}
                value={Number(goal.goal_cadence_frequency ?? 1)}
                onChange={(e) =>
                  change({ goal_cadence_frequency: Number(e.target.value) })
                }
              />
            </label>
          )}
        </div>
      )}
      {monthly && (
        <label data-form-stop="due">
          {t("Due day")}
          <select
            aria-label={t("Target due day")}
            value={day}
            onChange={(e) => change({ goal_day: Number(e.target.value) || null })}
          >
            <option value={0}>{t("Last day of the month")}</option>
            {Array.from({ length: 31 }, (_, i) => (
              <option key={i} value={i + 1}>
                {getLanguage() === "en" ? ordinal(i + 1) : String(i + 1)}
              </option>
            ))}
          </select>
          {day > 28 && <span className="help">{t("In shorter months, it's due on the last day.")}</span>}
        </label>
      )}
      {type === "NEED" && cadence === 2 ? (
        <label data-form-stop="due">
          {t("Day of week")}
          <select
            aria-label={t("Target weekday")}
            value={Number(goal.goal_day ?? 0)}
            onChange={(e) => change({ goal_day: Number(e.target.value) })}
          >
            {WEEKDAYS.map((d, i) => (
              <option key={d} value={i}>
                {t(d)}
              </option>
            ))}
          </select>
        </label>
      ) : (
        (type === "TBD" ||
          (type === "NEED" &&
            (cadence !== 1 ||
              Number(goal.goal_cadence_frequency ?? 1) > 1))) && (
          <label data-form-stop="due">
            {/* A target that repeats is due again after this; one reached by a date is due once. */}
            {type === "TBD" || cadence === 0 ? t("Due date") : t("First due date")}
            <DateInput
              label={t("Target due date")}
              required
              value={String(goal.goal_target_date ?? goal.goal_target_month ?? "")}
              onChange={(iso) => change({ goal_target_date: iso })}
            />
          </label>
        )
      )}
      {type !== "TB" && startMonth && (
        <label>
          {t("Start month")}
          {/* Not <input type=month>: the Mac's window shows it as text and rewrote it as typed (Request 58). */}
          <MonthInput
            label={t("Target start month")}
            required
            value={String(goal.goal_creation_month ?? today()).slice(0, 7)}
            onChange={(month) => month && change({ goal_creation_month: `${month}-01` })}
          />
        </label>
      )}
      {month === currentMonth && !paymentCategory && (
        // Search's Snooze a target lands here (search/routes.ts).
        <label className="checkbox-label" data-search-anchor="snooze">
          <input
            aria-label={t("Snooze target this month")}
            type="checkbox"
            checked={String(goal.goal_snoozed_at ?? "").slice(0, 7) === currentMonth}
            onChange={(e) => change({ goal_snoozed_at: e.target.checked ? `${currentMonth}-01` : null })}
          />
          {t("Snooze target this month")}
        </label>
      )}
    </>
  );
}
