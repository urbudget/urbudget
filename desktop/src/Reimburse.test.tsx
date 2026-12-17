import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ReimburseForm } from "./Reimburse";
import { paysBack, reimbursable, reimbursedOf, reimbursedTotals, spentOf } from "./reimbursements";
import type { ReimbursementDetails, ReimbursementPreview } from "./reimbursements";
import { demoBudget } from "./demo";
import { today, type Budget, type Transaction } from "./types";

afterEach(cleanup);

const dinner = (b: Budget) => b.transactions.find((t) => t.payee === "Dinner with friends")!;
/** Money back into checking, a line paying back `expense`. */
const back = (id: string, expense: string, amount: number, category = "dining"): Transaction => ({
  id,
  date: today(),
  accountId: "checking",
  payee: "Sam",
  memo: "",
  amount,
  status: "uncleared",
  splits: [{ categoryId: category, amount, reimburses: expense }],
  transferAccountId: null,
  transferStatus: null,
});

it("knows what can be paid back and how much has been", () => {
  const b = demoBudget();
  const expense = dinner(b);
  expect(reimbursable(b, expense)).toBe(true);
  expect(spentOf(expense)).toBe(18500);
  expect(reimbursedOf(b, expense)).toBeNull();
  // Income, a transfer and money the app wrote can't be.
  expect(reimbursable(b, { ...expense, amount: 100, splits: [{ categoryId: null, amount: 100 }] })).toBe(false);
  expect(reimbursable(b, { ...expense, transferAccountId: "savings", transferStatus: "uncleared", splits: [] })).toBe(false);
  expect(reimbursable(b, { ...expense, investment: "change" })).toBe(false);

  b.transactions = [...b.transactions, back("r1", expense.id, 6000)];
  expect(reimbursedOf(b, expense)).toEqual({ spent: 18500, reimbursed: 6000, full: false });
  b.transactions = [...b.transactions, back("r2", expense.id, 12500)];
  expect(reimbursedOf(b, expense)).toEqual({ spent: 18500, reimbursed: 18500, full: true });
  expect(paysBack(b, b.transactions.at(-1)!)).toEqual([expense.id]);
  // A link to an expense that's gone is inert.
  expect(paysBack({ ...b, transactions: b.transactions.filter((t) => t !== expense) }, b.transactions.at(-1)!)).toEqual([]);
  // The totals are worked out once per list of transactions.
  expect(reimbursedTotals(b)).toBe(reimbursedTotals(b));
});

it("ignores stale links on spending and transfers while keeping positive mixed splits", () => {
  const b = demoBudget();
  const expense = dinner(b);
  const outflow = back("out", expense.id, -5000);
  const transfer = { ...back("move", expense.id, 5000), transferAccountId: "savings" };
  const mixed = back("mixed", expense.id, 1000);
  mixed.splits.push({ categoryId: "dining", amount: -2000 });
  mixed.amount = -1000;
  b.transactions = [...b.transactions, outflow, transfer, mixed];
  expect(reimbursedOf(b, expense)?.reimbursed).toBe(1000);
  expect(paysBack(b, transfer)).toEqual([]);
  expect(paysBack(b, outflow)).toEqual([]);
  expect(paysBack(b, mixed)).toEqual([expense.id]);
});

function details(over: Partial<ReimbursementDetails> = {}): ReimbursementDetails {
  return {
    expenseId: "t5",
    spent: 18500,
    reimbursed: 0,
    remaining: 18500,
    reimbursements: [],
    candidates: [],
    accountId: "credit",
    ...over,
  };
}
function setup(read: ReimbursementDetails = details()) {
  const budget = demoBudget();
  const expense = dinner(budget);
  const record = vi.fn(async () => {});
  const reverse = vi.fn(async () => {});
  const close = vi.fn();
  render(<ReimburseForm budget={budget} expense={expense} load={async () => read} record={record} preview={vi.fn()} reverse={reverse} close={close} />);
  return { expense, record, reverse, close };
}

it("records the whole amount as a new deposit by default", async () => {
  const { expense, record } = setup();
  expect(screen.getByText("Dinner with friends")).toBeTruthy();
  const button = await screen.findByRole("button", { name: "Record 185.00 SAR" });
  expect(screen.getByRole("radio", { name: /Full/ })).toHaveProperty("checked", true);
  expect(screen.getByText(/money back into Dining out/)).toBeTruthy();
  const account = screen.getByRole("combobox", { name: "Into account" });
  expect(account).toHaveProperty("value", expense.accountId);
  expect(screen.getByRole("combobox", { name: "From" })).toHaveProperty("value", expense.payee);
  fireEvent.change(account, { target: { value: "checking" } });
  fireEvent.change(screen.getByPlaceholderText("Who paid you back"), { target: { value: " Sam " } });
  fireEvent.click(button);
  await waitFor(() => expect(record).toHaveBeenCalled());
  expect(record).toHaveBeenCalledWith({
    expenseId: expense.id,
    amount: 18500,
    deposit: expect.objectContaining({ accountId: "checking", date: today(), payee: "Sam", memo: "" }),
  });
});

it("keeps the chosen account when reimbursement details refresh", async () => {
  const budget = demoBudget();
  const expense = dinner(budget);
  const view = (remaining: number) => (
    <ReimburseForm budget={{ ...budget, transactions: [...budget.transactions] }} expense={expense}
      load={async () => details({ remaining })} record={vi.fn()} preview={vi.fn()} reverse={vi.fn()} close={vi.fn()} />
  );
  const { rerender } = render(view(18500));
  const account = await screen.findByRole("combobox", { name: "Into account" });
  expect(account).toHaveProperty("value", expense.accountId);
  fireEvent.change(account, { target: { value: "checking" } });
  rerender(view(12500));
  await screen.findByRole("button", { name: "Record 125.00 SAR" });
  expect(screen.getByRole("combobox", { name: "Into account" })).toHaveProperty("value", "checking");
});

it("picks who paid it back from the payees, as the transaction form does", async () => {
  const budget = demoBudget();
  const expense = dinner(budget);
  budget.transactions = [...budget.transactions, { ...back("old", "", 2000), id: "sam", payee: "Samira Haddad", splits: [{ categoryId: null, amount: 2000 }] }];
  const record = vi.fn(async () => {});
  render(<ReimburseForm budget={budget} expense={expense} load={async () => details()} record={record} preview={vi.fn()} reverse={vi.fn()} close={vi.fn()} />);
  const button = await screen.findByRole("button", { name: "Record 185.00 SAR" });
  const from = screen.getByRole("combobox", { name: "From" }) as HTMLInputElement;
  fireEvent.change(from, { target: { value: "sami" } });
  expect(screen.getByRole("option", { name: "Samira Haddad" })).toBeTruthy();
  fireEvent.keyDown(from, { key: "Enter" });
  expect(from.value).toBe("Samira Haddad");
  fireEvent.click(button);
  await waitFor(() => expect(record).toHaveBeenCalled());
  expect(record).toHaveBeenCalledWith(expect.objectContaining({ deposit: expect.objectContaining({ payee: "Samira Haddad" }) }));
});

it("takes part of it, says what's left, and won't take more than that", async () => {
  const { record } = setup(details({ reimbursed: 6000, remaining: 12500, reimbursements: [{ transactionId: "r1", date: "2026-11-02", accountId: "checking", payee: "Sam", memo: "", amount: 6000 }] }));
  await screen.findByText("60.00 SAR of 185.00 SAR reimbursed");
  const amount = screen.getByLabelText("Amount that came back");
  fireEvent.change(amount, { target: { value: "50" } });
  expect(screen.getByRole("radio", { name: /Partial/ })).toHaveProperty("checked", true);
  expect(screen.getByText("75.00 SAR left to reimburse after this")).toBeTruthy();
  fireEvent.change(amount, { target: { value: "200" } });
  expect(screen.getByText("That's more than the 125.00 SAR left to reimburse.")).toBeTruthy();
  expect(screen.getByRole("button", { name: /^Record/ })).toHaveProperty("disabled", true);
  fireEvent.change(amount, { target: { value: "50" } });
  fireEvent.click(screen.getByRole("button", { name: "Record 50.00 SAR" }));
  await waitFor(() => expect(record).toHaveBeenCalledWith(expect.objectContaining({ amount: 5000 })));
});

it("points out a recorded deposit that matches, and uses only what a smaller one has", async () => {
  const candidates = [
    { transactionId: "d1", date: "2026-11-20", accountId: "checking", payee: "Sam", memo: "", amount: 18500, free: 18500, exact: true },
    { transactionId: "d2", date: "2026-11-21", accountId: "savings", payee: "", memo: "", amount: 30000, free: 4000, exact: false },
  ];
  const { expense, record } = setup(details({ candidates }));
  // A new deposit stays the choice until the match is used.
  await screen.findByText(/185.00 SAR from Sam on .* matches\./);
  fireEvent.click(screen.getByRole("button", { name: "Use it" }));
  expect(screen.getByRole("radio", { name: "Already recorded" })).toHaveProperty("ariaChecked", "true");
  const list = screen.getByRole("radiogroup", { name: "Already recorded" });
  expect(within(list).getByText("Match")).toBeTruthy();
  expect(within(list).getByText(/40.00 SAR left/)).toBeTruthy();
  fireEvent.click(within(list).getByRole("radio", { name: /No payee/ }));
  expect(screen.getByText("This deposit covers 40.00 SAR of it.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Record 40.00 SAR" }));
  await waitFor(() => expect(record).toHaveBeenCalledWith({ expenseId: expense.id, amount: 4000, existingId: "d2" }));
});

it("shows an expense paid back in full, and unlinks one of its reimbursements", async () => {
  const { reverse, close } = setup(
    details({ reimbursed: 18500, remaining: 0, reimbursements: [{ transactionId: "r1", date: "2026-11-02", accountId: "checking", payee: "", memo: "", amount: 18500 }] }),
  );
  await screen.findByText("Reimbursed in full");
  expect(screen.queryByRole("button", { name: /^Record/ })).toBeNull();
  // A reimbursement without a payee goes by its account.
  expect(screen.getByText("Everyday account", { selector: ".reimburse-so-far strong" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  await waitFor(() => expect(reverse).toHaveBeenCalledWith("r1", false));
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect(close).toHaveBeenCalled();
});

it("asks for a receiving account when the original is closed", async () => {
  setup(details({ accountId: null }));
  const picker = await screen.findByRole("combobox", { name: "Into account" });
  expect(picker).toHaveProperty("value", "");
  const record = screen.getByRole("button", { name: /^Record/ });
  expect(record).toHaveProperty("disabled", true);
  fireEvent.change(picker, { target: { value: "checking" } });
  expect(record).toHaveProperty("disabled", false);
});

it.each(["delete", "choose"] as const)("confirms the deposit before deletion (%s)", async (reversal) => {
  const { reverse } = setup(details({ reimbursed: 18500, remaining: 0, reimbursements: [
    { transactionId: "back", date: today(), accountId: "credit", payee: "Sam", memo: "", amount: 18500, reversal },
  ] }));
  const open = await screen.findByRole("button", { name: reversal === "delete" ? "Delete…" : "Undo" });
  fireEvent.click(open);
  expect(reverse).not.toHaveBeenCalled();
  expect(!!screen.queryByRole("button", { name: "Unlink" })).toBe(reversal === "choose");
  fireEvent.click(screen.getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(reverse).toHaveBeenCalledWith("back", true));
});

it("says why it can't read the expense", async () => {
  const budget = demoBudget();
  render(
    <ReimburseForm
      budget={budget}
      expense={dinner(budget)}
      load={() => Promise.reject(new Error("That transaction no longer exists."))}
      record={vi.fn()}
      preview={vi.fn()} reverse={vi.fn()}
      close={vi.fn()}
    />,
  );
  expect((await screen.findByRole("alert")).textContent).toBe("That transaction no longer exists.");
});

it("asks before recording with less detail, and asks again when what it showed changed", async () => {
  const budget = demoBudget();
  const expense = dinner(budget);
  const shown = (key: string): ReimbursementPreview => ({
    allocations: [{ categoryId: "dining", amount: 18500 }],
    lineCount: 100,
    fullLineCount: 101,
    reducedDetail: true,
    previewKey: key,
  });
  const record = vi
    .fn()
    .mockRejectedValueOnce(new Error("CONFIRM_REDUCED_DETAIL: This deposit can only take 100 lines."))
    .mockRejectedValueOnce(new Error("STALE_PREVIEW: The expense, the deposit or what came back has changed."))
    .mockResolvedValueOnce(undefined);
  const preview = vi.fn().mockResolvedValueOnce(shown("first")).mockResolvedValueOnce(shown("second"));
  render(<ReimburseForm budget={budget} expense={expense} load={async () => details()} record={record} preview={preview} reverse={vi.fn()} close={vi.fn()} />);
  fireEvent.click(await screen.findByRole("button", { name: "Record 185.00 SAR" }));
  // Nothing written: the engine's preview is read and the person is asked.
  const asked = await screen.findByRole("region", { name: "Less detail" });
  expect(asked.textContent).toContain("can only take 100 lines");
  expect(within(asked).getByText("Dining out")).toBeTruthy();
  expect(record).toHaveBeenCalledTimes(1);
  expect(record.mock.calls[0][0]).not.toHaveProperty("confirmedPreviewKey");
  fireEvent.click(screen.getByRole("button", { name: "Confirm and record 185.00 SAR" }));
  // The confirmation no longer holds: read afresh, ask again, no code on screen, no retry.
  expect(await screen.findByRole("alert")).toHaveProperty("textContent", expect.stringContaining("changed since you checked"));
  expect(screen.queryByText(/STALE_PREVIEW|CONFIRM_REDUCED_DETAIL/)).toBeNull();
  expect(record).toHaveBeenCalledTimes(2);
  expect(record.mock.calls[1][0]).toMatchObject({ confirmedPreviewKey: "first" });
  expect(preview).toHaveBeenCalledTimes(2);
  fireEvent.click(await screen.findByRole("button", { name: "Confirm and record 185.00 SAR" }));
  await waitFor(() => expect(record).toHaveBeenCalledTimes(3));
  expect(record.mock.calls[2][0]).toMatchObject({ confirmedPreviewKey: "second" });
});
