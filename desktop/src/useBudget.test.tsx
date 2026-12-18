import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Budget, Summary } from "./types";
const mocked = vi.hoisted(() => ({
  load: vi.fn(),
  push: vi.fn(),
  commit: vi.fn(),
  status: vi.fn(),
  calculate: vi.fn(),
  validate: vi.fn(),
  destroy: vi.fn(),
  onCloseRequested: vi.fn(),
  recoveryRead: vi.fn(),
  discardRecovery: vi.fn(),
  runSchedules: vi.fn(),
  openBudget: vi.fn(),
  libraryAction: vi.fn(),
  backup: vi.fn(),
  pruneBackups: vi.fn(),
  restoreBackup: vi.fn(),
  editPreview: vi.fn(),
  action: vi.fn(),
}));
vi.mock("./bridge", () => ({ desktop: true, api: mocked }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: mocked.onCloseRequested,
    destroy: mocked.destroy,
  }),
}));
import { AppliedChangeError, useBudget } from "./useBudget";
import { ReviewDeclined } from "./EditReview";
import { SubcategoryManager, useAddSubcategory } from "./SubcategoryManager";
import { AddSubcategoryField } from "./SubcategoryRows";
import { STALE_PREVIEW, engineCode } from "./engineCodes";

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
const summary: Summary = {
  readyToAssign: 0,
  assigned: 0,
  activity: 0,
  available: 0,
  income: 0,
  netWorth: 0,
  accounts: [],
  categories: [],
};
const deferred = <T,>() => {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
};
async function start() {
  const hook = renderHook(() => useBudget("2026-10"));
  await act(async () => {});
  return hook;
}
const lastPushed = () => mocked.push.mock.calls.at(-1)![0] as Budget;
beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-10-20T12:00:00"));
  localStorage.clear();
  vi.clearAllMocks();
  mocked.onCloseRequested.mockResolvedValue(() => {});
  mocked.recoveryRead.mockResolvedValue(null);
  mocked.discardRecovery.mockResolvedValue(undefined);
  mocked.load.mockResolvedValue({ ...status, budget: structuredClone(budget) });
  mocked.push.mockResolvedValue({});
  mocked.status.mockResolvedValue(status);
  mocked.calculate.mockResolvedValue(summary);
  mocked.validate.mockResolvedValue(undefined);
  mocked.commit.mockResolvedValue({ ...status, token: "1:1" });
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
    expect(mocked.commit).not.toHaveBeenCalled();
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

  it("recovers a deterministically rejected draft by undoing the invalid edit", async () => {
    mocked.calculate.mockImplementation(async (b: Budget) => {
      if (b.name === "Invalid edit") throw new Error("Invalid target amount");
      return summary;
    });
    const { result } = await start();
    await act(async () => result.current.edit((b) => { b.name = "Invalid edit"; }));
    expect(result.current.summary).toBeNull();
    expect(result.current.calculationError).toContain("Invalid target amount");
    await act(async () => result.current.undo());
    expect(result.current.summary).toBe(summary);
    expect(result.current.calculationError).toBe("");
    expect(result.current.budget?.name).toBe("Original");
  });
});

describe("autosave and recovery", () => {
  it("retries persistence of an applied money move without applying it again", async () => {
    const initial = { ...budget, assignments: [
      { month: "2026-10", categoryId: "food", amount: 10000 },
      { month: "2026-10", categoryId: "travel", amount: 0 },
    ] };
    mocked.load.mockResolvedValue({ ...status, budget: initial });
    mocked.commit.mockRejectedValueOnce(new Error("Disk unavailable")).mockResolvedValue({ ...status, token: "1:1" });
    const { result } = await start();
    const move = vi.fn(async (b: Budget) => ({ ...b, assignments: b.assignments.map(a => ({
      ...a, amount: a.amount + (a.categoryId === "food" ? -1000 : 1000),
    })) }));
    let failure: unknown;
    await act(async () => { try { await result.current.transform(move); } catch (e) { failure = e; } });
    expect(failure).toBeInstanceOf(AppliedChangeError);
    expect(result.current.budget!.assignments.map(a => a.amount)).toEqual([9000, 1000]);
    await act(async () => { await (failure as AppliedChangeError).retrySave(); });
    expect(move).toHaveBeenCalledTimes(1);
    expect(mocked.commit).toHaveBeenCalledTimes(2);
    expect(result.current.sync).toBe("saved");
    expect(result.current.budget!.assignments.map(a => a.amount)).toEqual([9000, 1000]);
  });
  it("saves outstanding edits before restoring and accepts the replacement without stale extras", async () => {
    const { result } = await start();
    act(() => result.current.edit((draft) => {
      draft.name = "Before restoring";
      draft.schedules = [];
      draft.ynabPlanId = "old-import";
    }));
    const replacement = { ...budget, name: "Portable backup" };
    mocked.restoreBackup.mockResolvedValue({ ...status, token: "2:1", budget: replacement });
    await act(async () => result.current.restoreBackup(replacement));
    expect(mocked.restoreBackup).toHaveBeenCalledWith(replacement, "1:1");
    expect(mocked.restoreBackup.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.commit.mock.invocationCallOrder[0]);
    expect(result.current.budget).toEqual(replacement);
    expect(result.current.canUndo).toBe(false);
    expect(result.current.dirty()).toBe(false);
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
    mocked.status.mockResolvedValue({ ...status, token: "1:2" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(result.current.sync).toBe("conflict");
    expect(mocked.load).toHaveBeenCalledTimes(1);
  });
  it("sends each edit as a draft and only reports saved after the database confirms", async () => {
    const response = deferred<typeof status>();
    mocked.commit.mockReturnValue(response.promise);
    const { result } = await start();
    act(() =>
      result.current.edit((d) => {
        d.name = "Edited";
      }),
    );
    expect(result.current.sync).toBe("pending");
    expect(lastPushed().name).toBe("Edited");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    expect(result.current.sync).toBe("saving");
    expect(mocked.commit).toHaveBeenCalledWith("0:1");
    await act(async () => response.resolve({ ...status, token: "1:1" }));
    expect(result.current.sync).toBe("saved");
    expect(result.current.dirty()).toBe(false);
  });
  it("keeps unchanged records identical so only edits are sent", async () => {
    const two: Budget = {
      ...budget,
      accounts: [
        { id: "a", name: "A", kind: "cash", openingBalance: 0, archived: false },
        { id: "b", name: "B", kind: "cash", openingBalance: 0, archived: false },
      ],
    };
    mocked.load.mockResolvedValue({ ...status, budget: two });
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
  });
  it("serializes a new edit behind an in-flight save using the returned token", async () => {
    const first = deferred<typeof status>();
    mocked.commit
      .mockReturnValueOnce(first.promise)
      .mockResolvedValueOnce({ ...status, token: "2:1" });
    const { result } = await start();
    act(() =>
      result.current.edit((d) => {
        d.name = "One";
      }),
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    act(() =>
      result.current.edit((d) => {
        d.name = "Two";
      }),
    );
    await act(async () => first.resolve({ ...status, token: "1:1" }));
    expect(mocked.commit).toHaveBeenCalledTimes(2);
    expect(mocked.commit).toHaveBeenLastCalledWith("1:1");
    expect(lastPushed().name).toBe("Two");
    expect(result.current.sync).toBe("saved");
  });
  it("preserves the draft and pauses writes on a conflict", async () => {
    mocked.commit.mockRejectedValue(
      "CONFLICT: Another writer changed the database.",
    );
    const { result } = await start();
    act(() =>
      result.current.edit((d) => {
        d.name = "Mine";
      }),
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    expect(result.current.sync).toBe("conflict");
    expect(lastPushed().name).toBe("Mine");
    act(() =>
      result.current.edit((d) => {
        d.name = "Still mine";
      }),
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
      await result.current.flush();
    });
    expect(mocked.commit).toHaveBeenCalledTimes(1);
    expect(result.current.budget?.name).toBe("Still mine");
    // Rust keeps the draft (and its recovery file) current even while blocked.
    expect(lastPushed().name).toBe("Still mine");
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
    expect(lastPushed().name).toBe("Before the update");
    expect(mocked.commit).toHaveBeenCalledWith("0:1");
    expect(mocked.backup.mock.invocationCallOrder[0]).toBeGreaterThan(mocked.commit.mock.invocationCallOrder[0]);
    expect(result.current.dirty()).toBe(false);
  });
  it("refuses to quit for an update when the changes can't be saved", async () => {
    mocked.commit.mockRejectedValue("CONFLICT: Another writer changed the database.");
    const { result } = await start();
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
  it("reports a recovery file that could not be written", async () => {
    mocked.push.mockResolvedValue({ recoveryError: "disk full" });
    const { result } = await start();
    await act(async () =>
      result.current.edit((d) => {
        d.name = "Edited";
      }),
    );
    expect(result.current.error).toContain("recovery draft could not be written");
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
    expect(lastPushed().name).toBe("Just typed");
  });
  it("offers recovery before writing and restores when the base still matches", async () => {
    mocked.recoveryRead.mockResolvedValue({
      budget: { ...budget, name: "Recovered" },
      matches: true,
    });
    const { result } = await start();
    expect(result.current.recovery).not.toBeNull();
    expect(mocked.commit).not.toHaveBeenCalled();
    await act(async () => {
      await result.current.restoreRecovery();
    });
    expect(result.current.budget?.name).toBe("Recovered");
    expect(mocked.commit).toHaveBeenCalledWith("0:1");
    expect(result.current.sync).toBe("saved");
  });
  it("never autosaves a recovery draft based on an older database", async () => {
    mocked.recoveryRead.mockResolvedValue({
      budget: { ...budget, name: "Recovered" },
      matches: false,
    });
    const { result } = await start();
    await act(async () => {
      await result.current.restoreRecovery();
    });
    expect(result.current.sync).toBe("conflict");
    expect(mocked.commit).not.toHaveBeenCalled();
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
  it("fetches a competing write automatically only when the draft is clean", async () => {
    const { result } = await start();
    mocked.status.mockResolvedValue({ ...status, token: "1:2" });
    mocked.load.mockResolvedValue({
      ...status,
      token: "1:2",
      budget: { ...budget, name: "Other window" },
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(result.current.budget?.name).toBe("Other window");
    expect(mocked.commit).not.toHaveBeenCalled();
  });
  it("does not adopt a competing revision while an exclusive change is running", async () => {
    const { result } = await start();
    const check = deferred<typeof status>();
    mocked.status.mockReturnValueOnce(check.promise);
    await act(async () => { await vi.advanceTimersByTimeAsync(3000); });

    const calculation = deferred<Budget>();
    let changing!: Promise<void>;
    await act(async () => {
      changing = result.current.transform(() => calculation.promise);
    });
    mocked.load.mockResolvedValue({ ...status, token: "0:2", budget: { ...budget, name: "Other writer" } });
    await act(async () => { check.resolve({ ...status, token: "0:2" }); });
    expect(mocked.load).toHaveBeenCalledTimes(1);
    expect(result.current.budget?.name).toBe("Original");

    mocked.commit.mockRejectedValue("CONFLICT: Another writer changed the database.");
    await act(async () => {
      calculation.resolve({ ...budget, name: "Local calculation" });
      await expect(changing).rejects.toThrow("could not be saved");
    });
    expect(mocked.commit).toHaveBeenCalledWith("0:1");
    expect(result.current.sync).toBe("conflict");
    expect(result.current.budget?.name).toBe("Local calculation");
  });
});

it("posts due schedules after recovery is checked on startup", async () => {
  const b: Budget = {
    ...structuredClone(budget),
    schedules: [
      {
        id: "s",
        nextDate: "2020-01-01",
        anchorDate: "2020-01-01",
        frequency: "never",
        paused: false,
        transaction: {
          id: "s",
          date: "2020-01-01",
          accountId: "a",
          payee: "Rent",
          memo: "",
          amount: -100,
          status: "uncleared",
          splits: [{ categoryId: null, amount: -100 }],
          transferAccountId: null,
          transferStatus: null,
        },
      },
    ],
  };
  mocked.load.mockResolvedValue({ ...status, budget: b });
  const completed = structuredClone(b);
  completed.schedules![0].nextDate = null;
  mocked.runSchedules.mockResolvedValue({
    ...status,
    token: "1:1",
    budget: completed,
  });
  const { result } = await start();
  await act(async () => {});
  expect(mocked.runSchedules).toHaveBeenCalledOnce();
  expect(result.current.budget?.schedules?.[0].nextDate).toBeNull();
  expect(result.current.sync).toBe("saved");
});

it("keeps the budget when posting finds nothing to enter, so the month's totals arrive (V-record-wait)", async () => {
  // A loan's plan-linked transfer, due, whose installment has a question open: the engine holds it
  // (schedules.rs, Linked::Hold), so posting enters nothing and answers with the budget as it was.
  const b: Budget = {
    ...structuredClone(budget),
    schedules: [
      {
        id: "loan-transfer",
        nextDate: "2026-10-01",
        anchorDate: "2026-10-01",
        frequency: "monthly",
        paused: false,
        transaction: {
          id: "loan-transfer",
          date: "2026-10-01",
          accountId: "a",
          payee: "Car loan",
          memo: "",
          amount: -100,
          status: "uncleared",
          splits: [{ categoryId: null, amount: -100 }],
          transferAccountId: "loan",
          transferStatus: null,
        },
      },
    ],
  };
  mocked.load.mockResolvedValue({ ...status, budget: b });
  // Nothing entered: the token it was sent, and the budget as it was (a copy, as from the engine).
  // (Bounded, so the loop this guards against ends the test rather than hanging it.)
  mocked.runSchedules.mockImplementation(async (expected: string) =>
    mocked.runSchedules.mock.calls.length > 20 ? new Promise(() => {}) : { ...status, token: expected, budget: structuredClone(b) });
  try {
    const { result } = await start();
    const opened = result.current.budget;
    for (let i = 0; i < 5; i++) await act(async () => {});
    // Asked once. Taking the same budget back as a new one asked again, without end, and each
    // answer started the month's totals over.
    expect(mocked.runSchedules).toHaveBeenCalledOnce();
    expect(result.current.budget).toBe(opened);
    expect(result.current.summary).toBe(summary);
    expect(mocked.calculate.mock.calls.filter((call) => call[1] === "2026-10")).toHaveLength(1);
    // Nor on the minute or when the window is focused: the same budget on the same day has the
    // same answer, and each ask holds the window's clicks while it waits in the engine's queue.
    await act(async () => { await vi.advanceTimersByTimeAsync(60000); });
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    expect(mocked.runSchedules).toHaveBeenCalledOnce();
    // Once the budget changes (the installment's question answered, say) and is saved, it's asked again,
    act(() => result.current.edit((d) => { d.name = "Answered"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    expect(result.current.sync).toBe("saved");
    mocked.status.mockResolvedValue({ ...status, token: "1:1" });
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    expect(mocked.runSchedules).toHaveBeenCalledTimes(2);
    expect(result.current.budget?.name).toBe("Answered");
    // and on another day.
    vi.setSystemTime(new Date("2026-10-21T09:00:00"));
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    expect(mocked.runSchedules).toHaveBeenCalledTimes(3);
  } finally {
    mocked.runSchedules.mockReset();
  }
});

it("asks the scheduler once to move a transaction dated ahead into Scheduled", async () => {
  const b: Budget = {
    ...structuredClone(budget),
    transactions: [
      {
        id: "later",
        date: "2999-01-01",
        accountId: "a",
        payee: "Rent",
        memo: "",
        amount: -100,
        status: "uncleared",
        splits: [{ categoryId: null, amount: -100 }],
        transferAccountId: null,
        transferStatus: null,
      },
    ],
  };
  mocked.load.mockResolvedValue({ ...status, budget: b });
  // Rust keeps it (it could be imported from YNAB): asking again wouldn't change that.
  mocked.runSchedules.mockResolvedValue({ ...status, budget: structuredClone(b) });
  await start();
  await act(async () => {});
  expect(mocked.runSchedules).toHaveBeenCalledOnce();
  await act(async () => {
    vi.advanceTimersByTime(120000);
  });
  expect(mocked.runSchedules).toHaveBeenCalledOnce();
});

it("undo and redo autosave with the latest database revision and fetch clears history", async () => {
  const { result } = await start();
  act(() =>
    result.current.edit((b) => {
      b.name = "Changed";
    }),
  );
  expect(result.current.canUndo).toBe(true);
  act(() => result.current.undo());
  expect(result.current.budget?.name).toBe("Original");
  expect(result.current.canRedo).toBe(true);
  act(() => result.current.redo());
  expect(result.current.budget?.name).toBe("Changed");
  await act(async () => {
    await vi.advanceTimersByTimeAsync(400);
  });
  expect(lastPushed().name).toBe("Changed");
  // Undo and Redo are saved as history (Store::commit_history), with no approval.
  expect(mocked.commit).toHaveBeenLastCalledWith("0:1", undefined, true);
  act(() => result.current.undo());
  await act(async () => {
    await vi.advanceTimersByTimeAsync(400);
  });
  expect(lastPushed().name).toBe("Original");
  expect(mocked.commit).toHaveBeenLastCalledWith("1:1", undefined, true);
  await act(async () => {
    await result.current.fetchDatabase();
  });
  expect(result.current.canUndo).toBe(false);
  expect(result.current.canRedo).toBe(false);
});
it("a new edit after undo drops the redo branch", async () => {
  const { result } = await start();
  act(() =>
    result.current.edit((b) => {
      b.name = "One";
    }),
  );
  act(() => result.current.undo());
  act(() =>
    result.current.edit((b) => {
      b.name = "Two";
    }),
  );
  expect(result.current.canRedo).toBe(false);
});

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
  expect(mocked.commit).toHaveBeenCalled();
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

it("does not start installation when a pending save fails", async () => {
  const { result } = await start();
  act(() => result.current.edit((b) => { b.name = "Unsaved"; }));
  mocked.commit.mockRejectedValue(new Error("disk full"));
  const installer = vi.fn();
  await act(async () => { await expect(result.current.installUpdate(installer)).rejects.toThrow(/unsaved changes/); });
  expect(installer).not.toHaveBeenCalled();
  expect(result.current.operation).toBe("");
  expect(result.current.budget?.name).toBe("Unsaved");
});

it("allows installer shutdown only after saving and resets the normal close policy after cancellation", async () => {
  const { result } = await start();
  act(() => result.current.edit((b) => { b.name = "Save before closing"; }));
  const save = deferred<typeof status>();
  const installed = deferred<void>();
  mocked.commit.mockReturnValueOnce(save.promise);
  const installer = vi.fn(() => installed.promise);
  let installing!: Promise<void>;
  await act(async () => { installing = result.current.installUpdate(installer); });
  const close = () => mocked.onCloseRequested.mock.calls.at(-1)![0] as (event: { preventDefault: () => void }) => Promise<void>;
  const event = { preventDefault: vi.fn() };
  await act(async () => { await close()(event); });
  expect(event.preventDefault).toHaveBeenCalledOnce();
  expect(installer).not.toHaveBeenCalled();
  await act(async () => { save.resolve({ ...status, token: "saved-update" }); });
  event.preventDefault.mockClear();
  await act(async () => { await close()(event); });
  expect(event.preventDefault).not.toHaveBeenCalled();
  expect(installer).toHaveBeenCalledOnce();
  await act(async () => { installed.resolve(); await installing; });
  act(() => result.current.edit((b) => { b.name = "A later change"; }));
  mocked.commit.mockRejectedValueOnce(new Error("disk full"));
  await act(async () => { await close()(event); });
  expect(event.preventDefault).toHaveBeenCalledOnce();
  expect(mocked.destroy).not.toHaveBeenCalled();
});

it("runs a waiting update on close only after saving, and closes even if it fails", async () => {
  const { result } = await start();
  const close = () => mocked.onCloseRequested.mock.calls.at(-1)![0] as (event: { preventDefault: () => void }) => Promise<void>;
  const steps: string[] = [];
  mocked.commit.mockImplementation(async () => {
    steps.push("save");
    return { ...status, token: "saved-on-close" };
  });
  mocked.destroy.mockImplementation(async () => { steps.push("close"); });
  act(() => result.current.edit((b) => { b.name = "Unsaved at close"; }));
  act(() => result.current.setExitTask(async () => { steps.push("update"); }));
  const event = { preventDefault: vi.fn() };
  await act(async () => { await close()(event); });
  expect(event.preventDefault).toHaveBeenCalledOnce();
  expect(steps).toEqual(["save", "update", "close"]);

  steps.length = 0;
  mocked.status.mockResolvedValue({ ...status, token: "saved-on-close" });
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
  act(() => result.current.undo());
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
  expect(mocked.commit).toHaveBeenCalledWith("0:1");
  expect(mocked.openBudget).toHaveBeenCalledWith("other");
  expect(result.current.budget?.name).toBe("Other");
  expect(result.current.budgetId).toBe("other");
  expect(result.current.canUndo).toBe(false);
  expect(result.current.sync).toBe("saved");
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
  const {result} = await start();
  const drain = vi.fn(() => new Promise<void>(() => {}));
  act(() => result.current.setExitDrain(drain));
  let closing!: Promise<boolean>;
  await act(async () => { closing = result.current.prepareExit(); });
  expect(drain).toHaveBeenCalledOnce();
  await act(async () => { await vi.advanceTimersByTimeAsync(3000); expect(await closing).toBe(true); });
});

it("saves the active draft before reviewing a deletion and adopts the reviewed revision", async () => {
  const {result} = await start();
  const calls: string[] = [];
  mocked.commit.mockImplementation(async () => { calls.push("save"); return {...status, token: "1:1"}; });
  mocked.libraryAction.mockImplementation(async () => {
    calls.push("review");
    mocked.load.mockResolvedValue({...status, token: "reviewed:7:1", budget: {...budget, name: "Newer remote version"}});
    return {};
  });
  act(() => result.current.edit(draft => { draft.name = "Unsaved current budget"; }));
  await act(async () => { await result.current.switchBudget("reviewed", true); });
  expect(calls).toEqual(["save", "review"]);
  expect(mocked.libraryAction).toHaveBeenCalledWith("review_deletion", "reviewed");
  expect(result.current.budget?.name).toBe("Newer remote version");
  expect(result.current.metadata?.token).toBe("reviewed:7:1");
});
// Brief 01 (Request 50, F05; Requests 35 and 36, first adoption): an edit that needs approval is
// reviewed before it's saved; Undo and Redo of a protected change are reviewed before either stack
// moves; ordinary Undo stays immediate (checks X18, X23).
describe("edits and history that need approval", () => {
  const protectedBudget: Budget = {
    ...budget,
    accounts: [{ id: "cash", name: "Cash", kind: "cash", openingBalance: 30000, archived: false, confirmReconciledChanges: true }],
  };
  const review = (key: string, approvals: ("upgrade" | "reconciled")[] = ["reconciled"]) => ({
    revision: 1, summary: {}, approvals, previewKey: key,
    reconciled: { transactions: 1, changes: [], accounts: [{ accountId: "cash", name: "Cash", changes: 1, balanceBefore: 21000, balanceAfter: 18800, clearedBefore: 21000, clearedAfter: 18800 }] },
  });
  const refuse = (code: string) => Promise.reject(new Error(`${code} Review this change first.`));
  /** Lets the queued saves, reads and the review's question run. */
  const settle = async () => { for (let i = 0; i < 20; i++) await act(async () => { await Promise.resolve(); }); };

  it("asks before saving, then saves with the review's key", async () => {
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      approval?.previewKey === "k1" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("CONFIRM_RECONCILED:"));
    mocked.editPreview.mockResolvedValue(review("k1"));
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Edited"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    expect(mocked.editPreview).toHaveBeenCalledWith("0:1");
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1", { previewKey: "k1" }, false);
    expect(result.current.sync).toBe("saved");
    expect(result.current.reviewing).toBeNull();
    expect(result.current.budget?.name).toBe("Edited");
  });

  it("asks again when the review went stale", async () => {
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      !approval ? refuse("CONFIRM_RECONCILED:") : approval.previewKey === "k2" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("STALE_PREVIEW:"));
    mocked.editPreview.mockResolvedValueOnce(review("k1")).mockResolvedValueOnce(review("k2"));
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Edited"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    await act(async () => { result.current.reviewing!.answer("approve"); });
    // The first key is refused: the edit is reviewed again and asked again.
    expect(result.current.reviewing?.review.previewKey).toBe("k2");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1", { previewKey: "k2" }, false);
    expect(result.current.sync).toBe("saved");
  });

  it("Later saves nothing and keeps the edit to make again with Redo", async () => {
    mocked.commit.mockImplementation(() => refuse("CONFIRM_UPGRADE:"));
    mocked.editPreview.mockResolvedValue(review("k1", ["upgrade"]));
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Needs the newer format"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    await act(async () => { result.current.reviewing!.answer("later"); });
    expect(result.current.budget?.name).toBe("Original");
    expect(lastPushed().name).toBe("Original");
    expect(result.current.sync).toBe("saved");
    expect(result.current.error).toBe("");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(true);
    expect(mocked.commit).toHaveBeenCalledTimes(1);
  });

  // Review 5, as Android says it (brief 01 wave 3): the declined edit, kept in Redo, gets its
  // message's Try again, which makes it again and reviews it again, once.
  it("Later's message offers Try again, which reviews the kept edit again and saves it once approved", async () => {
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      approval?.previewKey === "k1" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("CONFIRM_UPGRADE:"));
    mocked.editPreview.mockResolvedValue(review("k1", ["upgrade"]));
    const { result } = await start();
    expect(result.current.notSaved).toBe(0);
    act(() => result.current.edit((b) => { b.name = "Needs the newer format"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    await act(async () => { result.current.reviewing!.answer("later"); });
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
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1", { previewKey: "k1" }, true);
    expect(result.current.budget?.name).toBe("Needs the newer format");
    expect(result.current.canRedo).toBe(false);
    expect(result.current.notSaved).toBe(first);
    // Once: the same message's Try again does nothing more.
    act(() => { started = result.current.tryAgain(first); });
    expect(started).toBe(false);
  });

  it("Try again does nothing once the history has moved since the change was declined", async () => {
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      approval?.previewKey === "k1" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("CONFIRM_UPGRADE:"));
    mocked.editPreview.mockResolvedValue(review("k1", ["upgrade"]));
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Needs the newer format"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    await act(async () => { result.current.reviewing!.answer("later"); });
    const declined = result.current.notSaved;
    // Another edit drops Redo, and with it the declined change.
    mocked.commit.mockResolvedValue({ ...status, token: "1:1" });
    act(() => result.current.edit((b) => { b.currency = "USD"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    const reviews = mocked.editPreview.mock.calls.length;
    let started = true;
    act(() => { started = result.current.tryAgain(declined); });
    expect(started).toBe(false);
    await settle();
    expect(mocked.editPreview.mock.calls.length).toBe(reviews);
    expect(result.current.budget?.name).toBe("Original");
  });

  // Brief 03 wave 3: the pieces joined. The first subcategory, added from a category's manager,
  // reaches the newer format's review; Later keeps what was typed and saves nothing.
  it("the first subcategory added from a category's manager is reviewed first (the newer format)", async () => {
    const food = { id: "food", name: "Food", group: "Living", target: 0 };
    mocked.load.mockResolvedValue({ ...status, budget: { ...structuredClone(budget), categories: [food] } });
    mocked.action.mockImplementation(async (b: Budget, a: { id: string; categoryId: string; name: string }) => ({
      ...b, subcategories: [{ id: a.id, categoryId: a.categoryId, name: a.name, archived: false }],
    }));
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      approval?.previewKey === "up1" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("CONFIRM_UPGRADE:"));
    mocked.editPreview.mockResolvedValue(review("up1", ["upgrade"]));
    const { result } = await start();
    const onSaved = vi.fn();
    render(<SubcategoryManager budget={result.current.budget!} category={food} transform={(fn) => result.current.transform(fn)} onSaved={onSaved} />);
    const field = screen.getByRole("textbox", { name: "New subcategory of Food" });
    fireEvent.change(field, { target: { value: "Coffee" } });
    await act(async () => { fireEvent.submit(field.closest("form")!); });
    await settle();
    expect(result.current.reviewing?.review.approvals).toEqual(["upgrade"]);
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    expect(onSaved).not.toHaveBeenCalled();
    expect(result.current.budget?.subcategories ?? []).toEqual([]);
    expect((field as HTMLInputElement).value).toBe("Coffee");
    // Approved: made once, with the review's key.
    await act(async () => { fireEvent.submit(field.closest("form")!); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1", { previewKey: "up1" }, false);
    expect(result.current.budget?.subcategories?.map((s) => s.name)).toEqual(["Coffee"]);
    expect(onSaved).toHaveBeenCalledWith("Added Coffee to Food.");
  });

  // Request 35: the budget's Add subcategory field (SubcategoryRows) is the same path: the first
  // subcategory reaches the newer format's review; Later keeps the name and saves nothing, and
  // approving saves it once, with the review's key.
  it("the first subcategory added from the budget's field is reviewed first (the newer format)", async () => {
    const food = { id: "food", name: "Food", group: "Living", target: 0 };
    mocked.load.mockResolvedValue({ ...status, budget: { ...structuredClone(budget), categories: [food] } });
    mocked.action.mockImplementation(async (b: Budget, a: { id: string; categoryId: string; name: string }) => ({
      ...b, subcategories: [{ id: a.id, categoryId: a.categoryId, name: a.name, archived: false }],
    }));
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      approval?.previewKey === "up1" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("CONFIRM_UPGRADE:"));
    mocked.editPreview.mockResolvedValue(review("up1", ["upgrade"]));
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
    expect(result.current.reviewing?.review.approvals).toEqual(["upgrade"]);
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    expect(onSaved).not.toHaveBeenCalled();
    expect(onDone).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(result.current.budget?.subcategories ?? []).toEqual([]);
    expect((field as HTMLInputElement).value).toBe("Coffee");
    await act(async () => { fireEvent.keyDown(field, { key: "Enter" }); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1", { previewKey: "up1" }, false);
    expect(result.current.budget?.subcategories?.map((s) => s.name)).toEqual(["Coffee"]);
    // One subcategory: both tries sent the same id.
    const ids = mocked.action.mock.calls.map(([, a]) => (a as { id: string }).id);
    expect(new Set(ids).size).toBe(1);
    expect(onSaved).toHaveBeenCalledWith("Added Coffee to Food.");
    expect(onDone).toHaveBeenCalledWith(true);
  });

  // Brief 03b's own refusals (money back, a category's delete, a payee rule's apply) come from the
  // action, before anything is committed: the sheet answers them, and no review is asked for.
  it.each([
    "STALE_PREVIEW: The expense, the deposit or what came back has changed since you checked.",
    "STALE_PREVIEW: The category or its history has changed since you checked.",
    "STALE_PREVIEW: The transactions these rules would change have changed.",
  ])("a sheet's preview gone stale is the sheet's to answer, never a review: %s", async (refusal) => {
    const { result } = await start();
    let failure: unknown;
    await act(async () => {
      await result.current.transform(async () => { throw new Error(refusal); }).catch((e) => { failure = e; });
    });
    await settle();
    expect(engineCode(failure)).toBe(STALE_PREVIEW);
    expect(mocked.editPreview).not.toHaveBeenCalled();
    expect(result.current.reviewing).toBeNull();
    expect(result.current.budget?.name).toBe("Original");
  });

  it("a declined change made through transform throws ReviewDeclined, not an applied-change error", async () => {
    mocked.commit.mockImplementation(() => refuse("CONFIRM_UPGRADE:"));
    mocked.editPreview.mockResolvedValue(review("k1", ["upgrade"]));
    const { result } = await start();
    let failure: unknown;
    let done!: Promise<void>;
    act(() => { done = result.current.transform(async (b) => ({ ...b, name: "Protected" })).catch((e) => { failure = e; }); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("later"); await done; });
    expect(failure).toBeInstanceOf(ReviewDeclined);
    expect(failure).not.toBeInstanceOf(AppliedChangeError);
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.operation).toBe("");
  });

  // Brief 04 (F05 in imports): a bank file, SimpleFIN or IBKR import is applied to the draft and
  // saved through transform, so a change to protected entries is reviewed like any edit.
  it("an import saved through transform asks first, then saves with the review's key", async () => {
    mocked.commit.mockImplementation((_token: string, approval?: { previewKey: string }) =>
      approval?.previewKey === "k1" ? Promise.resolve({ ...status, token: "1:1" }) : refuse("CONFIRM_RECONCILED:"));
    mocked.editPreview.mockResolvedValue(review("k1"));
    const { result } = await start();
    let done!: Promise<void>;
    act(() => { done = result.current.transform(async (b) => ({ ...b, name: "Imported" })); });
    await settle();
    expect(result.current.reviewing?.review.previewKey).toBe("k1");
    await act(async () => { result.current.reviewing!.answer("approve"); await done; });
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1", { previewKey: "k1" }, false);
    expect(result.current.budget?.name).toBe("Imported");
    expect(result.current.sync).toBe("saved");
  });

  it("reviews a protected Undo first: canceled, neither stack moves; approved, it saves and moves once", async () => {
    mocked.load.mockResolvedValue({ ...status, budget: structuredClone(protectedBudget) });
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Memo edit"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    expect(mocked.commit).toHaveBeenLastCalledWith("0:1");
    mocked.status.mockResolvedValue({ ...status, token: "1:1" });
    mocked.editPreview.mockResolvedValue(review("u1"));
    const commits = mocked.commit.mock.calls.length;
    // Cancel: nothing saved, nothing moved.
    act(() => { expect(result.current.undo()).toBe(true); });
    await settle();
    expect(mocked.editPreview).toHaveBeenLastCalledWith("1:1", expect.anything());
    await act(async () => { result.current.reviewing!.answer("later"); });
    expect(mocked.commit.mock.calls.length).toBe(commits);
    expect(result.current.budget?.name).toBe("Memo edit");
    expect(result.current.canUndo).toBe(true);
    expect(result.current.canRedo).toBe(false);
    // Approve: saved as history with the key, then the history moves one step.
    mocked.commit.mockResolvedValue({ ...status, token: "2:1" });
    let outcome!: Promise<string>;
    act(() => { outcome = result.current.travelNow(); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("approve"); });
    expect(await outcome).toBe("moved");
    expect(mocked.commit).toHaveBeenLastCalledWith("1:1", { previewKey: "u1" }, true);
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(true);
  });

  // Review 5: a declined Undo says so too, and its Try again is the same Undo, reviewed again.
  it("a declined protected Undo offers Try again, which asks again and moves once approved", async () => {
    mocked.load.mockResolvedValue({ ...status, budget: structuredClone(protectedBudget) });
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Memo edit"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    mocked.status.mockResolvedValue({ ...status, token: "1:1" });
    mocked.editPreview.mockResolvedValue(review("u1"));
    act(() => { result.current.undo(); });
    await settle();
    const before = result.current.notSaved;
    await act(async () => { result.current.reviewing!.answer("later"); });
    await settle();
    const declined = result.current.notSaved;
    expect(declined).toBeGreaterThan(before);
    expect(result.current.budget?.name).toBe("Memo edit");
    mocked.commit.mockResolvedValue({ ...status, token: "2:1" });
    act(() => { expect(result.current.tryAgain(declined)).toBe(true); });
    await settle();
    expect(result.current.reviewing?.review.previewKey).toBe("u1");
    await act(async () => { result.current.reviewing!.answer("approve"); });
    await settle();
    expect(mocked.commit).toHaveBeenLastCalledWith("1:1", { previewKey: "u1" }, true);
    expect(result.current.budget?.name).toBe("Original");
    expect(result.current.canRedo).toBe(true);
    // A caller that waits for the step (an assistant card's Undo) answers a decline itself: no message.
    mocked.status.mockResolvedValue({ ...status, token: "2:1" });
    let outcome!: Promise<string>;
    act(() => { outcome = result.current.travelNow(true); });
    await settle();
    await act(async () => { result.current.reviewing!.answer("later"); });
    expect(await outcome).toBe("declined");
    expect(result.current.notSaved).toBe(declined);
  });

  it("a protected Undo whose save fails moves nothing and puts the draft back", async () => {
    mocked.load.mockResolvedValue({ ...status, budget: structuredClone(protectedBudget) });
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Memo edit"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    mocked.status.mockResolvedValue({ ...status, token: "1:1" });
    mocked.editPreview.mockResolvedValue(review("u1", []));
    mocked.commit.mockRejectedValue(new Error("Disk unavailable"));
    let outcome!: Promise<string>;
    act(() => { outcome = result.current.travelNow(); });
    await settle();
    expect(await outcome).toBe("failed");
    expect(result.current.budget?.name).toBe("Memo edit");
    expect(lastPushed().name).toBe("Memo edit");
    expect(result.current.canUndo).toBe(true);
    expect(result.current.canRedo).toBe(false);
    expect(result.current.error).toContain("Disk unavailable");
  });

  it("an ordinary Undo stays immediate and is saved as history", async () => {
    const { result } = await start();
    act(() => result.current.edit((b) => { b.name = "Changed"; }));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    act(() => { result.current.undo(); });
    // Shown at once, with no review asked.
    expect(result.current.budget?.name).toBe("Original");
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(mocked.editPreview).not.toHaveBeenCalled();
    expect(mocked.commit).toHaveBeenLastCalledWith("1:1", undefined, true);
  });
});
