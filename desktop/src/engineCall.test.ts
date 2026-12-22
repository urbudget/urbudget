import { beforeEach, expect, it, vi } from "vitest";
import { engineCall } from "./engineCall";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, isTauri: () => true }));
beforeEach(() => invoke.mockReset());

it.each([true, false, null, { token: "saved" }])("returns the payload when ok is present", async (ok) => {
  invoke.mockResolvedValueOnce({ ok });
  expect(await engineCall("load_budget")).toEqual(ok);
  expect(invoke).toHaveBeenCalledTimes(1);
});

it("reuses the exact request after an interrupted keyed write", async () => {
  const request = { requestId: "same", expectedToken: "old", steps: [] };
  invoke.mockResolvedValueOnce({}).mockResolvedValueOnce({ ok: { replayed: true } });
  expect(await engineCall("edit_budget", request)).toEqual({ replayed: true });
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(invoke.mock.calls[1]).toEqual(invoke.mock.calls[0]);
});

it("does not repeat a refusal or an unkeyed call", async () => {
  invoke.mockResolvedValueOnce({ error: { code: "CONFLICT", message: "stale" } });
  await expect(engineCall("undo_budget", { requestId: "same" })).rejects.toMatchObject({ code: "CONFLICT" });
  invoke.mockRejectedValueOnce(new Error("transport"));
  await expect(engineCall("edit_budget", {})).rejects.toThrow("transport");
  expect(invoke).toHaveBeenCalledTimes(2);
});
