import { useMemo } from "react";
import { api } from "./bridge";
import type { Step } from "./steps";
import { today, type Budget } from "./types";
import { DateInput, MonthInput, usePageData } from "./ui";
import { ordinal } from "./format";
import { getLanguage, msg, t, tn } from "./i18n";
import type { Phrase } from "./guideState";

const WEEKDAYS = [msg("Sunday"), msg("Monday"), msg("Tuesday"), msg("Wednesday"), msg("Thursday"), msg("Friday"), msg("Saturday")];

export type TargetMonthContext = {
  /** The budget month being edited. Defaults to the current month for standalone forms. */
  month?: string;
  currentMonth?: string;
};
/** A target editor's behaviours: "set" (set aside) and "refill" are a NEED; "MF" and "DEBT" an imported or loan-made target keeps. */
export type Behaviour = "set" | "refill" | "TB" | "TBD" | "MF" | "DEBT";
/**
 * A target editor's fields (target_changes/form.rs `Fields`): what the person sees and changes.
 * The engine builds the goal they save; the editors never write goal JSON themselves.
 */
export type TargetFieldValues = {
  behaviour: Behaviour;
  /** `goal_cadence`: 0 once by a date, 1 monthly, 2 weekly, 3–12 every 2–11 months, 13 yearly, 14 every two years. */
  cadence: number;
  /** Every how many months, weeks or years; null as a field left blank (1). */
  interval: number | null;
  /** A weekly target's day, 0 Sunday to 6 Saturday. */
  weekday: number;
  /** A plain monthly target's day of the month, 1–31; 0 for the last day. */
  monthDay: number;
  /** The date it's due by (once, or first), `YYYY-MM-DD`. */
  due?: string;
  /** The month the category's own target starts, `YYYY-MM`. */
  start?: string;
};
/**
 * What a target editor sends when it saves or previews (form.rs `Form`): its fields as they are and
 * as they opened, the amount, the month shown, the change's month (null for the category's own
 * target), whether it's a new change, and the snooze switch where the form has one.
 */
export type TargetForm = {
  fields: TargetFieldValues;
  opened?: TargetFieldValues;
  amount: number;
  month: string;
  from: string | null;
  newChange: boolean;
  snoozed?: boolean;
};

/**
 * The version a target editor edits, for the engine's `targetFields` read: the category's own target
 * shown in `month` (no `from`), the change from `from`, a new change from `from` copying the target
 * in force in `month` (`newChange`), or a new category's new target (`newCategory`, no category yet).
 */
export type OpeningRequest = { categoryId?: string; month: string; from?: string | null; newChange?: boolean; newCategory?: boolean };
/**
 * What an editor opens on (form.rs `opening_read`): the version's fields as the engine reads its
 * goal, its amount, and the snooze switch as it opens (the version is snoozed in `month`); and
 * around them (form/editor.rs) the From a new change opens on, why the `from` asked for can't be a
 * new change's, the version's kind in a word or two, and the changes after `month`.
 */
export type TargetOpening = {
  fields: TargetFieldValues;
  amount: number;
  snoozed: boolean;
  defaultFrom: string;
  fromRefusal?: Phrase;
  kindWords: string;
  ahead: { from: string; amount: number }[];
};

/** The engine answered at once, as tests have it (testSetup.ts); null for the engine through the bridge. */
let standIn: ((b: Budget, request: OpeningRequest) => TargetOpening) | null = null;
export function standInTargetFields(fn: typeof standIn) {
  standIn = fn;
}
export const paramsOf = (r: OpeningRequest) => r.newCategory || !r.categoryId
  ? { month: r.month, ...(r.from ? { from: r.from } : {}), newCategory: true }
  : { categoryId: r.categoryId, month: r.month, ...(r.from ? { from: r.from } : {}), ...(r.newChange ? { newChange: true } : {}) };

/** The fields a target editor opens on for `request`, the engine's (`targetFields`); with `steps`, on
 * the budget they would make. */
export const targetOpening = async (budget: Budget, request: OpeningRequest, signal?: AbortSignal, steps?: Step[]): Promise<TargetOpening> =>
  standIn ? standIn(budget, request) : api.engineRead<TargetOpening>(budget, "targetFields", paramsOf(request), signal, steps);

/**
 * targetOpening as an editor reads it as it opens: undefined until the engine's answer for this
 * budget is in, with the read's error and a way to try again.
 */
export function useTargetOpening(budget: Budget, request: OpeningRequest | null) {
  const now = standIn;
  const scope = request && paramsOf(request);
  const key = scope && JSON.stringify(scope);
  const page = usePageData<TargetOpening>("targetFields", scope, request && !now ? (signal) => targetOpening(budget, request, signal) : null, [budget]);
  const standing = useMemo(() => (request && now ? now(budget, request) : undefined), [now, budget, key]); // eslint-disable-line react-hooks/exhaustive-deps
  return { opening: standing ?? (page.current ? page.data : undefined), error: request && !now ? page.error : undefined, reload: page.reload };
}

/**
 * The kind of `categoryId`'s target in effect in `month`, in a word or two as the engine names it
 * ("Set aside", "Refill up to", "Balance target", "Loan payment target", "Monthly funding"), or
 * undefined until it's read. The last one read stays while the budget's next revision is read.
 */
export function useTargetKind(budget: Budget, categoryId: string | null, month: string): string | undefined {
  const now = standIn;
  // The version in effect in the month, as a new change from it would copy it.
  const request: OpeningRequest | null = categoryId ? { categoryId, month, from: month, newChange: true } : null;
  const page = usePageData<TargetOpening>("targetFields", request && paramsOf(request), request && !now ? (signal) => targetOpening(budget, request, signal) : null, [budget]);
  return request && now ? now(budget, request).kindWords : request ? page.data?.kindWords : undefined;
}

export function TargetFields({
  fields,
  opened,
  onChange,
  snoozed,
  onSnooze,
  currentMonth = today().slice(0, 7),
  month = currentMonth,
  paymentCategory = false,
  startMonth = true,
}: {
  fields: TargetFieldValues;
  /** The fields as the editor opened: an imported kind stays on offer. */
  opened: TargetFieldValues;
  onChange: (f: TargetFieldValues) => void;
  /** The snooze switch, shown in the current month for a target that isn't a card's. */
  snoozed: boolean;
  onSnooze: (on: boolean) => void;
  paymentCategory?: boolean;
  /** Off for a change from a later month (Request 59): it starts in its From month. */
  startMonth?: boolean;
} & TargetMonthContext) {
  const change = (values: Partial<TargetFieldValues>) => onChange({ ...fields, ...values });
  const need = fields.behaviour === "set" || fields.behaviour === "refill";
  const { cadence } = fields;
  const every = fields.interval ?? 1;
  // Due on a day of every month: a plain monthly target. Without one it's due on the last day.
  const monthly = need && cadence === 1 && every === 1;
  return (
    <>
      <label data-form-stop="behavior">
        {t("Target behavior")}
        <select
          aria-label={t("Target behavior")}
          value={fields.behaviour}
          onChange={(e) => {
            const behaviour = e.target.value as Behaviour;
            const toNeed = behaviour === "set" || behaviour === "refill";
            // Another kind starts its timing afresh: monthly, as a new target opens.
            change(toNeed === need ? { behaviour } : { behaviour, cadence: 1, interval: 1, monthDay: 0 });
          }}
        >
          <option value="set">{t("Set aside each period")}</option>
          <option value="refill">{t("Refill up to each period")}</option>
          <option value="TB">{t("Maintain a category balance")}</option>
          <option value="TBD">{t("Reach a balance by a date")}</option>
          {(opened.behaviour === "MF" || fields.behaviour === "MF") && <option value="MF">{t("Monthly funding (imported target)")}</option>}
          {(opened.behaviour === "DEBT" || fields.behaviour === "DEBT") && <option value="DEBT">{t("Monthly debt payment")}</option>}
        </select>
      </label>
      {need && (
        <div className="form-grid">
          <label data-form-stop="repeat">
            {t("Repeats")}
            <select
              aria-label={t("Target cadence")}
              value={cadence}
              onChange={(e) => change({ cadence: Number(e.target.value), interval: 1, monthDay: 0 })}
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
                value={fields.interval ?? ""}
                onChange={(e) => change({ interval: e.target.value === "" ? null : Number(e.target.value) })}
              />
            </label>
          )}
        </div>
      )}
      {monthly && (
        <label data-form-stop="due">
          {t("Due day")}
          <select aria-label={t("Target due day")} value={fields.monthDay} onChange={(e) => change({ monthDay: Number(e.target.value) })}>
            <option value={0}>{t("Last day of the month")}</option>
            {Array.from({ length: 31 }, (_, i) => (
              <option key={i} value={i + 1}>
                {getLanguage() === "en" ? ordinal(i + 1) : String(i + 1)}
              </option>
            ))}
          </select>
          {fields.monthDay > 28 && <span className="help">{t("In shorter months, it's due on the last day.")}</span>}
        </label>
      )}
      {need && cadence === 2 ? (
        <label data-form-stop="due">
          {t("Day of week")}
          <select aria-label={t("Target weekday")} value={fields.weekday} onChange={(e) => change({ weekday: Number(e.target.value) })}>
            {WEEKDAYS.map((d, i) => (
              <option key={d} value={i}>
                {t(d)}
              </option>
            ))}
          </select>
        </label>
      ) : (
        (fields.behaviour === "TBD" || (need && !monthly)) && (
          <label data-form-stop="due">
            {/* A target that repeats is due again after this; one reached by a date is due once. */}
            {fields.behaviour === "TBD" || cadence === 0 ? t("Due date") : t("First due date")}
            <DateInput label={t("Target due date")} required value={fields.due ?? ""} onChange={(iso) => change({ due: iso })} />
          </label>
        )
      )}
      {fields.behaviour !== "TB" && startMonth && (
        <label>
          {t("Start month")}
          {/* Not <input type=month>: the Mac's window shows it as text and rewrote it as typed (Request 58). */}
          <MonthInput label={t("Target start month")} required value={fields.start ?? ""} onChange={(m) => m && change({ start: m })} />
        </label>
      )}
      {month === currentMonth && !paymentCategory && (
        // Search's Snooze a target lands here (search/routes.ts).
        <label className="checkbox-label" data-search-anchor="snooze">
          <input aria-label={t("Snooze target this month")} type="checkbox" checked={snoozed} onChange={(e) => onSnooze(e.target.checked)} />
          {t("Snooze target this month")}
        </label>
      )}
    </>
  );
}
