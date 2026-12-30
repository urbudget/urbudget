import { act, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RefreshCw } from "lucide-react";
import {
  BusyLabel,
  BusySpinner,
  Held,
  PageHidden,
  PageProgress,
  PageProgressSlot,
  SLOW_MS,
  SlowSpinner,
  TYPING_PAUSE_MS,
  WARM_AFTER,
  forgetPages,
  keepEra,
  keepPage,
  keepPagesFor,
  keptPage,
  useOpenWhenReady,
  usePageData,
  warmPage,
} from "./page";

/** A read that finishes when the test says. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}
const settle = () => act(async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
});

beforeEach(() => {
  forgetPages();
  keepPagesFor("budget-a");
});
afterEach(() => vi.useRealTimers());

type Props = { scope: string; deps: unknown[]; load: (signal: AbortSignal) => Promise<string> };
const usePage = ({ scope, deps, load }: Props) => usePageData("test", scope, load, deps);

it("opens again on what it showed for the same scope, without reading it again", async () => {
  const budget = {};
  const load = vi.fn(async () => "March");
  const first = renderHook(usePage, { initialProps: { scope: "2026-03", deps: [budget], load } });
  expect(first.result.current.data).toBeUndefined();
  await settle();
  expect(first.result.current).toMatchObject({ data: "March", current: true, error: undefined });
  first.unmount();
  const again = renderHook(usePage, { initialProps: { scope: "2026-03", deps: [budget], load } });
  expect(again.result.current).toMatchObject({ data: "March", current: true });
  await settle();
  expect(load).toHaveBeenCalledTimes(1);
});

it("never hands one scope's data to another, even for a frame", async () => {
  const budget = {};
  const reads = { "2026-03": deferred<string>(), "2026-04": deferred<string>() };
  const { result, rerender } = renderHook(usePage, {
    initialProps: { scope: "2026-03", deps: [budget], load: () => reads["2026-03"].promise },
  });
  reads["2026-03"].resolve("March");
  await settle();
  expect(result.current.data).toBe("March");
  rerender({ scope: "2026-04", deps: [budget], load: () => reads["2026-04"].promise });
  expect(result.current.data).toBeUndefined();
  expect(result.current.current).toBe(false);
  reads["2026-04"].resolve("April");
  await settle();
  expect(result.current).toMatchObject({ data: "April", current: true });
  // Back to March: its own figures, at once.
  rerender({ scope: "2026-03", deps: [budget], load: () => reads["2026-03"].promise });
  expect(result.current).toMatchObject({ data: "March", current: true });
});

it("holds the last data for the same scope while a newer snapshot is read, marked not current", async () => {
  const before = {};
  const after = {};
  const next = deferred<string>();
  const { result, rerender } = renderHook(usePage, { initialProps: { scope: "all", deps: [before], load: async () => "old" } });
  await settle();
  rerender({ scope: "all", deps: [after], load: () => next.promise });
  expect(result.current).toMatchObject({ data: "old", current: false });
  next.resolve("new");
  await settle();
  expect(result.current).toMatchObject({ data: "new", current: true });
  // Undo: the snapshot before is the very object again, and its data is still there.
  rerender({ scope: "all", deps: [before], load: () => new Promise<string>(() => {}) });
  expect(result.current).toMatchObject({ data: "old", current: true });
});

it("forgets everything when another budget opens", async () => {
  const load = vi.fn(async () => "A's figures");
  const first = renderHook(usePage, { initialProps: { scope: "overview", deps: [], load } });
  await settle();
  expect(first.result.current.data).toBe("A's figures");
  first.unmount();
  keepPagesFor("budget-b");
  const other = renderHook(usePage, { initialProps: { scope: "overview", deps: [], load: () => new Promise<string>(() => {}) } });
  expect(other.result.current.data).toBeUndefined();
  // The same budget again doesn't forget.
  keepPagesFor("budget-b");
  expect(other.result.current.data).toBeUndefined();
});

it("stops a read whose scope or snapshot has changed", async () => {
  const signals: AbortSignal[] = [];
  const load = (signal: AbortSignal) => {
    signals.push(signal);
    return new Promise<string>(() => {});
  };
  const { rerender, unmount } = renderHook(usePage, { initialProps: { scope: "a", deps: [], load } });
  await settle();
  rerender({ scope: "b", deps: [], load });
  await settle();
  expect(signals[0].aborted).toBe(true);
  expect(signals[1].aborted).toBe(false);
  unmount();
  await settle();
  expect(signals[1].aborted).toBe(true);
});

it("is slow only once the wait has lasted the threshold", async () => {
  vi.useFakeTimers();
  const read = deferred<string>();
  const { result } = renderHook(usePage, { initialProps: { scope: "a", deps: [], load: () => read.promise } });
  act(() => vi.advanceTimersByTime(SLOW_MS - 1));
  expect(result.current.slow).toBe(false);
  act(() => vi.advanceTimersByTime(1));
  expect(result.current.slow).toBe(true);
  read.resolve("done");
  await settle();
  expect(result.current).toMatchObject({ data: "done", slow: false });
});

it("isn't slow at all for a quick read", async () => {
  vi.useFakeTimers();
  const { result } = renderHook(usePage, { initialProps: { scope: "a", deps: [], load: async () => "quick" } });
  await settle();
  act(() => vi.advanceTimersByTime(SLOW_MS * 3));
  expect(result.current).toMatchObject({ data: "quick", slow: false });
});

it("keeps the last good data when a read fails, and tries again on reload", async () => {
  const before = {};
  const after = {};
  const { result, rerender } = renderHook(usePage, { initialProps: { scope: "a", deps: [before], load: async () => "good" } });
  await settle();
  let fail = true;
  const load = vi.fn(async () => {
    if (fail) throw new Error("The engine is busy.");
    return "better";
  });
  rerender({ scope: "a", deps: [after], load });
  await settle();
  expect(result.current).toMatchObject({ data: "good", current: false, error: "The engine is busy.", slow: false });
  fail = false;
  act(() => result.current.reload());
  // Trying again: the error goes, the last good data stays.
  expect(result.current).toMatchObject({ data: "good", error: undefined });
  await settle();
  expect(result.current).toMatchObject({ data: "better", current: true, error: undefined });
});

it("an error belongs to its own scope", async () => {
  const { result, rerender } = renderHook(usePage, {
    initialProps: { scope: "a", deps: [], load: () => Promise.reject(new Error("No.")) },
  });
  await settle();
  expect(result.current.error).toBe("No.");
  rerender({ scope: "b", deps: [], load: () => new Promise<string>(() => {}) });
  expect(result.current.error).toBeUndefined();
});

it("never lets an older snapshot's late read replace a newer one's", async () => {
  const one = {};
  const two = {};
  const slow = deferred<string>();
  const firstPage = renderHook(usePage, { initialProps: { scope: "a", deps: [one], load: () => slow.promise } });
  // A second view of the same page, already on the newer snapshot.
  const secondPage = renderHook(usePage, { initialProps: { scope: "a", deps: [two], load: async () => "two" } });
  await settle();
  slow.resolve("one");
  await settle();
  expect(secondPage.result.current).toMatchObject({ data: "two", current: true });
  expect(firstPage.result.current).toMatchObject({ data: "one", current: true });
});

// Review 7 (A7-F2): a scope typed a key at a time (an amount in a preview) is read once typing
// pauses, as the phones read theirs, not at each key.
type Typed = Props & { text: string };
const useTyped = ({ scope, deps, load, text }: Typed) => usePageData("typed", scope, load, deps, { typed: text });

it("reads a typed scope once typing pauses, and only the last one typed", async () => {
  vi.useFakeTimers();
  const budget = {};
  const load = vi.fn(async (signal: AbortSignal) => (signal.aborted ? "stopped" : "read"));
  const { result, rerender } = renderHook(useTyped, { initialProps: { scope: "40", text: "40.00", deps: [budget], load } });
  // What it opens with is read at once.
  await settle();
  expect(load).toHaveBeenCalledTimes(1);
  expect(result.current).toMatchObject({ data: "read", current: true });
  // Each key starts the pause over, a key that leaves the scope as it was too ("123" to "123.");
  // what was typed meanwhile is never read.
  for (const [scope, text] of [["1", "1"], ["12", "12"], ["123", "123"], ["123", "123."]]) {
    rerender({ scope, text, deps: [budget], load });
    act(() => vi.advanceTimersByTime(TYPING_PAUSE_MS - 1));
    await settle();
    expect(result.current).toMatchObject({ data: undefined, current: false });
  }
  expect(load).toHaveBeenCalledTimes(1);
  act(() => vi.advanceTimersByTime(1));
  await settle();
  expect(load).toHaveBeenCalledTimes(2);
  expect(result.current).toMatchObject({ data: "read", current: true });
  // Typed back to a scope already read: shown at once, with nothing to read.
  rerender({ scope: "40", text: "40", deps: [budget], load });
  expect(result.current).toMatchObject({ data: "read", current: true });
  act(() => vi.advanceTimersByTime(TYPING_PAUSE_MS * 2));
  await settle();
  expect(load).toHaveBeenCalledTimes(2);
});

it("reads a typed scope at once for a new snapshot or a reload", async () => {
  vi.useFakeTimers();
  const load = vi.fn(async () => "read");
  const { result, rerender } = renderHook(useTyped, { initialProps: { scope: "40", text: "40", deps: [{}], load } });
  await settle();
  // The budget changed: the scope shown is read again straight away.
  rerender({ scope: "40", text: "40", deps: [{}], load });
  await settle();
  expect(load).toHaveBeenCalledTimes(2);
  act(() => result.current.reload());
  await settle();
  expect(load).toHaveBeenCalledTimes(3);
});

it("never shows a typed scope's read once another has been typed", async () => {
  vi.useFakeTimers();
  const reads = [deferred<string>(), deferred<string>()];
  const signals: AbortSignal[] = [];
  const load = (signal: AbortSignal) => {
    signals.push(signal);
    return reads[signals.length - 1].promise;
  };
  const opened: Props["load"] = async () => "opened";
  const { result, rerender } = renderHook(useTyped, { initialProps: { scope: "", text: "", deps: [] as unknown[], load: opened } });
  await settle();
  rerender({ scope: "5", text: "5", deps: [], load });
  act(() => vi.advanceTimersByTime(TYPING_PAUSE_MS));
  await settle();
  // A key that leaves "5" as it was joins its read, on its way.
  rerender({ scope: "5", text: "5.", deps: [], load });
  await settle();
  expect(signals).toHaveLength(1);
  expect(signals[0].aborted).toBe(false);
  // "5" is on its way when "6" is typed: it's stopped, and what it brings back is not shown.
  rerender({ scope: "6", text: "6", deps: [], load });
  await settle();
  expect(signals[0].aborted).toBe(true);
  reads[0].resolve("five");
  await settle();
  expect(result.current).toMatchObject({ data: undefined, current: false });
  act(() => vi.advanceTimersByTime(TYPING_PAUSE_MS));
  await settle();
  expect(signals).toHaveLength(2);
  reads[1].resolve("six");
  await settle();
  expect(result.current).toMatchObject({ data: "six", current: true });
});

it("reads nothing without a loader", async () => {
  vi.useFakeTimers();
  const { result } = renderHook(() => usePageData<string>("test", "a", null, []));
  act(() => vi.advanceTimersByTime(SLOW_MS * 2));
  expect(result.current).toMatchObject({ data: undefined, current: false, slow: false });
});

it("works a page out ahead once per scope, after the window settles", async () => {
  vi.useFakeTimers();
  const budget = {};
  const load = vi.fn(async () => "ahead");
  warmPage("test", "overview", load, [budget]);
  act(() => vi.advanceTimersByTime(WARM_AFTER - 1));
  expect(load).not.toHaveBeenCalled();
  act(() => vi.advanceTimersByTime(1));
  await settle();
  expect(load).toHaveBeenCalledTimes(1);
  // Asked again for the same scope and snapshot: nothing more to do.
  warmPage("test", "overview", load, [budget]);
  act(() => vi.advanceTimersByTime(WARM_AFTER));
  await settle();
  expect(load).toHaveBeenCalledTimes(1);
  // The page opens on it.
  const page = renderHook(usePage, { initialProps: { scope: "overview", deps: [budget], load } });
  expect(page.result.current).toMatchObject({ data: "ahead", current: true });
});

it("stops working ahead when the scope changes, before or during the read", async () => {
  vi.useFakeTimers();
  const early = vi.fn(async () => "never");
  const cancelEarly = warmPage("test", "overview", early, [{}]);
  cancelEarly();
  act(() => vi.advanceTimersByTime(WARM_AFTER));
  await settle();
  expect(early).not.toHaveBeenCalled();

  let signal: AbortSignal | undefined;
  const during = vi.fn((s: AbortSignal) => {
    signal = s;
    return new Promise<string>(() => {});
  });
  const cancelDuring = warmPage("test", "overview", during, [{}]);
  act(() => vi.advanceTimersByTime(WARM_AFTER));
  await settle();
  expect(during).toHaveBeenCalledTimes(1);
  cancelDuring();
  await settle();
  expect(signal?.aborted).toBe(true);
});

it("a page opened while its data is worked out ahead waits for that read rather than asking again", async () => {
  vi.useFakeTimers();
  const budget = {};
  const read = deferred<string>();
  const load = vi.fn(() => read.promise);
  const cancel = warmPage("test", "overview", load, [budget]);
  act(() => vi.advanceTimersByTime(WARM_AFTER));
  await settle();
  const page = renderHook(usePage, { initialProps: { scope: "overview", deps: [budget], load } });
  await settle();
  // The page opening stops the work ahead; the read carries on for the page.
  cancel();
  read.resolve("shared");
  await settle();
  expect(load).toHaveBeenCalledTimes(1);
  expect(page.result.current).toMatchObject({ data: "shared", current: true });
});

it("keeps the same hooks when progress starts and hides while its page is away", () => {
  const errors = vi.spyOn(console, "error");
  try {
    const progress = (active: boolean, hidden: boolean) => (
      <PageHidden.Provider value={hidden}>
        <PageProgress active={active} />
      </PageHidden.Provider>
    );
    const { container, rerender, unmount } = render(progress(false, false));
    rerender(progress(true, false));
    expect(container.querySelector(".page-progress.on")).toBeTruthy();
    rerender(progress(true, true));
    expect(container.querySelector(".page-progress.on")).toBeNull();
    rerender(progress(false, false));
    expect(errors).not.toHaveBeenCalled();
    unmount();
  } finally {
    errors.mockRestore();
  }
});

it("draws one progress line in the slot, however many pages are slow", () => {
  const { container, rerender } = render(
    <PageProgressSlot>
      <PageProgress active={false} />
      <PageProgress active={false} />
    </PageProgressSlot>,
  );
  expect(container.querySelectorAll(".page-progress")).toHaveLength(1);
  expect(container.querySelector(".page-progress.on")).toBeNull();
  rerender(
    <PageProgressSlot>
      <PageProgress active />
      <PageProgress active />
    </PageProgressSlot>,
  );
  expect(container.querySelectorAll(".page-progress.on")).toHaveLength(1);
  expect(screen.getByRole("progressbar")).toBeTruthy();
  rerender(
    <PageProgressSlot>
      <PageProgress active={false} />
      <PageProgress active />
    </PageProgressSlot>,
  );
  expect(container.querySelector(".page-progress.on")).not.toBeNull();
  rerender(
    <PageProgressSlot>
      <PageProgress active={false} />
    </PageProgressSlot>,
  );
  expect(container.querySelector(".page-progress.on")).toBeNull();
});

it("shows a slow spinner only once the wait has lasted, keeping its room meanwhile", () => {
  vi.useFakeTimers();
  const { container } = render(<SlowSpinner label="Reading" />);
  const spinner = container.querySelector(".slow-spinner")!;
  expect(spinner.classList.contains("shown")).toBe(false);
  expect(screen.queryByRole("status")).toBeNull();
  act(() => vi.advanceTimersByTime(SLOW_MS));
  expect(spinner.classList.contains("shown")).toBe(true);
  expect(screen.getByRole("status", { name: "Reading" })).toBeTruthy();
});

it("opens something that comes with its data once that's in, or once it's slow, and then stays open", () => {
  vi.useFakeTimers();
  const quick = renderHook(({ ready }) => useOpenWhenReady(ready), { initialProps: { ready: false } });
  expect(quick.result.current).toBe(false);
  quick.rerender({ ready: true });
  expect(quick.result.current).toBe(true);
  quick.rerender({ ready: false });
  expect(quick.result.current).toBe(true);
  const slow = renderHook(({ ready }) => useOpenWhenReady(ready), { initialProps: { ready: false } });
  act(() => vi.advanceTimersByTime(SLOW_MS));
  expect(slow.result.current).toBe(true);
});

it("never lets go of what a page on screen shows, however many others are read meanwhile", async () => {
  const load = vi.fn(async () => "mine");
  const { result, rerender } = renderHook(usePage, { initialProps: { scope: "x", deps: [], load } });
  await settle();
  for (let i = 0; i < 80; i++) {
    const other = renderHook(() => usePageData("other", String(i), async () => i, []));
    await settle();
    other.unmount();
  }
  rerender({ scope: "x", deps: [], load });
  await settle();
  expect(result.current).toMatchObject({ data: "mine", current: true, slow: false });
  expect(load).toHaveBeenCalledTimes(1);
});

it("forgets a failure once a later read of the same scope succeeds", async () => {
  const budget = {};
  let fail = true;
  const load = vi.fn(async () => {
    if (fail) throw new Error("busy");
    return "ok";
  });
  const { result, rerender } = renderHook(usePage, { initialProps: { scope: "A", deps: [budget], load } });
  await settle();
  expect(result.current.error).toBe("busy");
  fail = false;
  rerender({ scope: "B", deps: [budget], load });
  await settle();
  rerender({ scope: "A", deps: [budget], load });
  await settle();
  expect(result.current).toMatchObject({ data: "ok", current: true, error: undefined });
});

it("never lets an older read's failure stand over newer news", async () => {
  const read = deferred<string>();
  const { result } = renderHook(usePage, { initialProps: { scope: "a", deps: [], load: () => read.promise } });
  await settle();
  // An action says what's what meanwhile (a connection's new status), then the read fails.
  act(() => result.current.set("from the action"));
  read.reject(new Error("too late"));
  await settle();
  expect(result.current).toMatchObject({ data: "from the action", error: undefined });
});

it("reads a service again each time a page opens, showing what's kept, held, meanwhile", async () => {
  let n = 0;
  const load = vi.fn(async () => `status ${++n}`);
  const useService = () => usePageData("service", "", load, [], { service: true });
  const first = renderHook(useService);
  await settle();
  expect(first.result.current).toMatchObject({ data: "status 1", current: true });
  first.unmount();
  const read = deferred<string>();
  load.mockImplementationOnce(() => read.promise);
  const again = renderHook(useService);
  expect(again.result.current).toMatchObject({ data: "status 1", current: false });
  read.resolve("status 2");
  await settle();
  expect(again.result.current).toMatchObject({ data: "status 2", current: true });
  expect(load).toHaveBeenCalledTimes(2);
});

it("reads a service again when a list that asks for it opens again", async () => {
  let n = 0;
  const load = vi.fn(async () => `list ${++n}`);
  const { result, rerender } = renderHook(({ open }) => usePageData("list", "", open ? load : null, [], { service: true }), {
    initialProps: { open: true },
  });
  await settle();
  rerender({ open: false });
  rerender({ open: true });
  await settle();
  expect(load).toHaveBeenCalledTimes(2);
  expect(result.current.data).toBe("list 2");
});

it("doesn't keep, under another budget, what was read for the last one", async () => {
  const era = keepEra();
  keepPagesFor("budget-b");
  // A read for budget A that comes back now.
  keepPage("thread", "t_1", "A's conversation", era);
  expect(keptPage("thread", "t_1")).toBeUndefined();
  keepPage("thread", "t_1", "B's conversation", keepEra());
  expect(keptPage("thread", "t_1")).toBe("B's conversation");
});

it("works a scope out ahead once, not again for each edit since", async () => {
  vi.useFakeTimers();
  const before = {};
  const load = vi.fn(async () => "figures");
  warmPage("test", "overview", load, [before]);
  await vi.advanceTimersByTimeAsync(WARM_AFTER);
  expect(load).toHaveBeenCalledTimes(1);
  // An edit: a new snapshot. What's kept for the scope opens held and is read when the page opens.
  warmPage("test", "overview", load, [{}]);
  await vi.advanceTimersByTimeAsync(WARM_AFTER * 2);
  expect(load).toHaveBeenCalledTimes(1);
});

it("keeps each page's data by itself: looking through many of one lets go of none of another's", async () => {
  vi.useFakeTimers();
  const budget = {};
  const read = async (name: string, scope: string) => {
    const page = renderHook(() => usePageData(name, scope, async () => `${name} ${scope}`, [budget]));
    await settle();
    page.unmount();
  };
  await read("reports", "the year");
  for (let i = 0; i < 80; i++) await read("payeeDetail", `payee ${i}`);
  const load = vi.fn(async () => "read again");
  const again = renderHook(() => usePageData("reports", "the year", load, [budget]));
  expect(again.result.current.data).toBe("reports the year");
  // A page's own keep has an end: the first payees looked at are read again.
  expect(renderHook(() => usePageData("payeeDetail", "payee 0", load, [budget])).result.current.data).toBeUndefined();
});

it("works out next what a page worked out ahead leads to, unless that's been stopped", async () => {
  vi.useFakeTimers();
  const budget = {};
  const detail = vi.fn(async () => "Market's details");
  const first = (names: string[]) => [warmPage("payeeDetail", names[0], detail, [budget], { after: 0 })];
  const stop = warmPage("payees", null, async () => ["Market"], [budget], undefined, first);
  await act(async () => void (await vi.advanceTimersByTimeAsync(WARM_AFTER + 10)));
  expect(detail).toHaveBeenCalledTimes(1);
  expect(renderHook(() => usePageData("payeeDetail", "Market", detail, [budget])).result.current.data).toBe("Market's details");
  stop();
  forgetPages();
  const late = warmPage("payees", null, async () => ["Market"], [budget], undefined, first);
  late();
  await act(async () => void (await vi.advanceTimersByTimeAsync(2 * WARM_AFTER)));
  expect(detail).toHaveBeenCalledTimes(1);
});

it("waits to work ahead until the window is quiet", async () => {
  vi.useFakeTimers();
  let quiet = false;
  const load = vi.fn(async () => "figures");
  warmPage("test", "overview", load, [{}], { settled: () => quiet });
  await vi.advanceTimersByTimeAsync(WARM_AFTER * 3);
  expect(load).not.toHaveBeenCalled();
  quiet = true;
  await vi.advanceTimersByTimeAsync(WARM_AFTER);
  expect(load).toHaveBeenCalledTimes(1);
});

it("holds content so it can't be used, laid out as if unwrapped", () => {
  const { container, rerender } = render(<Held when><button>Apply</button></Held>);
  const held = container.querySelector(".held")!;
  expect(held.hasAttribute("inert")).toBe(true);
  expect(held.getAttribute("aria-busy")).toBe("true");
  rerender(<Held when={false}><button>Apply</button></Held>);
  expect(held.hasAttribute("inert")).toBe(false);
});

it("says an action is under way only once it's slow", () => {
  vi.useFakeTimers();
  const { container, rerender } = render(<button><BusySpinner busy={false} icon={RefreshCw} /> <BusyLabel busy={false} idle="Save" working="Saving…" /></button>);
  rerender(<button><BusySpinner busy icon={RefreshCw} /> <BusyLabel busy idle="Save" working="Saving…" /></button>);
  expect(container.textContent).toContain("Save");
  expect(container.querySelector(".spin")).toBeNull();
  act(() => vi.advanceTimersByTime(SLOW_MS));
  expect(container.textContent).toContain("Saving…");
  expect(container.querySelector(".spin")).not.toBeNull();
});

it("goes on to the next page worked out ahead when the one before is stopped and its read never comes back", async () => {
  vi.useFakeTimers();
  const budget = {};
  const lost = vi.fn(() => new Promise<string>(() => {}));
  const load = vi.fn(async () => "ready");
  const stop = warmPage("test", "lost", lost, [budget], { after: 0 });
  warmPage("test", "next", load, [budget], { after: 0 });
  await act(async () => { await vi.advanceTimersByTimeAsync(10); });
  // One at a time: the second waits its turn.
  expect(lost).toHaveBeenCalledTimes(1);
  expect(load).not.toHaveBeenCalled();
  stop();
  await act(async () => { await vi.advanceTimersByTimeAsync(10); });
  expect(load).toHaveBeenCalledTimes(1);
  vi.useRealTimers();
});
