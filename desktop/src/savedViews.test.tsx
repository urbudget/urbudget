import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import type { Budget, Transaction } from "./types";

vi.mock("./bridge", () => ({ desktop: false, api: {} }));
import { demoBudget } from "./demo.fixture";
import { Register, type RegisterFilter } from "./Register";
import { ToastProvider } from "./ui";
import {
  forgetRemovedBudgets,
  withoutProblems,
  forgetViews,
  fnv1a64,
  loadViews,
  problemsOf,
  profileKey,
  rangeOf,
  saveView,
  stateOf,
  storageKey,
  storeViews,
  viewOf,
  type SavedView,
  type ViewScope,
} from "./savedViews";

const local: ViewScope = { profile: "local", budget: "budget-a" };
const at = (iso: string) => vi.setSystemTime(new Date(`${iso}T12:00:00`));

beforeEach(() => {
  localStorage.clear();
  vi.clearAllMocks();
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-15T12:00:00") });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const tx = (id: string, date: string, accountId: string, payee: string, amount: number, categoryId: string | null, status: Transaction["status"], transferAccountId: string | null = null): Transaction => ({
  id, date, accountId, payee, memo: "", amount, status,
  splits: [{ categoryId, amount }],
  transferAccountId,
  transferStatus: transferAccountId ? "uncleared" : null,
});
/** Synthetic: a card with December and January activity, and a payment to it from checking. */
function budget(): Budget {
  const b = demoBudget();
  b.transactions = [
    tx("dec-market", "2026-12-05", "credit", "Market", -1000, "groceries", "uncleared"),
    tx("dec-cafe", "2026-12-10", "credit", "Cafe", -500, "coffee", "reconciled"),
    tx("jan-market", "2027-01-05", "credit", "Market", -2000, "groceries", "cleared"),
    tx("jan-power", "2027-01-06", "checking", "Electric", -3000, "bills", "uncleared"),
    tx("jan-payment", "2027-01-07", "checking", "Payment", -5000, null, "cleared", "credit"),
  ];
  return b;
}

function setup(accountId: string, b: Budget = budget(), scope: ViewScope | null = local, initialFilter?: RegisterFilter) {
  const edit = vi.fn();
  const transform = vi.fn();
  const opened: { account: string; filter: RegisterFilter }[] = [];
  let show: (account: string, filter?: RegisterFilter) => void = () => {};
  function Harness() {
    const [state, setState] = useState({ accountId, initialFilter });
    show = (account, filter) => setState({ accountId: account, initialFilter: filter });
    return (
      <Register
        budget={b}
        accountId={state.accountId}
        initialFilter={state.initialFilter}
        edit={edit}
        transform={transform}
        onEdit={() => {}}
        views={scope}
        onOpenView={(account, filter) => {
          opened.push({ account, filter });
          setState({ accountId: account, initialFilter: filter });
        }}
      />
    );
  }
  const view = render(
    <ToastProvider>
      <Harness />
    </ToastProvider>,
  );
  return { edit, transform, opened, view, show: (account: string, filter?: RegisterFilter) => act(() => show(account, filter)) };
}
const flushTimers = () => act(() => new Promise((resolve) => setTimeout(resolve, 0)));
const dataRows = () => screen.getAllByRole("row").filter((r) => r.hasAttribute("aria-selected"));
const ids = () => dataRows().map((r) => r.querySelector("[data-field=Payee]")?.textContent);
const inflows = () => dataRows().map((r) => r.querySelector("[data-field=Inflow]")?.textContent ?? "");
const viewsButton = () => screen.getByRole("button", { name: /Views|Unreconciled|Fixed|By payee|Card|Renamed|Other/ });
const menu = () => {
  fireEvent.click(viewsButton());
  return within(screen.getByRole("menu", { name: "Saved views" }));
};
async function saveAs(name: string) {
  fireEvent.click(menu().getByRole("menuitem", { name: "Save view…" }));
  await flushTimers();
  const dialog = screen.getByRole("dialog", { name: "View name" });
  fireEvent.change(within(dialog).getByLabelText("View name"), { target: { value: name } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
}
function chooseThisMonthUnreconciled() {
  fireEvent.click(screen.getByRole("button", { name: /^Dates:/ }));
  fireEvent.click(screen.getByRole("option", { name: "This month" }));
  fireEvent.click(screen.getByRole("button", { name: /^Filters/ }));
  fireEvent.change(screen.getByLabelText("Cleared status"), { target: { value: "unreconciled" } });
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
}
const noBudgetWork = (edit: ReturnType<typeof vi.fn>, transform: ReturnType<typeof vi.fn>) => {
  expect(edit).not.toHaveBeenCalled();
  expect(transform).not.toHaveBeenCalled();
};

it("“Unreconciled on my card this month” saved in December opens on January in January, with the card's side of a payment", async () => {
  const { edit, transform, view } = setup("credit");
  chooseThisMonthUnreconciled();
  expect(ids()).toEqual(["Market"]);
  await saveAs("Unreconciled on my card this month");
  await flushTimers();
  const [saved] = loadViews(local);
  // The rule, never the December dates it matched.
  // Schema 2: the shared query (register-contract.md section 4).
  expect(saved).toMatchObject({ name: "Unreconciled on my card this month", budget: "budget-a", account: "credit", schema: 2 });
  expect(saved.query).toEqual({ text: "", terms: [{ field: "status", value: "unreconciled" }], dates: { preset: "thisMonth" } });
  expect(localStorage.getItem(storageKey(local))).not.toMatch(/predicates/);
  expect(JSON.stringify(saved)).not.toMatch(/2026-12|dec-market|selected/);

  // A restart in January: the view is still there, and opens on January.
  view.unmount();
  at("2027-01-15");
  setup("credit");
  expect(ids()).toHaveLength(4);
  fireEvent.click(menu().getByRole("menuitem", { name: "Unreconciled on my card this month" }));
  // The payment from checking shows from the card's side: money in, from the account it came from.
  expect(ids()).toEqual(["From: Everyday account", "Market"]);
  expect(inflows()[0]).toMatch(/50/);
  expect(screen.getByRole("button", { name: /^Dates: This month/ })).toBeTruthy();
  noBudgetWork(edit, transform);
});

it("an open relative view moves on with the month, and a fixed December range stays fixed", async () => {
  at("2026-12-31");
  setup("credit");
  chooseThisMonthUnreconciled();
  await saveAs("Card this month");
  await flushTimers();
  expect(ids()).toEqual(["Market"]);
  // Past midnight on the 1st, coming back to the window.
  at("2027-01-01");
  act(() => void window.dispatchEvent(new Event("focus")));
  expect(screen.getByRole("button", { name: /^Dates: This month/ })).toBeTruthy();
  // January's, dated ahead of today; December's is gone.
  expect(ids()).toEqual(["From: Everyday account", "Market"]);

  const fixed = viewOf(local, "Fixed December", { account: "credit", text: "", terms: [], range: { preset: "custom", from: "2026-12-01", to: "2026-12-31" }, order: { key: "date", desc: true } });
  storeViews(local, [...loadViews(local), fixed]);
  fireEvent.click(menu().getByRole("menuitem", { name: "Fixed December" }));
  expect(ids()).toEqual(["Cafe", "Market"]);
  expect(rangeOf(fixed.query.dates!, new Date(2027, 5, 1))).toEqual({ preset: "custom", from: "2026-12-01", to: "2026-12-31" });
});

it("presets are stable keys worked out again on opening; rolling months include this one and year to date matches the date picker", () => {
  const june = new Date(2027, 5, 10);
  expect(rangeOf({ preset: "last3" }, june)).toMatchObject({ from: "2027-04-01", to: "2027-06-30" });
  expect(rangeOf({ preset: "last12" }, june)).toMatchObject({ from: "2026-07-01", to: "2027-06-30" });
  expect(rangeOf({ preset: "ytd" }, june)).toMatchObject({ from: "2027-01-01", to: "2027-06-30" });
  expect(rangeOf({ preset: "lastYear" }, june)).toMatchObject({ from: "2026-01-01", to: "2026-12-31" });
  expect(rangeOf({ preset: "all" }, june)).toEqual({ preset: "all", from: "", to: "" });
  expect(rangeOf({ preset: "custom", from: "2026-12-01" }, june)).toEqual({ preset: "custom", from: "2026-12-01", to: "" });
  // Never a preset guessed from dates that happen to match one.
  const december = viewOf(local, "December", { account: "all", text: "", terms: [], range: { preset: "custom", from: "2026-12-01", to: "2026-12-31" }, order: { key: "date", desc: true } });
  expect(december.query.dates).toEqual({ preset: "custom", from: "2026-12-01", to: "2026-12-31" });
});

it("keeps the sort, and renaming the view, an account or a category follows their ids", async () => {
  const b = budget();
  const { edit, transform } = setup("all", b);
  fireEvent.click(screen.getByRole("button", { name: "Payee" }));
  await saveAs("By payee");
  await flushTimers();
  fireEvent.click(screen.getByRole("button", { name: "Date" }));
  expect(ids()[0]).not.toBe("Cafe");
  fireEvent.click(menu().getByRole("menuitem", { name: "By payee" }));
  expect(ids()).toEqual(["Cafe", "Electric", "Market", "Market", "To: Credit card"]);
  const [saved] = loadViews(local);
  expect(saved.order).toEqual({ key: "payee", desc: false });

  fireEvent.click(menu().getByRole("menuitem", { name: "Rename “By payee”…" }));
  await flushTimers();
  const dialog = screen.getByRole("dialog", { name: "View name" });
  fireEvent.change(within(dialog).getByLabelText("View name"), { target: { value: "Renamed" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Rename" }));
  expect(loadViews(local)).toEqual([{ ...saved, name: "Renamed" }]);
  // Unchanged, there's nothing to update; sorted another way, Update keeps the new order.
  expect((menu().getByRole("menuitem", { name: "Update “Renamed”" }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  fireEvent.click(screen.getByRole("button", { name: "Outflow" }));
  fireEvent.click(menu().getByRole("menuitem", { name: "Update “Renamed”" }));
  expect(loadViews(local)[0]).toMatchObject({ id: saved.id, name: "Renamed", order: { key: "outflow", desc: true } });

  // A chip names its category and account by id; their new names show, and nothing needs repair.
  const chips = viewOf(local, "Chips", { account: "all", text: "", terms: [{ field: "category", id: "groceries", value: "Groceries" }, { field: "account", id: "credit", value: "Credit card" }], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } });
  b.categories.find((c) => c.id === "groceries")!.name = "Food at home";
  b.accounts.find((a) => a.id === "credit")!.name = "Travel card";
  expect(problemsOf(chips, b)).toEqual([]);
  expect(stateOf(chips, b).terms).toEqual([{ field: "category", id: "groceries", value: "Food at home" }, { field: "account", id: "credit", value: "Travel card" }]);
  noBudgetWork(edit, transform);
});

it("asks to repair a view whose account was removed before listing more, and hidden or closed ones stay valid", async () => {
  const b = budget();
  storeViews(local, [viewOf(local, "Card", { account: "credit", text: "", terms: [{ field: "status", value: "unreconciled" }], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } })]);
  b.accounts.find((a) => a.id === "credit")!.archived = true;
  (b.categories.find((c) => c.id === "groceries") as { hidden?: boolean }).hidden = true;
  expect(problemsOf(loadViews(local)[0], b)).toEqual([]);

  b.accounts = b.accounts.filter((a) => a.id !== "credit");
  b.transactions = b.transactions.filter((t) => t.accountId !== "credit" && t.transferAccountId !== "credit");
  const { edit, transform } = setup("checking", b);
  const before = ids();
  fireEvent.click(menu().getByRole("menuitem", { name: "Card" }));
  const repair = screen.getByRole("dialog", { name: "Repair “Card”" });
  expect(within(repair).getByText("An account it uses was deleted or merged.")).toBeTruthy();
  // Nothing wider is listed while it asks, nor after Cancel.
  expect(ids()).toEqual(before);
  fireEvent.click(within(repair).getByRole("button", { name: "Cancel" }));
  expect(ids()).toEqual(before);
  expect(loadViews(local)[0].account).toBe("credit");

  fireEvent.click(menu().getByRole("menuitem", { name: "Card" }));
  fireEvent.click(within(screen.getByRole("dialog", { name: "Repair “Card”" })).getByRole("button", { name: "Remove them and open" }));
  expect(loadViews(local)[0].account).toBe("");
  noBudgetWork(edit, transform);
});

it("finds missing categories, children and filters it can't read, and an unknown format", () => {
  const b = budget();
  const base = viewOf(local, "Base", { account: "", text: "", terms: [], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } });
  const withTerms = (terms: unknown[]) => ({ ...base, query: { text: "", terms } }) as SavedView;
  expect(problemsOf(withTerms([{ field: "category", id: "gone", value: "Old" }]), b)).toEqual(["category"]);
  expect(problemsOf(withTerms([{ field: "category", id: "__rta", value: "Unassigned" }]), b)).toEqual([]);
  expect(problemsOf(withTerms([{ field: "category", id: "groceries", value: "Groceries", subcategory: { mode: "id", id: "sc-gone" } }]), b)).toEqual(["subcategory"]);
  // The register applies a child selector now: plain or a child of that category opens as saved.
  expect(problemsOf(withTerms([{ field: "category", id: "groceries", value: "Groceries", subcategory: { mode: "none" } }]), b)).toEqual([]);
  for (const odd of [{ mode: "all" }, { mode: "id" }, { mode: "id", id: " " }, "sc-x"])
    expect(problemsOf(withTerms([{ field: "category", id: "groceries", value: "Groceries", subcategory: odd }]), b), JSON.stringify(odd)).toEqual(["unreadable"]);
  // As the engine reads them (engineParity.test.ts): no selector, and plain lines.
  for (const plain of [null, { mode: "none", id: "x" }])
    expect(problemsOf(withTerms([{ field: "category", id: "groceries", value: "Groceries", subcategory: plain }]), b), JSON.stringify(plain)).toEqual([]);
  expect(problemsOf(withTerms([{ field: "category", value: "Groceries", subcategory: { mode: "none" } }]), b)).toEqual(["unreadable"]);
  const future = withTerms([{ field: "category", id: "groceries", value: "Groceries", subcategory: { mode: "id", id: "x", extra: 1 } }]);
  expect(problemsOf(future, b)).toEqual(["newer"]);
  expect(withoutProblems(future, b)).toEqual(future);
  // A chip of a kind this version doesn't know is a later build's filter: never repaired away.
  expect(problemsOf(withTerms([{ field: "mood", value: "happy" }]), b)).toEqual(["newer"]);
  expect(problemsOf(withTerms([{ field: "amount", op: "~", value: 1 }]), b)).toEqual(["unreadable"]);
  // Only schema 2 is read; an older one can't be, and a newer one is only listed (register-contract.md section 4).
  expect(problemsOf({ ...base, schema: 1 }, b)).toEqual(["unreadable"]);
  expect(problemsOf({ ...base, schema: 2 }, b)).toEqual([]);
  expect(problemsOf({ ...base, schema: 3 }, b)).toEqual(["newer"]);
  expect(problemsOf({ ...base, query: { text: "", terms: [], dates: { preset: "fortnight" } } } as unknown as SavedView, b)).toEqual(["unreadable"]);
  // Strict bounds, a split's amount and kinds are this version's own.
  expect(problemsOf(withTerms([{ field: "amount", op: ">", value: 100, scope: "split" }, { field: "kind", value: "transfer" }, { field: "payee", value: "A", exact: true }]), b)).toEqual([]);
  expect(problemsOf(withTerms([{ field: "amount", op: ">", value: 1.5 }]), b)).toEqual(["unreadable"]);
  expect(problemsOf(withTerms([{ field: "kind", value: "refund" }]), b)).toEqual(["unreadable"]);
});

it("deletes just the view, with an Undo, leaving the other views and the budget alone", async () => {
  const b = budget();
  const before = JSON.stringify(b);
  storeViews(local, [
    viewOf(local, "Card", { account: "all", text: "Market", terms: [], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } }),
    viewOf(local, "Other", { account: "all", text: "Cafe", terms: [], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } }),
  ]);
  const { edit, transform } = setup("all", b);
  fireEvent.click(menu().getByRole("menuitem", { name: "Card" }));
  expect(ids()).toEqual(["Market", "Market"]);
  fireEvent.click(menu().getByRole("menuitem", { name: "Delete “Card”" }));
  expect(loadViews(local).map((v) => v.name)).toEqual(["Other"]);
  expect(screen.getByText("Deleted the view “Card”.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Undo" }));
  expect(loadViews(local).map((v) => v.name)).toEqual(["Card", "Other"]);
  expect(JSON.stringify(b)).toBe(before);
  noBudgetWork(edit, transform);
});

it("opens a view of another account on that account's register", async () => {
  storeViews(local, [viewOf(local, "Card", { account: "credit", text: "", terms: [], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } })]);
  at("2027-01-15");
  const { opened } = setup("checking");
  fireEvent.click(menu().getByRole("menuitem", { name: "Card" }));
  expect(opened.map((o) => o.account)).toEqual(["credit"]);
  expect(ids()).toEqual(["From: Everyday account", "Market", "Cafe", "Market"]);
  expect(viewsButton().textContent).toContain("Card");
});

it("keeps each budget's and each profile's views apart, and Fresh Start or a copy starts with none", async () => {
  const b = budget();
  setup("all", b, local);
  await saveAs("Card");
  await flushTimers();
  cleanup();
  for (const scope of [{ profile: "local", budget: "budget-b" }, { profile: profileKey("someone@example.test"), budget: "budget-a" }, { profile: "local", budget: "budget-a-copy" }]) {
    setup("all", b, scope);
    expect(menu().queryByRole("menuitem", { name: "Card" })).toBeNull();
    cleanup();
  }
  setup("all", b, local);
  expect(menu().getByRole("menuitem", { name: "Card" })).toBeTruthy();
  // No profile yet (still loading the account): no views to show or save.
  cleanup();
  setup("all", b, null);
  expect((viewsButton() as HTMLButtonElement).disabled).toBe(true);
});

it("profile keys hide the email and match on every platform", () => {
  expect(fnv1a64("")).toBe("cbf29ce484222325");
  expect(fnv1a64("a")).toBe("af63dc4c8601ec8c");
  expect(profileKey(" Someone@Example.TEST ")).toBe(profileKey("someone@example.test"));
  expect(profileKey("someone@example.test")).toBe(`p${fnv1a64("someone@example.test")}`);
  expect(profileKey(null)).toBe("local");
  expect(storageKey({ profile: profileKey("someone@example.test"), budget: "b1" })).not.toContain("example");
});

it("forgets views on permanent removal only, for every profile", () => {
  const signedIn = { profile: profileKey("someone@example.test"), budget: "budget-a" };
  const state = { account: "all", text: "x", terms: [], range: { preset: "all" as const, from: "", to: "" }, order: { key: "date", desc: true } };
  saveView(local, "A", state);
  saveView(signedIn, "A signed in", state);
  saveView({ profile: "local", budget: "budget-b" }, "B", state);
  saveView({ profile: "local", budget: "budget-c" }, "C", state);
  // In Trash it keeps its views, to come back with Restore.
  forgetRemovedBudgets({ activeId: "budget-c", entries: [{ id: "budget-a", lifecycle: "trashed" }, { id: "budget-b", lifecycle: "active" }] });
  expect(loadViews(local)).toHaveLength(1);
  expect(loadViews(signedIn)).toHaveLength(1);
  expect(loadViews({ profile: "local", budget: "budget-c" })).toHaveLength(1);
  forgetRemovedBudgets({ activeId: null, entries: [{ id: "budget-a", lifecycle: "purged" }, { id: "budget-b", lifecycle: "active" }] });
  expect(loadViews(local)).toEqual([]);
  expect(loadViews(signedIn)).toEqual([]);
  expect(loadViews({ profile: "local", budget: "budget-b" })).toHaveLength(1);
  expect(loadViews({ profile: "local", budget: "budget-c" })).toEqual([]);
  forgetViews("budget-b");
  expect(loadViews({ profile: "local", budget: "budget-b" })).toEqual([]);
});

it("leaves a list written by a newer version alone", () => {
  localStorage.setItem(storageKey(local), JSON.stringify({ version: 2, views: [{ id: "v", name: "New" }] }));
  expect(loadViews(local)).toEqual([]);
  saveView(local, "Mine", { account: "all", text: "", terms: [], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } });
  expect(JSON.parse(localStorage.getItem(storageKey(local))!).version).toBe(2);
});
