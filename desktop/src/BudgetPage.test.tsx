import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, expect, it, onTestFinished, vi } from "vitest";

vi.mock("./bridge", () => ({
  api: {
    reports: vi.fn(async () => ({ ageOfMoney: 23 })),
    guideTip: vi.fn(async () => null),
    guideJourney: vi.fn(async () => null),
    guideExplain: vi.fn(async () => null),
    needsCategory: vi.fn(async (_b: unknown, asOfDate: string) => ({ asOfDate, count: 0, amount: 0, byAccount: {}, transactions: [] })),
  },
  engineRead: vi.fn(),
}));
import { BudgetPage } from "./BudgetPage";
import { api, engineRead } from "./bridge";
import { checkinReturn, guideList, onGuideOpen, practice, type Journey } from "./guideState";
import { requestBudgetAction, type BudgetPageState } from "./Guide";
import { demoBudget } from "./demo.fixture";
import { engineRow, engineSummary, withTargetWords } from "./summary.fixture";
import { activityOf, marketBudget, wordingBudget } from "./categoryActivity.fixture";
import { getPref, setPref } from "./prefs";
import { editableAmount, money } from "./format";
import { ToastProvider } from "./ui";
import { today, type Budget, type Summary } from "./types";
import { byMethod, runSteps, stepsOf } from "./engineSteps.fixture";

// The engine's workflow actions, watched; the engine saves them.
const engine = {
  workflow: vi.fn(async (_b: Budget, _action: Record<string, unknown>): Promise<Budget | null> => null),
};
const standIn = byMethod({ workflow: (b, p) => engine.workflow(b, p.action as Record<string, unknown>) });

/**
 * The demo budget's transactions fall on the 2nd and later of this month, so on the 1st they'd be
 * dated ahead (scheduled): tests that need them in the register run on this month's 15th.
 */
const onTheFifteenth = () => vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${today().slice(0, 7)}-15T12:00:00`) });

afterEach(() => {
  vi.useRealTimers();
  cleanup();
});
const month = today().slice(0, 7);

function setup(initial: Budget = demoBudget(), more: Parameters<typeof engineSummary>[0] = {}) {
  let budget = initial;
  const groceries = budget.categories.find((c) => c.id === "groceries")!;
  const summary: Summary = engineSummary({
    readyToAssign: 1000,
    // With what the engine says of each target (hasTarget, its words).
    categories: budget.categories.map((c) => withTargetWords(c, engineRow({
      id: c.id,
      activity: c.id === groceries.id ? -47975 : 0,
      available: c.id === "rent" ? -500 : 0,
      availableIndicator: c.id === "rent" ? "cash" : c.id === groceries.id ? "progress" : "none",
      needed: c.id === groceries.id ? 1200 : 0,
      stillNeeded: c.id === groceries.id ? 1200 : c.id === "rent" ? 500 : 0,
      status: c.id === groceries.id ? "underfunded" : c.id === "rent" ? "negative" : "zero",
      // Groceries' target of 1,800.00, 12.00 short this month.
      ...(c.id === groceries.id ? { targetFundingRequired: 180000, targetFundingFunded: 178800, targetProgress: 99 } : {}),
    }), month)),
    ...more,
  });
  const edit = vi.fn((update: (d: Budget) => void) => {
    budget = produce(budget, update);
    view.rerender(page());
  });
  const onOpenRegister = vi.fn();
  const page = () => (
    <ToastProvider>
      <BudgetPage
        budget={budget}
        summary={summary}
        month={month}
        edit={edit}
        transform={async (work) => {
          budget = await runSteps(budget, await stepsOf(budget, work), standIn);
          view.rerender(page());
          return budget;
        }}
        onEditorChange={vi.fn()}
        onEditCategory={vi.fn()}
        onOpenRegister={onOpenRegister}
      />
    </ToastProvider>
  );
  const view = render(page());
  return { edit, result: () => budget, groceries, onOpenRegister };
}

it("can hide bars and target text independently without losing the available indicator", () => {
  onTestFinished(() => { setPref("showTargetBars", true); setPref("showNeeded", true); });
  setup();
  const toggle = screen.getByRole("button", { name: "Show target progress bars" });
  expect(toggle.title).toBe("Hide target progress bars");
  const row = screen.getByRole("button", { name: /available in Groceries/ }).closest(".budget-row")!;
  expect(row.querySelector(".target-bar i")).toBeTruthy();
  fireEvent.click(toggle);
  expect(getPref("showTargetBars")).toBe(false);
  expect(toggle.getAttribute("aria-pressed")).toBe("false");
  expect(toggle.title).toBe("Show target progress bars");
  expect(row.querySelector(".target-bar i")).toBeNull();
  expect(row.querySelector(".row-status")?.textContent).toContain("needed");
  act(() => setPref("showNeeded", false));
  expect(document.querySelector(".budget-head .row-status")).toBeNull();
  expect(row.querySelector(".row-status")?.textContent).toBe("");
  expect(row.querySelector('.available [data-indicator="progress"]')).toBeTruthy();
  expect(row.querySelector(".available")?.getAttribute("aria-label")).toContain("needed");
  fireEvent.click(toggle);
  expect(row.querySelector(".target-bar i")).toBeTruthy();
  act(() => setPref("showNeeded", true));
  expect(document.querySelector(".budget-head .row-status")?.textContent).toBe("Target");
});

it("folds a group from the place its name keeps at the top without losing it", () => {
  setup();
  const name = screen.getByRole("rowheader", { name: /Essentials/ });
  const band = name.closest<HTMLElement>(".group-row")!;
  const card = band.parentElement!;
  const page = card.closest<HTMLElement>(".budget-main")!;
  const scrollBy = vi.fn();
  page.scrollBy = scrollBy as typeof page.scrollBy;
  const at = (el: HTMLElement, top: number) => (el.getBoundingClientRect = () => ({ top }) as DOMRect);
  // Its name where its card starts: nothing to go back to.
  at(card, 300);
  at(band, 300);
  fireEvent.click(within(band).getByRole("button", { name: /^Essentials/ }));
  expect(band.getAttribute("aria-expanded")).toBe("false");
  fireEvent.click(within(band).getByRole("button", { name: /^Essentials/ }));
  expect(scrollBy).not.toHaveBeenCalled();
  // 120px of its categories have passed under its name.
  at(card, 180);
  fireEvent.click(within(band).getByRole("button", { name: /^Essentials/ }));
  expect(scrollBy).toHaveBeenCalledWith(0, -120);
  expect(band.getAttribute("aria-expanded")).toBe("false");
  // What's folded is remembered: open again for the tests after this one.
  fireEvent.click(within(band).getByRole("button", { name: /^Essentials/ }));
});

it("filters the plan to underfunded or overspent categories", () => {
  setup();
  const grid = screen.getByRole("grid", { name: "Monthly plan" });
  fireEvent.click(screen.getByRole("tab", { name: /Underfunded/ }));
  expect(within(grid).getAllByRole("row").map((r) => r.textContent).join("|")).toContain("Groceries");
  expect(within(grid).queryByText("Rent")).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: /Overspent/ }));
  expect(within(grid).getByText("Rent")).toBeTruthy();
  expect(within(grid).queryByText("Groceries")).toBeNull();
});

it("keeps a category it funds in a filtered view until the view is chosen again", () => {
  const budget = demoBudget();
  const summary = (needed: number): Summary => engineSummary({
    readyToAssign: 1000,
    categories: budget.categories.map((c) => ({
      id: c.id,
      available: c.id === "groceries" ? 1200 - needed : 0,
      needed: c.id === "groceries" ? needed : 0,
      stillNeeded: c.id === "groceries" ? needed : 0,
      status: c.id !== "groceries" ? "zero" : needed ? "underfunded" : "positive",
    })),
  });
  const page = (s: Summary) => (
    <ToastProvider>
      <BudgetPage budget={budget} summary={s} month={month} edit={vi.fn()} transform={vi.fn()} onEditorChange={vi.fn()} onEditCategory={vi.fn()} />
    </ToastProvider>
  );
  const view = render(page(summary(1200)));
  const grid = screen.getByRole("grid", { name: "Monthly plan" });
  fireEvent.click(screen.getByRole("tab", { name: /Underfunded/ }));
  expect(within(grid).getByText("Groceries")).toBeTruthy();
  // Funded, it stays where it is, under the pointer, rather than leaving the list.
  view.rerender(page(summary(0)));
  expect(within(grid).getByText("Groceries")).toBeTruthy();
  expect(screen.getByRole("tab", { name: /Underfunded/ }).textContent).toBe("Underfunded0");
  // Choosing the view again looks again.
  fireEvent.click(screen.getByRole("tab", { name: /Underfunded/ }));
  expect(within(grid).queryByText("Groceries")).toBeNull();
  // Back on every category, the emptied view's tab stays for the month, so the tabs hold still.
  fireEvent.click(screen.getByRole("tab", { name: "All" }));
  expect(screen.getByRole("tab", { name: /Underfunded/ })).toBeTruthy();
  view.rerender(page(summary(1200)));
  fireEvent.click(screen.getByRole("tab", { name: /Underfunded/ }));
  expect(within(grid).getByText("Groceries")).toBeTruthy();
});

it("renames a category in place with F2 and Enter, as the engine's saveCategory", async () => {
  const { result, groceries } = setup();
  const name = screen.getAllByRole("button").find((b) => b.textContent?.startsWith("Groceries"))!;
  fireEvent.keyDown(name, { key: "F2" });
  const input = screen.getByRole("textbox", { name: "Rename Groceries" });
  fireEvent.change(input, { target: { value: "Food shop" } });
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(result().categories.find((c) => c.id === groceries.id)!.name).toBe("Food shop"));
  expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), { type: "saveCategory", id: groceries.id, name: "Food shop" });
});

it("hides and shows a category through the engine's saveCategory", async () => {
  const { result } = setup();
  const calls = () => engine.workflow.mock.calls.map((c) => c[1]);
  engine.workflow.mockClear();
  const row = (name: string) => screen.getAllByRole("button").find((b) => b.textContent?.startsWith(name))!;
  fireEvent.contextMenu(row("Groceries").closest(".budget-row")!);
  fireEvent.click(screen.getByRole("menuitem", { name: "Hide category" }));
  await waitFor(() => expect(result().categories.find((c) => c.id === "groceries")!.hidden).toBe(true));
  expect(calls()).toEqual([{ type: "saveCategory", id: "groceries", hidden: true }]);
  // Shown again from its menu under Hidden categories, folded until opened.
  fireEvent.click(screen.getAllByRole("button", { name: /Hidden categories/ })[0]);
  fireEvent.contextMenu(row("Groceries").closest(".budget-row")!);
  fireEvent.click(screen.getByRole("menuitem", { name: "Show category" }));
  await waitFor(() => expect(result().categories.find((c) => c.id === "groceries")!.hidden).toBeUndefined());
  expect(calls().at(-1)).toEqual({ type: "saveCategory", id: "groceries", hidden: false });
});

it("puts nothing back from an Assigned amount that was only focused when the budget changed under it", () => {
  // An assistant's card applied while Groceries' amount had focus (a script, or focus going back
  // and forth, can leave it there): leaving the field saved the amount it took focus with, which
  // put the card's change back by itself and took the card's Undo away.
  const budget = demoBudget();
  const edit = vi.fn();
  const summary = (assigned: number): Summary => engineSummary({
    assigned,
    categories: budget.categories.map((c) => ({ id: c.id, assigned: c.id === "groceries" ? assigned : 0 })),
  });
  const page = (s: Summary) => (
    <ToastProvider>
      <BudgetPage budget={budget} summary={s} month={month} edit={edit} transform={vi.fn()} onEditorChange={vi.fn()} onEditCategory={vi.fn()} />
    </ToastProvider>
  );
  const view = render(page(summary(30000)));
  const field = screen.getByLabelText("Assigned to Groceries") as HTMLInputElement;
  act(() => field.focus());
  expect(field.value).toBe(editableAmount(30000));
  // The card moves 50.00 into Groceries: the field, not typed in, shows it.
  view.rerender(page(summary(35000)));
  expect(field.value).toBe(editableAmount(35000));
  act(() => field.blur());
  expect(edit).not.toHaveBeenCalled();
  expect(field.value).toBe(money(35000));
  // Left with Escape, or with Enter to the next amount, it saves nothing either.
  act(() => field.focus());
  view.rerender(page(summary(40000)));
  fireEvent.keyDown(field, { key: "Enter" });
  expect(edit).not.toHaveBeenCalled();
  // What the user types is saved, as ever.
  act(() => field.focus());
  fireEvent.change(field, { target: { value: "420" } });
  act(() => field.blur());
  expect(edit).toHaveBeenCalledTimes(1);
});

/**
 * Frames run only when a test says, and select() takes focus as it does in WebKit and Blink (jsdom's
 * leaves focus where it is), so an amount field selecting its text a frame late shows any focus it
 * takes back.
 */
function framesWithSelectFocusing() {
  const queue: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => queue.push(callback));
  const select = HTMLInputElement.prototype.select;
  const spy = vi.spyOn(HTMLInputElement.prototype, "select").mockImplementation(function (this: HTMLInputElement) {
    this.focus();
    select.call(this);
  });
  let moves = 0;
  const count = () => moves++;
  document.addEventListener("focusin", count);
  onTestFinished(() => {
    document.removeEventListener("focusin", count);
    spy.mockRestore();
    vi.unstubAllGlobals();
  });
  /** Runs this many frames, each running what the one before asked for; says how often focus moved. */
  return (frames: number) => {
    moves = 0;
    for (let i = 0; i < frames; i++) act(() => queue.splice(0).forEach((callback) => callback(performance.now())));
    return moves;
  };
}

it("lets two amounts focused in the same frame settle on the second, rather than trading focus forever", () => {
  const runFrames = framesWithSelectFocusing();
  setup();
  runFrames(5);
  const rent = screen.getByLabelText("Assigned to Rent") as HTMLInputElement;
  const groceries = screen.getByLabelText("Assigned to Groceries") as HTMLInputElement;
  act(() => {
    rent.focus();
    groceries.focus();
  });
  expect(runFrames(5)).toBe(0);
  expect(document.activeElement).toBe(groceries);
  // The field that kept focus still has its text selected, ready to type over.
  expect([groceries.selectionStart, groceries.selectionEnd]).toEqual([0, groceries.value.length]);
});

it("moves down the Assigned amounts with Enter, keeping each typed, even pressed before a field's text is selected", () => {
  const runFrames = framesWithSelectFocusing();
  const { result } = setup();
  runFrames(5);
  const field = (name: string) => screen.getByLabelText(`Assigned to ${name}`) as HTMLInputElement;
  // Enter in the frame the field was focused in, as a script (or a quick hand) can press it.
  act(() => field("Rent").focus());
  fireEvent.change(field("Rent"), { target: { value: "12" } });
  fireEvent.keyDown(field("Rent"), { key: "Enter" });
  expect(document.activeElement).toBe(field("Groceries"));
  expect(runFrames(5)).toBe(0);
  expect(document.activeElement).toBe(field("Groceries"));
  fireEvent.change(field("Groceries"), { target: { value: "30+5" } });
  fireEvent.keyDown(field("Groceries"), { key: "Enter" });
  expect(runFrames(5)).toBe(0);
  expect(document.activeElement).toBe(field("Bills & utilities"));
  const assigned = (id: string) => result().assignments.find((a) => a.categoryId === id && a.month === month)?.amount;
  expect(assigned("rent")).toBe(1200);
  expect(assigned("groceries")).toBe(3500);
});

it("selects categories with their checkboxes, Space on the name, and the header's box", () => {
  setup();
  const grid = screen.getByRole("grid", { name: "Monthly plan" });
  const box = (name: string) => within(grid).getByRole("checkbox", { name: `Select ${name}` }) as HTMLInputElement;
  const row = (name: string) => box(name).closest<HTMLElement>("[role=row]")!;
  // A checkbox adds to the selection, as Ctrl-click does.
  fireEvent.click(box("Groceries"));
  fireEvent.click(box("Coffee & snacks"));
  expect(row("Groceries").getAttribute("aria-selected")).toBe("true");
  expect(row("Coffee & snacks").getAttribute("aria-selected")).toBe("true");
  const all = box("all categories");
  expect(all.indeterminate).toBe(true);
  const coffee = within(row("Coffee & snacks")).getAllByRole("button").find((b) => b.textContent?.startsWith("Coffee"))!;
  fireEvent.keyDown(coffee, { key: " " });
  expect(row("Coffee & snacks").getAttribute("aria-selected")).toBe("false");
  expect(row("Groceries").getAttribute("aria-selected")).toBe("true");
  fireEvent.click(all);
  expect(all.checked).toBe(true);
  expect(within(grid).queryAllByRole("row", { selected: false })).toHaveLength(0);
  fireEvent.click(all);
  expect(within(grid).queryAllByRole("row", { selected: true })).toHaveLength(0);
});

it("says beside Assigned what a category is overspent by", () => {
  setup();
  const grid = screen.getByRole("grid", { name: "Monthly plan" });
  const rent = within(grid).getByRole("checkbox", { name: "Select Rent" }).closest<HTMLElement>("[role=row]")!;
  expect(rent.querySelector(".row-status")!.textContent).toBe("5.00 SAR overspent");
});

// Which lines count is the engine's (category_activity.rs and its tests); the popover words them.
/** The engine's Groceries Activity for one of the recorded budgets (categoryActivity.fixture.ts), and `other` for its other reads. */
const answerActivity = (name: Parameters<typeof activityOf>[0], other: (method: string) => unknown = () => undefined) =>
  vi.mocked(engineRead).mockImplementation((async (_b: Budget, method: string) => (method === "categoryActivity" ? activityOf(name, month) : other(method))) as never);

it("words a category's Activity lines: a split line's memo, and a transfer by the account on its other side", async () => {
  answerActivity("wording");
  setup(wordingBudget());
  fireEvent.click(screen.getByRole("button", { name: /activity in Groceries/ }));
  const popover = await screen.findByRole("dialog", { name: "Groceries activity" });
  await within(popover).findByText("Market");
  const lines = [...popover.querySelectorAll<HTMLElement>(".activity-line")];
  expect(lines.map((l) => l.querySelector("[title]")?.getAttribute("title"))).toEqual([
    "Market · Food",
    // Money from the tracked Investment account into Groceries, under the budget account it reached.
    "Transfer: Investment",
    "The neighborhood market",
    "The neighborhood market · The weekly shop",
  ]);
  expect(lines[1].textContent).toContain("Everyday account");
  expect(lines[1].textContent).toContain(money(5000));
});

it("shows a category's transactions from its Activity and opens them in the register", async () => {
  answerActivity("demo");
  const { onOpenRegister } = setup();
  fireEvent.click(screen.getByRole("button", { name: /activity in Groceries/ }));
  const popover = await screen.findByRole("dialog", { name: "Groceries activity" });
  expect(await within(popover).findAllByText("The neighborhood market")).toHaveLength(2);
  expect(within(popover).getByText("-479.75 SAR")).toBeTruthy();
  fireEvent.click(within(popover).getByRole("button", { name: /View in register/ }));
  expect(onOpenRegister).toHaveBeenCalledWith({
    accountId: "all",
    category: "groceries",
    from: `${month}-01`,
    to: expect.stringMatching(new RegExp(`^${month}-(28|29|30|31)$`)),
  });
});

// Request 35 (plan section 4.2): Activity by child. The Activity lines and total stay as the
// budget counts them; Spending by subcategory comes from the engine's breakdown for the budget
// month, every account and no report exclusions, and a child chosen there goes to the register.
it("shows Spending by subcategory in a category's Activity, and the register opens on the child chosen", async () => {
  answerActivity("market", () => ({ month, categories: { groceries: {
    total: 47475,
    // Its budget Activity beside its Spending: 5.00 of it moved to or from investments.
    activity: -47975, excluded: -500, own: 19225,
    rows: [
      { subcategoryId: "sc-market", name: "Market", amount: 28750, transactionCount: 1, lineCount: 1 },
      { subcategoryId: null, amount: 18725, transactionCount: 1, lineCount: 1 },
    ],
  } } }));
  const { onOpenRegister } = setup(marketBudget());
  // The page opens with its subcategories' rows, not without them a moment before.
  expect(screen.queryByRole("button", { name: /activity in Groceries/ })).toBeNull();
  fireEvent.click(await screen.findByRole("button", { name: /activity in Groceries/ }));
  const popover = await screen.findByRole("dialog", { name: "Groceries activity" });
  const rows = await within(popover).findByRole("group", { name: "Spending by Subcategory" });
  expect(engineRead).toHaveBeenCalledWith(expect.anything(), "subcategoryActivity", { month }, expect.anything());
  // The Activity total and lines are as before; Spending is its own, narrower subtotal.
  expect(await within(popover).findAllByText("The neighborhood market")).toHaveLength(2);
  expect(within(popover).getByText("-479.75 SAR")).toBeTruthy();
  expect(within(rows).getByRole("button", { name: /^Spending/ }).textContent).toContain(money(47475));
  expect(within(rows).getByRole("button", { name: /^No subcategory/ }).textContent).toContain(money(18725));
  // What Spending leaves out of Activity is said (here 5.00 SAR moved to or from investments).
  expect(within(rows).getByText(`Activity also counts ${money(500)} moved to or from investments, which Spending leaves out.`)).toBeTruthy();
  // Nothing per child but its spending.
  expect(within(rows).queryByText(/Available|Assigned|funded/i)).toBeNull();
  const market = within(rows).getByRole("button", { name: /^Market/ });
  fireEvent.click(market);
  expect(market.getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(within(popover).getByRole("button", { name: /View in register/ }));
  expect(onOpenRegister).toHaveBeenCalledWith(expect.objectContaining({
    accountId: "all", category: "groceries", subcategory: { mode: "id", id: "sc-market" }, from: `${month}-01`,
  }));
});

it("reads no breakdown for a category without subcategories", async () => {
  answerActivity("demo");
  setup();
  fireEvent.click(screen.getByRole("button", { name: /activity in Groceries/ }));
  const popover = await screen.findByRole("dialog", { name: "Groceries activity" });
  await within(popover).findAllByText("The neighborhood market");
  expect(within(popover).queryByRole("group", { name: "Spending by Subcategory" })).toBeNull();
  expect(vi.mocked(engineRead).mock.calls.map((c) => c[1])).toEqual(["categoryActivity"]);
});

it("shows the cash age", async () => {
  setup();
  expect(await screen.findByText("23 days")).toBeTruthy();
});

it("creates, changes and removes a target from the inspector", async () => {
  const { result } = setup();
  const coffee = () => result().categories.find((c) => c.id === "coffee")!;
  fireEvent.click(screen.getAllByRole("button").find((b) => b.textContent?.startsWith("Coffee"))!);
  const inspector = screen.getByRole("complementary", { name: "Details" });
  const before = coffee().target;
  fireEvent.click(await within(inspector).findByRole("button", { name: before ? "Edit target" : "Create target" }));
  fireEvent.change(within(inspector).getByLabelText("Amount"), { target: { value: "50*3" } });
  fireEvent.change(within(inspector).getByLabelText("Target behavior"), { target: { value: "refill" } });
  await act(async () => void fireEvent.click(within(inspector).getByRole("button", { name: "Save target" })));
  await waitFor(() => expect(coffee().target).toBe(15000));
  expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({
    type: "setTarget", categoryId: "coffee", form: expect.objectContaining({ amount: 15000, from: null, fields: expect.objectContaining({ behaviour: "refill" }) }),
  }));
  expect(await screen.findByText(/the target for Coffee/)).toBeTruthy();

  fireEvent.click(within(inspector).getByRole("button", { name: "Edit target" }));
  await act(async () => void fireEvent.click(within(inspector).getByRole("button", { name: "Remove target" })));
  await waitFor(() => expect(coffee().target).toBe(0));
  expect(coffee().goal).toBeUndefined();
});

it("asks before another selection loses what was typed in the target editor", async () => {
  setup();
  const named = (name: string) => screen.getAllByRole("button").find((b) => b.textContent?.startsWith(name))!;
  const inspector = screen.getByRole("complementary", { name: "Details" });
  const amount = () => within(inspector).queryByLabelText("Amount") as HTMLInputElement | null;
  const question = () => screen.queryByRole("dialog", { name: "Discard your changes?" });
  const answer = (name: string) => fireEvent.click(within(question()!).getByRole("button", { name }));
  const open = async () => {
    fireEvent.click(named("Coffee"));
    // The panel comes with what's said of the category.
    await within(inspector).findByRole("heading", { name: /^Coffee/ });
    fireEvent.click(within(inspector).getByRole("button", { name: /^(Edit|Create) target$/ }));
  };
  // Nothing typed: the click goes straight on, and the editor is closed.
  await open();
  fireEvent.click(named("Groceries"));
  expect(question()).toBeNull();
  expect(await within(inspector).findByRole("heading", { name: "Groceries" })).toBeTruthy();
  expect(amount()).toBeNull();
  await open();
  expect(amount()).toBeTruthy();
  fireEvent.change(amount()!, { target: { value: "777" } });
  const ways = [
    () => fireEvent.click(named("Groceries")),
    () => fireEvent.click(screen.getByRole("checkbox", { name: "Select Groceries" })),
    () => fireEvent.click(screen.getByRole("checkbox", { name: "Select all categories" })),
    () => fireEvent.click(within(inspector).getByRole("button", { name: "Clear selection" })),
    () => fireEvent.keyDown(document.body, { key: "Escape" }),
    () => fireEvent.click(screen.getByRole("button", { name: "Calendar" })),
  ];
  for (const leave of ways) {
    leave();
    answer("Keep editing");
    expect(question()).toBeNull();
    expect(within(inspector).getByRole("heading", { name: /^Coffee/ })).toBeTruthy();
    expect(amount()!.value).toBe("777");
  }
  // The category it's open on: nothing to leave.
  fireEvent.click(named("Coffee"));
  expect(question()).toBeNull();
  ways[0]();
  answer("Discard");
  expect(question()).toBeNull();
  expect(await within(inspector).findByRole("heading", { name: "Groceries" })).toBeTruthy();
  // What was typed is gone, and its editor with it.
  fireEvent.click(named("Coffee"));
  expect(await within(inspector).findByRole("heading", { name: /^Coffee/ })).toBeTruthy();
  expect(amount()).toBeNull();
});

it("shows this month's spending with no category as YNAB's Uncategorized row, overspent", () => {
  const { onOpenRegister } = setup(demoBudget(), { uncategorized: -2500, uncategorizedCredit: 0 });
  const row = screen.getByText("Uncategorized").closest('[role="row"]') as HTMLElement;
  expect(within(row).getByText("Needs a category")).toBeTruthy();
  const available = within(row).getByRole("button", { name: /uncategorized this month\. Show transactions/ });
  expect(available.className).toBe("available negative");
  fireEvent.click(available);
  expect(onOpenRegister).toHaveBeenCalledWith({
    accountId: "all",
    uncategorized: true,
    from: `${month}-01`,
    to: expect.stringMatching(new RegExp(`^${month}-(28|29|30|31)$`)),
  });
  cleanup();
  // Spent on a card beyond its cash, it's card debt, as a category's credit overspending.
  setup(demoBudget(), { uncategorized: -2500, uncategorizedCredit: 2500 });
  expect(screen.getByRole("button", { name: /overspent on a credit card/ }).className).toBe("available credit");
  cleanup();
  setup();
  expect(screen.queryByText("Uncategorized")).toBeNull();
});

it.each([
  { credit: 0 },
  { credit: 2500 },
])("includes uncategorized spending once in monthly totals, credit=$credit", async ({ credit }) => {
  const budget = demoBudget();
  setup(budget, {
    assigned: 10000, activity: -1000, available: 11000,
    uncategorized: -2500, uncategorizedCredit: credit,
    carried: 2000, activityWithUncategorized: -3500, availableWithUncategorized: 8500,
    categories: budget.categories.map((c) => ({
      id: c.id,
      assigned: c.id === "groceries" ? 10000 : 0,
      activity: c.id === "groceries" ? -1000 : 0,
      available: c.id === "groceries" ? 11000 : 0,
      carried: c.id === "groceries" ? 2000 : 0,
      needed: 0,
    })),
  });
  const values = (element: Element) => [...element.querySelectorAll("dd")].map((e) => e.textContent);
  expect(values(document.querySelector(".summary-strip .stats")!).slice(0, 3))
    .toEqual(["100.00 SAR", "-35.00 SAR", "85.00 SAR"]);
  expect(document.querySelector(".rta strong")?.textContent).toBe("10.00 SAR");
  // This month's sum folds away (Request 68), remembered open from the last run.
  const fold = screen.getByRole("button", { name: /How Available adds up/ });
  if (fold.getAttribute("aria-expanded") === "false") fireEvent.click(fold);
  expect(values(screen.getByLabelText("How Available adds up")))
    .toEqual(["20.00 SAR", "+100.00 SAR", "−35.00 SAR", "85.00 SAR"]);
  const total = () => [...document.querySelectorAll(".budget-total [role=gridcell]")].map((e) => e.textContent);
  expect(total()).toEqual(["100.00 SAR", "-35.00 SAR", "85.00 SAR"]);
  // Totals describe the whole month even when the category list is filtered.
  fireEvent.click(screen.getByRole("tab", { name: /Money available/ }));
  expect(screen.queryByText("Uncategorized")).toBeNull();
  expect(total()).toEqual(["100.00 SAR", "-35.00 SAR", "85.00 SAR"]);
  fireEvent.click(screen.getByRole("checkbox", { name: "Select Groceries" }));
  const inspector = screen.getByRole("complementary", { name: "Details" });
  expect(await within(inspector).findByText("-10.00 SAR")).toBeTruthy();
  expect(inspector.querySelector(".inspector-amount")?.textContent).toContain("110.00 SAR");
});

it("says how much spending needs a category, as the engine's one set counts it, and opens just those", async () => {
  // The count is the engine's (attention.rs needs_category), asked for through today.
  onTheFifteenth();
  const day = today();
  vi.mocked(api.needsCategory).mockResolvedValueOnce({ asOfDate: day, count: 2, amount: 9000, byAccount: { checking: 2 }, transactions: [] });
  const { onOpenRegister } = setup(demoBudget());
  expect(vi.mocked(api.needsCategory).mock.calls.at(-1)?.[1]).toBe(day);
  const card = screen.getByRole("region", { name: "Needs you" });
  await within(card).findByText("2 transactions need a category");
  expect(card.textContent).toContain(`${money(9000, { symbol: true })} counts as overspending until they have one.`);
  fireEvent.click(within(card).getByRole("button", { name: "Review" }));
  expect(onOpenRegister).toHaveBeenCalledWith({ accountId: "all", needsCategoryOn: day });
});

it("says nothing needs a category until the engine has counted", () => {
  vi.mocked(api.needsCategory).mockImplementationOnce(() => new Promise(() => {}));
  const b = demoBudget();
  const t = b.transactions[0];
  b.transactions.push({ ...t, id: "u1", splits: [{ categoryId: null, amount: t.amount }] });
  setup(b);
  expect(screen.queryByText(/needs? a category$/)).toBeNull();
});

it("covering an overspent category by its Assigned counts as the plan bending, as moving money does", () => {
  localStorage.clear();
  setup();
  const type = (name: string, value: string) => {
    const field = screen.getByLabelText(`Assigned to ${name}`) as HTMLInputElement;
    act(() => field.focus());
    fireEvent.change(field, { target: { value } });
    act(() => field.blur());
  };
  // More for a category that isn't red is just assigning.
  type("Groceries", "20");
  expect(guideList("ticks", "")).toEqual([]);
  // Rent is 5.00 overspent: giving it more covers it.
  type("Rent", "5");
  expect(guideList("ticks", "")).toEqual(["moved"]);
});

it("says there's no money in yet, not that it's all assigned, before any account is added", () => {
  setup({ ...demoBudget(), accounts: [] }, { readyToAssign: 0 });
  expect(screen.getByText("No money in yet")).toBeTruthy();
  cleanup();
  setup(demoBudget(), { readyToAssign: 0 });
  expect(screen.getByText("All of it is assigned")).toBeTruthy();
});

it("lists what needs the person in one card, a row each, and has no card with nothing to say", async () => {
  // Rent is 5.00 overspent (setup); two later months are short.
  setup(demoBudget(), { futureShortfalls: [{ month: "2027-01", amount: 5000 }, { month: "2027-03", amount: 12000 }] });
  const card = screen.getByRole("region", { name: "Needs you" });
  expect([...card.querySelectorAll(".needs-row p")].map((p) => p.textContent)).toEqual([
    `1 overspent category${money(500, { symbol: true })} to cover`,
    `January 2027 is short by ${money(5000, { symbol: true })}Move money back from a future month.`,
    `March 2027 is short by ${money(12000, { symbol: true })}Move money back from a future month.`,
  ]);
  // Its button opens the Overspent view.
  fireEvent.click(within(card).getByRole("button", { name: "Show" }));
  expect(screen.getByRole("tab", { name: /Overspent/ }).getAttribute("aria-selected")).toBe("true");
  cleanup();
  setup(demoBudget(), { categories: [] });
  expect(screen.queryByRole("region", { name: "Needs you" })).toBeNull();
});

it("goes to the month that's short from its row", () => {
  const onMonth = vi.fn();
  render(
    <ToastProvider>
      <BudgetPage budget={demoBudget()} summary={engineSummary({ futureShortfalls: [{ month: "2027-02", amount: 100 }] })} month={month}
        edit={vi.fn()} transform={vi.fn()} onEditorChange={vi.fn()} onEditCategory={vi.fn()} onMonth={onMonth} />
    </ToastProvider>,
  );
  fireEvent.click(within(screen.getByRole("region", { name: "Needs you" })).getByRole("button", { name: "Show" }));
  expect(onMonth).toHaveBeenCalledWith("2027-02");
});

it("says what's held for later months in Unassigned's own line, and leaves out the tip that says the same", async () => {
  localStorage.clear();
  const tip = (id: string, title: string) => ({ id, title, text: "Said once.", action: { kind: "learn" as const, label: "Learn more" }, amounts: [], months: [] });
  vi.mocked(api.guideTip).mockResolvedValue(tip("ahead", "Assigned ahead"));
  setup(demoBudget(), { futureAssigned: 5000, futureReadyToAssign: 0 });
  await act(async () => {});
  expect(screen.getByText(`${money(5000, { symbol: true })} is set aside for later months`).closest(".rta")).toBeTruthy();
  expect(screen.queryByRole("region", { name: "Assigned ahead" })).toBeNull();
  cleanup();
  // Rent is overspent: its row says it, so the tip about it waits, not put away for good.
  vi.mocked(api.guideTip).mockResolvedValue(tip("overspendCarried", "Last month's overspending"));
  setup();
  await act(async () => {});
  expect(screen.queryByRole("region", { name: "Last month's overspending" })).toBeNull();
  expect(guideList("seen")).toEqual([]);
  cleanup();
  // With nothing overspent, it's a tip as any other.
  setup(demoBudget(), { categories: [] });
  expect(await screen.findByRole("region", { name: "Last month's overspending" })).toBeTruthy();
  vi.mocked(api.guideTip).mockResolvedValue(null);
});

it("a check-in step's Assign brings the check-in back once its popover closes", async () => {
  setup();
  const opened = vi.fn();
  const stop = onGuideOpen(opened);
  try {
    checkinReturn.arm();
    act(() => requestBudgetAction({ kind: "assign" }));
    const popover = await screen.findByRole("dialog", { name: "Assign money" });
    fireEvent.click(within(popover).getByRole("button", { name: "Cancel" }));
    await vi.waitFor(() => expect(opened).toHaveBeenCalledWith({ open: "checkin" }));
  } finally {
    stop();
    checkinReturn.cancel();
  }
});

it("shows one guide card at a time: a tip that's due, then the first month once it's put away; in practice, neither", async () => {
  localStorage.clear();
  const journey: Journey = {
    milestones: [{ id: "accounts", title: "Add your accounts", text: "Add every account you spend from.", done: false, action: { kind: "addAccount", label: "Add an account" } }],
  };
  vi.mocked(api.guideJourney).mockResolvedValue(journey);
  vi.mocked(api.guideTip).mockResolvedValue({ id: "welcome", title: "New to envelope budgeting?", text: "Learn the method in a minute.", action: { kind: "lesson", label: "How it works" }, amounts: [], months: [] });
  const page = (budgetId: string) => (
    <ToastProvider>
      <BudgetPage budget={demoBudget()} budgetId={budgetId} summary={engineSummary()} month={month} edit={vi.fn()} transform={vi.fn()} onEditorChange={vi.fn()} onEditCategory={vi.fn()} />
    </ToastProvider>
  );
  render(page("mine"));
  expect(await screen.findByRole("region", { name: "New to envelope budgeting?" })).toBeTruthy();
  expect(screen.queryByRole("region", { name: "Your first month" })).toBeNull();
  // Put away: the first month has the place.
  vi.mocked(api.guideTip).mockResolvedValue(null);
  fireEvent.click(screen.getByRole("button", { name: "Hide tip" }));
  expect(await screen.findByRole("region", { name: "Your first month" })).toBeTruthy();
  expect(screen.queryByRole("region", { name: "New to envelope budgeting?" })).toBeNull();
  cleanup();
  // The practice budget has its bar, and nothing else from the guide.
  vi.mocked(api.guideTip).mockClear();
  practice.remember("practice-1", "mine");
  render(page("practice-1"));
  await act(async () => {});
  expect(api.guideTip).not.toHaveBeenCalled();
  expect(screen.queryByRole("region", { name: "Your first month" })).toBeNull();
  vi.mocked(api.guideJourney).mockResolvedValue(null);
});

it("shows exactly an attention group's categories when search opens one, until a view is chosen again", async () => {
  // The shared read's members (Request 57), even where this page's own Underfunded would list others.
  setup();
  const rows = () => [...document.querySelectorAll<HTMLElement>(".budget-row[data-category]")].map((r) => r.dataset.category);
  act(() => requestBudgetAction({ kind: "view", view: "underfunded", categoryIds: ["rent"] }));
  await vi.waitFor(() => expect(rows()).toEqual(["rent"]));
  fireEvent.click(screen.getByRole("tab", { name: /Underfunded/ }));
  await vi.waitFor(() => expect(rows()).toEqual(["groceries"]));
});

it("comes back from a trip through search with its view and selection (Request 57, window follow-up 6)", async () => {
  // App keeps what the page last told it and asks for it back when search's Back closes.
  const states: BudgetPageState[] = [];
  const page = () => (
    <ToastProvider>
      <BudgetPage
        budget={demoBudget()}
        summary={engineSummary({
          categories: demoBudget().categories.map((c) => ({ id: c.id, available: c.id === "rent" ? -500 : 0, availableIndicator: c.id === "rent" ? "cash" : "none", needed: c.id === "groceries" ? 1200 : 0,
            stillNeeded: c.id === "groceries" ? 1200 : c.id === "rent" ? 500 : 0, status: c.id === "groceries" ? "underfunded" : c.id === "rent" ? "negative" : "zero" })),
        })}
        month={month}
        edit={vi.fn()}
        transform={vi.fn()}
        onEditorChange={vi.fn()}
        onEditCategory={vi.fn()}
        onState={(s) => states.push(s)}
      />
    </ToastProvider>
  );
  const rows = () => [...document.querySelectorAll<HTMLElement>(".budget-row[data-category]")].map((r) => r.dataset.category);
  const tab = (name: RegExp) => screen.getByRole("tab", { name });
  render(page());
  fireEvent.click(tab(/Underfunded/));
  await vi.waitFor(() => expect(rows()).toEqual(["groceries"]));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select Groceries" }));
  await vi.waitFor(() => expect(states.at(-1)).toMatchObject({ view: "underfunded", selected: ["groceries"] }));
  const was = states.at(-1)!;
  // Search opened a result on another page: Budget is left, and comes back as new.
  cleanup();
  render(page());
  expect(tab(/All/).getAttribute("aria-selected")).toBe("true");
  act(() => requestBudgetAction({ kind: "restore", state: was }));
  await vi.waitFor(() => expect(tab(/Underfunded/).getAttribute("aria-selected")).toBe("true"));
  expect(rows()).toEqual(["groceries"]);
  expect(document.querySelector(".budget-row[data-category=groceries]")?.getAttribute("aria-selected")).toBe("true");
  // A category deleted meanwhile isn't selected; an attention group's exact members come back too.
  act(() => requestBudgetAction({ kind: "restore", state: { view: "underfunded", members: { view: "underfunded", month, ids: ["rent"] }, selected: ["gone", "rent"] } }));
  await vi.waitFor(() => expect(rows()).toEqual(["rent"]));
  expect(states.at(-1)?.selected).toEqual(["rent"]);
});

it("brings another category's details in whole, or without what's said of it when that takes a while", async () => {
  // What's said of each category takes a moment: Groceries' never comes.
  const says = (text: string) => ({ title: "", lines: [], total: { label: "", amount: 0 }, says: [{ text, amounts: [], months: [] }], lesson: "overspending" });
  vi.mocked(api.guideExplain).mockImplementation((_b, _m, subject) =>
    (subject as { id: string }).id === "groceries" ? new Promise(() => {}) : Promise.resolve(says("Said of Coffee.") as never));
  setup();
  const named = (name: string) => screen.getAllByRole("button").find((b) => b.textContent?.startsWith(name))!;
  const inspector = screen.getByRole("complementary", { name: "Details" });
  fireEvent.click(named("Coffee"));
  // Not its figures first and the words after, moving what's under them.
  expect(within(inspector).queryByRole("heading", { name: /^Coffee/ })).toBeNull();
  await within(inspector).findByRole("heading", { name: /^Coffee/ });
  expect(within(inspector).getByText("Said of Coffee.")).toBeTruthy();
  // One that takes long enough to notice shows without them.
  fireEvent.click(named("Groceries"));
  expect(within(inspector).getByRole("heading", { name: /^Coffee/ })).toBeTruthy();
  await within(inspector).findByRole("heading", { name: "Groceries" });
  expect(within(inspector).queryByText("Said of Coffee.")).toBeNull();
  vi.mocked(api.guideExplain).mockImplementation(async () => null as never);
});
