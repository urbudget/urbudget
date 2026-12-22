// Search UrBudget's release checks on the desktop that the dialog, host and session tests left open
// (Request 57): S12 freshness (midnight, a budget switch with the same ids, an edit during a slow
// query), S14 Hide amounts switched on mid-search, and S06 the launcher's shortcut at every width.
// Against the typed double (double.ts), never the network.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { setPref } from "../prefs";
import { resetPrivacyForTests, setAmountsHidden } from "../privacy";
import type { Budget } from "../types";
import { ToastProvider } from "../ui";
import type { SearchContext, SearchPage, SearchRequest } from "./contract";
import { createDouble, type SearchDouble } from "./double";
import type { SearchNav } from "./routes";
import { SearchHost, SearchLauncher, type SearchHostProps } from "./SearchHost";
import { setSearchTransport, type SearchTransport } from "./transport";

const nav = { hasBudget: true, accounts: () => [], helpPage: () => "budget" } as unknown as SearchNav;
function Harness(props: Partial<SearchHostProps>) {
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
    names: { category: () => undefined, account: (id) => ({ checking: "Checking" })[id] },
    children: <SearchLauncher variant="field" />,
    ...props,
  };
  return (
    <ToastProvider>
      <SearchHost {...host} />
    </ToastProvider>
  );
}
const demo = async (): Promise<Budget> => (await import("../demo.fixture")).demoBudget();
const field = () => screen.getByRole("combobox", { name: "Search UrBudget" });
const shortcut = () => fireEvent.keyDown(window, { key: "k", ctrlKey: true });
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * The double behind a recording transport: each query's context is kept, and each page's best row
 * is labelled with the day and budget it was asked for, so the test can see whose page is showing.
 */
function labelled(double: SearchDouble) {
  const contexts: SearchContext[] = [];
  const transport: SearchTransport = {
    ...double,
    query: async (context: SearchContext, request: SearchRequest): Promise<SearchPage> => {
      contexts.push(context);
      const page = await double.query(context, request);
      const label = ` @${context.calculation.asOfDate} ${context.budget?.id ?? "none"} ${context.language}`;
      return page.best ? { ...page, best: { ...page.best, title: page.best.title + label } } : page;
    },
  };
  return { transport, contexts };
}

let double: SearchDouble;
beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  resetPrivacyForTests();
});
afterEach(() => {
  cleanup();
  setPref("language", "en");
  setSearchTransport(null);
  setAmountsHidden(false);
  resetPrivacyForTests();
});

it("S12: past midnight an open search asks again as of the new day, and a reply for the day before is never shown", async () => {
  // The first answer for "maple" is slow: it arrives after midnight has passed.
  double = createDouble({ delay: (call, r) => (call === "query" && r?.text === "maple" && r.request < 3 ? 60 : 0) });
  const { transport, contexts } = labelled(double);
  setSearchTransport(transport);
  const budget = await demo();
  const view = render(<Harness budget={budget} today="2026-12-17" />);
  shortcut();
  fireEvent.change(field(), { target: { value: "maple" } });
  await waitFor(() => expect(contexts.length).toBeGreaterThan(0));
  view.rerender(<Harness budget={budget} today="2026-12-18" />);
  await waitFor(() => expect(screen.getByText(/@2026-12-18 b1/)).toBeTruthy());
  await sleep(100);
  expect(screen.queryByText(/@2026-12-17/)).toBeNull();
  expect(contexts.at(-1)!.calculation).toEqual({ viewMonth: "2026-12", asOfMonth: "2026-12", asOfDate: "2026-12-18" });
  // The session was brought up to the new day before it was asked.
  expect(double.calls.some((c) => c.call === "refresh")).toBe(true);
});

it("S12: switching to a budget with the same ids during a slow query closes the old session and never shows its reply", async () => {
  double = createDouble({ delay: (call, r) => (call === "query" && r?.text === "maple" ? 60 : 0) });
  const { transport, contexts } = labelled(double);
  setSearchTransport(transport);
  const first = await demo();
  // Another budget whose records carry the very same ids.
  const second: Budget = { ...(await demo()), name: "Another budget" };
  const view = render(<Harness budget={first} budgetId="b1" token="b1:1" />);
  shortcut();
  fireEvent.change(field(), { target: { value: "maple" } });
  await waitFor(() => expect(contexts.length).toBe(1));
  const oldSession = [...double.sessions.keys()][0];
  view.rerender(<Harness budget={second} budgetId="b2" token="b2:1" />);
  // Another budget ends the search: the dialog and its session go.
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(double.sessions.has(oldSession)).toBe(false));
  await sleep(100);
  expect(screen.queryByText(/@2026-12-17 b1/)).toBeNull();
  // Searching again asks the new budget's own session.
  shortcut();
  fireEvent.change(field(), { target: { value: "maple m" } });
  await waitFor(() => expect(screen.getByText(/@2026-12-17 b2/)).toBeTruthy());
  expect(screen.queryByText(/ b1/)).toBeNull();
  expect(contexts.at(-1)!.budget?.id).toBe("b2");
});

it("S12: an edit during a slow query drops the earlier reply and asks again with the edit's records", async () => {
  double = createDouble({ delay: (call, r) => (call === "query" && r?.text === "maple" && r.request < 3 ? 60 : 0) });
  const { transport } = labelled(double);
  setSearchTransport(transport);
  const before = await demo();
  const view = render(<Harness budget={before} />);
  shortcut();
  fireEvent.change(field(), { target: { value: "maple" } });
  await waitFor(() => expect(double.calls.some((c) => c.call === "query")).toBe(true));
  // An edit (or an undo, a sync, a rename): a new budget object, the same saved token.
  const after: Budget = { ...before, name: "Renamed" };
  view.rerender(<Harness budget={after} />);
  await waitFor(() => expect(double.calls.some((c) => c.call === "refresh")).toBe(true));
  const refresh = double.calls.find((c) => c.call === "refresh")!;
  expect(refresh.baseToken).toBe("b1:1");
  expect(refresh.patch).toMatchObject({ name: "Renamed" });
  await sleep(100);
  // Only one page is showing, the one asked after the refresh.
  const queries = double.calls.filter((c) => c.call === "query");
  expect(queries.length).toBeGreaterThanOrEqual(2);
  expect(screen.getAllByText(/@2026-12-17 b1/)).toHaveLength(1);
});

it("S13: two quick language switches during a slow query show only the last language's page; in Arabic the scope arrows run right to left", async () => {
  setPref("language", "en");
  double = createDouble({ delay: (call, r) => (call === "query" && r?.text === "maple" && r.request < 3 ? 60 : 0) });
  const { transport, contexts } = labelled(double);
  setSearchTransport(transport);
  const budget = await demo();
  const view = render(<Harness budget={budget} />);
  shortcut();
  fireEvent.change(field(), { target: { value: "maple" } });
  await waitFor(() => expect(contexts.length).toBe(1));
  // App renders again on each switch (useLanguage); here the test does.
  act(() => setPref("language", "ar"));
  view.rerender(<Harness budget={budget} />);
  act(() => setPref("language", "en"));
  view.rerender(<Harness budget={budget} />);
  await waitFor(() => expect(screen.getByText(/@2026-12-17 b1 en/)).toBeTruthy());
  await sleep(100);
  expect(screen.getAllByText(/@2026-12-17 b1/)).toHaveLength(1);
  expect(screen.queryByText(/ b1 ar/)).toBeNull();
  // The session's language epoch moved on with each switch: the page before them is refused.
  expect(contexts.at(-1)!.language).toBe("en");
  // Arabic: the window right to left, and the scope tabs' arrows with it.
  act(() => setPref("language", "ar"));
  view.rerender(<Harness budget={budget} />);
  await waitFor(() => expect(screen.getByText(/@2026-12-17 b1 ar/)).toBeTruthy());
  expect(document.documentElement.dir).toBe("rtl");
  const tabs = screen.getAllByRole("tab");
  const selected = () => tabs.findIndex((tab) => tab.getAttribute("aria-selected") === "true");
  expect(selected()).toBe(0);
  tabs[0].focus();
  fireEvent.keyDown(tabs[0], { key: "ArrowLeft" });
  expect(selected()).toBe(1);
  expect(document.activeElement).toBe(tabs[1]);
  fireEvent.keyDown(tabs[1], { key: "ArrowRight" });
  expect(selected()).toBe(0);
});

it("S14: Hide amounts switched on mid-search masks the figures and withholds memo text; the typed bounds stay readable", async () => {
  double = createDouble();
  setSearchTransport(double);
  const budget = await demo();
  render(<Harness budget={budget} />);
  shortcut();
  fireEvent.change(field(), { target: { value: "saturday" } });
  await waitFor(() => expect(screen.getByText("Saturday")).toBeTruthy());
  const dialog = screen.getByRole("dialog");
  expect(dialog.textContent).toMatch(/72\.40/);
  act(() => setAmountsHidden(true));
  await waitFor(() => expect(screen.getByText("Matched memo")).toBeTruthy());
  expect(dialog.textContent).not.toContain("Saturday");
  expect(dialog.textContent).not.toMatch(/72\.40/);
  expect(dialog.textContent).toContain("•••");
  // The person's own input stays as typed, bounds included.
  fireEvent.change(field(), { target: { value: ">50 <100" } });
  expect((field() as HTMLInputElement).value).toBe(">50 <100");
  act(() => setAmountsHidden(false));
  fireEvent.change(field(), { target: { value: "saturday" } });
  await waitFor(() => expect(screen.getByText("Saturday")).toBeTruthy());
});

it("S06: the sidebar field and the top row name the shortcut in their tooltip and description, as the collapsed magnifier does", () => {
  setSearchTransport(createDouble());
  render(
    <Harness>
      <SearchLauncher variant="field" />
      <SearchLauncher variant="top" />
      <SearchLauncher variant="icon" />
    </Harness>,
  );
  const launchers = screen.getAllByRole("button", { name: "Search UrBudget" });
  expect(launchers).toHaveLength(3);
  for (const launcher of launchers) {
    expect(launcher.getAttribute("title")).toBe("Search UrBudget (Ctrl+K)");
    expect(launcher.getAttribute("aria-keyshortcuts")).toBe("Control+K");
  }
});
