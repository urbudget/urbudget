/**
 * Saved views schema 2 (Search UrBudget, Request 57; register-contract.md section 4): the bytes of
 * shared/fixtures/saved-views-v2.json, and an older or newer schema listed and kept as found.
 */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import fixture from "../../shared/fixtures/saved-views-v2.json";
import { demoBudget } from "./demo.fixture";
import { Register } from "./Register";
import { ToastProvider } from "./ui";
import { standInRegisterReads, type RegisterQuery } from "./registerReads";
import { registerStandIn } from "./testEngine";
import {
  VIEW_SCHEMA,
  decode,
  encode,
  loadViews,
  problemsOf,
  renameView,
  storageKey,
  storeViews,
  viewBytes,
  viewOf,
  withoutProblems,
  type SavedView,
  type ViewScope,
} from "./savedViews";

const scope: ViewScope = { profile: "local", budget: "b1" };
const stored = () => localStorage.getItem(storageKey(scope))!;
const storedViews = () => (JSON.parse(stored()) as { views: unknown[] }).views;

beforeEach(() => localStorage.clear());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("writes each view of the shared fixture byte for byte, and reads its bytes back unchanged", () => {
  // The contract's own example, as register-contract.md section 4 prints it.
  expect(fixture.views[0].bytes).toBe(
    '{"account":"","budget":"b1","id":"v1","name":"Market runs","order":{"desc":true,"key":"date"},"query":{"dates":{"preset":"lastMonth"},"terms":[{"field":"payee","value":"Maple Market"}],"text":"apples"},"schema":2}',
  );
  for (const c of fixture.views) {
    expect(viewBytes(decode(c.view)!), c.name).toBe(c.bytes);
    expect(JSON.stringify(encode(decode(JSON.parse(c.bytes))!)), c.name).toBe(c.bytes);
  }
  // A view made in the register writes the same bytes as the fixture's.
  const made = viewOf(scope, "Market runs", {
    account: "all",
    text: "apples",
    terms: [{ field: "payee", value: "Maple Market" }],
    range: { preset: "lastMonth", from: "2026-11-01", to: "2026-11-30" },
    order: { key: "date", desc: true },
  }, "v1");
  expect(viewBytes(made)).toBe(fixture.views[0].bytes);
});

it("lists a view of an older schema as one it can't read, and keeps it as found", () => {
  localStorage.setItem(storageKey(scope), fixture.older.stored);
  const found = JSON.stringify(storedViews()[0]);
  const [older] = loadViews(scope);
  expect(older.id).toBe(fixture.older.id);
  expect(problemsOf(older, demoBudget())).toEqual(["unreadable"]);
  // Writing the list (another view saved) keeps it byte for byte.
  storeViews(scope, [...loadViews(scope), decode(JSON.parse(fixture.views[0].bytes))!]);
  expect(JSON.stringify(storedViews()[0])).toBe(found);
  // Renaming it changes nothing; repairing it writes schema 2 with no filters, and nothing of schema 1's.
  renameView(scope, fixture.older.id, "December spending");
  expect(JSON.stringify(storedViews()[0])).toBe(found);
  storeViews(scope, loadViews(scope).map((v) => (v.id === fixture.older.id ? withoutProblems(v, demoBudget()) : v)));
  expect(JSON.stringify(storedViews()[0])).toBe(
    '{"account":"","budget":"b1","id":"s2","name":"December","order":{"desc":false,"key":"payee"},"query":{"terms":[],"text":""},"schema":2}',
  );
});

it("lists a newer UrBudget's view, says so, offers no repair, and keeps it as found", async () => {
  localStorage.setItem(storageKey(scope), fixture.newer.stored);
  const found = JSON.stringify(storedViews()[0]);
  const [newer] = loadViews(scope);
  expect(newer.schema).toBeGreaterThan(VIEW_SCHEMA);
  expect(problemsOf(newer, demoBudget())).toEqual(["newer"]);

  render(
    <ToastProvider>
      <Register budget={demoBudget()} accountId="all" edit={vi.fn()} transform={vi.fn()} onEdit={vi.fn()} views={scope} />
    </ToastProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Views" }));
  fireEvent.click(within(screen.getByRole("menu", { name: "Saved views" })).getByRole("menuitem", { name: "Rent or utilities (saved by a newer UrBudget)" }));
  const dialog = screen.getByRole("dialog", { name: "Repair “Rent or utilities”" });
  expect(within(dialog).getByText("A newer version of UrBudget saved it. Update UrBudget to open it.")).toBeTruthy();
  expect(within(dialog).queryByRole("button", { name: "Remove them and open" })).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

  // Writing the list (another view saved) keeps it byte for byte.
  storeViews(scope, [...loadViews(scope), decode(JSON.parse(fixture.views[0].bytes))!]);
  expect(JSON.stringify(storedViews()[0])).toBe(found);
});

it("lists a schema 2 view whose query has fields this version doesn't know as a newer UrBudget's, never asks with it, and keeps it as found", async () => {
  // The fixture's v4: written by a later build, with a query `mode` and a chip's `weight`. The engine
  // refuses such a query (REGISTER_BAD_QUERY, search::checks::s03); reading it without them would
  // widen the view. Here the matcher's stand-in refuses it too, and records what it's asked.
  const later = fixture.views.find((c) => c.view.id === "v4")!;
  localStorage.setItem(storageKey(scope), JSON.stringify({ version: 1, views: [JSON.parse(later.bytes)] }));
  const found = stored();
  const b = demoBudget();
  const [view] = loadViews(scope);
  expect(view.schema).toBe(VIEW_SCHEMA);
  expect(problemsOf(view, b)).toEqual(["newer"]);
  // Either field alone is enough, as is one in its dates; the view's own extra fields (`color`,
  // `zeta`, the order's `tie`) are kept but change nothing it matches, so they don't count.
  const withQuery = (query: unknown) => ({ ...view, query }) as SavedView;
  expect(problemsOf(withQuery({ text: "rent", terms: [], mode: "all" }), b)).toEqual(["newer"]);
  expect(problemsOf(withQuery({ text: "", terms: [{ field: "category", id: "food", value: "Food",
    subcategory: { mode: "id", id: "tea", futureFlag: true } }] }), b)).toEqual(["newer"]);
  expect(problemsOf(withQuery({ text: "rent", terms: [{ field: "memo", value: "rent", weight: 2 }] }), b)).toEqual(["newer"]);
  expect(problemsOf(withQuery({ text: "", terms: [], dates: { preset: "custom", from: "2026-12-01", zone: "UTC" } }), b)).toEqual(["newer"]);
  expect(problemsOf(withQuery({ text: "rent", terms: [{ field: "memo", value: "rent" }] }), b)).toEqual([]);
  // Every field the shared query has is this version's own.
  for (const id of ["v1", "v3"]) expect(problemsOf(decode(JSON.parse(fixture.views.find((c) => c.view.id === id)!.bytes))!, b), id).toEqual([]);

  const asked: RegisterQuery[] = [];
  const inner = registerStandIn({ later: true });
  const refused = (q: RegisterQuery) => /"(mode|weight)"/.test(JSON.stringify(q));
  standInRegisterReads({
    ...inner,
    query: async (handle, query, account, today) => {
      asked.push(query);
      if (refused(query)) throw new Error("REGISTER_BAD_QUERY: unknown field `weight`");
      return inner.query(handle, query, account, today);
    },
  });
  render(
    <ToastProvider>
      <Register budget={b} accountId="all" edit={vi.fn()} transform={vi.fn()} onEdit={vi.fn()} views={scope} />
    </ToastProvider>,
  );
  const rows = () => screen.getAllByRole("row").filter((r) => r.hasAttribute("aria-selected"));
  const all = rows().length;
  fireEvent.click(screen.getByRole("button", { name: "Views" }));
  fireEvent.click(within(screen.getByRole("menu", { name: "Saved views" })).getByRole("menuitem", { name: "From a later build (saved by a newer UrBudget)" }));
  const dialog = screen.getByRole("dialog", { name: "Repair “From a later build”" });
  expect(within(dialog).getByText("A newer version of UrBudget saved it. Update UrBudget to open it.")).toBeTruthy();
  expect(within(dialog).queryByRole("button", { name: "Remove them and open" })).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  // The register stays as it was and keeps answering.
  expect(rows()).toHaveLength(all);
  expect(screen.getByRole("button", { name: "Views" })).toBeTruthy();
  fireEvent.change(screen.getByRole("combobox", { name: "Search transactions" }), { target: { value: "market" } });
  await waitFor(() => expect(rows()).toHaveLength(2));
  expect(asked.length).toBeGreaterThan(0);
  expect(asked.filter(refused)).toEqual([]);
  // Untouched, so a newer device still opens it.
  expect(stored()).toBe(found);
});
