import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { applySteps, engineRead, engineReadNow } from "./testEngine";
import type { Budget } from "./types";
import type { Transform } from "./useBudget";
import { TermDeposits } from "./TermDeposits";

vi.mock("./bridge", () => ({
  api: {},
  engineRead: (budget: Budget, method: string, params: Record<string, unknown>) => engineRead(budget, method, params),
}));

afterEach(cleanup);

const sample = {
  name: "Deposits", currency: "USD", schemaVersion: 5,
  accounts: ["Funding", "Principal", "Interest", "CD"].map((name, i) => ({
    id: name, name, kind: i === 3 ? "tracking" : "cash", accountType: i === 3 ? "termDeposit" : "checking",
    openingBalance: i === 0 ? 500_000 : 0, archived: false,
  })),
  transactions: [], categories: [], assignments: [],
} as unknown as Budget;

it("uses the shared form and returns principal and profit to the selected checking accounts", async () => {
  let budget = sample;
  const transform: Transform = async steps => {
    if (!Array.isArray(steps)) throw new Error("Expected command steps");
    budget = await applySteps(budget, steps);
  };
  const show = () => <TermDeposits budget={budget} transform={transform} accountId="CD" />;
  const view = render(show());
  fireEvent.click(await screen.findByRole("button", { name: "Open certificate" }));
  const enter = (label: string, value: string) => fireEvent.change(within(screen.getByRole("dialog")).getByLabelText(label), { target: { value } });
  const save = () => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  await screen.findByRole("dialog");
  enter("Date", "2024-09-10");
  enter("Principal", "2500");
  enter("Certificate reference", "0001");
  enter("Maturity date", "2025-09-10");
  enter("Pay into", "Principal");
  enter("Pay profit into", "Interest");
  save();
  await waitFor(() => expect(budget.transactions).toHaveLength(1));
  view.rerender(show());
  fireEvent.click(await screen.findByRole("button", { name: "Cash out" }));
  const dialog = await screen.findByRole("dialog");
  expect((within(dialog).getByLabelText("Pay into") as HTMLSelectElement).value).toBe("Principal");
  expect((within(dialog).getByLabelText("Pay profit into") as HTMLSelectElement).value).toBe("Interest");
  enter("Date", "2025-09-10");
  enter("Actual profit", "83.25");
  save();
  await waitFor(() => expect(budget.transactions).toHaveLength(3));
  const balances = Object.fromEntries(budget.transactions.map(t => [t.accountId, t.amount]));
  expect(balances).toEqual({ Funding: -250_000, Principal: 250_000, Interest: 8325 });
  const data = engineReadNow<{ totals: { gain: number; balance: number } }>(budget, "termDepositReport", { from: "2024-09", to: "2025-09", today: "2025-10-01" });
  expect(data.totals).toMatchObject({ gain: 8325, balance: 0 });
});

it("keeps savings on budget and pays only confirmed interest into another account", async () => {
  let budget: Budget = { ...sample, accounts: sample.accounts.map(a => a.id === "Funding" ? { ...a, accountType: "savings" } : a) };
  const transform: Transform = async steps => {
    if (!Array.isArray(steps)) throw new Error("Expected command steps");
    budget = await applySteps(budget, steps);
  };
  const show = () => <TermDeposits savings budget={budget} transform={transform} accountId="Funding" />;
  const view = render(show());
  const change = (label: string, value: string) => fireEvent.change(within(screen.getByRole("dialog")).getByLabelText(label), { target: { value } });
  const save = async () => {
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    view.rerender(show());
  };
  fireEvent.click(await screen.findByRole("button", { name: "Interest settings" }));
  await screen.findByRole("dialog");
  change("Effective date", "2024-01-01");
  change("Annual rate (%)", "4.25");
  change("Pay interest to", "Interest");
  await save();
  expect(budget.transactions).toHaveLength(0);
  await screen.findByText("Rate history");
  fireEvent.click(screen.getByRole("button", { name: "Record interest" }));
  const dialog = await screen.findByRole("dialog");
  expect((within(dialog).getByLabelText("Received in") as HTMLSelectElement).value).toBe("Interest");
  change("Posted date", "2024-01-31");
  change("Actual interest", "17.68");
  await save();
  expect(budget.transactions).toHaveLength(1);
  expect(budget.transactions[0]).toMatchObject({ accountId: "Interest", amount: 1768 });
  view.rerender(<TermDeposits savings budget={budget} filter={{ from: "2024-01", to: "2024-01", accountIds: [] }} />);
  await screen.findByText("Liquid savings");
  expect(screen.queryByRole("button", { name: "Record interest" })).toBeNull();
  const r = engineReadNow<{ savings: { balance: number; growth: number; earned: number } }>(budget, "savingsReport", { from: "2024-01", to: "2024-01", today: "2024-02-01" });
  expect(r.savings).toMatchObject({ balance: 500000, growth: 0, earned: 1768 });
});

it("reviews CD membership, links principal and shows the same liquidity on Budget", async () => {
  let budget: Budget = {
    ...sample, categories: [{ id: "home", name: "Home", group: "Goals", target: 0 }],
    accounts: sample.accounts.map(a => a.id === "CD" ? { ...a, openingBalance: 200000 } : a),
  };
  const transform: Transform = async steps => {
    if (!Array.isArray(steps)) throw new Error("Expected command steps");
    budget = await applySteps(budget, steps);
  };
  const show = () => <TermDeposits budget={budget} accountId="CD" transform={transform} />;
  const view = render(show());
  const begin = async (name: string) => {
    fireEvent.click(await screen.findByRole("button", { name }));
    return within(await screen.findByRole("dialog"));
  };
  const commit = async (name = "Save") => {
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    view.rerender(show());
  };
  const review = await begin("Include in budget");
  expect(review.getByText("Unassigned")).toBeTruthy();
  await commit("Include in budget");
  expect(budget.accounts.find(a => a.id === "CD")?.onBudget).toBe(true);
  await screen.findByRole("button", { name: "Exclude from budget" });
  const form = await begin("Use existing balance");
  const change = (name: string, value: string) => fireEvent.change(form.getByLabelText(name), { target: { value } });
  change("Date", "2024-09-10");
  change("Principal", "2000");
  change("Certificate reference", "123");
  change("Maturity date", "2028-09-10");
  await commit();
  const link = await begin("Link category");
  fireEvent.change(link.getByLabelText("Locked amount"), { target: { value: "1200" } });
  await commit();
  await screen.findByText("Home");
  expect(budget.transactions).toHaveLength(0);
  const { LiquidityMonitor } = await import("./TermDeposits");
  view.rerender(<LiquidityMonitor budget={budget} />);
  await screen.findByText(/Accessible cash/);
  fireEvent.click(screen.getByRole("button", { name: /Liquidity/ }));
  expect(await screen.findByText("Accessible by category")).toBeTruthy();
  const data = engineReadNow<{ locked: number; linked: number; liquid: number }>(budget, "liquidityReport", { today: "2026-01-01" });
  expect(data).toMatchObject({ locked: 200000, linked: 120000, liquid: 500000 });
});
