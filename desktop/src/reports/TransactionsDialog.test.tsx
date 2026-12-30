import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", async (importOriginal) => ({ ...(await importOriginal<typeof import("../bridge")>()), engineRead: read }));
import { demoBudget } from "../demo.fixture";
import { configureFormat } from "../format";
import type { Budget, Transaction } from "../types";
import { detailsRequest, TransactionsDialog, type Contribution } from "./TransactionsDialog";

// Which lines make a figure, spending's or income's, and what they add up to are the engine's
// (reports.rs `details_of` and `drill`, tested there); the desktop asks for them and lists them.
const tx = (t: Partial<Transaction> & Pick<Transaction, "id" | "date" | "accountId" | "amount">): Transaction => ({
  payee: "",
  memo: "",
  status: "cleared",
  splits: [{ categoryId: null, amount: t.amount }],
  transferAccountId: null,
  transferStatus: null,
  ...t,
});

function budget(): Budget {
  const b = demoBudget();
  b.accounts.push({ id: "invest", name: "Brokerage", kind: "tracking", openingBalance: 0, archived: false });
  b.subcategories = [{ id: "sc-coffee", categoryId: "groceries", name: "Coffee", archived: false }];
  b.transactions = [
    tx({ id: "a", date: "2026-10-03", accountId: "checking", payee: "Lulu", amount: -3000, splits: [{ categoryId: "groceries", amount: -3000 }] }),
    tx({ id: "b", date: "2026-10-09", accountId: "credit", payee: "Lulu", amount: -1500, splits: [
      { categoryId: "groceries", amount: -1000 }, { categoryId: "groceries", amount: -500, subcategoryId: "sc-coffee" },
    ] }),
    tx({ id: "c", date: "2026-10-12", accountId: "checking", payee: "Lulu", amount: 500, splits: [{ categoryId: "groceries", amount: 500 }] }),
    // Income to Ready to Assign.
    tx({ id: "e", date: "2026-10-01", accountId: "checking", payee: "Employer", amount: 900000 }),
    // A categorized move to a tracking account is spending, signed from the budget side.
    tx({ id: "g", date: "2026-10-06", accountId: "invest", payee: "", amount: 4000, transferAccountId: "checking", splits: [{ categoryId: "groceries", amount: 4000 }] }),
    tx({ id: "h", date: "2026-10-07", accountId: "checking", payee: "Corner shop", amount: -800 }),
  ];
  return b;
}
const october = { from: "2026-10-01", to: "2026-10-31" };
/** The engine's lines, as `reportDrill` lists them: spending positive, refunds negative. */
const line = (transactionId: string, date: string, accountId: string, categoryId: string, amount: number, index = 0, more: Partial<Contribution> = {}): Contribution => ({
  transactionId, date, accountId, categoryId, payee: "Lulu", memo: "", amount, lineKey: `${transactionId}:${index}`, ...more,
});

beforeEach(() => {
  configureFormat({ currency: "USD" });
  read.mockReset();
});
afterEach(cleanup);

it("asks the engine for an income source's, a payee's, a day's or a category's lines, in the figure's months and filters", () => {
  // Income is the source's, whatever categories are chosen.
  expect(detailsRequest({ ...october, payee: "Employer", income: true, accountIds: new Set(["checking"]) })).toEqual({
    from: "2026-10", to: "2026-10", accountIds: ["checking"], categoryIds: [], dimension: "income", key: "Employer",
  });
  expect(detailsRequest({ ...october, income: true })).toBeNull();
  expect(detailsRequest({ ...october, payee: "Lulu", accountIds: new Set(["credit"]), categoryIds: new Set(["groceries", "rent"]) })).toEqual({
    from: "2026-10", to: "2026-10", accountIds: ["credit"], categoryIds: ["groceries", "rent"], dimension: "payee", key: "Lulu",
  });
  expect(detailsRequest({ from: "2026-10-06", to: "2026-10-06" })).toEqual({
    from: "2026-10", to: "2026-10", accountIds: [], categoryIds: [], dimension: "day", key: "2026-10-06",
  });
  expect(detailsRequest({ from: "2026-08-01", to: "2026-10-31", categoryIds: new Set(["groceries"]), subcategory: { mode: "id", id: "sc-coffee" } })).toEqual({
    from: "2026-08", to: "2026-10", accountIds: [], categoryIds: [], dimension: "category", key: "groceries", subcategory: { mode: "id", id: "sc-coffee" },
  });
  // The register's own months, wider than the figure's.
  expect(detailsRequest({ ...october, payee: "" }, { from: "2026-01", to: "2026-12" })).toMatchObject({ from: "2026-01", to: "2026-12", key: "" });
  // Nothing can match: no category chosen, a child without its one category, several categories over a range.
  expect(detailsRequest({ ...october, payee: "Lulu", categoryIds: new Set() })).toBeNull();
  expect(detailsRequest({ ...october, payee: "Lulu", subcategory: { mode: "none" } })).toBeNull();
  expect(detailsRequest({ ...october, categoryIds: new Set(["groceries", "rent"]) })).toBeNull();
});

it("lists the engine's lines newest first, signed from the budget's side, with their total, count and average", async () => {
  // Five transactions, newest first as the engine lists them: b's two lines are one.
  read.mockResolvedValue({ items: [
    line("c", "2026-10-12", "checking", "groceries", -500),
    line("b", "2026-10-09", "credit", "groceries", 500, 1, { subcategoryId: "sc-coffee" }),
    line("b", "2026-10-09", "credit", "groceries", 1000),
    line("h", "2026-10-07", "checking", "__uncategorized", 800, 0, { payee: "Corner shop" }),
    line("g", "2026-10-06", "checking", "groceries", -4000, 0, { payee: "" }),
    line("a", "2026-10-03", "checking", "groceries", 3000),
  ], total: 800, transactionCount: 5, average: 160 });
  const b = budget();
  render(<TransactionsDialog budget={b} title="Lulu" query={{ ...october, payee: "Lulu" }} onClose={vi.fn()} onOpenRegister={vi.fn()} />);
  const list = await screen.findByRole("table", { name: "Lulu transactions" });
  expect(read).toHaveBeenCalledWith(b, "reportDrill", detailsRequest({ ...october, payee: "Lulu" }), expect.any(AbortSignal));
  const rows = [...list.querySelectorAll("[role=row]")].map((row) => row.textContent);
  expect(rows).toHaveLength(6);
  expect(rows[0]).toContain("$5.00");
  // A move across the budget's edge is named for the account on the other side.
  expect(rows[4]).toContain("Transfer: Brokerage");
  expect(rows[4]).toContain("$40.00");
  expect(rows[3]).toContain("Needs a category");
  expect(rows.some((r) => /Groceries\W*›\W*Coffee/.test(r ?? ""))).toBe(true);
  const figure = (label: string) => screen.getByText(label).parentElement?.querySelector("dd")?.textContent;
  expect(figure("Spent")).toBe("$8.00");
  expect(figure("Transactions")).toBe("5");
  expect(figure("Average")).toBe("$1.60");
});

it("shows no figures until the engine's lines are in, and says so when they can't be read", async () => {
  read.mockRejectedValue(new Error("The report couldn't be read."));
  render(<TransactionsDialog budget={budget()} title="Lulu" query={{ ...october, payee: "Lulu" }} onClose={vi.fn()} onOpenRegister={vi.fn()} />);
  // It opens with its figures, or once it's plain they'll take a while: not empty, to grow.
  expect(screen.queryByRole("dialog")).toBeNull();
  expect((await screen.findByRole("alert")).textContent).toContain("The report couldn't be read.");
  expect(screen.getByText("Spent").parentElement?.querySelector("dd")?.textContent).toBe("—");
  expect(screen.queryByText("No transactions.")).toBeNull();
  read.mockResolvedValue({ items: [], total: 0, transactionCount: 0, average: null });
  screen.getByRole("button", { name: "Try again" }).click();
  expect(await screen.findByText("No transactions.")).toBeTruthy();
});

it("lists an income source's lines as the engine does, as money in to Unassigned", async () => {
  read.mockResolvedValue({ items: [line("e", "2026-10-01", "checking", "", 900000, 0, { payee: "Employer" })], total: 900000, transactionCount: 1, average: 900000 });
  const b = budget();
  render(<TransactionsDialog budget={b} title="Employer" query={{ ...october, payee: "Employer", income: true }} onClose={vi.fn()} onOpenRegister={vi.fn()} />);
  const list = await screen.findByRole("table", { name: "Employer transactions" });
  expect(read).toHaveBeenCalledWith(b, "reportDrill", {
    from: "2026-10", to: "2026-10", accountIds: [], categoryIds: [], dimension: "income", key: "Employer",
  }, expect.any(AbortSignal));
  const row = list.querySelector("[role=row]")?.textContent;
  expect(row).toContain("Unassigned");
  expect(row).toContain("$9,000.00");
  expect(row).not.toContain("-$9,000.00");
  await waitFor(() => expect(screen.getByText("Received").parentElement?.querySelector("dd")?.textContent).toBe("$9,000.00"));
  expect(screen.getByText("Average").parentElement?.querySelector("dd")?.textContent).toBe("$9,000.00");
});
