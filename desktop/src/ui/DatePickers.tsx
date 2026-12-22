import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { CalendarDays, ChevronDown, ChevronLeft, ChevronRight } from "lucide-react";
import { Popover } from "./Popover";
import { DateInput } from "./DateInput";
import { MonthInput } from "./MonthInput";
import { formatDate, monthName } from "../format";
import { getDirection, monthNames, msg, t } from "../i18n";

const SHORT = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const pad = (n: number) => String(n).padStart(2, "0");
const iso = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const thisMonth = () => iso(new Date()).slice(0, 7);

/**
 * Month chooser: a calendar button opening a year of months. With `text`, the button shows it
 * with a down arrow instead.
 */
export function MonthPicker({
  value,
  onChange,
  label = t("Choose month"),
  text,
  className,
}: {
  value: string;
  onChange: (month: string) => void;
  label?: string;
  text?: ReactNode;
  /** The button's own class, in place of the one its kind has. */
  className?: string;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [year, setYear] = useState(Number(value.slice(0, 4)));
  return (
    <>
      <button
        ref={button}
        className={className ?? (text ? "month-button" : "icon-button")}
        aria-label={label}
        title={text ? undefined : label}
        aria-expanded={open}
        onClick={() => {
          setYear(Number(value.slice(0, 4)));
          setOpen(!open);
        }}
      >
        {text ? (
          <>
            {text} <ChevronDown size={18} aria-hidden />
          </>
        ) : (
          <CalendarDays size={15} />
        )}
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchor={button} label={label} className="month-grid">
        <MonthGrid
          value={value}
          year={year}
          setYear={setYear}
          onPick={(month) => {
            onChange(month);
            setOpen(false);
          }}
        />
      </Popover>
    </>
  );
}

/**
 * A year of months to pick from, with the year's arrows and This month: the inside of
 * MonthPicker's popover, and of MonthInput's (Request 58).
 */
export function MonthGrid({
  value,
  year,
  setYear,
  onPick,
}: {
  value: string;
  year: number;
  setYear: (year: number) => void;
  onPick: (month: string) => void;
}) {
  const current = thisMonth();
  // The arrow keys move between months as a calendar's move between days, into the next or last
  // year past either end (Request 65: they did nothing, so only Tab went from month to month).
  const body = useRef<HTMLDivElement>(null);
  const focusAfterYear = useRef<number | null>(null);
  useEffect(() => {
    if (focusAfterYear.current === null) return;
    body.current?.querySelectorAll("button")[focusAfterYear.current]?.focus();
    focusAfterYear.current = null;
  }, [year]);
  const keys = (e: KeyboardEvent<HTMLDivElement>) => {
    const months = [...e.currentTarget.querySelectorAll("button")];
    const at = months.indexOf(document.activeElement as HTMLButtonElement);
    // Right to left the months run leftwards, so the left arrow is the next one.
    const rtl = getDirection() === "rtl";
    const step = ({ ArrowLeft: rtl ? 1 : -1, ArrowRight: rtl ? -1 : 1, ArrowUp: -3, ArrowDown: 3 } as Record<string, number>)[e.key];
    if (at < 0 || !step) return;
    e.preventDefault();
    const next = at + step;
    if (next >= 0 && next < 12) return months[next].focus();
    focusAfterYear.current = (next + 12) % 12;
    setYear(year + (next < 0 ? -1 : 1));
  };
  return (
    <>
      <div className="month-grid-head">
        <button type="button" className="icon-button" aria-label={t("Previous year")} onClick={() => setYear(year - 1)}>
          <ChevronLeft size={15} />
        </button>
        <strong>{year}</strong>
        <button type="button" className="icon-button" aria-label={t("Next year")} onClick={() => setYear(year + 1)}>
          <ChevronRight size={15} />
        </button>
      </div>
      <div className="month-grid-body" ref={body} onKeyDown={keys}>
        {(monthNames() ?? SHORT).map((name, i) => {
          const month = `${year}-${pad(i + 1)}`;
          return (
            <button
              type="button"
              key={month}
              className={`${month === value ? "selected" : ""}${month === current ? " today" : ""}`}
              aria-pressed={month === value}
              // The chosen month takes focus; with none (an empty field), this month does, as the
              // date field's calendar focuses today, rather than the previous year's arrow.
              data-autofocus={month === (value || current) || undefined}
              onClick={() => onPick(month)}
            >
              {name}
            </button>
          );
        })}
      </div>
      <button type="button" className="link-button" onClick={() => onPick(current)}>
        {t("This month")}
      </button>
    </>
  );
}

export type RangePreset =
  | "thisMonth"
  | "lastMonth"
  | "last3"
  | "last6"
  | "last12"
  | "ytd"
  | "lastYear"
  | "all"
  | "custom";
/** `from`/`to` are inclusive dates ("YYYY-MM-DD") or months ("YYYY-MM"); "" means unbounded. */
export type DateRange = { preset: RangePreset; from: string; to: string };
/** English labels, to show with `t(presetLabels[preset])`. */
export const presetLabels: Record<RangePreset, string> = {
  thisMonth: msg("This month"),
  lastMonth: msg("Last month"),
  last3: msg("Last 3 months"),
  last6: msg("Last 6 months"),
  last12: msg("Last 12 months"),
  ytd: msg("Year to date"),
  lastYear: msg("Last year"),
  all: msg("All dates"),
  custom: msg("Custom range"),
};

/** The dates a preset covers, at day or month granularity, relative to `today`: the engine's
 * `date_presets` (search::query::presets), which the phones ask, read here as the window renders
 * and checked against it (engineParity.test.ts). "All dates" by month runs through this month. */
export function rangeFor(
  preset: Exclude<RangePreset, "custom">,
  granularity: "day" | "month" = "day",
  today = new Date(),
  earliest = "",
): DateRange {
  const y = today.getFullYear(),
    m = today.getMonth();
  const start = (months: number) => new Date(y, m - months, 1);
  const end = (months: number) => new Date(y, m - months + 1, 0);
  const [from, to] = {
    thisMonth: [start(0), end(0)],
    lastMonth: [start(1), end(1)],
    last3: [start(2), end(0)],
    last6: [start(5), end(0)],
    last12: [start(11), end(0)],
    ytd: [new Date(y, 0, 1), end(0)],
    lastYear: [new Date(y - 1, 0, 1), new Date(y - 1, 11, 31)],
    all: [null, end(0)],
  }[preset];
  const cut = (d: string) => (granularity === "month" ? d.slice(0, 7) : d);
  return {
    preset,
    from: from ? cut(iso(from)) : cut(earliest),
    to: preset === "all" && granularity === "day" ? "" : cut(iso(to!)),
  };
}

/** A range in words: its preset's name, or its two ends. */
export const describeRange = (r: DateRange, granularity: "day" | "month") => {
  if (r.preset !== "custom") return t(presetLabels[r.preset]);
  const show = (v: string) => (!v ? "…" : granularity === "month" ? monthName(v, "short") : formatDate(v));
  return `${show(r.from)} – ${show(r.to)}`;
};

/** A button showing the range, opening presets and a custom from/to. */
export function DateRangePicker({
  value,
  onChange,
  granularity = "day",
  earliest = "",
  label = t("Date range"),
}: {
  value: DateRange;
  onChange: (range: DateRange) => void;
  granularity?: "day" | "month";
  /** First date (or month) with data, used by "All dates". */
  earliest?: string;
  label?: string;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [from, setFrom] = useState(value.from);
  const [to, setTo] = useState(value.to);
  return (
    <>
      <button
        ref={button}
        className="secondary range-button"
        aria-label={`${label}: ${describeRange(value, granularity)}`}
        aria-expanded={open}
        onClick={() => {
          setFrom(value.from);
          setTo(value.to);
          setOpen(!open);
        }}
      >
        <CalendarDays size={15} /> {describeRange(value, granularity)}
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchor={button} label={label} className="range-popover">
        <div className="range-presets" role="listbox" aria-label={t("Presets")}>
          {(Object.keys(presetLabels) as RangePreset[])
            .filter((p) => p !== "custom")
            .map((p) => (
              <button
                key={p}
                role="option"
                aria-selected={value.preset === p}
                className={value.preset === p ? "selected" : ""}
                data-autofocus={value.preset === p || undefined}
                onClick={() => {
                  onChange(rangeFor(p as Exclude<RangePreset, "custom">, granularity, new Date(), earliest));
                  setOpen(false);
                }}
              >
                {t(presetLabels[p])}
              </button>
            ))}
        </div>
        <form
          className="range-custom"
          onSubmit={(e) => {
            e.preventDefault();
            const [a, b] = from && to && from > to ? [to, from] : [from, to];
            onChange({ preset: "custom", from: a, to: b });
            setOpen(false);
          }}
        >
          <strong>{t("Custom range")}</strong>
          <label>
            {t("From")}
            {/* Not <input type=month>: the Mac's window shows it as text and rewrote it as typed (Request 58). */}
            {granularity === "day" ? <DateInput label={t("From")} value={from} onChange={setFrom} /> : <MonthInput label={t("From")} value={from} onChange={setFrom} />}
          </label>
          <label>
            {t("To")}
            {granularity === "day" ? <DateInput label={t("To")} value={to} onChange={setTo} /> : <MonthInput label={t("To")} value={to} onChange={setTo} />}
          </label>
          <button className="primary">{t("Apply")}</button>
        </form>
      </Popover>
    </>
  );
}
