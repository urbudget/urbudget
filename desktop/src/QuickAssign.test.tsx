import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Each option moves a few assignments the way the Rust action would; the others change nothing.
const moves: Record<string, Record<string, number>> = {
  spentLastMonth: { groceries: 150000, dining: 160000 },
  resetAssigned: { groceries: 0, dining: 0, rent: 0 },
};
// Underfunded, in the tests of its limit only: rent's whole shortfall (500.00), or limited, the
// 200.00 of Unassigned's 300.00 that later months don't need.
let rentShort = false;
const underfunded = (limit: boolean): Record<string, number> => (rentShort ? { rent: limit ? 520000 : 550000 } : {});
/** One option as the engine's `autoAssignPreview` says it, from these tests' Available and Unassigned. */
function outcome(b: Budget, month: string, mode: string, categories: string[], limit: boolean) {
  const available: Record<string, number> = { groceries: 50000, dining: 10000, rent: 0 };
  const changes = Object.entries((mode === "underfunded" ? underfunded(limit) : moves[mode]) ?? {})
    .filter(([id]) => categories.includes(id))
    .map(([id, after]) => {
      const before = b.assignments.find((a) => a.month === month && a.categoryId === id)?.amount ?? 0;
      return { id, before, after, availableBefore: available[id] ?? 0, availableAfter: (available[id] ?? 0) + after - before };
    })
    .filter((c) => c.after !== c.before);
  const net = changes.reduce((n, c) => n + c.after - c.before, 0);
  const unassignedBefore = rentShort ? 30000 : 100000;
  return {
    month, mode, asOfMonth: month, limitToAvailable: limit, changes, net, count: changes.length,
    assigns: changes.reduce((n, c) => n + Math.max(0, c.after - c.before), 0), returns: changes.reduce((n, c) => n + Math.max(0, c.before - c.after), 0),
    unassignedBefore, unassignedAfter: unassignedBefore - net, futureReadyToAssign: 0, futureShortfalls: [], capacity: 20000,
    overspentAfter: changes.filter((c) => c.availableAfter < 0).length,
  };
}
const MODES = ["underfunded", "assignedLastMonth", "spentLastMonth", "averageAssigned", "averageSpent", "reduceOverfunding", "resetAvailable", "resetAssigned"];
vi.mock("./bridge", () => ({
  api: {
    // The engine's reads (quick_assign.rs): every option's effect at once, and one option in figures.
    autoAssignOptions: vi.fn(async (b: Budget, month: string, categories: string[], limit: boolean) =>
      Object.fromEntries(MODES.map((mode) => {
        const { net, count, assigns, returns } = outcome(b, month, mode, categories, limit);
        return [mode, { net, count, assigns, returns }];
      })),
    ),
    autoAssignPreview: vi.fn(async (b: Budget, month: string, mode: string, categories: string[], limit: boolean) => outcome(b, month, mode, categories, limit)),
    // Rent needs 500.00 and Unassigned holds 300.00, of which 100.00 is kept for next month.
    underfundedPreview: vi.fn(async (_b: Budget, month: string, _ids: string[], limit: boolean) => ({
      month, asOfMonth: month, limitToAvailable: limit, changes: [{ id: "rent", before: 500000, after: limit ? 520000 : 550000 }],
      assigned: limit ? 20000 : 50000, neededBefore: 50000, remainingNeed: limit ? 30000 : 0,
      unassignedBefore: 30000, unassignedAfter: limit ? 10000 : -20000, capacity: 20000, protected: 10000,
    })),
  },
}));
import { QuickAssign, autoAssignAction, fundingConfirmation } from "./QuickAssign";
import confirmation from "../../shared/fixtures/assignment-confirmation.json";

import { rememberedLimit } from "./quickAssignLimit";
import { api } from "./bridge";
import { demoBudget } from "./demo.fixture";
import { money, shiftMonth, monthOnly } from "./format";
import { today, type Budget } from "./types";

it("confirms the same future deficit as the mobile clients even when Unassigned shows zero", () => {
  const snapshot = fundingConfirmation(confirmation.summary);
  const action = autoAssignAction("underfunded", confirmation.month, ["food"], false, confirmation.month, [], undefined, 0, snapshot);
  expect(action.expectedFunding).toEqual(confirmation.expectedFunding);
});

/** The first option showing an amount (an option says "100.00 SAR to categories", the amount in bold). */
const firstText = async (text: string) => (await screen.findAllByText(text))[0];

beforeEach(() => vi.clearAllMocks());
afterEach(() => { cleanup(); vi.useRealTimers(); });

it("retries transient preview errors and does not cache failed requests across remounts", async () => {
  const preview = vi.mocked(api.autoAssignOptions);
  preview.mockRejectedValueOnce(new Error("Temporary read failure"));
  const b = demoBudget();
  const node = <QuickAssign budget={b} month={today().slice(0, 7)} ids={["groceries"]} all
    readyToAssign={10000} onApply={() => {}} />;
  const first = render(node);
  await screen.findByRole("button", { name: "Retry preview" });
  const calls = preview.mock.calls.length;
  fireEvent.click(screen.getByRole("button", { name: "Retry preview" }));
  await screen.findAllByText("No change");
  expect(preview.mock.calls.length).toBe(calls + 1);
  first.unmount();
  preview.mockRejectedValueOnce(new Error("Another temporary read failure"));
  const b2 = { ...b };
  const second = render(<QuickAssign budget={b2} month={today().slice(0, 7)} ids={["groceries"]} all
    readyToAssign={10000} onApply={() => {}} />);
  await screen.findByRole("button", { name: "Retry preview" });
  second.unmount();
  const failedCalls = preview.mock.calls.length;
  render(<QuickAssign budget={b2} month={today().slice(0, 7)} ids={["groceries"]} all
    readyToAssign={10000} onApply={() => {}} />);
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 350)); });
  expect(preview.mock.calls.length).toBe(failedCalls + 1);
  expect(screen.queryByRole("button", { name: "Retry preview" })).toBeNull();
});
const month = today().slice(0, 7);

function setup() {
  const onApply = vi.fn();
  render(
    <QuickAssign
      budget={demoBudget()}
      month={month}
      ids={["groceries", "dining", "rent"]}
      all
      readyToAssign={100000}
      onApply={onApply}
    />,
  );
  return { onApply };
}

it("previews an option with the budget's numbers and applies it only when confirmed", async () => {
  const { onApply } = setup();
  const row = (await firstText("100.00 SAR")).closest("button")!;
  expect(screen.getByRole("button", { name: /Underfunded/ })).toHaveProperty("disabled", true);
  expect(screen.getByRole("button", { name: /Underfunded/ }).textContent).toContain("No change");

  fireEvent.click(row);
  // It opens once the figures are in, so it never opens empty and grows.
  const dialog = await screen.findByRole("dialog", { name: "Quick assign: Spent last month" });
  expect(dialog.textContent).not.toContain("Working out the changes");
  expect(within(dialog).getByRole("button", { name: "Apply to 2 categories" })).toHaveProperty("disabled", false);
  expect(dialog.textContent).toContain(`what it spent in ${monthOnly(shiftMonth(month, -1))}`);
  // Unassigned after: 1,000.00 less the 100.00 it assigns.
  expect(dialog.textContent).toContain("900.00 SAR");
  // The example and the first row are the biggest change, with real amounts.
  expect(within(dialog).getByText(/^Dining out spent 1,600\.00 SAR in/)).toBeTruthy();
  const rows = within(dialog).getAllByRole("row").slice(1);
  expect(rows.map((r) => r.textContent)).toEqual([
    "Dining out1,200.00 SAR → 1,600.00 SAR+400.00 SAR500.00 SAR",
    "Groceries1,800.00 SAR → 1,500.00 SAR−300.00 SAR200.00 SAR",
  ]);
  expect(dialog.textContent).toContain("1 category stays the same.");

  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(onApply).not.toHaveBeenCalled();

  fireEvent.click(row);
  fireEvent.click(await screen.findByRole("button", { name: "Apply to 2 categories" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(onApply).toHaveBeenCalledWith("spentLastMonth", "Spent last month", 10000, today().slice(0, 7));
});

it("carries the confirmed reference month into the queued action without changing legacy callers", () => {
  expect(autoAssignAction("underfunded", "2026-11", ["food"], true, "2026-10")).toEqual({
    type: "autoAssign", month: "2026-11", mode: "underfunded", categories: ["food"], limitToAvailable: true, expectedAsOfMonth: "2026-10",
  });
  expect(autoAssignAction("underfunded", "2026-11", ["food"], true)).not.toHaveProperty("expectedAsOfMonth");
});

it("makes a reset look like one: Cancel has focus and overspending is called out", async () => {
  const { onApply } = setup();
  await firstText("100.00 SAR");
  fireEvent.click(screen.getByRole("button", { name: /Reset assigned amounts/ }));
  const dialog = await screen.findByRole("dialog", { name: "Quick assign: Reset assigned amounts" });
  expect(document.activeElement?.textContent).toBe("Cancel");
  expect((await within(dialog).findByRole("button", { name: "Apply to 3 categories" })).className).toBe("danger");
  expect(within(dialog).getByRole("alert").textContent).toContain("3 categories end up overspent");
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(onApply).not.toHaveBeenCalled();
});

it("refreshes a mounted preview at rollover and does not reuse a pre-rollover cache after remount", async () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-10-31T23:59:50"));
  const preview = vi.mocked(api.autoAssignOptions);
  const values = (amount: number) => ({ underfunded: { net: amount, count: 1, assigns: amount, returns: 0 } });
  // This month's own; the ones either side, worked out ahead, are read at other months.
  const answers = [10000, 5000, 4000];
  const usual = preview.getMockImplementation()!;
  preview.mockImplementation(async (_budget, month) => values(month === "2026-11" ? answers.shift()! : 0));
  const read = () => preview.mock.calls.filter(([, month]) => month === "2026-11").length;
  const props = { budget: demoBudget(), month: "2026-11", ids: ["groceries"], all: true, readyToAssign: 10000, onApply: vi.fn() };
  const first = render(<QuickAssign {...props} />);
  await act(async () => { await vi.advanceTimersByTimeAsync(350); });
  expect(screen.getByRole("button", { name: /Underfunded/ }).textContent).toContain("100.00 SAR to categories");
  await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
  expect(screen.getByRole("button", { name: /Underfunded/ }).textContent).toContain("50.00 SAR to categories");
  expect(read()).toBe(2);
  first.unmount();
  vi.setSystemTime(new Date("2026-12-01T08:00:00"));
  render(<QuickAssign {...props} />);
  await act(async () => { await vi.advanceTimersByTimeAsync(350); });
  expect(screen.getByRole("button", { name: /Underfunded/ }).textContent).toContain("40.00 SAR to categories");
  expect(read()).toBe(3);
  expect(api.autoAssignPreview).not.toHaveBeenCalled();
  preview.mockImplementation(usual);
});

it("uses the resulting native RTA and future shortage when returned funds are still reserved", async () => {
  const b = demoBudget();
  vi.mocked(api.autoAssignOptions).mockResolvedValueOnce({ resetAvailable: { net: -5000, count: 1, assigns: 0, returns: 5000 } });
  vi.mocked(api.autoAssignPreview).mockResolvedValueOnce({
    month: "2026-10", mode: "resetAvailable", asOfMonth: "2026-10", limitToAvailable: true, net: -5000, count: 1, assigns: 0, returns: 5000,
    changes: [{ id: "groceries", before: 5000, after: 0, availableBefore: 5000, availableAfter: 0 }],
    unassignedBefore: 0, unassignedAfter: 0, futureReadyToAssign: -5000, futureShortfalls: [{ month: "2026-11", amount: 5000 }], capacity: 0, overspentAfter: 0,
  });
  render(<QuickAssign budget={b} month="2026-10" ids={["groceries"]} all readyToAssign={0} onApply={vi.fn()} />);
  await firstText("50.00 SAR");
  expect(api.autoAssignPreview).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: /Reset available amounts/ }));
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findByRole("button", { name: "Apply to 1 category" });
  const unassigned = [...dialog.querySelectorAll(".qa-stats > div")].find((node) => node.querySelector("span")?.textContent === "Unassigned");
  expect(unassigned?.querySelector("strong")?.textContent).toBe("0.00 SAR");
  expect(within(dialog).getByRole("alert").textContent).toContain("November is short by 50.00 SAR");
  expect(dialog.textContent).not.toContain("back to Unassigned");
  expect(api.autoAssignPreview).toHaveBeenCalledTimes(1);
});

it("blocks confirmation until the option's figures succeed and offers a separate result retry", async () => {
  vi.mocked(api.autoAssignPreview).mockRejectedValueOnce(new Error("Temporary calculation failure"));
  const { onApply } = setup();
  await firstText("100.00 SAR");
  fireEvent.click(screen.getByRole("button", { name: /Spent last month/ }));
  const retry = await screen.findByRole("button", { name: "Retry result" });
  expect(screen.getByRole("button", { name: "Apply" })).toHaveProperty("disabled", true);
  fireEvent.click(retry);
  const apply = await screen.findByRole("button", { name: "Apply to 2 categories" });
  expect(apply).toHaveProperty("disabled", false);
  expect(onApply).not.toHaveBeenCalled();
});

it("opens saying it's working out the changes when they take a while, and fills in when they're in", async () => {
  let finish = (_: Awaited<ReturnType<typeof api.autoAssignPreview>>) => {};
  vi.mocked(api.autoAssignPreview).mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
  setup();
  await firstText("100.00 SAR");
  fireEvent.click(screen.getByRole("button", { name: /Spent last month/ }));
  // Not at once: a quick result would open the dialog complete.
  expect(screen.queryByRole("dialog")).toBeNull();
  const dialog = await screen.findByRole("dialog", {}, { timeout: 1000 });
  expect(dialog.textContent).toContain("Working out the changes");
  // Apply already says what it changes, so it doesn't widen when the rest comes in.
  expect(within(dialog).getByRole("button", { name: "Apply to 2 categories" })).toHaveProperty("disabled", true);
  await act(async () => {
    finish(outcome(demoBudget(), month, "spentLastMonth", ["groceries", "dining", "rent"], true));
  });
  expect(dialog.textContent).not.toContain("Working out the changes");
  expect(within(dialog).getByRole("button", { name: "Apply to 2 categories" })).toHaveProperty("disabled", false);
});

it("keeps the same categories' figures while an edit is worked out, and another selection's until its own are in", async () => {
  const preview = vi.mocked(api.autoAssignOptions);
  const props = { month, all: true, readyToAssign: 10000, onApply: vi.fn() };
  const b = demoBudget();
  const view = render(<QuickAssign {...props} budget={b} ids={["groceries", "dining"]} />);
  await firstText("100.00 SAR");
  // An edit: a new budget, the same categories.
  let finish = (_: Awaited<ReturnType<typeof api.autoAssignOptions>>) => {};
  preview.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
  const edited = produce(b, (d) => void (d.categories[0].note = "edited"));
  view.rerender(<QuickAssign {...props} budget={edited} ids={["groceries", "dining"]} />);
  expect(screen.getByRole("button", { name: /Spent last month/ }).textContent).toContain("100.00 SAR to categories");
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 350));
    finish({ spentLastMonth: { net: 7000, count: 1, assigns: 7000, returns: 0 } });
  });
  expect(screen.getByRole("button", { name: /Spent last month/ }).textContent).toContain("70.00 SAR to categories");
  // Another selection: these hold until its own are in, not to be opened, and dim once that's slow.
  preview.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
  view.rerender(<QuickAssign {...props} budget={edited} ids={["rent"]} />);
  const option = () => screen.getByRole("button", { name: /Spent last month/ });
  expect(option().textContent).toContain("70.00 SAR to categories");
  expect(option().closest("[inert]")).not.toBeNull();
  expect(option().closest(".stale")).toBeNull();
  await waitFor(() => expect(option().closest(".stale")).not.toBeNull());
  expect(option().textContent).toContain("70.00 SAR to categories");
  await act(async () => finish({ spentLastMonth: { net: 4000, count: 1, assigns: 4000, returns: 0 } }));
  expect(option().textContent).toContain("40.00 SAR to categories");
  expect(option().closest("[inert]")).toBeNull();
  // Another month's never show.
  preview.mockImplementationOnce(() => new Promise(() => {}));
  view.rerender(<QuickAssign {...props} month={shiftMonth(month, 1)} budget={edited} ids={["groceries", "dining"]} />);
  expect(option().textContent).not.toContain("SAR");
});

describe("selected Underfunded's limit (F08)", () => {
  const props = () => ({
    budget: demoBudget(), budgetId: "b1", month, ids: ["rent"], all: false, readyToAssign: 30000, onApply: vi.fn(),

  });
  beforeEach(() => {
    localStorage.clear();
    rentShort = true;
  });
  afterEach(() => void (rentShort = false));

  it("takes the whole shortfall by default, and only what's available once asked, with the figures for each", async () => {
    const p = props();
    render(<QuickAssign {...p} />);
    fireEvent.click((await firstText("500.00 SAR")).closest("button")!);
    const dialog = await screen.findByRole("dialog", { name: "Quick assign: Underfunded" });
    const only = within(dialog).getByRole("checkbox", { name: "Only use available money" }) as HTMLInputElement;
    expect(only.checked).toBe(false);
    await within(dialog).findByText("Still needed");
    const figure = (name: string) =>
      [...dialog.querySelectorAll(".qa-stats > div")].find((n) => n.querySelector("span")?.textContent === name)?.querySelector("strong")?.textContent;
    expect(figure("Still needed")).toBe("0.00 SAR");
    expect(within(dialog).getByRole("alert").textContent).toContain(`Unassigned would be ${money(-20000)}`);
    expect(dialog.textContent).toContain("100.00 SAR of Unassigned is held for what later months already have assigned");

    fireEvent.click(only);
    await within(dialog).findByText("+200.00 SAR");
    // The options, the option's figures and Underfunded's own are all worked out again, limited.
    expect(api.autoAssignOptions).toHaveBeenLastCalledWith(expect.anything(), month, ["rent"], true, expect.anything());
    expect(api.autoAssignPreview).toHaveBeenLastCalledWith(expect.anything(), month, "underfunded", ["rent"], true, expect.anything());
    expect(api.underfundedPreview).toHaveBeenLastCalledWith(expect.anything(), month, ["rent"], true, expect.anything());
    await vi.waitFor(() => expect(figure("Still needed")).toBe("300.00 SAR"));
    expect(within(dialog).queryByRole("alert")).toBeNull();

    fireEvent.click(within(dialog).getByRole("button", { name: "Apply to 1 category" }));
    expect(p.onApply).toHaveBeenCalledWith("underfunded", "Underfunded", 20000, month, {
      expectedFunding: { capacity: 20000, futureReadyToAssign: 0, futureShortfalls: [] },
      limit: true, expectedUnassignedAfter: 10000, expectedChanges: [{ id: "rent", before: 500000, after: 520000 }], asOfDate: today(),
    });
    // Not remembered unless asked.
    expect(localStorage.getItem("lb:quickAssign:onlyAvailable:b1")).toBeNull();
  });

  it("remembers the choice for this budget only when asked, and Reset forgets it", async () => {
    const p = props();
    const view = render(<QuickAssign {...p} />);
    fireEvent.click((await firstText("500.00 SAR")).closest("button")!);
    let dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("checkbox", { name: "Only use available money" }));
    fireEvent.click(within(dialog).getByRole("checkbox", { name: "Remember for this budget" }));
    fireEvent.click(await within(dialog).findByRole("button", { name: "Apply to 1 category" }));
    expect(localStorage.getItem("lb:quickAssign:onlyAvailable:b1")).toBe("1");
    view.unmount();

    // Next time it starts limited, says it's remembered, and Reset goes back to the default.
    render(<QuickAssign {...p} />);
    fireEvent.click((await firstText("200.00 SAR")).closest("button")!);
    dialog = await screen.findByRole("dialog");
    expect((within(dialog).getByRole("checkbox", { name: "Only use available money" }) as HTMLInputElement).checked).toBe(true);
    expect((within(dialog).getByRole("checkbox", { name: "Remember for this budget" }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "Reset" }));
    expect(localStorage.getItem("lb:quickAssign:onlyAvailable:b1")).toBeNull();
    expect((within(dialog).getByRole("checkbox", { name: "Only use available money" }) as HTMLInputElement).checked).toBe(false);
    // Another budget never had it.
    expect(rememberedLimit("b2")).toBeNull();
  });

  it("offers no choice for every category, which is always limited, and never for other options", async () => {
    render(<QuickAssign {...props()} all readyToAssign={30000} />);
    fireEvent.click((await firstText("200.00 SAR")).closest("button")!);
    const dialog = await screen.findByRole("dialog", { name: "Quick assign: Underfunded" });
    expect(within(dialog).queryByRole("checkbox")).toBeNull();
    expect(api.underfundedPreview).toHaveBeenLastCalledWith(expect.anything(), month, ["rent"], true, expect.anything());
    cleanup();
    render(<QuickAssign {...props()} />);
    await firstText("500.00 SAR");
    fireEvent.click(screen.getByRole("button", { name: /Reset assigned amounts/ }));
    expect(within(await screen.findByRole("dialog")).queryByRole("checkbox")).toBeNull();
  });

  it("sends the shown changes with the action so a changed budget is refused, not applied differently", () => {
    expect(autoAssignAction("underfunded", "2026-11", ["rent"], false, "2026-11", [{ id: "rent", before: 0, after: 500 }])).toEqual({
      type: "autoAssign", month: "2026-11", mode: "underfunded", categories: ["rent"], limitToAvailable: false,
      expectedAsOfMonth: "2026-11", expectedChanges: [{ id: "rent", before: 0, after: 500 }],
    });
    // Each change keeps what the preview showed it had, so an Assigned edited since is refused too,
    // and nothing else the preview carried goes with it.
    const shown = [{ id: "rent", before: 20000, after: 50000, name: "Rent" }, { id: "food", before: 0, after: 10000 }];
    expect(autoAssignAction("underfunded", "2026-11", ["rent", "food"], true, "2026-11", shown).expectedChanges).toEqual([
      { id: "rent", before: 20000, after: 50000 }, { id: "food", before: 0, after: 10000 },
    ]);
    // And the preview's day, so one made before midnight is refused after it (funding.rs).
    expect(autoAssignAction("underfunded", "2026-11", ["rent"], false, "2026-11", [], "2026-11-30")).toEqual(
      expect.objectContaining({ expectedAsOfDate: "2026-11-30" }));
  });
});

it("works This month's options out for the months either side, so going to one finds them ready", async () => {
  vi.useFakeTimers();
  const preview = vi.mocked(api.autoAssignOptions);
  const props = { budget: demoBudget(), ids: ["groceries"], readyToAssign: 10000, onApply: vi.fn() };
  const months = () => new Set(preview.mock.calls.map(([, m]) => m));
  const all = render(<QuickAssign {...props} month={month} all />);
  await act(async () => { await vi.advanceTimersByTimeAsync(350); });
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(months()).toEqual(new Set([month, shiftMonth(month, -1), shiftMonth(month, 1)]));
  const asked = preview.mock.calls.length;
  all.rerender(<QuickAssign {...props} month={shiftMonth(month, 1)} all />);
  expect(preview.mock.calls.length).toBe(asked);
  all.unmount();
  // Only for the whole month: a selection's are its own.
  vi.clearAllMocks();
  render(<QuickAssign {...props} budget={demoBudget()} month={month} all={false} />);
  await act(async () => { await vi.advanceTimersByTimeAsync(350); });
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(months()).toEqual(new Set([month]));
});
