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
