import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, expect, it, onTestFinished, vi } from "vitest";

vi.mock("./bridge", () => ({
  api: {
    action: vi.fn(async (b: unknown) => b),
    reports: vi.fn(async () => ({ ageOfMoney: 23 })),
    guideTip: vi.fn(async () => null),
    guideJourney: vi.fn(async () => null),
    needsCategory: vi.fn(async (_b: unknown, asOfDate: string) => ({ asOfDate, count: 0, amount: 0, byAccount: {}, transactions: [] })),
  },
  read: vi.fn(),
}));
import { BudgetPage } from "./BudgetPage";
import { api, read } from "./bridge";
import { checkinReturn, guideList, onGuideOpen, practice, type Journey } from "./guideState";
import { requestBudgetAction, type BudgetPageState } from "./Guide";
import { categoryActivity } from "./ActivityPopover";
import { demoBudget } from "./demo";
import { getPref, setPref } from "./prefs";
import { editableAmount, money } from "./format";
import { ToastProvider } from "./ui";
import { today, type Budget, type Summary } from "./types";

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

function setup(initial: Budget = demoBudget(), more: Partial<Summary> = {}) {
  let budget = initial;
  const groceries = budget.categories.find((c) => c.id === "groceries")!;
  const summary: Summary = {
    readyToAssign: 1000,
    assigned: 0,
    activity: 0,
    available: 0,
    income: 0,
    netWorth: 0,
    accounts: [],
    categories: budget.categories.map((c) => ({
      id: c.id,
      assigned: 0,
      activity: c.id === groceries.id ? -47975 : 0,
      available: c.id === "rent" ? -500 : 0,
      carried: 0,
      needed: c.id === groceries.id ? 1200 : 0,
    })),
    ...more,
  };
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
        transform={vi.fn()}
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
  const summary = (needed: number): Summary => ({
    readyToAssign: 1000,
    assigned: 0,
    activity: 0,
    available: 0,
    income: 0,
    netWorth: 0,
    accounts: [],
    categories: budget.categories.map((c) => ({
      id: c.id,
      assigned: 0,
      activity: 0,
      available: c.id === "groceries" ? 1200 - needed : 0,
      carried: 0,
      needed: c.id === "groceries" ? needed : 0,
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

it("renames a category in place with F2 and Enter", () => {
  const { result, groceries } = setup();
  const name = screen.getAllByRole("button").find((b) => b.textContent?.startsWith("Groceries"))!;
  fireEvent.keyDown(name, { key: "F2" });
  const input = screen.getByRole("textbox", { name: "Rename Groceries" });
  fireEvent.change(input, { target: { value: "Food shop" } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(result().categories.find((c) => c.id === groceries.id)!.name).toBe("Food shop");
});

it("puts nothing back from an Assigned amount that was only focused when the budget changed under it", () => {
  // An assistant's card applied while Groceries' amount had focus (a script, or focus going back
  // and forth, can leave it there): leaving the field saved the amount it took focus with, which
  // put the card's change back by itself and took the card's Undo away.
  const budget = demoBudget();
  const edit = vi.fn();
  const summary = (assigned: number): Summary => ({
    readyToAssign: 0,
    assigned,
    activity: 0,
    available: 0,
    income: 0,
    netWorth: 0,
    accounts: [],
    categories: budget.categories.map((c) => ({ id: c.id, assigned: c.id === "groceries" ? assigned : 0, activity: 0, available: 0, carried: 0 })),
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

it("counts category activity like the budget: split lines and transfers out of the budget", () => {
  const b = demoBudget();
  b.accounts.push({ id: "asset", name: "Investment", kind: "tracking", onBudget: false, openingBalance: 0, archived: false });
  const date = `${month}-20`;
  b.transactions.push(
    {
      id: "split",
      date,
      accountId: "checking",
      payee: "Market",
      memo: "",
      amount: -9000,
      status: "cleared",
      splits: [
        { categoryId: "groceries", amount: -6000, memo: "Food" },
        { categoryId: "gifts", amount: -3000 },
      ],
      transferAccountId: null,
      transferStatus: null,
    },
    {
      // Recorded from the tracking side: the budget side received 50.00 into Groceries.
      id: "from-asset",
      date,
      accountId: "asset",
      payee: "",
      memo: "",
      amount: -5000,
      status: "cleared",
      splits: [{ categoryId: "groceries", amount: -5000 }],
      transferAccountId: "checking",
      transferStatus: "cleared",
    },
    {
      id: "between-budget-accounts",
      date,
      accountId: "checking",
      payee: "",
      memo: "",
      amount: -1000,
      status: "cleared",
      splits: [{ categoryId: "groceries", amount: -1000 }],
      transferAccountId: "savings",
      transferStatus: "cleared",
    },
  );
  const lines = categoryActivity(b, "groceries", month);
  const byKey = new Map(lines.map((l) => [l.key, l]));
  expect(byKey.get("split:0")).toMatchObject({ amount: -6000, memo: "Food", account: "Everyday account" });
  expect(byKey.get("from-asset:0")).toMatchObject({ amount: 5000, payee: "Transfer: Investment", account: "Everyday account" });
  expect(byKey.has("between-budget-accounts:0")).toBe(false);
  expect(byKey.has("split:1")).toBe(false);
  // The two demo grocery purchases are on the credit card, which is a budget account.
  expect(lines.filter((l) => l.key.startsWith("t")).map((l) => l.amount)).toEqual([-19225, -28750]);
});

it("shows a category's transactions from its Activity and opens them in the register", () => {
  const { onOpenRegister } = setup();
  fireEvent.click(screen.getByRole("button", { name: /activity in Groceries/ }));
  const popover = screen.getByRole("dialog", { name: "Groceries activity" });
  expect(within(popover).getAllByText("The neighborhood market")).toHaveLength(2);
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
  const b = produce(demoBudget(), (d) => {
    d.subcategories = [{ id: "sc-market", categoryId: "groceries", name: "Market", archived: false }];
    const bought = d.transactions.find((t) => t.splits.some((s) => s.categoryId === "groceries"))!;
    (bought.splits.find((s) => s.categoryId === "groceries") as { subcategoryId?: string }).subcategoryId = "sc-market";
  });
  vi.mocked(read).mockResolvedValue({
    parentCategoryId: "groceries", from: month, to: month, total: 47475, transactionCount: 2, lineCount: 2, lines: [],
    rows: [
      { subcategoryId: "sc-market", name: "Market", amount: 28750, transactionCount: 1, lineCount: 1 },
      { subcategoryId: null, amount: 18725, transactionCount: 1, lineCount: 1 },
    ],
  });
  const { onOpenRegister } = setup(b);
  fireEvent.click(screen.getByRole("button", { name: /activity in Groceries/ }));
  const popover = screen.getByRole("dialog", { name: "Groceries activity" });
  const rows = await within(popover).findByRole("group", { name: "Spending by subcategory" });
  expect(read).toHaveBeenCalledWith(expect.anything(), "subcategory_breakdown", {
    request: { from: month, to: month, accountIds: [], categoryIds: [], parentCategoryId: "groceries" },
  }, expect.anything());
  // The Activity total and lines are as before; Spending is its own, narrower subtotal.
  expect(within(popover).getAllByText("The neighborhood market")).toHaveLength(2);
  expect(within(popover).getByText("-479.75 SAR")).toBeTruthy();
  expect(within(rows).getByRole("button", { name: /^Spending/ }).textContent).toContain(money(47475));
  expect(within(rows).getByRole("button", { name: /^No subcategory/ }).textContent).toContain(money(18725));
  // What Spending leaves out of Activity is said (here 5.00 SAR moved to or from investments).
  expect(within(rows).getByText(`Activity also counts ${money(-500)} moved to or from investments, which Spending leaves out.`)).toBeTruthy();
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

it("reads no breakdown for a category without subcategories", () => {
  vi.mocked(read).mockClear();
  setup();
  fireEvent.click(screen.getByRole("button", { name: /activity in Groceries/ }));
  const popover = screen.getByRole("dialog", { name: "Groceries activity" });
  expect(within(popover).queryByRole("group", { name: "Spending by subcategory" })).toBeNull();
  expect(read).not.toHaveBeenCalled();
});

it("shows the cash age", async () => {
  setup();
  expect(await screen.findByText("23 days")).toBeTruthy();
});

it("creates, changes and removes a target from the inspector", () => {
  const { result } = setup();
  const coffee = () => result().categories.find((c) => c.id === "coffee")!;
  fireEvent.click(screen.getAllByRole("button").find((b) => b.textContent?.startsWith("Coffee"))!);
  const inspector = screen.getByRole("complementary", { name: "Details" });
  const before = coffee().target;
  fireEvent.click(within(inspector).getByRole("button", { name: before ? "Edit target" : "Create target" }));
  fireEvent.change(within(inspector).getByLabelText("Amount"), { target: { value: "50*3" } });
  fireEvent.change(within(inspector).getByLabelText("Target behavior"), { target: { value: "refill" } });
  fireEvent.click(within(inspector).getByRole("button", { name: "Save target" }));
  expect(coffee().target).toBe(15000);
  expect(coffee().goal).toMatchObject({ goal_type: "NEED", goal_needs_whole_amount: false, goal_target: 150000 });
  expect(screen.getByText(/the target for Coffee/)).toBeTruthy();

  fireEvent.click(within(inspector).getByRole("button", { name: "Edit target" }));
  fireEvent.click(within(inspector).getByRole("button", { name: "Remove target" }));
  expect(coffee().target).toBe(0);
  expect(coffee().goal).toBeNull();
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
])("includes uncategorized spending once in monthly totals, credit=$credit", ({ credit }) => {
  const budget = demoBudget();
  setup(budget, {
    assigned: 10000, activity: -1000, available: 11000,
    uncategorized: -2500, uncategorizedCredit: credit,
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
  expect(within(inspector).getByText("-10.00 SAR")).toBeTruthy();
  expect(inspector.querySelector(".inspector-amount")?.textContent).toContain("110.00 SAR");
});

it("says how much spending needs a category, as the engine's one set counts it, and opens just those", async () => {
  // The count is the engine's (attention.rs needs_category), asked for through today.
  onTheFifteenth();
  const day = today();
  vi.mocked(api.needsCategory).mockResolvedValueOnce({ asOfDate: day, count: 2, amount: 9000, byAccount: { checking: 2 }, transactions: [] });
  const { onOpenRegister } = setup(demoBudget());
  expect(vi.mocked(api.needsCategory).mock.calls.at(-1)?.[1]).toBe(day);
  const notice = await screen.findByRole("status");
  await vi.waitFor(() => expect(notice.querySelector("strong")!.textContent).toBe("2 transactions need a category"));
  expect(notice.textContent).toContain(`${money(9000, { symbol: true })} counts as overspending until they have one.`);
  fireEvent.click(within(notice).getByRole("button", { name: "Review" }));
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

it("leaves the note about future months to the Assigned ahead tip while it shows, but not a month that's short", async () => {
  localStorage.clear();
  vi.mocked(api.guideTip).mockResolvedValue({ id: "ahead", title: "Assigned ahead", text: "You've started on next month.", action: { kind: "learn", label: "Getting a month ahead" }, amounts: [], months: [] });
  setup(demoBudget(), { futureAssigned: 5000, futureReadyToAssign: 0 });
  expect(await screen.findByRole("region", { name: "Assigned ahead" })).toBeTruthy();
  await vi.waitFor(() => expect(screen.queryByText(/Assigned to future months/)).toBeNull());
  cleanup();
  setup(demoBudget(), { futureAssigned: 5000, futureReadyToAssign: -5000, futureShortfalls: [{ month: "2027-01", amount: 5000 }] });
  await screen.findByRole("region", { name: "Assigned ahead" });
  expect(screen.getByText(/is short by/)).toBeTruthy();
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
      <BudgetPage budget={demoBudget()} budgetId={budgetId} summary={{ readyToAssign: 0, assigned: 0, activity: 0, available: 0, income: 0, netWorth: 0, accounts: [], categories: [] }} month={month} edit={vi.fn()} transform={vi.fn()} onEditorChange={vi.fn()} onEditCategory={vi.fn()} />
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
        summary={{
          readyToAssign: 0, assigned: 0, activity: 0, available: 0, income: 0, netWorth: 0, accounts: [],
          categories: demoBudget().categories.map((c) => ({ id: c.id, assigned: 0, activity: 0, available: c.id === "rent" ? -500 : 0, carried: 0, needed: c.id === "groceries" ? 1200 : 0 })),
        }}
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
