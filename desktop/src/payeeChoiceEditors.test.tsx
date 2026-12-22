import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import fixture from "../../shared/fixtures/payee-choices.json";
import { ScheduleDialog, TransactionForm } from "./forms";
import { TransactionEditor } from "./TransactionRow";
import type { PayeeChoices } from "./payeeChoice";
import { api } from "./bridge";
import { settled } from "./testEngine";
import { editableAmount } from "./format";
import type { Budget, Schedule, Split, Transaction } from "./types";

// B01, B04 (Requests 42, 45) and A16 (Request 35) in both desktop editors, on the shared budget
// (shared/fixtures/payee-choices.json): Electricity is Bills, Corner Market Groceries, and a new
// payee has nothing to suggest.
afterEach(cleanup);
const budget = () => structuredClone(fixture.budget) as unknown as Budget;

const choose = (field: HTMLElement, typed: string, option: string | RegExp) => {
  fireEvent.change(field, { target: { value: typed } });
  fireEvent.click(screen.getByRole("option", { name: option }));
};
/** A name typed and left, with nothing chosen from the list. */
const typeAndLeave = (field: HTMLElement, text: string) => {
  fireEvent.change(field, { target: { value: text } });
  fireEvent.blur(field);
};
/** Chosen from the list by pointer, searched by its first word (the same text as shown opens nothing). */
const pickCategory = (field: HTMLElement, name: string) => choose(field, name.split(" ")[0], new RegExp(`^${name}`));
const clearCategory = (field: HTMLElement) => {
  fireEvent.change(field, { target: { value: "" } });
  fireEvent.blur(field);
};

/** The register's row editor, once the engine's answers for the budget are in. */
async function inline(b = budget(), initial?: Transaction) {
  const onSave = vi.fn(async (_t: Transaction) => {});
  const onMore = vi.fn();
  render(<TransactionEditor budget={b} accountId="checking" initial={initial} onSave={onSave} onCancel={() => {}} onMore={onMore} />);
  await settled();
  return { onSave, onMore, payee: screen.getByRole("combobox", { name: "Payee" }) };
}
const inlineCategory = () => screen.getByRole("combobox", { name: "Category" });
const saveInline = async (onSave: ReturnType<typeof vi.fn>, another = false) => {
  fireEvent.click(screen.getByRole("button", { name: another ? "Save & add another" : "Save" }));
  await waitFor(() => expect(onSave).toHaveBeenCalled());
  return onSave.mock.calls.at(-1)![0] as Transaction;
};

/** The full form, once the engine's answers for the budget are in. */
async function form(b = budget(), initial?: Transaction, isNew = !initial) {
  const save = vi.fn();
  render(<TransactionForm budget={b} initial={initial} isNew={isNew} close={() => {}} save={save} />);
  await settled();
  return { save, payee: () => screen.getByRole("combobox", { name: "Payee" }) };
}
const formCategory = () => screen.getByRole("combobox", { name: "Category 1" });
const submitForm = async (save: ReturnType<typeof vi.fn>, label = "Add transaction") => {
  await act(async () => fireEvent.click(screen.getByRole("button", { name: label })));
  expect(save).toHaveBeenCalled();
  return save.mock.calls.at(-1)![0] as Transaction;
};

// B01 and B04 on the register's row.

it("inline, pointer: an untouched suggestion follows the corrected payee, then clears", async () => {
  const { payee, onSave } = await inline();
  choose(payee, "Elec", "Electricity");
  expect(inlineCategory()).toHaveProperty("value", "Bills & utilities");
  choose(payee, "Corner M", "Corner Market");
  expect(inlineCategory()).toHaveProperty("value", "Groceries");
  typeAndLeave(payee, "Brand new shop");
  expect(inlineCategory()).toHaveProperty("value", "");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "12" } });
  const saved = await saveInline(onSave);
  expect(saved.splits).toEqual([{ categoryId: null, unassigned: false, amount: -1200 }]);
});

it("inline, keyboard: Enter and Tab on a payee fill in its category, and Tab stops at one that isn't settled", async () => {
  const { payee } = await inline();
  fireEvent.change(payee, { target: { value: "Electr" } });
  fireEvent.keyDown(payee, { key: "Enter" });
  expect(inlineCategory()).toHaveProperty("value", "Bills & utilities");
  fireEvent.change(payee, { target: { value: "Corner Mar" } });
  fireEvent.keyDown(payee, { key: "Tab" });
  expect(inlineCategory()).toHaveProperty("value", "Groceries");
  // Corner Market has had two categories lately: Tab stops there to have it checked.
  await waitFor(() => expect(document.activeElement).toBe(inlineCategory()));
  // A new name typed and tabbed out of has nothing to suggest, and clears the last one.
  payee.focus();
  fireEvent.change(payee, { target: { value: "Brand new shop" } });
  fireEvent.keyDown(payee, { key: "Tab" });
  expect(inlineCategory()).toHaveProperty("value", "");
});

it("inline: a category chosen by hand stays when the payee is corrected, even the one suggested", async () => {
  const { payee, onSave } = await inline();
  choose(payee, "Elec", "Electricity");
  pickCategory(inlineCategory(), "Gifts");
  choose(payee, "Corner M", "Corner Market");
  expect(inlineCategory()).toHaveProperty("value", "Gifts");
  typeAndLeave(payee, "Brand new shop");
  expect(inlineCategory()).toHaveProperty("value", "Gifts");
  cleanup();
  // The suggestion itself, chosen again by hand (the review's manual Bills).
  const second = await inline();
  choose(second.payee, "Elec", "Electricity");
  pickCategory(inlineCategory(), "Bills & utilities");
  choose(second.payee, "Corner M", "Corner Market");
  expect(inlineCategory()).toHaveProperty("value", "Bills & utilities");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "5" } });
  expect((await saveInline(second.onSave)).splits[0].categoryId).toBe("bills");
  expect(onSave).not.toHaveBeenCalled();
});

it("inline: saving straight after typing a payee saves that payee's category, not the last one's", async () => {
  const { payee, onSave } = await inline();
  choose(payee, "Elec", "Electricity");
  fireEvent.change(payee, { target: { value: "Corner Market" } });
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "8" } });
  fireEvent.keyDown(screen.getByLabelText("Outflow"), { key: "Enter" });
  await waitFor(() => expect(onSave).toHaveBeenCalled());
  expect(onSave.mock.calls[0][0].splits[0].categoryId).toBe("groceries");
});

it("inline: Save & add another starts the next one clean", async () => {
  const { payee, onSave } = await inline();
  choose(payee, "Elec", "Electricity");
  pickCategory(inlineCategory(), "Gifts");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "9" } });
  expect((await saveInline(onSave, true)).splits[0].categoryId).toBe("gifts");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Payee" })).toHaveProperty("value", ""));
  expect(inlineCategory()).toHaveProperty("value", "");
  const next = screen.getByRole("combobox", { name: "Payee" });
  choose(next, "Corner M", "Corner Market");
  expect(inlineCategory()).toHaveProperty("value", "Groceries");
  typeAndLeave(next, "Brand new shop");
  expect(inlineCategory()).toHaveProperty("value", "");
});

it("inline: money in or out looks the payee up again, and a deleted payee clears its suggestion", async () => {
  const { payee } = await inline();
  choose(payee, "Amaz", "Amazon");
  expect(inlineCategory()).toHaveProperty("value", "Gifts");
  fireEvent.change(screen.getByLabelText("Inflow"), { target: { value: "15" } });
  expect(inlineCategory()).toHaveProperty("value", "To Unassigned");
  fireEvent.change(screen.getByLabelText("Inflow"), { target: { value: "" } });
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "15" } });
  expect(inlineCategory()).toHaveProperty("value", "Gifts");
  typeAndLeave(payee, "");
  expect(inlineCategory()).toHaveProperty("value", "");
});

it("inline: the engine's late answer changes nothing after the category was cleared by hand", async () => {
  let answer!: (c: PayeeChoices) => void;
  vi.mocked(api.payeeChoices).mockImplementation(() => new Promise<PayeeChoices>((done) => (answer = done)));
  const { payee, onSave } = await inline();
  choose(payee, "Elec", "Electricity");
  // Waiting for the engine: nothing yet.
  expect(inlineCategory()).toHaveProperty("value", "");
  pickCategory(inlineCategory(), "Gifts");
  clearCategory(inlineCategory());
  await act(async () => answer(fixture.projection as unknown as PayeeChoices));
  expect(inlineCategory()).toHaveProperty("value", "");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "3" } });
  const saved = await saveInline(onSave);
  expect(saved.splits).toEqual([{ categoryId: null, unassigned: false, amount: -300 }]);
  // Cleared on purpose: a payee rule must not fill it in on save (brief 03b's hint).
  expect(saved).toHaveProperty("keepCategory", true);
});

it("keepCategory: sent only for a new entry's category cleared by hand (brief 03b), from the row and the form", async () => {
  // Never chosen: a rule may still fill it.
  let row = await inline();
  typeAndLeave(row.payee, "Brand new shop");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "5" } });
  expect(await saveInline(row.onSave)).not.toHaveProperty("keepCategory");
  cleanup();
  // A suggestion taken and then cleared by hand.
  row = await inline();
  choose(row.payee, "Elec", "Electricity");
  clearCategory(inlineCategory());
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "5" } });
  expect(await saveInline(row.onSave)).toMatchObject({ keepCategory: true, splits: [{ categoryId: null }] });
  cleanup();
  // A saved transaction edited: the engine never fills one on an edit, so nothing is said.
  const b = budget();
  row = await inline(b, b.transactions.find((t) => t.id === "a1")!);
  clearCategory(inlineCategory());
  expect(await saveInline(row.onSave)).not.toHaveProperty("keepCategory");
  cleanup();

  const { payee, save } = await form();
  choose(payee(), "Elec", "Electricity");
  clearCategory(formCategory());
  fireEvent.change(screen.getByLabelText("Amount (SAR)"), { target: { value: "4" } });
  expect(await submitForm(save)).toMatchObject({ keepCategory: true, splits: [{ categoryId: null }] });
  cleanup();
  const untouched = await form();
  typeAndLeave(untouched.payee(), "Brand new shop");
  fireEvent.change(screen.getByLabelText("Amount (SAR)"), { target: { value: "4" } });
  expect(await submitForm(untouched.save)).not.toHaveProperty("keepCategory");
});

it("inline: a lookup waiting for the engine takes its answer when it comes", async () => {
  let answer!: (c: PayeeChoices) => void;
  vi.mocked(api.payeeChoices).mockImplementation(() => new Promise<PayeeChoices>((done) => (answer = done)));
  const { payee } = await inline();
  choose(payee, "Elec", "Electricity");
  choose(payee, "Corner M", "Corner Market");
  await act(async () => answer(fixture.projection as unknown as PayeeChoices));
  expect(inlineCategory()).toHaveProperty("value", "Groceries");
});

it("inline: a saved transaction keeps its own category when its payee changes", async () => {
  const b = budget();
  const own = b.transactions.find((t) => t.id === "a1")!;
  await inline(b, own);
  const payee = screen.getByRole("combobox", { name: "Payee" });
  choose(payee, "Elec", "Electricity");
  expect(inlineCategory()).toHaveProperty("value", "Gifts");
});

it("inline to the full form: the form knows a suggestion from a choice made by hand", async () => {
  const b = budget();
  const first = await inline(b);
  choose(first.payee, "Elec", "Electricity");
  fireEvent.click(screen.getByRole("button", { name: "More options" }));
  const draft = first.onMore.mock.calls[0][0] as Transaction;
  cleanup();
  const { payee } = await form(b, draft, true);
  expect(formCategory()).toHaveProperty("value", "Bills & utilities");
  choose(payee(), "Corner M", "Corner Market");
  expect(formCategory()).toHaveProperty("value", "Groceries");
  cleanup();
  const second = await inline(b);
  choose(second.payee, "Elec", "Electricity");
  pickCategory(inlineCategory(), "Gifts");
  fireEvent.click(screen.getByRole("button", { name: "More options" }));
  const chosen = second.onMore.mock.calls[0][0] as Transaction;
  cleanup();
  const again = await form(b, chosen, true);
  choose(again.payee(), "Corner M", "Corner Market");
  expect(formCategory()).toHaveProperty("value", "Gifts");
});

// B01 and B04 in the full form: the same suggestions, saved the same.

it("full form, pointer and keyboard: the same suggestions as the row, saved the same", async () => {
  const { payee, save } = await form();
  choose(payee(), "Elec", "Electricity");
  expect(formCategory()).toHaveProperty("value", "Bills & utilities");
  fireEvent.change(payee(), { target: { value: "Corner Mar" } });
  fireEvent.keyDown(payee(), { key: "Enter" });
  expect(formCategory()).toHaveProperty("value", "Groceries");
  typeAndLeave(payee(), "Brand new shop");
  expect(formCategory()).toHaveProperty("value", "");
  choose(payee(), "Elec", "Electricity");
  fireEvent.change(screen.getByLabelText("Amount (SAR)"), { target: { value: "90" } });
  expect((await submitForm(save)).splits).toEqual([expect.objectContaining({ categoryId: "bills", amount: -9000 })]);
});

it("full form: a choice by hand stays; money in looks an untouched one up again", async () => {
  const { payee, save } = await form();
  choose(payee(), "Amaz", "Amazon");
  expect(formCategory()).toHaveProperty("value", "Gifts");
  fireEvent.click(screen.getByRole("button", { name: /Inflow/ }));
  expect(formCategory()).toHaveProperty("value", "To Unassigned");
  fireEvent.click(screen.getByRole("button", { name: /Outflow/ }));
  pickCategory(formCategory(), "Bills & utilities");
  choose(payee(), "Corner M", "Corner Market");
  expect(formCategory()).toHaveProperty("value", "Bills & utilities");
  typeAndLeave(payee(), "");
  expect(formCategory()).toHaveProperty("value", "Bills & utilities");
  fireEvent.change(screen.getByLabelText("Amount (SAR)"), { target: { value: "4" } });
  expect((await submitForm(save)).splits[0].categoryId).toBe("bills");
});

it("full form: submitting straight after typing a payee saves that payee's category", async () => {
  const { payee, save } = await form();
  choose(payee(), "Elec", "Electricity");
  fireEvent.change(payee(), { target: { value: "Brand new shop" } });
  fireEvent.change(screen.getByLabelText("Amount (SAR)"), { target: { value: "4" } });
  expect((await submitForm(save)).splits).toEqual([expect.objectContaining({ categoryId: null, unassigned: false })]);
});

// A16: a split's lines keep their own records.

const record = (): Transaction => ({
  id: "t1",
  date: "2026-11-02",
  accountId: "checking",
  payee: "Electricity",
  memo: "",
  amount: -9000,
  status: "cleared",
  splits: [{ id: "s1", categoryId: "bills", amount: -9000, memo: "meter", bankImportIds: ["bank-1"], subcategoryId: "sc-x" } as Split],
  transferAccountId: null,
  transferStatus: null,
});
const unique = ["id", "bankImportIds", "subcategoryId", "reimburses", "reimbursementDeposit", "loanAllocations", "loanCharge", "legId"];
const carriesNothing = (s: Split) => unique.forEach((k) => expect(s).not.toHaveProperty(k));

it("A16 inline: the first line is the saved one and a new line starts clean", async () => {
  const { onSave } = await inline(budget(), record());
  fireEvent.click(screen.getByRole("button", { name: "Split" }));
  expect(screen.getByLabelText("Memo 1")).toHaveProperty("value", "meter");
  pickCategory(screen.getByRole("combobox", { name: "Category 2" }), "Groceries");
  fireEvent.change(screen.getByLabelText("Line 1 Outflow"), { target: { value: "60" } });
  fireEvent.change(screen.getByLabelText("Line 2 Outflow"), { target: { value: "30" } });
  const [first, second] = (await saveInline(onSave)).splits;
  expect(first).toEqual({ id: "s1", categoryId: "bills", amount: -6000, memo: "meter", bankImportIds: ["bank-1"], subcategoryId: "sc-x" });
  carriesNothing(second);
});

it("A16 inline: taking the first line away leaves the other line, without the first one's records", async () => {
  const { onSave } = await inline(budget(), record());
  fireEvent.click(screen.getByRole("button", { name: "Split" }));
  pickCategory(screen.getByRole("combobox", { name: "Category 2" }), "Groceries");
  fireEvent.click(screen.getByRole("button", { name: "Remove line 1" }));
  expect(inlineCategory()).toHaveProperty("value", "Groceries");
  const saved = await saveInline(onSave);
  expect(saved.splits).toEqual([{ categoryId: "groceries", amount: -9000 }]);
  expect(saved.id).toBe("t1");
});

it("A16 inline: taking the new line away keeps the saved line whole", async () => {
  const { onSave } = await inline(budget(), record());
  fireEvent.click(screen.getByRole("button", { name: "Split" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove line 2" }));
  expect((await saveInline(onSave)).splits).toEqual([record().splits[0]]);
});

it("A16 inline: a line's other category drops the old one's subcategory", async () => {
  const { onSave } = await inline(budget(), record());
  pickCategory(inlineCategory(), "Groceries");
  expect((await saveInline(onSave)).splits).toEqual([{ id: "s1", categoryId: "groceries", amount: -9000, memo: "meter", bankImportIds: ["bank-1"] }]);
});

it("A16 inline: rows keep their own fields when one above goes, and a retry saves the same lines", async () => {
  const b = budget();
  const t = { ...record(), splits: [
    { id: "s1", categoryId: "bills", amount: -3000, memo: "one" },
    { id: "s2", categoryId: "groceries", amount: -3000, memo: "two", reimburses: "x" },
    { id: "s3", categoryId: "gifts", amount: -3000, memo: "three" },
  ] as Split[] };
  const onSave = vi.fn().mockRejectedValueOnce(new Error("disk full")).mockResolvedValue(undefined);
  render(<TransactionEditor budget={b} accountId="checking" initial={t} onSave={onSave} onCancel={() => {}} onMore={() => {}} />);
  const second = screen.getByLabelText("Memo 2");
  fireEvent.click(screen.getByRole("button", { name: "Remove line 1" }));
  // The same row, now first: not the first row's fields given the second line's values.
  expect(screen.getByLabelText("Memo 1")).toBe(second);
  fireEvent.change(screen.getByLabelText("Line 2 Outflow"), { target: { value: "60" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("disk full"));
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  expect(onSave.mock.calls[1][0].splits).toEqual(onSave.mock.calls[0][0].splits);
  expect(onSave.mock.calls[1][0].splits).toEqual([
    { id: "s2", categoryId: "groceries", amount: -3000, memo: "two", reimburses: "x" },
    { id: "s3", categoryId: "gifts", amount: -6000, memo: "three" },
  ]);
});

it("A16 inline: Save & add another forgets the last transaction's line", async () => {
  const { payee, onSave } = await inline();
  choose(payee, "Elec", "Electricity");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "9" } });
  fireEvent.click(screen.getByRole("button", { name: "Split" }));
  fireEvent.change(screen.getByLabelText("Memo 1"), { target: { value: "meter" } });
  fireEvent.click(screen.getByRole("button", { name: "Remove line 2" }));
  expect((await saveInline(onSave, true)).splits).toEqual([{ categoryId: "bills", memo: "meter", amount: -900 }]);
  const next = await waitFor(() => {
    const field = screen.getByRole("combobox", { name: "Payee" });
    expect(field).toHaveProperty("value", "");
    return field;
  });
  choose(next, "Corner M", "Corner Market");
  fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "4" } });
  expect((await saveInline(onSave)).splits).toEqual([{ categoryId: "groceries", amount: -400 }]);
});

it("A16 full form: split, take the first line away and collapse, then the saved line whole", async () => {
  const { save } = await form(budget(), record());
  fireEvent.click(screen.getByRole("button", { name: "Split transaction" }));
  pickCategory(screen.getByRole("combobox", { name: "Category 2" }), "Groceries");
  fireEvent.change(screen.getByLabelText("Split amount 2"), { target: { value: "30" } });
  fireEvent.change(screen.getByLabelText("Split amount 1"), { target: { value: "60" } });
  fireEvent.click(screen.getByRole("button", { name: "Remove split 1" }));
  expect(formCategory()).toHaveProperty("value", "Groceries");
  const collapsed = await submitForm(save, "Update transaction");
  expect(collapsed.splits).toEqual([{ categoryId: "groceries", amount: -9000, memo: "", payee: "" }]);
  cleanup();
  const again = await form(budget(), record());
  fireEvent.click(screen.getByRole("button", { name: "Split transaction" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove split 2" }));
  expect((await submitForm(again.save, "Update transaction")).splits).toEqual([{ ...record().splits[0], payee: "" }]);
});

it("A16 full form: rows keep their own fields when one above goes", async () => {
  const t = { ...record(), splits: [
    { id: "s1", categoryId: "bills", amount: -3000, memo: "one" },
    { id: "s2", categoryId: "groceries", amount: -6000, memo: "two" },
    { id: "s3", categoryId: "gifts", amount: 0, memo: "three" },
  ] as Split[] };
  const { save } = await form(budget(), t);
  const second = screen.getByLabelText("Split memo 2");
  fireEvent.click(screen.getByRole("button", { name: "Remove split 1" }));
  expect(screen.getByLabelText("Split memo 1")).toBe(second);
  fireEvent.change(screen.getByLabelText("Split amount 2"), { target: { value: editableAmount(3000) } });
  const saved = await submitForm(save, "Update transaction");
  expect(saved.splits.map((s) => [s.id, s.memo, s.amount])).toEqual([["s2", "two", -6000], ["s3", "three", -3000]]);
});

it("A16 schedule: split, take the first line away and collapse, then post the template's line", async () => {
  const b = budget();
  const schedule: Schedule = { id: "bill", nextDate: "2999-01-02", anchorDate: "2998-12-02", frequency: "monthly", paused: false, transaction: record() };
  const save = vi.fn();
  render(<ScheduleDialog budget={b} schedule={schedule} save={save} close={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Split transaction" }));
  pickCategory(screen.getByRole("combobox", { name: "Category 2" }), "Groceries");
  fireEvent.click(screen.getByRole("button", { name: "Remove split 1" }));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save schedule" })));
  expect(save.mock.calls[0][0].transaction.splits).toEqual([{ categoryId: "groceries", amount: -9000, memo: "", payee: "" }]);
});

it("A20 schedule: another parent drops the template's old subcategory, and an untouched one keeps it", async () => {
  const schedule = (): Schedule => ({ id: "bill", nextDate: "2999-01-02", anchorDate: "2998-12-02", frequency: "monthly", paused: false, transaction: record() });
  const save = vi.fn();
  render(<ScheduleDialog budget={budget()} schedule={schedule()} save={save} close={() => {}} />);
  pickCategory(formCategory(), "Groceries");
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save schedule" })));
  const [moved] = save.mock.calls[0][0].transaction.splits;
  expect(moved).toMatchObject({ id: "s1", categoryId: "groceries", bankImportIds: ["bank-1"] });
  expect(moved).not.toHaveProperty("subcategoryId");
  cleanup();
  const kept = vi.fn();
  render(<ScheduleDialog budget={budget()} schedule={schedule()} save={kept} close={() => {}} />);
  fireEvent.change(screen.getByLabelText("Amount (SAR)"), { target: { value: "95" } });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save schedule" })));
  expect(kept.mock.calls[0][0].transaction.splits[0]).toMatchObject({ id: "s1", categoryId: "bills", subcategoryId: "sc-x", amount: -9500 });
});
