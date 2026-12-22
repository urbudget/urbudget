// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December register and import
// surfaces with amounts hidden. The payee's suggested amount, the amount filter's bounds (kept in
// saved views), a bank file's lines and the editor that fixes one, and the review of what's
// imported show the mask, with no figure in a name, a title or a placeholder. A field holding an
// amount shows it when chosen; payees, memos and the bank's words stay visible.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { BankRow, BankSession, Statement, StatementLine } from "./bridge";
import { BIG, SMALL, Window, expectFigure, expectNoFigures, freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";

const api = vi.hoisted(() => ({
  bankSession: vi.fn(),
  bankStatement: vi.fn(),
  bankStatementPreview: vi.fn(),
  bankApplyFixes: vi.fn(),
  // The engine's decode_statement, stood in: the bytes read as UTF-8.
  decodeStatement: vi.fn(async (base64: string) => ({ text: new TextDecoder().decode(Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))), encoding: "UTF-8" })),
  payeeRulePreview: vi.fn(),
}));
vi.mock("./bridge", async () => ({ desktop: false, api: (await import("./testEngine")).withEngine(api) }));
import { TransactionEditor } from "./TransactionRow";
import { RegisterToolbar, emptyFilters, type Filters } from "./RegisterToolbar";
import { ImportPage, type ImportState } from "./import/ImportPage";
import { ImportReview } from "./BankImport";
import { Payees } from "./PayeesPage";
import { demoBudget } from "./demo.fixture";
import { ToastProvider } from "./ui";
import type { Budget, Transaction } from "./types";
import { standInTransform } from "./engineSteps.fixture";
import { settled } from "./testEngine";

beforeEach(freshPrivacy);
afterEach(() => {
  cleanup();
  resetPrivacy();
});

const spent = (id: string, payee: string, amount: number, memo = ""): Transaction => ({
  id, date: "2026-11-04", accountId: "checking", payee, memo, amount, status: "cleared",
  splits: [{ categoryId: "groceries", amount }], transferAccountId: null, transferStatus: null,
});

it("suggests the payee's last amount as the mask, taken with → and masked until chosen", async () => {
  hideAmounts(true);
  const budget = demoBudget();
  budget.transactions = [spent("h1", "Corner shop", -BIG)];
  render(<Window>{() => <TransactionEditor budget={budget} accountId="checking" onSave={vi.fn()} onCancel={vi.fn()} onMore={() => {}} />}</Window>);
  await settled();
  const payee = screen.getByRole("combobox", { name: "Payee" });
  fireEvent.change(payee, { target: { value: "Corner shop" } });
  fireEvent.keyDown(payee, { key: "Tab" });
  const outflow = screen.getByLabelText("Outflow");
  await waitFor(() => expect(document.activeElement).toBe(outflow));
  expect(outflow.getAttribute("placeholder")).toBe("•••");
  expectNoFigures();
  // Taken, it's the payee's amount: masked until the field is chosen.
  fireEvent.keyDown(outflow, { key: "ArrowRight" });
  const taken = screen.getByLabelText("Outflow, amount hidden");
  expectNoFigures();
  fireEvent.click(taken);
  await waitFor(() => expect((screen.getByLabelText("Outflow") as HTMLInputElement).value).toBe("7341.29"));
  hideAmounts(false);
  expectFigure(BIG);
});

it("masks the amount filter's bounds as its chips are, a bound typed shown as typed", async () => {
  hideAmounts(true);
  function Toolbar() {
    const [filters, setFilters] = useState<Filters>({ ...emptyFilters(), terms: [{ field: "amount", op: ">=", value: SMALL }, { field: "amount", op: "<=", value: BIG }] });
    return (
      <RegisterToolbar budget={demoBudget()} filters={filters} onChange={(patch) => setFilters((f) => ({ ...f, ...patch }))} earliest="2026-01-01"
        count={3} canAdd onAdd={vi.fn()} onExport={vi.fn()} upcoming={0} onSchedules={vi.fn()} showUpcoming={false} onShowUpcoming={vi.fn()} />
    );
  }
  render(<Window>{() => <Toolbar />}</Window>);
  fireEvent.click(screen.getByRole("button", { name: /Filters/ }));
  const min = await screen.findByLabelText("Minimum amount, amount hidden");
  expect((min as HTMLInputElement).value).toBe("•••");
  expectNoFigures();
  fireEvent.click(min);
  await waitFor(() => expect((screen.getByLabelText("Minimum amount") as HTMLInputElement).value).toBe("86.17"));
  // The other bound, and the chips, stay masked.
  expect(screen.getByLabelText("Maximum amount, amount hidden")).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/7,341\.29|86\.17/);
});

// A bank file of two lines: one that reads, and one whose amount needs a look, with the engine's
// reason quoting the file's figure.
const scope = { session: "s1", budget: "b", account: "checking", file: "file-s1" };
const session: BankSession = {
  scope, revision: 0, structure: { format: "csv", dateOrder: { order: "ymd", confirmed: false }, flipSigns: false },
  edits: { cells: {}, fields: {}, include: [] }, versions: {},
} as BankSession;
const line = (id: string, cells: string[], status: StatementLine["status"], more: Partial<StatementLine> = {}): StatementLine =>
  ({ id, version: 0, cells, fields: { date: cells[0], payee: cells[1], memo: "", amount: cells[2] }, status, ...more }) as StatementLine;
const lines = [
  line("0", ["2026-10-01", "Bakery", "-86.17"], { kind: "ready" }),
  line("30", ["2026-10-02", "Grocer", "7,341.29 SAR"], { kind: "attention", field: "amount", column: 2, reason: "Invalid amount: 7,341.29 SAR" },
    { original: ["2026-10-02", "Grocer", "7,341.29 SAR"] }),
];
const statement = (s: BankSession): Statement => ({
  scope: s.scope, revision: s.revision, structure: s.structure, format: "csv", headers: ["Date", "Payee", "Amount"],
  columns: { date: "Date", payee: "Payee", amount: "Amount" }, headerLine: 0, order: "ymd", lines,
  counts: { ready: 1, attention: 1, leftOut: {} }, remember: { dateFormat: "ymd", dateConfirmed: false, flipSigns: false },
}) as Statement;

it("masks a bank file's amounts, the reason that quotes one and the editor's amount cell, until chosen", async () => {
  api.bankSession.mockResolvedValue(session);
  api.bankStatement.mockImplementation(async (_b: Budget, _a: string, _c: string, s: BankSession) => statement(s));
  api.bankStatementPreview.mockImplementation(async (_b: Budget, _a: string, _c: string, s: BankSession) => ({ statement: statement(s), rows: [], lines: [] }));
  hideAmounts(true);
  function Page() {
    const [state, setState] = useState<ImportState>({ account: "checking" });
    return (
      <ToastProvider>
        <ImportPage budget={demoBudget()} budgetId="b" state={state} onState={(next) => setState((was) => (typeof next === "function" ? next(was) : next))}
          transform={async () => {}} onImported={vi.fn()} onCancel={vi.fn()} />
      </ToastProvider>
    );
  }
  render(<Window>{() => <Page />}</Window>);
  const file = new File(["Date,Payee,Amount\n2026-10-01,Bakery,-86.17\n"], "october.csv", { type: "text/csv" });
  fireEvent.change(screen.getByLabelText("Bank file"), { target: { files: [file] } });
  const fix = await screen.findByRole("button", { name: "Fix line 30" });
  // The file's words stay; its figures, and a reason quoting one, don't.
  expect(screen.getAllByText("Grocer").length).toBeGreaterThan(0);
  expect(fix.getAttribute("title")).toBe("Reason hidden while amounts are hidden");
  expectNoFigures();
  fireEvent.click(fix);
  const cell = await screen.findByLabelText("Amount of line 30, amount hidden");
  expect(screen.getByLabelText("Payee of line 30")).toHaveProperty("value", "Grocer");
  expectNoFigures();
  // Chosen, the cell shows the file's text to fix.
  fireEvent.click(cell);
  await waitFor(() => expect((screen.getByLabelText("Amount of line 30") as HTMLInputElement).value).toBe("7,341.29 SAR"));
  hideAmounts(false);
  await waitFor(() => expect(screen.getAllByText(/Invalid amount: 7,341\.29 SAR/).length).toBeGreaterThan(0));
});

it("masks the review of what's imported: amounts, refunds, a lender's charge and a match's own figure", async () => {
  hideAmounts(true);
  const budget = demoBudget();
  const kept = spent("t-near", "Bank of Pat", -SMALL);
  budget.transactions = [...budget.transactions, kept];
  const rows: BankRow[] = [
    { id: "bank:1", date: "2026-10-03", payee: "Grocery store", memo: "Card 4417", amount: -BIG, duplicate: false, candidates: [] },
    { id: "bank:2", date: "2026-10-04", payee: "Grocery store", memo: "", amount: SMALL, duplicate: false, candidates: [],
      refundOf: { id: "t1", date: "2026-10-01", payee: "Grocery store", amount: -BIG, purchases: 1 } },
    { id: "bank:3", date: "2026-10-05", payee: "Lender", memo: "", amount: -BIG, duplicate: false, candidates: [],
      statementCharge: { dueDate: "2026-10-20", interest: SMALL, fees: 0, escrow: 0, replaces: ["est"], estimated: SMALL } },
    { id: "bank:4", date: "2026-10-06", payee: "Bank of Pat", memo: "", amount: -8600, near: 8600, duplicate: false, candidates: ["t-near"], suggestedMatchId: "t-near" },
  ] as BankRow[];
  render(<Window>{() => <ImportReview budget={budget} rows={rows} busy={false} icon={null} onCancel={() => {}} onImport={vi.fn()} />}</Window>);
  // The bank's words stay visible.
  expect(screen.getByText("Card 4417")).toBeTruthy();
  expect(screen.getAllByText(/Refund of Grocery store · ••• on/).length).toBeGreaterThan(0);
  fireEvent.click(screen.getByRole("combobox", { name: "Import action 4" }));
  await screen.findAllByRole("option", { name: /Match:/ });
  expectNoFigures();
  hideAmounts(false);
  expectFigure(BIG);
  expectFigure(SMALL);
});

it("masks a payee's total and its transactions, its name kept", async () => {
  hideAmounts(true);
  const budget = demoBudget();
  budget.transactions = [spent("p1", "Corner shop", -BIG), spent("p2", "Corner shop", -SMALL)];
  function Harness() {
    const [b, setB] = useState(budget);
    return <Payees budget={b} edit={() => {}} transform={standInTransform(() => b, setB)} undo={() => {}} />;
  }
  render(
    <ToastProvider>
      <Window>{() => <Harness />}</Window>
    </ToastProvider>,
  );
  fireEvent.click(await screen.findByRole("option", { name: /Corner shop/ }));
  const detail = await screen.findByRole("region", { name: "Payee Corner shop" });
  expect(within(detail).getByRole("heading", { name: "Corner shop" })).toBeTruthy();
  expect(detail.textContent).toContain("•••");
  expectNoFigures();
  hideAmounts(false);
  expectFigure(BIG, detail);
});
