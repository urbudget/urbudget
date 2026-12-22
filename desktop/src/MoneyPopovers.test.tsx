import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { coverAmount, MoveMoneyPopover } from "./MoneyPopovers";
import { demoBudget } from "./demo.fixture";
import { editableAmount, money } from "./format";
import { READY_TO_ASSIGN } from "./ui";
afterEach(cleanup);

it("covers overspending with all of it when the source has enough, else with everything the source has", () => {
  expect(coverAmount(12_000, 50_000)).toBe(12_000);
  expect(coverAmount(12_000, 12_000)).toBe(12_000);
  expect(coverAmount(12_000, 5_000)).toBe(5_000);
  // Nothing to give, or no source yet: the amount still says what's needed.
  expect(coverAmount(12_000, 0)).toBe(12_000);
  expect(coverAmount(12_000, -3_000)).toBe(12_000);
  expect(coverAmount(12_000, null)).toBe(12_000);
});

it("opens a cover from Unassigned with what Unassigned can give of the overspending", () => {
  const props = { budget: demoBudget(), anchor: { current: document.body }, source: "groceries", sourceName: "Groceries", available: -1000,
    balances: new Map<string, number>(), onMove: vi.fn(), onClose: vi.fn() };
  render(<MoveMoneyPopover {...props} readyToAssign={10000} />);
  expect((screen.getByLabelText("Amount") as HTMLInputElement).value).toBe(editableAmount(1000));
  cleanup();
  render(<MoveMoneyPopover {...props} readyToAssign={400} />);
  expect((screen.getByLabelText("Amount") as HTMLInputElement).value).toBe(editableAmount(400));
});

it("opens Assign money with the amount empty, not with all of Unassigned for one category", () => {
  const props = { budget: demoBudget(), anchor: { current: document.body }, source: READY_TO_ASSIGN, sourceName: "Unassigned",
    balances: new Map<string, number>(), onMove: vi.fn(), onClose: vi.fn() };
  render(<MoveMoneyPopover {...props} available={370000} readyToAssign={370000} />);
  expect(screen.getByText("Assign money")).toBeTruthy();
  expect((screen.getByLabelText("Amount") as HTMLInputElement).value).toBe("");
  // With the amount empty, the popover says how much there is to give out.
  expect(screen.getByText(`${money(370000)} unassigned`)).toBeTruthy();
  // Nothing is assigned until an amount is typed.
  fireEvent.click(screen.getByRole("button", { name: "Assign" }));
  expect(screen.getByRole("alert").textContent).toBe("Enter an amount above zero.");
  expect(props.onMove).not.toHaveBeenCalled();
  cleanup();
  // More assigned than there is: taking it back still opens with the shortfall.
  render(<MoveMoneyPopover {...props} available={-2500} readyToAssign={-2500} />);
  expect((screen.getByLabelText("Amount") as HTMLInputElement).value).toBe(editableAmount(2500));
  expect(screen.queryByText(/ unassigned$/)).toBeNull();
});

it("keeps a move's fields when it's refused, to move again", async () => {
  // Refused, an edit saves nothing (edit_history.rs): the fields stay as they were, and Move sends it again.
  const move = vi.fn().mockRejectedValueOnce(new Error("Still unavailable")).mockResolvedValue(undefined);
  const close = vi.fn();
  render(<MoveMoneyPopover budget={demoBudget()} anchor={{ current: document.body }} source="groceries"
    sourceName="Groceries" available={-1000} balances={new Map()} readyToAssign={10000} onMove={move} onClose={close} />);
  fireEvent.click(screen.getByRole("button", { name: "Move" }));
  await screen.findByText("Still unavailable");
  expect(screen.getByLabelText("Amount").matches(":disabled")).toBe(false);
  expect(close).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Move" }));
  await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
  expect(move).toHaveBeenCalledTimes(2);
});

it("covers from Unassigned to start with only while Unassigned has money; with none, the place is left to choose", () => {
  const onMove = vi.fn();
  const props = { budget: demoBudget(), anchor: { current: document.body }, source: "groceries", sourceName: "Groceries", available: -1000,
    balances: new Map<string, number>([["rent", 50000]]), onMove, onClose: vi.fn() };
  render(<MoveMoneyPopover {...props} readyToAssign={0} />);
  // Nothing chosen: the whole overspending, and a word on choosing where it comes from.
  expect((screen.getByLabelText("Amount") as HTMLInputElement).value).toBe(editableAmount(1000));
  expect((screen.getByRole("combobox", { name: "Take from" }) as HTMLInputElement).value).toBe("");
  // The amount is what the popover offers first, not the direction above it.
  expect(screen.getByLabelText("Amount").hasAttribute("data-autofocus")).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Move" }));
  expect(screen.getByRole("alert").textContent).toBe("Choose where the money comes from.");
  expect(onMove).not.toHaveBeenCalled();
});

it("offers a card's payment category to move money into or take it from, as the engine moves it (H-12)", () => {
  const onMove = vi.fn(async () => {});
  render(<MoveMoneyPopover budget={demoBudget()} anchor={{ current: document.body }} source="groceries" sourceName="Groceries"
    available={20000} balances={new Map([["card-payment", 0]])} readyToAssign={0} onMove={onMove} onClose={vi.fn()} />);
  const to = screen.getByRole("combobox", { name: "Move to" });
  to.focus();
  fireEvent.change(to, { target: { value: "Credit card" } });
  fireEvent.click(screen.getAllByRole("option", { name: /^Credit card/ })[0]);
  fireEvent.change(screen.getByLabelText("Amount"), { target: { value: "50" } });
  fireEvent.click(screen.getByRole("button", { name: "Move" }));
  expect(onMove).toHaveBeenCalledWith("groceries", "card-payment", 5000);
});
