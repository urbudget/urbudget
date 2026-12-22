// The engine's forecast (reports.rs `Forecast`, with figures.rs `ForecastFigures` beside it) as
// tests stand it in: what a test gives, and otherwise a forecast of `balances` with nothing known
// or assumed ahead, so their balance stays what it is today. A test that shows figures gives the
// engine's own: its line, lowest day, Coming up.
import { today } from "../types";
import type { Ahead, ForecastData } from "./Forecast";

/** What the engine assumes ahead (ahead.rs `Ahead`): nothing, with `over` changed. */
export const assumed = (over: Partial<Ahead> = {}): Ahead => ({
  everyday: 0, suggested: 0, everydaySource: "none", everydayTyped: false, historyMonths: 0, historySpending: 0, covered: 0, income: 0,
  incomeMonthly: 0, incomeSource: "none", payday: null, paydayTyped: false, wholeBudget: true, planned: [], change: [], ...over,
});

export function engineForecast(over: Partial<ForecastData> = {}): ForecastData {
  const balances = over.balances ?? {};
  const opening = over.opening ?? Object.values(balances).reduce((n, b) => n + b, 0);
  const line = over.line ?? [opening];
  return {
    balances, events: [], ahead: assumed(), dueNow: [], accountCount: Object.keys(balances).length, opening, knownIn: 0, knownOut: 0, known: line, line,
    lowest: { date: today(), balance: opening }, end: line[line.length - 1], monthEnds: [], comingUp: [], ...over,
  };
}
