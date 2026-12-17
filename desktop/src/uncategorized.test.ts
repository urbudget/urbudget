import { describe, expect, it } from "vitest";
import { uncategorizedTest } from "./uncategorized";
import type { Account, Budget, Split, Transaction } from "./types";
import fixture from "../../shared/fixtures/needs-category.json";

const account = (id: string, kind: Account["kind"] = "cash"): Account => ({ id, name: id, kind, openingBalance: 0, archived: false });
const budget = (transactions: Transaction[]): Budget => ({
  schemaVersion: 2,
  name: "Test",
  currency: "SAR",
  accounts: [account("checking"), account("savings"), account("card", "credit"), account("loan", "tracking")],
  categories: [
    { id: "food", name: "Food", group: "Everyday", target: 0 },
    { id: "ynab-none", name: "Uncategorized", group: "Internal", target: 0 },
  ],
  transactions,
  assignments: [],
});
const tx = (id: string, amount: number, splits: Partial<Split>[] = [{ categoryId: null }], more: Partial<Transaction> = {}): Transaction => ({
  id,
  date: "2026-10-15",
  accountId: "checking",
  payee: id,
  memo: "",
  amount,
  status: "cleared",
  splits: splits.map((s) => ({ categoryId: null, amount, ...s })),
  transferAccountId: null,
  transferStatus: null,
  ...more,
});
const NOW = "2026-10-20";

describe("spending that needs a category", () => {
  it("flags money leaving the budget with no category, and only that", () => {
    const needs = uncategorizedTest(budget([]), NOW);
    expect(needs(tx("lunch", -5000))).toBe(true);
    expect(needs(tx("on the card", -5000, [{ categoryId: null }], { accountId: "card" }))).toBe(true);
    // Income with no category is money for Unassigned.
    expect(needs(tx("salary", 500000))).toBe(false);
    expect(needs(tx("groceries", -5000, [{ categoryId: "food" }]))).toBe(false);
    // Not yet entered: scheduled.
    expect(needs(tx("later", -5000, [{ categoryId: null }], { date: "2026-11-01" }))).toBe(false);
    // YNAB's own Uncategorized category is no category.
    expect(needs(tx("imported", -5000, [{ categoryId: "ynab-none" }]))).toBe(true);
  });

  it("leaves spending taken from Unassigned on purpose alone", () => {
    const needs = uncategorizedTest(budget([]), NOW);
    expect(needs(tx("chosen here", -5000, [{ categoryId: null, unassigned: true }]))).toBe(false);
    // From YNAB: categorized to its Ready to Assign (the record names it), or left uncategorized there.
    expect(needs(tx("ynab rta", -5000, [{ categoryId: null, unassigned: true }]))).toBe(false);
    expect(needs({ ...tx("ynab none", -5000), source: { category_id: null } } as Transaction)).toBe(true);
  });

  it("asks only for transfers that move money out of the budget", () => {
    const needs = uncategorizedTest(budget([]), NOW);
    expect(needs(tx("to savings", -5000, [], { transferAccountId: "savings" }))).toBe(false);
    expect(needs(tx("loan payment", -5000, [{ categoryId: null }], { transferAccountId: "loan" }))).toBe(true);
    // The same payment recorded in the loan account: seen from the budget it's still money out.
    expect(needs(tx("loan payment, other side", 5000, [{ categoryId: null }], { accountId: "loan", transferAccountId: "checking" }))).toBe(true);
    expect(needs(tx("loan paid out", 5000, [{ categoryId: null }], { transferAccountId: "loan" }))).toBe(false);
  });

  it("tests one line of a split", () => {
    const needs = uncategorizedTest(budget([]), NOW);
    const t = tx("split", -8000, [
      { categoryId: "food", amount: -5000 },
      { categoryId: null, amount: -3000 },
    ]);
    expect(needs(t)).toBe(true);
    expect(needs(t, t.splits[0])).toBe(false);
    expect(needs(t, t.splits[1])).toBe(true);
  });

  it("never asks for one for a starting balance, as the engine doesn't", () => {
    const needs = uncategorizedTest(budget([]), NOW);
    const opening = tx("Starting Balance", -5000, [{ categoryId: null }], { accountId: "card", startingBalance: true });
    expect(needs(opening)).toBe(false);
    expect(needs({ ...opening, payee: "Card opening" })).toBe(true);
  });
  // How many, and by account: the engine's set (attention.rs tests it_counts_them_by_the_budget_account_they_spend
  // and a_tracking_side_split_counts_once_for_every_account_it_spends_with_no_category).
});

/**
 * The engine's one set (shared/fixtures/needs-category.json, attention.rs): every count is its
 * answer, and the row label's rule marks exactly its transactions. The first seven cases are the
 * search review's measured ones (S04).
 */
describe("the engine's Needs-a-category set", () => {
  it.each(fixture.cases.map((c) => [c.name, c] as const))("%s: the row label marks exactly its transactions", (_name, c) => {
    const budget = c.budget as unknown as Budget;
    const needs = uncategorizedTest(budget, fixture.asOfDate);
    const marked = budget.transactions.filter((t) => needs(t)).map((t) => t.id).sort();
    expect(marked).toEqual(c.read.transactions.map((t) => t.transactionId).sort());
    // Each line it lists is one the rule marks, and no other.
    for (const t of budget.transactions) {
      const lines = c.read.transactions.find((e) => e.transactionId === t.id)?.lines.map((l) => l.ordinal) ?? [];
      expect(t.splits.flatMap((s, i) => (needs(t, s) ? [i] : []))).toEqual(lines);
    }
  });
  it("counts the seven measured cases as the review expects", () => {
    expect(fixture.cases.slice(0, 7).map((c) => c.read.count)).toEqual([0, 0, 1, 1, 0, 1, 0]);
  });
});
