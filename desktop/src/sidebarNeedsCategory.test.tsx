// S04 on the desktop sidebar (Search UrBudget, Request 57): an account's "need a category" mark is
// the shared read's count for that account (needsCategory.ts, attention.rs), never a count of its
// own. The budget below has a future-dated entry with no category and a transfer between budget
// accounts, which a client-side count would add; the shared read leaves both out.
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
const api = vi.hoisted(() => ({ needsCategory: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import { Sidebar, type Page } from "./Sidebar";
import type { Budget, Transaction } from "./types";

afterEach(cleanup);

const tx = (id: string, accountId: string, date: string, over: Partial<Transaction> = {}): Transaction => ({
  id, accountId, date, amount: -1000, payee: "Shop", memo: "", approved: true, status: "cleared",
  transferAccountId: null, transferStatus: null, splits: [{ categoryId: null, amount: -1000 }], ...over,
} as Transaction);
const budget: Budget = {
  schemaVersion: 2, name: "Needs", currency: "USD", assignments: [],
  accounts: [
    { id: "checking", name: "Checking", kind: "cash", openingBalance: 0, archived: false },
    { id: "savings", name: "Savings", kind: "cash", openingBalance: 0, archived: false },
  ],
  categories: [{ id: "food", name: "Groceries", group: "Everyday", target: 0 }],
  transactions: [
    tx("today", "checking", "2026-12-17"),
    tx("yesterday", "checking", "2026-12-16"),
    // Tomorrow's, and a move to Savings: not in the set.
    tx("tomorrow", "checking", "2026-12-18"),
    tx("move", "checking", "2026-12-15", { transferAccountId: "savings", payee: "Transfer" }),
  ],
};
const entry = (id: string) => ({ transactionId: id, date: "2026-12-17", accountId: "checking", budgetAccountIds: ["checking"], amount: -1000, lines: [{ ordinal: 0, lineKey: `${id}:0`, accountId: "checking", amount: -1000 }] });

it("shows each account's count from the shared Needs-a-category read, and nothing for an account the read leaves out", async () => {
  api.needsCategory.mockResolvedValue({ asOfDate: "2026-12-17", count: 2, amount: -2000, byAccount: { checking: 2 }, transactions: [entry("today"), entry("yesterday")] });
  const layout = { width: 236, expandedWidth: 236, collapsed: false, setWidth: vi.fn(), toggle: vi.fn() };
  render(
    <Sidebar
      budget={budget} budgetId="needs" balances={new Map()} page={"budget" as Page} accountId="all" layout={layout} edit={vi.fn()} transform={vi.fn()}
      onNavigate={vi.fn()} onAccount={vi.fn()} onAddAccount={vi.fn()} onEditAccount={vi.fn()} onReconcile={vi.fn()}
      onSwitchBudget={vi.fn()} onNewBudget={vi.fn()} onManageBudgets={vi.fn()}
    />,
  );
  await waitFor(() => expect(screen.getByTitle("2 need a category")).toBeTruthy());
  expect(screen.getByText(", 2 need a category")).toBeTruthy();
  // One mark in all: Savings has none, and Checking's isn't 3 or 4.
  expect(document.querySelectorAll(".needs-mark")).toHaveLength(1);
  expect(api.needsCategory).toHaveBeenCalledWith(budget, expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/), expect.anything());
});

it("shows no mark until the shared read has answered: an unknown count is never shown as none or guessed", async () => {
  let answer!: (v: unknown) => void;
  api.needsCategory.mockReturnValue(new Promise((r) => (answer = r)));
  const layout = { width: 236, expandedWidth: 236, collapsed: false, setWidth: vi.fn(), toggle: vi.fn() };
  render(
    <Sidebar
      budget={budget} budgetId="needs" balances={new Map()} page={"budget" as Page} accountId="all" layout={layout} edit={vi.fn()} transform={vi.fn()}
      onNavigate={vi.fn()} onAccount={vi.fn()} onAddAccount={vi.fn()} onEditAccount={vi.fn()} onReconcile={vi.fn()}
      onSwitchBudget={vi.fn()} onNewBudget={vi.fn()} onManageBudgets={vi.fn()}
    />,
  );
  expect(document.querySelectorAll(".needs-mark")).toHaveLength(0);
  answer({ asOfDate: "2026-12-17", count: 1, amount: -1000, byAccount: { checking: 1 }, transactions: [entry("today")] });
  await waitFor(() => expect(screen.getByTitle("1 needs a category")).toBeTruthy());
});
