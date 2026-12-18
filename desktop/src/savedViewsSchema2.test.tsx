/**
 * Saved views schema 2 (Search UrBudget, Request 57; register-contract.md section 4): the bytes of
 * shared/fixtures/saved-views-v2.json, schema 1 read without being rewritten, a newer schema
 * listed and kept, and the downgrade round trip through the earlier release's decoder
 * (savedViewsBase.fixture.ts).
 */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import fixture from "../../shared/fixtures/saved-views-v2.json";
import { demoBudget } from "./demo";
import { Register } from "./Register";
import { ToastProvider } from "./ui";
import { termLabel } from "./search";
import { standInRegisterReads, type RegisterQuery } from "./registerReads";
import { registerStandIn } from "./registerQuery.fixture";
import {
  VIEW_SCHEMA,
  decode,
  encode,
  loadViews,
  problemsOf,
  renameView,
  stateOf,
  storageKey,
  storeViews,
  viewBytes,
  viewOf,
  type SavedView,
  type ViewScope,
  type ViewState,
} from "./savedViews";
import * as base from "./savedViewsBase.fixture";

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

it("reads schema 1 as a query with its bounds still inclusive, and leaves its bytes alone until it's changed", () => {
  localStorage.setItem(storageKey(scope), fixture.schema1.stored);
  const views = loadViews(scope);
  expect(views.map((v) => JSON.parse(JSON.stringify({ id: v.id, schema: v.schema, account: v.account, order: v.order, query: v.query })))).toEqual(fixture.schema1.reads);
  // Its chips open as saved: ≥ and ≤, never the strict > and < typed in this release.
  expect(stateOf(views[0], demoBudget()).terms.map((t) => termLabel(t))).toEqual([expect.stringMatching(/^Amount ≥ /), expect.stringMatching(/^Amount ≤ /)]);
  // Reading wrote nothing.
  expect(stored()).toBe(fixture.schema1.stored);

  // Saving another view appends it; every schema 1 view keeps its bytes.
  const made = viewOf(scope, "Market runs", {
    account: "all", text: "apples", terms: [{ field: "payee", value: "Maple Market" }],
    range: { preset: "lastMonth", from: "", to: "" }, order: { key: "date", desc: true },
  }, "v1");
  storeViews(scope, [...loadViews(scope), made]);
  expect(stored()).toBe(fixture.schema1.afterSave);

  // Renaming one changes it: it's written as schema 2, with no predicates.
  renameView(scope, "s2", "December spending");
  expect(JSON.stringify(storedViews()[1])).toBe(fixture.schema1.renamed);
  expect(JSON.stringify(storedViews()[0])).toBe(JSON.stringify(JSON.parse(fixture.schema1.stored).views[0]));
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

it("downgrade round trip: an earlier UrBudget lists schema 2 without rewriting it, and this one reads it back the same", () => {
  const b = demoBudget();
  localStorage.setItem(storageKey(scope), fixture.schema1.stored);
  // This release saves a view with a strict bound beside the schema 1 ones.
  const state: ViewState = {
    account: "all", text: "maple", terms: [{ field: "amount", op: ">", value: 5420 }, { field: "kind", value: "transfer" }],
    range: { preset: "custom", from: "2026-12-01", to: "2026-12-31" }, order: { key: "payee", desc: false },
  };
  const made = viewOf(scope, "Strict", state, "v-strict");
  storeViews(scope, [...loadViews(scope), made]);
  const written = JSON.stringify(storedViews()[3]);
  expect(written).toBe(viewBytes(made));

  // The earlier release: every view is listed; its own open as before; schema 2 asks for repair
  // and can't be "repaired" (rewritten) there, as its schema is newer than the one it writes.
  const earlier = base.loadViews(scope);
  expect(earlier.map((v) => v.id)).toEqual(["s1", "s2", "s3", "v-strict"]);
  expect(base.problemsOf(earlier[1], b)).toEqual([]);
  expect(base.stateOf(earlier[1], b).terms).toEqual([{ field: "payee", value: "Maple Market" }]);
  expect(base.problemsOf(earlier[3], b)).toEqual(["unreadable"]);
  expect(earlier[3].schema).toBeGreaterThan(base.VIEW_SCHEMA);

  // It writes the list: a view of its own saved, one of its own renamed, and the schema 2 one renamed.
  base.saveView(scope, "Old build", { account: "all", text: "cafe", terms: [{ field: "amount", op: ">=", value: 100 }], range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true } });
  base.renameView(scope, "s3", "Everything, renamed");
  expect(JSON.stringify(storedViews()[3])).toBe(written);
  base.renameView(scope, "v-strict", "Strict, renamed there");

  // Back on this release: the schema 2 view reads as it was saved, strict bound and all.
  const again = loadViews(scope);
  const strict = again.find((v) => v.id === "v-strict")!;
  expect(strict.name).toBe("Strict, renamed there");
  expect(problemsOf(strict, b)).toEqual([]);
  expect(stateOf(strict, b)).toEqual(stateOf(made, b));
  expect(viewBytes(strict)).toBe(viewBytes({ ...made, name: "Strict, renamed there" }));
  // And the earlier release's own new view reads as a query, its bound inclusive.
  const old = again.find((v) => v.name === "Old build")!;
  expect(old.schema).toBe(1);
  expect(old.query).toEqual({ text: "cafe", terms: [{ field: "amount", op: ">=", value: 100 }] });
  expect(again.find((v) => v.id === "s3")!.name).toBe("Everything, renamed");
});
