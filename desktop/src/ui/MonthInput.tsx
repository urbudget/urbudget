import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { CalendarDays } from "lucide-react";
import { Popover } from "./Popover";
import { MonthGrid } from "./DatePickers";
import { yearTyped } from "./DateInput";
import { activeFormat, formatMonth, monthOfName, parseDate, type DateFormat } from "../format";
import { stripIsolates, t } from "../i18n";

const pad = (n: number) => String(n).padStart(2, "0");
const thisMonth = () => new Date().toLocaleDateString("en-CA").slice(0, 7);
const of = (year: number, month: number) =>
  year >= 1000 && year <= 9999 && month >= 1 && month <= 12 ? `${year}-${pad(month)}` : null;
/** What an empty month field shows, in the budget's date format (as DateInput's do). */
const placeholders: Record<DateFormat, string> = { iso: "YYYY-MM", dmy: "MM/YYYY", mdy: "MM/YYYY", dmmmy: "Mon YYYY" };

/** A month ("YYYY-MM") moved by `months` either way. */
export function shiftMonth(month: string, months: number): string {
  const n = Number(month.slice(0, 4)) * 12 + Number(month.slice(5, 7)) - 1 + months;
  return `${Math.floor(n / 12)}-${pad((n % 12) + 1)}`;
}

/**
 * A typed month as "YYYY-MM", or null: "2027-01", "2027/1", "1/2027", "01-27", "Jan 2027",
 * "january" (in `base`'s year), the month names of the app's language, "January 2027", "2027年1月",
 * "2027년 1월", and a whole date in the budget's date format (`format`), whose month it takes:
 * "15/01/2027", "2027-01-15", "15 Jan 2027" (Requests 58 and 65).
 */
export function parseMonth(text: string, base: string, format: DateFormat = activeFormat().date): string | null {
  const s = stripIsolates(text).trim().toLowerCase();
  if (!s) return null;
  // A whole date, day, month and year, as the budget writes dates. Not a part of one ("15/10",
  // or "1/2" on the way to "1/2027"), and not a year still being typed ("15/01/2" isn't 2002).
  if (s.split(/[\s/.,-]+/).filter(Boolean).length === 3 && (/\d{4}/.test(s) || /(^|\D)\d{2}$/.test(s))) {
    const date = parseDate(s, base.length === 7 ? `${base}-01` : base, format);
    if (date) {
      const [y, m] = date.split("-").map(Number);
      return of(y, m);
    }
    // "15 janvier 2027": a day before a month named in the app's language.
    const day = s.match(/^(\d{1,2})\.?\s+(\p{L}.*)$/u);
    if (day && Number(day[1]) >= 1 && Number(day[1]) <= 31) return parseMonth(day[2], base, format);
  }
  if (s === t("This month").toLowerCase() || s === "this month") return thisMonth();
  const baseYear = Number(base.slice(0, 4)) || new Date().getFullYear();
  let m = s.match(/^(\d{4})\s*[-/.]\s*(\d{1,2})$/) ?? s.match(/^(\d{4})\s*[年년]\s*(\d{1,2})\s*[月월]$/);
  if (m) return of(Number(m[1]), Number(m[2]));
  m = s.match(/^(\d{1,2})\s*[-/.]\s*(\d{4}|\d{2})$/);
  if (m) return of(m[2].length === 2 ? 2000 + Number(m[2]) : Number(m[2]), Number(m[1]));
  // A name, then perhaps a year ("Jan 2027", "janvier 27", "june"), or a year, then a name.
  const word = "(\\p{L}[\\p{L}\\p{M}.]*)";
  const nameFirst = s.match(new RegExp(`^${word}\\s*,?\\s*(\\d{4}|\\d{2})?$`, "u"));
  const yearFirst = s.match(new RegExp(`^(\\d{4})\\s+${word}$`, "u"));
  const [rawName, rawYear] = nameFirst ? [nameFirst[1], nameFirst[2]] : yearFirst ? [yearFirst[2], yearFirst[1]] : [];
  if (rawName) {
    const year = !rawYear ? baseYear : rawYear.length === 2 ? 2000 + Number(rawYear) : Number(rawYear);
    const month = monthOfName(rawName);
    if (month) return of(year, month);
  }
  return null;
}

/**
 * A month field that works in every window: the Mac's has no month input, so `<input type=month>`
 * is plain text there and saving each keystroke rewrote it under the cursor (Request 58). It
 * writes the month in the budget's date format, as date fields do ("2027-01", "01/2027" or
 * "Jan 2027", Request 65). Type a month (see parseMonth), use ↑/↓ for a month either way and Page
 * Up/Down for a year, or open a year of months (the button, or Alt+↓). `value` is "YYYY-MM", or ""
 * for none.
 */
export function MonthInput({
  value,
  onChange,
  label,
  required,
  placeholder,
}: {
  value: string;
  /** Called with each complete month typed or picked, and with "" when a field that isn't required is emptied. */
  onChange: (month: string) => void;
  label: string;
  required?: boolean;
  placeholder?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const selectOnUp = useRef(false);
  // The text being typed: the month without the marks that keep it left to right in Arabic.
  const shown = (month: string) => (month ? stripIsolates(formatMonth(month)) : "");
  const [text, setText] = useState(shown(value));
  const [editing, setEditing] = useState(false);
  const [invalid, setInvalid] = useState(false);
  const [open, setOpen] = useState(false);
  const valid = /^\d{4}-\d{2}$/.test(value);
  const base = valid ? value : thisMonth();
  const [year, setYear] = useState(Number(base.slice(0, 4)));
  const previousValue = useRef(value);
  // What the month reads as now: it follows the budget's date format and the app's language too.
  const formatted = shown(value);
  useEffect(() => {
    const replaced = previousValue.current !== value;
    previousValue.current = value;
    if (replaced && invalid) {
      setInvalid(false);
      input.current?.setCustomValidity("");
      setText(formatted);
    } else if (!editing && !invalid) setText(formatted);
  }, [value, formatted, editing, invalid]);
  // A month put in by a key or the year of months is selected whole, as a click selects it, so
  // typing replaces it: the new text left the caret at its end, and "2027" typed after ↑ made
  // "01/20272027" (Request 65).
  const selectAll = useRef(false);
  useLayoutEffect(() => {
    if (!selectAll.current) return;
    selectAll.current = false;
    if (document.activeElement === input.current) input.current?.select();
  });
  // `shows` marks the field; the form is held back from saving either way.
  const mark = (bad: boolean, shows = bad) => {
    setInvalid(shows);
    input.current?.setCustomValidity(bad ? t("Enter a valid month.") : "");
  };
  const pick = (month: string) => {
    onChange(month);
    setText(shown(month));
    mark(false);
    setOpen(false);
    selectAll.current = true;
    input.current?.focus();
  };
  // A month whose year is still being typed: "01/20" on the way to "01/2027" (Request 65), "01/202",
  // "Jan 2", or a whole date's ("15/01/202"). Nothing is saved and the field isn't marked while
  // it's typed; it counts on Enter or once the field is left, as "January 2020" if that's all
  // there is, as a date field's does (DateInput's yearTyped).
  const held = (typed: string) => {
    const s = stripIsolates(typed).trim();
    if (/(^|\D)(19|20)$/.test(s) || yearTyped(s)) return true;
    const m = s.match(/\D(\d{1,3})$/);
    if (!m || /^\d{4}/.test(s) || m[1].length === 2) return false;
    const head = s.slice(0, -m[1].length).replace(/[\s\-/.,]+$/, "");
    return /^\d{1,2}$/.test(head) ? Number(head) >= 1 && Number(head) <= 12 : !!monthOfName(head);
  };
  const commit = () => {
    if (!held(text)) return null;
    const month = parseMonth(text, base);
    if (month && month !== value) onChange(month);
    mark(!month);
    return month;
  };
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      commit();
      if (input.current?.validationMessage) setInvalid(true);
    }
    if (e.altKey && e.key === "ArrowDown") {
      e.preventDefault();
      setYear(Number(base.slice(0, 4)));
      setOpen(true);
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      pick(shiftMonth(base, e.key === "ArrowUp" ? 1 : -1));
    } else if (e.key === "PageUp" || e.key === "PageDown") {
      e.preventDefault();
      pick(shiftMonth(base, e.key === "PageUp" ? 12 : -12));
    } else if (e.key === "Escape" && input.current?.validationMessage) {
      // Text that isn't a month (nothing of it was saved): Escape puts the month back, and only
      // that, so a dialog the field is in stays open (Request 65).
      e.preventDefault();
      e.stopPropagation();
      mark(false);
      setText(formatted);
      selectAll.current = true;
    }
  };
  return (
    <div className={`date-input month-input${invalid ? " invalid" : ""}`} ref={box}>
      <input
        ref={input}
        aria-label={label}
        aria-invalid={invalid || undefined}
        required={required}
        placeholder={placeholder ?? placeholders[activeFormat().date]}
        // A month isn't prose: the Mac corrected a typed "jan" to "Jan" with its dotted underline.
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
        value={text}
        title={t("Type a month (e.g. 2027-01 or Jan 2027), use ↑/↓ to change it, or Alt+↓ to pick one")}
        onFocus={(e) => {
          setEditing(true);
          e.currentTarget.select();
        }}
        // A click that brings focus selects the whole month too, so typing replaces it: the click's
        // release would otherwise drop the selection for a caret where it landed, and "2027" typed
        // into "December 2026" made "December 20202726" (Request 58, seen with real keys on a Mac).
        // A click in a field already being edited places the caret as usual.
        onMouseDown={() => {
          selectOnUp.current = document.activeElement !== input.current;
        }}
        onMouseUp={(e) => {
          if (!selectOnUp.current) return;
          selectOnUp.current = false;
          if (e.currentTarget.selectionStart !== e.currentTarget.selectionEnd) return;
          e.preventDefault();
          e.currentTarget.select();
        }}
        onChange={(e) => {
          // The text stays as typed; each complete month counts straight away, so Enter in a form
          // saves what's shown.
          setText(e.target.value);
          const month = parseMonth(e.target.value, base);
          const empty = !e.target.value.trim();
          if (held(e.target.value)) return mark(!month, false);
          // What isn't a month is marked once the field is left or Enter is pressed, not at each
          // key on the way to one ("1" before "1/2027"); a mark already shown goes as soon as it's right.
          const bad = (!empty && !month) || (empty && !!required);
          mark(bad, bad && invalid);
          if (month) onChange(month);
          else if (empty && !required) onChange("");
        }}
        onBlur={() => {
          const month = commit();
          setEditing(false);
          if (!input.current?.validationMessage || (!text.trim() && required)) {
            mark(false);
            setText(shown(month ?? value));
          } else setInvalid(true);
        }}
        onKeyDown={keys}
      />
      <button
        type="button"
        className="date-input-button"
        aria-label={t("Choose {field}", { field: label.toLowerCase() })}
        aria-expanded={open}
        tabIndex={-1}
        onMouseDown={(e) => e.preventDefault()}
        onClick={(e) => {
          e.currentTarget.focus();
          setYear(Number(base.slice(0, 4)));
          setOpen(!open);
        }}
      >
        <CalendarDays size={14} />
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchor={box} label={t("Choose {field}", { field: label.toLowerCase() })} className="month-grid">
        <MonthGrid value={valid ? value : ""} year={year} setYear={setYear} onPick={pick} />
      </Popover>
    </div>
  );
}
