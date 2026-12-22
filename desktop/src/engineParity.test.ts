// The desktop's synchronous copies of four engine rules, checked against the engine itself on the
// same inputs (testEngine.ts asks crates/urbudget-core's `test_engine`). The window keeps these
// copies because it reads them as it renders; the phones read the engine's answers, so they must
// never drift apart:
// - date presets: `rangeFor` (ui/DatePickers.tsx) against `date_presets` (search::query::presets);
// - saved-view problems: `problemsOf` and `withoutProblems` (savedViews.ts) against
//   `saved_view_problems` (search::views), with the desktop's slots: none, as it shows every chip;
// - the reports' account filter groups: `reportGroupOf` (accounts.ts) against `accountView`'s
//   `reportGroup` (accounts.rs `report_group`);
// - lines that need a category: `uncategorizedTest` (uncategorized.ts) against `needsCategory`
//   (attention.rs), on the saved transactions dated through `asOfDate`, the lines the engine covers.
import { describe, expect, it } from "vitest";
import accountsFixture from "../../shared/fixtures/accounts.json";
import needsFixture from "../../shared/fixtures/needs-category.json";
import { reportGroupOf } from "./accounts";
import { decode, problemsOf, withoutProblems, type SavedView } from "./savedViews";
import { engineRead } from "./testEngine";
import type { Account, Budget, Split, Transaction } from "./types";
import { uncategorizedTest } from "./uncategorized";
import { presetLabels, rangeFor, type RangePreset } from "./ui/DatePickers";

/** A runtime read that needs no budget. */
const ask = <T>(method: string, params: Record<string, unknown>) => engineRead<T>(undefined as unknown as Budget, method, params);

describe("date presets", () => {
  type Preset = { preset: RangePreset; from: string | null; to: string | null; fromMonth: string | null; toMonth: string | null };
  // Month ends, a leap day, the year's ends, and ordinary days.
  const days = ["2026-01-31", "2026-02-28", "2026-03-31", "2026-05-31", "2026-07-15", "2026-12-21", "2026-12-31", "2027-01-01", "2028-02-29", "2028-03-01"];

  it.each(days)("on %s, every preset covers the engine's days and months", async (day) => {
    const { presets } = await ask<{ presets: Preset[] }>("date_presets", { today: day });
    // One list, in one order: the pickers' presets are the engine's.
    expect(presets.map((p) => p.preset)).toEqual(Object.keys(presetLabels));
    const [y, m, d] = day.split("-").map(Number);
    const today = new Date(y, m - 1, d);
    const open = (v: string) => v || null;
    for (const p of presets) {
      if (p.preset === "custom") continue;
      const days = rangeFor(p.preset, "day", today);
      expect({ preset: p.preset, from: open(days.from), to: open(days.to) }).toEqual({ preset: p.preset, from: p.from, to: p.to });
      const months = rangeFor(p.preset, "month", today);
      // All dates, by month, is a report's: from its first month with anything through this month.
      const to = p.preset === "all" ? presets[0].toMonth : p.toMonth;
      expect({ preset: p.preset, from: open(months.from), to: open(months.to) }).toEqual({ preset: p.preset, from: p.fromMonth, to });
    }
  });
});

describe("saved-view problems", () => {
  const budget = {
    schemaVersion: 3,
    name: "Views",
    currency: "USD",
    accounts: [
      { id: "checking", name: "Checking", kind: "cash", archived: false, openingBalance: 0 },
      { id: "old", name: "Old", kind: "cash", archived: true, openingBalance: 0 },
    ],
    categories: [
      { id: "food", name: "Food", group: "Living", target: 0 },
      { id: "home", name: "Home", group: "Living", target: 0 },
      { id: "fun", name: "Fun", group: "Living", target: 0, hidden: true },
    ],
    transactions: [],
    assignments: [],
    subcategories: [
      { id: "sc-coffee", categoryId: "food", name: "Coffee" },
      { id: "sc-old", categoryId: "food", name: "Old", archived: true },
      { id: "sc-tools", categoryId: "home", name: "Tools" },
    ],
  } as unknown as Budget;
  const ORDER = { key: "date", desc: true };
  const view = (name: string, terms: unknown[], more: Record<string, unknown> = {}, query: Record<string, unknown> = {}) => ({
    id: name, name, schema: 2, budget: "b", account: "", query: { text: "", terms, ...query }, order: ORDER, ...more,
  });
  const food = { field: "category", value: "Food", id: "food" };
  const rta = { field: "category", value: "Unassigned", id: "__rta" };
  const views: Record<string, unknown>[] = [
    // Still there: a hidden category, an archived child, a closed account, Unassigned, no account.
    view("all still there", [
      { field: "category", value: "Fun", id: "fun" },
      { ...food, subcategory: { mode: "id", id: "sc-old" } },
      { ...food, subcategory: { mode: "none" } },
      rta,
      { field: "account", value: "No account", id: "__no_account" },
      { field: "amount", op: ">=", value: 500, scope: "split" },
      { field: "status", value: "unreconciled" },
      { field: "kind", value: "inflow" },
      { field: "payee", value: "Shop", exact: true },
      { field: "categorization", value: "needed" },
      { field: "approval", value: "needed" },
      { field: "flag", value: "red" },
      { field: "memo", value: "note" },
      { field: "text", value: "words" },
    ], { account: "old" }),
    view("custom dates", [], {}, { dates: { preset: "custom", from: "2026-11-01" } }),
    view("a preset", [], {}, { dates: { preset: "lastMonth" } }),
    // Gone, each kind, and all of them at once.
    view("account gone", [], { account: "gone" }),
    view("account chip gone", [{ field: "account", value: "Gone", id: "gone" }]),
    view("category gone", [{ field: "category", value: "Gone", id: "gone" }]),
    view("child of another", [{ ...food, subcategory: { mode: "id", id: "sc-tools" } }]),
    view("child gone", [{ ...food, subcategory: { mode: "id", id: "sc-gone" } }]),
    view("everything gone", [
      { field: "amount", op: "!=", value: 5 },
      { ...food, subcategory: { mode: "id", id: "sc-gone" } },
      { field: "category", value: "Gone", id: "gone" },
      { field: "account", value: "Gone", id: "gone" },
    ], { account: "gone" }),
    // Chips this version can't read.
    view("bad op", [{ field: "amount", op: "!=", value: 5 }]),
    view("bad amount", [{ field: "amount", op: "=", value: 1.5 }]),
    view("bad scope", [{ field: "amount", op: "=", value: 5, scope: "line" }]),
    view("null scope", [{ field: "amount", op: "=", value: 5, scope: null }]),
    view("bad kind", [{ field: "kind", value: "sideways" }]),
    view("bad status", [{ field: "status", value: "pending" }]),
    view("bad approval", [{ field: "approval", value: "yes" }]),
    view("bad categorization", [{ field: "categorization", value: "done" }]),
    view("null exact", [{ field: "payee", value: "Shop", exact: null }]),
    view("number flag", [{ field: "flag", value: 3 }]),
    view("text without value", [{ field: "text" }]),
    view("null chip", [null]),
    view("string chip", ["food"]),
    view("chip without a field", [{ value: "x" }]),
    view("blank child", [{ ...food, subcategory: { mode: "id", id: " " } }]),
    view("none with an id", [{ ...food, subcategory: { mode: "none", id: "sc-coffee" } }]),
    view("child on Unassigned", [{ ...rta, subcategory: { mode: "id", id: "sc-coffee" } }]),
    view("plain lines of Unassigned", [{ ...rta, subcategory: { mode: "none" } }]),
    view("child without a category", [{ field: "category", value: "Food", subcategory: { mode: "id", id: "sc-coffee" } }]),
    view("child with a null id", [{ field: "category", value: "Food", id: null, subcategory: { mode: "id", id: "sc-coffee" } }]),
    view("child with an empty id", [{ field: "category", value: "Food", id: "", subcategory: { mode: "none" } }]),
    view("gone category, blank child", [{ field: "category", value: "Gone", id: "gone", subcategory: { mode: "id", id: "" } }]),
    view("number category id", [{ field: "category", value: "Food", id: 5 }]),
    view("number account id", [{ field: "account", value: "Checking", id: 5 }]),
    view("number detail", [{ ...food, detail: 5 }]),
    view("null subcategory", [{ ...food, subcategory: null }]),
    // An empty id is no id; a chip without its name still reads.
    view("empty ids", [{ field: "category", value: "Food", id: "" }, { field: "account", value: "Checking", id: "" }]),
    view("no names", [{ field: "category", id: "food" }, { field: "account", id: "checking" }]),
    view("null names", [{ field: "category", value: null, id: "food" }]),
    // Views that don't read as a whole.
    view("schema 1", [], { schema: 1 }),
    view("schema 1 with a newer key", [], { schema: 1 }, { later: true }),
    view("schema as text", [], { schema: "3" }),
    view("schema 2.5", [], { schema: 2.5 }),
    view("no schema", [], { schema: undefined }),
    { id: "query not an object", name: "q", schema: 2, budget: "b", account: "", query: [], order: ORDER },
    view("text not a string", [], {}, { text: 5 }),
    view("terms not a list", [], {}, { terms: {} }),
    view("no order", [], { order: undefined }),
    view("order without desc", [], { order: { key: "date" } }),
    view("order by anything", [], { order: { key: "later", desc: false } }),
    view("account a number", [], { account: 5 }),
    view("account null", [], { account: null }),
    view("no account", [], { account: undefined }),
    view("dates not an object", [], {}, { dates: "lastMonth" }),
    view("dates null", [], {}, { dates: null }),
    view("unknown preset", [], {}, { dates: { preset: "nextMonth" } }),
    view("custom with a number", [], {}, { dates: { preset: "custom", from: 5 } }),
    view("custom with null", [], {}, { dates: { preset: "custom", to: null } }),
    view("preset with a number", [], {}, { dates: { preset: "lastMonth", from: 5 } }),
    view("preset with a day", [], {}, { dates: { preset: "lastMonth", from: "2026-01-01" } }),
    // A newer UrBudget's.
    view("schema 3", [], { schema: 3 }),
    view("a newer query key", [], {}, { later: true }),
    view("a newer dates key", [], {}, { dates: { preset: "custom", step: 2 } }),
    view("a newer chip", [{ field: "tag", value: "x" }]),
    view("a newer chip key", [{ ...food, later: true }]),
    view("a newer selector key", [{ ...food, subcategory: { mode: "id", id: "sc-coffee", later: true } }]),
  ].map((v) => JSON.parse(JSON.stringify(v)));

  const engineProblems = async (stored: unknown[]) =>
    (await engineRead<{ views: { id: string; problems: string[] }[] }>(budget, "saved_view_problems", { views: stored })).views.map((v) => v.problems);
  const decoded = (stored: unknown) => decode(stored) as SavedView;

  it("finds each view's problems as the engine does", async () => {
    const engine = await engineProblems(views);
    // Only the views they disagree on, each with both answers.
    const differ = views.flatMap((v, i) => {
      const desktop = problemsOf(decoded(v), budget);
      return JSON.stringify(desktop) === JSON.stringify(engine[i]) ? [] : [{ view: v.id, desktop, engine: engine[i] }];
    });
    expect(differ).toEqual([]);
  });

  it("repairs each view into one the engine opens as saved", async () => {
    const repairable = views.filter((v) => !problemsOf(decoded(v), budget).includes("newer"));
    const repaired = repairable.map((v) => JSON.parse(JSON.stringify(withoutProblems(decoded(v), budget))));
    expect(repaired.map((v) => [v.id, problemsOf(decoded(v), budget)])).toEqual(repaired.map((v) => [v.id, []]));
    expect((await engineProblems(repaired)).map((p, i) => [repaired[i].id, p])).toEqual(repaired.map((v) => [v.id, []]));
  });
});

describe("the reports' account filter groups", () => {
  const kinds: Account["kind"][] = ["cash", "credit", "tracking"];
  const accounts: Account[] = kinds.flatMap((kind) =>
    [true, false, undefined].flatMap((onBudget) =>
      [false, true].map((archived) => ({
        id: `${kind}-${onBudget}-${archived}`, name: `${kind} ${onBudget} ${archived}`, kind, archived, openingBalance: kind === "tracking" ? -100000 : 0,
        ...(onBudget === undefined ? {} : { onBudget }),
      })),
    ),
  );
  const own = { schemaVersion: 3, name: "Groups", currency: "USD", accounts, categories: [], transactions: [], assignments: [] } as unknown as Budget;

  it.each([
    ["every kind, in the budget or not, open or closed", own],
    ["the accounts fixture (C01)", accountsFixture.c01.budget as unknown as Budget],
    ["the accounts fixture (X20)", accountsFixture.x20.budget as unknown as Budget],
  ])("%s: each account's group is the engine's", async (_name, b) => {
    const view = await engineRead<{ accounts: { id: string; reportGroup: string }[] }>(b, "accountView");
    const engine = new Map(view.accounts.map((a) => [a.id, a.reportGroup]));
    expect(b.accounts.map((a) => [a.id, reportGroupOf(a)])).toEqual(b.accounts.map((a) => [a.id, engine.get(a.id)]));
  });
});

describe("lines that need a category", () => {
  type Needs = { transactions: { transactionId: string; lines: { ordinal: number }[] }[] };
  /** Each saved transaction dated through `asOfDate`, with the lines the rule marks. */
  const marked = (b: Budget, asOfDate: string, lines: (t: Transaction) => number[]) =>
    b.transactions.filter((t) => t.date <= asOfDate).map((t) => [t.id, lines(t)]);

  const check = async (b: Budget, asOfDate: string) => {
    const engine = await engineRead<Needs>(b, "needsCategory", { asOfDate });
    const byId = new Map(engine.transactions.map((t) => [t.transactionId, t.lines.map((l) => l.ordinal)]));
    const needs = uncategorizedTest(b, asOfDate);
    expect(marked(b, asOfDate, (t) => t.splits.flatMap((s, i) => (needs(t, s) ? [i] : []))))
      .toEqual(marked(b, asOfDate, (t) => byId.get(t.id) ?? []));
    // A transaction needs one when any of its lines does.
    expect(marked(b, asOfDate, (t) => (needs(t) ? [1] : []))).toEqual(marked(b, asOfDate, (t) => (byId.has(t.id) ? [1] : [])));
  };

  it.each(needsFixture.cases.map((c) => [c.name, c] as const))("the shared fixture: %s", async (_name, c) => {
    await check(c.budget as unknown as Budget, needsFixture.asOfDate);
  });

  const account = (id: string, kind: Account["kind"] = "cash", more: Partial<Account> = {}): Account =>
    ({ id, name: id, kind, openingBalance: 0, archived: false, ...more });
  let n = 0;
  const tx = (amount: number, splits: Partial<Split>[] = [{ categoryId: null }], more: Partial<Transaction> = {}): Transaction => ({
    id: `t${++n}`, date: "2026-10-15", accountId: "checking", payee: "Shop", memo: "", amount, status: "cleared", approved: true,
    splits: splits.map((s) => ({ categoryId: null, amount, ...s })), transferAccountId: null, transferStatus: null, ...more,
  });
  const budget = (transactions: Transaction[]): Budget => ({
    schemaVersion: 3, name: "Lines", currency: "USD",
    accounts: [account("checking"), account("savings"), account("card", "credit"), account("loan", "tracking"), account("house", "tracking"),
      account("offBudget", "cash", { onBudget: false }), account("closed", "cash", { archived: true })],
    categories: [
      { id: "food", name: "Food", group: "Everyday", target: 0 },
      { id: "ynab-none", name: "Uncategorized", group: "Internal", target: 0 },
      { id: "plain-none", name: "Uncategorized", group: "Everyday", target: 0 },
    ],
    transactions, assignments: [],
  } as Budget);

  it("the desktop's own cases: income, transfers, splits, placeholders, other dates", async () => {
    await check(budget([
      tx(-5000), tx(500000), tx(-5000, [{ categoryId: "food" }]), tx(0),
      tx(-5000, [{ categoryId: null }], { accountId: "card" }),
      tx(-5000, [{ categoryId: null }], { accountId: "closed" }),
      tx(-5000, [{ categoryId: null }], { accountId: "offBudget" }),
      tx(-5000, [{ categoryId: null }], { accountId: "house" }),
      tx(-5000, [{ categoryId: null }], { date: "2026-11-01" }),
      tx(-5000, [{ categoryId: null }], { date: "2026-10-20" }),
      tx(-5000, [{ categoryId: "ynab-none" }]), tx(-5000, [{ categoryId: "plain-none" }]),
      tx(-5000, [{ categoryId: null, unassigned: true }]),
      tx(-8000, [{ categoryId: "food", amount: -5000 }, { categoryId: null, amount: -3000 }, { categoryId: null, amount: 0 }]),
      tx(-2000, [{ categoryId: null, amount: -5000 }, { categoryId: null, amount: 3000 }]),
      tx(-5000, [{ categoryId: null }], { accountId: "card", startingBalance: true, payee: "Starting Balance" }),
    ]), "2026-10-20");
  });

  it("the desktop's own cases: moves in and out of the budget, whole and by line", async () => {
    await check(budget([
      tx(-5000, [{ categoryId: null }], { transferAccountId: "savings" }),
      tx(-5000, [{ categoryId: null }], { transferAccountId: "loan" }),
      tx(5000, [{ categoryId: null }], { transferAccountId: "loan" }),
      tx(5000, [{ categoryId: null }], { accountId: "loan", transferAccountId: "checking" }),
      tx(-5000, [{ categoryId: null }], { accountId: "loan", transferAccountId: "checking" }),
      tx(-5000, [{ categoryId: null }], { transferAccountId: "offBudget" }),
      tx(-5000, [{ categoryId: null }], { accountId: "offBudget", transferAccountId: "loan" }),
      tx(-9000, [{ categoryId: null, amount: -5000, transferAccountId: "loan" }, { categoryId: null, amount: -4000, transferAccountId: "savings" }]),
      tx(9000, [{ categoryId: null, amount: 5000, transferAccountId: "checking" }, { categoryId: null, amount: 4000, transferAccountId: "card" }], { accountId: "house" }),
    ]), "2026-10-20");
  });
});
