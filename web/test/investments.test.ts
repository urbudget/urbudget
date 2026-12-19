import { describe, expect, it } from "vitest";
// @ts-expect-error The static site's JavaScript modules have no type declarations.
import { retirement, compareTiming } from "../public/assets/investment-math.js";
// @ts-expect-error The static site's JavaScript modules have no type declarations.
import { readNumber, checkTimeline } from "../public/assets/investments.js";

const pension = {
  age: 35, retire: 65, end: 90, savings: 50000, contribution: 500,
  before: 6, after: 4, inflation: 2.5, goal: 3000, income: 1200,
};
const timing = { amount: 12000, months: 12, years: 10, extra: 0, first: 7, later: 7, cash: 3 };

describe("retirement income in today's money", () => {
  it("matches a flat real return and the 25-year worked example", () => {
    const plan = retirement({ ...pension, age: 65, savings: 540000, after: 3, inflation: 3 });
    expect(plan.required).toBe(540000);
    expect(plan.monthly).toBe(3000);
    expect(plan.firstShortfall).toBeNull();
    expect(plan.series[0]).toEqual([65, 540000]);
    expect(plan.series.at(-1)).toEqual([90, 0]);
  });

  it("uses a ratio for real return and reports nominal savings separately", () => {
    const plan = retirement({ ...pension, age: 64, contribution: 0, before: 10, inflation: 5 });
    expect(plan.atRetirement).toBeCloseTo(55000 / 1.05, 7);
    expect(plan.nominal).toBeCloseTo(55000, 7);
  });

  it("matches two independent annuity formulas with month-end payments", () => {
    const r = (1.06 / 1.025) ** (1 / 12) - 1;
    const nestEgg = 50000 * (1 + r) ** 360 + 500 * ((1 + r) ** 360 - 1) / r;
    const p = (1.04 / 1.025) ** (1 / 12) - 1;
    const result = retirement(pension);
    expect(result.atRetirement).toBeCloseTo(nestEgg, 5);
    expect(result.monthly).toBeCloseTo(1200 + nestEgg * p / (1 - (1 + p) ** -300), 6);
    expect(retirement({ ...pension, goal: result.monthly }).firstShortfall).toBeNull();
  });

  it("records the first partially funded withdrawal and never draws negative balances", () => {
    const result = retirement({ ...pension, age: 65, savings: 3700, after: 2.5 });
    expect(result.firstShortfall).toBe(3);
    expect(result.series[1]).toEqual([66, 0]);
    expect(result.series.at(-1)).toEqual([90, 0]);
  });

  it("does not invest surplus pension income or deposit contributions after retirement", () => {
    const result = retirement({ ...pension, age: 65, after: 2.5, income: 4000 });
    expect(result.required).toBe(0);
    expect(result.firstShortfall).toBeNull();
    expect(result.series.at(-1)).toEqual([90, 50000]);
  });

  it("includes every monthly contribution and handles a negative real return", () => {
    const result = retirement({ ...pension, before: 2.5, after: -2 });
    expect(result.atRetirement).toBe(230000);
    expect(result.required).toBeGreaterThan(540000);
  });
});

describe("investing now or in stages", () => {
  it("applies the first-year return exactly once and handles a single purchase", () => {
    const result = compareTiming({ ...timing, first: -15, months: 1 });
    expect(result.lump).toBeCloseTo(12000 * 0.85 * 1.07 ** 9, 6);
    expect(result.series.every(([, a, b]: number[]) => a === b)).toBe(true);
  });

  it("keeps all waiting cash and sweeps interest into the last purchase", () => {
    const result = compareTiming({ ...timing, months: 2, years: 1, first: 0, cash: 12 });
    const value = 6000 + 6000 * 1.12 ** (1 / 12);
    expect(result.series[1][2]).toBeCloseTo(value, 7);
    expect(result.gradual).toBeCloseTo(value, 7);
    expect(result.lump).toBe(12000);
  });

  it("makes the first purchase today and the twelfth at month 11", () => {
    const result = compareTiming({ ...timing, years: 1, cash: 0 });
    const total = Array.from({ length: 12 }, (_, i) => 1000 * 1.07 ** ((12 - i) / 12))
      .reduce((a, b) => a + b, 0);
    expect(result.gradual).toBeCloseTo(total, 6);
    expect(result.lump).toBeGreaterThan(result.gradual);
    const down = compareTiming({ ...timing, first: -15 });
    expect(down.lump).toBeLessThan(down.gradual);
  });

  it("conserves money for uneven purchases and treats recurring contributions equally", () => {
    const result = compareTiming({ ...timing, first: 0, later: 0, cash: 0, months: 7, extra: 125 });
    expect(result.contributed).toBe(27000);
    expect(result.lump).toBe(result.contributed);
    expect(result.gradual).toBeCloseTo(result.contributed, 7);
    const a = compareTiming(timing);
    const b = compareTiming({ ...timing, extra: 200 });
    expect(a.lump - a.gradual).toBeCloseTo(b.lump - b.gradual, 6);
  });

  it("keeps both paths equal when market and cash rates agree throughout", () => {
    const result = compareTiming({ ...timing, months: 30, cash: 7, extra: 100 });
    for (const [, lump, gradual] of result.series) expect(lump).toBeCloseTo(gradual, 6);
  });
});

describe("calculator inputs", () => {
  it("accepts local keyboards but rejects missing, grouped and ambiguous values", () => {
    expect(readNumber("−١٢٫٥", -99, 100, false)).toBe(-12.5);
    expect(readNumber("۳,۲۵", 0, 50, false)).toBe(3.25);
    for (const raw of ["", "-", "1,200", "1.2.3", "0x10", "Infinity", "1e8", "-100", "101", "- 2"]) {
      expect(readNumber(raw, -99, 100, false)).toBeNull();
    }
    expect(readNumber("2.5", 1, 120, true)).toBeNull();
  });

  it("disallows reversed dates and purchases outside the projection", () => {
    expect(checkTimeline({ ...pension, age: 70 })[0]).toBe("retire");
    expect(checkTimeline({ ...pension, end: 65 })[0]).toBe("end");
    expect(checkTimeline({ ...timing, years: 1, months: 13 })[0]).toBe("months");
    expect(checkTimeline({ ...timing, years: 1 })).toBeNull();
  });
});
