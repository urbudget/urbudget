import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({
  api: {
    guideTip: vi.fn(),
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
import { fillTip, markSeen, seenTips, startTour, TOUR_STOPS, type Tip } from "./guideState";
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
  expect(fillTip("It's {month}. {amount} is waiting.", "$40.00", "December")).toEqual([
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
      <GuideHost toBudget={toBudget} />
    </ToastProvider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: "How it works" }));
  expect(await screen.findByRole("heading", { name: "Budget the money you have" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Next" }));
  const dialog = screen.getByRole("dialog", { name: "How budgeting works" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Show me around" }));
  expect(toBudget).toHaveBeenCalledOnce();
  expect(seenTips()).toEqual(["welcome"]);
});

it("a card tip opens urbudget.app's guide to cards", async () => {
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
      <GuideHost toBudget={toBudget} />
    </ToastProvider>,
  );
  act(() => startTour());
  expect(toBudget).toHaveBeenCalledOnce();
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
      <GuideHost toBudget={vi.fn()} />
    </ToastProvider>,
  );
  act(() => startTour());
  const tour = await screen.findByRole("dialog", { name: "Tour of the Budget page" }, { timeout: 4000 });
  expect(within(tour).getByText("1 of 3")).toBeTruthy();
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("Settings opens the lesson and the tour any time, and switches the tips", async () => {
  laidOut();
  const toBudget = vi.fn();
  render(
    <ToastProvider>
      {page()}
      <GuideRows />
      <GuideHost toBudget={toBudget} />
    </ToastProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Open" }));
  await screen.findByRole("heading", { name: "Budget the money you have" });
  fireEvent.click(screen.getByRole("button", { name: "Next" }));
  // From Settings it simply ends.
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show me around" }));
  expect(toBudget).toHaveBeenCalledOnce();
  expect(await screen.findByRole("dialog", { name: "Tour of the Budget page" })).toBeTruthy();
  fireEvent.keyDown(document, { key: "Escape" });
  const tips = screen.getByRole("switch", { name: /Tips for new budgets/ });
  expect((tips as HTMLInputElement).checked).toBe(true);
  fireEvent.click(tips);
  expect(getPref("tips")).toBe(false);
});
