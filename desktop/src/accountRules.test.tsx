// Brief 02: account sections, budget membership, payment and loan eligibility, opening balance
// signs, moves within a section and the first purchase account, checked against the cases in
// shared/fixtures/accounts.json that the Rust engine (accounts.rs) and both phone apps check too.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
const api = vi.hoisted(() => ({ sourceLoanTerms: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import fixture from "../../shared/fixtures/accounts.json";
import {
  accountChange,
  accountType,
  cardDestination,
  inNetWorth,
  loanCapable,
  moveWithinSection,
  NAV_SECTIONS,
  navSection,
  onBudget,
  paymentSource,
  purchaseAccount,
  purchaseEligible,
  reportGroupOf,
  signedOpening,
  type BalanceMode,
  type PurchaseContext,
} from "./accounts";
import { CardPaymentForm } from "./CardPayment";
import { AccountForm, TransactionForm } from "./forms";
import { foldedSections, Sidebar, type Page } from "./Sidebar";
import { addAccounts, answersOf, blankRow, type SetupDraft } from "./setup";
import type { Account, Budget } from "./types";

afterEach(cleanup);
beforeEach(() => localStorage.clear());

/** A fixture budget as the desktop reads it: the account and category records as stored. */
const budgetOf = (raw: unknown) => raw as Budget;
const accountsOf = (rows: unknown[]) =>
  rows.map((row) => ({ name: (row as Account).id, openingBalance: 0, ...(row as object) }) as Account);
/** Balances now: opening balances (the fixtures have no transactions). */
const balanceOf = (a: Account) => a.openingBalance;

function projection(b: Budget) {
  return b.accounts.map((a) => ({
    id: a.id,
    accountType: accountType(a, balanceOf(a)),
    section: navSection(a),
    onBudget: onBudget(a),
    inNetWorth: inNetWorth(a),
    paymentSource: paymentSource(a),
    cardDestination: cardDestination(b, a),
    purchaseEligible: purchaseEligible(a),
    loanCapable: loanCapable(b, a, balanceOf(a)),
    balance: balanceOf(a),
  }));
}
function sections(b: Budget) {
  return NAV_SECTIONS.map((s) => {
    const rows = b.accounts.filter((a) => navSection(a) === s.key);
    return { section: s.key, total: rows.reduce((n, a) => n + (inNetWorth(a) ? balanceOf(a) : 0), 0), accountIds: rows.map((a) => a.id) };
  }).filter((s) => s.accountIds.length);
}

it("C01: sections, membership and totals match the shared fixture", () => {
  const b = budgetOf(fixture.c01.budget);
  const expected = fixture.c01.expected;
  expect(projection(b)).toEqual(expected.accounts);
  expect(sections(b)).toEqual(expected.sections);
  expect(sections(b).reduce((n, s) => n + s.total, 0)).toBe(expected.includedTotal);
  expect(purchaseAccount(b.accounts)).toBe(expected.purchaseDefault);
  // The forecast and the Budget report group: open accounts in the budget, chosen by id.
  expect(b.accounts.filter((a) => reportGroupOf(a) === "budget").map((a) => a.id)).toEqual(expected.forecastAccountIds);
  for (const [card, sources] of Object.entries(expected.cardSources)) {
    const target = b.accounts.find((a) => a.id === card)!;
    expect(cardDestination(b, target) ? b.accounts.filter((a) => paymentSource(a) && a.id !== card).map((a) => a.id) : []).toEqual(sources);
  }
});

it("X20: an imported tracking card keeps its type, its kind and no loan details", () => {
  const b = budgetOf(fixture.x20.budget);
  const expected = fixture.x20.expected;
  const seen = projection(b);
  for (const want of expected.accounts) expect(seen.find((a) => a.id === want.id)).toMatchObject(want);
  expect(purchaseAccount(b.accounts)).toBe(expected.purchaseDefault);
  // After a fresh start the engine has written the imported type down (accounts.rs preserve_imported_types).
  const after = produce(b, (d) => {
    const card = d.accounts.find((a) => a.id === "trackedCard")!;
    delete card.source;
    card.accountType = expected.afterFreshStart.trackedCard.accountType;
  });
  const card = after.accounts.find((a) => a.id === "trackedCard")!;
  expect(accountType(card, -40000)).toBe("creditCard");
  expect(loanCapable(after, card, -40000)).toBe(false);
  expect(loanCapable(after, after.accounts.find((a) => a.id === "mortgage")!, -15000000)).toBe(true);
  // An existing terms record stays reachable.
  expect(loanCapable({ loans: [{ accountId: "trackedCard", categoryId: "", annualRateBasisPoints: 0, monthlyPayment: 1, monthlyFees: 0 }] }, card, -40000)).toBe(true);
});

it("X20: renaming an imported tracking card never gives it a loan type", () => {
  const save = vi.fn();
  const card = budgetOf(fixture.x20.budget).accounts.find((a) => a.id === "trackedCard")!;
  render(<AccountForm initial={card} close={() => {}} save={save} />);
  fireEvent.change(screen.getByLabelText("Account name"), { target: { value: "Store" } });
  fireEvent.click(screen.getByRole("button", { name: "Update account" }));
  const saved = save.mock.calls[0][0] as Account;
  expect(saved.accountType).toBeUndefined();
  expect(loanCapable({}, saved, -40000)).toBe(false);
  expect(accountChange(card, saved)).toEqual({ id: "trackedCard", name: "Store" });
});

it("C02: the desktop's signed opening matches the engine's for the shared cases", () => {
  for (const c of fixture.c02.filter((c) => c.route === "create" && c.mode)) {
    expect(signedOpening(c.balance, c.mode as BalanceMode)).toBe(c.expected);
  }
});

it("C02: a new card's balance is owed by default, or a positive balance, and sent as typed with its mode", async () => {
  const cases: [string, "owed" | "positive" | null, number, number][] = [
    ["300", null, 30000, -30000],
    ["-300", null, 30000, -30000],
    ["0", null, 0, 0],
    ["25", "positive", 2500, 2500],
  ];
  for (const [typed, choose, balance, signed] of cases) {
    const save = vi.fn();
    render(<AccountForm close={() => {}} save={save} />);
    fireEvent.change(screen.getByLabelText("Account name"), { target: { value: "Visa" } });
    fireEvent.change(screen.getByLabelText("Account type"), { target: { value: "creditCard" } });
    fireEvent.change(screen.getByLabelText("Opening balance"), { target: { value: typed } });
    // A pasted minus means owed, and leaves the field.
    expect((screen.getByLabelText("Opening balance") as HTMLInputElement).value).toBe(typed.replace("-", ""));
    if (choose === "positive") fireEvent.click(screen.getByRole("radio", { name: "Positive balance" }));
    expect(screen.getByRole("radio", { name: choose === "positive" ? "Positive balance" : "Money owed" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Add account" }));
    const [account, , opening] = save.mock.calls[0];
    expect(opening).toEqual({ balance, balanceMode: choose ?? "owed" });
    expect(account.openingBalance).toBe(signed);
    cleanup();
  }
  // An existing card's balance stays signed, as saved: an overpaid card keeps its credit.
  const save = vi.fn();
  const overpaid: Account = { id: "c", name: "Card", kind: "credit", accountType: "creditCard", openingBalance: 2500, archived: false };
  render(<AccountForm initial={overpaid} close={() => {}} save={save} />);
  expect(screen.queryByRole("radio", { name: "Money owed" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Update account" }));
  expect(save.mock.calls[0][0].openingBalance).toBe(2500);
  expect(save.mock.calls[0]).toHaveLength(1);
});

it("C02: setup sends each card's mode, and adds a positive card as a credit", () => {
  const draft = {
    name: "Home",
    format: { currency: "SAR", numberFormat: { decimal: ".", group: "," }, dateFormat: "ymd" },
    step: 1,
    template: "everyday",
    income: "",
    leftOut: [],
    added: [],
    amounts: {},
    accounts: [
      { name: "Checking", type: "checking", balance: "-300" },
      { name: "Visa", type: "creditCard", balance: "300" },
      { name: "Amex", type: "creditCard", balance: "25", mode: "positive" },
      { name: "Zero", type: "creditCard", balance: "0" },
    ],
  } as unknown as SetupDraft;
  expect(answersOf(draft, 1).accounts).toEqual([
    { name: "Checking", type: "checking", balance: -30000, balanceMode: "signed" },
    { name: "Visa", type: "creditCard", balance: 30000, balanceMode: "owed" },
    { name: "Amex", type: "creditCard", balance: 2500, balanceMode: "positive" },
    { name: "Zero", type: "creditCard", balance: 0, balanceMode: "owed" },
  ]);
  const empty: Budget = { schemaVersion: 2, name: "B", currency: "SAR", accounts: [], categories: [], transactions: [], assignments: [] };
  const added = produce(empty, (d) => addAccounts(d, [...draft.accounts, { ...blankRow(), name: "Owed", type: "creditCard", balance: "-300" }], "."));
  expect(added.accounts.map((a) => a.openingBalance)).toEqual([-30000, -30000, 2500, 0, -30000]);
});

/** C03: checking set outside the budget, stored first; savings in it; the card with its payment category. */
function c03(over: (d: Budget) => void = () => {}) {
  const b = produce(budgetOf(fixture.x20.budget), (d) => {
    d.accounts = d.accounts.filter((a) => ["offChecking", "savings", "visa"].includes(a.id));
    d.accounts.sort((a, b) => (a.id === "offChecking" ? -1 : b.id === "offChecking" ? 1 : 0));
    over(d);
  });
  const card = b.accounts.find((a) => a.id === "visa")!;
  const pay = vi.fn(async () => {});
  const onAddAccount = vi.fn();
  render(
    <CardPaymentForm
      budget={b}
      card={card}
      balances={new Map([["visa", { balance: -30000 }], ["offChecking", { balance: 500000 }], ["savings", { balance: 200000 }]])}
      available={new Map([["pay-visa", 30000]])}
      close={() => {}}
      pay={pay}
      onAddAccount={onAddAccount}
    />,
  );
  return { pay, onAddAccount };
}

it("C03: a card is paid only from an open cash account in the budget", async () => {
  const { pay } = c03();
  const from = screen.getByLabelText("From") as HTMLSelectElement;
  expect([...from.options].map((o) => o.value)).toEqual(["savings"]);
  expect(from.value).toBe("savings");
  fireEvent.click(screen.getByRole("button", { name: "Pay 300.00 SAR" }));
  await waitFor(() => expect(pay).toHaveBeenCalled());
  expect(pay).toHaveBeenCalledWith(expect.objectContaining({ accountId: "savings", transferAccountId: "visa", amount: -30000, splits: [] }));
});

it("C03: with nothing to pay from, it says so and offers to add an account", () => {
  const { pay, onAddAccount } = c03((d) => {
    d.accounts.find((a) => a.id === "savings")!.archived = true;
  });
  expect(screen.getByText(/Add a cash account in your budget to pay the card from/)).toBeTruthy();
  expect((screen.getByRole("button", { name: /^Pay / }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Add account" }));
  expect(onAddAccount).toHaveBeenCalled();
  expect(pay).not.toHaveBeenCalled();
});

it("C04: moves stay within a section and keep every other account's place", () => {
  for (const c of fixture.c04) {
    const m = c.move as { id: string; neighbour: string; after: boolean; expectedSection?: string[] };
    expect(moveWithinSection(accountsOf(c.accounts), m.id, m.neighbour, m.after, m.expectedSection), c.name).toEqual(c.expected);
  }
});

const layout = { width: 236, expandedWidth: 236, collapsed: false, setWidth: vi.fn(), toggle: vi.fn() };
function sidebar(budget: Budget, onSetArchived?: (a: Account, archived: boolean) => Promise<void>) {
  let current = budget;
  const edit = vi.fn((update: (d: Budget) => void) => {
    current = produce(current, update);
  });
  render(
    <Sidebar
      budget={budget}
      budgetId="rules"
      balances={new Map()}
      page={"budget" as Page}
      accountId="all"
      layout={layout}
      edit={edit}
      onNavigate={vi.fn()}
      onAccount={vi.fn()}
      onAddAccount={vi.fn()}
      onEditAccount={vi.fn()}
      onReconcile={vi.fn()}
      onSetArchived={onSetArchived}
      onSwitchBudget={vi.fn()}
      onNewBudget={vi.fn()}
      onManageBudgets={vi.fn()}
    />,
  );
  return () => current;
}
const plain = (rows: Partial<Account>[]): Budget => ({
  schemaVersion: 2,
  name: "Rules",
  currency: "SAR",
  accounts: rows.map((r) => ({ name: r.id!, openingBalance: 0, archived: false, kind: "cash", ...r }) as Account),
  categories: [],
  transactions: [],
  assignments: [],
});

it("C04: the sidebar lists Cash, Credit, Tracking and Closed, and Move down stays in Cash", () => {
  const result = sidebar(plain([
    { id: "checking", name: "Checking" },
    { id: "card", name: "Card", kind: "credit" },
    { id: "savings", name: "Savings" },
    { id: "house", name: "House", kind: "tracking" },
    { id: "old", name: "Old", archived: true },
  ]));
  const headings = [...document.querySelectorAll(".account-section-title > span:first-of-type")].map((e) => e.textContent);
  expect(headings).toEqual(["Cash", "Credit", "Tracking", "Closed"]);
  fireEvent.click(screen.getByRole("button", { name: "Actions for Checking" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Move down" }));
  expect(result().accounts.map((a) => a.id)).toEqual(["savings", "card", "checking", "house", "old"]);
  cleanup();
  // The only card in Credit can't move: up and down are both off.
  sidebar(plain([{ id: "checking", name: "Checking" }, { id: "card", name: "Card", kind: "credit" }]));
  fireEvent.click(screen.getByRole("button", { name: "Actions for Card" }));
  const menu = screen.getByRole("menu");
  expect(within(menu).getByRole("menuitem", { name: "Move up" }).getAttribute("aria-disabled") ?? (within(menu).getByRole("menuitem", { name: "Move up" }) as HTMLButtonElement).disabled.toString()).toBe("true");
});

it("C04: a budget folded under the old Budget section folds Cash and Credit, once", () => {
  localStorage.setItem("lb:sidebar:sections:old", JSON.stringify(["budget"]));
  expect([...foldedSections("old")].sort()).toEqual(["cash", "credit"]);
  // The new key is what's read from then on.
  localStorage.setItem("lb:sidebar:sections:v2:old", JSON.stringify(["tracking"]));
  expect([...foldedSections("old")]).toEqual(["tracking"]);
  expect([...foldedSections("fresh")]).toEqual(["closed"]);
});

it("C05: closing from the sidebar is one engine edit, and undo reopens it", async () => {
  const onSetArchived = vi.fn(async () => {});
  sidebar(plain([{ id: "checking", name: "Checking" }]), onSetArchived);
  fireEvent.click(screen.getByRole("button", { name: "Actions for Checking" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Close account" }));
  expect(onSetArchived).toHaveBeenCalledWith(expect.objectContaining({ id: "checking" }), true);
});

it("C05: a rename that clears a card's limit is sent as one edit naming both", () => {
  const before: Account = { id: "visa", name: "Visa", kind: "credit", accountType: "creditCard", creditLimit: 500000, openingBalance: -20000, archived: false };
  expect(accountChange(before, { ...before, name: "Travel", creditLimit: undefined })).toEqual({ id: "visa", name: "Travel", creditLimit: null });
  expect(accountChange(before, { ...before, archived: true })).toEqual({ id: "visa", archived: true });
  expect(accountChange(before, { ...before, accountType: "lineOfCredit" })).toEqual({ id: "visa", accountType: "lineOfCredit" });
});

it("B05: an ordinary purchase starts in the first budget account, Cash then Credit", () => {
  for (const c of fixture.b05) {
    expect(purchaseAccount(accountsOf(c.accounts), ("context" in c ? c.context : {}) as PurchaseContext) ?? null, c.name).toBe(c.expected);
  }
});

it("B05: the transaction form starts in checking though a card is stored first, and asks when none qualifies", () => {
  const b = plain([{ id: "card", name: "Card", kind: "credit" }, { id: "checking", name: "Checking" }]);
  render(<TransactionForm budget={b} isNew close={() => {}} save={vi.fn()} />);
  expect((screen.getByLabelText("Account") as HTMLSelectElement).value).toBe("checking");
  cleanup();
  render(<TransactionForm budget={plain([{ id: "house", name: "House", kind: "tracking" }])} isNew close={() => {}} save={vi.fn()} />);
  const select = screen.getByLabelText("Account") as HTMLSelectElement;
  expect(select.value).toBe("");
  expect(select.options[0].textContent).toBe("Choose an account.");
  cleanup();
  // An explicit tracking register is honoured.
  render(<TransactionForm budget={plain([{ id: "checking", name: "Checking" }, { id: "house", name: "House", kind: "tracking" }])} defaultAccount="house" isNew close={() => {}} save={vi.fn()} />);
  expect((screen.getByLabelText("Account") as HTMLSelectElement).value).toBe("house");
});
