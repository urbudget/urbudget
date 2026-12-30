import { beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "./types";

const invoke = vi.hoisted(() => vi.fn());
// The runtime's methods arrive by name, as `engine_call` hands them on; the host's own commands as they are.
vi.mock("@tauri-apps/api/core", async () => {
  const { envelope } = await import("./envelope.fixture");
  return {
    invoke: (command: string, args?: { method: string; params: Record<string, unknown> }) =>
      command === "engine_call" ? envelope(() => invoke(args!.method, args!.params)) : invoke(command, args),
    isTauri: () => true,
  };
});
const budget: Budget = { schemaVersion: 2, name: "Queue", currency: "USD", accounts: [], categories: [], transactions: [], assignments: [] };
const deferred = <T,>() => {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
};
beforeEach(() => {
  vi.resetModules();
  invoke.mockReset().mockImplementation(async (command: string) => command === "load_budget" ? { budget } : {});
});

const at = { expectedToken: "v1", month: "2026-11", asOfMonth: "2026-11", asOfDate: "2026-11-20" };
const edited = (patch: object = {}, token = "v2") => ({ token, savedAt: "", databasePath: "/b.sqlite3", undoAvailable: true, redoAvailable: false, patch, summary: null });
/** An edit's reply that saved (not a review). */
const saved = <T extends object>(reply: T) => {
  if ("review" in reply) throw new Error("Not saved: it needs its review.");
  return reply as Exclude<T, { review: unknown }>;
};

it("applies a burst from a skipped revision, including a reinsert at the end", async () => {
  const { api } = await import("./bridge");
  invoke.mockResolvedValueOnce({ budget: { ...budget, transactions: [{ id: "a" }, { id: "b" }, { id: "c" }] } });
  const { budget: base } = await api.load();
  const patch = { transactions: { delete: ["a", "c"], upsert: [{ id: "d" }, { id: "a" }] } };
  invoke.mockResolvedValueOnce({ ...edited(patch, "a:6:1"), editResult: { version: 1, kind: "patch", baseToken: "a:1:1" } });
  const result = await api.load({ from: "a:1:1", to: "a:6:1", base });
  expect(result.budget?.transactions.map(t => t.id)).toEqual(["b", "d", "a"]);
  expect(base?.transactions.map(t => t.id)).toEqual(["a", "b", "c"]);
});

it("replays a receive on its saved revision and retains unchanged row identity", async () => {
  const { api } = await import("./bridge");
  const { budget: base } = await api.load();
  const row = { id: "t", payee: "Changed" };
  const patch = { transactions: { upsert: [row], delete: [] } };
  invoke.mockResolvedValueOnce({ ...edited(patch, "a:2:1"), editResult: { version: 1, kind: "patch", baseToken: "a:1:1" } });
  const result = await api.load({ from: "a:1:1", to: "a:2:1", base });
  expect(invoke).toHaveBeenLastCalledWith("load_budget", expect.objectContaining({ sinceToken: "a:1:1", light: true }));
  expect(result.budget?.transactions).toEqual([row]);
  expect(result.budget?.accounts).toBe(base!.accounts);
  expect(base!.transactions).toEqual([]);
  // A delayed notification about an earlier transition no longer has this base.
  await api.load({ from: "a:1:1", to: "a:2:1", base });
  expect(invoke.mock.calls.at(-1)![1]).not.toHaveProperty("sinceToken");
});

it.each([
  ["a:0:1", "a:2:1", 1], ["a:1:1", "a:3:1", 1], ["a:1:1", "a:2:1", 2],
])("reloads after an incompatible receive envelope %s %s v%s", async (baseToken, token, version) => {
  const { api } = await import("./bridge");
  const { budget: base } = await api.load();
  const patch = { transactions: { delete: ["gone"], upsert: [] } };
  invoke.mockResolvedValueOnce({ ...edited(patch, String(token)), editResult: { version, kind: "patch", baseToken } });
  const result = await api.load({ from: "a:1:1", to: "a:2:1", base });
  expect(result.budget).toBe(budget);
  expect(invoke).toHaveBeenCalledTimes(3);
  expect(invoke.mock.calls.at(-1)![1]).not.toHaveProperty("sinceToken");
});

it("falls back on an incomplete transaction patch or a budget change", async () => {
  const { api } = await import("./bridge");
  const { budget: base } = await api.load();
  invoke.mockResolvedValueOnce({ ...edited({ transactions: { delete: [] } }, "a:2:1"),
    editResult: { version: 1, kind: "patch", baseToken: "a:1:1" } });
  expect((await api.load({ from: "a:1:1", to: "a:2:1", base })).budget).toBe(budget);
  expect(invoke).toHaveBeenCalledTimes(3);
  await api.load({ from: "a:1:1", to: "b:2:1", base });
  expect(invoke.mock.calls.at(-1)![1]).not.toHaveProperty("sinceToken");
});

it("accepts a full snapshot from an older host in one call", async () => {
  const { api } = await import("./bridge");
  const { budget: base } = await api.load();
  const newer = { ...budget, name: "Newer" };
  invoke.mockResolvedValueOnce({ token: "a:2:1", budget: newer });
  expect((await api.load({ from: "a:1:1", to: "a:2:1", base })).budget).toBe(newer);
  expect(invoke).toHaveBeenCalledTimes(2);
});

it("installs the current snapshot when an interrupted edit was already committed", async () => {
  const { api } = await import("./bridge");
  await api.load();
  const current = { ...budget, name: "Newer" };
  invoke.mockResolvedValueOnce({ ...edited({}, "v3"), replayed: true, budget: current });
  const reply = saved(await api.editBudget(budget, at, [{ patch: { name: "Earlier" } }]));
  expect(reply.budget).toEqual(current);
  expect(reply.token).toBe("v3");
});

it("drops obsolete queued reads without dispatching them or dropping a later edit", async () => {
  const { api, read } = await import("./bridge");
  await api.load();
  const busy = deferred<unknown>();
  invoke.mockImplementation(async (command: string) => command === "busy_read" ? busy.promise : command === "edit_budget" ? edited({ name: "Edited" }) : {});
  const first = read(budget, "busy_read");
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("busy_read", { patch: null }));
  const controller = new AbortController();
  const obsolete = read(budget, "obsolete_read", {}, controller.signal).catch((e) => e);
  const edit = api.editBudget(budget, at, [{ patch: { name: "Edited" } }]);
  controller.abort();
  busy.resolve({});
  await Promise.all([first, edit]);
  expect(await obsolete).toMatchObject({ name: "AbortError" });
  expect(invoke.mock.calls.map(([command]) => command)).toEqual(["load_budget", "busy_read", "edit_budget"]);
});

it("answers the engine's reads side by side, with an edit alone between those before and after it", async () => {
  const { api, engineRead } = await import("./bridge");
  await api.load();
  const answers = new Map<string, ReturnType<typeof deferred<unknown>>>();
  const asked: string[] = [];
  invoke.mockImplementation(async (command: string, params: { method?: string }) => {
    const name = params.method ?? command;
    asked.push(name);
    if (name === "edit_budget") return edited({ name: "Edited" });
    const answer = deferred<unknown>();
    answers.set(name, answer);
    return answer.promise;
  });
  const settle = () => new Promise((done) => setTimeout(done));
  const first = ["one", "two", "three", "four", "five"].map((name) => engineRead(budget, name));
  await settle();
  // A few at once; the fifth goes when one of them is back.
  expect(asked).toEqual(["one", "two", "three", "four"]);
  answers.get("two")!.resolve("second");
  expect(await first[1]).toBe("second");
  await settle();
  expect(asked).toEqual(["one", "two", "three", "four", "five"]);
  // An edit waits for all of them, and a read asked for after it reads the budget it makes.
  const save = api.editBudget(budget, at, [{ patch: { name: "Edited" } }]);
  const after = engineRead(budget, "after");
  for (const name of ["one", "three", "four"]) answers.get(name)!.resolve(null);
  await settle();
  expect(asked).not.toContain("edit_budget");
  answers.get("five")!.resolve(null);
  await save;
  await settle();
  expect(asked.slice(5)).toEqual(["edit_budget", "after"]);
  expect(invoke).toHaveBeenLastCalledWith("query_budget", { method: "after", params: {}, patch: { name: "Queue" } });
  answers.get("after")!.resolve(null);
  await after;
});

it("loads the budget once for reads asked for together, and goes on after one that fails", async () => {
  const { engineRead } = await import("./bridge");
  invoke.mockImplementation(async (command: string, params: { method?: string }) => {
    if (command === "load_budget") return { budget };
    if (params.method === "bad") throw new Error("No");
    return params.method;
  });
  const replies = await Promise.allSettled(["a", "bad", "b"].map((name) => engineRead(budget, name)));
  expect(replies.map((r) => r.status)).toEqual(["fulfilled", "rejected", "fulfilled"]);
  expect(invoke.mock.calls.filter(([command]) => command === "load_budget")).toHaveLength(1);
  expect(await engineRead(budget, "later")).toBe("later");
});

it("waits for an aborted running read before dispatching a later edit", async () => {
  const { api, read } = await import("./bridge");
  await api.load();
  const busy = deferred<unknown>();
  invoke.mockImplementation(async (command: string) => command === "busy_read" ? busy.promise : edited());
  const controller = new AbortController();
  const first = read(budget, "busy_read", {}, controller.signal).catch((e) => e);
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("busy_read", { patch: null }));
  controller.abort();
  const steps = [{ method: "workflow", params: { action: { type: "renameGroup", from: "A", to: "B" } } }];
  const save = api.editBudget(budget, at, steps);
  await Promise.resolve();
  expect(invoke).not.toHaveBeenCalledWith("edit_budget", expect.anything());
  busy.resolve({});
  expect(await first).toMatchObject({ name: "AbortError" });
  await save;
  expect(invoke).toHaveBeenLastCalledWith("edit_budget", { requestId: expect.stringMatching(/^[a-f0-9-]{36}$/), ...at, steps, light: true });
});

it("keeps the saved baseline when a read is aborted during the initial load", async () => {
  const { read } = await import("./bridge");
  const setup = deferred<unknown>();
  invoke.mockImplementation(async (command: string) => command === "load_budget" ? setup.promise : {});
  const controller = new AbortController();
  const preview = { ...budget, name: "Only in this window" };
  const first = read(preview, "obsolete_read", {}, controller.signal).catch((e) => e);
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("load_budget", expect.anything()));
  controller.abort();
  setup.resolve({ budget });
  expect(await first).toMatchObject({ name: "AbortError" });
  await read(preview, "preview");
  expect(invoke).toHaveBeenLastCalledWith("preview", { patch: { name: preview.name } });
  await read(budget, "next_read");
  expect(invoke.mock.calls.map(([command]) => command)).toEqual(["load_budget", "preview", "next_read"]);
  expect(invoke).toHaveBeenLastCalledWith("next_read", { patch: null });
});

it("passes calculation context as a read argument without changing the draft", async () => {
  const { api } = await import("./bridge");
  await api.load();
  await api.underfundedPreview(budget, "2026-11", ["food"], false, { asOfMonth: "2026-10" });
  expect(invoke).toHaveBeenLastCalledWith("query_budget", {
    patch: null, method: "underfundedPreview",
    params: { month: "2026-11", categories: ["food"], limitToAvailable: false, asOfMonth: "2026-10" },
  });
  expect(invoke.mock.calls.map(([command]) => command)).toEqual(["load_budget", "query_budget"]);
});

it("preserves local-only creation for private budgets and samples, and starts over from the saved budget", async () => {
  const { api } = await import("./bridge");
  await api.restoreAsNew(budget);
  expect(invoke).toHaveBeenLastCalledWith("create_budget", {budget, restoreCopy: true});
  await api.createBudget(budget, true);
  expect(invoke).toHaveBeenLastCalledWith("create_budget", {budget, localOnly: true});
  // Fresh Start is the engine's, of the budget saved at that revision: the window sends no copy.
  await api.freshStart("Next year", "2026-12-21", "source:1");
  expect(invoke).toHaveBeenLastCalledWith("fresh_start", {name: "Next year", asOf: "2026-12-21", expectedToken: "source:1", localOnly: false});
  await api.freshStart("Next year", "2026-12-21", "source:1", true);
  expect(invoke).toHaveBeenLastCalledWith("fresh_start", {name: "Next year", asOf: "2026-12-21", expectedToken: "source:1", localOnly: true});
  const sample = {...budget, sample: {from: "source"}};
  await api.createBudget(sample);
  expect(invoke).toHaveBeenLastCalledWith("create_budget", {budget: sample, localOnly: true});
});
it("saves an edit's steps with the review's key, and takes its reply as the budget Rust has", async () => {
  const { api, read } = await import("./bridge");
  await api.load();
  // One that needs approval comes back as its review, and nothing is saved.
  const review = { revision: 1, summary: {}, approvals: ["reconciled"], previewKey: "k" };
  invoke.mockImplementation(async () => ({ review }));
  expect(await api.editBudget(budget, at, [{ patch: { name: "Renamed" } }])).toEqual({ review });
  invoke.mockImplementation(async (command: string) => (command.endsWith("_budget") ? edited({ name: "Renamed" }) : null));
  const reply = saved(await api.editBudget(budget, { ...at, approval: { previewKey: "k" } }, [{ patch: { name: "Renamed" } }]));
  expect(invoke).toHaveBeenLastCalledWith("edit_budget", { requestId: expect.stringMatching(/^[a-f0-9-]{36}$/), ...at, approval: { previewKey: "k" }, steps: [{ patch: { name: "Renamed" } }], light: true });
  // The reply's change, applied to the budget it was made on: a new object, and what Rust has now.
  expect(reply.budget).toEqual({ ...budget, name: "Renamed" });
  expect(reply.budget).not.toBe(budget);
  expect(reply).toMatchObject({ token: "v2", undoAvailable: true, redoAvailable: false });
  await read(reply.budget, "a_read");
  expect(invoke).toHaveBeenLastCalledWith("a_read", { patch: null });
  // Undo and Redo, at the same place; nothing to undo is the same budget back.
  invoke.mockImplementation(async () => edited({}, "v2"));
  const undone = saved(await api.undoBudget(reply.budget, at));
  expect(invoke).toHaveBeenLastCalledWith("undo_budget", { requestId: expect.stringMatching(/^[a-f0-9-]{36}$/), ...at, light: true });
  expect(undone.budget).toBe(reply.budget);
  await api.redoBudget(reply.budget, at);
  expect(invoke).toHaveBeenLastCalledWith("redo_budget", { requestId: expect.stringMatching(/^[a-f0-9-]{36}$/), ...at, light: true });
  // The runtime's own saving methods are taken the same way.
  await api.commit(reply.budget, "assistant_notes_commit", { notes: [], ...at });
  expect(invoke).toHaveBeenLastCalledWith("assistant_notes_commit", { notes: [], ...at, light: true });
});

it("sends commands in order and limits a hand edit to the changed fields", async () => {
  const { api } = await import("./bridge");
  const { workflow, patchSteps } = await import("./steps");
  await api.load();
  const rename = { type: "renameGroup", from: "A", to: "B" };
  const note = { type: "setBudgetPlanning", month: "2026-11", note: "Kept" };
  const handEdit = patchSteps(budget, { ...budget, currency: "EUR" });
  invoke.mockResolvedValueOnce(edited({ currency: "EUR" }));
  const reply = saved(await api.editBudget(budget, at, [workflow(rename), workflow(note), ...handEdit]));
  expect(invoke).toHaveBeenLastCalledWith("edit_budget", { requestId: expect.stringMatching(/^[a-f0-9-]{36}$/),
    ...at, light: true, steps: [
      { method: "workflow", params: { action: rename } },
      { method: "workflow", params: { action: note } },
      { patch: { currency: "EUR" } },
    ],
  });
  expect(patchSteps(reply.budget, reply.budget)).toEqual([]);
});

it("checks the shared edit result contract before touching the saved view", async () => {
  const { api } = await import("./bridge");
  const { default: cases } = await import("../../shared/fixtures/edit-results.json");
  const before = { ...budget, name: "before" };
  for (const row of cases) {
    invoke.mockClear().mockResolvedValueOnce(row.reply);
    if (!row.valid) invoke.mockResolvedValueOnce({ budget, token: "fresh" });
    const result = saved(await api.editBudget(before, { ...at, expectedToken: "a" }, []));
    expect(invoke.mock.calls.map(([method]) => method), row.name).toEqual(row.valid ? ["edit_budget"] : ["edit_budget", "load_budget"]);
    if (row.valid) {
      expect(result.budget.name, row.name).toBe(row.expectedName);
      expect(result.budget.currency, row.name).toBe(row.reply.budget ? undefined : "USD");
      expect(result.patch, row.name).toEqual(row.reply.patch ?? {});
    } else {
      expect(result.budget, row.name).toEqual(budget);
      expect(result.token, row.name).toBe("fresh");
    }
  }
});
