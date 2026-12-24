import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

// A report's lines are the engine's (reports.rs `drill`).
vi.mock("./bridge", async () => ({ api: {}, engineRead: (await import("./testEngine")).engineApi.engineRead }));
import { demoBudget } from "./demo.fixture";
import { byAdded } from "./order";
import { Register, registerData, registerEntries } from "./Register";
import { TransactionsDialog } from "./reports/TransactionsDialog";
import { TransactionEditor } from "./TransactionRow";
import { ToastProvider } from "./ui";
import type { Budget, Transaction } from "./types";

afterEach(cleanup);

/** A grocery purchase in checking, added at `createdAt` (none: from before the app kept it). */
const purchase = (payee: string, amount: number, createdAt?: string, date = "2026-10-15"): Transaction => ({
  id: payee,
  date,
  accountId: "checking",
  payee,
  memo: "",
  amount,
  status: "cleared",
  splits: [{ categoryId: "groceries", amount }],
  transferAccountId: null,
  transferStatus: null,
  ...(createdAt ? { createdAt } : {}),
});
const budgetWith = (transactions: Transaction[]): Budget => ({ ...demoBudget(), transactions, schedules: [] });
// Saved in this order: the one added second comes first.
const sameDay = () =>
  budgetWith([
    purchase("Added second", -3000, "2026-10-15T09:00:00.200Z"),
    purchase("Added first", -2000, "2026-10-15T09:00:00.100Z"),
    purchase("Day before", -1000, "2026-10-19T08:00:00.000Z", "2026-10-14"),
  ]);
const payees = () =>
  screen
    .getAllByRole("row")
    .filter((r) => r.hasAttribute("aria-selected"))
    .map((r) => r.querySelector("[data-field=Payee]")?.textContent);

it("reuses the register on a tab switch and invalidates balances and edited rows independently", () => {
  const b = sameDay();
  const first = registerData(b, "checking");
  const renamed = { ...b, accounts: b.accounts.map((a) => ({ ...a, name: "New name" })) };
  expect(registerData(renamed, "checking").entries).toBe(first.entries);
  const changed = { ...b, accounts: b.accounts.map((a) => ({ ...a, openingBalance: a.openingBalance + 500 })) };
  const next = registerData(changed, "checking");
  expect(next.existing).toBe(first.existing);
  expect(next.entries[0].balance).toBe(first.entries[0].balance + 500);
  const edited = { ...b, transactions: b.transactions.map((t) => ({ ...t, memo: "Updated" })) };
  const current = registerData(edited, "checking");
  expect(current.entries[0].t.memo).toBe("Updated");
  expect(current.existing.get(current.entries[0].t.id)?.memo).toBe("Updated");
  expect(first.entries[0].t.memo).toBe("");
});

it("shows the transaction added second above the first on their date, and below it oldest first", () => {
  const b = sameDay();
  const rows = registerEntries(b, "checking");
  expect(rows.map((r) => r.t.payee)).toEqual(["Added second", "Added first", "Day before"]);
  // The running balance adds up from the oldest: each is the one below it plus the row's amount.
  const opening = b.accounts.find((a) => a.id === "checking")!.openingBalance;
  expect(rows.map((r) => r.balance)).toEqual([opening - 6000, opening - 3000, opening - 1000]);

  render(
    <ToastProvider>
      <Register budget={b} accountId="checking" edit={() => {}} transform={async () => {}} onEdit={() => {}} />
    </ToastProvider>,
  );
  expect(payees()).toEqual(["Added second", "Added first", "Day before"]);
  fireEvent.click(screen.getByRole("button", { name: "Date" }));
  expect(payees()).toEqual(["Day before", "Added first", "Added second"]);
});

it("keeps transactions without a time in the order they always had, older than ones with one", () => {
  // Saved b then a: before the app kept a time, the register ordered a day by id, and still does.
  const b = budgetWith([purchase("Stamped", -500, "2026-10-15T08:00:00.000Z"), purchase("Old b", -100), purchase("Old a", -200)]);
  expect(registerEntries(b, "checking").map((r) => r.t.payee)).toEqual(["Stamped", "Old b", "Old a"]);
  expect(byAdded({ id: "z", date: "2026-10-15" }, { id: "a", date: "2026-10-15", createdAt: "2000-01-01T00:00:00.000Z" })).toBe(-1);
  expect(byAdded({ id: "a", date: "2026-10-16" }, { id: "z", date: "2026-10-15", createdAt: "2030-01-01T00:00:00.000Z" })).toBe(1);
  // Added at the same moment: the order they're saved in.
  const at = { date: "2026-10-15", createdAt: "2026-10-15T08:00:00.000Z" };
  expect(byAdded({ id: "z", ...at }, { id: "a", ...at })).toBe(0);
});

// A report's lines come in the register's order from the engine (reports.rs `drill`).
it("lists a report's transactions like the register", async () => {
  const b = sameDay();
  render(<ToastProvider><TransactionsDialog budget={b} title="Groceries" query={{ from: "2026-10-01", to: "2026-10-31", categoryIds: new Set(["groceries"]) }}
    onClose={() => {}} onOpenRegister={() => {}} /></ToastProvider>);
  const table = await screen.findByRole("table", { name: "Groceries transactions" });
  const rows = [...table.querySelectorAll("[role=row]")].map((r) => r.textContent ?? "");
  expect(rows.map((r) => ["Added second", "Added first", "Day before"].find((p) => r.includes(p)))).toEqual(["Added second", "Added first", "Day before"]);
});

it("keeps when a transaction was added when the row editor saves an edit", async () => {
  const b = sameDay();
  const onSave = vi.fn(async (_t: Transaction) => {});
  render(
    <TransactionEditor budget={b} accountId="checking" initial={b.transactions[1]} onSave={onSave} onCancel={() => {}} onMore={() => {}} />,
  );
  fireEvent.change(screen.getByLabelText("Memo"), { target: { value: "Edited" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onSave).toHaveBeenCalled());
  expect(onSave.mock.calls[0][0]).toMatchObject({ memo: "Edited", createdAt: "2026-10-15T09:00:00.100Z" });
});

it("sorts same-day untimed IDs in the engine's order on every locale", () => {
  const rows = ["a", "Z", "😀", "\ue000"].map((id) => ({ id, date: "2026-12-22" }));
  expect(rows.sort(byAdded).map((row) => row.id)).toEqual(["Z", "a", "\ue000", "😀"]);
});
