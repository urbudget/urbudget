import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { budgetAccess } from "./budgetAccess";
import { useCloud, type OpenBudget } from "./cloud";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), sync: vi.fn(), activeId: "a" }));
// The window asks every account and sync method through `engine_call`; the mock sees each by its name.
vi.mock("@tauri-apps/api/core", async () => {
  const { envelope } = await import("./envelope.fixture");
  return {
    invoke: (command: string, args?: { method: string; params: Record<string, unknown> }) =>
      command === "engine_call" ? envelope(() => mocks.invoke(args!.method, args!.params)) : mocks.invoke(command, args),
  };
});
vi.mock("./bridge", () => ({
  desktop: true,
  api: { library: async () => ({ activeId: mocks.activeId, entries: [{ id: "a" }, { id: "b" }] }) },
}));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.clearAllMocks();
  mocks.activeId = "a";
});

function start() {
  let wake!: (result: { wake: boolean }) => void;
  mocks.invoke.mockImplementation(
    async (name: string, params?: { openClean: boolean }) => {
      if (name === "cloud_status")
        return {
          email: "qa@example.test",
          sync: { protocol: 2, unlocked: true, enabled: true },
        };
      if (name === "sync_now") return mocks.sync(params?.openClean);
      if (name === "sync_wait")
        return new Promise((resolve) => {
          wake = resolve;
        });
      throw Error(name);
    },
  );
  mocks.sync.mockImplementation((clean: boolean) => ({
    changedBudgets: clean ? [{ id: "a", revision: "2" }] : [],
    budgets: [{ id: "a", state: clean ? "downloaded" : "waiting" }],
  }));
  const fetchDatabase = vi.fn(async () => {});
  const hook = renderHook(
    ({ clean, token }) =>
      useCloud({
        token,
        canAdoptIncoming: () => clean,
        sync: "saved",
        budgetId: "a",
        operation: "",
        dirty: () => !clean,
        fetchDatabase,
      } satisfies OpenBudget),
    { initialProps: { clean: false, token: "1" } },
  );
  return { hook, fetchDatabase, send: () => wake({ wake: true }) };
}

it("retries an observed but deferred head when the form closes, without another server event", async () => {
  const { hook, fetchDatabase } = start();
  await waitFor(() => expect(mocks.sync).toHaveBeenCalledWith(false));
  expect(fetchDatabase).not.toHaveBeenCalled();
  hook.rerender({ clean: true, token: "1" });
  await waitFor(() => expect(fetchDatabase).toHaveBeenCalledOnce());
  expect(mocks.sync).toHaveBeenCalledTimes(2);
});

it("keeps the 30 second repair timer running when the live listener is silent", async () => {
  vi.useFakeTimers();
  const { hook, fetchDatabase } = start();
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(mocks.sync).toHaveBeenCalledOnce();
  hook.rerender({ clean: true, token: "2" });
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(mocks.sync).toHaveBeenCalledTimes(2);
  hook.rerender({ clean: true, token: "1" });
  await act(() => vi.advanceTimersByTimeAsync(29_999));
  expect(fetchDatabase).not.toHaveBeenCalled();
  await act(() => vi.advanceTimersByTimeAsync(1));
  expect(mocks.sync).toHaveBeenCalledTimes(3);
  expect(fetchDatabase).toHaveBeenCalledOnce();
});

it("delivers native wakes to the active renderer without scheduling a second upload for a reload", async () => {
  const { hook, send, fetchDatabase } = start();
  await waitFor(() => expect(mocks.sync).toHaveBeenCalledWith(false));
  hook.rerender({ clean: true, token: "2" });
  await waitFor(() => expect(mocks.sync).toHaveBeenCalledWith(true));
  expect(fetchDatabase).not.toHaveBeenCalled();
  hook.rerender({ clean: true, token: "1" });
  await act(async () => send());
  await waitFor(() => expect(fetchDatabase).toHaveBeenCalledOnce());
  expect(mocks.sync).toHaveBeenCalledTimes(3);
});

it("marks automatic wakes separately from explicit flushes", async () => {
  const { hook, send } = start();
  await waitFor(() => expect(mocks.sync).toHaveBeenCalledOnce());
  await act(async () => send());
  expect(mocks.invoke.mock.calls.filter(([name]) => name === "sync_now").map(([, params]) => params.automatic)).toEqual([true, true]);
  await act(async () => { await hook.result.current.syncNow(); });
  expect(mocks.invoke).toHaveBeenCalledWith("sync_now", { openClean: false, automatic: false });
});

it("lets a budget just switched to be edited when no one is signed in", async () => {
  mocks.invoke.mockImplementation(async (name: string) => {
    if (name === "cloud_status") return { email: null, sync: { unlocked: false } };
    throw Error(name);
  });
  const hook = renderHook(
    ({ budgetId }) =>
      useCloud({ token: `${budgetId}:1`, sync: "saved", budgetId, operation: "", dirty: () => false, fetchDatabase: vi.fn() } satisfies OpenBudget),
    { initialProps: { budgetId: "a" } },
  );
  const readOnly = (id: string) => budgetAccess(hook.result.current.status?.library, id).readOnly;
  await waitFor(() => expect(hook.result.current.status).toBeTruthy());
  expect(readOnly("a")).toBe(false);
  mocks.activeId = "b";
  hook.rerender({ budgetId: "b" });
  await waitFor(() => expect(readOnly("b")).toBe(false));
  // Once it agrees, nothing more is asked.
  expect(mocks.invoke.mock.calls.filter(([name]) => name === "cloud_status")).toHaveLength(2);
});
