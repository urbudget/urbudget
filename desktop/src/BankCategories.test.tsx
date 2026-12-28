import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { type BankRow, engineRead } from "./bridge";
import { demoBudget } from "./demo.fixture";
import { NeedsCategory, filingOf, reviewedFiling, type FilingSuggestion } from "./BankCategories";
import { ImportReview, type ImportChoice } from "./BankImport";
import { bankImportStep } from "./steps";

vi.mock("./bridge", () => ({ engineRead: vi.fn() }));
beforeEach(() => vi.mocked(engineRead).mockReset());
afterEach(() => {
  cleanup();
  localStorage.removeItem("bankCategoryMode");
});
const budget = demoBudget();
const [food, other] = budget.categories.filter((c) => !c.hidden && !c.paymentAccountId);
const past = (automatic: boolean, more: Partial<FilingSuggestion> = {}): FilingSuggestion =>
  ({ categoryId: food.id, automatic, total: 6, matches: automatic ? 6 : 4, price: false, account: false, ...more });
const row = (automatic: boolean, more: Partial<BankRow> = {}): BankRow => ({
  id: "id-1", date: "2025-02-10", payee: "Coffee", memo: "", amount: -300, candidates: [], duplicate: false,
  filing: { group: "Coffee", suggestion: past(automatic) }, ...more,
});
const review = (rows: BankRow[]) => {
  const onImport = vi.fn<(choices: ImportChoice[], count: number) => void>();
  render(<ImportReview budget={budget} rows={rows} busy={false} icon={null} onCancel={vi.fn()} onImport={onImport} />);
  return onImport;
};
const fields = () => screen.getAllByRole("combobox", { name: "Category for Coffee" }) as HTMLInputElement[];
const choose = (field: HTMLElement, name: string) => {
  fireEvent.click(field);
  fireEvent.change(field, { target: { value: name } });
  fireEvent.keyDown(field, { key: "Enter" });
};
const clear = (field: HTMLElement) => {
  fireEvent.click(field);
  fireEvent.change(field, { target: { value: "" } });
  fireEvent.blur(field);
};

it("says where a category comes from, the payee's rule first", () => {
  const ruled = { categoryId: other.id, suggestion: past(true) };
  expect(filingOf(ruled, undefined, true)).toMatchObject({ origin: "rule", categoryId: other.id });
  expect(filingOf({ suggestion: past(true) }, undefined, true)).toMatchObject({ origin: "history", categoryId: food.id });
  expect(filingOf({ suggestion: past(true) }, undefined, false)).toEqual({ origin: "none", past: undefined });
  expect(filingOf({ suggestion: past(false) }, undefined, true)).toMatchObject({ origin: "none", past: { matches: 4 } });
  expect(filingOf(ruled, { source: "manual", categoryId: null }, true).origin).toBe("none");
  // A rule's category is the engine's to apply; only what past purchases decided is sent back.
  expect(reviewedFiling(filingOf(ruled, undefined, true))).toBeUndefined();
  expect(reviewedFiling(filingOf({ suggestion: past(true) }, undefined, true))).toEqual({ source: "history", categoryId: food.id });
});

it("fills in a sure category, says why, and sends the reviewed one with the import", () => {
  const onImport = review([row(true)]);
  expect(fields()[0].value).toBe(food.name);
  expect(screen.getByText("Same as the last 6 times")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Import 1 transaction" }));
  expect(JSON.stringify(bankImportStep("cash", onImport.mock.calls[0][0]))).toContain(
    '"reviewedFiling":{"source":"history","categoryId":"' + food.id + '"}',
  );
});

it("suggests nothing once Suggest categories is off, and remembers that", () => {
  const onImport = review([row(true)]);
  fireEvent.click(screen.getByRole("switch", { name: "Suggest categories" }));
  expect(fields()[0].value).toBe("");
  expect(screen.queryByText("Same as the last 6 times")).toBeNull();
  expect(localStorage.getItem("bankCategoryMode")).toBe("rules");
  fireEvent.click(screen.getByRole("button", { name: "Import 1 transaction" }));
  expect((onImport.mock.calls[0][0][0].row as BankRow & { reviewedFiling?: unknown }).reviewedFiling).toBeUndefined();
});

it("never treats an unsure suggestion as accepted until it's taken, and keeps deliberate clearing", () => {
  const onImport = review([row(false)]);
  const sent = () => (onImport.mock.lastCall![0][0].row as { reviewedFiling?: unknown }).reviewedFiling;
  const go = () => fireEvent.click(screen.getByRole("button", { name: "Import 1 transaction" }));
  expect(screen.getByText("4 of the last 6 times")).toBeTruthy();
  go();
  expect(sent()).toBeUndefined();
  fireEvent.click(screen.getByRole("button", { name: food.name }));
  expect(fields()[0].value).toBe(food.name);
  go();
  expect(sent()).toEqual({ source: "manual", categoryId: food.id });
  clear(fields()[0]);
  go();
  expect(sent()).toEqual({ source: "manual", categoryId: null });
});

it("fills the same payee's remaining gaps without overriding a rule or deliberate clearing", () => {
  const onImport = review([
    row(false),
    row(false, { id: "2" }),
    row(false, { id: "3", categoryId: food.id, filing: { suggestion: null } }),
    row(false, { id: "4" }),
  ]);
  // Taken, then emptied: a choice of none.
  choose(fields()[1], other.name);
  clear(fields()[1]);
  choose(fields()[0], other.name);
  fireEvent.click(screen.getByRole("button", { name: "Use for 1 more from this payee" }));
  fireEvent.click(screen.getByRole("button", { name: "Import 4 transactions" }));
  const sent = onImport.mock.calls[0][0].map((c) => (c.row as { reviewedFiling?: unknown }).reviewedFiling);
  const picked = { source: "manual", categoryId: other.id };
  expect(sent).toEqual([picked, { source: "manual", categoryId: null }, undefined, picked]);
});

const pending = (items: object[], total = items.length) => vi.mocked(engineRead).mockResolvedValue({ total, items });
const item = (id: string, suggestion: FilingSuggestion | null, more = {}) => ({ id, payee: "Coffee", date: "2025-02-10", amount: -300, suggestion, ...more });
// A copy of the budget each time: what's read is kept for a budget as it is.
const needs = (budget = { ...demoBudget() }) => {
  const props = { transform: vi.fn().mockResolvedValue(undefined), ask: vi.fn(), close: vi.fn() };
  render(<NeedsCategory budget={budget} {...props} />);
  return props;
};

it("gives the ticked purchases their categories in one change, one step for each category", async () => {
  pending([item("a", past(true)), item("b", null, { categoryId: other.id }), item("c", past(false)), item("d", null, { payee: "Tea" })]);
  const { transform, close } = needs();
  const [a, b, c, d] = (await screen.findAllByRole("checkbox")) as HTMLInputElement[];
  expect([a.checked, b.checked, c.checked, d.checked, d.disabled]).toEqual([true, true, false, false, true]);
  // Ticking one that only has a suggestion takes it.
  fireEvent.click(c);
  expect(c.checked).toBe(true);
  fireEvent.click(b);
  fireEvent.click(screen.getByRole("button", { name: "Categorize 2 purchases" }));
  await waitFor(() => expect(close).toHaveBeenCalled());
  expect(transform).toHaveBeenCalledTimes(1);
  const steps = transform.mock.calls[0][0] as object[];
  expect(steps).toHaveLength(1);
  expect(JSON.stringify(steps[0])).toContain('"onlyUncategorized":true,"ids":["a","c"],"value":"' + food.id + '"');
});

it("only hands the assistant the ones still without a category, and makes no edit", async () => {
  pending([item("a", past(true)), item("b", null)]);
  const { transform, ask } = needs();
  fireEvent.click(await screen.findByRole("button", { name: "Categorize with the assistant" }));
  expect(ask).toHaveBeenCalledWith(["b"]);
  expect(transform).not.toHaveBeenCalled();
});

it("says so when there's nothing left, and when only the newest are listed", async () => {
  pending([]);
  needs();
  const dialog = await screen.findByRole("dialog", { name: "Needs a category" });
  expect(await within(dialog).findByText("Every purchase has a category")).toBeTruthy();
  cleanup();
  pending([item("z", null)], 240);
  needs();
  expect(await screen.findByText("Showing the newest 1 of 240.")).toBeTruthy();
});

it("keeps unrelated purchases paid through a processor apart", async () => {
  const through = { payee: "PayPal", filing: { group: null, suggestion: null } };
  const onImport = review([row(false, { ...through, memo: "Grocery store" }), row(false, { ...through, id: "2", memo: "City dentist" })]);
  choose(screen.getAllByRole("combobox", { name: "Category for PayPal" })[0], food.name);
  expect(screen.queryByRole("button", { name: /more from this payee/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Import 2 transactions" }));
  const sent = onImport.mock.calls[0][0].map((c) => (c.row as { reviewedFiling?: unknown }).reviewedFiling);
  expect(sent).toEqual([{ source: "manual", categoryId: food.id }, undefined]);
  cleanup();
  // The same in the list of what still needs a category.
  pending([item("a", null, { payee: "PayPal", group: null }), item("b", null, { payee: "PayPal", group: null }), item("c", null, { group: "Coffee" }), item("d", null, { group: "Coffee" })]);
  needs();
  choose((await screen.findAllByRole("combobox", { name: "Category for PayPal" }))[0], food.name);
  expect(screen.queryByRole("button", { name: /more from this payee/ })).toBeNull();
  choose(fields()[0], food.name);
  expect(screen.getByRole("button", { name: "Use for 1 more from this payee" })).toBeTruthy();
});

it("brings back the choices of an identical review only, without keeping the statement", () => {
  const storage = "simplefin.review.1";
  localStorage.removeItem(storage);
  const form = (key: string) =>
    render(<ImportReview draftKey={key.repeat(64)} budget={budget} rows={[row(false)]} busy={false} icon={null} onCancel={vi.fn()} onImport={vi.fn()} />);
  const first = form("a");
  choose(fields()[0], food.name);
  first.unmount();
  expect(localStorage.getItem(storage)).not.toContain("Coffee");
  const second = form("a");
  expect(screen.getByText("Your earlier choices are back.")).toBeTruthy();
  expect(fields()[0].value).toBe(food.name);
  second.unmount();
  form("b");
  expect(screen.queryByText("Your earlier choices are back.")).toBeNull();
  localStorage.removeItem(storage);
});
