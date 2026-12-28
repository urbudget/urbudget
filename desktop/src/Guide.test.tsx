import type React from "react";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const learnContent: Learn = {
  tracks: [
    {
      id: "method",
      title: "The method",
      lessons: [
        {
          id: "minute",
          title: "The method in a minute",
          summary: "Five ideas, about a minute.",
          cards: [{ id: "have", title: "Budget the money you have", text: "Start with today.", rows: [] }],
        },
        {
          id: "numbers",
          title: "Three numbers on every category",
          summary: "Assigned, Activity and Available.",
          cards: [{ id: "available", title: "Available: what's left, and it stays", text: "It carries over.", rows: [{ label: "Assigned", amount: 30000 }], total: { label: "Available", amount: 30000 } }],
          question: { text: "What happens to what's left?", answers: ["It goes back", "It stays", "It's gone"], right: 1, why: "What's left carries over." },
        },
        {
          id: "cardPay",
          title: "Paying by card",
          summary: "Where the money goes.",
          cards: [{ id: "moves", title: "The money moves", text: "To the card's category.", rows: [] }],
          task: "cardBuy",
        },
      ],
    },
  ],
  glossary: [
    { id: "available", term: "Available", text: "What a category has left.", lesson: "numbers" },
    { id: "cashAge", term: "Cash age", text: "How long money waits.", lesson: "ahead" },
    { id: "payee", term: "Payee", text: "Who you paid, or who paid you.", lesson: "adding" },
    { id: "memo", term: "Memo", text: "A note on a transaction, for yourself.", lesson: "adding" },
    { id: "split", term: "Split", text: "One payment, several categories.", lesson: "adding" },
  ],
  tours: [{ page: "transactions", title: "Tour of Transactions", stops: [{ id: "add", text: "Add what you spend here." }] }],
  forms: [],
  // The engine's list for the page (guide/content.rs PAGE_HELP): shown in its order, only the ids Learn has.
  pageHelp: [{ page: "transactions", lessons: ["adding", "importing"], terms: ["payee", "memo", "split", "cleared", "transfer"] }],
  tasks: [
    { id: "cardBuy", title: "Buy dinner by card", hint: "Add a purchase on the card.", done: "Dining out went down." },
    { id: "cardPay", title: "Pay the card", hint: "Add a transfer.", done: "The payment category went down." },
  ],
};

vi.mock("./bridge", () => ({
  api: {
    guideTip: vi.fn(),
    guideExplain: vi.fn(),
    guideCheckin: vi.fn(),
    guideJourney: vi.fn(async () => null),
    guideTasks: vi.fn(async () => []),
    practiceBudget: vi.fn(),
    createBudget: vi.fn(),
    listBudgets: vi.fn(async () => []),
    deleteBudget: vi.fn(),
    purgeBudget: vi.fn(),
    guideLearn: vi.fn(async () => learnContent),
    guideLesson: vi.fn(async () => [
      { id: "have", title: "Budget the money you have", text: "Start with today.", rows: [{ label: "Checking", amount: 80000 }] },
      { id: "again", title: "When money comes in, do it again", text: "New money lands in Unassigned.", rows: [{ label: "Pay", amount: 120000, tone: "positive" }] },
    ]),
  },
}));
vi.mock("./cloud", async (original) => {
  const real = await original<typeof import("./cloud")>();
  return { ...real, cloud: { ...real.cloud, open: vi.fn(async () => {}) } };
});
import { api } from "./bridge";
import { cloud } from "./cloud";
import { GuideHost, GuideRows, GuideTipCard } from "./Guide";
import { addToList, checkinReturn, fillPhrase, GuideActionsContext, guideList, markSeen, movedBetweenCategories, tipsSeen, openCheckin, openExplain, openLearn, openPageHelp, practice, seenTips, startTour, TOUR_STOPS, type GuideActions, type Journey, type Learn, type Tip } from "./guideState";
import { JourneyCard, PracticeBar } from "./GuideHabit";
import { LearnPage } from "./GuideLearn";
import { money } from "./format";
import { getPref, setPref } from "./prefs";
import { ToastProvider } from "./ui";
import { today, type Budget } from "./types";

const budget: Budget = { schemaVersion: 2, name: "Mine", currency: "USD", accounts: [], categories: [], transactions: [], assignments: [] };
const month = today().slice(0, 7);
const overspent: Tip = {
  id: "overspent",
  title: "Overspending happens",
  text: "Groceries is {amount} over. Move money from a category that has some left.",
  action: { kind: "cover", label: "Cover it" },
  amount: 4000,
  categoryId: "groceries",
};
const tipCard = (props: Partial<Parameters<typeof GuideTipCard>[0]> = {}) => (
  <ToastProvider>
    <GuideTipCard budget={budget} month={month} onCover={vi.fn()} onAssign={vi.fn()} {...props} />
  </ToastProvider>
);

beforeEach(() => {
  localStorage.clear();
  vi.mocked(api.guideTip).mockReset();
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("fills a tip's amount and month in, the amount marked to stand out", () => {
  expect(fillPhrase({ text: "It's {month}. {amount} is waiting.", amounts: [0], months: ["-"] }, () => "$40.00", () => "December")).toEqual([
    { text: "It's ", bold: false },
    { text: "December", bold: false },
    { text: ". ", bold: false },
    { text: "$40.00", bold: true },
    { text: " is waiting.", bold: false },
  ]);
});

it("keeps the tips it has shown for this device, once each", () => {
  expect(seenTips()).toEqual([]);
  markSeen("welcome");
  markSeen("overspent");
  markSeen("welcome");
  expect(seenTips()).toEqual(["welcome", "overspent"]);
});

it("shows the engine's tip, and its button does the job and marks it seen", async () => {
  vi.mocked(api.guideTip).mockResolvedValue(overspent);
  const onCover = vi.fn();
  render(tipCard({ onCover }));
  const card = await screen.findByRole("region", { name: "Overspending happens" });
  expect(within(card).getByText(money(4000, { symbol: true })).tagName).toBe("STRONG");
  expect(api.guideTip).toHaveBeenCalledWith(budget, month, today(), [], expect.anything());
  vi.mocked(api.guideTip).mockResolvedValue(null);
  fireEvent.click(within(card).getByRole("button", { name: "Cover it" }));
  expect(onCover).toHaveBeenCalledWith("groceries");
  expect(seenTips()).toEqual(["overspent"]);
  // Asked again with it seen: the engine moves on (here, to nothing).
  await vi.waitFor(() => expect(api.guideTip).toHaveBeenLastCalledWith(budget, month, today(), ["overspent"], expect.anything()));
  await vi.waitFor(() => expect(screen.queryByRole("region")).toBeNull());
});

it("closing a tip marks it seen too", async () => {
  vi.mocked(api.guideTip).mockResolvedValue(overspent);
  render(tipCard());
  const card = await screen.findByRole("region", { name: "Overspending happens" });
  fireEvent.click(within(card).getByRole("button", { name: "Hide tip" }));
  expect(seenTips()).toEqual(["overspent"]);
});

it("asks for no tip in another month, behind the setup card, or with tips switched off", async () => {
  vi.mocked(api.guideTip).mockResolvedValue(overspent);
  const view = render(tipCard({ month: "2001-01" }));
  view.rerender(tipCard({ hidden: true }));
  setPref("tips", false);
  view.rerender(tipCard());
  await act(async () => {});
  expect(api.guideTip).not.toHaveBeenCalled();
  expect(screen.queryByRole("region")).toBeNull();
  setPref("tips", true);
  expect(await screen.findByRole("region", { name: "Overspending happens" })).toBeTruthy();
});

it("a tip that fails to come is no tip, never an error", async () => {
  vi.mocked(api.guideTip).mockRejectedValue(new Error("engine"));
  render(tipCard());
  await act(async () => {});
  expect(screen.queryByRole("region")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("the welcome tip opens How it works, whose last card starts the tour", async () => {
  vi.mocked(api.guideTip).mockResolvedValue({
    id: "welcome",
    title: "New to envelope budgeting?",
    text: "Learn the method in a minute, or take a look around this page.",
    action: { kind: "lesson", label: "How it works" },
    other: { kind: "tour", label: "Show me around" },
  });
  const toBudget = vi.fn();
  render(
    <ToastProvider>
      <GuideTipCard budget={budget} month={month} onCover={vi.fn()} onAssign={vi.fn()} />
      <GuideHost toPage={toBudget} />
    </ToastProvider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: "How it works" }));
  expect(await screen.findByRole("heading", { name: "Budget the money you have" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Next" }));
  const dialog = screen.getByRole("dialog", { name: "How budgeting works" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Show me around" }));
  expect(toBudget).toHaveBeenCalledWith("budget");
  expect(seenTips()).toEqual(["welcome"]);
  expect(guideList("lessons")).toEqual(["minute"]);
});

it("the first version's card tip still opens urbudget.app's guide to cards", async () => {
  vi.mocked(api.guideTip).mockResolvedValue({
    id: "card",
    title: "Paying by card",
    text: "When you pay by card, the money for it moves from the category to Visa.",
    action: { kind: "guide", label: "How cards work" },
    path: "/getting-started/app/#credit-cards",
  });
  render(tipCard());
  fireEvent.click(await screen.findByRole("button", { name: "How cards work" }));
  expect(cloud.open).toHaveBeenCalledWith("/getting-started/app/#credit-cards");
});

/** A Budget page's worth of the tour's targets, laid out as a browser would. */
function page({ categories = true } = {}) {
  return (
    <div>
      <button data-tour="unassigned">Unassigned</button>
      {categories && (
        <div className="budget-table">
          <div className="budget-row" data-category="rent">
            <div className="assigned-cell">500.00</div>
            <button className="available">500.00</button>
          </div>
        </div>
      )}
      <div data-tour="accounts">Accounts</div>
      <div data-tour="month">December</div>
    </div>
  );
}
function laidOut() {
  vi.spyOn(Element.prototype, "getClientRects").mockReturnValue([{}] as unknown as DOMRectList);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ top: 100, left: 100, bottom: 130, right: 220, width: 120, height: 30, x: 100, y: 100, toJSON() {} });
}

it("the tour goes to Budget and walks its stops, then closes", async () => {
  laidOut();
  const toBudget = vi.fn();
  render(
    <ToastProvider>
      {page()}
      <GuideHost toPage={toBudget} />
    </ToastProvider>,
  );
  act(() => startTour());
  expect(toBudget).toHaveBeenCalledWith("budget");
  const tour = await screen.findByRole("dialog", { name: "Tour of the Budget page" });
  for (const [i, stop] of TOUR_STOPS.entries()) {
    expect(within(tour).getByText(stop.text)).toBeTruthy();
    expect(within(tour).getByText(`${i + 1} of ${TOUR_STOPS.length}`)).toBeTruthy();
    fireEvent.click(within(tour).getByRole("button", { name: i === TOUR_STOPS.length - 1 ? "Done" : "Next" }));
  }
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("leaves out a stop whose control isn't on the page, and Escape ends the tour", async () => {
  laidOut();
  render(
    <ToastProvider>
      {page({ categories: false })}
      <GuideHost toPage={vi.fn()} />
    </ToastProvider>,
  );
  act(() => startTour());
  const tour = await screen.findByRole("dialog", { name: "Tour of the Budget page" }, { timeout: 4000 });
  expect(within(tour).getByText("1 of 3")).toBeTruthy();
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("Settings keeps the tips' switch; Learn, the tours and the check-in are on the Learn page", () => {
  render(
    <ToastProvider>
      <GuideRows />
    </ToastProvider>,
  );
  expect(screen.queryByRole("button")).toBeNull();
  const tips = screen.getByRole("switch", { name: /Tips for new budgets/ });
  expect((tips as HTMLInputElement).checked).toBe(true);
  fireEvent.click(tips);
  expect(getPref("tips")).toBe(false);
});

// Part two (learn-the-method-2.md).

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
const withActions = (a: GuideActions, children: React.ReactNode) => (
  <ToastProvider>
    <GuideActionsContext.Provider value={a}>{children}</GuideActionsContext.Provider>
  </ToastProvider>
);

it("fills every amount and month a phrase has", () => {
  const parts = fillPhrase(
    { text: "{amount} set aside of {amount2}; {amount3} to go by {month2}, from {month}.", amounts: [100, 200, 300], months: ["2026-10", "2026-11"] },
    (c) => "$" + c / 100,
    (m) => m,
  );
  expect(parts.filter((p) => p.bold).map((p) => p.text)).toEqual(["$1", "$2", "$3"]);
  expect(parts.map((p) => p.text).join("")).toBe("$1 set aside of $2; $3 to go by 2026-11, from 2026-10.");
});

it("Learn walks a lesson to its question, says why, and keeps it done", async () => {
  render(withActions(actions(), <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openLearn("numbers"));
  const dialog = await screen.findByRole("dialog", { name: "Three numbers on every category" });
  expect(within(dialog).getByText("Available: what's left, and it stays")).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Next" }));
  expect(within(dialog).getByText("Check yourself")).toBeTruthy();
  expect(guideList("lessons")).toEqual(["numbers"]);
  fireEvent.click(within(dialog).getByRole("radio", { name: /It goes back/ }));
  expect(within(dialog).getByText(/Not quite/)).toBeTruthy();
  expect(within(dialog).getByText(/What's left carries over\./)).toBeTruthy();
  // Every answer is settled once one is chosen.
  expect((within(dialog).getByRole("radio", { name: /It stays/ }) as HTMLButtonElement).disabled).toBe(true);
  // Done goes back to the page that opened it.
  fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("Learn and its glossary are a page: the guide goes there, and a word's lesson opens over it", async () => {
  const toLearn = vi.fn();
  render(withActions(actions(), <GuideHost toPage={vi.fn()} toLearn={toLearn} budget={budget} month={month} />));
  act(() => openLearn(undefined, true));
  expect(toLearn).toHaveBeenLastCalledWith(true);
  act(() => openLearn());
  expect(toLearn).toHaveBeenLastCalledWith(false);
  // No dialog: the page is where they go.
  expect(screen.queryByRole("dialog")).toBeNull();
  cleanup();
  render(withActions(actions(), <><LearnPage budget={budget} focus="glossary" toBudget={vi.fn()} /><GuideHost toPage={vi.fn()} budget={budget} month={month} /></>));
  // A word's link elsewhere opens its Glossary tab, with the search ready.
  expect((await screen.findByRole("tab", { name: "Glossary" })).getAttribute("aria-selected")).toBe("true");
  const search = await screen.findByRole("searchbox", { name: "Search the glossary" });
  expect(document.activeElement).toBe(search);
  fireEvent.change(search, { target: { value: "waits" } });
  const glossary = screen.getByRole("region", { name: "Glossary" });
  expect(within(glossary).queryByText("What a category has left.")).toBeNull();
  expect(within(glossary).getByText("Cash age")).toBeTruthy();
  fireEvent.change(search, { target: { value: "zebra" } });
  expect(within(glossary).getByText("No matches")).toBeTruthy();
  fireEvent.change(search, { target: { value: "" } });
  // A word names the lesson that teaches it; one whose lesson isn't here offers none.
  expect(within(glossary).getAllByRole("button", { name: /^Lesson: / })).toHaveLength(1);
  fireEvent.click(within(glossary).getByRole("button", { name: "Lesson: Three numbers on every category" }));
  expect(await screen.findByRole("dialog", { name: "Three numbers on every category" })).toBeTruthy();
});

it("the Learn page starts at the next lesson, then has practice, the check-in, the tours and every lesson", async () => {
  vi.mocked(api.guideCheckin).mockResolvedValue({ steps: [], closing: { text: "That's it for this week.", amounts: [], months: [] } });
  addToList("tasks", "cardBuy");
  const toPage = vi.fn();
  render(withActions(actions(), <><LearnPage budget={budget} toBudget={vi.fn()} /><GuideHost toPage={toPage} budget={budget} month={month} /></>));
  const headings = () => screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent?.trim());
  // Nothing done yet: How budgeting works, by the name its dialog has and never The method in a minute.
  const start = await screen.findByRole("button", { name: "Start here" });
  expect(headings()).toEqual(["How budgeting works", "Practice budget", "Weekly check-in", "Tours", "Lessons"]);
  expect(screen.queryByText(/The method in a minute/)).toBeNull();
  expect(screen.getByText(/1 of 2 tasks done/)).toBeTruthy();
  fireEvent.click(start);
  const minute = await screen.findByRole("dialog", { name: "How budgeting works" });
  fireEvent.click(await within(minute).findByRole("button", { name: "Next" }));
  fireEvent.click(within(minute).getByRole("button", { name: "Done" }));
  // It counts in its track and in all of them, and the page moves on to the next.
  expect(headings()[0]).toBe("Three numbers on every category");
  expect(screen.getAllByText("1 of 3")).toHaveLength(2);
  expect(screen.getByRole("button", { name: /How budgeting works.*Done/ })).toBeTruthy();
  // A lesson opens over the page, and Done comes back to it.
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  const lesson = await screen.findByRole("dialog", { name: "Three numbers on every category" });
  fireEvent.click(within(lesson).getByRole("button", { name: "Next" }));
  fireEvent.click(within(lesson).getByRole("radio", { name: /It stays/ }));
  fireEvent.click(within(lesson).getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  // With every lesson done there is no next one.
  act(() => addToList("lessons", "cardPay"));
  expect(headings()).toEqual(["Practice budget", "Weekly check-in", "Tours", "Lessons"]);
  expect(screen.getAllByText("3 of 3")).toHaveLength(2);
  // The check-in, and each page's tour, which goes to its page first.
  fireEvent.click(screen.getByRole("button", { name: "Do the weekly check-in" }));
  expect(await screen.findByRole("dialog", { name: "Weekly check-in" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  fireEvent.click(screen.getByRole("button", { name: "Tour of Reports" }));
  expect(toPage).toHaveBeenCalledWith("reports");
});

it("the next lesson is the first not done, whatever was done out of order", async () => {
  addToList("lessons", "minute");
  addToList("lessons", "cardPay");
  render(withActions(actions(), <LearnPage budget={budget} toBudget={vi.fn()} />));
  expect(await screen.findByRole("heading", { level: 2, name: "Three numbers on every category" })).toBeTruthy();
  expect(screen.getByText("The method · 2 of 3")).toBeTruthy();
});

it("a lesson's other steps keep their room but can't be read or reached", async () => {
  render(withActions(actions(), <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openLearn("numbers"));
  const dialog = await screen.findByRole("dialog", { name: "Three numbers on every category" });
  expect(within(dialog).queryByRole("radio")).toBeNull();
  expect(within(dialog).getByRole("heading", { level: 3 }).textContent).toBe("Available: what's left, and it stays");
  fireEvent.click(within(dialog).getByRole("button", { name: "Next" }));
  expect(within(dialog).getAllByRole("radio")).toHaveLength(3);
  expect(within(dialog).queryByRole("table")).toBeNull();
  // Why an answer is right isn't given away before one is chosen.
  expect(getComputedStyle(within(dialog).getByText(/What's left carries over\./)).visibility).toBe("hidden");
});

it("Try it makes the practice budget, keeps it apart, and opens it on the task", async () => {
  const practiceBudget: Budget = { ...budget, name: "Practice" };
  vi.mocked(api.practiceBudget).mockResolvedValue(practiceBudget);
  vi.mocked(api.createBudget).mockResolvedValue("practice-1");
  const a = actions();
  render(withActions(a, <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openLearn("cardPay"));
  const dialog = await screen.findByRole("dialog", { name: "Paying by card" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Try it" }));
  await vi.waitFor(() => expect(a.openBudget).toHaveBeenCalledWith("practice-1"));
  // Local only: never synced.
  expect(api.createBudget).toHaveBeenCalledWith(practiceBudget, true);
  expect(practice.id()).toBe("practice-1");
  expect(practice.from()).toBe("mine");
  expect(practice.task()).toBe("cardBuy");
});

it("How it adds up shows the sum, what it means, and the lesson", async () => {
  vi.mocked(api.guideExplain).mockResolvedValue({
    title: "How Unassigned adds up",
    lines: [
      { label: "In your budget accounts", amount: 240000 },
      { label: "Held in categories", amount: -233580 },
    ],
    total: { label: "Unassigned", amount: 6420 },
    says: [{ text: "{amount} has no job yet.", amounts: [6420], months: [] }],
    action: { kind: "assign", label: "Assign" },
    lesson: "numbers",
  });
  render(withActions(actions(), <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openExplain({ kind: "unassigned" }));
  const dialog = await screen.findByRole("dialog", { name: "How Unassigned adds up" });
  expect(api.guideExplain).toHaveBeenCalledWith(budget, month, { kind: "unassigned" }, expect.anything());
  expect(within(dialog).getByText("Held in categories")).toBeTruthy();
  expect(within(dialog).getByText(money(6420, { symbol: true }), { selector: "strong" })).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Learn more" }));
  expect(await screen.findByRole("dialog", { name: "Three numbers on every category" })).toBeTruthy();
});

it("the weekly check-in lists its steps, and a step's button does its job", async () => {
  vi.mocked(api.guideCheckin).mockResolvedValue({
    steps: [
      { id: "spending", title: "Bring in what you spent", detail: { text: "Last entry 3 days ago.", amounts: [], months: [] }, done: false, action: { kind: "add", label: "Add a transaction" } },
      { id: "reconcile", title: "Check an account against your bank", detail: { text: "Checking hasn't been checked yet.", amounts: [], months: [] }, done: false, action: { kind: "reconcile", label: "Reconcile" }, accountId: "checking" },
      { id: "cover", title: "Cover what's red", detail: { text: "Nothing is overspent.", amounts: [], months: [] }, done: true },
    ],
    closing: { text: "That's it for this week.", amounts: [], months: [] },
  });
  const a = actions();
  render(withActions(a, <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openCheckin());
  const dialog = await screen.findByRole("dialog", { name: "Weekly check-in" });
  expect(within(dialog).getByText("That's it for this week.")).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Reconcile" }));
  expect(a.reconcile).toHaveBeenCalledWith("checking");
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("a tip that teaches opens its lesson in Learn", async () => {
  vi.mocked(api.guideTip).mockResolvedValue({
    id: "cardPaid",
    title: "Paying a card",
    text: "Paying Visa is a transfer, not spending.",
    action: { kind: "learn", label: "How card payments work" },
    lesson: "cardPay",
    amounts: [],
    months: [],
  });
  render(
    withActions(
      actions(),
      <>
        <GuideTipCard budget={budget} month={month} onCover={vi.fn()} onAssign={vi.fn()} />
        <GuideHost toPage={vi.fn()} budget={budget} month={month} />
      </>,
    ),
  );
  fireEvent.click(await screen.findByRole("button", { name: "How card payments work" }));
  expect(await screen.findByRole("dialog", { name: "Paying by card" })).toBeTruthy();
  expect(seenTips()).toEqual(["cardPaid"]);
});

it("another page's tour comes from the engine, pointing at that page's controls", async () => {
  laidOut();
  const toPage = vi.fn();
  render(
    withActions(
      actions(),
      <>
        <button data-tour="transactions-add">Add transaction</button>
        <GuideHost toPage={toPage} budget={budget} month={month} />
      </>,
    ),
  );
  await vi.waitFor(() => expect(api.guideLearn).toHaveBeenCalled());
  await act(async () => {});
  act(() => startTour("transactions"));
  expect(toPage).toHaveBeenCalledWith("transactions");
  const tour = await screen.findByRole("dialog", { name: "Tour of Transactions" });
  expect(within(tour).getByText("Add what you spend here.")).toBeTruthy();
  expect(within(tour).getByText("1 of 1")).toBeTruthy();
});

it("a list kept on the device holds each id once", () => {
  addToList("ticks", "moved", "a");
  addToList("ticks", "moved", "a");
  addToList("ticks", "accounts", "a");
  expect(guideList("ticks", "a")).toEqual(["moved", "accounts"]);
  // Each budget's first month is its own.
  expect(guideList("ticks", "b")).toEqual([]);
});

it("the Transactions page's help has its words, payee and memo first", async () => {
  render(withActions(actions(), <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openPageHelp("transactions"));
  const help = await screen.findByRole("dialog", { name: "Help with this page" });
  await within(help).findByText("Words on this page");
  expect([...help.querySelectorAll(".guide-terms dt")].map((dt) => dt.textContent)).toEqual(["Payee", "Memo", "Split"]);
});

const milestone = (id: string, done: boolean, action: Journey["milestones"][number]["action"], lesson?: string) => ({ id, title: id, text: `Do ${id}.`, done, action, lesson });
const firstMonth = (bent: boolean): Journey => ({
  milestones: [
    milestone("accounts", true, { kind: "addAccount", label: "Add an account" }),
    milestone("assigned", true, { kind: "assign", label: "Assign" }),
    milestone("spending", true, { kind: "add", label: "Add a transaction" }),
    milestone("bent", bent, { kind: "learn", label: "How cards work" }, "cardPay"),
    milestone("second", false, { kind: "learn", label: "Getting a month ahead" }, "numbers"),
  ],
});

it("reads a move between categories from the budget's log of moves, however it was made", () => {
  const move = (amounts: number[], kind: "move" | "assign" | "quickAssign" = "move") => ({
    moneyMoves: [{ at: "2026-12-01T10:00:00.000Z", month, description: "", kind, changes: amounts.map((amount, i) => ({ categoryId: `c${i}`, amount })) }],
  });
  expect(movedBetweenCategories(move([-500, 500]))).toBe(true);
  // Assigning from Unassigned, or taking back to it, moves nothing between categories.
  expect(movedBetweenCategories(move([500]))).toBe(false);
  expect(movedBetweenCategories(move([-500, 500], "assign"))).toBe(false);
  expect(movedBetweenCategories({})).toBe(false);
});

it("Your first month ticks The plan bent from a move made anywhere, and asks the engine with it", async () => {
  vi.mocked(api.guideJourney).mockResolvedValue(firstMonth(false));
  const moved: Budget = {
    ...budget,
    moneyMoves: [{ at: "2026-12-01T10:00:00.000Z", month, description: "Moved", kind: "move", changes: [{ categoryId: "fun", amount: -4000 }, { categoryId: "groceries", amount: 4000 }] }],
  };
  render(withActions(actions(), <JourneyCard budget={moved} budgetId="mine" month={month} />));
  await vi.waitFor(() => expect(guideList("ticks", "mine")).toEqual(["moved"]));
  await vi.waitFor(() => expect(api.guideJourney).toHaveBeenLastCalledWith(moved, today(), ["moved"], expect.anything()));
});

it("a lesson opened from Your first month offers no Try it: the milestone is done in this budget", async () => {
  vi.mocked(api.guideJourney).mockResolvedValue(firstMonth(false));
  render(withActions(actions(), <><JourneyCard budget={budget} budgetId="mine" month={month} /><GuideHost toPage={vi.fn()} budget={budget} month={month} /></>));
  fireEvent.click(await screen.findByRole("button", { name: "How cards work" }));
  const dialog = await screen.findByRole("dialog", { name: "Paying by card" });
  // Its one card, then the end: Done, and no way off to practice.
  expect(within(dialog).queryByRole("button", { name: "Try it" })).toBeNull();
  expect(within(dialog).getByRole("button", { name: "Done" })).toBeTruthy();
  // The same lesson from the Learn page still offers it.
  fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
  act(() => openLearn("cardPay"));
  expect(await within(await screen.findByRole("dialog", { name: "Paying by card" })).findByRole("button", { name: "Try it" })).toBeTruthy();
});

it("Start over makes a new practice budget and deletes the old one for good, not to Trash", async () => {
  const practiceBudget: Budget = { ...budget, name: "Practice" };
  vi.mocked(api.practiceBudget).mockResolvedValue(practiceBudget);
  vi.mocked(api.createBudget).mockResolvedValue("practice-2");
  practice.remember("practice-1", "mine");
  const a = actions({ budgetId: "practice-1" });
  render(withActions(a, <PracticeBar budget={practiceBudget} />));
  fireEvent.click(await screen.findByRole("button", { name: "Start over" }));
  await vi.waitFor(() => expect(api.purgeBudget).toHaveBeenCalledWith("practice-1"));
  expect(api.deleteBudget).toHaveBeenCalledWith("practice-1");
  expect(a.openBudget).toHaveBeenCalledWith("practice-2");
  expect(practice.id()).toBe("practice-2");
  // The budget to go back to is still the person's own.
  expect(practice.from()).toBe("mine");
  // Only ever the practice budget.
  expect(api.purgeBudget).toHaveBeenCalledTimes(1);
});

it("asks the tips with minuteDone once How budgeting works was finished here", async () => {
  markSeen("welcome");
  expect(tipsSeen()).toEqual(["welcome"]);
  addToList("lessons", "minute");
  expect(tipsSeen()).toEqual(["welcome", "minuteDone"]);
  // The tip card asks again with it as soon as it's done, wherever it was finished.
  vi.mocked(api.guideTip).mockResolvedValue(null);
  localStorage.clear();
  render(tipCard());
  await vi.waitFor(() => expect(api.guideTip).toHaveBeenLastCalledWith(budget, month, today(), [], expect.anything()));
  act(() => addToList("lessons", "minute"));
  await vi.waitFor(() => expect(api.guideTip).toHaveBeenLastCalledWith(budget, month, today(), ["minuteDone"], expect.anything()));
});

it("a check-in step brings you back to the check-in once what it opened is put away, once", async () => {
  vi.mocked(api.guideCheckin).mockResolvedValue({
    steps: [{ id: "reconcile", title: "Check an account against your bank", detail: { text: "Checking hasn't been checked yet.", amounts: [], months: [] }, done: false, action: { kind: "reconcile", label: "Reconcile" }, accountId: "checking" }],
    closing: { text: "That's it for this week.", amounts: [], months: [] },
  });
  const a = actions();
  render(withActions(a, <GuideHost toPage={vi.fn()} budget={budget} month={month} />));
  act(() => openCheckin());
  fireEvent.click(within(await screen.findByRole("dialog", { name: "Weekly check-in" })).getByRole("button", { name: "Reconcile" }));
  expect(a.reconcile).toHaveBeenCalledWith("checking");
  expect(screen.queryByRole("dialog")).toBeNull();
  // The reconcile dialog closes (App calls done): the check-in is back for the next step.
  act(() => checkinReturn.done());
  const again = await screen.findByRole("dialog", { name: "Weekly check-in" });
  fireEvent.click(within(again).getByRole("button", { name: "Done" }));
  // Only once: something else closing later doesn't bring it back.
  act(() => checkinReturn.done());
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("uses Turkish casing in the glossary on an English system", async () => {
  const { setPref, getPref } = await import("./prefs"); const initial = getPref("language");
  setPref("language", "tr");
  try {
    vi.mocked(api.guideLearn).mockResolvedValueOnce({
      ...learnContent,
      glossary: [{...learnContent.glossary[0], term: "İşlem", text: "Hesap"}],
    });
    render(withActions(actions(), <LearnPage budget={budget} focus="glossary" toBudget={vi.fn()} />));
    const input = await screen.findByRole("searchbox");
    expect(screen.getByText("İşlem")).toBeTruthy();
    fireEvent.change(input, {target: {value:"işlem"}});
    expect(screen.getByText("İşlem")).toBeTruthy();
  } finally {
    cleanup();
    setPref("language", initial);
  }
});
