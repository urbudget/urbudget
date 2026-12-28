import type { Month, ReportFigures } from "./shared";
import type { Contribution, Drill } from "./TransactionsDialog";

/**
 * A report's engine figures with nothing in them (reports/figures.rs `Figures`), for tests: the
 * desktop has no engine, so a test that reads a figure gives the one the engine would.
 */
export const noFigures: ReportFigures = {
  groups: {},
  netIncome: 0,
  surplusRate: null,
  surplusMonths: 0,
  bestMonth: null,
  inflow: 0,
  outflow: 0,
  netFlow: 0,
  flowMonths: 0,
  openingNetWorth: 0,
  netWorthChange: 0,
  market: 0,
  otherChange: 0,
  netWorthChangeRate: null,
  marketShare: null,
  accountsRange: [],
  biggestMover: null,
  incomeReceived: 0,
  incomeTakenOut: 0,
  biggestSource: null,
  incomeMonths: 0,
  averageMonths: 0,
  spendingPerMonth: 0,
  incomePerMonth: 0,
  surplusPerMonth: 0,
  netFlowPerMonth: 0,
  inflowPerMonth: 0,
  outflowPerMonth: 0,
  averages: { groups: {}, categories: {}, incomeSources: {}, groupsPerDay: {} },
  highestMonth: null,
  lowestMonth: null,
  spendingPerDay: null,
  categoriesWithSpending: 0,
  biggestCategory: null,
  groupsWithSpending: 0,
  biggestGroup: null,
  payeeSpending: 0,
  payeeRefunds: 0,
  topFivePayees: 0,
  averagePerTransaction: null,
  trend: null,
  calendar: { days: 0, average: null, noSpendDays: 0, biggestDay: null, weekdays: [0, 0, 0, 0, 0, 0, 0], biggestDays: [], from: null, to: null },
  changes: null,
  cashAge: { change: null, highest: null, lowest: null },
  incomeLead: "nothing",
  subcategories: {},
  folds: { groups: { parts: [], other: null }, incomeSources: { parts: [], other: null } },
};

/** A month's engine figures with nothing in them (reports/figures.rs `MonthFigures`). */
export const noMonthFigures: Pick<Month, "groups" | "netFlow" | "runningNetFlow" | "runningNetIncome" | "surplusRate" | "netWorthChange" | "otherChange"> = {
  groups: {},
  netFlow: 0,
  runningNetFlow: 0,
  runningNetIncome: 0,
  surplusRate: null,
  netWorthChange: 0,
  otherChange: 0,
};

/**
 * The engine's `reportDrill` answer for these lines (reports.rs `drill`): their total, how many
 * transactions they're of and the average, rounded half up as `Math.round` does.
 */
export function drillOf(items: Contribution[]): Drill {
  const total = items.reduce((n, c) => n + c.amount, 0);
  const transactionCount = new Set(items.map((c) => c.transactionId)).size;
  return { items, total, transactionCount, average: transactionCount ? Math.round(total / transactionCount) : null };
}
