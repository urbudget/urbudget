// The walkthrough's answers and what the device keeps of them.
import { beforeEach, expect, it, vi } from "vitest";
import { produce } from "immer";
import { templatesFixture } from "./budgetTemplates.fixture";
import {
  accountSteps,
  addCategories,
  answersOf,
  clearDraft,
  draftCategories,
  monthly,
  needsSetup,
  newDraft,
  readDraft,
  readMark,
  stepsLeft,
  updateMark,
  writeDraft,
  writeMark,
  type SetupDraft,
} from "./setup";
import type { Budget } from "./types";

type Fs = { readFileSync(path: string, encoding: "utf8"): string };
const fs = await vi.importActual<Fs>("node:fs");

const comma = { currency: "EUR", numberFormat: { decimal: ",", group: ".", symbol: "after" }, dateFormat: "dmy" } as const;
const draft = (patch: Partial<SetupDraft> = {}): SetupDraft => ({ ...newDraft({ name: " Home ", format: { ...comma } }), ...patch });
const blank = (): Budget => ({ schemaVersion: 2, name: "Home", currency: "EUR", accounts: [], categories: [], transactions: [], assignments: [] });

beforeEach(() => localStorage.clear());

it("starts a draft from the device's formats unless the first screen changed them", () => {
  const guessed = newDraft({ name: "My budget" });
  expect(guessed.format.currency).toMatch(/^[A-Z]{3}$/);
  expect(guessed).toMatchObject({ step: 1, template: "everyday", accounts: [{ name: "", type: "checking", balance: "" }] });
  expect(newDraft({ name: "Trip", format: { ...comma } })).toMatchObject({ name: "Trip", format: comma });
});

it("reads the answers in the draft's own number format, and only as far as the step they were left on", () => {
  const typed = draft({
    accounts: [
      { name: " Giro ", type: "checking", balance: "1.234,50" },
      { name: "Karte", type: "creditCard", balance: "99,9" },
      { name: "", type: "cash", balance: "50" },
      { name: "Bar", type: "cash", balance: "not a number" },
    ],
    leftOut: ["0.2"],
    added: ["Hund", ""],
    amounts: { "0.0": { amount: "800" }, "0.1": { amount: "" }, "1.3": { amount: "1.200", yearly: true }, "0.3": { amount: "x" } },
    income: "2.500",
  });
  const early = answersOf(typed, 1);
  expect(early).toEqual({
    name: "Home",
    currency: "EUR",
    numberFormat: comma.numberFormat,
    dateFormat: "dmy",
    // The row without a name isn't an account; a balance that doesn't read counts as none.
    accounts: [
      { name: "Giro", type: "checking", balance: 123450, balanceMode: "signed" },
      { name: "Karte", type: "creditCard", balance: 9990, balanceMode: "owed" },
      { name: "Bar", type: "cash", balance: 0, balanceMode: "signed" },
    ],
  });
  expect(answersOf(typed, 2)).toEqual(early);
  expect(answersOf(typed, 3)).toEqual({
    ...early,
    template: "everyday",
    leftOut: ["0.2"],
    added: ["Hund", ""],
    amounts: [
      { category: "0.0", amount: 80000, period: "month" },
      { category: "1.3", amount: 120000, period: "year" },
    ],
    expectedIncome: 250000,
  });
  expect(answersOf({ ...typed, step: 4 })).toEqual(answersOf(typed, 3));
  expect(answersOf({ ...typed, income: "" }, 3).expectedIncome).toBeNull();
  // A year's amount as the engine saves it (setup.rs).
  expect([monthly(90000, true), monthly(100000, true), monthly(100000)]).toEqual([7500, 8334, 100000]);
});

it("lists a draft's categories by the place the engine knows them by", () => {
  const [everyday] = templatesFixture();
  const rows = draftCategories({ leftOut: ["0.0", "3.2"], added: ["Pets", " ", "Gym"] }, everyday, "Other");
  expect(rows).toHaveLength(16 - 2 + 2);
  expect(rows[0]).toEqual({ key: "0.1", name: "Electricity", group: "Bills" });
  expect(rows.slice(-2)).toEqual([
    { key: "+0", name: "Pets", group: "Other" },
    { key: "+2", name: "Gym", group: "Other" },
  ]);
  expect(draftCategories({ leftOut: [], added: [] }, undefined, "Other")).toEqual([]);
});

it("keeps the first screen's draft, and forgives what it can't read", () => {
  expect(readDraft()).toBeNull();
  writeDraft(draft({ step: 3, leftOut: ["1.1"], template: "family", income: "2.000" }));
  expect(readDraft()).toMatchObject({ step: 3, leftOut: ["1.1"], name: " Home ", template: "family", income: "2.000" });
  clearDraft();
  expect(readDraft()).toBeNull();
  localStorage.setItem("lb:setup-draft:welcome", "{not json");
  expect(readDraft()).toBeNull();
  // One kept by an earlier build, with fields the draft no longer has.
  localStorage.setItem("lb:setup-draft:welcome", JSON.stringify({ origin: "welcome", localOnly: false, name: "Old", format: { currency: "USD" }, step: 9, accounts: [] }));
  const old = readDraft();
  expect(old).toMatchObject({ step: 1, template: "everyday", income: "", accounts: [{ name: "" }], leftOut: [], amounts: {}, format: { currency: "USD", numberFormat: { decimal: "." } } });
  expect(old).not.toHaveProperty("origin");
});

it("marks a budget's setup on this device, and keeps the old checklist hidden where it was", () => {
  expect(readMark("b")).toBeNull();
  // The old checklist showing is no mark: the budget is looked at afresh. Hidden, it stays hidden.
  localStorage.setItem("lb:setup:b", "on");
  expect(readMark("b")).toBeNull();
  localStorage.setItem("lb:setup:b", "off");
  expect(readMark("b")).toEqual({ card: false });
  writeMark("b", { card: true });
  updateMark("b", { keep: "bank" });
  expect(readMark("b")).toEqual({ card: true, keep: "bank" });
  // A budget made another way gets a mark when a step is done on it.
  updateMark("other", { assigned: true });
  expect(readMark("other")).toEqual({ card: true, assigned: true });
});

it("counts the steps a budget doesn't answer yet, and takes in one that isn't in use, as the engine does for the phones", () => {
  type Case = { name: string; budget: Partial<Budget>; known: { unassigned?: number; assigned?: boolean; kept?: boolean }; status: { left: number[]; offered: boolean; takeIn: boolean } };
  const cases = JSON.parse(fs.readFileSync("../shared/fixtures/setup-status.json", "utf8")) as Case[];
  for (const { name, budget, known, status } of cases) {
    const b = { ...blank(), ...budget };
    const mark = { card: true, ...(known.assigned ? { assigned: true } : {}), ...(known.kept ? { keep: "type" as const } : {}) };
    expect(stepsLeft(b, known.unassigned ?? 0, mark), name).toEqual(status.left);
    expect(needsSetup(b, known.unassigned ?? 0), name).toBe(status.takeIn);
  }
});

it("sends typed accounts to the engine to add, and adds categories as it would have made them", () => {
  const sent = accountSteps([{ name: " Giro ", type: "savings", balance: "1.000,00" }, { name: "", type: "cash", balance: "" }, { name: "Karte", type: "creditCard", balance: "250" }], ",");
  // Each is the engine's accountCreate (accounts.rs), which signs the balance and gives a card its payment category.
  expect(sent.map((s) => "method" in s && [s.method, s.params.name, s.params.accountType, s.params.balance, s.params.balanceMode])).toEqual([
    ["accountCreate", "Giro", "savings", 100000, "signed"],
    ["accountCreate", "Karte", "creditCard", 25000, "owed"],
  ]);
  const budget = produce(blank(), (d) => {
    d.accounts.push({ id: "k", name: "Karte", kind: "credit", accountType: "creditCard", openingBalance: -25000, archived: false });
    d.categories.push({ id: "p", name: "Karte", group: "Credit Card Payments", target: 0, paymentAccountId: "k" });
    addCategories(d, [
      { key: "0.0", name: "Miete", group: "Fixkosten" },
      { key: "+0", name: "Hund", group: "Other" },
    ]);
  });
  // The person's own categories come before the card's payment category, and only their groups are ordered.
  expect(budget.categories.map((c) => [c.name, c.group])).toEqual([
    ["Miete", "Fixkosten"],
    ["Hund", "Other"],
    ["Karte", "Credit Card Payments"],
  ]);
  expect(budget.categories[2].paymentAccountId).toBe(budget.accounts[0].id);
  expect(budget.groupOrder).toEqual(["Fixkosten", "Other"]);
  const more = produce(budget, (d) => addCategories(d, [{ key: "+0", name: "Sport", group: "Other" }]));
  expect(more.categories.map((c) => c.name)).toEqual(["Miete", "Hund", "Sport", "Karte"]);
  expect(more.groupOrder).toEqual(["Fixkosten", "Other"]);
});

it("reads what's owed on a card, a month's cost and income by their size, typed with a minus or not", () => {
  // "What you owe" under a card: −300 (as its balance would show) is 300 owed, not 300 in hand.
  const typed = draft({
    accounts: [
      { name: "Giro", type: "checking", balance: "-50" },
      { name: "Karte", type: "creditCard", balance: "-300" },
    ],
    amounts: { "0.0": { amount: "-800" } },
    income: "-2.500",
  });
  const answers = answersOf(typed, 3);
  // A checking account can be overdrawn: its sign stays.
  expect(answers.accounts).toEqual([
    { name: "Giro", type: "checking", balance: -5000, balanceMode: "signed" },
    { name: "Karte", type: "creditCard", balance: 30000, balanceMode: "owed" },
  ]);
  expect(answers.amounts).toEqual([{ category: "0.0", amount: 80000, period: "month" }]);
  expect(answers.expectedIncome).toBe(250000);
  // Added to a budget that's open, a card owes what was typed either way: the engine signs it by its mode.
  const sent = accountSteps([{ name: "Visa", type: "creditCard", balance: "-300" }, { name: "Amex", type: "creditCard", balance: "300" }], ".");
  expect(sent.map((s) => "method" in s && [s.params.balance, s.params.balanceMode])).toEqual([[-30000, "owed"], [30000, "owed"]]);
});
