import { useEffect, useRef, useState } from "react";
import { CalendarRange, ChevronDown, ChevronLeft, ChevronRight } from "lucide-react";
import { monthName } from "../format";
import { MonthInput, MonthPicker, Popover, Tabs } from "../ui";
import { t } from "../i18n";
import { fmt } from "./shared";
import { useMasked } from "../ui/privacy";
import {
  allDates,
  customPeriod,
  monthCount,
  monthsEnding,
  period as periodOf,
  periodAnchor,
  periodAt,
  periodLabel,
  stepPeriod,
  stripLabel,
  stripNote,
  type Period,
} from "./period";

type Length = "month" | "quarter" | "year" | "twelve" | "other";

/**
 * The period a report covers, on the page: its name, which opens a year of months to go to; the
 * arrows to the period before and the one after; how long a period is; and the rest (a shorter run
 * of months, all dates, a custom range) behind one button.
 */
export function PeriodBar({
  period,
  today,
  earliest,
  onChange,
}: {
  period: Period;
  /** This month. */
  today: string;
  /** The first month with anything in it. */
  earliest: string;
  onChange: (period: Period) => void;
}) {
  const anchor = periodAnchor(period, today);
  // A later period's name comes in from the end and an earlier one's from the start, as the arrows point.
  const was = useRef(period.from);
  const from = period.from < was.current ? "start" : "end";
  useEffect(() => {
    was.current = period.from;
  }, [period.from]);
  const back = stepPeriod(period, -1, today, earliest);
  const forward = stepPeriod(period, 1, today, earliest);
  const count = monthCount(period);
  const length: Length =
    period.kind === "month" || period.kind === "quarter" || period.kind === "year"
      ? period.kind
      : period.kind === "months" && count === 12
        ? "twelve"
        : "other";
  return (
    <div className="period-bar" data-tour="reports-range">
      <div className="period-step">
        {period.kind !== "all" && (
          <button className="secondary" aria-label={t("Previous period")} disabled={!back} onClick={() => back && onChange(back)}>
            <ChevronLeft size={15} />
          </button>
        )}
        {/* The month chosen: the quarter or year it is in, or the run of months ending with it, keeping the period's length. */}
        <MonthPicker
          value={anchor}
          onChange={(month) => onChange(periodAt(period, month, today))}
          text={
            <span key={periodLabel(period)} className={`period-text from-${from}`}>
              {periodLabel(period)}
            </span>
          }
          label={t("Choose period")}
          className="secondary period-name"
        />
        {period.kind !== "all" && (
          <button className="secondary" aria-label={t("Next period")} disabled={!forward} onClick={() => forward && onChange(forward)}>
            <ChevronRight size={15} />
          </button>
        )}
      </div>
      <Tabs<Length>
        label={t("Period length")}
        tabs={[
          { id: "month", label: t("Month") },
          { id: "quarter", label: t("Quarter") },
          { id: "year", label: t("Year") },
          { id: "twelve", label: t("12 months") },
        ]}
        value={length}
        onChange={(id) =>
          onChange(id === "month" || id === "quarter" || id === "year" ? periodOf(id, anchor, today) : monthsEnding(12, anchor))
        }
      />
      <MorePeriods period={period} today={today} earliest={earliest} anchor={anchor} inUse={length === "other"} onChange={onChange} />
    </div>
  );
}

/** A month as a month field gives it ("2026-11"). */
const isMonth = (value: string) => /^\d{4}-(0[1-9]|1[0-2])$/.test(value);

/** The periods that aren't a month, quarter, year or twelve months: three or six months, all dates, or a custom range. */
function MorePeriods({
  period,
  today,
  earliest,
  anchor,
  inUse,
  onChange,
}: {
  period: Period;
  today: string;
  earliest: string;
  anchor: string;
  /** The period in force is one of these. */
  inUse: boolean;
  onChange: (period: Period) => void;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [from, setFrom] = useState(period.from);
  const [to, setTo] = useState(period.to);
  const count = monthCount(period);
  const runs = period.kind === "months" && period.to === anchor;
  const label = !inUse
    ? t("More")
    : period.kind === "all"
      ? t("All dates")
      : runs && count === 3
        ? t("3 months")
        : runs && count === 6
          ? t("6 months")
          : t("Custom range");
  const choose = (next: Period) => {
    onChange(next);
    setOpen(false);
  };
  const options: { label: string; selected: boolean; make: () => Period }[] = [
    { label: t("3 months"), selected: inUse && runs && count === 3, make: () => monthsEnding(3, anchor) },
    { label: t("6 months"), selected: inUse && runs && count === 6, make: () => monthsEnding(6, anchor) },
    { label: t("All dates"), selected: period.kind === "all", make: () => allDates(earliest, today) },
  ];
  return (
    <>
      <button
        ref={button}
        className={`secondary filter-button${inUse ? " active" : ""}`}
        aria-label={`${t("More periods")}: ${label}`}
        aria-expanded={open}
        onClick={() => {
          setFrom(period.from);
          setTo(period.to);
          setOpen(!open);
        }}
      >
        <CalendarRange size={15} aria-hidden /> {label} <ChevronDown size={14} aria-hidden />
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchor={button} label={t("More periods")} className="range-popover">
        <div className="range-presets" role="listbox" aria-label={t("Presets")}>
          {options.map((o) => (
            <button key={o.label} role="option" aria-selected={o.selected} className={o.selected ? "selected" : ""} onClick={() => choose(o.make())}>
              {o.label}
            </button>
          ))}
        </div>
        <form
          className="range-custom"
          onSubmit={(e) => {
            e.preventDefault();
            if (isMonth(from) && isMonth(to)) choose(customPeriod(from, to));
          }}
        >
          <strong>{t("Custom range")}</strong>
          {/* Month fields that work on a Mac too, whose window has no month input (Request 58). */}
          <label>
            {t("From")}
            <MonthInput label={t("From")} value={from} onChange={setFrom} />
          </label>
          <label>
            {t("To")}
            <MonthInput label={t("To")} value={to} onChange={setTo} />
          </label>
          <button className="primary" disabled={!isMonth(from) || !isMonth(to)}>
            {t("Apply")}
          </button>
        </form>
      </Popover>
    </>
  );
}

/**
 * Twelve months of spending as small columns, the report's own months in colour and the rest grey.
 * A column goes to its month. Under them, how a single month compares with the one before.
 */
export function MonthStrip({
  months,
  from,
  to,
  today,
  stale = false,
  slow = false,
  label = t("Spending by Month"),
  onPick,
}: {
  months: { month: string; spending: number }[];
  /** The report's own months. */
  from: string;
  to: string;
  today: string;
  /** The columns are of the budget before an edit while new ones load: they can't be picked. */
  stale?: boolean;
  /** That has taken long enough to show: they dim. */
  slow?: boolean;
  /** What the columns are of, read out: all spending, or a group's. */
  label?: string;
  onPick: (month: string) => void;
}) {
  const top = Math.max(1, ...months.map((m) => m.spending));
  // Hidden amounts: the months stay to pick, with no column's height to compare their spending (as
  // the spending chart is concealed); the note's figure is masked and its words stay, as on the phones.
  const masked = useMasked();
  const note = stripNote(months, from, to, today, fmt);
  return (
    <div className={`month-strip${stale && slow ? " stale" : ""}`} inert={stale || undefined}>
      {/* Months run left to right in either language, as on the reports' charts. */}
      <div className="month-strip-columns" dir="ltr" role="group" aria-label={label}>
        {months.map((m) => {
          const on = m.month >= from && m.month <= to;
          return (
            <button
              key={m.month}
              className={on ? "on" : ""}
              aria-pressed={on}
              aria-label={`${monthName(m.month)}: ${fmt(m.spending)}`}
              title={`${monthName(m.month)} · ${fmt(m.spending)}`}
              onClick={() => onPick(m.month)}
            >
              <i style={{ height: masked ? 6 : Math.max(2, Math.round((Math.max(0, m.spending) / top) * 44)) }} />
              <span>{stripLabel(m.month)}</span>
            </button>
          );
        })}
      </div>
      {note && <p className="month-strip-note">{note}</p>}
    </div>
  );
}
