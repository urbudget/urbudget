// The forms' tours (GuideTour.tsx): their stops in the order the fields are on the form, the ?
// that starts them, starting by itself only once and only from the guide or practice, and
// Escape ending the tour alone.
import type React from "react";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const STOPS = {
  transaction: [
    ["amount", "How much, and which way."],
    ["payee", "Who you paid, or who paid you."],
    ["category", "The category it comes out of."],
    ["transfer", "Paying a card or moving money to savings? That's a transfer."],
    ["split", "One payment for several things? Split it."],
    ["cleared", "Mark it cleared once your bank shows it."],
  ],
  account: [
    ["type", "Budget accounts hold the money you plan with."],
    ["balance", "What's in it today, as your bank shows it."],
    ["netWorth", "Leave it on to count this account in your net worth."],
  ],
  target: [
    ["behavior", "Set aside puts the whole amount in every period."],
    ["amount", "How much each period, or the total to reach."],
    ["repeat", "How often it comes round."],
    ["due", "When it's due."],
  ],
} as const;
const TITLES = { transaction: "Filling in a transaction", account: "Adding an account", target: "Setting a target" };
const learnContent: Learn = {
  tracks: [],
  glossary: [],
  tours: [],
  forms: (["transaction", "account", "target"] as const).map((page) => ({
    page,
    title: TITLES[page],
    stops: STOPS[page].map(([id, text]) => ({ id, text })),
  })),
  tasks: [],
  pageHelp: [],
};

vi.mock("./bridge", async (original) => {
  const real = await original<typeof import("./bridge")>();
  return { ...real, api: { ...real.api, guideLearn: vi.fn(async () => learnContent) } };
});
import { AccountForm, ScheduleDialog, TransactionForm } from "./forms";
import { TargetEditor } from "./TargetEditor";
import { FORM_SETTLE_MS, Tour } from "./GuideTour";
import { formStops, GuideActionsContext, guideList, inPageOrder, practice, type GuideActions, type Learn } from "./guideState";
import { setPref } from "./prefs";
import { demoBudget } from "./demo.fixture";
import type { Category, Transaction } from "./types";

const text = (form: keyof typeof STOPS, id: string) => STOPS[form].find(([s]) => s === id)![1];
const actions = (over: Partial<GuideActions> = {}): GuideActions => ({
  categorize: vi.fn(),
  reconcile: vi.fn(),
  add: vi.fn(),
  import: vi.fn(),
  addAccount: vi.fn(),
  openBudget: vi.fn(async () => {}),
  budgetId: "mine",
  ...over,
});
const withActions = (children: React.ReactNode, a = actions()) => <GuideActionsContext.Provider value={a}>{children}</GuideActionsContext.Provider>;

/** Laid out as a browser would, except the fields `hidden` names (display: none). */
function laidOut(hidden: string[] = []) {
  vi.spyOn(Element.prototype, "getClientRects").mockImplementation(function (this: Element) {
    const gone = hidden.some((id) => this.matches(`[data-form-stop="${id}"]`));
    return (gone ? [] : [{}]) as unknown as DOMRectList;
  });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ top: 100, left: 100, bottom: 130, right: 220, width: 120, height: 30, x: 100, y: 100, toJSON() {} });
}
/** Walks the tour to its end, returning the text of each stop in turn. */
function walk(title: string) {
  const tour = screen.getByRole("dialog", { name: title });
  const total = Number(/of (\d+)/.exec(within(tour).getByText(/^1 of \d+$/).textContent ?? "")![1]);
  const seen: string[] = [];
  for (let i = 0; i < total; i++) {
    expect(within(tour).getByText(`${i + 1} of ${total}`)).toBeTruthy();
    seen.push(tour.querySelector(".guide-bubble p")!.textContent ?? "");
    fireEvent.click(within(tour).getByRole("button", { name: i === total - 1 ? "Done" : "Next" }));
  }
  expect(screen.queryByRole("dialog", { name: title })).toBeNull();
  return seen;
}
const startTour = async (title: string) => {
  fireEvent.click(screen.getByRole("button", { name: "Help with this form" }));
  return screen.findByRole("dialog", { name: title });
};
/** Long enough for a tour that would start by itself to have started. */
const settled = () => act(() => new Promise((done) => setTimeout(done, FORM_SETTLE_MS + 150)));

const newTransaction = (props: Partial<React.ComponentProps<typeof TransactionForm>> = {}) => (
  <TransactionForm budget={demoBudget()} isNew repeatable close={vi.fn()} save={vi.fn()} {...props} />
);

beforeEach(() => localStorage.clear());
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("maps the engine's form stops to the fields marked for them, leaving out any desktop has no field for", () => {
  const stops = formStops("account", [{ page: "account", title: "Adding an account", stops: [{ id: "type", text: "Type." }, { id: "bank", text: "Bank." }, { id: "netWorth", text: "Net worth." }] }]);
  expect(stops).toEqual([
    { id: "type", target: '[data-form-stop="type"]', text: "Type." },
    { id: "netWorth", target: '[data-form-stop="netWorth"]', text: "Net worth." },
  ]);
  expect(formStops("target", [])).toEqual([]);
  // Sorted by where they are, not where the engine put them.
  const host = document.createElement("div");
  host.innerHTML = "<i id=a></i><b><i id=b></i></b><i id=c></i>";
  const [a, b, c] = ["a", "b", "c"].map((id) => host.querySelector(`#${id}`)!);
  expect(inPageOrder([{ element: c }, { element: a }, { element: b }]).map((f) => f.element.id)).toEqual(["a", "b", "c"]);
});

it("the transaction form's ? walks its fields in the order they're on the form", async () => {
  laidOut();
  render(withActions(newTransaction()));
  await startTour(TITLES.transaction);
  // Transfer is the button at the top; the category's section holds the Split button.
  expect(walk(TITLES.transaction)).toEqual(["transfer", "payee", "amount", "category", "split", "cleared"].map((id) => text("transaction", id)));
  // It started by hand: it won't start by itself later.
  expect(guideList("forms")).toEqual(["transaction"]);
});

it("leaves out the stops whose field isn't on the form, or isn't showing", async () => {
  laidOut(["split"]);
  const b = demoBudget();
  const transfer: Transaction = { ...b.transactions[0], amount: -5000, transferAccountId: "savings", transferStatus: "uncleared", splits: [] };
  // A transfer between budget accounts: no payee, no category, no Split.
  const view = render(withActions(<TransactionForm budget={b} initial={transfer} close={vi.fn()} save={vi.fn()} />));
  await startTour(TITLES.transaction);
  expect(walk(TITLES.transaction)).toEqual(["transfer", "amount", "cleared"].map((id) => text("transaction", id)));
  view.unmount();
  // A schedule's has no cleared box, and here Split is there but not showing.
  render(withActions(<ScheduleDialog budget={b} save={vi.fn()} close={vi.fn()} />));
  await startTour(TITLES.transaction);
  expect(walk(TITLES.transaction)).toEqual(["transfer", "payee", "amount", "category"].map((id) => text("transaction", id)));
});

it("the account form's tour has net worth only for a tracking account", async () => {
  laidOut();
  render(withActions(<AccountForm budget={demoBudget()} close={vi.fn()} save={vi.fn()} />));
  await startTour(TITLES.account);
  expect(walk(TITLES.account)).toEqual(["type", "balance"].map((id) => text("account", id)));
  fireEvent.change(screen.getByRole("combobox", { name: "Account type" }), { target: { value: "investment" } });
  await startTour(TITLES.account);
  expect(walk(TITLES.account)).toEqual(["type", "balance", "netWorth"].map((id) => text("account", id)));
});

it("the target editor's tour follows what the target is", async () => {
  laidOut();
  const groceries: Category = { id: "groceries", name: "Groceries", group: "Essentials", target: 0 };
  const editor = (goal?: Record<string, unknown>) =>
    withActions(<TargetEditor category={{ ...groceries, goal }} budget={{ ...demoBudget(), categories: [{ ...groceries, goal }] }} transform={vi.fn(async () => {})} open onOpenChange={vi.fn()} onSaved={vi.fn()} />);
  // A new one sets aside each month, due on a day of it.
  const view = render(editor());
  await startTour(TITLES.target);
  expect(walk(TITLES.target)).toEqual(["amount", "behavior", "repeat", "due"].map((id) => text("target", id)));
  view.unmount();
  render(editor({ goal_type: "NEED", goal_cadence: 13, goal_cadence_frequency: 1, goal_target_date: "2027-06-01" }));
  await startTour(TITLES.target);
  expect(walk(TITLES.target)).toEqual(["amount", "behavior", "repeat", "due"].map((id) => text("target", id)));
  cleanup();
  // Keeping a balance has no repeat and no date.
  render(editor({ goal_type: "TB" }));
  await startTour(TITLES.target);
  expect(walk(TITLES.target)).toEqual(["amount", "behavior"].map((id) => text("target", id)));
});

it("Escape and a click outside end the tour alone: the form stays open, keeps focus, and still saves", async () => {
  laidOut();
  const close = vi.fn();
  const save = vi.fn();
  render(withActions(newTransaction({ close, save })));
  const form = screen.getByRole("dialog", { name: "New transaction" });
  const focused = document.activeElement;
  expect(form.contains(focused)).toBe(true);
  const tour = await startTour(TITLES.transaction);
  expect(tour.contains(document.activeElement)).toBe(true);
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("dialog", { name: TITLES.transaction })).toBeNull();
  expect(close).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(focused);
  await startTour(TITLES.transaction);
  fireEvent.mouseDown(document.querySelector(".guide-shade")!);
  expect(screen.queryByRole("dialog", { name: TITLES.transaction })).toBeNull();
  expect(close).not.toHaveBeenCalled();
  fireEvent.change(within(form).getByRole("textbox", { name: /Amount/ }), { target: { value: "12.50" } });
  await act(async () => fireEvent.click(within(form).getByRole("button", { name: "Add transaction" })));
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ amount: -1250 }));
  // With the tour gone, Escape is the form's again: something is typed in it, so it asks first.
  fireEvent.keyDown(document, { key: "Escape" });
  fireEvent.click(within(screen.getByRole("dialog", { name: "Discard your changes?" })).getByRole("button", { name: "Discard" }));
  expect(close).toHaveBeenCalled();
});

it("starts by itself once, the first time the guide opens the form", async () => {
  laidOut();
  const view = render(withActions(newTransaction({ guided: true })));
  // Not before the dialog has settled.
  expect(screen.queryByRole("dialog", { name: TITLES.transaction })).toBeNull();
  expect(await screen.findByRole("dialog", { name: TITLES.transaction }, { timeout: 2000 })).toBeTruthy();
  expect(guideList("forms")).toEqual(["transaction"]);
  fireEvent.keyDown(document, { key: "Escape" });
  view.unmount();
  // The second time, it's behind the ?.
  render(withActions(newTransaction({ guided: true })));
  await settled();
  expect(screen.queryByRole("dialog", { name: TITLES.transaction })).toBeNull();
  // Each form has its own first time.
  render(withActions(<AccountForm budget={demoBudget()} guided close={vi.fn()} save={vi.fn()} />));
  expect(await screen.findByRole("dialog", { name: TITLES.account }, { timeout: 2000 })).toBeTruthy();
});

it("never starts by itself on an ordinary open, or with tips switched off", async () => {
  laidOut();
  const view = render(withActions(newTransaction()));
  await settled();
  expect(screen.queryByRole("dialog", { name: TITLES.transaction })).toBeNull();
  view.unmount();
  setPref("tips", false);
  render(withActions(newTransaction({ guided: true })));
  await settled();
  expect(screen.queryByRole("dialog", { name: TITLES.transaction })).toBeNull();
  expect(guideList("forms")).toEqual([]);
  // The ? still works.
  expect(await startTour(TITLES.transaction)).toBeTruthy();
});

it("starts by itself in the practice budget, however the form was opened", async () => {
  laidOut();
  practice.remember("practice-1", "mine");
  const groceries: Category = { id: "groceries", name: "Groceries", group: "Essentials", target: 0 };
  render(withActions(<TargetEditor category={groceries} budget={{ ...demoBudget(), categories: [groceries] }} transform={vi.fn(async () => {})} open onOpenChange={vi.fn()} onSaved={vi.fn()} />, actions({ budgetId: "practice-1" })));
  expect(await screen.findByRole("dialog", { name: TITLES.target }, { timeout: 2000 })).toBeTruthy();
  expect(guideList("forms")).toEqual(["target"]);
  cleanup();
  // Not in another budget while a practice budget exists.
  render(withActions(<AccountForm budget={demoBudget()} close={vi.fn()} save={vi.fn()} />, actions({ budgetId: "mine" })));
  await settled();
  expect(screen.queryByRole("dialog", { name: TITLES.account })).toBeNull();
});

it("brings a stop out from under a header pinned over it before lighting it", async () => {
  // Budget's rows scroll under its pinned summary and table header: a row the browser counts as
  // in view can be hidden behind them.
  render(
    <div id="box" style={{ overflowY: "auto" }}>
      <div id="pinned" style={{ position: "sticky" }}>Header</div>
      <div id="row">Rent</div>
    </div>,
  );
  const box = document.getElementById("box")!;
  Object.defineProperty(box, "scrollHeight", { value: 1000 });
  Object.defineProperty(box, "clientHeight", { value: 300 });
  box.scrollTop = 400;
  const rowTop = () => 90 + (400 - box.scrollTop);
  vi.spyOn(Element.prototype, "getClientRects").mockReturnValue([{}] as unknown as DOMRectList);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const rect = (top: number, height: number) => ({ top, bottom: top + height, left: 100, right: 300, width: 200, height, x: 100, y: top, toJSON() {} });
    return this.id === "row" ? rect(rowTop(), 30) : this.id === "pinned" ? rect(84, 116) : rect(0, 900);
  });
  const pinned = document.getElementById("pinned")!;
  const row = document.getElementById("row")!;
  const at = vi.fn((_x: number, y: number) => (y < 200 ? [pinned, box] : [row, box]));
  Object.assign(document, { elementsFromPoint: at });
  try {
    render(<Tour stops={[{ id: "row", target: "#row", text: "Assigned is what you've put in." }]} title="Tour" close={vi.fn()} />);
    expect(await screen.findByRole("dialog", { name: "Tour" })).toBeTruthy();
    // Scrolled back by the header's overlap and a little more: the row is below the header now.
    expect(box.scrollTop).toBe(278);
    expect(rowTop()).toBeGreaterThan(200);
  } finally {
    delete (document as { elementsFromPoint?: unknown }).elementsFromPoint;
  }
});
