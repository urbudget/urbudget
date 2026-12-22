import { expect, it, vi } from "vitest";
const invoke = vi.hoisted(() => vi.fn());
// The host's answers in the runtime's envelope; `invoke` sees each call as it was made.
vi.mock("@tauri-apps/api/core", async () => {
  const { envelope } = await import("../envelope.fixture");
  return { invoke: (command: string, args?: unknown) => (command === "engine_call" ? envelope(() => invoke(command, args)) : invoke(command, args)), isTauri: () => true };
});
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
import { assistant, type Proposal, type Status } from "./api";
import { demoBudget } from "../demo.fixture";

it("passes each status the app is given on to whoever is watching", async () => {
  const changed = { provider: "anthropic", ready: true, noticeDue: true } as Status;
  invoke.mockResolvedValue(changed);
  const heard = vi.fn();
  const stop = assistant.onStatus(heard);
  // Settings changes the service: the open panel hears the status that comes back.
  expect(await assistant.settings({ provider: "anthropic" })).toBe(changed);
  expect(invoke).toHaveBeenLastCalledWith("engine_call", { method: "assistant_settings", params: { change: { provider: "anthropic" } } });
  expect(heard).toHaveBeenCalledWith(changed);
  stop();
  await assistant.status();
  expect(heard).toHaveBeenCalledTimes(1);
});

it("forgets a file taken off a message, and marks the notice of what gets sent as read", async () => {
  invoke.mockResolvedValue(undefined);
  await assistant.detach("file_1");
  expect(invoke).toHaveBeenLastCalledWith("engine_call", { method: "assistant_detach", params: { id: "file_1" } });
  await assistant.settings({ told: true });
  expect(invoke).toHaveBeenLastCalledWith("engine_call", { method: "assistant_settings", params: { change: { told: true } } });
});

it("applies a card through the window's saves, telling whoever is watching, and reads a conversation with the window's budget", async () => {
  const saved = demoBudget();
  // The saved budget, as the bridge first takes it from the app.
  invoke.mockImplementation(async (_command: string, args?: { method: string }) => (args?.method === "load_budget" ? { budget: saved } : {}));
  // The card's change is the runtime's `assistant_apply_commit`, saved as the window saves (useBudget's `saved`).
  const applied = { id: "p_1", status: "applied" } as Proposal;
  const commit = vi.fn(async () => ({ patch: { name: "Applied" }, proposal: applied }));
  const heard = vi.fn();
  const stop = assistant.onMarked(heard);
  const reply = await assistant.apply({ read: vi.fn(), commit } as never, "t_1", "p_1");
  stop();
  expect(commit).toHaveBeenCalledWith("assistant_apply_commit", { threadId: "t_1", proposalId: "p_1" });
  expect(reply.proposal).toBe(applied);
  expect(heard).toHaveBeenCalledWith("t_1", applied);
  // Unsaved edits go with the request, so waiting cards are brought up to date with them too.
  const edited = { ...saved, name: "Edited" };
  await assistant.thread(edited, "t_1");
  expect(invoke).toHaveBeenLastCalledWith("engine_call", { method: "assistant_thread", params: { id: "t_1", patch: { name: "Edited" } } });
});

it("marks a card with what the app has to say about it, and tells whoever is watching", async () => {
  const applied = { id: "p_1", status: "applied" } as Proposal;
  invoke.mockResolvedValue(applied);
  const heard = vi.fn();
  const stop = assistant.onMarked(heard);
  // The window's Undo, an import that finished: the open panel hears of the card as it is now.
  expect(await assistant.mark("t_1", "p_1", "applied", "Fixes applied: 2 of 3. Not applied: Line 30")).toBe(applied);
  expect(invoke).toHaveBeenLastCalledWith("engine_call", {
    method: "assistant_mark",
    params: { threadId: "t_1", proposalId: "p_1", status: "applied", note: "Fixes applied: 2 of 3. Not applied: Line 30" },
  });
  expect(heard).toHaveBeenCalledWith("t_1", applied);
  // A step the core refuses is an error for whoever asked, and no card to tell of.
  invoke.mockRejectedValueOnce("This proposal was already handled.");
  await expect(assistant.mark("t_1", "p_1", "discarded")).rejects.toThrow("This proposal was already handled.");
  expect(heard).toHaveBeenCalledTimes(1);
  stop();
  await assistant.mark("t_1", "p_1", "undone");
  expect(heard).toHaveBeenCalledTimes(1);
});
