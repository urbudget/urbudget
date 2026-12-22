import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { demoBudget } from "./demo.fixture";
import { engineSummary } from "./summary.fixture";

// A page opened from a report is that report's child: Back returns to the report as it was.
vi.mock("./useBudget", async (importOriginal) => ({
  ...await importOriginal<typeof import("./useBudget")>(),
  useBudget: () => ({
    budget: demoBudget(),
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
vi.mock("./updates", async (importOriginal) => ({
  ...await importOriginal<typeof import("./updates")>(),
  useAutomaticUpdate: () => {},
}));
vi.mock("./assistant/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./assistant/api")>();
  const status = { provider: "chatgpt", ready: true, account: null, model: null, shareMemos: true, keepHistory: true, planNoticeSeen: true,
    noticeDue: false, hasOpenaiKey: false, hasAnthropicKey: false, storage: null, signingIn: false, mcp: { command: "", args: [], config: {} } };
  return { ...actual, assistant: { ...actual.assistant, status: vi.fn(async () => status), onEvent: vi.fn(async () => () => {}) } };
});
// The reports themselves stand in as a page with a little state of its own, to see it kept.
const shown = vi.hoisted(() => ({ mounts: 0 }));
vi.mock("./Reports", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./Reports")>();
  return {
    ...actual,
    warmReports: () => () => {},
    Reports: ({ onOpenAccount, onInspect, away }: Parameters<typeof actual.Reports>[0]) => {
      const [count, setCount] = useState(0);
      useEffect(() => {
        shown.mounts++;
      }, []);
      return (
        <div className="page" data-testid="reports" hidden={away}>
          <button onClick={() => setCount(count + 1)}>Pressed {count}</button>
          <button onClick={() => onOpenAccount?.("savings", "Balance sheet")}>Open Savings</button>
          <button onClick={() => onInspect({ reportQuery: { accountIds: new Set(), categoryIds: new Set(["rent"]), from: "2026-10-01", to: "2026-10-31" } }, "Rent")}>Open register</button>
        </div>
      );
    },
  };
});
import App from "./App";
import { ToastProvider } from "./ui";

beforeEach(() => {
  sessionStorage.clear();
  shown.mounts = 0;
});
afterEach(cleanup);

const header = () => document.querySelector(".app-header")!;
const back = () => within(header() as HTMLElement).queryByRole("button", { name: /^Back to / });
const current = () => [...document.querySelectorAll("[aria-current=page]")].map((n) => n.querySelector(".account-name, span")?.textContent ?? n.textContent);
const sidebarAccount = (name: string) =>
  screen.getAllByRole("button").find((b) => b.querySelector(".account-name")?.textContent === name)!;
const openReports = () => {
  render(<ToastProvider><App /></ToastProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  // Some state of the report's own, to find again after Back.
  fireEvent.click(screen.getByRole("button", { name: "Pressed 0" }));
};

it("opens an account from a report with a way back to it, and keeps the report as it was", () => {
  openReports();
  fireEvent.click(screen.getByRole("button", { name: "Open Savings" }));
  expect(back()?.textContent).toBe("Back to Balance sheet");
  expect(header().querySelector("h1")?.textContent).toBe("Savings");
  // The account is the report's child, so Reports stays chosen in the sidebar.
  expect(current()).toEqual(["Reports"]);
  expect((screen.getByTestId("reports") as HTMLElement).hidden).toBe(true);
  fireEvent.click(back()!);
  expect((screen.getByTestId("reports") as HTMLElement).hidden).toBe(false);
  expect(screen.getByRole("button", { name: "Pressed 1" })).toBeTruthy();
  expect(shown.mounts).toBe(1);
  expect(back()).toBeNull();
});

it("goes back with Alt+Left and the mouse's back button, and not while typing", () => {
  openReports();
  fireEvent.click(screen.getByRole("button", { name: "Open Savings" }));
  const search = document.createElement("input");
  document.body.append(search);
  fireEvent.keyDown(search, { key: "ArrowLeft", altKey: true });
  expect(back()).toBeTruthy();
  search.remove();
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(back()).toBeNull();
  expect(screen.getByRole("button", { name: "Pressed 1" })).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "Open register" }));
  expect(back()?.textContent).toBe("Back to Rent");
  fireEvent.mouseDown(window, { button: 3 });
  fireEvent.mouseUp(window, { button: 3 });
  expect(back()).toBeNull();
  expect((screen.getByTestId("reports") as HTMLElement).hidden).toBe(false);
});

it("keeps the transaction draft until the editor closes, even if focus leaves the field", () => {
  openReports();
  fireEvent.click(screen.getByRole("button", { name: "Open Savings" }));
  fireEvent.click(document.querySelector('[data-tour="transactions-add"]')!);
  const editor = within(document.querySelector<HTMLElement>(".reg-editor")!);
  const memo = editor.getByLabelText("Memo") as HTMLInputElement;
  memo.focus();
  fireEvent.change(memo, { target: { value: "Still editing" } });
  fireEvent.mouseDown(memo, { button: 3 });
  fireEvent.mouseUp(memo, { button: 3 });
  expect(memo.isConnected).toBe(true);

  memo.blur();
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect((back() as HTMLButtonElement).disabled).toBe(true);
  expect(editor.getByDisplayValue("Still editing").isConnected).toBe(true);
  fireEvent.click(editor.getByRole("button", { name: "Cancel" }));
  fireEvent.click(back()!);
  expect(screen.getByRole("button", { name: "Pressed 1" })).toBeTruthy();
});

it("shows no way back on an account opened from the sidebar, and drops it on leaving for another page", () => {
  openReports();
  fireEvent.click(sidebarAccount("Savings"));
  expect(back()).toBeNull();
  expect(screen.queryByTestId("reports")).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  fireEvent.click(screen.getByRole("button", { name: "Open Savings" }));
  expect(back()).toBeTruthy();
  fireEvent.click(sidebarAccount("Everyday account"));
  expect(back()).toBeNull();
  expect(header().querySelector("h1")?.textContent).toBe("Everyday account");
  expect(screen.queryByTestId("reports")).toBeNull();
  // With nothing to go back to, Alt+Left does nothing.
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(header().querySelector("h1")?.textContent).toBe("Everyday account");
});
