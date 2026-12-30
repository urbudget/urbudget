// Settings › Import opens whole: once what it's connected to is read, not in parts as each answer arrives.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { Cloud } from "./cloud";
import type { SimpleFinStatus } from "./simplefin";
import type { Updates } from "./updates";
import { demoBudget } from "./demo.fixture";

const status = vi.hoisted(() => vi.fn());
vi.mock("./bridge", () => ({ desktop: true, api: { backupRetention: async () => 5, listBackups: async () => [] }, engineRead: async () => ({ total: 0, items: [] }) }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "1.2.1" }));
vi.mock("./simplefin", () => ({ simplefin: { status } }));
import { SettingsPage } from "./SettingsPage";
import { SLOW_MS, ToastProvider, forgetPages } from "./ui";

afterEach(() => {
  cleanup();
  forgetPages();
  vi.useRealTimers();
});

const connected: SimpleFinStatus = { store: "Keychain", connected: false, accounts: [], messages: [], requestsToday: 0, dailyLimit: 20 } as SimpleFinStatus;
function open(initialTab: "general" | "import") {
  render(<ToastProvider><SettingsPage
    budget={demoBudget()} sync="saved" syncLabel="Saved" metadata={null}
    edit={vi.fn()} transform={vi.fn()} onBankImport={vi.fn()} flush={vi.fn(async () => true)} onReload={vi.fn()} onExport={vi.fn()}
    onImportFile={vi.fn()} onRestoreBackup={vi.fn()} importYnab={vi.fn()} resolveYnab={vi.fn()} acceptYnab={vi.fn()} openBudget={vi.fn()}
    onBankSync={vi.fn()} theme="system" setTheme={vi.fn()} onResetLayout={vi.fn()}
    initialTab={initialTab} cloud={{} as Cloud} updates={{} as Updates} onInstallUpdate={vi.fn()}
    budgetId="import-test" isClean={() => true}
  /></ToastProvider>);
}
const tab = () => document.querySelector("main, .page")!.textContent!;

it("keeps the tab before it until Import has all its parts", async () => {
  let answer!: (s: SimpleFinStatus) => void;
  status.mockImplementation(() => new Promise((resolve) => void (answer = resolve)));
  open("general");
  const before = tab();
  fireEvent.click(screen.getByRole("tab", { name: "Import" }));
  expect(tab()).toBe(before);
  await act(async () => answer(connected));
  expect(tab()).not.toBe(before);
  expect(tab()).toContain("SimpleFIN");
});

it("opened on Import from elsewhere, shows nothing in part, and doesn't wait for long", async () => {
  vi.useFakeTimers();
  status.mockImplementation(() => new Promise(() => {}));
  open("import");
  const before = tab();
  await act(async () => { await vi.advanceTimersByTimeAsync(SLOW_MS + 50); });
  expect(tab().length).toBeGreaterThan(before.length);
});
