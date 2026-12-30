import type { Portfolio } from "../types";
import type { BalanceSheet, SheetLine } from "./balanceSheet";
import { portfolio } from "./portfolio.fixture";

// The engine's balance sheet (the `balanceSheet` read) for the investing budget of
// portfolio.fixture.ts over September to November 2026: Broker spread over the kinds it holds, its
// cash, its accrued income and what its balance moved since its prices, with no record of what it
// held at the start; Pension's funds, from nothing in October; Idle fund, which nothing fills, whole.

const line = (accountId: string, section: string, part: SheetLine["part"], start: number | null, end: number, key = accountId): SheetLine => ({
  key,
  accountId,
  section,
  part,
  asOf: part === "whole" || part === "margin" ? null : accountId === "pension" ? "2026-11-10" : "2026-11-17",
  start,
  end,
});
const kind = (accountId: string, section: string, start: number | null, end: number) => line(accountId, section, "kind", start, end, `${accountId}:kind:${section}`);
const part = (accountId: string, section: string, which: "cash" | "accrued" | "rest" | "margin", start: number | null, end: number) =>
  line(accountId, section, which, start, end, `${accountId}:${which}`);

/** The holdings each section lists in place of its accounts' lines of a kind, as the engine names them by `group`. */
export const heldOf = (p: Portfolio) => {
  const sections = ["Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs"];
  const held: Record<string, string[]> = {};
  for (const h of p.holdings) (held[sections.includes(h.group) ? h.group : "Other investments"] ??= []).push(h.key);
  return held;
};

/** As the engine answers; `p` is the portfolio it comes with, `held` what a range that ends this month lists. */
export const balanceSheet = (p: Portfolio | null = portfolio(), held: Record<string, string[]> = {}): BalanceSheet => ({
  from: "2026-09",
  to: "2026-11",
  assets: [
    line("checking", "cash", "whole", 500_000, 520_000),
    kind("broker", "Stocks", null, 400_000),
    kind("broker", "Funds", null, 200_000),
    kind("broker", "Bonds", null, 250_000),
    kind("broker", "Other investments", null, 25_000),
    part("broker", "brokerCash", "cash", null, 100_000),
    part("broker", "accruedIncome", "accrued", null, 5_000),
    part("broker", "Other investments", "rest", null, 20_000),
    kind("pension", "Funds", 0, 210_000),
    line("idle", "Other investments", "whole", 50_000, 50_000),
    line("house", "property", "whole", 3_000_000, 3_000_000),
  ],
  debts: [line("card", "creditCards", "whole", 20_000, 30_000)],
  apart: [],
  sections: {
    assets: [
      { section: "cash", start: 500_000, end: 520_000 },
      { section: "brokerCash", start: null, end: 100_000 },
      { section: "Stocks", start: null, end: 400_000 },
      { section: "Funds", start: null, end: 410_000 },
      { section: "Bonds", start: null, end: 250_000 },
      { section: "Other investments", start: null, end: 95_000 },
      { section: "accruedIncome", start: null, end: 5_000 },
      { section: "property", start: 3_000_000, end: 3_000_000 },
    ],
    debts: [{ section: "creditCards", start: 20_000, end: 30_000 }],
  },
  byAccount: [
    { accountId: "checking", start: 500_000, end: 520_000, change: 20_000 },
    { accountId: "broker", start: 900_000, end: 1_000_000, change: 100_000 },
    { accountId: "pension", start: 0, end: 210_000, change: 210_000 },
    { accountId: "idle", start: 50_000, end: 50_000, change: 0 },
    { accountId: "house", start: 3_000_000, end: 3_000_000, change: 0 },
  ],
  totals: {
    assets: { start: 4_450_000, end: 4_780_000 },
    debts: { start: 20_000, end: 30_000 },
    netWorth: { start: 4_430_000, end: 4_750_000 },
  },
  startUnknown: ["broker"],
  unsplit: [],
  mixed: [],
  stocksAndFunds: null,
  crossed: false,
  cash: { liquid: 620_000, budget: 520_000, broker: 100_000, other: 0, showBroker: true, covered: null },
  investments: {
    start: 900_000,
    put: 240_000,
    gain: 70_000,
    end: 1_210_000,
    firstTracked: [{ accountId: "pension", joined: "2026-10-05" }],
    balances: 310_000,
    difference: 0,
  },
  held,
  portfolio: p,
});

/** The same where no account here has holdings: every account is one line. */
export const wholeBalanceSheet = (): BalanceSheet => ({
  ...balanceSheet(null),
  assets: [
    line("checking", "cash", "whole", 500_000, 520_000),
    line("broker", "Other investments", "whole", 900_000, 1_000_000),
    line("pension", "Other investments", "whole", 0, 210_000),
    line("idle", "Other investments", "whole", 50_000, 50_000),
    line("house", "property", "whole", 3_000_000, 3_000_000),
  ],
  sections: {
    assets: [
      { section: "cash", start: 500_000, end: 520_000 },
      { section: "Other investments", start: 950_000, end: 1_260_000 },
      { section: "property", start: 3_000_000, end: 3_000_000 },
    ],
    debts: [{ section: "creditCards", start: 20_000, end: 30_000 }],
  },
  startUnknown: [],
  cash: { liquid: 520_000, budget: 520_000, broker: 0, other: 0, showBroker: false, covered: null },
  investments: null,
});
