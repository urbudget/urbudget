// S12 on the desktop, in the whole window (Request 57): from a report's filtered drill-down, open
// search twice, visit a lesson, come back to search as it was, and close it back onto the
// drill-down with the report's own Back intact. Also: the shortcut never discards an inline draft.
// The engine is the typed double (double.ts); the report is a stand-in with a state of its own.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { demoBudget } from "../demo.fixture";
import { engineSummary } from "../summary.fixture";

vi.mock("../useBudget", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../useBudget")>()),
  useBudget: () => ({
    budget: budgetOnce(),
    summary: engineSummary(),
    displaySummary: null,
    calculationError: "",
    retryCalculation: vi.fn(),
    sync: "pending",
    error: "",
    metadata: null,
    edit: vi.fn(),
    transform: vi.fn(),
    canUndo: false,
    undo: vi.fn(),
    fetchDatabase: vi.fn(),
    dirty: () => false,
    setExitTask: () => {},
    setExitDrain: () => {},
    refreshDatabase: vi.fn(),
    canAdoptIncoming: () => true,
    edits: { done: [], undone: [] },
    lastEdit: () => null,
  }),
}));
// One budget object for the window, as the real hook keeps it between renders.
const kept = vi.hoisted(() => ({ budget: null as unknown }));
const budgetOnce = () => (kept.budget ??= demoBudget()) as ReturnType<typeof demoBudget>;
vi.mock("../updates", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../updates")>()),
  useAutomaticUpdate: () => {},
}));
vi.mock("../assistant/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../assistant/api")>();
  const status = { provider: "chatgpt", ready: true, account: null, model: null, shareMemos: true, keepHistory: true, planNoticeSeen: true,
    noticeDue: false, hasOpenaiKey: false, hasAnthropicKey: false, storage: null, signingIn: false, mcp: { command: "", args: [], config: {} } };
  return { ...actual, assistant: { ...actual.assistant, status: vi.fn(async () => status), onEvent: vi.fn(async () => () => {}) } };
});
const shown = vi.hoisted(() => ({ mounts: 0, opens: [] as unknown[] }));
vi.mock("../Reports", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../Reports")>();
  return {
    ...actual,
    warmReports: () => () => {},
    Reports: ({ onInspect, away, open }: Parameters<typeof actual.Reports>[0]) => {
      const [count, setCount] = useState(0);
      useEffect(() => {
        shown.mounts++;
        shown.opens.push(open);
      }, []);
      return (
        <div className="page" data-testid="reports" hidden={away}>
          <button onClick={() => setCount(count + 1)}>Pressed {count}</button>
          <button onClick={() => onInspect({ reportQuery: { accountIds: new Set(), categoryIds: new Set(["rent"]), from: "2026-10-01", to: "2026-10-31" } }, "Rent")}>
            Open register
          </button>
        </div>
      );
    },
  };
});
import App from "../App";
import { ToastProvider } from "../ui";
import { createDouble, type SearchDouble } from "./double";
import { setSearchTransport } from "./transport";

let double: SearchDouble;
beforeEach(() => {
  sessionStorage.clear();
  localStorage.clear();
  shown.mounts = 0;
  shown.opens = [];
  kept.budget = null;
  double = createDouble();
  setSearchTransport(double);
});
afterEach(() => {
  cleanup();
  setSearchTransport(null);
});

const header = () => document.querySelector<HTMLElement>(".app-header")!;
const back = () => within(header()).queryByRole("button", { name: /^Back to / });
const field = () => screen.queryByRole("combobox", { name: "Search UrBudget" }) as HTMLInputElement | null;
const shortcut = () => fireEvent.keyDown(window, { key: "k", ctrlKey: true });

it("S12: from a filtered report drill-down, searches twice, visits a lesson and comes back", async () => {
  render(
    <ToastProvider>
      <App />
    </ToastProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  fireEvent.click(screen.getByRole("button", { name: "Pressed 0" }));
  fireEvent.click(screen.getByRole("button", { name: "Open register" }));
  expect(back()?.textContent).toBe("Back to Rent");

  // First search: the sidebar's launcher, closed again with nothing changed.
  const launcher = document.querySelector<HTMLElement>(".sidebar .search-launcher")!;
  expect(launcher).toBeTruthy();
  fireEvent.click(launcher);
  expect(document.activeElement).toBe(field());
  fireEvent.keyDown(field()!, { key: "Escape" });
  expect(field()).toBeNull();
  await waitFor(() => expect(document.activeElement).toBe(launcher));
  expect(back()?.textContent).toBe("Back to Rent");

  // Second search: the shortcut, Learn, a lesson.
  shortcut();
  fireEvent.click(within(screen.getByRole("tablist")).getByRole("tab", { name: "Learn" }));
  fireEvent.change(field()!, { target: { value: "numbers" } });
  await waitFor(() => expect(screen.getByText("Three numbers on every category")).toBeTruthy());
  const guide: unknown[] = [];
  const listen = (e: Event) => guide.push((e as CustomEvent).detail);
  window.addEventListener("lb:guide:open", listen);
  fireEvent.keyDown(field()!, { key: "Enter" });
  await waitFor(() => expect(field()).toBeNull());
  window.removeEventListener("lb:guide:open", listen);
  // A preview: no practice, nothing recorded by opening it.
  expect(guide).toEqual([{ open: "learn", lesson: "numbers", glossary: false, practice: false }]);
  // The lesson plays over the drill-down; close it the way a person would.
  const lesson = document.querySelector(".modal");
  if (lesson) fireEvent.keyDown(document, { key: "Escape" });
  await waitFor(() => expect(document.querySelector(".modal")).toBeNull());

  // Back: search as it was.
  await act(async () => void (await new Promise((r) => setTimeout(r, 450))));
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(field()?.value).toBe("numbers");
  expect(within(screen.getByRole("tablist")).getByRole("tab", { selected: true }).textContent).toBe("Learn");
  await waitFor(() => expect(screen.getByText("Three numbers on every category")).toBeTruthy());

  // Closing it puts the window back where search began: the drill-down, its report's Back, the report's state.
  fireEvent.keyDown(field()!, { key: "Escape" });
  expect(field()).toBeNull();
  expect(back()?.textContent).toBe("Back to Rent");
  expect((screen.getByTestId("reports") as HTMLElement).hidden).toBe(true);
  fireEvent.click(back()!);
  expect(screen.getByRole("button", { name: "Pressed 1" })).toBeTruthy();
  expect(shown.mounts).toBe(1);
  // Nothing of the search was stored.
  expect(JSON.stringify({ ...localStorage })).not.toContain("numbers");
  expect(JSON.stringify({ ...sessionStorage })).not.toContain("numbers");
  expect(JSON.stringify(history.state ?? null)).not.toContain("numbers");
});

it("doesn't open over an inline edit, and keeps its draft", async () => {
  render(
    <ToastProvider>
      <App />
    </ToastProvider>,
  );
  fireEvent.click(screen.getAllByRole("button").find((b) => b.querySelector(".account-name")?.textContent === "Savings")!);
  fireEvent.click(document.querySelector('[data-tour="transactions-add"]')!);
  const editor = within(document.querySelector<HTMLElement>(".reg-editor")!);
  const memo = editor.getByLabelText("Memo") as HTMLInputElement;
  fireEvent.change(memo, { target: { value: "Still editing" } });
  shortcut();
  expect(field()).toBeNull();
  expect(await screen.findByText("Save or cancel the edit first, then search.")).toBeTruthy();
  expect(editor.getByDisplayValue("Still editing").isConnected).toBe(true);
});

it("goes from a result to its page, and Back returns to search; going elsewhere ends the trip and the session", async () => {
  render(
    <ToastProvider>
      <App />
    </ToastProvider>,
  );
  shortcut();
  fireEvent.change(field()!, { target: { value: "keyboard" } });
  await waitFor(() => expect(screen.getByText("Keyboard shortcuts")).toBeTruthy());
  fireEvent.keyDown(field()!, { key: "Enter" });
  await waitFor(() => expect(header().textContent).toContain("Settings"));
  await act(async () => void (await new Promise((r) => setTimeout(r, 450))));
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(field()?.value).toBe("keyboard");
  fireEvent.keyDown(field()!, { key: "Escape" });
  // Closed after a result: back where search was opened.
  expect(header().textContent).not.toContain("Settings");
  expect(document.querySelector("[aria-current=page]")?.textContent).toContain("Budget");
  // Another trip, then somewhere else: the session goes.
  shortcut();
  fireEvent.change(field()!, { target: { value: "keyboard" } });
  await waitFor(() => expect(screen.getByText("Keyboard shortcuts")).toBeTruthy());
  fireEvent.keyDown(field()!, { key: "Enter" });
  await waitFor(() => expect(header().textContent).toContain("Settings"));
  await act(async () => void (await new Promise((r) => setTimeout(r, 450))));
  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  await waitFor(() => expect(double.calls.at(-1)?.call).toBe("close"));
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(field()).toBeNull();
});

it("opens Reports where a result says once: Reports opened again later doesn't go back to that search's report", async () => {
  // The whole window renders in jsdom: waits are sized for a busy machine.
  render(
    <ToastProvider>
      <App />
    </ToastProvider>,
  );
  shortcut();
  fireEvent.change(field()!, { target: { value: "Spending by Category" } });
  await waitFor(() => expect(screen.getAllByText("Spending by Category").length).toBeGreaterThan(0), { timeout: 10_000 });
  fireEvent.keyDown(field()!, { key: "Enter" });
  await waitFor(() => expect(shown.mounts).toBe(1), { timeout: 10_000 });
  expect(shown.opens[0]).toMatchObject({ place: "spending", view: "categories" });
  // Somewhere else, which ends the trip, then Reports again from the sidebar.
  await act(async () => void (await new Promise((r) => setTimeout(r, 450))));
  fireEvent.click(screen.getByRole("button", { name: "Budget" }));
  await waitFor(() => expect(screen.queryByTestId("reports")).toBeNull(), { timeout: 10_000 });
  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  await waitFor(() => expect(shown.mounts).toBe(2), { timeout: 10_000 });
  expect(shown.opens[1]).toBeUndefined();
}, 60_000);
