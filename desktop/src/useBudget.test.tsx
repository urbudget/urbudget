import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Budget, Summary } from "./types";
import { engineSummary } from "./summary.fixture";
import { apply as applyPatch, diff } from "./patch";
import type { Step } from "./steps";
import type { Approval, Review } from "./EditReview";
import type { EditAt, Edited, Reviewed } from "./bridge";
const mocked = vi.hoisted(() => ({
  load: vi.fn(),
  status: vi.fn(),
  calculate: vi.fn(),
  destroy: vi.fn(),
  onCloseRequested: vi.fn(),
  recoveryRead: vi.fn(),
  discardRecovery: vi.fn(),
  restoreRecovery: vi.fn(),
  openBudget: vi.fn(),
  libraryAction: vi.fn(),
  backup: vi.fn(),
  restoreBackup: vi.fn(),
  restoreBackupFile: vi.fn(),
  editBudget: vi.fn(),
  undoBudget: vi.fn(),
  redoBudget: vi.fn(),
  commit: vi.fn(),
  historyStatus: vi.fn(),
}));
// The window's own useBudget, with the engine (the bridge's api) standing in.
vi.mock("./bridge", async (importOriginal) => ({ ...await importOriginal<typeof import("./bridge")>(), desktop: true, api: mocked }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: mocked.onCloseRequested,
    destroy: mocked.destroy,
  }),
}));
import { useBudget } from "./useBudget";
import { setPref } from "./prefs";
import { ReviewDeclined } from "./EditReview";
import { SubcategoryManager, useAddSubcategory } from "./SubcategoryManager";
import { AddSubcategoryField } from "./SubcategoryRows";
import { codeOf, EngineError } from "./engineCall";

const budget: Budget = {
  schemaVersion: 1,
  name: "Original",
  currency: "SAR",
  accounts: [],
  categories: [],
  transactions: [],
  assignments: [],
};
const status = {
  token: "0:1",
  savedAt: "",
  databasePath: "/test/budget.sqlite3",
};
const summary: Summary = engineSummary();
const deferred = <T,>() => {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
};
const review = (key: string, approvals: "reconciled"[] = ["reconciled"]): Review => ({
  revision: 1, summary: {}, approvals, previewKey: key,
  reconciled: { transactions: 1, changes: [], accounts: [{ accountId: "cash", name: "Cash", changes: 1, balanceBefore: 21000, balanceAfter: 18800, clearedBefore: 21000, clearedAfter: 18800 }] },
});

/**
 * The engine's history (edit_history.rs) as far as the window sees it: the saved budget and its
 * revision, and the edits done and undone. An edit's steps are its patches and the methods a test
 * gives (`methods`). One made while `protect` is set changes a reconciled entry: it, its Undo and
 * its Redo need the review's key (`key`); sent without it, or with a key that isn't the latest,
 * nothing is saved and the review comes back.
 */
type Entry = { before: Budget; after: Budget; guarded: boolean };
const engine = {
  budget: budget,
  revision: 1,
  done: [] as Entry[],
  undone: [] as Entry[],
  methods: {} as Record<string, (b: Budget, params: Record<string, unknown>) => Budget>,
  protect: false,
  key: "k1",
  /** The month's totals an edit's reply carries (null: none). */
  totals: null as Summary | null,
};
const token = () => `0:${engine.revision}`;
const reply = (base: Budget, to: Budget): Edited => {
  const patch = diff(base, to) ?? {};
  return {
    token: token(), savedAt: "", databasePath: status.databasePath, isNew: false,
    undoAvailable: engine.done.length > 0, redoAvailable: engine.undone.length > 0,
    patch, summary: engine.totals, budget: Object.keys(patch).length ? applyPatch(base, patch) : base,
  };
};
/** The change's review when it needs approval and wasn't sent with the latest key: nothing saved. */
const reviewOf = (at: EditAt, guarded: boolean): Reviewed | null => {
  if (at.expectedToken !== token()) throw new EngineError("CONFLICT", "The database changed. Fetch the saved version before continuing.");
  return guarded && at.approval?.previewKey !== engine.key ? { review: review(engine.key) } : null;
};
const runSteps = (b: Budget, steps: Step[]) =>
  steps.reduce((next, step) => {
    if ("patch" in step) return applyPatch(next, step.patch);
    const method = engine.methods[step.method];
    if (!method) throw new Error(`No ${step.method} here.`);
    return method(next, step.params);
  }, b);
/** Another window saving the budget. */
const elsewhere = (b: Budget) => {
  engine.budget = b;
  engine.revision++;
  engine.done = [];
  engine.undone = [];
};
function fakeEngine() {
  Object.assign(engine, { budget: structuredClone(budget), revision: 1, done: [], undone: [], methods: {}, protect: false, key: "k1", totals: null });
  mocked.load.mockImplementation(async () => ({ ...status, token: token(), budget: structuredClone(engine.budget) }));
  mocked.status.mockImplementation(async () => ({ ...status, token: token() }));
  mocked.historyStatus.mockImplementation(async () => ({ ...status, token: token(), undoAvailable: engine.done.length > 0, redoAvailable: engine.undone.length > 0 }));
  mocked.editBudget.mockImplementation(async (base: Budget, at: EditAt, steps: Step[], undoable = true) => {
    const asked = reviewOf(at, engine.protect);
    if (asked) return asked;
    const next = runSteps(engine.budget, steps);
    if (!diff(engine.budget, next)) return reply(base, base);
    // Not undoable: no Undo, and the history starts again after it (edit_history.rs).
    if (undoable) engine.done.push({ before: engine.budget, after: next, guarded: engine.protect });
    else engine.done = [];
    engine.undone = [];
    engine.budget = next;
    engine.revision++;
    return reply(base, next);
  });
  const travel = (redo: boolean) => async (base: Budget, at: EditAt) => {
    const [from, to] = redo ? [engine.undone, engine.done] : [engine.done, engine.undone];
    const entry = from.at(-1);
    if (!entry) return reply(base, base);
    const asked = reviewOf(at, entry.guarded);
    if (asked) return asked;
    to.push(from.pop()!);
    engine.budget = redo ? entry.after : entry.before;
    engine.revision++;
    return reply(base, engine.budget);
  };
  mocked.undoBudget.mockImplementation(travel(false));
  mocked.redoBudget.mockImplementation(travel(true));
  // The recovery file's change (the one read last), saved as one edit (restore_recovery).
  mocked.restoreRecovery.mockImplementation(async (base: Budget, at: EditAt) => {
    const asked = reviewOf(at, engine.protect);
    if (asked) return asked;
    const draft = (await mocked.recoveryRead.mock.results.at(-1)?.value) as { budget: Budget } | null;
    const next = draft!.budget;
    engine.done.push({ before: engine.budget, after: next, guarded: engine.protect });
    engine.undone = [];
    engine.budget = next;
    engine.revision++;
    return reply(base, next);
  });
}
/** The steps each edit sent, in order. */
const sent = () => mocked.editBudget.mock.calls.map(([, , steps]) => steps as Step[]);
const sentAt = () => mocked.editBudget.mock.calls.map(([, at]) => at as EditAt);
const approvals = () => mocked.editBudget.mock.calls.map(([, at]) => (at as EditAt).approval as Approval | undefined);

async function start() {
  const hook = renderHook(() => useBudget("2026-10"));
  await act(async () => {});
  return hook;
}
/** Lets the queued edits, reads and a review's question run. */
const settle = async () => { for (let i = 0; i < 20; i++) await act(async () => { await Promise.resolve(); }); };
/** Edits in place settle, and are sent. */
const typed = async () => { await act(async () => { await vi.advanceTimersByTimeAsync(400); }); await settle(); };
beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-10-20T12:00:00"));
  localStorage.clear();
  vi.clearAllMocks();
  fakeEngine();
  mocked.onCloseRequested.mockResolvedValue(() => {});
  mocked.recoveryRead.mockResolvedValue(null);
  mocked.discardRecovery.mockResolvedValue(undefined);
  mocked.calculate.mockResolvedValue(summary);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("calculation identity and calendar rollover", () => {
  it("refreshes an unchanged viewed month at the local month boundary", async () => {
    vi.setSystemTime(new Date("2026-10-31T23:59:50"));
    const future = { ...summary, categories: [{ id: "food", assigned: 0, activity: 0, available: 5000, carried: 5000, needed: 10000 }] };
    mocked.calculate.mockResolvedValueOnce(future).mockResolvedValue({ ...future, categories: [{ ...future.categories[0], needed: 5000 }] });
    const { result } = renderHook(() => useBudget("2026-11"));
    await act(async () => {});
    expect(result.current.summary?.categories[0].needed).toBe(10000);
    await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
    // The months either side are worked out ahead too; the viewed month is worked out again for the new calendar month.
    const viewed = mocked.calculate.mock.calls.filter((call) => call[1] === "2026-11");
    expect(viewed).toHaveLength(2);
    expect(viewed.at(-1)?.slice(1)).toEqual(["2026-11", expect.objectContaining({ asOfMonth: "2026-11" })]);
    expect(result.current.summary?.categories[0].needed).toBe(5000);
  });

  it.each(["focus", "visibilitychange"])("refreshes on %s after a suspended app crosses a month boundary", async (event) => {
    const { result } = await start();
    vi.setSystemTime(new Date("2026-11-01T09:00:00"));
    await act(async () => { (event === "focus" ? window : document).dispatchEvent(new Event(event)); });
    expect(result.current.calculationMonth).toBe("2026-11");
    // Viewing October is intentional: the clock must not navigate the user's plan.
    const viewed = mocked.calculate.mock.calls.filter((call) => call[1] === "2026-10");
    expect(viewed).toHaveLength(2);
    expect(viewed.at(-1)?.[2]).toEqual(expect.objectContaining({ asOfMonth: "2026-11" }));
  });

  it("hides a mismatched month's summary on failure and retries calculation independently of saves", async () => {
    const original = { ...summary, readyToAssign: 10000 };
    let failing = true;
    mocked.calculate.mockImplementation(async (_budget: Budget, month: string) => {
      if (month === "2026-11" && failing) throw new Error("Calculation unavailable");
      return month === "2026-10" ? original : summary;
    });
    const hook = renderHook(({ month }) => useBudget(month), { initialProps: { month: "2026-10" } });
    await act(async () => {});
    await act(async () => hook.rerender({ month: "2026-11" }));
    expect(hook.result.current.summary).toBeNull();
    expect(hook.result.current.displaySummary).toBeNull();
    expect(hook.result.current.calculationError).toContain("Calculation unavailable");
    expect(hook.result.current.sync).toBe("saved");
    expect(hook.result.current.error).toBe("");
    act(() => hook.result.current.dismissError());
    expect(hook.result.current.calculationError).toContain("Calculation unavailable");
    failing = false;
    await act(async () => hook.result.current.retryCalculation());
    expect(hook.result.current.summary).toBe(summary);
    expect(hook.result.current.calculationError).toBe("");
    expect(mocked.editBudget).not.toHaveBeenCalled();
  });

  it("works out the months either side ahead, so stepping to one shows it at once", async () => {
    const months: Record<string, Summary> = { "2026-09": { ...summary, readyToAssign: 9 }, "2026-10": summary, "2026-11": { ...summary, readyToAssign: 11 } };
    mocked.calculate.mockImplementation(async (_budget: Budget, month: string) => months[month] ?? summary);
    const hook = renderHook(({ month }) => useBudget(month), { initialProps: { month: "2026-10" } });
    await act(async () => {});
    await act(async () => {});
    expect(mocked.calculate.mock.calls.map((call) => call[1])).toEqual(["2026-10", "2026-11", "2026-09"]);
    // The step shows November's own figures in the same render, with no wait and no recalculation.
    hook.rerender({ month: "2026-11" });
    expect(hook.result.current.summary?.readyToAssign).toBe(11);
    expect(hook.result.current.displayMonth).toBe("2026-11");
    await act(async () => {});
    expect(mocked.calculate.mock.calls.filter((call) => call[1] === "2026-11")).toHaveLength(1);
  });

  it("keeps the last month on screen, as that month, while a month not worked out yet calculates", async () => {
    const { result, rerender } = renderHook(({ month }) => useBudget(month), { initialProps: { month: "2026-10" } });
    await act(async () => {});
    await act(async () => {});
    const later = deferred<Summary>();
    mocked.calculate.mockReturnValueOnce(later.promise);
    rerender({ month: "2027-03" });
    expect(result.current.summary).toBeNull();
    expect(result.current.displaySummary).toBe(summary);
    expect(result.current.displayMonth).toBe("2026-10");
    await act(async () => later.resolve({ ...summary, readyToAssign: 3 }));
    expect(result.current.summary?.readyToAssign).toBe(3);
    expect(result.current.displayMonth).toBe("2027-03");
  });

  it("keeps only a same-month inert display while the current draft calculates and ignores obsolete results", async () => {
    const { result } = await start();
    const obsolete = deferred<Summary>();
    const latest = deferred<Summary>();
    mocked.calculate.mockReturnValueOnce(obsolete.promise).mockReturnValueOnce(latest.promise);
    act(() => result.current.edit((b) => { b.name = "First edit"; }));
    expect(result.current.summary).toBeNull();
    expect(result.current.displaySummary).toBe(summary);
    const oldSignal = mocked.calculate.mock.calls.at(-1)?.[2].signal as AbortSignal;
    act(() => result.current.edit((b) => { b.name = "Latest edit"; }));
    expect(oldSignal.aborted).toBe(true);
    await act(async () => obsolete.resolve({ ...summary, readyToAssign: 999 }));
    expect(result.current.summary).toBeNull();
    await act(async () => latest.resolve({ ...summary, readyToAssign: 123 }));
    expect(result.current.summary?.readyToAssign).toBe(123);
  });

  it("takes the month's totals from an edit's reply, with no calculation of its own", async () => {
    engine.totals = { ...summary, readyToAssign: 777 };
    const { result } = await start();
    await act(async () => { await result.current.transform([{ patch: { name: "Renamed" } }]); });
    await settle();
    expect(result.current.budget?.name).toBe("Renamed");
    expect(result.current.summary?.readyToAssign).toBe(777);
    expect(mocked.calculate.mock.calls.filter(([b, month]) => month === "2026-10" && (b as Budget).name === "Renamed")).toHaveLength(0);
  });

  it("recovers a deterministically rejected budget by undoing the invalid edit", async () => {
    mocked.calculate.mockImplementation(async (b: Budget) => {
      if (b.name === "Invalid edit") throw new Error("Invalid target amount");
      return summary;
    });
    const { result } = await start();
    await act(async () => result.current.edit((b) => { b.name = "Invalid edit"; }));
    expect(result.current.summary).toBeNull();
    expect(result.current.calculationError).toContain("Invalid target amount");
    // Undo sends the edit first, then takes it back.
    act(() => { expect(result.current.undo()).toBe(true); });
    await settle();
    expect(result.current.summary).toBe(summary);
    expect(result.current.calculationError).toBe("");
    expect(result.current.budget?.name).toBe("Original");
  });
});

describe("edits through the engine's history", () => {
  it("sends a settled edit as one edit, and reports saved only once the engine has it", async () => {
    const answer = deferred<Edited>();
    const { result } = await start();
    const real = mocked.editBudget.getMockImplementation()!;
    mocked.editBudget.mockImplementationOnce(async (...args: unknown[]) => {
      const done = await real(...args);
      return answer.promise.then(() => done);
    });
    act(() => result.current.edit((d) => { d.name = "Edited"; }));
    // Shown at once; nothing sent until it settles.
    expect(result.current.budget?.name).toBe("Edited");
    expect(result.current.sync).toBe("pending");
    expect(result.current.canUndo).toBe(false);
    expect(mocked.editBudget).not.toHaveBeenCalled();
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    expect(result.current.sync).toBe("saving");
    expect(sentAt()).toEqual([{ expectedToken: "0:1", month: "2026-10", asOfMonth: "2026-10", asOfDate: "2026-10-20" }]);
    expect(sent()).toEqual([[{ patch: { name: "Edited" } }]]);
    await act(async () => answer.resolve(null as never));
    await settle();
    expect(result.current.sync).toBe("saved");
    expect(result.current.dirty()).toBe(false);
    expect(result.current.canUndo).toBe(true);
    expect(result.current.metadata?.token).toBe("0:2");
  });

  it("makes what's typed in a row, before it settles, one edit with one Undo", async () => {
    const { result } = await start();
    for (const name of ["T", "Ty", "Typed"]) {
      act(() => result.current.edit((d) => { d.name = name; }));
      await act(async () => { await vi.advanceTimersByTimeAsync(200); });
    }
    expect(mocked.editBudget).not.toHaveBeenCalled();
    await typed();
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    expect(sent()[0]).toEqual([{ patch: { name: "T" } }, { patch: { name: "Ty" } }, { patch: { name: "Typed" } }]);
    expect(result.current.budget?.name).toBe("Typed");
    expect(result.current.edits.done).toHaveLength(1);
    // One Undo takes all of it back.
    act(() => { result.current.undo(); });
    await settle();
    expect(mocked.undoBudget).toHaveBeenCalledOnce();
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(true);
  });

  it("sends an edit's engine steps in place of a patch of what it shows", async () => {
    engine.methods.workflow = (b, { action }) => ({ ...b, name: `Set by ${(action as { type: string }).type}` });
    const { result } = await start();
    const assign = { method: "workflow", params: { action: { type: "assignAmount", month: "2026-10", categoryId: "food", amount: 500 } } };
    act(() => result.current.edit((d) => { d.name = "Shown meanwhile"; }, [assign]));
    expect(result.current.budget?.name).toBe("Shown meanwhile");
    await typed();
    expect(sent()).toEqual([[assign]]);
    // What's saved is what the engine made.
    expect(result.current.budget?.name).toBe("Set by assignAmount");
  });

  it("keeps unchanged records identical so only edits are sent", async () => {
    engine.budget = {
      ...budget,
      accounts: [
        { id: "a", name: "A", kind: "cash", openingBalance: 0, archived: false },
        { id: "b", name: "B", kind: "cash", openingBalance: 0, archived: false },
      ],
    };
    const { result } = await start();
    const before = result.current.budget!;
    act(() =>
      result.current.edit((d) => {
        d.accounts[1].name = "Renamed";
      }),
    );
    const after = result.current.budget!;
    expect(after.accounts[0]).toBe(before.accounts[0]);
    expect(after.accounts[1]).not.toBe(before.accounts[1]);
    act(() => result.current.edit(() => {}));
    expect(result.current.budget).toBe(after);
    await typed();
    expect(sent()).toEqual([[{ patch: { accounts: { upsert: [{ ...before.accounts[1], name: "Renamed" }], delete: [] } } }]]);
  });

  it("sends an edit made while one is being saved next, at the revision that save returns", async () => {
    const first = deferred<void>();
    const real = mocked.editBudget.getMockImplementation()!;
    mocked.editBudget.mockImplementationOnce(async (...args: unknown[]) => {
      await first.promise;
      return real(...args);
    });
    const { result } = await start();
    act(() => result.current.edit((d) => { d.name = "One"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    act(() => result.current.edit((d) => { d.currency = "USD"; }));
    // Both on screen while the first is saved.
    expect(result.current.budget).toMatchObject({ name: "One", currency: "USD" });
    await act(async () => first.resolve());
    await typed();
    expect(sentAt().map((at) => at.expectedToken)).toEqual(["0:1", "0:2"]);
    expect(sent()[1]).toEqual([{ patch: { currency: "USD" } }]);
    expect(result.current.budget).toMatchObject({ name: "One", currency: "USD" });
    expect(result.current.edits.done).toHaveLength(2);
    expect(result.current.sync).toBe("saved");
  });

  it("one action is one Undo, Redo makes it again, and another window's save clears both", async () => {
    engine.methods.reconcile = (b) => ({ ...b, name: "Reconciled" });
    const { result } = await start();
    const step = { method: "reconcile", params: { accountId: "cash", balance: 100, date: "2026-10-20", adjustmentId: "x" } };
    await act(async () => { await result.current.transform([step]); });
    expect(sent()).toEqual([[step]]);
    expect(result.current.budget?.name).toBe("Reconciled");
    expect(result.current.canUndo).toBe(true);
    expect(result.current.lastEdit()).toBe(1);
    act(() => { result.current.undo(); });
    await settle();
    expect(mocked.undoBudget.mock.calls[0][1]).toMatchObject({ expectedToken: "0:2" });
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.edits).toEqual({ done: [], undone: [1] });
    expect(result.current.canRedo).toBe(true);
    act(() => { result.current.redo(); });
    await settle();
    expect(result.current.budget?.name).toBe("Reconciled");
    expect(result.current.edits).toEqual({ done: [1], undone: [] });
    // The engine's history was moved, never the window's: no edit was sent for either.
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    // Fetched again as it was, the budget keeps its history (the engine's, per budget).
    await act(async () => { await result.current.fetchDatabase(); });
    await settle();
    expect(result.current.canUndo).toBe(true);
    // A save that isn't an edit here (another window's, a sync) empties it.
    elsewhere({ ...engine.budget, name: "Other window" });
    await act(async () => { await result.current.fetchDatabase(); });
    await settle();
    expect(result.current.budget?.name).toBe("Other window");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(false);
    expect(result.current.edits).toEqual({ done: [], undone: [] });
  });

  it("Undo sends what's typed first, then takes it back", async () => {
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Changed"; }));
    expect(result.current.canUndo).toBe(false);
    act(() => { expect(result.current.undo()).toBe(true); });
    await settle();
    expect(mocked.editBudget.mock.invocationCallOrder[0]).toBeLessThan(mocked.undoBudget.mock.invocationCallOrder[0]);
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canRedo).toBe(true);
  });

  it("a new edit after Undo drops Redo", async () => {
    const { result } = await start();
    await act(async () => { await result.current.transform([{ patch: { name: "One" } }]); });
    act(() => { result.current.undo(); });
    await settle();
    expect(result.current.canRedo).toBe(true);
    act(() => result.current.edit((b) => { b.name = "Two"; }));
    // Redo would take back what was typed: it waits for it.
    expect(result.current.redo()).toBe(false);
    await typed();
    expect(result.current.canRedo).toBe(false);
    expect(result.current.budget?.name).toBe("Two");
  });

  it("a change of nothing saves no revision and makes no Undo", async () => {
    const { result } = await start();
    await act(async () => { await result.current.transform([{ patch: { name: "Original" } }]); });
    expect(result.current.metadata?.token).toBe("0:1");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.lastEdit()).toBeNull();
  });

  it("a refused action saves nothing and is thrown to the form, which can send it again", async () => {
    const { result } = await start();
    mocked.editBudget.mockRejectedValueOnce(new Error("Enter an assigned amount."));
    let failure: unknown;
    await act(async () => { await result.current.transform([{ patch: { name: "Refused" } }]).catch((e) => { failure = e; }); });
    expect(String(failure)).toContain("Enter an assigned amount.");
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.operation).toBe("");
    // The form sends it again: saved once.
    await act(async () => { await result.current.transform([{ patch: { name: "Refused" } }]); });
    expect(result.current.budget?.name).toBe("Refused");
    expect(engine.done).toHaveLength(1);
  });

  it("a refused edit in place goes from the window, says why, and edits go on", async () => {
    const { result } = await start();
    mocked.editBudget.mockRejectedValueOnce(new Error("Choose a valid category and month."));
    act(() => result.current.edit((b) => { b.name = "Refused"; }));
    await typed();
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.error).toBe("Choose a valid category and month.");
    expect(result.current.sync).toBe("saved");
    act(() => result.current.edit((b) => { b.name = "Accepted"; }));
    await typed();
    expect(result.current.budget?.name).toBe("Accepted");
    expect(result.current.canUndo).toBe(true);
  });
});

describe("autosave, conflicts and recovery", () => {
  it("saves outstanding edits before restoring and accepts the replacement without stale extras", async () => {
    const { result } = await start();
    act(() => result.current.edit((draft) => {
      draft.name = "Before restoring";
      draft.schedules = [];
      draft.ynabPlanId = "old-import";
    }));
    const replacement = { ...budget, name: "Portable backup" };
    // The restore is one change in the history: Undo takes it back.
    mocked.restoreBackup.mockResolvedValue({ ...status, token: "2:1", budget: replacement, isNew: false, undoAvailable: true, redoAvailable: false });
    mocked.historyStatus.mockResolvedValue({ ...status, token: "2:1", undoAvailable: true, redoAvailable: false });
    await act(async () => result.current.restoreBackup(replacement));
    expect(mocked.restoreBackup).toHaveBeenCalledWith(replacement, "0:2");
    expect(mocked.restoreBackup.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.editBudget.mock.invocationCallOrder[0]);
    expect(result.current.budget).toEqual(replacement);
    expect(result.current.canUndo).toBe(true);
    expect(result.current.dirty()).toBe(false);
  });
  it("restores one of the budget's own backups by its path, as one change Undo takes back", async () => {
    const { result } = await start();
    const path = "/test/backups/budget-20261019-100000-000000000.sqlite3";
    const back = { ...budget, name: "As it was" };
    mocked.restoreBackupFile.mockResolvedValue({ ...status, token: "2:1", budget: back, isNew: false, undoAvailable: true, redoAvailable: false });
    await act(async () => result.current.restoreBackup(path));
    expect(mocked.restoreBackupFile).toHaveBeenCalledWith(path, "0:1");
    expect(result.current.budget).toEqual(back);
    expect(result.current.canUndo).toBe(true);
  });
  it("keeps the current budget when native restore rejects a stale or invalid backup", async () => {
    const { result } = await start();
    mocked.restoreBackup.mockRejectedValue(new Error("Invalid backup"));
    await act(async () => {
      await expect(result.current.restoreBackup({ ...budget, name: "Rejected" })).rejects.toThrow("Invalid backup");
    });
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.operation).toBe("");
  });
  it("does not report a successful save when an idle database check fails", async () => {
    const { result } = await start();
    mocked.status.mockRejectedValueOnce("Database unavailable");
    await act(async () => {
      await result.current.flush();
    });
    expect(result.current.sync).toBe("error");
  });
  it("preserves an open entry form when an outside writer changes the database", async () => {
    const { result } = renderHook(() => useBudget("2026-10", true));
    await act(async () => {});
    elsewhere({ ...budget, name: "Other window" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(result.current.sync).toBe("conflict");
    expect(mocked.load).toHaveBeenCalledTimes(1);
  });
  it("keeps edits on screen and stops sending them on a conflict", async () => {
    const { result } = await start();
    elsewhere({ ...budget, name: "Other window" });
    act(() => result.current.edit((d) => { d.name = "Mine"; }));
    await typed();
    expect(result.current.sync).toBe("conflict");
    expect(result.current.error).toBe("The database changed. Fetch the saved version before continuing.");
    expect(result.current.budget?.name).toBe("Mine");
    act(() => result.current.edit((d) => { d.name = "Still mine"; }));
    await typed();
    await act(async () => { await result.current.flush(); });
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    expect(result.current.budget?.name).toBe("Still mine");
    expect(result.current.dirty()).toBe(true);
    // Neither Undo nor Redo goes while it's blocked; fetching takes the other window's.
    expect(result.current.undo()).toBe(false);
    await act(async () => { await result.current.fetchDatabase(); });
    expect(result.current.budget?.name).toBe("Other window");
    expect(result.current.sync).toBe("saved");
  });
  it("saves pending edits and makes the on-close backup before quitting for an update", async () => {
    localStorage.setItem("lb:prefs", JSON.stringify({ backupOnClose: true }));
    mocked.backup.mockResolvedValue("/test/backup.sqlite3");
    const { result } = await start();
    act(() =>
      result.current.edit((d) => {
        d.name = "Before the update";
      }),
    );
    let ready = false;
    await act(async () => {
      ready = await result.current.prepareExit();
    });
    expect(ready).toBe(true);
    expect(sent()).toEqual([[{ patch: { name: "Before the update" } }]]);
    expect(mocked.backup.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.editBudget.mock.invocationCallOrder[0]);
    expect(result.current.dirty()).toBe(false);
  });
  it("refuses to quit for an update when the changes can't be saved", async () => {
    const { result } = await start();
    elsewhere({ ...budget, name: "Other window" });
    act(() =>
      result.current.edit((d) => {
        d.name = "Mine";
      }),
    );
    let ready = true;
    await act(async () => {
      ready = await result.current.prepareExit();
    });
    expect(ready).toBe(false);
    expect(result.current.sync).toBe("conflict");
    expect(result.current.dirty()).toBe(true);
  });
  it("does not overwrite an edit that arrives during a fetch", async () => {
    const { result } = await start();
    const response = deferred<{ budget: Budget } & typeof status>();
    mocked.load.mockReturnValueOnce(response.promise);
    let pending!: Promise<void>;
    act(() => {
      pending = result.current.fetchDatabase();
    });
    act(() =>
      result.current.edit((d) => {
        d.name = "Just typed";
      }),
    );
    await act(async () => {
      response.resolve({ ...status, budget });
      await pending;
    });
    expect(result.current.budget?.name).toBe("Just typed");
    expect(result.current.error).toContain("another edit");
    await typed();
    expect(engine.budget.name).toBe("Just typed");
  });
  it("keeps an edit refused for a newer UrBudget's copy out of recovery, and a draft of another revision too", async () => {
    const { result } = await start();
    mocked.editBudget.mockRejectedValueOnce(new EngineError("UPDATE_REQUIRED", "Update UrBudget on this device to edit it."));
    mocked.recoveryRead.mockResolvedValue({ budget: { ...budget, name: "Unsaved" }, matches: true });
    act(() => result.current.edit((d) => { d.name = "Unsaved"; }));
    await typed();
    expect(result.current.error).toBe("Update UrBudget on this device to edit it.");
    expect(result.current.recovery).toBeNull();
    expect(result.current.budget?.name).toBe("Original");
    // A draft that isn't of this revision isn't this edit's.
    mocked.editBudget.mockRejectedValueOnce(new Error("Disk unavailable"));
    mocked.recoveryRead.mockResolvedValue({ budget: { ...budget, name: "Older" }, matches: false });
    act(() => result.current.edit((d) => { d.name = "Unsaved"; }));
    await typed();
    expect(result.current.error).toBe("Disk unavailable");
    expect(result.current.recovery).toBeNull();
    act(() => result.current.edit((d) => { d.name = "Still editable"; }));
    expect(result.current.budget?.name).toBe("Still editable");
  });
  it("saves setup nobody made by hand with no Undo, on its own", async () => {
    const { result } = await start();
    act(() => {
      result.current.edit((d) => { d.name = "Typed"; });
      result.current.settle((d) => { d.currency = "EUR"; });
    });
    await typed();
    expect(mocked.editBudget.mock.calls.map((call) => call[3] ?? true)).toEqual([true, false]);
    expect(engine.budget.currency).toBe("EUR");
    expect(result.current.canUndo).toBe(false);
    act(() => result.current.edit((d) => { d.name = "Next"; }));
    await typed();
    expect(result.current.canUndo).toBe(true);
    await act(async () => { result.current.undo(); });
    await settle();
    expect(engine.budget.name).toBe("Typed");
    expect(engine.budget.currency).toBe("EUR");
    expect(result.current.canUndo).toBe(false);
  });
  it("offers an edit Rust couldn't write from its recovery file, and saves it as one edit", async () => {
    const { result } = await start();
    mocked.editBudget.mockRejectedValueOnce(new Error("Disk unavailable"));
    mocked.recoveryRead.mockResolvedValueOnce({ budget: { ...budget, name: "Unsaved" }, matches: true });
    act(() => result.current.edit((d) => { d.name = "Unsaved"; }));
    await typed();
    expect(result.current.error).toBe("Disk unavailable");
    expect(result.current.recovery?.budget.name).toBe("Unsaved");
    // Nothing else is made until it's answered.
    act(() => result.current.edit((d) => { d.name = "Meanwhile"; }));
    expect(result.current.budget?.name).toBe("Original");
    await act(async () => { await result.current.restoreRecovery(); });
    expect(mocked.restoreRecovery).toHaveBeenCalledOnce();
    expect(result.current.budget?.name).toBe("Unsaved");
    expect(result.current.recovery).toBeNull();
    expect(result.current.canUndo).toBe(true);
    expect(result.current.sync).toBe("saved");
  });
  it("offers recovery before writing and restores when the base still matches", async () => {
    mocked.recoveryRead.mockResolvedValue({
      budget: { ...budget, name: "Recovered" },
      matches: true,
    });
    const { result } = await start();
    expect(result.current.recovery).not.toBeNull();
    expect(mocked.editBudget).not.toHaveBeenCalled();
    await act(async () => {
      await result.current.restoreRecovery();
    });
    expect(result.current.budget?.name).toBe("Recovered");
    expect(mocked.restoreRecovery.mock.calls[0][1].expectedToken).toBe("0:1");
    // It needed no approval, so nothing was asked.
    expect(mocked.restoreRecovery).toHaveBeenCalledOnce();
    expect(mocked.restoreRecovery.mock.calls[0][1].approval).toBeUndefined();
    expect(mocked.editBudget).not.toHaveBeenCalled();
    expect(result.current.sync).toBe("saved");
  });
  it("asks about a recovered change to a reconciled entry with the host's own review of it", async () => {
    mocked.recoveryRead.mockResolvedValue({ budget: { ...budget, name: "Recovered" }, matches: true });
    engine.protect = true;
    const { result } = await start();
    let restoring!: Promise<void>;
    act(() => void (restoring = result.current.restoreRecovery()));
    await settle();
    // The first try saved nothing and came back with the review.
    expect(mocked.restoreRecovery).toHaveBeenCalledOnce();
    expect(engine.done).toHaveLength(0);
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); await restoring; });
    // Saved once approved, with the review's key.
    expect(mocked.restoreRecovery.mock.calls.map(([, at]) => (at as EditAt).approval)).toEqual([undefined, { previewKey: "k1" }]);
    expect(result.current.budget?.name).toBe("Recovered");
    expect(result.current.recovery).toBeNull();
    expect(result.current.canUndo).toBe(true);
  });
  it("never saves a recovery draft based on an older database", async () => {
    mocked.recoveryRead.mockResolvedValue({
      budget: { ...budget, name: "Recovered" },
      matches: false,
    });
    const { result } = await start();
    await act(async () => {
      await result.current.restoreRecovery();
    });
    expect(result.current.error).toContain("based on an older database");
    expect(result.current.recovery).not.toBeNull();
    expect(mocked.restoreRecovery).not.toHaveBeenCalled();
  });
  it("keeping the database discards the recovery file", async () => {
    mocked.recoveryRead.mockResolvedValue({
      budget: { ...budget, name: "Recovered" },
      matches: true,
    });
    const { result } = await start();
    await act(async () => {
      await result.current.fetchDatabase();
    });
    expect(mocked.discardRecovery).toHaveBeenCalled();
    expect(result.current.recovery).toBeNull();
    expect(result.current.budget?.name).toBe("Original");
  });
  it("fetches a competing write automatically only when nothing is waiting to be saved", async () => {
    const { result } = await start();
    elsewhere({ ...budget, name: "Other window" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(result.current.budget?.name).toBe("Other window");
    expect(mocked.editBudget).not.toHaveBeenCalled();
  });
  it("shares one native read when sync and the other-window check see the same change", async () => {
    const { result } = await start();
    elsewhere({ ...budget, name: "Synced" });
    const response = deferred<typeof status & { budget: Budget }>();
    mocked.load.mockClear().mockReturnValueOnce(response.promise);
    const reading = result.current.refreshDatabase(token());
    await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
    expect(mocked.load).toHaveBeenCalledTimes(1);
    await act(async () => {
      response.resolve({ ...status, token: token(), budget: { ...budget, name: "Synced" } });
      await reading;
    });
    expect(result.current.budget?.name).toBe("Synced");
  });
  it("never reuses that read for a different revision or an access refresh", async () => {
    const { result } = await start();
    const response = deferred<typeof status & { budget: Budget }>();
    mocked.load.mockClear().mockReturnValueOnce(response.promise);
    await act(async () => {
      const first = result.current.refreshDatabase("revision-a");
      await result.current.refreshDatabase("revision-b");
      await result.current.refreshDatabase();
      response.resolve({ ...status, token: token(), budget });
      await first;
    });
    expect(mocked.load).toHaveBeenCalledTimes(3);
  });
  it("does not adopt a competing revision while an exclusive change is running", async () => {
    const { result } = await start();
    const check = deferred<typeof status>();
    mocked.status.mockReturnValueOnce(check.promise);
    await act(async () => { await vi.advanceTimersByTimeAsync(3000); });

    const calculation = deferred<Budget>();
    let changing!: Promise<unknown>;
    await act(async () => {
      changing = result.current.transform(() => calculation.promise);
    });
    elsewhere({ ...budget, name: "Other writer" });
    await act(async () => { check.resolve({ ...status, token: token() }); });
    expect(mocked.load).toHaveBeenCalledTimes(1);
    expect(result.current.budget?.name).toBe("Original");

    await act(async () => {
      calculation.resolve({ ...budget, name: "Local calculation" });
      await expect(changing).rejects.toThrow("The database changed");
    });
    expect(sentAt()[0].expectedToken).toBe("0:1");
    expect(result.current.sync).toBe("conflict");
    // Nothing was saved: the window keeps what it had, to fetch the other one.
    expect(result.current.budget?.name).toBe("Original");
  });
});

/** A one-time schedule, due on `date`. */
const due = (id: string, date: string, transferAccountId: string | null = null): NonNullable<Budget["schedules"]>[number] => ({
  id,
  nextDate: date,
  anchorDate: date,
  frequency: transferAccountId ? "monthly" : "never",
  paused: false,
  transaction: {
    id, date, accountId: "a", payee: id, memo: "", amount: -100, status: "uncleared",
    splits: [{ categoryId: null, amount: -100 }], transferAccountId, transferStatus: null,
  },
});
const posted = () => sent().filter((steps) => steps.some((s) => "method" in s && s.method === "applySchedules"));

describe("posting scheduled transactions", () => {
  it("posts due schedules after recovery is checked on startup, as an edit Undo can take back", async () => {
    engine.budget = { ...structuredClone(budget), schedules: [due("rent", "2020-01-01")] };
    engine.methods.applySchedules = (b) => ({ ...b, schedules: b.schedules!.map((s) => ({ ...s, nextDate: null })) });
    const { result } = await start();
    await settle();
    expect(posted()).toEqual([[{ method: "applySchedules", params: { through: "2026-10-20" } }]]);
    expect(result.current.budget?.schedules?.[0].nextDate).toBeNull();
    expect(result.current.sync).toBe("saved");
    expect(result.current.canUndo).toBe(true);
  });

  it("keeps the budget when posting finds nothing to enter, so the month's totals arrive (V-record-wait)", async () => {
    // A loan's plan-linked transfer, due, whose installment has a question open: the engine holds it
    // (schedules.rs, Linked::Hold), so posting enters nothing: the same revision, nothing changed.
    engine.budget = { ...structuredClone(budget), schedules: [due("loan-transfer", "2026-10-01", "loan")] };
    engine.methods.applySchedules = (b) => b;
    const { result } = await start();
    const opened = result.current.budget;
    await settle();
    // Asked once. Taking the same budget back as a new one asked again, without end, and each
    // answer started the month's totals over.
    expect(posted()).toHaveLength(1);
    expect(result.current.budget).toBe(opened);
    expect(result.current.summary).toBe(summary);
    expect(result.current.canUndo).toBe(false);
    expect(mocked.calculate.mock.calls.filter((call) => call[1] === "2026-10")).toHaveLength(1);
    // Nor on the minute or when the window is focused: the same budget on the same day has the
    // same answer, and each ask holds the window's clicks while it waits in the engine's queue.
    await act(async () => { await vi.advanceTimersByTimeAsync(60000); });
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    await settle();
    expect(posted()).toHaveLength(1);
    // Once the budget changes (the installment's question answered, say) and is saved, it's asked again,
    act(() => result.current.edit((d) => { d.name = "Answered"; }));
    await typed();
    expect(result.current.sync).toBe("saved");
    expect(posted()).toHaveLength(2);
    expect(result.current.budget?.name).toBe("Answered");
    // and on another day.
    vi.setSystemTime(new Date("2026-10-21T09:00:00"));
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    await settle();
    expect(posted()).toHaveLength(3);
  });

  it("enters nothing by itself when that's switched off, and what's due once it's on again", async () => {
    localStorage.setItem("lb:prefs", JSON.stringify({ enterDue: false }));
    const later = due("later", "2999-01-01").transaction;
    engine.budget = { ...structuredClone(budget), transactions: [later], schedules: [due("rent", "2020-01-01")] };
    engine.methods.saveTransaction = (b) => ({ ...b, transactions: [] });
    engine.methods.applySchedules = (b) => ({ ...b, schedules: b.schedules!.map((s) => ({ ...s, nextDate: null })) });
    const { result } = await start();
    await settle();
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    await settle();
    expect(posted()).toHaveLength(0);
    // One dated ahead still moves to Scheduled: that enters nothing.
    expect(sent()).toEqual([[{ method: "saveTransaction", params: { transaction: later, through: "2026-10-20" } }]]);
    act(() => setPref("enterDue", true));
    await settle();
    expect(posted()).toHaveLength(1);
    expect(result.current.budget?.schedules?.[0].nextDate).toBeNull();
  });

  it("waits while Redo is available, so posting never takes it away", async () => {
    engine.budget = { ...structuredClone(budget), schedules: [due("loan-transfer", "2026-10-01", "loan")] };
    engine.methods.applySchedules = (b) => b;
    const { result } = await start();
    await settle();
    act(() => result.current.edit((d) => { d.name = "Answered"; }));
    await typed();
    expect(posted()).toHaveLength(2);
    act(() => { result.current.undo(); });
    await settle();
    expect(result.current.canRedo).toBe(true);
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    await settle();
    expect(posted()).toHaveLength(2);
    act(() => { result.current.redo(); });
    await settle();
    expect(result.current.canRedo).toBe(false);
    expect(posted()).toHaveLength(3);
  });

  it("asks once to move a transaction dated ahead into Scheduled, with what's due, as one edit", async () => {
    const later = due("later", "2999-01-01").transaction;
    engine.budget = { ...structuredClone(budget), transactions: [later] };
    // The engine keeps it (it could be imported from YNAB): asking again wouldn't change that.
    engine.methods.saveTransaction = (b) => b;
    engine.methods.applySchedules = (b) => b;
    await start();
    await settle();
    expect(posted()).toEqual([[
      { method: "saveTransaction", params: { transaction: later, through: "2026-10-20" } },
      { method: "applySchedules", params: { through: "2026-10-20" } },
    ]]);
    await act(async () => {
      vi.advanceTimersByTime(120000);
    });
    await settle();
    expect(posted()).toHaveLength(1);
  });
});

describe("updates, closing and switching budgets", () => {
  it("holds the saved budget unchanged during update installation and unlocks on failure", async () => {
    localStorage.setItem("lb:prefs", JSON.stringify({ backupOnClose: true }));
    mocked.backup.mockResolvedValue("/test/backup.sqlite3");
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Before update"; }));
    const pending = deferred<void>();
    let installing!: Promise<void>;
    const installer = vi.fn(async () => { await pending.promise; throw new Error("Store canceled"); });
    let outcome!: Promise<void>;
    await act(async () => {
      installing = result.current.installUpdate(installer);
      outcome = expect(installing).rejects.toThrow("Store canceled");
    });
    expect(mocked.editBudget).toHaveBeenCalled();
    expect(installer.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.backup.mock.invocationCallOrder[0]);
    expect(result.current.operation).toContain("Installing");
    act(() => { result.current.edit((b) => { b.name = "Must not apply"; }); result.current.undo(); });
    expect(result.current.budget?.name).toBe("Before update");
    await act(async () => { await expect(result.current.switchBudget("other")).rejects.toThrow(/Finish the current/); });
    await act(async () => { pending.resolve(); await outcome; });
    expect(result.current.operation).toBe("");
    act(() => result.current.edit((b) => { b.name = "Editable again"; }));
    expect(result.current.budget?.name).toBe("Editable again");
  });

  it("does not start installation when a pending save fails, and offers what it couldn't write", async () => {
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Unsaved"; }));
    mocked.editBudget.mockRejectedValue(new Error("disk full"));
    mocked.recoveryRead.mockResolvedValueOnce({ budget: { ...budget, name: "Unsaved" }, matches: true });
    const installer = vi.fn();
    await act(async () => { await expect(result.current.installUpdate(installer)).rejects.toThrow(/unsaved changes/); });
    expect(installer).not.toHaveBeenCalled();
    expect(result.current.operation).toBe("");
    expect(result.current.error).toBe("disk full");
    expect(result.current.recovery?.budget.name).toBe("Unsaved");
  });

  it("allows installer shutdown only after saving and resets the normal close policy after cancellation", async () => {
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Save before closing"; }));
    const save = deferred<void>();
    const real = mocked.editBudget.getMockImplementation()!;
    mocked.editBudget.mockImplementationOnce(async (...args: unknown[]) => {
      await save.promise;
      return real(...args);
    });
    const installed = deferred<void>();
    const installer = vi.fn(() => installed.promise);
    let installing!: Promise<void>;
    await act(async () => { installing = result.current.installUpdate(installer); });
    const close = () => mocked.onCloseRequested.mock.calls.at(-1)![0] as (event: { preventDefault: () => void }) => Promise<void>;
    const event = { preventDefault: vi.fn() };
    await act(async () => { await close()(event); });
    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(installer).not.toHaveBeenCalled();
    await act(async () => { save.resolve(); });
    event.preventDefault.mockClear();
    await act(async () => { await close()(event); });
    expect(event.preventDefault).not.toHaveBeenCalled();
    expect(installer).toHaveBeenCalledOnce();
    await act(async () => { installed.resolve(); await installing; });
    act(() => result.current.edit((b) => { b.name = "A later change"; }));
    mocked.editBudget.mockRejectedValueOnce(new Error("disk full"));
    await act(async () => { await close()(event); });
    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(mocked.destroy).not.toHaveBeenCalled();
  });

  it("runs a waiting update on close only after saving, and closes even if it fails", async () => {
    const { result } = await start();
    const close = () => mocked.onCloseRequested.mock.calls.at(-1)![0] as (event: { preventDefault: () => void }) => Promise<void>;
    const steps: string[] = [];
    const real = mocked.editBudget.getMockImplementation()!;
    mocked.editBudget.mockImplementation(async (...args: unknown[]) => {
      steps.push("save");
      return real(...args);
    });
    mocked.destroy.mockImplementation(async () => { steps.push("close"); });
    act(() => result.current.edit((b) => { b.name = "Unsaved at close"; }));
    act(() => result.current.setExitTask(async () => { steps.push("update"); }));
    const event = { preventDefault: vi.fn() };
    await act(async () => { await close()(event); });
    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(steps).toEqual(["save", "update", "close"]);

    steps.length = 0;
    act(() => result.current.setExitTask(async () => { throw new Error("Windows declined"); }));
    await act(async () => { await close()({ preventDefault: vi.fn() }); });
    expect(steps).toEqual(["close"]);
  });

  it("holds the edit lock while a Store update installs on close, so nothing changes after the save (Codex review R1)", async () => {
    const { result } = await start();
    const close = () => mocked.onCloseRequested.mock.calls.at(-1)![0] as (event: { preventDefault: () => void }) => Promise<void>;
    const installing = deferred<void>();
    act(() => result.current.edit((b) => { b.name = "Saved before the update"; }));
    act(() => result.current.setExitTask(() => installing.promise));
    let closing!: Promise<void>;
    await act(async () => { closing = close()({ preventDefault: vi.fn() }); });
    expect(result.current.operation).toBe("Installing the update…");
    // Edits, undo and switching budgets all wait for the update.
    act(() => result.current.edit((b) => { b.name = "Changed while installing"; }));
    act(() => { result.current.undo(); });
    await expect(result.current.switchBudget("other")).rejects.toThrow("Finish the current operation");
    expect(result.current.budget?.name).toBe("Saved before the update");
    expect(result.current.dirty()).toBe(false);
    // Windows (or a second close) may end the app meanwhile: everything is saved.
    const second = { preventDefault: vi.fn() };
    await act(async () => { await close()(second); });
    expect(second.preventDefault).not.toHaveBeenCalled();
    mocked.destroy.mockImplementation(async () => {
      expect(result.current.dirty()).toBe(false);
    });
    await act(async () => { installing.resolve(); await closing; });
    expect(mocked.destroy).toHaveBeenCalledOnce();
    expect(result.current.operation).toBe("");
    expect(mocked.undoBudget).not.toHaveBeenCalled();
  });

  it("closes without waiting on a Store update that never answers", async () => {
    const { result } = await start();
    const close = () => mocked.onCloseRequested.mock.calls.at(-1)![0] as (event: { preventDefault: () => void }) => Promise<void>;
    act(() => result.current.setExitTask(() => new Promise<void>(() => {})));
    let closing!: Promise<void>;
    await act(async () => { closing = close()({ preventDefault: vi.fn() }); });
    expect(mocked.destroy).not.toHaveBeenCalled();
    await act(async () => { await vi.advanceTimersByTimeAsync(2 * 60_000); await closing; });
    expect(mocked.destroy).toHaveBeenCalledOnce();
  });

  it("switching budgets saves first, then starts the other budget with fresh history", async () => {
    const other = { ...status, token: "other:3:1", budget: { ...budget, name: "Other" } };
    mocked.openBudget.mockResolvedValue(other);
    const { result } = await start();
    act(() =>
      result.current.edit((b) => {
        b.name = "Unsaved";
      }),
    );
    await act(async () => {
      await result.current.switchBudget("other");
    });
    expect(sentAt()[0].expectedToken).toBe("0:1");
    expect(mocked.openBudget.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.editBudget.mock.invocationCallOrder[0]);
    expect(result.current.budget?.name).toBe("Other");
    expect(result.current.budgetId).toBe("other");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.sync).toBe("saved");
  });

  it("a budget switched back to keeps its own history, as the engine has it", async () => {
    const { result } = await start();
    await act(async () => { await result.current.transform([{ patch: { name: "Edited" } }]); });
    mocked.openBudget.mockImplementation(async () => ({ ...status, token: token(), budget: engine.budget }));
    await act(async () => { await result.current.switchBudget("same"); });
    await settle();
    expect(result.current.canUndo).toBe(true);
  });

  it("drops a closed shared view even with a form open and leaves unrelated windows alone", async () => {
    const { result } = renderHook(() => useBudget("2026-10", true));
    await act(async () => {});
    expect(result.current.canAdoptIncoming()).toBe(false);
    const id = result.current.budgetId;
    expect(id).toBe("0");
    const closed = { ...status, token: "", databasePath: "", budget: null };
    await act(async () => {
      // An ordinary edit or a close from a different window cannot clear this view.
      expect(await result.current.closeUnreadable(id)).toBe(false);
      mocked.load.mockResolvedValueOnce(closed);
      expect(await result.current.closeUnreadable("different-budget")).toBe(false);
    });
    expect(result.current.budget).not.toBeNull();
    mocked.load.mockResolvedValueOnce(closed);
    await act(async () => { expect(await result.current.closeUnreadable(id)).toBe(true); });
    expect(result.current.budget).toBeNull();
    expect(result.current.budgetId).toBe("");
    expect(mocked.discardRecovery).not.toHaveBeenCalled();
  });

  it("background adoption leaves an open editor and pending recovery untouched", async () => {
    const hook = renderHook(() => useBudget("2026-10", true));
    await act(async () => {});
    expect(hook.result.current.canAdoptIncoming()).toBe(false);
    mocked.load.mockClear();
    await act(async () => { await hook.result.current.refreshDatabase(); });
    expect(mocked.load).not.toHaveBeenCalled();
    expect(mocked.discardRecovery).not.toHaveBeenCalled();
  });

  it("clean exit attempts queued network work but remains bounded", async () => {
    const { result } = await start();
    const drain = vi.fn(() => new Promise<void>(() => {}));
    act(() => result.current.setExitDrain(drain));
    let closing!: Promise<boolean>;
    await act(async () => { closing = result.current.prepareExit(); });
    expect(drain).toHaveBeenCalledOnce();
    await act(async () => { await vi.advanceTimersByTimeAsync(3000); expect(await closing).toBe(true); });
  });

  it("opens the newer version through the normal switch after automatic cancellation", async () => {
    const { result } = await start();
    mocked.openBudget.mockResolvedValue({ ...status, token: "latest:7:1", budget: { ...budget, name: "Newer remote version" } });
    act(() => result.current.edit((draft) => { draft.name = "Unsaved current budget"; }));
    await act(async () => { await result.current.switchBudget("latest"); });
    expect(mocked.openBudget.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.editBudget.mock.invocationCallOrder[0]);
    expect(mocked.libraryAction).not.toHaveBeenCalled();
    expect(result.current.budget?.name).toBe("Newer remote version");
    expect(result.current.metadata?.token).toBe("latest:7:1");
  });
});

// Brief 01 (Request 50, F05): an edit that needs approval is reviewed before it's saved; Undo and
// Redo of a protected change are reviewed before either stack moves; ordinary Undo asks nothing
// (checks X18, X23). Requests 35 and 36: a budget's first use of the newer format asks nothing (the
// owner's decision of 19 Dec 2026).
describe("edits and history that need approval", () => {
  it("asks before saving, then saves with the review's key", async () => {
    engine.protect = true;
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Edited"; }));
    await typed();
    // Sent, nothing saved, and its review back.
    expect(engine.done).toHaveLength(0);
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(approvals()).toEqual([undefined, { previewKey: "k1" }]);
    expect(result.current.sync).toBe("saved");
    expect(result.current.reviewing).toBeNull();
    expect(result.current.budget?.name).toBe("Edited");
    expect(result.current.canUndo).toBe(true);
  });

  it("asks again when the review went stale", async () => {
    engine.protect = true;
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Edited"; }));
    await typed();
    // Something changed meanwhile: the engine now wants another review.
    engine.key = "k2";
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    // The first key is refused: the edit is reviewed again and asked again.
    expect(result.current.reviewing?.review.previewKey).toBe("k2");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(approvals()).toEqual([undefined, { previewKey: "k1" }, { previewKey: "k2" }]);
    expect(result.current.sync).toBe("saved");
    expect(result.current.budget?.name).toBe("Edited");
  });

  it("Later saves nothing, and the window goes back to the saved budget", async () => {
    engine.protect = true;
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Needs its review"; }));
    await typed();
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.sync).toBe("saved");
    expect(result.current.error).toBe("");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(false);
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    expect(engine.done).toHaveLength(0);
  });

  // Review 5, as Android says it (brief 01 wave 3): the declined edit gets its message's Try
  // again, which makes it again and reviews it again, once.
  it("Later's message offers Try again, which reviews the kept edit again and saves it once approved", async () => {
    engine.protect = true;
    const { result } = await start();
    expect(result.current.notSaved).toBe(0);
    act(() => result.current.edit((b) => { b.name = "Needs its review"; }));
    await typed();
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    const first = result.current.notSaved;
    expect(first).toBeGreaterThan(0);
    expect(result.current.budget?.name).toBe("Original");
    // Try again: the same change, reviewed again; approved, saved with that review's key.
    let started = false;
    act(() => { started = result.current.tryAgain(first); });
    expect(started).toBe(true);
    await settle();
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(sent().at(-1)).toEqual([{ patch: { name: "Needs its review" } }]);
    expect(approvals().at(-1)).toEqual({ previewKey: "k1" });
    expect(result.current.budget?.name).toBe("Needs its review");
    expect(result.current.canUndo).toBe(true);
    expect(result.current.notSaved).toBe(first);
    // Once: the same message's Try again does nothing more.
    act(() => { started = result.current.tryAgain(first); });
    expect(started).toBe(false);
  });

  it("Try again does nothing once something else was saved since the change was declined", async () => {
    engine.protect = true;
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Needs its review"; }));
    await typed();
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    const declined = result.current.notSaved;
    engine.protect = false;
    act(() => result.current.edit((b) => { b.currency = "USD"; }));
    await typed();
    const sends = mocked.editBudget.mock.calls.length;
    let started = true;
    act(() => { started = result.current.tryAgain(declined); });
    expect(started).toBe(false);
    await settle();
    expect(mocked.editBudget.mock.calls.length).toBe(sends);
    expect(result.current.budget).toMatchObject({ name: "Original", currency: "USD" });
  });

  it("only offers the first subcategory on a file that already supports it", async () => {
    const food = { id: "food", name: "Food", group: "Living", target: 0 };
    engine.budget = { ...structuredClone(budget), schemaVersion: 3, categories: [food] };
    engine.methods.workflow = (b, { action }) => {
      const a = action as { id: string; categoryId: string; name: string };
      return { ...b, schemaVersion: 3, subcategories: [{ id: a.id, categoryId: a.categoryId, name: a.name, archived: false }] };
    };
    const { result } = await start();
    const onSaved = vi.fn();
    const manager = (schemaVersion: number) => <SubcategoryManager budget={{ ...result.current.budget!, schemaVersion }} category={food} transform={(fn) => result.current.transform(fn)} onSaved={onSaved} />;
    const { rerender } = render(manager(2));
    expect(screen.queryByRole("textbox", { name: "New subcategory of Food" })).toBeNull();
    rerender(manager(3));
    const field = screen.getByRole("textbox", { name: "New subcategory of Food" });
    fireEvent.change(field, { target: { value: "Coffee" } });
    await act(async () => { fireEvent.submit(field.closest("form")!); });
    await settle();
    expect(result.current.reviewing).toBeNull();
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    expect(approvals()).toEqual([undefined]);
    expect(result.current.budget?.schemaVersion).toBe(3);
    expect(result.current.budget?.subcategories?.map((s) => s.name)).toEqual(["Coffee"]);
    expect(result.current.sync).toBe("saved");
    expect(onSaved).toHaveBeenCalledWith("Added Coffee to Food.");
  });

  // Request 35: the budget's Add subcategory field (SubcategoryRows) is the same path: the first
  // subcategory is saved at once, with no review, and the field is done.
  it("the first subcategory added from the budget's field is saved with no review", async () => {
    const food = { id: "food", name: "Food", group: "Living", target: 0 };
    engine.budget = { ...structuredClone(budget), schemaVersion: 2, categories: [food] };
    engine.methods.workflow = (b, { action }) => {
      const a = action as { id: string; categoryId: string; name: string };
      return { ...b, schemaVersion: 3, subcategories: [{ id: a.id, categoryId: a.categoryId, name: a.name, archived: false }] };
    };
    const { result } = await start();
    const onSaved = vi.fn();
    const onDone = vi.fn();
    function Field() {
      const add = useAddSubcategory((fn) => result.current.transform(fn), onSaved);
      return <AddSubcategoryField category={food} add={add} onDone={onDone} />;
    }
    render(<Field />);
    const field = screen.getByRole("textbox", { name: "New subcategory of Food" });
    fireEvent.change(field, { target: { value: "Coffee" } });
    await act(async () => { fireEvent.keyDown(field, { key: "Enter" }); });
    await settle();
    expect(result.current.reviewing).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(approvals()).toEqual([undefined]);
    expect(result.current.budget?.subcategories?.map((s) => s.name)).toEqual(["Coffee"]);
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    expect(onSaved).toHaveBeenCalledWith("Added Coffee to Food.");
    expect(onDone).toHaveBeenCalledWith(true);
  });

  // Brief 03b's own refusals (money back, a category's delete, a payee rule's apply) come from the
  // engine's step, sent without a review's key: the sheet answers them, and no review is asked for.
  it.each([
    "The expense, the deposit or what came back has changed since you checked.",
    "The category or its history has changed since you checked.",
    "The transactions these rules would change have changed.",
  ])("a sheet's preview gone stale is the sheet's to answer, never a review: %s", async (refusal) => {
    engine.methods.workflow = () => { throw new EngineError("STALE_PREVIEW", refusal); };
    const { result } = await start();
    let failure: unknown;
    await act(async () => {
      await result.current.transform([{ method: "workflow", params: { action: { type: "deleteCategory" } } }]).catch((e) => { failure = e; });
    });
    await settle();
    expect(codeOf(failure)).toBe("STALE_PREVIEW");
    expect(mocked.editBudget).toHaveBeenCalledOnce();
    expect(result.current.reviewing).toBeNull();
    expect(result.current.budget?.name).toBe("Original");
  });

  it("a declined change made through transform throws ReviewDeclined, and saves nothing", async () => {
    engine.protect = true;
    const { result } = await start();
    let failure: unknown;
    let done!: Promise<unknown>;
    act(() => { done = result.current.transform(async (b) => ({ ...b, name: "Protected" })).catch((e) => { failure = e; }); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("later"); await done; });
    expect(failure).toBeInstanceOf(ReviewDeclined);
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.operation).toBe("");
    expect(result.current.notSaved).toBeGreaterThan(0);
  });

  // Brief 04 (F05 in imports): a bank file, SimpleFIN or IBKR import is saved through transform, so
  // a change to protected entries is reviewed like any edit.
  it("an import saved through transform asks first, then saves with the review's key", async () => {
    engine.protect = true;
    const { result } = await start();
    let done!: Promise<unknown>;
    act(() => { done = result.current.transform(async (b) => ({ ...b, name: "Imported" })); });
    await settle();
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); await done; });
    expect(approvals().at(-1)).toEqual({ previewKey: "k1" });
    expect(result.current.budget?.name).toBe("Imported");
    expect(result.current.sync).toBe("saved");
  });

  /** A protected edit, approved and saved: "Memo edit" on a reconciled entry. */
  async function protectedEdit() {
    engine.protect = true;
    const hook = await start();
    let saving!: Promise<unknown>;
    act(() => { saving = hook.result.current.transform([{ patch: { name: "Memo edit" } }]); });
    await settle();
    await act(async () => { hook.result.current.reviewing!.answer("approve"); await saving; });
    engine.protect = false;
    expect(hook.result.current.budget?.name).toBe("Memo edit");
    return hook;
  }

  it("reviews a protected Undo first: declined, neither stack moves; approved, it saves and moves once", async () => {
    const { result } = await protectedEdit();
    // Declined: nothing saved, nothing moved.
    act(() => { expect(result.current.undo()).toBe(true); });
    await settle();
    // Sent, nothing moved, and its review back.
    expect(mocked.undoBudget.mock.calls.at(-1)![1]).toMatchObject({ expectedToken: "0:2" });
    expect(engine.done).toHaveLength(1);
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    expect(engine.done).toHaveLength(1);
    expect(result.current.budget?.name).toBe("Memo edit");
    expect(result.current.canUndo).toBe(true);
    expect(result.current.canRedo).toBe(false);
    // Approved: the Undo is made with the key, and the history moves one step.
    let outcome!: Promise<string>;
    act(() => { outcome = result.current.travelNow(); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("approve"); });
    expect(await outcome).toBe("moved");
    expect(mocked.undoBudget.mock.calls.at(-1)![1]).toMatchObject({ expectedToken: "0:2", approval: { previewKey: "k1" } });
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(true);
  });

  // Review 5: a declined Undo says so too, and its Try again is the same Undo, reviewed again.
  it("a declined protected Undo offers Try again, which asks again and moves once approved", async () => {
    const { result } = await protectedEdit();
    act(() => { result.current.undo(); });
    await settle();
    const before = result.current.notSaved;
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    const declined = result.current.notSaved;
    expect(declined).toBeGreaterThan(before);
    expect(result.current.budget?.name).toBe("Memo edit");
    act(() => { expect(result.current.tryAgain(declined)).toBe(true); });
    await settle();
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canRedo).toBe(true);
    // A caller that waits for the step (an assistant card's Undo) answers a decline itself: no message.
    let outcome!: Promise<string>;
    act(() => { outcome = result.current.travelNow(true); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("later"); });
    expect(await outcome).toBe("declined");
    expect(result.current.notSaved).toBe(declined);
    expect(result.current.budget?.name).toBe("Original");
  });

  it("a protected Undo whose save fails moves nothing", async () => {
    const { result } = await protectedEdit();
    mocked.undoBudget.mockRejectedValueOnce(new Error("Disk unavailable"));
    let outcome!: Promise<string>;
    act(() => { outcome = result.current.travelNow(); });
    await settle();
    expect(await outcome).toBe("failed");
    expect(result.current.budget?.name).toBe("Memo edit");
    expect(result.current.canUndo).toBe(true);
    expect(result.current.canRedo).toBe(false);
    expect(result.current.error).toContain("Disk unavailable");
  });

  it("an ordinary Undo asks nothing", async () => {
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Changed"; }));
    await typed();
    act(() => { result.current.undo(); });
    await settle();
    expect(result.current.budget?.name).toBe("Original");
    expect(mocked.undoBudget).toHaveBeenCalledOnce();
    expect(result.current.reviewing).toBeNull();
    expect(mocked.undoBudget.mock.calls[0][1]).toEqual({ expectedToken: "0:2", month: "2026-10", asOfMonth: "2026-10", asOfDate: "2026-10-20" });
  });
});
