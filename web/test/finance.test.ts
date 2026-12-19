import { expect, it } from "vitest";
import { readFileSync, readdirSync } from "node:fs";
// @ts-expect-error The static calculators ship as plain browser modules.
import { project } from "../public/assets/finance-math.js";

const fi = { spend: 48000, income: 12000, withdraw: 4, rate: 3, inflation: 3, years: 25, start: 0, add: 3000 };
const fixed = { apr: 0, term: 1, rate: 0 };

it("ties the HTML presets to finite projections and two chart series", () => {
  const tools = new Set<string>();
  for (const folder of readdirSync("public/tools", { withFileTypes: true })) {
    if (!folder.isDirectory()) continue;
    const html = readFileSync("public/tools/" + folder.name + "/index.html", "utf8");
    const type = html.match(/data-finance="(\w+)"/)?.[1];
    if (!type) continue;
    tools.add(type);
    const inputs = [...html.matchAll(/<input [^>]*id="(\w+)" data-min="([^"]+)" data-max="([^"]+)" value="([^"]+)"/g)];
    const values = Object.fromEntries(inputs.map(([, key, min, max, value]) => {
      expect(+value).toBeGreaterThanOrEqual(+min);
      expect(+value).toBeLessThanOrEqual(+max);
      return [key, +value];
    }));
    const result = project(type, values);
    expect(result.stats).toHaveLength(4);
    expect(result.stats.every(Number.isFinite)).toBe(true);
    expect(result.series.length).toBeGreaterThan(1);
    expect(result.series.every((row: number[], i: number) =>
      row.length === 3 && row.every(Number.isFinite) && (!i || row[0] > result.series[i - 1][0]))).toBe(true);
    expect(html.match(/data-stat\d/g)).toHaveLength(4);
  }
  expect(tools.size).toBe(12);
});

it("uses real returns, subtracts outside income and distinguishes Coast from contributions", () => {
  expect(project("fire", fi).stats).toEqual([36000, 900000, 900000, 0]);
  expect(project("fire", { ...fi, income: 50000 }).main).toBe(0);
  expect(project("coast", { ...fi, inflation: 0 }).main).toBeCloseTo(429845.01);
  expect(project("coast", fi).stats[1]).toBe(0);
});

it("compounds the effective yield and deducts fees before each deposit", () => {
  const investment = { start: 10000, add: 0, rate: 6, years: 1 };
  expect(project("compound", investment).main).toBeCloseTo(10600);
  expect(project("fees", { ...investment, fee: 1 }).main).toBeCloseTo(106);
  expect(project("compound", { ...investment, rate: 0, add: 100 }).main).toBe(11200);
  expect(project("fees", { ...investment, fee: 0, add: 200 }).main).toBe(0);
});

it("counts only full withdrawals and handles a fully funded cash reserve", () => {
  const v = { start: 15000, rate: 0, years: 2, cost: 2400, income: 900 };
  expect(project("runway", v).main).toBe("10 months");
  expect(project("runway", { ...v, start: 15500 }).main).toBe("10 months");
  expect(project("runway", { ...v, income: 2400 }).main).toBe("At least 24 months");
  expect(project("emergency", { ...v, months: 3, add: 0 }).stats[1]).toBe(0);
  expect(project("emergency", { start: 1500, cost: 2000, months: 3, add: 375 }).series.at(-1)).toEqual([12, 6000, 6000]);
});

it("keeps cash outlay equal when the loan is paid off, including partial final payments", () => {
  const v = { ...fixed, extra: 127, principal: 1200 };
  expect(project("prepay", v).stats).toEqual([1524, 1524, 100, 0]);
  const early = project("prepay", { ...v, apr: 6 });
  expect(early.main).toBeCloseTo(early.stats[3]);
  expect(early.stats[3]).toBeGreaterThan(0);
  expect(project("prepay", { ...v, extra: 0, apr: 5, rate: 7 }).main).toBeCloseTo(0);
});

it("treats principal as equity, accounts for closing costs once and allows negative equity", () => {
  const home = { ...fixed, price: 1200, down: 0, close: 0, sell: 0, rise: 0, rent: 0, rentRise: 0, ongoing: 0, years: 1 };
  expect(project("rent", home).main).toBe(0);
  const transaction = project("rent", { ...home, close: 2, sell: 5 });
  expect(transaction.series[0]).toEqual([0, 24, -60]);
  expect(transaction.main).toBeCloseTo(84);
  expect(project("rent", { ...home, down: 100, rent: 10, years: 2 }).stats[1]).toBe(1440);
});

it("keeps gross, net and inflation-adjusted amounts separate", () => {
  expect(project("dividends", { start: 50000, yieldRate: 4, tax: 15, rise: 0, years: 1 }).main).toBeCloseTo(141.67);
  expect(project("salary", { start: 60000, raise: 5, inflation: 3, years: 1 }).stats[2]).toBeCloseTo(61165.05);
  expect(project("inflation", { start: 1000, inflation: 10, years: 1 }).stats[2]).toBeCloseTo(909.09);
});

it("does not count debt repayment twice or let balances go below zero", () => {
  const worth = project("worth", { cash: 100, investments: 0, property: 0, other: 0, card: 200, debt: 0, loan: 0, pay: 50, add: 10, years: 1 });
  expect(worth.main).toBe(-100);
  expect(worth.stats).toEqual([100, 200, 220, 0]);
});
