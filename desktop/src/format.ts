// Number, currency and date display for the open budget. Formatting is hand-rolled
// (not Intl per call) because tables format thousands of amounts.
import { today } from "./types";
import { getLanguage, ltr, monthNames, stripIsolates, t } from "./i18n";
import { amountsHidden, MASK } from "./privacy";
export type NumberFormat = {
  decimal: "." | ",";
  group: "," | "." | " " | "'" | "";
  /** Where displayed amounts show the currency symbol, or whether it is hidden. */
  symbol: "before" | "after" | "none";
};
export type DateFormat = "iso" | "dmy" | "mdy" | "dmmmy";
export const defaultNumberFormat: NumberFormat = { decimal: ".", group: ",", symbol: "after" };
export const dateFormats: Record<DateFormat, string> = {
  iso: "2026-10-15",
  dmy: "15/10/2026",
  mdy: "10/15/2026",
  dmmmy: "15 Oct 2026",
};
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const symbols = new Map<string, string>();
// Match investment_stats::NO_DECIMALS. All budget values are still stored in hundredths.
const wholeCurrencies = new Set([
  "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW",
  "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF",
]);
export const usesWholeUnits = (currency: string | null) => currency !== null && wholeCurrencies.has(currency);

/** The short symbol for an ISO currency code, e.g. "$" for USD; the code when there is none. */
export function currencySymbol(code: string) {
  let symbol = symbols.get(code);
  if (symbol === undefined) {
    try {
      symbol =
        new Intl.NumberFormat("en", { style: "currency", currency: code, currencyDisplay: "narrowSymbol" })
          .formatToParts(0)
          .find((p) => p.type === "currency")?.value ?? code;
    } catch {
      symbol = code;
    }
    symbols.set(code, symbol);
  }
  return symbol;
}
/** A file's size as people read it ("2.1 MB"). */
export function fileSize(bytes: number) {
  const mb = bytes >= 1_000_000;
  return new Intl.NumberFormat(document.documentElement.lang || undefined, {
    style: "unit", unit: mb ? "megabyte" : "kilobyte", maximumFractionDigits: 1,
  }).format(bytes / (mb ? 1_000_000 : 1_000));
}
/** Where a currency's symbol goes unless the budget says otherwise: before a sign ($1.00, €1.00), after a code (1.00 SAR). */
export const defaultSymbol = (code: string): NumberFormat["symbol"] =>
  currencySymbol(code) === code ? "after" : "before";
/** The budget's number format, with the settings it leaves out at their defaults for `currency`. */
export const numberFormatFor = (currency: string, saved?: Partial<NumberFormat>): NumberFormat => ({
  ...defaultNumberFormat,
  symbol: defaultSymbol(currency),
  ...saved,
});
/** ISO 4217 codes the runtime knows, for currency pickers. */
export const currencyCodes = (): string[] => {
  try {
    return (Intl as unknown as { supportedValuesOf(k: string): string[] }).supportedValuesOf("currency");
  } catch {
    return ["AED", "EUR", "GBP", "SAR", "USD"];
  }
};

let active = {
  currency: "SAR",
  number: defaultNumberFormat,
  date: "iso" as DateFormat,
};
/**
 * Applies the open budget's display settings. Returns a key that changes when they do,
 * so the app can re-render memoized rows.
 */
export function configureFormat(b: {
  currency: string;
  numberFormat?: Partial<NumberFormat>;
  dateFormat?: DateFormat;
}) {
  active = {
    currency: b.currency,
    number: numberFormatFor(b.currency, b.numberFormat),
    date: b.dateFormat && b.dateFormat in dateFormats ? b.dateFormat : "iso",
  };
  return `${active.currency}|${active.number.decimal}${active.number.group}${active.number.symbol}|${active.date}`;
}
export const activeFormat = () => active;

export const grouped = (whole: number, group: string) => {
  const s = String(whole);
  if (!group || s.length < 4) return s;
  let out = "";
  for (let i = 0; i < s.length; i++) {
    if (i && (s.length - i) % 3 === 0) out += group;
    out += s[i];
  }
  return out;
};
/**
 * Minor units (cents) in the budget's number format and currency placement. Never shows "-0.00".
 * `symbol: false` omits currency. Overrides format previews or another currency without changing
 * the open budget's settings; a null currency means the source currency is unknown.
 *
 * While amounts are hidden (privacy.ts) this is the mask, "•••", for every value: text for people
 * only. Anything kept, searched, sent, measured against or put in a field to edit uses
 * `exactMoney` (or `exact: true`), and a component under a reveal uses `useMoney()` (ui/privacy.tsx).
 */
export function money(value: number, options?: {
  symbol?: boolean;
  currency?: string | null;
  numberFormat?: Partial<NumberFormat>;
  /** The real figure whatever the privacy setting: exports, stored text, search, previews of a format. */
  exact?: boolean;
}) {
  if (!options?.exact && amountsHidden()) return MASK;
  const { decimal, group, symbol } = options?.numberFormat ? { ...active.number, ...options.numberFormat } : active.number;
  const currency = options?.currency === undefined ? active.currency : options.currency;
  const cents = Math.round(Math.abs(value));
  const fraction = cents % 100;
  const suffix = fraction === 0 && usesWholeUnits(currency) ? "" : decimal + String(fraction).padStart(2, "0");
  const text = `${value < 0 && cents ? "-" : ""}${grouped(Math.floor(cents / 100), group)}${suffix}`;
  // In Arabic an amount keeps its left-to-right order: "-1,234.56 SAR", never "SAR 1,234.56-".
  if (options?.symbol === false || symbol === "none" || currency === null) return ltr(text);
  const sign = currencySymbol(currency);
  const prefix = sign === currency ? `${sign} ` : sign;
  return ltr(
    symbol === "before"
      ? text.startsWith("-")
        ? `-${prefix}${text.slice(1)}`
        : `${prefix}${text}`
      : `${text} ${sign}`,
  );
}
/** `money` with a "+" before a gain; while amounts are hidden, just the mask (the sign is hidden too). */
export const plusMoney = (value: number, options?: Parameters<typeof money>[1]) => {
  const text = money(value, options);
  return value > 0 && text !== MASK ? ltr(`+${text}`) : text;
};
/** `money` with the real figure even while amounts are hidden: for text that's kept, searched or sent, never just shown. */
export const exactMoney = (value: number, options?: Omit<NonNullable<Parameters<typeof money>[1]>, "exact">) =>
  money(value, { ...options, exact: true });
/** "2026-10-15" in the budget's date format (whatever the app's language), kept left to right. */
export function formatDate(iso: string) {
  const [y, m, d] = iso.split("-");
  if (!d) return iso;
  switch (active.date) {
    case "dmy":
      return ltr(`${d}/${m}/${y}`);
    case "mdy":
      return ltr(`${m}/${d}/${y}`);
    case "dmmmy":
      return ltr(`${Number(d)} ${MONTHS[Number(m) - 1]} ${y}`);
    default:
      return ltr(iso);
  }
}
/**
 * "2026-10" as a month field writes it in the budget's date format (whatever the app's language),
 * kept left to right: "2026-10", "10/2026" (dates day first or month first alike), or "Oct 2026".
 */
export function formatMonth(month: string) {
  const [y, m] = month.split("-");
  if (!m) return month;
  switch (active.date) {
    case "dmy":
    case "mdy":
      return ltr(`${m}/${y}`);
    case "dmmmy":
      return ltr(`${MONTHS[Number(m) - 1]} ${y}`);
    default:
      return ltr(`${y}-${m}`);
  }
}
const pad2 = (n: number) => String(n).padStart(2, "0");
const isoOf = (y: number, m: number, d: number) => {
  // A four-digit year: 202 or 20271 is one still being typed, or a mistake.
  if (!(y >= 1000 && y <= 9999)) return null;
  const date = new Date(y, m - 1, d, 12);
  // Reject dates that roll over (31 Feb).
  if (date.getFullYear() !== y || date.getMonth() !== m - 1 || date.getDate() !== d) return null;
  return `${y}-${pad2(m)}-${pad2(d)}`;
};
/** Moves an ISO date by days or months (months clamp to the end of a shorter month). */
export function shiftDate(iso: string, days: number, months = 0) {
  const [y, m, d] = iso.split("-").map(Number);
  const date = new Date(y, m - 1 + months, 1, 12);
  date.setDate(Math.min(d, new Date(date.getFullYear(), date.getMonth() + 1, 0).getDate()) + days);
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}
const ENGLISH_MONTHS = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
/**
 * A month's number (1 to 12) from its name in the app's language or in English, 0 when it isn't
 * one: the whole name or its start ("oct", "okt.", "janv"), and the forms a date gives it
 * ("października", "октября"). What date and month fields read (parseDate, parseMonth).
 */
export function monthOfName(word: string): number {
  const normal = (w: string) => w.toLowerCase().replace(/\.$/, "").replace(/[أإآ]/g, "ا");
  const name = normal(word);
  if (!name) return 0;
  const lists = [monthNames() ?? [], ENGLISH_MONTHS];
  const find = (test: (full: string) => boolean) => {
    for (const list of lists) {
      const i = list.findIndex((x) => test(normal(x)));
      if (i >= 0) return i + 1;
    }
    return 0;
  };
  const shared = (full: string) => {
    let n = 0;
    while (n < full.length && full[n] === name[n]) n++;
    return n;
  };
  return (
    find((full) => full === name) ||
    find((full) => name.length >= 3 && full.startsWith(name)) ||
    find((full) => full.length >= 3 && name.startsWith(full) && name.length - full.length <= 2) ||
    find((full) => shared(full) >= 3 && shared(full) >= full.length - 1 && name.length - shared(full) <= 2)
  );
}
/**
 * A typed date to ISO, read in the budget's date format: "15/10/2026", "15/10", "15 Oct",
 * "Oct 15 26", "2026-10-15", "2026年10月15日", "today", "yesterday", "tomorrow", with month names
 * and the word for today in the app's language too ("15. Okt", "15 de octubre", "heute"), as
 * the field's hint suggests them. Missing years come from `base`; a year has four digits or two
 * ("27" is 2027), so one still being typed ("15/10/202") isn't a date yet. Day and month the other
 * way round count when only that reading is a date ("15/10" with months first). Returns null when
 * it isn't a date.
 */
export function parseDate(text: string, base: string, format: DateFormat = active.date): string | null {
  const s = stripIsolates(text).trim().toLowerCase();
  if (!s) return null;
  if (s === "today" || s === "t" || s === t("Today").toLowerCase()) return today();
  if (s === "yesterday" || s === "y") return shiftDate(new Date().toLocaleDateString("en-CA"), -1);
  if (s === "tomorrow") return shiftDate(new Date().toLocaleDateString("en-CA"), 1);
  const baseYear = Number(base.slice(0, 4)) || new Date().getFullYear();
  const year = (y: string | undefined) => (!y ? baseYear : y.length === 2 ? 2000 + Number(y) : y.length === 4 ? Number(y) : NaN);
  let m = s.match(/^(\d{4})-(\d{1,2})-(\d{1,2})$/);
  if (m) return isoOf(Number(m[1]), Number(m[2]), Number(m[3]));
  // With the marks Japanese, Chinese and Korean write: "2026年10月15日", "10月15日", "2026년 10월 15일".
  m = s.match(/^(?:(\d{4})\s*[年년]\s*)?(\d{1,2})\s*[月월]\s*(\d{1,2})\s*[日일]?$/);
  if (m) return isoOf(year(m[1]), Number(m[2]), Number(m[3]));
  // A day and a month's name either way round, then perhaps a year: "15 Oct", "15. Okt",
  // "15 oct. 2026", "Oct 15, 2026", "15 de octubre de 2026".
  const spaced = s.replace(/(\d\.?)(?=\p{L})/gu, "$1 ").replace(/(\p{L}\.?)(?=\d)/gu, "$1 ");
  const words = spaced.split(/[\s,]+/).filter((w) => w && w !== "de" && w !== "del");
  if (words.length >= 2 && words.length <= 3 && /\p{L}/u.test(words[0] + words[1])) {
    const [a, b, y] = words;
    const [day, name] = /^\d/.test(a) ? [a, b] : [b, a];
    const month = monthOfName(name);
    if (!month || !/^\d{1,2}\.?$/.test(day) || (y !== undefined && !/^\d+$/.test(y))) return null;
    return isoOf(year(y), month, parseInt(day, 10));
  }
  const parts = s.split(/[\/.\-\s]+/).filter(Boolean);
  if (parts.length < 2 || parts.length > 3 || parts.some((p) => !/^\d+$/.test(p))) return null;
  if (parts[0].length === 4) return isoOf(Number(parts[0]), Number(parts[1]), Number(parts[2] ?? 1));
  const [a, b2, y] = parts.map((p, i) => (i < 2 ? Number(p) : p)) as [number, number, string | undefined];
  const [month, day] = format === "mdy" ? [a, b2] : [b2, a];
  return isoOf(year(y), month, day) ?? (day <= 12 ? isoOf(year(y), day, month) : null);
}
/** "2026-10" to "October 2026" (or "Oct 2026"). */
export const monthName = (month: string, style: "long" | "short" = "long") => {
  const names = monthNames();
  if (names) {
    const name = names[Number(month.slice(5, 7)) - 1];
    const year = month.slice(0, 4);
    const lang = getLanguage();
    if (lang === "ja" || lang === "zh-Hans" || lang === "zh-Hant") return `${year}年${name}`;
    if (lang === "ko") return `${year}년 ${name}`;
    return `${name} ${year}`;
  }
  return new Date(`${month}-02T12:00:00`).toLocaleDateString("en-GB", {
    month: style,
    year: "numeric",
  });
};
/** "2026-10" to "October". */
export const monthOnly = (month: string) =>
  monthNames()?.[Number(month.slice(5, 7)) - 1] ??
  new Date(`${month}-02T12:00:00`).toLocaleDateString("en-GB", { month: "long" });
/** 1 to "1st", 22 to "22nd", 13 to "13th". */
export const ordinal = (n: number) =>
  `${n}${n % 100 >= 11 && n % 100 <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th")}`;
/** "2026-10-01" as a deadline in a sentence: "October 1st" when dates go month first, else "1 October". */
export const deadline = (iso: string) => {
  const day = Number(iso.slice(8, 10));
  const month = monthOnly(iso.slice(0, 7));
  const lang = getLanguage();
  if (lang === "ja" || lang === "zh-Hans" || lang === "zh-Hant") return `${month}${day}日`;
  if (lang === "ko") return `${month} ${day}일`;
  if (lang === "de") return `${day}. ${month}`;
  if (lang === "es" || lang === "pt-BR") return `${day} de ${month}`;
  // Arabic and French write the day first whatever the budget's date order.
  return active.date === "mdy" && !monthNames() ? `${month} ${ordinal(day)}` : `${day} ${month}`;
};
export const shiftMonth =(month: string, delta: number) => {
  const d = new Date(`${month}-02T12:00:00`);
  d.setMonth(d.getMonth() + delta);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
};
/** A share as a whole percent ("63%"), a sliver as "<1%"; signed for a rate of return ("+5.4%"). */
export const percent = (share: number, signed = false) => {
  if (signed) {
    const tenths = Math.round(share * 1000) / 10;
    return `${tenths > 0 ? "+" : ""}${tenths.toFixed(1)}%`;
  }
  const whole = Math.round(share * 100);
  return share > 0 && whole === 0 ? "<1%" : `${whole}%`;
};
/** CSS class for a signed amount. Kept while amounts are hidden: the mask hides the figure, not
 * its status (the owner's decision of 18 Dec, tracker P-mask-colour). */
export const tone = (value: number) => (value < 0 ? "negative" : value > 0 ? "positive" : "zero");
/** A thrown value as a sentence for people: no "Error:" prefix (an engine's code comes apart from
 * its message: engineCall.ts). Nothing for a change declined at its review (EditReview's
 * `ReviewDeclined`): not an error, and its own message already says it wasn't saved and offers Try
 * again (A6-F29). */
export const errorText = (e: unknown) =>
  e instanceof Error && e.name === "ReviewDeclined" ? "" : String(e instanceof Error ? e.message : e).replace(/^(Error: )+/, "");

/**
 * Minor units as someone would type them into a field being edited: "-1234.50", or "-1234,50"
 * in a budget whose decimal mark is a comma. No grouping, so evaluateAmount reads it back as the
 * same amount whatever the budget's format.
 */
export const editableAmount = (cents: number) => editableDecimal((cents / 100).toFixed(2));

/** Engine forms also supply money as decimal strings. Keep blank fields and genuine fractions intact. */
export const editableDecimal = (plain: string) => {
  const amount = usesWholeUnits(active.currency) ? plain.replace(/\.00$/, "") : plain;
  return amount.replace(".", active.number.decimal);
};

/** The register's flow entry: a plain +amount in Outflow or -amount in Inflow moves to the other field. */
export function flowAmountChange(field: "outflow" | "inflow", text: string): {
  values: { outflow?: string; inflow?: string };
  focus?: "outflow" | "inflow";
} {
  const other = field === "outflow" ? "inflow" : "outflow";
  const sign = field === "outflow" ? /^\+/ : /^[-−]/;
  if (sign.test(text) && /^[\d\s.,']*$/.test(text.slice(1)))
    return { values: { [field]: "", [other]: text.slice(1) }, focus: other };
  return { values: text ? { [field]: text, [other]: "" } : { [field]: "" } };
}

/**
 * Evaluates an amount a person typed, in cents: "1,234.50", "12 + 3.5", "(10+5)*2", "-20".
 * Literals keep at most two decimals; only multiplication and division round.
 */
export function evaluateAmount(text: string, decimal: "." | "," = active.number.decimal): number {
  const s = stripIsolates(text).trim().replace(/[\u00a0\u202f]/g, " ");
  if (!s) return 0;
  const group = decimal === active.number.decimal ? active.number.group : decimal === "." ? "," : ".";
  // Keep separators inside each literal until its grouping has been checked.
  // Removing all commas up front would turn a pasted "12,50" into 1250.
  const tokens = s.match(/[\d.,']+(?: +[\d.,']+)*|[^\s]/g) ?? [];
  let i = 0;
  const fail = () => {
    const message = t("Enter an amount like 12.50, or math like 10+2.50.");
    throw new Error(decimal === "," ? message.replace(/\.(?=50)/g, ",") : message);
  };
  // Values are cents as floats: + and - stay exact; * and / rescale.
  const primary = (): number => {
    const t = tokens[i++];
    if (t === "-") return -primary();
    if (t === "+") return primary();
    if (t === "(") {
      const v = sum();
      if (tokens[i++] !== ")") fail();
      return v;
    }
    if (!t) fail();
    const parts = t.split(decimal);
    const [integer, fraction = ""] = parts;
    if (parts.length > 2 || (!integer && !fraction) || !/^\d{0,2}$/.test(fraction)) fail();
    const groups = group ? integer.split(group) : [integer];
    if (groups.length > 1 && (!/^\d{1,3}$/.test(groups[0]) || groups.slice(1).some((g) => !/^\d{3}$/.test(g)))) fail();
    const whole = groups.join("");
    if (!/^\d*$/.test(whole)) fail();
    return Number(whole || "0") * 100 + Number(fraction.padEnd(2, "0"));
  };
  const product = (): number => {
    let v = primary();
    while (tokens[i] === "*" || tokens[i] === "/") {
      const op = tokens[i++];
      const r = primary();
      if (op === "/" && r === 0) fail();
      v = op === "*" ? (v * r) / 100 : (v / r) * 100;
    }
    return v;
  };
  const sum = (): number => {
    let v = product();
    while (tokens[i] === "+" || tokens[i] === "-") v = tokens[i++] === "+" ? v + product() : v - product();
    return v;
  };
  const value = sum();
  if (i !== tokens.length || !Number.isFinite(value)) fail();
  const cents = Math.sign(value) * Math.round(Math.abs(value));
  if (!Number.isSafeInteger(cents) || Math.abs(cents) > 1_000_000_000_000)
    throw new Error(t("Amount is too large."));
  return cents === 0 ? 0 : cents;
}
