import { activeFormat, grouped, money } from "../format";
import { ltr, monthNames } from "../i18n";
import { amountsHidden, MASK } from "../privacy";

/** Round tick values (in the data's units) covering [min, max], always including 0. */
export function niceTicks(min: number, max: number, count = 5): number[] {
  const lo = Math.min(0, min),
    hi = Math.max(0, max);
  if (lo === hi) return [0, 1];
  const raw = (hi - lo) / count;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => raw <= s) ?? 10 * power;
  const ticks: number[] = [];
  for (let v = Math.floor(lo / step) * step; v <= hi + step / 2; v += step) ticks.push(Math.round(v * 1e6) / 1e6);
  if (ticks[ticks.length - 1] < hi) ticks.push(ticks[ticks.length - 1] + step);
  return ticks;
}

/**
 * Round tick values fitted to [min, max] without reaching down to 0, for a line whose changes
 * would be flattened by an axis from zero (an account worth 1.8M that moves by 20K). Zero is
 * still included when it is near: when starting there would less than double the axis.
 */
export function spanTicks(min: number, max: number, count = 4): number[] {
  if (!(min > 0) || min === max || min < max - min) return niceTicks(min, max);
  const raw = (max - min) / count;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => raw <= s) ?? 10 * power;
  const ticks: number[] = [];
  for (let v = Math.floor(min / step) * step; v < max + step; v += step) ticks.push(Math.round(v * 1e6) / 1e6);
  return ticks;
}

/** Maps a domain onto a pixel range. */
export const linear = ([d0, d1]: [number, number], [r0, r1]: [number, number]) => (v: number) =>
  d1 === d0 ? r0 : r0 + ((v - d0) / (d1 - d0)) * (r1 - r0);

/**
 * Axis label for an amount in cents: 0, 950, 1.5K, 12K, 1.2M; the mask while amounts are hidden.
 * Rounded half away from zero, as amounts are: −1,950 is −2K, not −1.9K. For an axis, whose points
 * say their amounts in full; an amount to be read is `money`, or `shortMoney` where that has no room.
 */
export function compactMoney(cents: number) {
  if (amountsHidden()) return MASK;
  const abs = Math.abs(Math.round(cents)),
    sign = cents < 0 ? "-" : "",
    decimal = activeFormat().number.decimal;
  // In whole cents, so a half is exactly a half: 195000 / 10000 is 19.5, never 19.4999….
  const rounded = (unit: number, digits: number) => {
    const step = Math.max(1, Math.round(unit / 10 ** digits));
    return (Math.round(abs / step) * step) / unit;
  };
  const fixed = (n: number, digits: number) => n.toFixed(digits).replace(/\.0+$/, "").replace(".", decimal);
  const show = (unit: number, digits: number, suffix: string) => {
    const n = rounded(unit, digits);
    return `${n === 0 ? "" : sign}${fixed(n, digits)}${suffix}`;
  };
  // A figure that rounds up to the next unit is written in it: 999,950 is 1M, not 1000K.
  if (rounded(1e5, abs >= 1e6 ? 0 : 1) >= 1000) return show(1e8, abs >= 1e9 ? 0 : 1, "M");
  if (rounded(100, 0) >= 1000) return show(1e5, abs >= 1e6 ? 0 : 1, "K");
  return show(100, 0, "");
}

/**
 * An amount in cents where there's no room for all of it (a square, a day): in whole units, 1,261
 * for 1,261.40, up to 99,999, and from there to a tenth of a thousand or a hundredth of a million
 * (126.1K, 1.26M). Under one it's written out, never as 0. The mask while amounts are hidden.
 * What shows it says the amount in full as well, in its tooltip.
 */
export function shortMoney(cents: number) {
  if (amountsHidden()) return MASK;
  const abs = Math.abs(Math.round(cents)),
    sign = cents < 0 ? "-" : "",
    { decimal, group } = activeFormat().number;
  if (abs < 100) return abs ? money(cents, { symbol: false }) : "0";
  const whole = Math.round(abs / 100);
  if (whole < 100_000) return ltr(`${sign}${grouped(whole, group)}`);
  const scaled = (unit: number, digits: number, suffix: string) =>
    ltr(`${sign}${(Math.round((whole / unit) * 10 ** digits) / 10 ** digits).toFixed(digits).replace(/\.?0+$/, "").replace(".", decimal)}${suffix}`);
  // 999,950 and up rounds to a million, and is written as one.
  return whole < 999_950 ? scaled(1e3, 1, "K") : scaled(1e6, 2, "M");
}

/** `cents` as shortMoney writes it, or in full when that would read the same as `was`: a target raised by 0.40. */
export const shortApart = (cents: number, was: number) =>
  cents !== was && shortMoney(cents) === shortMoney(was) ? money(cents, { symbol: false }) : shortMoney(cents);

/**
 * Axis labels for amounts in cents that are `step` apart, with as many decimals as it takes to
 * tell neighbours apart: 1.8M, 1.82M, 1.84M where `compactMoney` would write 1.8M three times.
 */
export function compactMoneyBy(step: number) {
  return (cents: number) => {
    if (amountsHidden()) return MASK;
    const v = cents / 100,
      abs = Math.abs(v);
    const [unit, suffix] = abs >= 1e6 ? [1e6, "M"] : abs >= 1e3 ? [1e3, "K"] : [1, ""];
    // As many decimals as the step itself needs in this unit: 0.02M takes two, 2.5K one.
    const apart = Math.abs(step) / 100 / unit;
    const digits = [0, 1, 2].find((d) => Math.abs(apart * 10 ** d - Math.round(apart * 10 ** d)) < 1e-6 && Math.round(apart * 10 ** d) > 0) ?? 3;
    const text = (v / unit).toFixed(digits);
    return `${(digits ? text.replace(/0+$/, "").replace(/\.$/, "") : text).replace(".", activeFormat().number.decimal)}${suffix}`;
  };
}

/** "Oct" for each month; "Oct 26" when the year changes or on the first label. Arabic has no short month names. */
export function monthTick(month: string, previous?: string) {
  const name =
    monthNames()?.[Number(month.slice(5, 7)) - 1] ??
    new Date(`${month}-02T12:00:00`).toLocaleDateString("en-GB", { month: "short" });
  return !previous || previous.slice(0, 4) !== month.slice(0, 4) ? `${name} ${month.slice(2, 4)}` : name;
}

/**
 * Five steps of magnitude for a sequential colour: each positive value gets 1–5 by where it
 * falls among the others (quintiles), so a few large days don't wash everything else out.
 * Zero and below get 0 (no colour).
 */
export function heatLevels(values: number[]): (v: number) => number {
  const sorted = values.filter((v) => v > 0).sort((a, b) => a - b);
  if (!sorted.length) return () => 0;
  const at = (q: number) => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
  const cuts = [at(0.2), at(0.4), at(0.6), at(0.8)];
  return (v) => (v <= 0 ? 0 : 1 + cuts.filter((c) => v > c).length);
}

export type Box = { x: number; y: number; w: number; h: number };
/**
 * Squarified treemap: tiles with areas in proportion to their values, laid out in rows that keep
 * each tile as close to square as possible. Items must be positive, largest first.
 */
export function squarify<T extends { value: number }>(items: T[], box: Box): (T & Box)[] {
  const total = items.reduce((n, i) => n + i.value, 0);
  if (total <= 0 || box.w <= 0 || box.h <= 0) return [];
  const scale = (box.w * box.h) / total;
  const out: (T & Box)[] = [];
  let rest = { ...box };
  let row: T[] = [];
  const area = (i: T) => i.value * scale;
  const worst = (r: T[], side: number) => {
    const s = r.reduce((n, i) => n + area(i), 0);
    const max = Math.max(...r.map(area)),
      min = Math.min(...r.map(area));
    return Math.max((side * side * max) / (s * s), (s * s) / (side * side * min));
  };
  const place = (r: T[]) => {
    const s = r.reduce((n, i) => n + area(i), 0);
    if (rest.w >= rest.h) {
      const w = s / rest.h;
      let y = rest.y;
      for (const i of r) {
        const h = area(i) / w;
        out.push({ ...i, x: rest.x, y, w, h });
        y += h;
      }
      rest = { ...rest, x: rest.x + w, w: rest.w - w };
    } else {
      const h = s / rest.w;
      let x = rest.x;
      for (const i of r) {
        const w = area(i) / h;
        out.push({ ...i, x, y: rest.y, w, h });
        x += w;
      }
      rest = { ...rest, y: rest.y + h, h: rest.h - h };
    }
  };
  for (const item of items) {
    const side = Math.min(rest.w, rest.h);
    if (!row.length || worst([...row, item], side) <= worst(row, side)) row.push(item);
    else {
      place(row);
      row = [item];
    }
  }
  if (row.length) place(row);
  return out;
}
