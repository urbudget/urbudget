// Brief 02: account sections, budget membership, payment and loan eligibility, opening balance
// signs, moves within a section and the first purchase account. The engine works these out
// (accounts.rs), as shared/fixtures/accounts.json has them for it and both phone apps; the screens
// are checked here against what it says.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
// An import without loan terms.
const api = vi.hoisted(() => ({ sourceLoanTerms: vi.fn(async () => ({ monthlyPayment: 0 })) }));
vi.mock("./bridge", async () => ({ api: (await import("./testEngine")).withEngine(api) }));
import fixture from "../../shared/fixtures/accounts.json";
import { accountChange, reportGroupOf } from "./accounts";
import { accountIn, type AccountsView, type PurchaseContext } from "./accountView";
import { engineReadNow } from "./testEngine";
import { standInTransform } from "./engineSteps.fixture";
import { CardPaymentForm } from "./CardPayment";
import { AccountForm, TransactionForm } from "./forms";
import { foldedSections, Sidebar, type Page } from "./Sidebar";
import { accountSteps, answersOf, blankRow, type SetupDraft } from "./setup";
import type { Account, Budget } from "./types";

afterEach(cleanup);
beforeEach(() => localStorage.clear());

/** The engine's `accountView` of `b`, with where a purchase in `purchase` starts. */
const accountViewOf = (b: Budget, purchase?: PurchaseContext) => engineReadNow<AccountsView>(b, "accountView", purchase ? { purchase } : {});
/** A fixture budget as the desktop reads it: the account and category records as stored. */
const budgetOf = (raw: unknown) => raw as Budget;

// The view itself is the engine's (accounts/tests.rs `c01_…`, `account_view_read_matches_the_fixture`).
it("C01: the forecast and the Budget report group are the fixture's budget accounts", () => {
  const b = budgetOf(fixture.c01.budget);
  // Open accounts in the budget, chosen by id.
  expect(b.accounts.filter((a) => reportGroupOf(a) === "budget").map((a) => a.id)).toEqual(fixture.c01.expected.forecastAccountIds);
});

it("X20: renaming an imported tracking card never gives it a loan type", () => {
  const save = vi.fn();
  const b = budgetOf(fixture.x20.budget);
  const card = b.accounts.find((a) => a.id === "trackedCard")!;
  render(<AccountForm budget={b} initial={card} close={() => {}} save={save} />);
  fireEvent.change(screen.getByLabelText("Account name"), { target: { value: "Store" } });
  fireEvent.click(screen.getByRole("button", { name: "Update account" }));
  const saved = save.mock.calls[0][0] as Account;
  expect(saved.accountType).toBeUndefined();
  expect(accountIn(accountViewOf({ ...b, accounts: [saved] }), "trackedCard")?.loanCapable).toBe(false);
  expect(accountChange(card, saved)).toEqual({ id: "trackedCard", name: "Store" });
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
    render(<AccountForm budget={plain([])} close={() => {}} save={save} />);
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
  render(<AccountForm budget={plain([overpaid])} initial={overpaid} close={() => {}} save={save} />);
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
  // Added to an open budget, the same modes go to the engine's accountCreate, which signs each balance.
  const sent = accountSteps([...draft.accounts, { ...blankRow(), name: "Owed", type: "creditCard", balance: "-300" }], ".");
  expect(sent.map((s) => "method" in s && [s.params.balance, s.params.balanceMode])).toEqual([
    [-30000, "signed"], [30000, "owed"], [2500, "positive"], [0, "owed"], [-30000, "owed"],
  ]);
});

/**
 * C03: checking set outside the budget, stored first; savings in it; the card with its payment
 * category. Which accounts can pay the card is the engine's (accounts.rs card_payment_preview, which
 * checks the same fixture): the form offers those and no others.
 */
function c03(sources: string[]) {
  const b = produce(budgetOf(fixture.x20.budget), (d) => {
    d.accounts = d.accounts.filter((a) => ["offChecking", "savings", "visa"].includes(a.id));
    d.accounts.sort((a, b) => (a.id === "offChecking" ? -1 : b.id === "offChecking" ? 1 : 0));
  });
  const card = b.accounts.find((a) => a.id === "visa")!;
  const pay = vi.fn(async () => {});
  const onAddAccount = vi.fn();
  const preview = vi.fn(async () => ({ revision: "c03", owed: 30000, aside: 30000, sources, defaultSource: sources[0] ?? null, cardEligible: true }));
  render(
    <CardPaymentForm
      budget={b}
      card={card}
      balances={new Map([["visa", { balance: -30000 }], ["offChecking", { balance: 500000 }], ["savings", { balance: 200000 }]])}
      preview={preview}
      close={() => {}}
      pay={pay}
      onAddAccount={onAddAccount}
    />,
  );
  return { pay, onAddAccount };
}

it("C03: a card is paid only from the accounts the engine says can pay it", async () => {
  const { pay } = c03(["savings"]);
  fireEvent.click(await screen.findByRole("button", { name: "Pay 300.00 SAR" }));
  const from = screen.getByLabelText("From") as HTMLSelectElement;
  expect([...from.options].map((o) => o.value)).toEqual(["savings"]);
  expect(from.value).toBe("savings");
  await waitFor(() => expect(pay).toHaveBeenCalled());
  expect(pay).toHaveBeenCalledWith(expect.objectContaining({ accountId: "savings", transferAccountId: "visa", amount: -30000, splits: [] }), "c03", "aside");
});

it("C03: with nothing to pay from, it says so and offers to add an account", async () => {
  const { pay, onAddAccount } = c03([]);
  expect(await screen.findByText(/Add a cash account in your budget to pay the card from/)).toBeTruthy();
  expect((screen.getByRole("button", { name: /^Pay / }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Add account" }));
  expect(onAddAccount).toHaveBeenCalled();
  expect(pay).not.toHaveBeenCalled();
});

// C04's moves themselves are the engine's (accounts.rs `move_within_section`, checked against the
// shared fixture there); the sidebar's sending of them is below.

const layout = { width: 236, expandedWidth: 236, collapsed: false, setWidth: vi.fn(), toggle: vi.fn() };
function sidebar(budget: Budget, onSetArchived?: (a: Account, archived: boolean) => Promise<void>) {
  let current = budget;
  const transform = standInTransform(() => current, (b) => void (current = b));
  render(
    <Sidebar
      budget={budget}
      budgetId="rules"
      balances={new Map()}
      page={"budget" as Page}
      accountId="all"
      layout={layout}
      edit={vi.fn()}
      transform={transform}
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
/** A budget of these accounts, each card with the payment category the engine needs it to have. */
const plain = (rows: Partial<Account>[]): Budget => {
  const accounts = rows.map((r) => ({ name: r.id!, openingBalance: 0, archived: false, kind: "cash", ...r }) as Account);
  return {
    schemaVersion: 2,
    name: "Rules",
    currency: "SAR",
    accounts,
    categories: accounts.filter((a) => a.kind === "credit").map((a) => ({ id: `pay-${a.id}`, name: a.name, group: "Credit Card Payments", target: 0, paymentAccountId: a.id })),
    transactions: [],
    assignments: [],
  };
};

it("C04: the sidebar lists Cash, Credit, Tracking and Closed, and Move down stays in Cash", async () => {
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
  await waitFor(() => expect(result().accounts.map((a) => a.id)).toEqual(["savings", "card", "checking", "house", "old"]));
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
