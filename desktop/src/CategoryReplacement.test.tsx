import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { EngineError } from "./engineCall";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { Budget } from "./types";
import type { CategoryReplacementPreview } from "./engineReads";

vi.mock("./bridge", () => ({ desktop: false, api: { categoryReplacementPreview: vi.fn() } }));
import { api } from "./bridge";
import { demoBudget } from "./demo.fixture";
import { DeleteCategory } from "./CategoryReplacement";
import { ToastProvider } from "./ui";
import { byMethod, standInTransform } from "./engineSteps.fixture";

// The engine's deleteCategory, as each test stands it in.
const engine = { workflow: vi.fn<(b: Budget, a: Record<string, unknown>) => Promise<Budget>>() };
const standIn = byMethod({ workflow: (b, p) => engine.workflow(b, p.action as Record<string, unknown>) });

afterEach(cleanup);
beforeEach(() => vi.clearAllMocks());

const usage = { transactions: 1, lines: 1, labeled: 0, keptPlain: 0, schedules: 1, payees: 0, rules: 1, assignments: 1, loans: 0, subcategories: 0 };
const figures = (replacement: number, reserved: number) => ({ readyToAssign: 0, overspending: 0, reserved, replacement });
function shown(request: Record<string, unknown>, key: string): CategoryReplacementPreview {
  const keep = !!request.keepAsSubcategory;
  return {
    id: String(request.id),
    name: "Dining out",
    replacement: (request.replacement as string | null) ?? null,
    usage,
    used: true,
    keepOffered: !!request.replacement,
    keepRefusal: null,
    sameName: [],
    fundedLoans: [],
    replacementTarget: request.replacement ? "none" : null,
    counts: { ...usage, labeled: keep ? 1 : 0 },
    // October, then November as the rollover after it.
    months: [
      { month: "2026-10", before: figures(47500, 2500), after: figures(46000, 4000) },
      { month: "2026-11", before: figures(47500, 2500), after: figures(46000, 9900) },
    ],
    summaryMonth: "2026-10",
    sameAsPlain: true,
    previewKey: key,
  };
}
function open(b: Budget) {
  const transform = standInTransform(() => b, undefined, standIn);
  const done = vi.fn();
  const category = b.categories.find((c) => c.id === "dining")!;
  render(
    <ToastProvider>
      <DeleteCategory budget={b} category={category} available={new Map()} transform={transform} close={vi.fn()} done={done} />
    </ToastProvider>,
  );
  return { done };
}

it("keeps a deleted category as a subcategory of its replacement, with the preview's key", async () => {
  let reads = 0;
  vi.mocked(api.categoryReplacementPreview).mockImplementation(async (_b, request) => shown(request, `key-${++reads}`));
  engine.workflow.mockImplementation(async (b) => b);
  const { done } = open({ ...demoBudget(), schemaVersion: 3 });
  expect(await screen.findByText(/It has 1 transaction, 1 schedule, 1 rule, its assigned money/)).toBeTruthy();
  // The picker takes focus once the preview is in, not the close button (A6-F34).
  await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("combobox", { name: "Move history to" })));
  fireEvent.change(screen.getByRole("combobox", { name: "Move history to" }), { target: { value: "Groc" } });
  fireEvent.click(screen.getByRole("option", { name: /^Groceries/ }));
  fireEvent.click(await screen.findByRole("checkbox", { name: "Keep Dining out as a subcategory of Groceries" }));
  expect(await screen.findByText("1 line gets the subcategory.")).toBeTruthy();
  // The engine's summary month, not the rollover after it (V-ios-month).
  const figures = screen.getByRole("table", { name: "Before and after, October 2026" });
  // The app's word for money not yet assigned, as the picker and the budget say (A6-F11).
  expect(within(figures).getAllByRole("rowheader").map((h) => h.textContent)).toEqual(["Unassigned", "Groceries", "Overspending", "Set aside for card payments"]);
  expect(within(figures).getByRole("row", { name: /Set aside for card payments/ }).textContent).toContain("40.00");
  expect(within(figures).getByRole("row", { name: /Set aside for card payments/ }).textContent).not.toContain("99.00");
  fireEvent.click(screen.getByRole("button", { name: "Delete category" }));
  await waitFor(() => expect(done).toHaveBeenCalledWith("Deleted Dining out. It's a subcategory of Groceries now."));
  const sent = engine.workflow.mock.calls[0][1];
  expect(sent).toMatchObject({
    type: "deleteCategory",
    id: "dining",
    replacement: "groceries",
    keepAsSubcategory: { mode: "create", id: expect.stringMatching(/^sc-/), name: "Dining out" },
  });
  expect(sent.confirmedPreviewKey).toBe(`key-${reads}`);
});

it("says a savings goal goes along, as it does a term deposit", async () => {
  vi.mocked(api.categoryReplacementPreview).mockImplementation(async (_b, request) => {
    const p = shown(request, "key");
    return { ...p, counts: { ...usage, termDeposits: 1, savingsGoals: 2 } };
  });
  open(demoBudget());
  expect(await screen.findByText(/1 term deposit, 2 savings goals, its assigned money/)).toBeTruthy();
});

it("asks again when the budget moved past what it showed, without retrying", async () => {
  let reads = 0;
  vi.mocked(api.categoryReplacementPreview).mockImplementation(async (_b, request) => shown(request, `key-${++reads}`));
  engine.workflow.mockRejectedValueOnce(new EngineError("STALE_PREVIEW", "The category or its history has changed since you checked."));
  const { done } = open(demoBudget());
  await screen.findByText(/It has 1 transaction/);
  const before = reads;
  fireEvent.click(screen.getByRole("button", { name: "Delete category" }));
  expect(await screen.findByRole("alert")).toHaveProperty("textContent", expect.stringContaining("changed since you checked"));
  expect(screen.queryByText(/STALE_PREVIEW/)).toBeNull();
  await waitFor(() => expect(reads).toBe(before + 1));
  expect(engine.workflow).toHaveBeenCalledTimes(1);
  expect(done).not.toHaveBeenCalled();
});

it("deletes an unused category without a replacement, which the engine allows only for those", async () => {
  vi.mocked(api.categoryReplacementPreview).mockImplementation(async (_b, request) => ({ ...shown(request, "k"), used: false, usage: { ...usage, transactions: 0, lines: 0, schedules: 0, rules: 0, assignments: 0 } }));
  engine.workflow.mockImplementation(async (b) => b);
  open(demoBudget());
  expect(await screen.findByText("It has no transactions or assigned money.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Delete category" }));
  await waitFor(() => expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), { type: "deleteCategory", id: "dining" }));
});
