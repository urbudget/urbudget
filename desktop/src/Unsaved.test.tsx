import { useState } from "react";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { AccountForm, Modal, ReconcileForm, ScheduleDialog, TransactionForm, typedInRow } from "./forms";
import { TargetEditor } from "./TargetEditor";
import type { Category } from "./types";
import { CancelButton, Unsaved } from "./Unsaved";
import { demoBudget } from "./demo.fixture";
import { CardPaymentForm } from "./CardPayment";
import { money } from "./format";

afterEach(() => { cleanup(); localStorage.clear(); });

const question = () => screen.queryByRole("dialog", { name: "Discard your changes?" });
const answer = (name: string) => fireEvent.click(within(question()!).getByRole("button", { name }));

function Form({ close, late = false }: { close: () => void; late?: boolean }) {
  const [text, setText] = useState("Rent");
  const [ready, setReady] = useState(!late);
  return (
    <Modal title="Form" close={close}>
      <Unsaved draft={{ text }} ready={ready} />
      <input aria-label="Name" value={text} onChange={(e) => setText(e.target.value)} />
      <button type="button" onClick={() => { setText("Read later"); setReady(true); }}>Read</button>
      <button type="button" onClick={close}>Save</button>
      <CancelButton />
    </Modal>
  );
}
const ways: [string, () => void][] = [
  ["Escape", () => fireEvent.keyDown(document, { key: "Escape" })],
  ["a click outside", () => fireEvent.mouseDown(document.querySelector(".modal-shade")!)],
  ["the X", () => fireEvent.click(screen.getByRole("button", { name: "Close dialog" }))],
  ["Cancel", () => fireEvent.click(screen.getByRole("button", { name: "Cancel" }))],
];

it.each(ways)("closes a form as it opened at once, and asks before %s loses what was typed", (_name, leave) => {
  const close = vi.fn();
  const view = render(<Form close={close} />);
  leave();
  expect(close).toHaveBeenCalledTimes(1);
  expect(question()).toBeNull();
  view.unmount();
  close.mockClear();
  render(<Form close={close} />);
  const field = screen.getByRole("textbox", { name: "Name" });
  fireEvent.change(field, { target: { value: "Rent and bills" } });
  field.focus();
  leave();
  expect(close).not.toHaveBeenCalled();
  // Keep editing is where the focus starts, and what a second Escape does; the field has it again after.
  expect(document.activeElement).toBe(within(question()!).getByRole("button", { name: "Keep editing" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(question()).toBeNull();
  expect(close).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(field);
  expect((field as HTMLInputElement).value).toBe("Rent and bills");
  leave();
  answer("Discard");
  expect(close).toHaveBeenCalledTimes(1);
  expect(question()).toBeNull();
});

it("asks nothing once the text is back as it was, nor when the form saves", () => {
  const close = vi.fn();
  render(<Form close={close} />);
  const field = screen.getByRole("textbox", { name: "Name" });
  fireEvent.change(field, { target: { value: "x" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(question()).toBeNull();
  expect(close).toHaveBeenCalledTimes(1);
  fireEvent.change(field, { target: { value: "Rent" } });
  fireEvent.keyDown(document, { key: "Escape" });
  expect(question()).toBeNull();
  expect(close).toHaveBeenCalledTimes(2);
});

it("counts from the values a form reads as it opens", () => {
  const close = vi.fn();
  render(<Form close={close} late />);
  fireEvent.click(screen.getByRole("button", { name: "Read" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(close).toHaveBeenCalledTimes(1);
});

it("guards the transaction, schedule, account, reconcile and card payment forms, each by what was typed in it", async () => {
  const budget = demoBudget();
  const close = vi.fn();
  const check = async (typeIn: () => void) => {
    fireEvent.keyDown(document, { key: "Escape" });
    expect(close).toHaveBeenCalledTimes(1);
    close.mockClear();
    typeIn();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(close).not.toHaveBeenCalled();
    answer("Discard");
    expect(close).toHaveBeenCalledTimes(1);
    close.mockClear();
    cleanup();
  };
  const type = (name: string | RegExp, value: string) => fireEvent.change(screen.getByRole("textbox", { name }), { target: { value } });
  render(<TransactionForm budget={budget} close={close} save={vi.fn()} />);
  await check(() => type(/Amount/, "12.50"));
  render(<TransactionForm budget={budget} initial={budget.transactions[0]} close={close} save={vi.fn()} />);
  await check(() => type(/^(Memo|Note)/, "Kept the receipt"));
  render(<ScheduleDialog budget={budget} close={close} save={vi.fn()} />);
  await check(() => fireEvent.change(screen.getByRole("combobox", { name: "Repeat frequency" }), { target: { value: "weekly" } }));
  render(<AccountForm budget={budget} initial={budget.accounts[0]} close={close} save={vi.fn()} />);
  await check(() => type("Account name", "Everyday"));
  render(<ReconcileForm account={budget.accounts[0]} cleared={1000} money={money} close={close} save={vi.fn()} />);
  await check(() => type("Bank balance", "12"));
  const quote = { owed: 5000, aside: 2000, sources: ["checking"], defaultSource: "checking", cardEligible: true, revision: "r" };
  render(<CardPaymentForm budget={budget} card={budget.accounts.find((a) => a.kind === "credit")!} balances={new Map()} preview={vi.fn(async () => quote) as never} close={close} pay={vi.fn()} />);
  await screen.findByRole("button", { name: /^Pay 20/ });
  // What the engine filled in as it opened isn't something typed.
  await check(() => type("Memo", "December"));
});

it("asks at once for a row's draft carried into the dialog, only when something was typed in the row", () => {
  const saved = demoBudget().transactions[0];
  expect(typedInRow({ ...saved, flag: null }, saved)).toBe(false);
  expect(typedInRow({ ...saved, payee: "Another" }, saved)).toBe(true);
  const blank = { ...saved, payee: "", memo: "", amount: 0, flag: null, transferAccountId: null, splits: [{ categoryId: null, amount: 0 }] };
  expect(typedInRow(blank)).toBe(false);
  expect(typedInRow({ ...blank, payee: "Shop" })).toBe(true);
});

it("asks before a target's Cancel, which isn't a dialog's", async () => {
  const budget = demoBudget();
  const onOpenChange = vi.fn();
  render(<TargetEditor budget={budget} category={budget.categories.find((c) => c.id === "groceries") as Category} transform={vi.fn()} open onOpenChange={onOpenChange} onSaved={vi.fn()} month="2026-10" currentMonth="2026-10" />);
  fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "777" } });
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(onOpenChange).not.toHaveBeenCalled();
  answer("Keep editing");
  expect((screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value).toBe("777");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  answer("Discard");
  expect(onOpenChange).toHaveBeenCalledWith(false);
});
