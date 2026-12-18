import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { CalendarDays } from "lucide-react";
import { Popover } from "./Popover";
import { MonthGrid } from "./DatePickers";
import { monthName } from "../format";
import { monthNames, stripIsolates, t } from "../i18n";

const ENGLISH = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const pad = (n: number) => String(n).padStart(2, "0");
const thisMonth = () => new Date().toLocaleDateString("en-CA").slice(0, 7);
const of = (year: number, month: number) =>
  year >= 1000 && year <= 9999 && month >= 1 && month <= 12 ? `${year}-${pad(month)}` : null;

/** A month ("YYYY-MM") moved by `months` either way. */
export function shiftMonth(month: string, months: number): string {
  const n = Number(month.slice(0, 4)) * 12 + Number(month.slice(5, 7)) - 1 + months;
  return `${Math.floor(n / 12)}-${pad((n % 12) + 1)}`;
}

/**
 * A typed month as "YYYY-MM", or null: "2027-01", "2027/1", "1/2027", "01-27", "Jan 2027",
 * "january" (in `base`'s year), the month names of the app's language, and what the field shows
 * ("January 2027", "2027年1月", "2027년 1월"). Request 58.
 */
export function parseMonth(text: string, base: string): string | null {
  const s = stripIsolates(text).trim().toLowerCase();
  if (!s) return null;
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
    const name = rawName.replace(/\.$/, "");
    const year = !rawYear ? baseYear : rawYear.length === 2 ? 2000 + Number(rawYear) : Number(rawYear);
    const named = (names: readonly string[]) =>
      names.findIndex((x) => {
        const full = x.toLowerCase().replace(/\.$/, "");
        return full === name || (name.length >= 3 && full.startsWith(name));
      }) + 1;
    const month = named(monthNames() ?? []) || named(ENGLISH);
    if (month) return of(year, month);
  }
  return null;
}

/**
 * A month field that works in every window: the Mac's has no month input, so `<input type=month>`
 * is plain text there and saving each keystroke rewrote it under the cursor (Request 58). Type a
 * month (see parseMonth), use ↑/↓ for a month either way and Page Up/Down for a year, or open a
 * year of months (the button, or Alt+↓). `value` is "YYYY-MM", or "" for none.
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
  const shown = (month: string) => (month ? stripIsolates(monthName(month)) : "");
  const [text, setText] = useState(shown(value));
  const [editing, setEditing] = useState(false);
  const [invalid, setInvalid] = useState(false);
  const [open, setOpen] = useState(false);
  const valid = /^\d{4}-\d{2}$/.test(value);
  const base = valid ? value : thisMonth();
  const [year, setYear] = useState(Number(base.slice(0, 4)));
  useEffect(() => {
    if (!editing && !invalid) setText(shown(value));
  }, [value, editing, invalid]);
  const mark = (bad: boolean) => {
    setInvalid(bad);
    input.current?.setCustomValidity(bad ? t("Enter a valid month.") : "");
  };
  const pick = (month: string) => {
    onChange(month);
    setText(shown(month));
    mark(false);
    setOpen(false);
    input.current?.focus();
  };
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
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
    }
  };
  return (
    <div className={`date-input month-input${invalid ? " invalid" : ""}`} ref={box}>
      <input
        ref={input}
        aria-label={label}
        aria-invalid={invalid || undefined}
        required={required}
        placeholder={placeholder ?? "YYYY-MM"}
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
          e.preventDefault();
          e.currentTarget.select();
        }}
        onChange={(e) => {
          // The text stays as typed; each complete month counts straight away, so Enter in a form
          // saves what's shown.
          setText(e.target.value);
          const month = parseMonth(e.target.value, base);
          const empty = !e.target.value.trim();
          mark((!empty && !month) || (empty && !!required));
          if (month) onChange(month);
          else if (empty && !required) onChange("");
        }}
        onBlur={() => {
          setEditing(false);
          if (!invalid || (!text.trim() && required)) {
            mark(false);
            setText(shown(value));
          }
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
