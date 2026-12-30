// Search UrBudget on the desktop (Request 57): the route matrix from the shared fixture, the
// session's binding of pages to the latest request, and the dialog's keyboard, privacy, zero-query
// view, guards and return paths, against the typed double (double.ts), never the network.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import fixture from "../../../shared/fixtures/search-destinations.json";
import { childPath, type IndexedBudget } from "../categories";
import { resetPrivacyForTests, setAmountsHidden } from "../privacy";
import type { RegisterFilter } from "../Register";
import { ToastProvider } from "../ui";
import { relatedLabel } from "./answers";
import { CONTRACT_VERSION, type SearchContext, type SearchPage } from "./contract";
import { createDouble, type SearchDouble } from "./double";
import type { Attention, AttentionGroup } from "../needsCategory";
import { ENGINE_ATTENTION, HANDLERS, handlerList, route, type SearchNav } from "./routes";
import { SearchClient } from "./session";
import { isSearchShortcut, SearchHost, SearchLauncher, type SearchHostProps } from "./SearchHost";
import { setSearchTransport } from "./transport";
import { EngineError } from "../engineCall";

type Spec = { id: string; platforms: string[]; capabilities: string[]; required: string[]; requiredOn?: { desktop?: string[] } };
const desktopKeys = (fixture as { destinations: Spec[] }).destinations.filter((d) => d.platforms.includes("desktop"));
/** What the desktop is sent a key with: its required arguments and the desktop's own (requiredOn). */
const requiredHere = (d: Spec) => [...d.required, ...(d.requiredOn?.desktop ?? [])];

const context = (over: Partial<SearchContext> = {}): SearchContext => ({
  scene: "main",
  profile: "local",
  budget: { id: "b1", token: "b1:1", draftGeneration: 1 },
  access: "open",
  platform: "desktop",
  capabilities: [],
  handlers: [],
  language: "en",
  formatting: {},
  privacy: { hideAmounts: false },
  calculation: { viewMonth: "2026-12", asOfMonth: "2026-12", asOfDate: "2026-12-17" },
  page: { page: "budget" },
  ...over,
});

type Call = [string, ...unknown[]];
function recordingNav(over: Partial<SearchNav> = {}): SearchNav & { calls: Call[] } {
  const calls: Call[] = [];
  const nav: SearchNav & { calls: Call[] } = {
    calls,
    hasBudget: true,
    page: (...a) => void calls.push(["page", ...a]),
    budget: (...a) => void calls.push(["budget", ...a]),
    register: (...a) => void calls.push(["register", ...a]),
    settings: (...a) => void calls.push(["settings", ...a]),
    report: (...a) => void calls.push(["report", ...a]),
    dialog: (...a) => void calls.push(["dialog", ...a]),
    learnPage: (...a) => void calls.push(["learnPage", ...a]),
    importFile: (...a) => void calls.push(["importFile", ...a]),
    assistant: (...a) => void calls.push(["assistant", ...a]),
    accounts: () => [
      { id: "checking", name: "Checking" },
      { id: "savings", name: "Savings" },
    ],
    savedView: (...a) => (calls.push(["savedView", ...a]), true),
    attention: (...a) => (calls.push(["attention", ...a]), true),
    helpPage: () => "budget",
    ...over,
  };
  return nav;
}

const SAMPLE_ARGS: Record<string, unknown> = {
  accountId: "checking",
  categoryId: "food",
  group: "Everyday",
  month: "2026-12",
  from: "2026-12-01",
  to: "2026-12-31",
  transactionId: "mixed",
  payee: "Maple Market",
  scheduleId: "electric",
  dueDate: "2026-12-17",
  symbol: "VTI",
  savedViewId: "v1",
  learnKind: "lesson",
  learnId: "numbers",
  handle: "h1",
};

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  resetPrivacyForTests();
});
afterEach(() => {
  cleanup();
  setSearchTransport(null);
  setAmountsHidden(false);
  resetPrivacyForTests();
});

describe("routes", () => {
  it("has a handler for every desktop destination in the shared fixture", () => {
    expect(fixture.contract).toBe(CONTRACT_VERSION);
    const missing = desktopKeys.filter((d) => !HANDLERS[d.id]).map((d) => d.id);
    expect(missing).toEqual([]);
    // No handler for a key the registry doesn't give the desktop, and capabilities as the registry says.
    const known = new Set(desktopKeys.map((d) => d.id));
    expect(Object.keys(HANDLERS).filter((k) => !known.has(k))).toEqual([]);
    for (const d of desktopKeys) expect(HANDLERS[d.id].capability ?? null, d.id).toBe(d.capabilities[0] ?? null);
    // What only the desktop needs (requiredOn) is required here: the matrix below can give it, and
    // a handler sent one bare anyway lands nowhere rather than on a page with nothing to show.
    const onlyHere = desktopKeys.filter((d) => d.requiredOn?.desktop?.length);
    expect(onlyHere.map((d) => d.id).sort()).toEqual(["budget.forecastTreatment", "budget.moves", "budget.snooze"]);
    for (const d of desktopKeys) for (const name of requiredHere(d)) expect(SAMPLE_ARGS, `${d.id}: ${name}`).toHaveProperty(name);
    for (const d of onlyHere) {
      const nav = recordingNav();
      expect(route({ key: d.id, args: {} }, nav).kind, d.id).toBe("missing");
      expect(nav.calls, d.id).toEqual([]);
    }
  });

  it("is never offered by name alone a destination the desktop opens only with a category, as the engine does (S11)", async () => {
    const double = createDouble();
    const ask = async (platform: "desktop" | "ios", text: string) => {
      // The phones' handlers, titled as the registry titles them; the desktop's own list otherwise.
      const handlers = platform === "desktop" ? handlerList(true, []) : (fixture.destinations as Spec[]).filter((d) => d.platforms.includes(platform)).map((d) => ({ key: d.id, title: (d as { title?: string }).title }));
      const ctx = context({ platform, handlers });
      const { session } = await double.open({ contract: CONTRACT_VERSION, context: ctx }, null);
      const page = await double.query(ctx, { session, request: 1, text, scope: "goTo" });
      return { ctx, session, keys: page.groups.flatMap((g) => g.hits).concat(page.best ? [page.best] : []).map((h) => h.destination?.key) };
    };
    for (const [key, text] of [["budget.moves", "Movement history"], ["budget.snooze", "Snooze a target"], ["budget.forecastTreatment", "Forecast treatment"]]) {
      const desktop = await ask("desktop", text);
      expect(desktop.keys, text).not.toContain(key);
      expect((await ask("ios", text)).keys, text).toContain(key);
      // Sent bare anyway, resolving refuses it here; with its category it opens.
      expect(await double.resolve(desktop.session, desktop.ctx, { key, args: {} })).toMatchObject({ valid: false, reason: "capability" });
      expect(await double.resolve(desktop.session, desktop.ctx, { key, args: { categoryId: "food" } })).toMatchObject({ valid: true });
    }
  });

  it("opens every desktop destination with its required arguments, never changing the budget", () => {
    for (const d of desktopKeys) {
      const nav = recordingNav();
      const args = Object.fromEntries(requiredHere(d).map((r) => [r, SAMPLE_ARGS[r]]));
      const result = route({ key: d.id, args }, nav);
      expect(result.kind, d.id).not.toBe("missing");
      if (result.kind === "pickAccount") expect(result.then("checking").kind, d.id).toBe("opened");
      // Learn, help and the guide's own events don't go through the nav; everything else does.
      if (!d.id.startsWith("learn.") && d.id !== "help.contextual" && d.id !== "budget.explain") expect(nav.calls.length, d.id).toBeGreaterThan(0);
    }
  });

  it("hands transactions to the register's own entry point: an answer's exact ids, an empty list as an empty view", () => {
    const opened: [string, RegisterFilter | undefined][] = [];
    const nav = recordingNav({ register: (id, f) => void opened.push([id, f]) });
    route({ key: "transactions.query", args: { transactionIds: ["small", "mixed"], lineKeys: ["small:0"] } }, nav);
    route({ key: "transactions.query", args: { transactionIds: [] } }, nav);
    route({ key: "transactions.focus", args: { transactionId: "mixed", accountId: "checking", lineKeys: ["mixed:0"] } }, nav);
    route({ key: "transactions.unapproved", args: {} }, nav);
    expect(opened[0]).toEqual(["all", { transient: { text: "", chips: [], ids: ["small", "mixed"], lines: ["small:0"], revision: undefined } }]);
    expect(opened[1][1]?.transient?.ids).toEqual([]);
    expect(opened[2]).toEqual(["checking", { inspect: { id: "mixed", lines: ["mixed:0"], revision: undefined } }]);
    expect(opened[3][1]?.transient?.chips).toEqual([{ kind: "unapproved" }]);
  });

  it("opens Needs a category through the day the engine counted it, as Budget's notice does", () => {
    const opened: [string, RegisterFilter | undefined][] = [];
    const nav = recordingNav({ register: (id, f) => void opened.push([id, f]) });
    // The attention answer's group and Go to both carry the shared set's day (`to`).
    route({ key: "transactions.needsCategory", args: { to: "2026-12-17" } }, nav);
    route({ key: "transactions.needsCategory", args: { to: "2026-12-17", accountId: "checking" } }, nav);
    // Without a day, the register's own chip.
    route({ key: "transactions.needsCategory", args: {} }, nav);
    expect(opened[0]).toEqual(["all", { needsCategoryOn: "2026-12-17" }]);
    expect(opened[1]).toEqual(["checking", { needsCategoryOn: "2026-12-17" }]);
    expect(opened[2][1]?.transient?.chips).toEqual([{ kind: "needsCategory" }]);
  });

  it("opens Unapproved and Flagged through the day the engine counted them, entered only (window follow-up 4)", () => {
    const opened: [string, RegisterFilter | undefined][] = [];
    const nav = recordingNav({ register: (id, f) => void opened.push([id, f]) });
    // The attention answer's links and Go to carry the shared read's day (`to`), as Needs a category's do.
    route({ key: "transactions.unapproved", args: { to: "2026-12-17" } }, nav);
    route({ key: "transactions.flagged", args: { to: "2026-12-17", accountId: "checking" } }, nav);
    // Without a day, the register's own chip, as before.
    route({ key: "transactions.flagged", args: {} }, nav);
    const through = (kind: string) => ({ transient: { text: "", chips: [{ kind }, { kind: "dateRange", from: "", to: "2026-12-17" }], lines: [], entered: true } });
    expect(opened[0]).toEqual(["all", through("unapproved")]);
    expect(opened[1]).toEqual(["checking", through("flagged")]);
    expect(opened[2][1]?.transient).toMatchObject({ chips: [{ kind: "flagged" }] });
    expect(opened[2][1]?.transient?.entered).toBeUndefined();
  });

  it("opens snoozing on the category's own button, and forecast treatment on its target editor's field (window follow-up 1)", () => {
    const nav = recordingNav();
    route({ key: "budget.snooze", args: { categoryId: "rent", month: "2026-12" } }, nav);
    route({ key: "budget.forecastTreatment", args: { categoryId: "rent" } }, nav);
    expect(nav.calls).toEqual([
      ["budget", { month: "2026-12", anchor: "snooze", action: { kind: "select", categoryId: "rent" } }],
      ["budget", { month: undefined, anchor: "forecastTreatment", action: { kind: "target", categoryId: "rent" } }],
    ]);
    // Bare, still nothing to land on here.
    expect(route({ key: "budget.snooze", args: {} }, recordingNav()).kind).toBe("missing");
    expect(route({ key: "budget.forecastTreatment", args: {} }, recordingNav()).kind).toBe("missing");
    // The words for a category's links to them are the places' own.
    expect(relatedLabel({ role: "snooze" })).toBe("Snooze a target");
    expect(relatedLabel({ role: "forecastTreatment" })).toBe("Forecast treatment");
  });

  it("opens an account note's result on the account's notes (window follow-up 5)", () => {
    const nav = recordingNav();
    route({ key: "accounts.note", args: { accountId: "checking" } }, nav);
    route({ key: "accounts.edit", args: { accountId: "checking" } }, nav);
    expect(nav.calls).toEqual([
      ["dialog", { kind: "account", accountId: "checking", note: true }],
      ["dialog", { kind: "account", accountId: "checking" }],
    ]);
  });

  it("asks for an account when an account's action names none, and opens Learn without practice", () => {
    const nav = recordingNav();
    const result = route({ key: "loans.recordPayment", args: {} }, nav);
    expect(result.kind).toBe("pickAccount");
    expect(nav.calls).toEqual([]);
    const events: unknown[] = [];
    const listen = (e: Event) => events.push((e as CustomEvent).detail);
    window.addEventListener("lb:guide:open", listen);
    route({ key: "learn.item", args: { learnKind: "lesson", learnId: "numbers" } }, nav);
    window.removeEventListener("lb:guide:open", listen);
    expect(events).toEqual([{ open: "learn", lesson: "numbers", glossary: false, practice: false }]);
  });

  it("opens only the library, Learn and help without a budget", () => {
    const nav = recordingNav({ hasBudget: false });
    expect(route({ key: "budget.month", args: {} }, nav).kind).toBe("missing");
    expect(route({ key: "transactions.focus", args: { transactionId: "mixed" } }, nav).kind).toBe("missing");
    expect(route({ key: "library.create", args: {} }, nav).kind).toBe("opened");
  });

  it("opens the budget's attention groups exactly as the shared read lists them, never counting them itself", () => {
    const group = (destination: string, members: AttentionGroup["members"]): AttentionGroup => ({ kind: "x", availability: "complete", count: members.length, destination, members });
    // Every key the shared read gives the budget's own groups (attention.rs `destination`) is one search reads.
    expect(ENGINE_ATTENTION.every((key) => desktopKeys.some((d) => d.id === key))).toBe(true);

    let nav = recordingNav();
    route({ key: "budget.overspent", args: { month: "2026-12" } }, nav, group("budget.overspent", [{ kind: "category", categoryId: "food", amount: 500 }, { kind: "category", categoryId: "home", amount: 20 }]));
    expect(nav.calls).toEqual([["budget", { month: "2026-12", action: { kind: "view", view: "overspent", categoryIds: ["food", "home"], month: "2026-12" } }]]);

    // A goal under review is a member though it's short of nothing.
    nav = recordingNav();
    route({ key: "budget.underfunded", args: {} }, nav, group("budget.underfunded", [{ kind: "category", categoryId: "power", amount: 0, review: "unknownBalance" }]));
    expect(nav.calls).toEqual([["budget", { month: undefined, action: { kind: "view", view: "underfunded", categoryIds: ["power"], month: undefined } }]]);

    // Loans: only the ones listed; one opens at once.
    nav = recordingNav({ accounts: () => [{ id: "car", name: "Car loan" }, { id: "home", name: "Mortgage" }, { id: "student", name: "Student loan" }] });
    const loans = route({ key: "loans.repairs", args: {} }, nav, group("loans.repairs", [{ kind: "loan", loanAccountId: "car" }, { kind: "loan", loanAccountId: "student" }]));
    expect(loans).toMatchObject({ kind: "pickAccount", need: "loan", only: ["car", "student"] });
    nav = recordingNav();
    route({ key: "loans.repairs", args: {} }, nav, group("loans.repairs", [{ kind: "loan", loanAccountId: "car" }]));
    expect(nav.calls).toEqual([["register", "car"]]);

    // Missed payments: the group's first schedule, or the loan's register.
    nav = recordingNav();
    route({ key: "schedules.missed", args: {} }, nav, group("schedules.missed", [{ kind: "arrears", scheduleId: "rent", count: 2 }, { kind: "arrears", scheduleId: "power", count: 1 }]));
    expect(nav.calls).toEqual([["register", "all", undefined, "schedules:rent"]]);
    nav = recordingNav();
    route({ key: "schedules.missed", args: {} }, nav, group("schedules.missed", [{ kind: "arrears", loanAccountId: "car", count: 1 }]));
    expect(nav.calls).toEqual([["register", "car", undefined, undefined]]);

    // Bills to fund: their categories under Underfunded; a bill with no category opens the forecast.
    nav = recordingNav();
    route({ key: "bills.funding", args: { from: "2026-12-01", to: "2026-12-31" } }, nav, group("bills.funding", [{ kind: "funding", categoryId: "power", status: "short" }, { kind: "funding", categoryId: "power", status: "short" }]));
    expect(nav.calls).toEqual([["budget", { month: "2026-12", action: { kind: "view", view: "underfunded", categoryIds: ["power"], month: "2026-12" } }]]);
    nav = recordingNav();
    route({ key: "bills.funding", args: {} }, nav, group("bills.funding", [{ kind: "funding", status: "unknown" }]));
    expect(nav.calls[0][0]).toBe("report");
  });
});

describe("session", () => {
  it("keeps the refreshed key when a previous source update answers late", async () => {
    const double = createDouble();
    let release!: () => void;
    const delayed = new Promise<void>((resolve) => { release = resolve; });
    const client = new SearchClient(async () => ({
      ...double,
      sources: async (session, sources) => {
        const reply = await double.sources(session, sources);
        await delayed;
        return reply;
      },
    }));
    await client.prepare(context(), null);
    const pending = client.setSources({ savedViews: [] });
    const next = context({ language: "ar" });
    await client.prepare(next, null);
    release();
    await pending;
    expect((await client.query(next, null, { text: "maple", scope: "all" })).kind).toBe("page");
  });

  it("shows only the latest request's page and refuses an older one that answers late", async () => {
    const double = createDouble({ delay: (call, r) => (call === "query" && r?.text === "maple" ? 40 : 0) });
    const client = new SearchClient(async () => double);
    const slow = client.query(context(), null, { text: "maple", scope: "all" });
    await new Promise((r) => setTimeout(r, 5));
    const fast = await client.query(context(), null, { text: "maple m", scope: "all" });
    expect(fast.kind).toBe("page");
    expect((await slow).kind).toBe("stale");
  });

  it("refuses a page from before a language change, even after switching back", async () => {
    const double = createDouble();
    const client = new SearchClient(async () => double);
    const first = await client.query(context(), null, { text: "maple", scope: "all" });
    expect(first.kind).toBe("page");
    const old = (first as { page: SearchPage }).page;
    await client.query(context({ language: "ar" }), null, { text: "maple", scope: "all" });
    await client.query(context({ language: "en" }), null, { text: "maple", scope: "all" });
    expect(client.accepts(old)).toBe(false);
    // Request numbers only grow.
    const requests = double.calls.filter((c) => c.call === "query").map((c) => c.request!);
    expect([...requests].sort((a, b) => a - b)).toEqual(requests);
    expect(new Set(requests).size).toBe(requests.length);
  });

  it("opens a new session when the engine has lost it, and closes it for good", async () => {
    const double = createDouble();
    const client = new SearchClient(async () => double);
    await client.query(context(), null, { text: "maple", scope: "all" });
    double.sessions.clear();
    const again = await client.query(context(), null, { text: "maple", scope: "all" });
    expect(again.kind).toBe("page");
    expect(double.calls.filter((c) => c.call === "open")).toHaveLength(2);
    await client.close();
    expect(double.sessions.size).toBe(0);
    expect(client.current).toBeNull();
  });

  it("drops a superseded refresh and rebuilds the overlapping draft", async () => {
    const double = createDouble();
    const { demoBudget } = await import("../demo.fixture");
    const original = demoBudget();
    const client = new SearchClient(async () => double);
    await client.prepare(context(), original);
    let start!: () => void, release!: () => void;
    const started = new Promise<void>((resolve) => { start = resolve; });
    const waiting = new Promise<void>((resolve) => { release = resolve; });
    const refresh = vi.spyOn(double, "refresh").mockImplementationOnce(async () => {
      start();
      await waiting;
      throw new EngineError("SEARCH_STALE_CONTEXT", "Newer refresh");
    });
    const draft = (draftGeneration: number) => context({ budget: { id: "b1", token: "b1:1", draftGeneration } });
    const older = client.query(draft(2), { ...original, name: "Old" }, { text: "maple", scope: "all" });
    await started;
    const latest = await client.query(draft(3), original, { text: "maple", scope: "all" });
    release();
    expect((await older).kind).toBe("stale");
    expect(latest.kind).toBe("page");
    expect(refresh.mock.calls[0][0].baseDraftGeneration).toBe(1);
    expect(refresh.mock.calls[1][0].patch).toBeUndefined();
  });

  it("a query the budget moved past doesn't refresh back over a newer one", async () => {
    const double = createDouble();
    const { demoBudget } = await import("../demo.fixture");
    const original = demoBudget();
    const client = new SearchClient(async () => double);
    const draft = (draftGeneration: number) => context({ budget: { id: "b1", token: "b1:1", draftGeneration } });
    await client.prepare(draft(1), original);
    let refreshing!: () => void, release!: () => void;
    const started = new Promise<void>((resolve) => { refreshing = resolve; });
    const waiting = new Promise<void>((resolve) => { release = resolve; });
    const real = double.refresh.bind(double);
    const refresh = vi.spyOn(double, "refresh").mockImplementationOnce(async (...args) => {
      refreshing();
      await waiting;
      return real(...args);
    });
    // The first query reaches the engine after the newer refresh has started there.
    vi.spyOn(double, "query").mockImplementationOnce(async () => {
      await started;
      throw new EngineError("SEARCH_STALE_CONTEXT", "The budget changed: refresh search.");
    });
    const older = client.query(draft(1), original, { text: "maple", scope: "all" });
    await new Promise((r) => setTimeout(r, 0));
    const newer = client.query(draft(2), { ...original, name: "Renamed" }, { text: "maple", scope: "all" });
    expect((await older).kind).toBe("stale");
    release();
    expect((await newer).kind).toBe("page");
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(refresh.mock.calls[0][0].context.budget?.draftGeneration).toBe(2);
  });

  it("refreshes with the records changed since it was prepared after an edit", async () => {
    const double = createDouble();
    const client = new SearchClient(async () => double);
    const { demoBudget } = await import("../demo.fixture");
    const before = demoBudget();
    await client.prepare(context(), before);
    const after = { ...before, name: "Renamed" };
    await client.prepare(context({ budget: { id: "b1", token: "b1:1", draftGeneration: 2 } }), after);
    const refresh = double.calls.find((c) => c.call === "refresh")!;
    expect(refresh.baseToken).toBe("b1:1");
    expect(refresh.patch).toMatchObject({ name: "Renamed" });
  });
});

// The host, as App renders it, with a page of its own under it.
function Harness(props: Partial<SearchHostProps> & { nav?: SearchNav }) {
  const nav = props.nav ?? recordingNav();
  const host: SearchHostProps = {
    branch: "app",
    nav,
    budget: null,
    budgetId: "b1",
    token: "b1:1",
    practice: false,
    profile: "local",
    views: null,
    page: "budget",
    month: "2026-12",
    today: "2026-12-17",
    capabilities: [],
    guard: () => null,
    location: "budget",
    origin: () => "origin",
    restore: () => {},
    onTrip: () => {},
    names: { category: (id) => ({ food: "Groceries", home: "Household" })[id], account: (id) => ({ checking: "Checking", savings: "Savings" })[id] },
    children: (
      <div>
        <SearchLauncher variant="field" />
        <button>Somewhere else</button>
      </div>
    ),
    ...props,
  };
  return (
    <ToastProvider>
      <SearchHost {...host} />
    </ToastProvider>
  );
}
const budgetOpen = async () => (await import("../demo.fixture")).demoBudget();
const field = () => screen.getByRole("combobox", { name: "Search UrBudget" });
const shortcut = () => fireEvent.keyDown(window, { key: "k", ctrlKey: true });
const activeRow = () => {
  const id = field().getAttribute("aria-activedescendant");
  return id ? document.getElementById(id)?.closest("[role=row]") : null;
};

describe("dialog", () => {
  let double: SearchDouble;
  beforeEach(() => {
    double = createDouble();
    setSearchTransport(double);
  });

  it("clearing a query prevents a late loading reply from restarting polling", async () => {
    const budget = await budgetOpen();
    double.options.budgetState = () => "loading";
    const query = double.query;
    let release!: () => void;
    const held = new Promise<void>((resolve) => { release = resolve; });
    double.query = async (...args) => {
      const reply = await query(...args);
      await held;
      return reply;
    };
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "maple" } });
    const calls = () => double.calls.filter((c) => c.call === "query");
    await waitFor(() => expect(calls()).toHaveLength(1));
    fireEvent.change(field(), { target: { value: "" } });
    await act(async () => {
      release();
      await new Promise((resolve) => setTimeout(resolve, 400));
    });
    expect(calls()).toHaveLength(1);
    expect((field() as HTMLInputElement).value).toBe("");
  });

  it("opens from the launcher and the shortcut; the shortcut again inside search goes back to the field", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    const launcher = screen.getByRole("button", { name: /Search UrBudget/ });
    fireEvent.click(launcher);
    expect(document.activeElement).toBe(field());
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(launcher));
    shortcut();
    const scopes = within(screen.getByRole("tablist")).getAllByRole("tab");
    scopes[0].focus();
    shortcut();
    await waitFor(() => expect(document.activeElement).toBe(field()));
  });

  it("takes ⌘K on macOS and Ctrl+K on Windows and Linux, and nothing else", () => {
    const press = (mods: { metaKey?: boolean; ctrlKey?: boolean; shiftKey?: boolean; altKey?: boolean }, key = "k") =>
      ({ key, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...mods });
    expect(isSearchShortcut(press({ metaKey: true }), "macos")).toBe(true);
    expect(isSearchShortcut(press({ metaKey: true }, "K"), "macos")).toBe(true);
    // A Mac's Ctrl+K is the text field's own (delete to the end of the line).
    expect(isSearchShortcut(press({ ctrlKey: true }), "macos")).toBe(false);
    expect(isSearchShortcut(press({ metaKey: true, ctrlKey: true }), "macos")).toBe(false);
    for (const system of ["windows", "linux", "other"] as const) {
      expect(isSearchShortcut(press({ ctrlKey: true }), system)).toBe(true);
      expect(isSearchShortcut(press({ metaKey: true }), system)).toBe(false);
      expect(isSearchShortcut(press({ ctrlKey: true, shiftKey: true }), system)).toBe(false);
      expect(isSearchShortcut(press({ ctrlKey: true, altKey: true }), system)).toBe(false);
      expect(isSearchShortcut(press({ ctrlKey: true }, "j"), system)).toBe(false);
    }
  });

  it("moves the active row with the arrows while the keyboard stays in the field, and typing goes on at once", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "maple" } });
    await waitFor(() => expect(screen.getAllByRole("row").length).toBeGreaterThan(2));
    const first = activeRow();
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    expect(activeRow()).not.toBe(first);
    expect(document.activeElement).toBe(field());
    // Typing straight after the arrows: the field takes it, and the list starts over at the best match.
    fireEvent.change(field(), { target: { value: "maple market" } });
    expect((field() as HTMLInputElement).value).toBe("maple market");
    await waitFor(() => expect(double.calls.some((c) => c.text === "maple market")).toBe(true));
    await waitFor(() => expect(activeRow()?.textContent).toContain("Maple Market"));
    // Enter mid-composition is the input method's.
    const opened = vi.fn();
    fireEvent.keyDown(field(), { key: "Enter", isComposing: true, keyCode: 229 });
    expect(opened).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("the best match is the active row as slower groups arrive; one that was moved to keeps its place", async () => {
    const budget = await budgetOpen();
    // The app's own pages answer first; the budget is still being read.
    let state: "loading" | "complete" = "loading";
    double.options.budgetState = () => state;
    const both = () => screen.getAllByRole("row").some((r) => r.textContent?.includes("Groceries"));
    const { unmount } = render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "gro" } });
    await waitFor(() => expect(activeRow()).toBeTruthy());
    expect(both()).toBe(false);
    const early = activeRow()!.textContent!;
    state = "complete";
    await waitFor(() => expect(both()).toBe(true));
    // Nobody chose the row that happened to come first.
    expect(activeRow()).toBe(document.querySelector(".search-row"));
    expect(activeRow()!.textContent).not.toBe(early);
    unmount();

    state = "loading";
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "gro" } });
    await waitFor(() => expect(activeRow()).toBeTruthy());
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    const chosen = activeRow()!.textContent!;
    state = "complete";
    await waitFor(() => expect(both()).toBe(true));
    expect(activeRow()!.textContent).toBe(chosen);
  });

  it("cycles Tab and Shift+Tab through the field, the scope, the chips, Related and Close, inside the dialog", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "groceries" } });
    await waitFor(() => expect(screen.getAllByText("Groceries").length).toBeGreaterThan(0));
    // A suggestion's chip: last month for "last month".
    fireEvent.change(field(), { target: { value: "groceries last month" } });
    await waitFor(() => expect(screen.getByText(/last month:/)).toBeTruthy());
    fireEvent.click(screen.getByText(/last month:/));
    await waitFor(() => expect(document.querySelector(".search-chip-remove")).not.toBeNull());
    fireEvent.change(field(), { target: { value: "groceries" } });
    await waitFor(() => expect(activeRow()?.querySelector(".search-related")).not.toBeNull());
    const dialog = screen.getByRole("dialog");
    const order = [
      field(),
      within(dialog).getByRole("tab", { selected: true }),
      dialog.querySelector<HTMLElement>(".search-chip-remove")!,
      activeRow()!.querySelector<HTMLElement>(".search-related")!,
      within(dialog).getByRole("button", { name: "Close search" }),
    ];
    field().focus();
    for (const next of [...order.slice(1), order[0]]) {
      fireEvent.keyDown(document.activeElement!, { key: "Tab" });
      expect(document.activeElement).toBe(next);
    }
    for (const next of [...order].reverse()) {
      fireEvent.keyDown(document.activeElement!, { key: "Tab", shiftKey: true });
      expect(document.activeElement).toBe(next);
    }
  });

  it("shows the answer's sentence and its period's two endpoints; Related opens links underneath", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "spent on groceries" } });
    await waitFor(() => expect(screen.getByText(/spent across 3 transactions/)).toBeTruthy());
    expect(screen.getByText(/64\.20/)).toBeTruthy();
    expect(screen.getAllByText(/2026-12-01 to 2026-12-31/).length).toBeGreaterThan(0);
    fireEvent.click(activeRow()!.querySelector(".search-related")!);
    expect(screen.getByText("How it adds up")).toBeTruthy();
  });

  it("masks amounts before the first paint while Hide amounts is on; a reveal shows one answer and ends on blur", async () => {
    setAmountsHidden(true);
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "spent on groceries" } });
    await waitFor(() => expect(screen.getByText(/spent across 3 transactions/)).toBeTruthy());
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).not.toMatch(/64\.20/);
    expect(dialog.textContent).toContain("•••");
    expect(within(dialog).getAllByText("Amount hidden").length).toBeGreaterThan(0);
    // Typed text stays readable.
    expect((field() as HTMLInputElement).value).toBe("spent on groceries");
    fireEvent.click(within(dialog).getByRole("button", { name: "Show amounts in this answer" }));
    expect(dialog.textContent).toMatch(/64\.20/);
    // Showing the amounts doesn't open the answer (window check S14: it opened Reports).
    await act(() => new Promise((r) => setTimeout(r, 300)));
    expect(screen.queryByRole("dialog")).toBe(dialog);
    expect(double.calls.filter((c) => c.call === "resolve")).toEqual([]);
    expect(dialog.textContent).toMatch(/64\.20/);
    act(() => void window.dispatchEvent(new Event("blur")));
    expect(dialog.textContent).not.toMatch(/64\.20/);
    // The window in the background: a neutral cover over search.
    expect(dialog.querySelector(".search-cover")).not.toBeNull();
  });

  it("says Matched memo for a memo match while amounts are hidden, without the memo", async () => {
    setAmountsHidden(true);
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "saturday" } });
    await waitFor(() => expect(screen.getByText("Matched memo")).toBeTruthy());
    expect(screen.getByRole("dialog").textContent).not.toContain("Saturday");
    expect(screen.getAllByText(/Memos can hold personal text/).length).toBeGreaterThan(0);
  });

  it("tells two holdings of one symbol apart by their accounts", async () => {
    // Window check S10: VTI in Brokerage A and in Brokerage B read "VTI · Holding" twice.
    const holding = (accountId: string, amount: number) =>
      ({ key: `holding:${accountId}:VTI`, kind: "holding", reason: "exact", title: "VTI", fields: { accountId, amount, labels: { symbol: "VTI" } }, destination: { key: "investments.holding", args: { accountId, symbol: "VTI" } } }) as SearchPage["groups"][number]["hits"][number];
    setSearchTransport({
      ...double,
      query: async (context, request) => {
        const page = await double.query(context, request);
        return request.text === "VTI" ? { ...page, best: undefined, groups: [{ kind: "holdings", hits: [holding("brokerA", 300000), holding("brokerB", 50000)], more: false, state: "complete" }] } : page;
      },
    });
    const budget = await budgetOpen();
    render(<Harness budget={budget} names={{ category: () => undefined, account: (id) => ({ brokerA: "Brokerage A", brokerB: "Brokerage B" })[id] }} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "VTI" } });
    await waitFor(() => expect(screen.getByText(/Brokerage A/)).toBeTruthy());
    expect(screen.getByText(/Brokerage B/)).toBeTruthy();
  });

  it("offers destinations and a suggestion before anything is typed, and only setup and guidance without a budget", async () => {
    const budget = await budgetOpen();
    const { unmount } = render(<Harness budget={budget} page="transactions" accountId="checking" />);
    shortcut();
    const grid = screen.getByRole("grid");
    expect(within(grid).getByText("Search this account's transactions")).toBeTruthy();
    expect(within(grid).getByText("Add transaction")).toBeTruthy();
    expect(within(grid).queryByText(/recent/i)).toBeNull();
    unmount();
    render(<Harness budget={null} branch="library" nav={recordingNav({ hasBudget: false })} />);
    shortcut();
    const titles = [...screen.getByRole("grid").querySelectorAll(".search-title")].map((n) => n.textContent);
    expect(titles).toEqual(["New budget", "Budgets", "Practice budget", "Learn", "Start here"]);
  });

  it("opens the empty field's Needs a category through today, as the engine dates its own", async () => {
    const budget = await budgetOpen();
    const opened: [string, RegisterFilter | undefined][] = [];
    render(<Harness budget={budget} nav={recordingNav({ register: (id, f) => void opened.push([id, f]) })} />);
    shortcut();
    fireEvent.click(within(screen.getByRole("grid")).getByText("Needs a category"));
    await waitFor(() => expect(opened).toEqual([["all", { needsCategoryOn: "2026-12-17" }]]));
  });

  it("with no budget, says no matches and nothing about a budget it couldn't search", async () => {
    // Window check S14, an empty library: "No matches so far. Some of your budget couldn't be
    // searched." and "Try searching again", though there was no budget to search.
    render(<Harness budget={null} branch="library" nav={recordingNav({ hasBudget: false })} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "maple market" } });
    await waitFor(() => expect(screen.getByText("No matches for “maple market”.")).toBeTruthy());
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).not.toMatch(/couldn't be searched|may be missing|Try searching again/);
    fireEvent.change(field(), { target: { value: "budget" } });
    await waitFor(() => expect(within(dialog).getAllByText("New budget").length).toBeGreaterThan(0));
    expect(dialog.textContent).not.toMatch(/may be missing|Try searching again/);
  });

  it("with only filters and no matches, says so without empty quotes", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "groceries last month" } });
    await waitFor(() => expect(screen.getByText(/last month:/)).toBeTruthy());
    fireEvent.click(screen.getByText(/last month:/));
    await waitFor(() => expect(document.querySelector(".search-chip-remove")).not.toBeNull());
    const query = double.query;
    double.query = async (...args) => ({ ...(await query(...args)), best: undefined, groups: [], suggestions: [] });
    fireEvent.change(field(), { target: { value: "" } });
    await waitFor(() => expect(screen.getByText("No matches with these filters.")).toBeTruthy());
    expect(screen.getByRole("dialog").textContent).not.toContain("“”");
  });

  it("doesn't open over an editor, a selection, a tour or a confirmation, and says why", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} guard={() => "Save or cancel the edit first, then search."} />);
    shortcut();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await screen.findByText("Save or cancel the edit first, then search.")).toBeTruthy();
  });

  it("checks a result before it opens: a changed one is asked again in place", async () => {
    double.options.missing = new Set(["mixed"]);
    const budget = await budgetOpen();
    const nav = recordingNav();
    render(<Harness budget={budget} nav={nav} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "saturday" } });
    await waitFor(() => expect(screen.getByText("Maple Market")).toBeTruthy());
    fireEvent.click(screen.getByText("Maple Market"));
    expect(await screen.findByText("That result changed, so search looked again.")).toBeTruthy();
    expect(nav.calls).toEqual([]);
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("reads the shared attention group as it opens one: its members open, and a group that's gone is asked again", async () => {
    const budget = await budgetOpen();
    const read = (members: AttentionGroup["members"]): Attention => ({
      asOfDate: "2026-12-17",
      month: "2026-12",
      through: "2026-12-17",
      complete: true,
      allClear: !members.length,
      groups: [{ kind: "overspent", availability: "complete", count: members.length, destination: "budget.overspent", members }],
    });
    let now = read([{ kind: "category", categoryId: "food", amount: 500 }]);
    const readAttention = vi.fn(async () => now);
    const nav = recordingNav();
    render(<Harness budget={budget} nav={nav} readAttention={readAttention} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "overspent" } });
    await waitFor(() => expect(activeRow()?.textContent).toContain("Overspent categories"));
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(nav.calls).toEqual([["budget", { month: undefined, action: { kind: "view", view: "overspent", categoryIds: ["food"], month: undefined } }]]));
    expect(readAttention).toHaveBeenCalledTimes(1);

    // Covered meanwhile: nothing opens, and search looks again.
    cleanup();
    now = read([]);
    const after = recordingNav();
    render(<Harness budget={budget} nav={after} readAttention={readAttention} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "overspent" } });
    await waitFor(() => expect(activeRow()?.textContent).toContain("Overspent categories"));
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(await screen.findByText("That result changed, so search looked again.")).toBeTruthy();
    expect(after.calls).toEqual([]);
  });

  it("keeps saying why it looked again once the page it asked for is in, until the person types", async () => {
    const budget = await budgetOpen();
    // A group gone by the time it's chosen (the window: "Forecast gaps" on a budget that has none).
    const readAttention = vi.fn(async (): Promise<Attention> => ({
      asOfDate: "2026-12-17",
      month: "2026-12",
      through: "2026-12-17",
      complete: true,
      allClear: true,
      groups: [{ kind: "overspent", availability: "complete", count: 0, destination: "budget.overspent", members: [] }],
    }));
    const nav = recordingNav();
    render(<Harness budget={budget} nav={nav} readAttention={readAttention} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "overspent" } });
    await waitFor(() => expect(activeRow()?.textContent).toContain("Overspent categories"));
    fireEvent.keyDown(field(), { key: "Enter" });
    const notice = "That result changed, so search looked again.";
    expect(await screen.findByText(notice)).toBeTruthy();
    // The query it asked again has answered: the notice still says why the rows are what they are.
    await act(async () => void (await new Promise((r) => setTimeout(r, 400))));
    expect(screen.getByText(notice)).toBeTruthy();
    expect(nav.calls).toEqual([]);
    // Typing is a new search, and the notice goes with it.
    fireEvent.change(field(), { target: { value: "overspent categories" } });
    await waitFor(() => expect(screen.queryByText(notice)).toBeNull());
  });

  it("asks which account when an action needs one, then opens its form", async () => {
    const budget = await budgetOpen();
    const nav = recordingNav();
    render(<Harness budget={budget} nav={nav} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "reconcile" } });
    await waitFor(() => expect(activeRow()?.textContent).toContain("Reconcile"));
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(await screen.findByText("Which account?")).toBeTruthy();
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(nav.calls).toEqual([["dialog", { kind: "reconcile", accountId: "savings" }]]));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("closes with one Escape even with Related open or a group expanded (window follow-up 7)", async () => {
    const budget = await budgetOpen();
    render(<Harness budget={budget} />);
    // Related open on an answer.
    shortcut();
    fireEvent.change(field(), { target: { value: "spent on groceries" } });
    await waitFor(() => expect(screen.getByText(/spent across 3 transactions/)).toBeTruthy());
    fireEvent.click(activeRow()!.querySelector(".search-related")!);
    expect(screen.getByText("How it adds up")).toBeTruthy();
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    // A group expanded with its Show all.
    shortcut();
    fireEvent.change(field(), { target: { value: "budget" } });
    const more = await waitFor(() => {
      const row = screen.getAllByRole("row").find((r) => /Show all/.test(r.textContent ?? ""));
      expect(row).toBeTruthy();
      return row!;
    });
    fireEvent.click(more.querySelector("[role=gridcell]") ?? more);
    await waitFor(() => expect(screen.queryAllByRole("row").some((r) => /Show all/.test(r.textContent ?? ""))).toBe(false));
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("comes back from a result as it was with Back, and closing then puts the window back where search began", async () => {
    const budget = await budgetOpen();
    const restore = vi.fn();
    const trips: boolean[] = [];
    const nav = recordingNav();
    const { rerender } = render(<Harness budget={budget} nav={nav} restore={restore} onTrip={(a) => trips.push(a)} />);
    shortcut();
    fireEvent.change(field(), { target: { value: "maple" } });
    await waitFor(() => expect(screen.getAllByRole("row").length).toBeGreaterThan(3));
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    const chosen = activeRow()!.textContent;
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(trips).toEqual([true]);
    rerender(<Harness budget={budget} nav={nav} restore={restore} onTrip={(a) => trips.push(a)} location="register" />);
    fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
    expect((field() as HTMLInputElement).value).toBe("maple");
    await waitFor(() => expect(activeRow()?.textContent).toBe(chosen));
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(restore).toHaveBeenCalledWith("origin");
    expect(trips).toEqual([true, false]);
  });

  it("comes back with Back to a group shown in full with the rest of the page around it, as it was", async () => {
    const budget = await budgetOpen();
    const nav = recordingNav();
    const { rerender } = render(<Harness budget={budget} nav={nav} />);
    const rows = () => screen.getAllByRole("row").map((r) => r.textContent);
    shortcut();
    fireEvent.change(field(), { target: { value: "in" } });
    const more = await waitFor(() => {
      const row = screen.getAllByRole("row").find((r) => /Show all/.test(r.textContent ?? ""));
      expect(row).toBeTruthy();
      return row!;
    });
    const collapsed = rows().length;
    fireEvent.click(more.querySelector("[role=gridcell]") ?? more);
    // The group's own page in: more rows than it showed, and no Show all.
    await waitFor(() => expect(rows().length).toBeGreaterThanOrEqual(collapsed));
    expect(rows().some((r) => /Show all/.test(r ?? ""))).toBe(false);
    const shown = rows();
    // Go to in full, between Accounts and Learn.
    expect(shown).toEqual(expect.arrayContaining(["Best match", "Accounts", "Go to", "Learn"]));
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    rerender(<Harness budget={budget} nav={nav} location="register" />);
    fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
    expect((field() as HTMLInputElement).value).toBe("in");
    // The whole page again, the group still in full: not that group's page alone.
    await waitFor(() => expect(rows()).toEqual(shown));
  });
});

describe("names", () => {
  it("names a subcategory subject by its child, which the engine sends resolved", () => {
    const b = {
      categories: [{ id: "food", name: "Groceries" }, { id: "home", name: "Household" }],
      accounts: [],
      subcategories: [{ id: "fruit", categoryId: "food", name: "Fruit" }],
    } as unknown as IndexedBudget;
    // As every list names a child: each name isolated for bidirectional text.
    expect(childPath(b, "food", "fruit")).toBe("\u2068Groceries\u2069 › \u2068Fruit\u2069");
    expect(childPath(b, "home", "fruit")).toBeUndefined();
    expect(childPath(b, "food", "gone")).toBeUndefined();
  });
});
