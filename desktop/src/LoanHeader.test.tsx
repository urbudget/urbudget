import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanTerms } from "./types";
import type { LoanRead } from "./loanQuote";

/** The engine's quote for the loan (loanSummary), as loan_reads.rs gives it: with nothing to repair, no `repairs` key. */
const quote = (over: Partial<LoanRead> = {}): LoanRead => ({
  loanAccountId: "loan", asOfDate: today(), basis: "terms", state: "ready", balance: 1200000, owed: 1200000, estimatedCharges: 0,
  estimate: { regularMonthly: 100000, firstDueDate: "2026-11-01", firstRemaining: 100000, payoffDate: "2027-10-01", paymentsLeft: 13,
    lastAmount: 41234, remainingInterest: 41234, remainingFees: 0 },
  funded: null, remaining: null, fundingTotal: null, reviews: [], ids: { loanAccountId: "loan" }, incomplete: false, previewKey: "lp1:x", defaultSource: "cash",
  rate: 6500, offersPaymentTarget: true, ...over,
});
const api = vi.hoisted(() => ({ engineRead: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import { TransactionsPage } from "./Register";
import { CategoryLoans } from "./LoanHeader";
import { LoanPaymentForm } from "./LoanPayment";
import { LoanEstimateRemove } from "./LoanReshape";
import { LoanActionsContext, type LoanActions } from "./Planning";
import { ToastProvider } from "./ui";
import { standInTransform } from "./engineSteps.fixture";

afterEach(cleanup);
beforeEach(() => {
  vi.clearAllMocks();
  api.engineRead.mockResolvedValue(quote());
});
const terms: LoanTerms = {
  accountId: "loan",
  categoryId: "car",
  annualRateBasisPoints: 650,
  monthlyPayment: 100000,
  monthlyFees: 0,
  rateHistory: [],
};
const budget = (over: Partial<Budget> = {}): Budget => ({
  schemaVersion: 2,
  name: "Test",
  currency: "SAR",
  accounts: [
    { id: "cash", name: "Checking", kind: "cash", accountType: "checking", openingBalance: 500000, archived: false },
    { id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -1200000, archived: false },
  ],
  categories: [{ id: "car", name: "Car payment", group: "Bills", target: 0 }],
  transactions: [],
  assignments: [],
  loans: [terms],
  ...over,
});
const actions = (): LoanActions => ({ record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn().mockResolvedValue(undefined) });

function page(b: Budget, loanActions: LoanActions) {
  const account = b.accounts[1];
  render(
    <ToastProvider>
      <LoanActionsContext.Provider value={loanActions}>
        <TransactionsPage
          budget={b}
          accountId={account.id}
          account={account}
          summary={{ id: account.id, balance: -1200000, cleared: -1200000, uncleared: 0, creditLeft: null }}
          netWorth={0}
          edit={vi.fn()}
          transform={vi.fn()}
          onEditAccount={vi.fn()}
          onReconcile={vi.fn()}
          onImport={vi.fn()}
          onSync={vi.fn()}
          onEdit={vi.fn()}
          onAddDialog={vi.fn()}
        />
      </LoanActionsContext.Provider>
    </ToastProvider>,
  );
}

it("shows a loan's figures over its register, with its payment and planner", async () => {
  const a = actions();
  page(budget(), a);
  const header = screen.getByRole("region", { name: "Loan" });
  // What's owed is the engine's quote's; nothing stands in for it until the quote is in.
  await waitFor(() => expect(within(header).getByText("Owed").nextElementSibling?.textContent).toBe("12,000.00 SAR"));
  expect(within(header).getByText("Rate").nextElementSibling?.textContent).toBe("6.5%");
  expect(within(header).getByText("Payment").nextElementSibling?.textContent).toBe("1,000.00 SAR");
  await waitFor(() => expect(within(header).getByText("Paid off").nextElementSibling?.textContent).toBe("Oct 2027"));
  expect(within(header).getByText("Interest to pay").nextElementSibling?.textContent).toBe("412.34 SAR");
  expect(api.engineRead).toHaveBeenCalledWith(expect.anything(), "loanSummary", { accountId: "loan", asOfDate: today() }, expect.anything());
  // The interest each payment adds isn't hidden.
  expect(header.textContent).toContain("Interest is added to the loan with the first payment each month.");
  fireEvent.click(within(header).getByRole("button", { name: "Record payment" }));
  expect(a.record).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
  fireEvent.click(within(header).getByRole("button", { name: "Payoff planner" }));
  expect(a.plan).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
  fireEvent.click(within(header).getByRole("button", { name: "Edit loan details" }));
  expect(a.details).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
});

it("asks a debt without loan details for them, and says when terms sit on another type", () => {
  const a = actions();
  page(budget({ loans: [] }), a);
  expect(screen.queryByRole("region", { name: "Loan" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Add loan details" }));
  expect(a.details).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
  cleanup();

  // The old loan planner let any tracking account have terms: they still show, with a hint.
  const b = budget();
  b.accounts[1] = { ...b.accounts[1], accountType: "otherAsset" };
  page(b, actions());
  expect(screen.getByRole("region", { name: "Loan" }).textContent).toContain("Change its type to a loan");
  cleanup();

  page(budget({ loans: [], accounts: [budget().accounts[0], { ...budget().accounts[1], accountType: "vehicle" }] }), actions());
  expect(screen.queryByRole("button", { name: "Add loan details" })).toBeNull();
});

it("pays a loan from its payment category, and sets the payment as its target", async () => {
  const a = actions();
  const b = budget();
  const transform = standInTransform(() => b);
  const onSaved = vi.fn();
  render(
    <LoanActionsContext.Provider value={a}>
      <CategoryLoans
        budget={b}
        category={b.categories[0]}
        transform={transform}
        onSaved={onSaved}
        month="2027-01"
      />
    </LoanActionsContext.Provider>,
  );
  const card = screen.getByRole("region", { name: "Car loan loan" });
  await waitFor(() => expect(within(card).getByText("Still owed").nextElementSibling?.textContent).toBe("12,000.00 SAR"));
  fireEvent.click(within(card).getByRole("button", { name: "Record payment" }));
  expect(a.record).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
  fireEvent.click(within(card).getByRole("button", { name: "Open planner" }));
  expect(a.plan).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
  fireEvent.click(within(card).getByRole("button", { name: "Set up payoff plan" }));
  expect(a.setup).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
  // The engine makes it a monthly debt payment target of the loan's payment (target_changes.rs).
  fireEvent.click(within(card).getByRole("button", { name: "Use this payment as target" }));
  await waitFor(() => expect(onSaved).toHaveBeenCalled());
  expect(transform.actions()).toEqual([{ type: "setTarget", categoryId: "car", loanPayment: { accountId: "loan", month: "2027-01" } }]);
  cleanup();

  // Offered only when the engine says so (a category that already has it, say).
  api.engineRead.mockResolvedValue(quote({ offersPaymentTarget: false }));
  const other = budget();
  render(<CategoryLoans budget={other} category={other.categories[0]} transform={transform} onSaved={vi.fn()} />);
  await waitFor(() => expect(screen.queryByRole("button", { name: "Use this payment as target" })).toBeNull());
  expect(screen.getByText("Still owed").nextElementSibling?.textContent).toBe("12,000.00 SAR");
});

it("records a loan payment from a budget account, asking for a category when the loan has none", async () => {
  const record = vi.fn().mockResolvedValue(undefined);
  const b = budget();
  render(
    <LoanPaymentForm
      budget={b}
      loan={b.accounts[1]}
      terms={{ ...terms, categoryId: "" }}
      balances={new Map([["loan", { balance: -1200000 }], ["cash", { balance: 500000 }]])}
      close={vi.fn()}
      record={record}
    />,
  );
  const dialog = screen.getByRole("dialog", { name: "Pay Car loan" });
  // It starts on the account the engine's quote names (loanSummary's `defaultSource`).
  await waitFor(() => expect(within(dialog).getByLabelText("From")).toHaveProperty("value", "cash"));
  fireEvent.click(within(dialog).getByRole("button", { name: "Pay 1,000.00 SAR" }));
  await waitFor(() => expect(within(dialog).getByText("Choose the category the payment comes from.")).toBeTruthy());
  expect(record).not.toHaveBeenCalled();
});

it("keeps a loan payment's form when it's refused, to pay again", async () => {
  // Refused, an edit saves nothing (edit_history.rs): the form stays as typed, and Pay sends it again.
  const record = vi.fn().mockRejectedValueOnce(new Error("Still unavailable")).mockResolvedValue(undefined);
  const close = vi.fn();
  const b = budget();
  render(<LoanPaymentForm budget={b} loan={b.accounts[1]} terms={terms}
    balances={new Map([["loan", { balance: -1200000 }], ["cash", { balance: 500000 }]])}
    close={close} record={record} />);
  await waitFor(() => expect(screen.getByLabelText("From")).toHaveProperty("value", "cash"));
  fireEvent.click(screen.getByRole("button", { name: /^Pay / }));
  await screen.findByText("Still unavailable");
  expect(screen.getByLabelText("Payment amount").matches(":disabled")).toBe(false);
  expect(close).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: /^Pay / }));
  await waitFor(() => expect(record).toHaveBeenCalledTimes(2));
  // The same payment both times: one id, so the engine can't make it twice.
  expect(record.mock.calls[1][0].id).toBe(record.mock.calls[0][0].id);
});

const planned = (over: Partial<Budget> = {}) =>
  budget({
    loans: [{ ...terms, payoffPlan: { version: 1, effectiveMonth: "2027-01", firstDueDate: "2027-01-20", dueDay: 20, mode: "required",
      acceptedMonthly: 100000, fundFromCategory: true, sourceAccountId: "cash", linkedScheduleId: "car-transfer" } } as LoanTerms],
    ...over,
  });

it("explains a planned loan's next installment, its funding and what needs a look, each with its fix", async () => {
  api.engineRead.mockResolvedValue(quote({
    basis: "plan",
    firstOpen: { index: 0, dueDate: "2027-01-20", required: 100000, waived: 0, plannedExtra: 0, creditedRequired: 0, creditedExtra: 0,
      chargePosted: 0, chargeEstimated: 0, status: "open", overdue: true, requiredRemaining: 100000 },
    funded: 40000,
    remaining: 60000,
    fundingTotal: 100000,
    repairs: [{ kind: "missingCharge", dueDate: "2026-12-20", estimate: 6500 }],
    reviews: [{ kind: "nextInstallment", transactionId: "t1", dueDate: "2027-02-20" }],
  }));
  const a = actions();
  page(planned(), a);
  const header = screen.getByRole("region", { name: "Loan" });
  await waitFor(() => expect(header.textContent).toContain("Late: 1,000.00 SAR was due"));
  expect(header.textContent).toContain("400.00 SAR set aside · 600.00 SAR still needed");
  fireEvent.click(within(header).getByRole("button", { name: "Add estimate" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledWith("loanRepairCharge", { loanAccountId: "loan", dueDate: "2026-12-20", action: "addEstimate" }, expect.any(String)));
  fireEvent.click(within(header).getByRole("button", { name: "Count as extra principal" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledWith("loanRematch", { transactionId: "t1", loanAccountId: "loan", match: "principal" }, expect.any(String)));
});

it("says which amount the set-aside figures are of when the month's transfer has an extra (A6-F41)", async () => {
  api.engineRead.mockResolvedValue(quote({
    basis: "plan",
    firstOpen: { index: 0, dueDate: "2027-01-20", required: 18500, waived: 0, plannedExtra: 6500, creditedRequired: 0, creditedExtra: 0,
      chargePosted: 0, chargeEstimated: 0, status: "open", overdue: false, requiredRemaining: 18500 },
    funded: 17000,
    remaining: 8000,
    fundingTotal: 25000,
  }));
  page(planned(), actions());
  const header = screen.getByRole("region", { name: "Loan" });
  await waitFor(() => expect(header.textContent).toContain("Next: 185.00 SAR due"));
  expect(header.textContent).toContain("250.00 SAR planned this month: 170.00 SAR set aside · 80.00 SAR still needed");
});

it("answers the questions imports raise: a charge that says no month and a transfer a payment stood in for", async () => {
  api.engineRead.mockResolvedValue(quote({
    basis: "plan",
    reviews: [
      { kind: "unknownCharge", transactionId: "lender" },
      { kind: "openOccurrence", dueDate: "2027-01-20", scheduleId: "car-transfer", scheduledDate: "2027-01-18" },
    ],
  }));
  const a = { ...actions(), statement: vi.fn(), skipOccurrence: vi.fn().mockResolvedValue(undefined) };
  page(planned(), a);
  const header = screen.getByRole("region", { name: "Loan" });
  await waitFor(() => expect(header.textContent).toContain("doesn't say which month"));
  fireEvent.click(within(header).getByRole("button", { name: "Split into a statement…" }));
  expect(a.statement).toHaveBeenCalledWith("lender", "loan");
  fireEvent.click(within(header).getByRole("button", { name: "Enter the transfer" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledWith("loanPostResidual",
    { scheduleId: "car-transfer", scheduledDate: "2027-01-18", date: today(), asOfDate: today() }, expect.any(String)));
  fireEvent.click(within(header).getByRole("button", { name: "Skip it: a payment stood in for it" }));
  await waitFor(() => expect(a.skipOccurrence).toHaveBeenCalledWith("car-transfer", "2027-01-18"));
});

it("answers every repair and review with the engine's writes: a waived part, a raced transfer, a late extra and a waiver restored", async () => {
  const write = (method: string, params: Record<string, unknown>, needsId?: string) => ({ method, params, ...(needsId ? { needsId } : {}) });
  const choices = {
    loanAccountId: "loan", asOfDate: today(),
    waivers: [{ id: "adj-old", dueDate: "2026-12-20", component: "fees", amount: 1000, restore: write("loanRestoreWaiver", { loanAccountId: "loan", id: "adj-old" }) }],
    missing: [{ dueDate: "2027-01-20", components: [
      { component: "interest", amount: 6000, waive: [write("loanWaive", { loanAccountId: "loan", dueDate: "2027-01-20", component: "interest", amount: 6000 }, "id"),
        write("loanRepairCharge", { loanAccountId: "loan", dueDate: "2027-01-20", action: "addEstimate" })] },
      { component: "unclassified", amount: 1000, waive: [] },
    ], waiveAll: [] }],
    overlaps: [],
    coverage: [{ scheduleId: "car-transfer", scheduledDate: "2027-01-18", amount: 100000, payments: [
      { transactionId: "part", date: "2027-01-17", amount: 15000, keep: write("loanKeepCoverage", { transactionId: "part" }) },
      { transactionId: "full", date: "2027-01-18", amount: 100000, keep: write("loanKeepCoverage", { transactionId: "full" }) },
    ] }],
    lateExtras: [{ transactionId: "late", dueDate: "2027-01-20", extra: 10000, principal: write("loanAllocate", { transactionId: "late", to: "principal" }),
      nextDueDate: "2027-02-20", next: write("loanAllocate", { transactionId: "late", to: "next" }) }],
  };
  api.engineRead.mockImplementation(async (_b: Budget, method: string) => method === "loanRepairChoices" ? choices : quote({
    basis: "plan",
    repairs: [{ kind: "missingCharge", dueDate: "2027-01-20", estimate: 7000 },
      { kind: "competingCoverage", scheduleId: "car-transfer", scheduledDate: "2027-01-18", transactionIds: ["part", "full"] }],
    reviews: [{ kind: "lateScheduledExtra", transactionId: "late", dueDate: "2027-01-20" }],
  }));
  const a = { ...actions(), writes: vi.fn().mockResolvedValue(undefined) };
  page(planned(), a);
  const header = screen.getByRole("region", { name: "Loan" });
  // Waiving the interest estimates the rest in the same change, with a fresh adjustment ID.
  fireEvent.click(await within(header).findByRole("button", { name: "Waive the interest (60.00 SAR)" }));
  await waitFor(() => expect(a.writes).toHaveBeenCalledWith([
    { method: "loanWaive", params: { loanAccountId: "loan", dueDate: "2027-01-20", component: "interest", amount: 6000, id: expect.stringMatching(/^adj-/) } },
    { method: "loanRepairCharge", params: { loanAccountId: "loan", dueDate: "2027-01-20", action: "addEstimate" } },
  ], expect.any(String)));
  // The raced transfer: the person says which payment it is.
  const raced = within(header).getByRole("list", { name: "Which payment is the 1,000.00 SAR transfer due 2027-01-18?" });
  fireEvent.click(within(raced).getAllByRole("button", { name: "This is the transfer" })[0]);
  await waitFor(() => expect(a.writes).toHaveBeenLastCalledWith([{ method: "loanKeepCoverage", params: { transactionId: "part" } }], expect.any(String)));
  // The late extra: kept as principal, or counted toward February.
  fireEvent.click(within(header).getByRole("button", { name: "Count it toward the installment due 2027-02-20" }));
  await waitFor(() => expect(a.writes).toHaveBeenLastCalledWith([{ method: "loanAllocate", params: { transactionId: "late", to: "next" } }], expect.any(String)));
  // A saved waiver shows with its installment, and can be restored.
  const waived = within(header).getByRole("list", { name: "Waived" });
  expect(waived.textContent).toContain("Waived: 10.00 SAR of fees for the installment due 2026-12-20.");
  fireEvent.click(within(waived).getByRole("button", { name: "Restore" }));
  await waitFor(() => expect(a.writes).toHaveBeenLastCalledWith([{ method: "loanRestoreWaiver", params: { loanAccountId: "loan", id: "adj-old" } }], expect.any(String)));
});

it("removes a still-needed estimate only with its part waived in the same change", async () => {
  api.engineRead.mockResolvedValue({ loanAccountId: "loan", asOfDate: today(), waivers: [], missing: [], overlaps: [], coverage: [], lateExtras: [],
    estimate: { transactionId: "loan-charge:x", dueDate: "2027-01-20", component: "interest", amount: 6000, required: true,
      remove: { method: "loanRepairCharge", params: { loanAccountId: "loan", dueDate: "2027-01-20", action: "delete", transactionId: "loan-charge:x", waive: true }, needsId: "waiverId" } } });
  const a = { ...actions(), writes: vi.fn().mockResolvedValue(undefined) };
  const close = vi.fn();
  render(
    <LoanActionsContext.Provider value={a}>
      <LoanEstimateRemove budget={planned()} transactionId="loan-charge:x" loanAccountId="loan" close={close} />
    </LoanActionsContext.Provider>,
  );
  expect(await screen.findByText(/removing its estimate waives the interest/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Waive and remove" }));
  await waitFor(() => expect(a.writes).toHaveBeenCalledWith([{ method: "loanRepairCharge", params: { loanAccountId: "loan", dueDate: "2027-01-20",
    action: "delete", transactionId: "loan-charge:x", waive: true, waiverId: expect.stringMatching(/^adj-/) } }], expect.any(String)));
  expect(close).toHaveBeenCalled();
  expect(api.engineRead).toHaveBeenCalledWith(expect.anything(), "loanRepairChoices", { loanAccountId: "loan", asOfDate: today(), transactionId: "loan-charge:x" }, expect.anything());
});

it("says a late installment in Pay in the warning colour, as the loan's card does (A6-F45)", async () => {
  api.engineRead.mockImplementation(async () =>
    quote({ basis: "plan", firstOpen: { index: 0, dueDate: "2026-11-20", required: 100000, waived: 0, plannedExtra: 0, creditedRequired: 0, creditedExtra: 0,
      chargePosted: 0, chargeEstimated: 0, status: "open", overdue: true, requiredRemaining: 100000 } }));
  const b = planned();
  render(<LoanPaymentForm budget={b} loan={b.accounts[1]} terms={terms}
    balances={new Map([["loan", { balance: -1200000 }], ["cash", { balance: 500000 }]])} close={vi.fn()} record={vi.fn()} />);
  const late = await screen.findByText(/^Late: 1,000\.00 SAR was due/);
  expect(late.classList.contains("warning-text")).toBe(true);
});

it("asks at entry whether a payment made after this month's installment pays the next one (L03), else it's extra principal", async () => {
  // The month's installment is paid: the first open one is due next month.
  const [y, m] = today().split("-").map(Number);
  const nextDue = new Date(Date.UTC(y, m, 20)).toISOString().slice(0, 10);
  api.engineRead.mockImplementation(async (_b: Budget, method: string) =>
    method === "loanPaymentPreview"
      ? quote({ basis: "plan", payment: { transactionId: "p", date: today(), amount: 100000, applied: { installments: {}, principal: 100000 }, charges: 0, reviews: [] } })
      : quote({ basis: "plan", firstOpen: { index: 1, dueDate: nextDue, required: 100000, waived: 0, plannedExtra: 0, creditedRequired: 0, creditedExtra: 0,
          chargePosted: 0, chargeEstimated: 0, status: "open", overdue: false, requiredRemaining: 100000 } }));
  const record = vi.fn().mockResolvedValue(undefined);
  const b = planned();
  render(<LoanPaymentForm budget={b} loan={b.accounts[1]} terms={terms}
    balances={new Map([["loan", { balance: -1200000 }], ["cash", { balance: 500000 }]])} close={vi.fn()} record={record} />);
  const dialog = screen.getByRole("dialog", { name: "Pay Car loan" });
  const counts = await within(dialog).findByRole("option", { name: `The next installment, due ${nextDue}` });
  expect((within(dialog).getByLabelText("Counts toward") as HTMLSelectElement).value).toBe("principal");
  await waitFor(() => expect(api.engineRead).toHaveBeenCalledWith(b, "loanPaymentPreview", expect.objectContaining({ match: "principal" }), expect.anything()));
  fireEvent.change(within(dialog).getByLabelText("Counts toward"), { target: { value: (counts as HTMLOptionElement).value } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Pay 1,000.00 SAR" }));
  await waitFor(() => expect(record).toHaveBeenCalledWith(expect.objectContaining({ match: nextDue })));
});

it("says paid off only when the quote does, keeps a credit visible and confirms it", async () => {
  api.engineRead.mockResolvedValue(quote({ basis: "plan", owed: -50000, balance: -50000, estimate: undefined, unavailable: "paidOff" }));
  const a = actions();
  const schedule = { id: "car-transfer", nextDate: "2027-01-18", anchorDate: "2027-01-18", frequency: "monthly", paused: false,
    transaction: { id: "car-transfer:template", date: "2027-01-18", accountId: "cash", payee: "", memo: "", amount: -100000, status: "uncleared" as const, splits: [], transferAccountId: "loan", transferStatus: "uncleared" as const } };
  page(planned({ schedules: [schedule] }), a);
  const header = screen.getByRole("region", { name: "Loan" });
  await waitFor(() => expect(within(header).getByText("Paid off", { selector: "dt" }).nextElementSibling?.textContent).toBe("Paid off"));
  expect(header.textContent).toContain("500.00 SAR more was paid than owed");
  expect(within(header).queryByRole("button", { name: "Record payment" })).toBeNull();
  fireEvent.click(within(header).getByRole("button", { name: "Confirm paid off" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledWith("loanConfirmPayoff", { loanAccountId: "loan", asOfDate: today() }, expect.any(String)));
});

it("previews a planned payment and records it as extra principal with its interest as its own line", async () => {
  api.engineRead.mockImplementation(async (_b: Budget, method: string) =>
    method === "loanPaymentPreview"
      ? quote({ basis: "plan", owed: 1100000, payment: { transactionId: "p", date: today(), amount: 100000,
          applied: { installments: { "2027-01-20": [100000, 0] }, principal: 0 }, charges: 0, reviews: [] } })
      : quote({ basis: "plan" }));
  const record = vi.fn().mockResolvedValue(undefined);
  const b = planned();
  render(<LoanPaymentForm budget={b} loan={b.accounts[1]} terms={terms}
    balances={new Map([["loan", { balance: -1200000 }], ["cash", { balance: 500000 }]])} close={vi.fn()} record={record} />);
  const dialog = screen.getByRole("dialog", { name: "Pay Car loan" });
  await waitFor(() => expect(within(dialog).getByRole("status", { name: "Where this payment goes" }).textContent).toContain("Owed after: 11,000.00 SAR"));
  expect(api.engineRead).toHaveBeenCalledWith(b, "loanPaymentPreview", expect.objectContaining({ accountId: "loan", amount: 100000, from: "cash" }), expect.anything());
  fireEvent.change(within(dialog).getByLabelText("Counts toward"), { target: { value: "principal" } });
  fireEvent.change(within(dialog).getByLabelText("Interest and fees paid with it"), { target: { value: "65" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Pay 1,000.00 SAR" }));
  await waitFor(() => expect(record).toHaveBeenCalledWith(expect.objectContaining({
    amount: 100000, categoryId: "car", planned: true, match: "principal", costs: [{ component: "interest", amount: 6500 }],
  })));
});

// A6-F8: the visual review's Auto Loan on December 17 (loan_reads.rs `review_auto_loan`): the
// register says 8,043.92, and October's 39.53 of interest is an estimate nothing saved yet.
const reviewLoan = (over: Partial<LoanRead> = {}) =>
  quote({ basis: "plan", balance: 804392, owed: 808345, estimatedCharges: 3953,
    repairs: [{ kind: "missingCharge", dueDate: "2026-10-05", estimate: 3953 }], ...over });

it("shows the engine's Owed on the header, the category card and Pay, naming the estimate it includes (A6-F8)", async () => {
  api.engineRead.mockImplementation(async (_b: Budget, method: string) =>
    method === "loanPaymentPreview"
      ? reviewLoan({ owed: 780043, payment: { transactionId: "p", date: today(), amount: 32000,
          applied: { installments: { "2026-12-05": [32000, 0] }, principal: 0 }, charges: 3698, reviews: [] } })
      : reviewLoan());
  const b = planned();
  const note = "Includes 39.53 SAR of estimated interest and fees.";
  page(b, actions());
  const header = screen.getByRole("region", { name: "Loan" });
  await waitFor(() => expect(within(header).getByText("Owed").nextElementSibling?.textContent).toBe("8,083.45 SAR"));
  expect(header.textContent).toContain(note);
  cleanup();

  render(
    <LoanActionsContext.Provider value={actions()}>
      <CategoryLoans budget={b} category={b.categories[0]} transform={vi.fn(async () => {})} onSaved={vi.fn()} />
    </LoanActionsContext.Provider>,
  );
  const card = screen.getByRole("region", { name: "Car loan loan" });
  await waitFor(() => expect(within(card).getByText("Still owed").nextElementSibling?.textContent).toBe("8,083.45 SAR"));
  expect(card.textContent).toContain(note);
  cleanup();

  // Pay starts from the same figure, not the register's 8,043.92, and says what the payment brings
  // with it: 8,083.45 − 320.00 + 36.98 = 7,800.43.
  render(<LoanPaymentForm budget={b} loan={b.accounts[1]} terms={{ ...terms, monthlyPayment: 32000 }}
    balances={new Map([["loan", { balance: -804392 }], ["cash", { balance: 500000 }]])} close={vi.fn()} record={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Pay Car loan" });
  await waitFor(() => expect(within(dialog).getByText("Owed on the loan").nextElementSibling?.textContent).toBe("8,083.45 SAR"));
  expect(dialog.textContent).toContain(note);
  const lines = await within(dialog).findByRole("status", { name: "Where this payment goes" });
  await waitFor(() => expect(lines.textContent).toContain("Interest and fees added: 36.98 SAR"));
  expect(lines.textContent).toContain("Owed after: 7,800.43 SAR");
});

it("says nothing more about Owed when no estimate is in it", async () => {
  api.engineRead.mockResolvedValue(quote({ basis: "plan" }));
  page(planned(), actions());
  const header = screen.getByRole("region", { name: "Loan" });
  await waitFor(() => expect(within(header).getByText("Paid off").nextElementSibling?.textContent).toBe("Oct 2027"));
  expect(header.textContent).not.toContain("estimated interest");
});
