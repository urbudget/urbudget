import { read } from "../bridge";
import { usePageData, warmPage, type WarmOptions } from "../ui";
import { today, type Account, type Budget, type Portfolio } from "../types";

/** The accounts something reports holdings for, in the budget's order. */
export const holdingAccounts = (budget: Pick<Budget, "accounts" | "investments">): Account[] =>
  budget.accounts.filter((a) => budget.investments?.some((held) => held.accountId === a.id));

type Filter = { from: string; to: string; accountIds: string[] };
const PORTFOLIO = "portfolio";
const keyOf = (filter: Filter) => JSON.stringify({ today: today(), filter: { from: filter.from, to: filter.to, accountIds: filter.accountIds, categoryIds: [] } });
const readPortfolio = (budget: Budget, key: string) => (signal: AbortSignal) =>
  read<Portfolio>(budget, "investments_report", JSON.parse(key), signal);

/**
 * The investments report for these months and accounts (empty for all), read from the engine as
 * the forecast reads its own figures (ui/page.tsx keeps it). What it last had for the same months
 * and accounts shows while it's read again (`current` false); another filter's never does.
 * `on` false asks for nothing.
 */
export function usePortfolio(budget: Budget, filter: Filter, on = true) {
  const key = keyOf(filter);
  const page = usePageData(PORTFOLIO, key, on ? readPortfolio(budget, key) : null, [budget]);
  return { data: page.data, current: page.current, slow: page.slow, error: page.error, retry: page.reload };
}

/** Works the investments report out ahead (the overview's card, before Reports opens). */
export const warmPortfolio = (budget: Budget, filter: Filter, options?: WarmOptions) => {
  const key = keyOf(filter);
  return warmPage(PORTFOLIO, key, readPortfolio(budget, key), [budget], options);
};
