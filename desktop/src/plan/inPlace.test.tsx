// Every target is changed inside the planner: this month's, a later month's, a category's first, its
// kind and dates, and every category that runs short at once. The plan, the goals and what Apply
// saves are the engine's own (testEngine.ts): nothing here is a stand-in for it.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useState } from "react";
import { configureFormat, monthName, shiftMonth } from "../format";
import { Planner } from "../Planner";
import { standInTransform } from "../engineSteps.fixture";
import { standInTargetFields } from "../TargetFields";
import { today, type Budget, type Category } from "../types";
import { engineRow } from "../summary.fixture";
import type { PlanFocus } from "./model";

const NOW = today().slice(0, 7);
const at = (n: number) => shiftMonth(NOW, n);
const START = `${at(-2)}-01`;
const monthly = { goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1, goal_creation_month: START };
const category = (id: string, name: string, target: number, more: Partial<Category> = {}) =>
  ({ id, name, group: "Everyday", target, goal: target ? monthly : null, ...more }) as Category;
/** A bill of `amount` from `categoryId` each month from next month on. */
const bill = (payee: string, categoryId: string, amount: number) => {
  const date = `${at(1)}-10`;
  return { id: payee, anchorDate: date, nextDate: date, frequency: "monthly", paused: false, transaction: { id: `${payee}-t`, accountId: "bank", amount: -amount, date, memo: "", payee, splits: [{ amount: -amount, categoryId }], status: "uncleared" } };
};
const make = (): Budget =>
  ({
    schemaVersion: 2,
    name: "Home",
    currency: "USD",
    accounts: [{ id: "bank", name: "Bank", kind: "cash", openingBalance: 900000, archived: false }],
    categories: [category("food", "Food", 30000), category("rent", "Rent", 100000), category("phone", "Phone", 2000), category("fun", "Fun", 0)],
    transactions: [],
    loans: [],
    schedules: [bill("Landlord", "rent", 110000), bill("Carrier", "phone", 2500)],
    assignments: [{ month: NOW, categoryId: "food", amount: 30000 }],
  }) as unknown as Budget;

// Their kinds are read with the changes made so far, as the app reads them.
beforeEach(() => {
  configureFormat({ currency: "USD" });
  standInTargetFields(null);
});
afterEach(() => {
  cleanup();
  configureFormat({ currency: "SAR" });
});

function open(focus: PlanFocus = {}, begin = make()) {
  const now = { budget: begin };
  let set: (b: Budget) => void = () => {};
  const transform = standInTransform(() => now.budget, (b) => { now.budget = b; set(b); });
  function Page() {
    const [budget, setBudget] = useState(begin);
    set = setBudget;
    const [at, setAt] = useState(focus);
    const summaries = new Map(budget.categories.map((c) => [c.id, engineRow({ id: c.id, targetVersions: c.targetChanges })]));
    return <Planner budget={budget} summaries={summaries} transform={transform} onSaved={vi.fn()} focus={at} onFocus={setAt} onClose={vi.fn()} />;
  }
  render(<Page />);
  return { transform, saved: (id: string) => now.budget.categories.find((c) => c.id === id)! };
}
const square = (name: string, n: number) => screen.getByRole("button", { name: new RegExp(`^${name}, ${monthName(at(n))}:`) });
const editor = async (name: string, n: number) => {
  await screen.findByRole("table");
  fireEvent.click(square(name, n));
  return screen.findByRole("dialog");
};
const type = (within_: HTMLElement, value: string) => fireEvent.change(within(within_).getByRole("textbox", { name: /^Target/ }), { target: { value } });
const keep = (editor: HTMLElement) => fireEvent.click(within(editor).getByRole("button", { name: "Done" }));
const apply = async (transform: { sent: unknown[] }) => {
  const button = await screen.findByRole("button", { name: "Apply" });
  await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(button);
  await waitFor(() => expect(transform.sent).toHaveLength(1));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Apply" })).toBeNull());
};

it("changes this month's target where it's shown, for good or for the month alone", async () => {
  const good = open();
  const dialog = await editor("Food", 0);
  type(dialog, "350");
  keep(dialog);
  await waitFor(() => expect(square("Food", 0).getAttribute("aria-label")).toContain("Target $350.00"));
  await apply(good.transform);
  expect([good.saved("food").target, good.saved("food").targetChanges ?? []]).toEqual([35000, []]);
  cleanup();

  const alone = open();
  const once = await editor("Food", 0);
  type(once, "350");
  fireEvent.click(within(once).getByRole("radio", { name: `Only ${monthName(NOW, "short")}` }));
  keep(once);
  await apply(alone.transform);
  expect(alone.saved("food").target).toBe(35000);
  expect(alone.saved("food").targetChanges?.map((x) => [x.from, x.target])).toEqual([[at(1), 30000]]);
});

it("gives a category its first target from this month or a later one", async () => {
  const { transform, saved } = open();
  const now = await editor("Fun", 0);
  type(now, "80");
  keep(now);
  await waitFor(() => expect(square("Fun", 1).getAttribute("aria-label")).toContain("Target $80.00"));
  // The month before it starts has none.
  await apply(transform);
  expect(saved("fun")).toMatchObject({ target: 8000, goal: { goal_type: "NEED", goal_creation_month: `${NOW}-01` } });
  cleanup();

  const later = open();
  const next = await editor("Fun", 2);
  type(next, "80");
  keep(next);
  await waitFor(() => expect(square("Fun", 2).getAttribute("aria-label")).toContain("Target $80.00"));
  expect(square("Fun", 1).getAttribute("aria-label")).not.toContain("$80.00");
  await apply(later.transform);
  expect(later.saved("fun")).toMatchObject({ target: 8000, goal: { goal_creation_month: `${at(2)}-01` } });
});

it("opens a target's kind and dates in place, and says how it reads before it's kept", async () => {
  const { transform, saved } = open();
  const dialog = await editor("Food", 1);
  type(dialog, "400");
  const kind = await within(dialog).findByRole("button", { name: /^Set aside/ });
  await waitFor(() => expect((kind as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(kind);
  fireEvent.change(within(dialog).getByRole("combobox", { name: "Target behavior" }), { target: { value: "refill" } });
  await within(dialog).findByRole("button", { name: "Refill up to each month" });
  // Another kind is that kind from its month on.
  expect(within(dialog).getAllByRole("radio").map((r) => [r.getAttribute("aria-checked"), (r as HTMLButtonElement).disabled])).toEqual([["false", true], ["true", false]]);
  keep(dialog);
  await apply(transform);
  expect(saved("food").target).toBe(30000);
  expect(saved("food").targetChanges).toMatchObject([{ from: at(1), target: 40000, goal: { goal_type: "NEED", goal_needs_whole_amount: false } }]);
});

it("takes a target away, with the changes ahead of it, and brings it back", async () => {
  const { transform, saved } = open();
  const dialog = await editor("Food", 0);
  const kind = await within(dialog).findByRole("button", { name: /^Set aside/ });
  await waitFor(() => expect((kind as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(kind);
  fireEvent.click(within(dialog).getByRole("button", { name: "Remove target" }));
  await waitFor(() => expect(square("Food", 1).getAttribute("aria-label")).toContain("No target"));
  fireEvent.click(screen.getByRole("button", { name: "Take back the last one" }));
  await waitFor(() => expect(square("Food", 1).getAttribute("aria-label")).toContain("Target $300.00"));
  const again = await editor("Food", 0);
  const fold = await within(again).findByRole("button", { name: /^Set aside/ });
  await waitFor(() => expect((fold as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(fold);
  fireEvent.click(within(again).getByRole("button", { name: "Remove target" }));
  await apply(transform);
  expect([saved("food").target, saved("food").goal ?? null]).toEqual([0, null]);
});

it("starts a new target with what's typed on its square", async () => {
  open();
  await screen.findByRole("table");
  square("Food", 1).focus();
  fireEvent.keyDown(square("Food", 1), { key: "4" });
  const field = within(screen.getByRole("dialog")).getByRole("textbox", { name: "Target" }) as HTMLInputElement;
  // Before the next key, so what's typed quickly all lands in it.
  expect(document.activeElement).toBe(field);
  expect(field.value).toBe("4");
  expect([field.selectionStart, field.selectionEnd]).toEqual([1, 1]);
});

it("covers every category that runs short in one step, asking for no more than each month needs", async () => {
  const { transform, saved } = open();
  await screen.findByRole("table");
  expect(await screen.findByText("2 categories run short")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Cover them all" }));
  // Several engine reads in turn: more than the usual second when the whole suite runs at once.
  await screen.findByText(`Every category is covered through ${monthName(at(12))}.`, {}, { timeout: 4000 });
  expect(screen.getByText("1 change not applied yet")).toBeTruthy();
  await apply(transform);
  // Short by the same amount every month: one change that lasts, back to the target after the plan's end.
  expect(saved("rent").targetChanges?.map((x) => [x.from, x.target])).toEqual([[at(1), 110000], [at(13), 100000]]);
  expect(saved("phone").targetChanges?.map((x) => [x.from, x.target])).toEqual([[at(1), 2500], [at(13), 2000]]);
  expect(saved("food").targetChanges ?? []).toEqual([]);
});
