import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { applySteps, engineRead, engineReadNow } from "./testEngine";
import { today, type Budget } from "./types";
import { step } from "./steps";
import type { Transform } from "./useBudget";
import { certificateStanding, warmDepositAccounts, type Certificate } from "./deposits";
import { Liquidity, LockedStat } from "./Liquidity";
import { SavingsDeposits } from "./reports/SavingsDeposits";
import { DepositAccount } from "./TermDeposits";

vi.mock("./bridge", () => ({
  api: {},
  engineRead: (budget: Budget, method: string, params: Record<string, unknown>) => engineRead(budget, method, params),
}));

afterEach(cleanup);

// A refresh keeps the previous report visible while the engine reads the new
// revision. Only the refreshed report can open an editor for the next action.
async function clickAction(name: string) {
  const button = await waitFor(() => {
    const action = screen.getByRole<HTMLButtonElement>("button", { name });
    expect(action.disabled).toBe(false);
    return action;
  });
  fireEvent.click(button);
}

/** Opens a ⋯ menu and chooses from it. */
const choose = async (menu: string, item: string) => {
  await clickAction(menu);
  fireEvent.click(await screen.findByRole("menuitem", { name: item }));
};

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
  const show = () => <DepositAccount savings={false} budget={budget} transform={transform} accountId="CD" />;
  const view = render(show());
  fireEvent.click(await screen.findByRole("button", { name: "Open certificate" }));
  const enter = (label: string, value: string) => fireEvent.change(within(screen.getByRole("dialog")).getByLabelText(label), { target: { value } });
  const save = () => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  await screen.findByRole("dialog");
  enter("Date", "2024-09-10");
  enter("Amount deposited", "2500");
  enter("Certificate reference", "0001");
  enter("Maturity date", "2025-09-10");
  enter("Pay into", "Principal");
  enter("Pay profit into", "Interest");
  save();
  await waitFor(() => expect(budget.transactions).toHaveLength(1));
  view.rerender(show());
  // Past its day, it's asked about in one place, with the button for what was planned.
  expect(await screen.findByText("What did the bank do with the money?")).toBeTruthy();
  expect(screen.queryByRole("list", { name: "Needs a look" })).toBeNull();
  expect(screen.getByText("Certificate 0001")).toBeTruthy();
  expect(screen.getByText("Matured")).toBeTruthy();
  await clickAction("Cash out");
  const dialog = await screen.findByRole("dialog", { name: "Cash out 0001" });
  expect((within(dialog).getByLabelText("Pay into") as HTMLSelectElement).value).toBe("Principal");
  expect((within(dialog).getByLabelText("Pay profit into") as HTMLSelectElement).value).toBe("Interest");
  enter("Date", "2025-09-10");
  enter("Actual profit", "83.25");
  // What it comes to follows what's typed; a figure still being typed counts for nothing.
  const total = () => within(dialog).getByText("Total paid out").nextElementSibling!.textContent;
  expect(total()).toContain("2,583.25");
  enter("Actual profit", "83.");
  expect(total()).toMatch(/2,5(83|00)\.00/);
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
  const show = () => <DepositAccount savings budget={budget} transform={transform} accountId="Funding" />;
  const view = render(show());
  const change = (label: string, value: string) => fireEvent.change(within(screen.getByRole("dialog")).getByLabelText(label), { target: { value } });
  const save = async () => {
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    view.rerender(show());
  };
  fireEvent.click(await screen.findByRole("button", { name: "Add interest rate" }));
  await screen.findByRole("dialog");
  change("Effective date", "2024-01-01");
  change("Annual rate (%)", "4.25");
  change("Pay interest to", "Interest");
  await save();
  expect(budget.transactions).toHaveLength(0);
  await screen.findByRole("heading", { name: "Rates" });
  expect(screen.getAllByText("4.25%").length).toBeGreaterThan(0);
  await clickAction("Record interest");
  const dialog = await screen.findByRole("dialog");
  expect((within(dialog).getByLabelText("Received in") as HTMLSelectElement).value).toBe("Interest");
  change("Posted date", "2024-01-31");
  change("Actual interest", "17.68");
  await save();
  expect(budget.transactions).toHaveLength(1);
  expect(budget.transactions[0]).toMatchObject({ accountId: "Interest", amount: 1768 });
  // The credit is on the account's own page however long ago it was.
  const credits = (await screen.findByRole("heading", { name: "Interest Received" })).closest("section")!;
  expect(within(credits).getByText(/17\.68/)).toBeTruthy();
  view.rerender(<SavingsDeposits budget={budget} filter={{ from: "2024-01", to: "2024-01", accountIds: [] }} />);
  await screen.findByText("Savings Accounts");
  expect(screen.queryByRole("button", { name: "Record interest" })).toBeNull();
  const r = engineReadNow<{ savings: { balance: number; growth: number; earned: number } }>(budget, "savingsReport", { from: "2024-01", to: "2024-01", today: "2024-02-01" });
  expect(r.savings).toMatchObject({ balance: 500000, growth: 0, earned: 1768 });
});

it("says a payment is due instead of how long is left", () => {
  const next = { date: "2026-02-02", principal: 0, profit: 100, cash: 100, soon: false, unknown: false, actions: [] };
  const standing = (daysLeft: number, own: { maturity: boolean; due: boolean }) => certificateStanding({ daysLeft, next: { ...next, ...own } } as unknown as Certificate);
  expect(standing(200, { maturity: false, due: true })).toBe("Payment due");
  expect(standing(200, { maturity: false, due: false })).toBe("200 days left");
  expect(standing(-3, { maturity: true, due: true })).toBe("Matured");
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
  const show = () => <DepositAccount savings={false} budget={budget} accountId="CD" transform={transform} />;
  const view = render(show());
  const begin = async (name: string, menu?: string) => {
    if (menu) await choose(menu, name);
    else await clickAction(name);
    return within(await screen.findByRole("dialog"));
  };
  const commit = async (name = "Save") => {
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    view.rerender(show());
  };
  const review = await begin("Include in budget", "More actions");
  expect(review.getByText("Unassigned")).toBeTruthy();
  await commit("Include in budget");
  expect(budget.accounts.find(a => a.id === "CD")?.onBudget).toBe(true);
  const form = await begin("Add one already in this balance", "More actions");
  const change = (name: string, value: string) => fireEvent.change(form.getByLabelText(name), { target: { value } });
  change("Date", "2024-09-10");
  change("Amount deposited", "2000");
  change("Certificate reference", "123");
  change("Maturity date", "2028-09-10");
  await commit();
  const link = await begin("Link category");
  fireEvent.change(link.getByLabelText("Locked amount"), { target: { value: "1200" } });
  await commit();
  await screen.findByText("Home");
  expect(budget.transactions).toHaveLength(0);
  // The budget month's figures say how much is locked, and lead to the report on it.
  const open = vi.fn();
  view.rerender(<dl><LockedStat budget={budget} onOpen={open} /></dl>);
  fireEvent.click(await screen.findByRole("button", { name: /Locked in Certificates.*2,000/ }));
  expect(open).toHaveBeenCalledOnce();
  view.rerender(<Liquidity budget={budget} />);
  expect(await screen.findByText("Categories with Locked Money")).toBeTruthy();
  for (const label of ["Cash You Can Spend Now", "Lowest Balance", "Next Maturity"]) expect(screen.getByText(label)).toBeTruthy();
  const data = engineReadNow<{ locked: number; linked: number; liquid: number }>(budget, "liquidityReport", { today: "2026-01-01" });
  expect(data).toMatchObject({ locked: 200000, linked: 120000, liquid: 500000 });
});

it("keeps the profit in or pays it out from one renewal dialog, with what was typed kept", async () => {
  let budget: Budget = {
    ...sample, accounts: sample.accounts.map(a => a.id === "CD" ? { ...a, openingBalance: 200000 } : a),
  };
  budget = await applySteps(budget, [step("termDeposit", {
    ...engineReadNow<{ params: Record<string, unknown> }>(budget, "termDepositForm", { mode: "existing", accountId: "CD", today: "2026-01-01" }).params,
    date: "2024-09-10", principal: "2000", reference: "123", maturity: "2025-09-10", destination: "Principal", plan: "renewAll",
  })]);
  const transform: Transform = async steps => {
    if (!Array.isArray(steps)) throw new Error("Expected command steps");
    budget = await applySteps(budget, steps);
  };
  const show = () => <DepositAccount savings={false} budget={budget} accountId="CD" transform={transform} />;
  const view = render(show());
  fireEvent.click(await screen.findByRole("button", { name: "Renew" }));
  const dialog = within(await screen.findByRole("dialog", { name: "Renew 123" }));
  const enter = (label: string, value: string) => fireEvent.change(dialog.getByLabelText(label), { target: { value } });
  // The day it matured, and as long a term again.
  expect((dialog.getByLabelText("Date") as HTMLInputElement).value).toBe("2025-09-10");
  expect((dialog.getByLabelText("Maturity date") as HTMLInputElement).value).toBe("2026-09-10");
  enter("Actual profit", "80");
  enter("Maturity date", "2027-09-10");
  fireEvent.click(dialog.getByRole("radio", { name: "Pay the profit out" }));
  await waitFor(() => expect(dialog.getByRole("radio", { name: "Pay the profit out" }).getAttribute("aria-checked")).toBe("true"));
  expect((dialog.getByLabelText("Actual profit") as HTMLInputElement).value).toBe("80");
  fireEvent.click(dialog.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  view.rerender(show());
  expect(await screen.findByText("Past Certificates")).toBeTruthy();
  expect(budget.transactions.filter(t => t.accountId === "Principal").map(t => t.amount)).toEqual([8000]);
});

it("shows a rate of more than two decimals as the bank quotes it, and says what ending early costs above the form", async () => {
  const opened: Budget = { ...sample, accounts: sample.accounts.map(a => a.id === "CD" ? { ...a, openingBalance: 200000 } : a) };
  const form = engineReadNow<{ params: Record<string, unknown> }>(opened, "termDepositForm", { mode: "existing", accountId: "CD", today: today() });
  const ends = `${Number(today().slice(0, 4)) + 2}-01-15`;
  const budget = await applySteps(opened, [step("termDeposit", {
    ...form.params, date: today(), principal: "2000", reference: "9", maturity: ends, destination: "Principal", plan: "redeem", rate: "4.125",
  })]);
  render(<DepositAccount savings={false} budget={budget} accountId="CD" transform={vi.fn()} />);
  expect(await screen.findByText("4.125%")).toBeTruthy();
  await choose("Actions for Certificate 9", "Cash out");
  const dialog = await screen.findByRole("dialog", { name: "Cash out 9" });
  const warning = within(dialog).getByText(/hasn't matured yet/);
  expect(dialog.querySelector("form")!.firstElementChild).toBe(warning);
});

it("shows the balance history of an older savings account without claiming zero interest", async () => {
  const budget: Budget = {
    ...sample, schemaVersion: 2,
    accounts: [{ ...sample.accounts[0], accountType: "savings" }],
  };
  const open = vi.fn();
  render(<SavingsDeposits budget={budget} filter={{ from: "2024-01", to: "2024-02", accountIds: ["Funding"] }} onOpenAccount={open} />);
  fireEvent.click(await screen.findByRole("button", { name: "Funding" }));
  expect(open).toHaveBeenCalledWith("Funding");
  expect(screen.getByText("Average Balance")).toBeTruthy();
  expect(screen.queryByText("Net Earnings")).toBeNull();
  expect(screen.queryByText("Yield")).toBeNull();
  expect(screen.queryByText("Interest")).toBeNull();
});

it("opens a savings account on the page's own layout, at once when it was worked out ahead", async () => {
  const savings: Budget = { ...sample, accounts: [{ ...sample.accounts[0], accountType: "savings", onBudget: true }] };
  const cold = render(<DepositAccount budget={{ ...savings }} accountId="Funding" savings transform={vi.fn()} />);
  const room = document.querySelector(".deposits-page[aria-hidden]")!;
  expect(room.querySelectorAll(".loan-prompt")).toHaveLength(2);
  expect(room.querySelector("button")).toBeNull();
  expect(await screen.findByText("How much does this account earn?")).toBeTruthy();
  expect(document.querySelector(".deposits-page[aria-hidden]")).toBeNull();
  expect(document.querySelectorAll(".loan-prompt")).toHaveLength(2);
  cold.unmount();
  const ready = { ...savings };
  const stops = warmDepositAccounts(ready, { after: 0 });
  expect(stops).toHaveLength(1);
  await act(async () => { await new Promise((r) => setTimeout(r, 30)); });
  render(<DepositAccount budget={ready} accountId="Funding" savings transform={vi.fn()} />);
  expect(screen.getByText("How much does this account earn?")).toBeTruthy();
  stops.forEach((stop) => stop());
});
