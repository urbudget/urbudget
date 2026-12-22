/**
 * The desktop register on the shared matcher (Search UrBudget, Request 57): rows and lines are the
 * matcher's answer (here its stand-in, checked against shared/fixtures/search-register.json), and
 * search's handoffs (registerHandoff.ts) open on it. Checks S01 and S02.
 */
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useState } from "react";
import fixture from "../../shared/fixtures/search-register.json";
// The engine's reads, as without Tauri, unless a test answers one (the money-back marks).
vi.mock("./bridge", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./bridge")>();
  return { ...actual, api: { ...actual.api, engineRead: vi.fn(actual.api.engineRead) } };
});
import { api } from "./bridge";
import { marksOf } from "./reimbursements.fixture";
import { Register, type RegisterFilter } from "./Register";
import { ToastProvider } from "./ui";
import { registerHandoff } from "./registerHandoff";
import { standInRegisterReads } from "./registerReads";
import { registerStandIn } from "./testEngine";
import type { ViewScope } from "./savedViews";
import type { Budget } from "./types";

const sample = () => structuredClone(fixture.budget) as unknown as Budget;
const scope: ViewScope = { profile: "local", budget: "register-match" };

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${fixture.today}T12:00:00`) });
  localStorage.clear();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function setup(accountId: string, initialFilter?: RegisterFilter, b: Budget = sample()) {
  let change: (b: Budget) => void = () => {};
  function Harness() {
    const [budget, setBudget] = useState(b);
    change = setBudget;
    return (
      <Register budget={budget} accountId={accountId} initialFilter={initialFilter} edit={() => {}} transform={async () => {}} onEdit={() => {}} views={scope} />
    );
  }
  render(
    <ToastProvider>
      <Harness />
    </ToastProvider>,
  );
  return { change: (next: Budget) => act(() => change(next)) };
}
const dataRows = () => screen.getAllByRole("row").filter((r) => r.hasAttribute("aria-selected"));
const memos = () => dataRows().map((r) => r.querySelector("[data-field=Memo]")?.textContent ?? "");
const count = () => document.querySelector(".register-toolbar .count")!.textContent;
const search = (text: string) => fireEvent.change(screen.getByRole("combobox", { name: "Search transactions" }), { target: { value: text } });

it("S02: Savings lists one transaction as two receiving rows, and Reserve finds only its leg", () => {
  setup("savings");
  expect(memos()).toEqual(expect.arrayContaining(["Vault", "Reserve"]));
  expect(dataRows()).toHaveLength(2);
  expect(count()).toBe("1 transaction · 2 receiving rows");
  search("Reserve");
  expect(memos()).toEqual(["Reserve"]);
  expect(count()).toBe("1 transaction · 1 receiving row");
  // The 30 leg's own side: money in of 30.
  expect(dataRows()[0].querySelector("[data-field=Inflow]")?.textContent).toMatch(/30/);
  search("Vault");
  expect(memos()).toEqual(["Vault"]);
});

it("S01: the README's words, in any order and either case, find the same receipts", () => {
  setup("all");
  search("maple market");
  const first = dataRows().map((r) => r.id);
  search("Market Maple");
  expect(dataRows().map((r) => r.id)).toEqual(first);
  expect(first.length).toBe(
    fixture.cases.find((c) => c.query.text === "Market Maple" && !c.account)!.expect.count,
  );
});

it("Request 57: the money-back words find the rows whose pills say them", async () => {
  const { api: real } = await vi.importActual<typeof import("./bridge")>("./bridge");
  vi.mocked(api.engineRead).mockImplementation(((b: Budget, method: string, ...rest: unknown[]) =>
    method === "reimbursements" ? Promise.resolve(marksOf("searchRegister")) : (real.engineRead as (...a: unknown[]) => unknown)(b, method, ...rest)) as never);
  setup("wallet");
  const pills = () => dataRows().map((r) => [r.id.replace(/^reg-/, ""), r.querySelector(".reimburse-pill .pill-long")?.textContent ?? ""]);
  await waitFor(() => expect(document.querySelector(".reimburse-pill")).toBeTruthy());
  search("Reimbursed");
  // Paid back in full, and in part.
  expect(pills().sort()).toEqual([["dinner", "Reimbursed"], ["hotel", expect.stringMatching(/40\.00.* reimbursed/)]]);
  search("Reimbursement");
  expect(pills()).toEqual([["payback", "Reimbursement"]]);
  search("reimb");
  expect(dataRows()).toHaveLength(3);
  search("bistro reimbursed");
  expect(pills()).toEqual([["dinner", "Reimbursed"]]);
});

it("opens on search's transaction without selecting it, with the matched line open", () => {
  const { filter } = registerHandoff({ kind: "focus", args: { accountId: "checking", transactionId: "legs", lineKeys: ["legs:1"] } });
  setup("checking", filter);
  const row = dataRows().find((r) => r.id === "reg-legs")!;
  expect(row.className).toContain("inspected");
  expect(dataRows().every((r) => r.getAttribute("aria-selected") === "false")).toBe(true);
  // Its lines are open, the matched one marked.
  const lines = screen.getAllByRole("row").filter((r) => r.className.includes("split-line"));
  expect(lines).toHaveLength(2);
  expect(lines.map((l) => l.className.includes("matched"))).toEqual([false, true]);
  expect(screen.queryByRole("toolbar", { name: "Selected transactions" })).toBeNull();
});

it("says so when search's transaction is no longer in the register", () => {
  const { filter } = registerHandoff({ kind: "focus", args: { accountId: "checking", transactionId: "gone" } });
  setup("checking", filter);
  expect(screen.getByRole("status").textContent).toBe("This transaction is no longer in this register.");
});

it("search's temporary view: its ids win, chips narrow within them, and no ids is an empty view", () => {
  const all = fixture.budget.transactions.map((t) => t.id);
  const { filter } = registerHandoff({ kind: "query", args: { transactionIds: ["legs", all.find((id) => id !== "legs")!] } });
  setup("all", filter);
  expect(dataRows().map((r) => r.id.replace(/^reg-/, "").split(":")[0]).sort()).toEqual(["legs", all.find((id) => id !== "legs")!].sort());
  expect(screen.getByRole("button", { name: "Remove search results" })).toBeTruthy();
  cleanup();

  const narrowed = registerHandoff({ kind: "query", args: { transactionIds: all, filters: [{ kind: "transfer" }] } });
  setup("all", narrowed.filter);
  expect(dataRows().map((r) => r.id)).toEqual(["reg-legs"]);
  cleanup();

  const empty = registerHandoff({ kind: "query", args: { transactionIds: [] } });
  setup("all", empty.filter);
  expect(screen.queryAllByRole("row").filter((r) => r.hasAttribute("aria-selected"))).toHaveLength(0);
  expect(screen.getByText("No transactions match these filters.")).toBeTruthy();
});

it("won't save search's list of transactions as a view, and says why", async () => {
  const { filter } = registerHandoff({ kind: "query", args: { transactionIds: ["legs"] } });
  setup("all", filter);
  fireEvent.click(screen.getByRole("button", { name: "Views" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Save view…" }));
  expect(await screen.findByText("A view keeps filters, not a list of transactions from search.")).toBeTruthy();
  expect(screen.queryByRole("dialog")).toBeNull();
  // Taking the list away lets the filters be saved again.
  fireEvent.click(screen.getByRole("button", { name: "Remove search results" }));
  expect(screen.queryByRole("button", { name: "Remove search results" })).toBeNull();
});

it("after an edit, keeps the rows, holds the count, export and bulk actions until the matches are read again", async () => {
  const reads = registerStandIn({ later: true });
  standInRegisterReads(reads);
  const { change } = setup("all", undefined);
  search("Market Maple");
  // The first matches are on their way: no row is shown as one yet.
  expect(document.querySelector(".register-toolbar .count")!.getAttribute("aria-busy")).toBe("true");
  await waitFor(() => expect(document.querySelector(".register-toolbar .count")!.getAttribute("aria-busy")).toBeNull());
  const rows = dataRows().map((r) => r.id);
  expect(rows.length).toBeGreaterThan(0);
  // Select one, then an edit elsewhere changes the budget: the matches are stale until read again.
  fireEvent.click(within(dataRows()[0]).getByRole("checkbox"));
  expect(screen.getByRole("toolbar", { name: "Selected transactions" })).toBeTruthy();
  let release: () => void = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  const prepare = reads.prepare;
  reads.prepare = async (b, signal) => (await held, prepare(b, signal));
  const next = sample();
  next.transactions = next.transactions.map((t) => (t.id === "legs" ? { ...t, memo: "Edited" } : t));
  change(next);
  expect(dataRows().map((r) => r.id)).toEqual(rows);
  expect(document.querySelector(".register-toolbar .count")!.getAttribute("aria-busy")).toBe("true");
  // The selection is kept; its bulk actions (and their totals) wait.
  expect(dataRows()[0].getAttribute("aria-selected")).toBe("true");
  await waitFor(() => expect(screen.queryByRole("toolbar", { name: "Selected transactions" })).toBeNull());
  expect((screen.getByTitle("Save these transactions as a CSV file") as HTMLButtonElement).disabled).toBe(true);
  release();
  await waitFor(() => expect(document.querySelector(".register-toolbar .count")!.getAttribute("aria-busy")).toBeNull());
  expect((screen.getByTitle("Save these transactions as a CSV file") as HTMLButtonElement).disabled).toBe(false);
  expect(screen.getByRole("toolbar", { name: "Selected transactions" })).toBeTruthy();
});

// S01 in the desktop register itself: the README's ten examples and the bounds at 72.40, typed
// into the search field (a chip for the Groceries filter), counted as receipts on screen.
const shown = () => new Set(dataRows().map((r) => r.id.replace(/^reg-/, "").split(":")[0]));
for (const c of fixture.cases.filter((c) => c.check?.includes("README") || /^[<>≥≤]=?72\.40$/.test(c.query.text)))
  it(`S01 in the register: ${c.name}`, () => {
    const chip = c.query.terms.find((t) => t.field === "category") as { id: string } | undefined;
    setup(c.account || "all", chip ? { category: chip.id } : undefined);
    if (c.query.text) search(c.query.text);
    if (c.expect.count === 0) expect(screen.getByText("No transactions match these filters.")).toBeTruthy();
    else expect([...shown()].sort()).toEqual(c.expect.hits.map((h) => h.id).sort());
    expect(dataRows().filter((r) => r.id.includes(":part:"))).toHaveLength(c.expect.receivingRows);
  });

it("S01: apples marks the grocery line only; 72.40 matches the receipt as a whole, no line singled out", () => {
  setup("all");
  const marked = () => screen.getAllByRole("row").filter((r) => r.className.includes("split-line")).map((r) => r.className.includes("matched"));
  search("apples");
  fireEvent.click(within(dataRows()[0]).getByRole("button", { name: /split|lines/i }));
  expect(marked()).toEqual([true, false]);
  // Both lines contribute (the fixture's hit lists mixed:0 and mixed:1): the receipt is listed,
  // and the lines are marked only when some of them matched on their own.
  search("72.40");
  expect(shown()).toEqual(new Set(["mixed"]));
  expect(marked()).toEqual([false, false]);
});
