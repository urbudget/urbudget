import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { BudgetSync, SyncConflict } from "./cloud";
import { formatDate, money } from "./format";
import { SyncConflicts, aboutText, shownValue } from "./SyncConflicts";
import { subcategoryPath } from "./categories";

afterEach(cleanup);

const conflicts: SyncConflict[] = [
  {
    key: "category/food/name",
    kind: "category",
    label: "Groceries",
    about: { group: "Living" },
    field: "name",
    local: "Groceries",
    remote: "Food & drink",
  },
  {
    key: "transaction/t1",
    kind: "transaction",
    label: "Shop",
    about: { date: "2026-10-15", account: "Card", amount: -2000 },
    field: null,
    local: null,
    remote: { changed: ["memo", "amount"] },
  },
  {
    key: "transaction/t2/amount",
    kind: "transaction",
    label: "Market",
    about: { date: "2026-10-16", account: "Cash", amount: -1200 },
    field: "amount",
    local: { amount: -1200, lines: [{ category: "Food", transfer: null, amount: -1200 }], transfer: null },
    remote: {
      amount: -1000,
      lines: [
        { category: "Food", transfer: null, amount: -400 },
        { category: null, transfer: null, amount: -600 },
      ],
      transfer: null,
    },
  },
];
const budget: BudgetSync = {
  id: "b",
  name: "Household",
  state: "conflict",
  device: "Pixel 8",
  updatedAt: null,
  message: null,
  conflicts,
  notes: [],
};

it("shows each record with both versions and sends the answers", async () => {
  const resolve = vi.fn(async () => {});
  render(<SyncConflicts budget={budget} close={() => {}} resolve={resolve} />);
  expect(screen.getByText("Category: Groceries")).toBeTruthy();
  expect(screen.getByText("Living")).toBeTruthy();
  expect(screen.getByText("Deleted on one, edited on the other")).toBeTruthy();
  expect(screen.getByText("Deleted")).toBeTruthy();
  expect(screen.getByText("Edited: Memo, Amount")).toBeTruthy();
  const apply = screen.getByRole("button", { name: /Keep these and sync/ }) as HTMLButtonElement;
  expect(apply.disabled).toBe(true);
  // Everything from the phone, then this computer's name for the category.
  fireEvent.click(screen.getByRole("button", { name: "Pixel 8's" }));
  fireEvent.click(screen.getAllByRole("radio")[0]);
  expect(apply.disabled).toBe(false);
  fireEvent.click(apply);
  await vi.waitFor(() => expect(resolve).toHaveBeenCalled());
  expect(resolve).toHaveBeenCalledWith({
    "category/food/name": "local",
    "transaction/t1": "cloud",
    "transaction/t2/amount": "cloud",
  });
});

it("reads amounts, splits and the record they belong to", () => {
  expect(shownValue(conflicts[2], conflicts[2].local)).toBe(`${money(-1200)} · Food`);
  expect(shownValue(conflicts[2], conflicts[2].remote)).toBe(
    `${money(-1000)} · Food ${money(-400)}, Ready to Assign ${money(-600)}`,
  );
  expect(aboutText(conflicts[1])).toBe(`${formatDate("2026-10-15")} · Card · ${money(-2000)}`);
  const assigned: SyncConflict = { ...conflicts[0], kind: "assignment", field: "amount", about: { month: "2026-10" }, local: 30000, remote: 25000 };
  expect(shownValue(assigned, assigned.local)).toBe(money(30000));
  expect(aboutText(assigned)).toBe("October 2026");
});

it("reads a card's credit limit as money", () => {
  const limit: SyncConflict = { ...conflicts[0], key: "account/visa/creditLimit", kind: "account", label: "Visa", about: {}, field: "creditLimit", local: 1000000, remote: 1200000 };
  expect(shownValue(limit, limit.local)).toBe(money(1000000));
  expect(shownValue({ ...limit, field: null }, { changed: ["creditLimit"] })).toBe("Edited: Credit limit");
});


it("shows each side's monthly money impact and named category changes", () => {
  const plan = {type:"monthPlan",currency:"USD",month:"2026-10",baseTotal:10000,total:12500,readyToAssignChange:-2500,moveCount:2,categories:[{id:"food",name:"Food",base:10000,amount:12500,delta:2500}]};
  const text = shownValue({...conflicts[0],kind:"assignment",field:"monthPlan"},plan);
  expect(text).toContain("Month total: " + money(10000,{currency:"USD"}) + " → " + money(12500,{currency:"USD"}));
  expect(text).toContain("Ready to Assign change: " + money(-2500,{currency:"USD"}));
  expect(text).toContain("Moves: 2");
  expect(text).toContain("Food: ");
  expect(text).toContain("Change: " + money(2500,{currency:"USD"}));
});
it("warns that an invariant fallback chooses the whole budget", () => {
  const conflict = {...conflicts[0],kind:"budget" as const,field:"budgetVersion",about:{wholeBudget:true}};
  expect(aboutText(conflict)).toContain("replaces all budget changes");
  expect(shownValue(conflict,{name:"Mine",accounts:2,categories:3,transactions:4,reason:"Transfer mismatch"})).toContain("Transactions: 4");
});

it("shows the source account and both reconciliation states in grouped transaction choices", () => {
  const value = {amount:-1200,lines:[],account:"Checking",status:"reconciled",transfer:"Savings",transferStatus:"cleared"};
  const shown = shownValue(conflicts[2],value);
  expect(shown).toContain("Checking");
  expect(shown).toContain("Reconciled");
  expect(shown).toContain("Transfer: Savings");
  expect(shown).toContain("Transfer status: Cleared");
});

it("reads amounts in the conflicted budget's currency, which may not be the open one's", () => {
  const amount = conflicts[2];
  expect(shownValue(amount, amount.local, "JPY")).toContain(money(-1200, { currency: "JPY" }));
  expect(aboutText(amount, "JPY")).toContain(money(-1200, { currency: "JPY" }));
  expect(money(-1200, { currency: "JPY" })).not.toBe(money(-1200));
  // The screen takes it from the report.
  render(<SyncConflicts budget={{ ...budget, currency: "JPY" }} close={() => {}} resolve={async () => {}} />);
  expect(screen.getAllByText(new RegExp(money(-1200, { currency: "JPY" }).replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))).length).toBeGreaterThan(0);
});

it("reads subcategory paths, payee pairs and loan decisions (Requests 35 and 36)", () => {
  // Lines and payee pairs come as a path's two names, joined by the shared isolating helper
  // (brief 03 wave 3): "Food › Coffee", each name isolated.
  const coffee = { type: "categoryPath", category: "Food", subcategory: "Coffee" };
  const line = { ...conflicts[2], local: { amount: -1200, lines: [{ category: coffee, transfer: null, amount: -1200 }], transfer: null } };
  expect(shownValue(line, line.local)).toBe(`${money(-1200)} · \u2068Food\u2069 › \u2068Coffee\u2069`);
  const split = { ...conflicts[2], local: { amount: -1500, lines: [{ category: coffee, transfer: null, amount: -1200 }, { category: "Rent", transfer: null, amount: -300 }], transfer: null } };
  expect(shownValue(split, split.local)).toContain(`${subcategoryPath("Food", "Coffee")} ${money(-1200)}`);
  expect(shownValue(split, split.local)).toContain(`Rent ${money(-300)}`);
  const bakery = { type: "categoryPath", category: "Food", subcategory: "Bakery" };
  const pair: SyncConflict = { key: "payee/p1/categoryId", kind: "payee", label: "Corner Café", about: {}, field: "categoryId", local: "Dining", remote: bakery };
  expect(shownValue(pair, pair.remote)).toBe(subcategoryPath("Food", "Bakery"));
  expect(shownValue(pair, pair.local)).toBe("Dining");
  // A loan payment's money, date and what it pays are one choice.
  const payment = { ...conflicts[2], local: { amount: -35000, date: "2027-01-16", account: "Checking", lines: [], transfer: "Car loan", loans: [{ loan: "Car loan", dueDate: "2027-01-20", amount: 35000, charge: null }] } };
  const paid = shownValue(payment, payment.local);
  expect(paid).toContain(formatDate("2027-01-16"));
  expect(paid).toContain(`Car loan · Due date: ${formatDate("2027-01-20")} · ${money(35000)}`);
  // Which loans a category pays: each side's exact set.
  const funding: SyncConflict = { key: "funding/auto", kind: "loan", label: "Auto", about: { categories: ["Auto"] }, field: "funding",
    local: { type: "loanFunding", categories: [{ name: "Auto", loans: ["Car loan", "Zed loan"] }] },
    remote: { type: "loanFunding", categories: [{ name: "Auto", loans: [] }] } };
  expect(shownValue(funding, funding.local)).toBe("Auto: Car loan, Zed loan");
  expect(shownValue(funding, funding.remote)).toBe("Auto: no loans");
  // Two entries for one scheduled payment.
  const coverage: SyncConflict = { key: "coverage/car/2027-01-18", kind: "loan", label: "Car loan", about: { date: "2027-01-18" }, field: "coverage",
    local: { type: "loanCoverage", date: "2027-01-18", entries: [{ payee: "Bank", date: "2027-01-17", account: "Checking", amount: -20000 }] }, remote: null };
  expect(shownValue(coverage, coverage.local)).toBe(`Bank · ${formatDate("2027-01-17")} · Checking · ${money(-20000)}`);
  // A payoff plan's agreement.
  const plan: SyncConflict = { key: "loan/car/payoffPlan", kind: "loan", label: "Car loan", about: {}, field: "payoffPlan",
    local: { type: "loanPlan", hasPlan: true, category: "Auto", monthlyPayment: 35000, acceptedMonthly: 50000, mode: "monthly", fundFromCategory: true },
    remote: { type: "loanPlan", hasPlan: false } };
  expect(shownValue(plan, plan.local)).toBe(`${money(50000)} a month · Paid from Auto`);
  expect(shownValue(plan, plan.remote)).toBe("No payoff plan");
  // Each is named on the screen.
  const sync = { ...budget, conflicts: [funding, plan, { ...conflicts[0], key: "subcategory/sc-coffee", kind: "subcategory" as const, label: "Coffee", field: null, local: null, remote: { changed: ["archived"] } }] };
  render(<SyncConflicts budget={sync} close={() => {}} resolve={async () => {}} />);
  expect(screen.getByText("Loans paid from this category")).toBeTruthy();
  expect(screen.getByText("Payoff plan")).toBeTruthy();
  expect(screen.getByText("Subcategory: Coffee")).toBeTruthy();
});
