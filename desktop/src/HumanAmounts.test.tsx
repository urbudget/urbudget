import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { AccountForm, CategoryForm, ReconcileForm, TransactionForm } from "./forms";
import { configureFormat, money } from "./format";
import { demoBudget } from "./demo.fixture";
import { parseMoney } from "./types";
import { standInTransform } from "./engineSteps.fixture";

beforeEach(() => {
  configureFormat({ currency: "EUR", numberFormat: { decimal: ",", group: "." } });
});
afterEach(() => { cleanup(); configureFormat({ currency: "SAR" }); });

it.each([{ text: "12,34", cents: 1234 }, { text: "1.234,56", cents: 123456 }])("reads $text in the full transaction form", async ({ text, cents }) => {
  const save = vi.fn();
  render(<TransactionForm budget={demoBudget()} close={() => {}} save={save} />);
  fireEvent.click(screen.getByRole("button", { name: /Inflow/ }));
  fireEvent.change(screen.getByPlaceholderText("0,00"), { target: { value: text } });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Add transaction" })));
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ amount: cents }));
  // Machine/import parsing keeps its canonical decimal-dot contract.
  expect(parseMoney("1,234.56")).toBe(123456);
});

it("accepts whole VND digits in a new transaction without adding or dropping zeros", async () => {
  const budget = { ...demoBudget(), currency: "VND" };
  configureFormat({ currency: "VND", numberFormat: { decimal: ",", group: "." } });
  const save = vi.fn();
  render(<TransactionForm budget={budget} close={() => {}} save={save} />);
  fireEvent.click(screen.getByRole("button", { name: /Inflow/ }));
  const input = screen.getByLabelText("Amount (VND)");
  let prefix = "";
  for (const digit of "12005600") {
    prefix += digit;
    fireEvent.change(input, { target: { value: prefix } });
    expect(input).toHaveProperty("value", prefix);
  }
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Add transaction" })));
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ amount: 1_200_560_000 }));
});

it("reopens a VND transaction with a whole total and preserves its fractional splits", async () => {
  const b = demoBudget();
  b.currency = "VND";
  configureFormat({ currency: b.currency, numberFormat: { decimal: ",", group: "." } });
  const transaction = { ...b.transactions[0], amount: -2500000,
    splits: [{ categoryId: "rent", amount: -2000050 }, { categoryId: "groceries", amount: -499950 }] };
  const save = vi.fn();
  render(<TransactionForm budget={b} initial={transaction} close={() => {}} save={save} />);
  const amount = screen.getByLabelText("Amount (VND)");
  expect(amount).toHaveProperty("value", "25000");
  expect(amount).toHaveProperty("placeholder", "0");
  expect(screen.getByLabelText("Split amount 1")).toHaveProperty("value", "20000,50");
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Update transaction" })));
  expect(save).toHaveBeenCalledWith(expect.objectContaining({
    amount: transaction.amount, splits: transaction.splits.map(s => expect.objectContaining(s)),
  }));
});

it("preserves unchanged localized split amounts when editing", async () => {
  const b = demoBudget();
  const transaction = { ...b.transactions[0], amount: -1234,
    splits: [{ categoryId: "rent", amount: -1000 }, { categoryId: "groceries", amount: -234 }] };
  const save = vi.fn();
  render(<TransactionForm budget={b} initial={transaction} close={() => {}} save={save} />);
  expect(screen.getByLabelText(`Amount (${b.currency})`)).toHaveProperty("value", "12,34");
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Update transaction" })));
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ amount: -1234, splits: transaction.splits.map(s => expect.objectContaining(s)) }));
});

it("works out a sum typed in the budget's decimal format", async () => {
  const save = vi.fn();
  render(<TransactionForm budget={demoBudget()} close={() => {}} save={save} />);
  fireEvent.click(screen.getByRole("button", { name: /Inflow/ }));
  fireEvent.change(screen.getByPlaceholderText("0,00"), { target: { value: "12,34 + 1" } });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Add transaction" })));
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ amount: 1334 }));
});

it("reads localized opening balances, category targets and reconciliation balances", async () => {
  const b = demoBudget();
  const saveAccount = vi.fn();
  const accountView = render(<AccountForm budget={b} initial={b.accounts[0]} close={() => {}} save={saveAccount} />);
  fireEvent.change(screen.getByLabelText("Opening balance"), { target: { value: "12,34" } });
  fireEvent.click(screen.getByRole("button", { name: "Update account" }));
  expect(saveAccount).toHaveBeenCalledWith(expect.objectContaining({ openingBalance: 1234 }));
  accountView.unmount();
  // The engine saves the category's target from the form it's sent (target_changes/form.rs).
  const transform = standInTransform(() => b);
  const categoryView = render(<CategoryForm initial={b.categories[0]} budget={b} groups={[]} close={() => {}} transform={transform} />);
  fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "12,34" } });
  await act(async () => fireEvent.submit(screen.getByLabelText("Target amount").closest("form")!));
  expect(transform.actions()).toContainEqual(expect.objectContaining({ type: "setTarget", form: expect.objectContaining({ amount: 1234 }) }));
  categoryView.unmount();
  const reconcile = vi.fn(async () => {});
  render(<ReconcileForm account={b.accounts[0]} cleared={1234} money={money} close={() => {}} save={reconcile} />);
  expect(screen.getByLabelText("Bank balance")).toHaveProperty("value", "12,34");
  await act(async () => fireEvent.submit(screen.getByLabelText("Bank balance").closest("form")!));
  expect(reconcile).toHaveBeenCalledWith(1234);
});

it("keeps the balance typed when reconciling is refused, to reconcile again", async () => {
  // Refused, an edit saves nothing (edit_history.rs): there's no adjustment to keep, and the form stays.
  const save = vi.fn().mockRejectedValueOnce(new Error("Still unavailable")).mockResolvedValue(undefined);
  const close = vi.fn();
  render(<ReconcileForm account={demoBudget().accounts[0]} cleared={10000} money={money} close={close} save={save} />);
  const balance = screen.getByLabelText("Bank balance") as HTMLInputElement;
  fireEvent.change(balance, { target: { value: "70,00" } });
  await act(async () => void fireEvent.submit(balance.closest("form")!));
  expect(await screen.findByText("Still unavailable")).toBeTruthy();
  expect(balance.disabled).toBe(false);
  expect(balance.value).toBe("70,00");
  expect(close).not.toHaveBeenCalled();
  await act(async () => void fireEvent.submit(balance.closest("form")!));
  expect(save).toHaveBeenCalledTimes(2);
  expect(save).toHaveBeenLastCalledWith(7000);
});
