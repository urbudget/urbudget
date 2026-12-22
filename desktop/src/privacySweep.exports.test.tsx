// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December exports ask first. The
// subcategory breakdown's CSV joins the report, investment and register exports: while amounts are
// hidden each asks "Export real amounts?" before the engine writes a file, and no is a cancel.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";

// The app's answers: an export's file, and no budget saved yet.
const tauri = vi.hoisted(() => ({
  invoke: vi.fn(async (command: string) => (command.startsWith("export_") ? "/Users/pat/Downloads/export.csv" : command === "load_budget" ? { budget: null } : null)),
}));
vi.mock("@tauri-apps/api/core", async () => {
  const { envelope } = await import("./envelope.fixture");
  return {
    // The runtime's methods arrive by name, as `engine_call` hands them on.
    invoke: (command: string, args?: { method: string; params: Record<string, unknown> }) =>
      command === "engine_call" ? envelope(() => tauri.invoke(args!.method)) : tauri.invoke(command),
    isTauri: () => false,
  };
});
import { api, type ReportFilter } from "./bridge";
import { PrivacyPrompt } from "./PrivacyPrompt";
import { demoBudget } from "./demo.fixture";

beforeEach(freshPrivacy);
afterEach(() => {
  cleanup();
  resetPrivacy();
});

const filter = { from: "2026-10", to: "2026-10", accountIds: [], categoryIds: [] } as unknown as ReportFilter;
const request = { from: "2026-10", to: "2026-10", accountIds: [], categoryIds: [], parentCategoryId: "groceries" };
const exports: [string, string, (b: ReturnType<typeof demoBudget>) => Promise<string | null>][] = [
  ["a category's subcategories", "export_subcategories", (b) => api.exportSubcategories(b, request)],
  ["the reports", "export_reports", (b) => api.exportReports(b, filter)],
  ["the investments report", "export_investments", (b) => api.exportInvestments(b, filter)],
  ["the register", "export_transactions", (b) => api.exportTransactions(b, null, null)],
];
const wrote = (command: string) => tauri.invoke.mock.calls.filter(([c]) => c === command).length;

it.each(exports)("asks before exporting %s while hidden, and writes nothing on a no", async (_name, command, run) => {
  hideAmounts(true);
  render(<PrivacyPrompt />);
  const budget = demoBudget();
  const declined = run(budget);
  fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
  expect(await declined).toBeNull();
  expect(wrote(command)).toBe(0);
  const accepted = run(budget);
  expect(await screen.findByRole("dialog", { name: "Export real amounts?" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Export" }));
  expect(await accepted).toBe("/Users/pat/Downloads/export.csv");
  expect(wrote(command)).toBe(1);
});

it("exports without asking while amounts show", async () => {
  hideAmounts(false);
  render(<PrivacyPrompt />);
  expect(await api.exportSubcategories(demoBudget(), request)).toBe("/Users/pat/Downloads/export.csv");
  expect(screen.queryByRole("dialog")).toBeNull();
});
