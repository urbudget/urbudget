// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December budget surfaces with
// amounts hidden. Quick assign's options and impact review, the category delete and replace
// preview with its picker, Reimburse, the card payment and a linked loan goal in the inspector
// show the mask, with no figure in a name, a title or a placeholder. The reviews of money have an
// eye that shows their own figures; the setting brings everything back.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { BIG, SMALL, Window, expectFigure, expectNoFigures, freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";

const api = vi.hoisted(() => ({
  autoAssignOptions: vi.fn(),
  autoAssignPreview: vi.fn(),
  underfundedPreview: vi.fn(),
  categoryReplacementPreview: vi.fn(),
  cardPaymentPreview: vi.fn(),
  guideExplain: vi.fn(),
  engineRead: vi.fn(),
}));
vi.mock("./bridge", () => ({ desktop: false, api }));
import { QuickAssign } from "./QuickAssign";
import { DeleteCategory } from "./CategoryReplacement";
import { ReimburseForm } from "./Reimburse";
import type { ReimbursementDetails } from "./reimbursements";
import { CardPaymentForm } from "./CardPayment";
import { engineRow, engineSummary } from "./summary.fixture";
import { BudgetInspector } from "./BudgetInspector";
import type { CategorySummary } from "./CategoryRow";
import { demoBudget } from "./demo.fixture";
import { ToastProvider } from "./ui";
import { today, type Budget, type Category, type EffectiveTarget, type Summary } from "./types";

const month = today().slice(0, 7);

beforeEach(() => {
  freshPrivacy();
  // Quick assign: Spent last month sets groceries to 7,341.29 and dining to 86.17.
  const after: Record<string, number> = { groceries: BIG, dining: SMALL };
  // The engine's Quick assign reads: Spent last month's changes, and its effect.
  const spent = (b: Budget, m: string, ids: string[]) => {
    const changes = ids.filter((id) => id in after).map((id) => {
      const before = b.assignments.find((a) => a.month === m && a.categoryId === id)?.amount ?? 0;
      return { id, before, after: after[id], availableBefore: before, availableAfter: after[id] };
    });
    const net = changes.reduce((n, c) => n + c.after - c.before, 0);
    return { net, count: changes.length, assigns: Math.max(0, net), returns: Math.max(0, -net), changes };
  };
  api.autoAssignOptions.mockImplementation(async (b: Budget, m: string, ids: string[]) => {
    const { net, count, assigns, returns } = spent(b, m, ids);
    return { spentLastMonth: { net, count, assigns, returns } };
  });
  api.autoAssignPreview.mockImplementation(async (b: Budget, m: string, mode: string, ids: string[]) => ({
    ...spent(b, m, ids), month: m, mode, asOfMonth: m, limitToAvailable: true, unassignedBefore: BIG, unassignedAfter: SMALL,
    futureReadyToAssign: 0, futureShortfalls: [], capacity: BIG, overspentAfter: 0,
  }));
  api.categoryReplacementPreview.mockImplementation(async (_b: Budget, request: Record<string, unknown>) => {
    const figures = (replacement: number) => ({ readyToAssign: BIG, overspending: SMALL, reserved: SMALL, replacement });
    const usage = { transactions: 1, lines: 1, labeled: 0, keptPlain: 0, schedules: 0, payees: 0, rules: 0, assignments: 1, loans: 0, subcategories: 0 };
    return {
      id: String(request.id), name: "Dining out", replacement: (request.replacement as string | null) ?? null, usage, used: true,
      keepOffered: false, keepRefusal: null, sameName: [], fundedLoans: [], replacementTarget: request.replacement ? "none" : null, counts: usage,
      months: [{ month, before: figures(SMALL), after: figures(BIG) }], summaryMonth: month, sameAsPlain: true, previewKey: "k1",
    };
  });
  api.cardPaymentPreview.mockResolvedValue({ revision: "r1" });
  api.guideExplain.mockRejectedValue(new Error("Not in this test"));
  api.engineRead.mockRejectedValue(new Error("Not in this test"));
});
afterEach(() => {
  cleanup();
  resetPrivacy();
});

it("masks Quick assign's options and impact review, sign and all, and its eye shows the review's figures", async () => {
  hideAmounts(true);
  render(
    <Window>
      {() => (
        <QuickAssign budget={demoBudget()} month={month} ids={["groceries", "dining", "rent"]} all
          readyToAssign={BIG} onApply={vi.fn()} />
      )}
    </Window>,
  );
  const option = await screen.findByRole("button", { name: /Spent last month/ });
  await waitFor(() => expect(option.textContent).toContain("•••"));
  // The mask alone: a sign before it would say which way the money goes.
  expect(option.textContent).not.toMatch(/[+−]•••/);
  expectNoFigures();
  fireEvent.click(option);
  const dialog = await screen.findByRole("dialog", { name: "Quick assign: Spent last month" });
  await within(dialog).findByRole("button", { name: "Apply to 2 categories" });
  expect(dialog.textContent).not.toMatch(/[+−]•••/);
  expectNoFigures();
  fireEvent.click(within(dialog).getByRole("button", { name: "Show amounts" }));
  expectFigure(BIG, dialog);
  expectFigure(SMALL, dialog);
  expect(within(dialog).getByRole("button", { name: "Show amounts" }).getAttribute("aria-pressed")).toBe("true");
  // The eye is the dialog's: the options behind it stay masked.
  expect(option.textContent).not.toMatch(/7,341\.29|86\.17/);
});

it("masks the delete and replace preview and its picker, and its eye shows the figures to check", async () => {
  hideAmounts(true);
  const b = demoBudget();
  render(
    <ToastProvider>
      <Window>
        {() => (
          <DeleteCategory budget={b} category={b.categories.find((c) => c.id === "dining")!}
            available={new Map([["groceries", BIG], ["rent", SMALL]])} transform={vi.fn()} close={vi.fn()} done={vi.fn()} />
        )}
      </Window>
    </ToastProvider>,
  );
  const picker = await screen.findByRole("combobox", { name: "Move history to" });
  fireEvent.change(picker, { target: { value: "Groc" } });
  expect(screen.getByRole("option", { name: /^Groceries/ }).textContent).toContain("•••");
  expectNoFigures();
  fireEvent.click(screen.getByRole("option", { name: /^Groceries/ }));
  const figures = await screen.findByRole("table", { name: /^Before and after/ });
  expect(within(figures).getByRole("row", { name: /^Unassigned/ }).textContent).toContain("•••");
  expectNoFigures();
  fireEvent.click(screen.getByRole("button", { name: "Show amounts" }));
  expectFigure(BIG, figures);
  expectFigure(SMALL, figures);
  fireEvent.click(screen.getByRole("button", { name: "Show amounts" }));
  expectNoFigures();
});

it("masks what Reimburse reads and records, the amount typed shown as typed", async () => {
  hideAmounts(true);
  const b = demoBudget();
  const expense = b.transactions.find((t) => t.payee === "Dinner with friends")!;
  const details: ReimbursementDetails = { expenseId: expense.id, spent: BIG, reimbursed: SMALL, remaining: BIG - SMALL, accountId: "credit",
    reimbursements: [{ transactionId: "r1", date: "2026-11-02", accountId: "checking", payee: "Sam", memo: "", amount: SMALL }], candidates: [] };
  render(<Window>{() => <ReimburseForm budget={b} expense={expense} load={async () => details} record={vi.fn()} preview={vi.fn()} reverse={vi.fn()} close={vi.fn()} />}</Window>);
  await screen.findByRole("button", { name: "Record •••" });
  // The details came in outside an event: let the form settle, as it has by the time anyone types.
  await act(async () => {});
  // Names stay: the person's own words.
  expect(screen.getByText("Dinner with friends")).toBeTruthy();
  expectNoFigures();
  // A part typed is the person's own; what's left after it is the engine's figure, masked.
  fireEvent.change(screen.getByLabelText("Amount that came back"), { target: { value: "86.17" } });
  expect((screen.getByLabelText("Amount that came back") as HTMLInputElement).value).toBe("86.17");
  await screen.findByText("••• left to reimburse after this");
  hideAmounts(false);
  expectFigure(BIG);
  expectFigure(SMALL);
});

it("masks a card payment's owed, set aside and source balances", async () => {
  hideAmounts(true);
  const b = demoBudget();
  const card = b.accounts.find((a) => a.kind === "credit")!;
  const preview = vi.fn(async () => ({ revision: "r1", owed: BIG, aside: SMALL, sources: ["checking", "savings"], defaultSource: "checking", cardEligible: true }));
  render(
    <Window>
      {() => (
        <CardPaymentForm budget={b} card={card} close={vi.fn()} pay={vi.fn()} preview={preview}
          balances={new Map([[card.id, { balance: -BIG }], ["checking", { balance: BIG }], ["savings", { balance: SMALL }]])} />
      )}
    </Window>,
  );
  await screen.findByRole("button", { name: "Pay •••" });
  expectNoFigures();
  hideAmounts(false);
  await screen.findByRole("button", { name: /^Pay \$/ });
  expectFigure(BIG);
  expectFigure(SMALL);
});

it("masks a linked loan goal's parts in the inspector, its percent funded kept", () => {
  hideAmounts(true);
  const auto: Category = { id: "auto", name: "Auto", group: "Bills", target: 0, goal: { goal_type: "LOAN", loanAccountIds: ["car"] } } as Category;
  const car = { id: "car", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -BIG, archived: false } as Budget["accounts"][number];
  const target: EffectiveTarget = {
    kind: "loan", amount: BIG, loanIds: ["car"], active: true, snoozed: false, edit: "plan", paid: 0, arrears: SMALL, required: BIG,
    scheduledExtra: SMALL, unscheduledExtra: SMALL, earlierScheduledExtra: SMALL, otherScheduled: 0, heldForEarlier: BIG, heldUntil: "2026-09-20", free: SMALL,
    unmetRequired: SMALL, unmetOptional: 0, overdue: true, queue: [], loans: [],
  } as EffectiveTarget;
  const row: CategorySummary = engineRow({ id: "auto", assigned: SMALL, available: SMALL, needed: BIG, targetFundingRequired: BIG,
    targetFundingFunded: SMALL, targetProgress: 44, availableIndicator: "progress", targetDue: { date: `${month}-20`, monthly: false }, effectiveTarget: target,
    hasTarget: true });
  const budget = { ...demoBudget(), categories: [auto], accounts: [...demoBudget().accounts, car] };
  const summary: Summary = engineSummary({ categories: [row] });
  const noop = () => {};
  const { container } = render(
    <Window>
      {() => (
        <BudgetInspector budget={budget} summary={summary} summaries={new Map([[row.id, row]])} month={month} currentMonth={month}
          selected={[auto]} visibleIds={["auto"]} onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={noop} transform={async () => {}}
          targetOpen={false} onTargetOpen={noop} onSaved={noop} />
      )}
    </Window>,
  );
  expect(container.textContent).toContain("Unpaid from earlier months");
  expect(container.textContent).toContain("Target 44% funded");
  expectNoFigures();
  hideAmounts(false);
  expectFigure(BIG);
  expectFigure(SMALL);
});
