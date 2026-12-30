import { createContext, useCallback, useContext, useEffect, useReducer, useRef, useState, useSyncExternalStore, type CSSProperties, type KeyboardEvent, type ReactNode, type SyntheticEvent } from "react";
import { LoaderCircle, type LucideIcon } from "lucide-react";
import { errorText } from "../format";
import { getLanguage, t } from "../i18n";
import { useLasted } from "../useSteady";

// One way for every page to load what it shows, so none flashes, blanks or jumps:
// - A page asks for its data by a name and a scope (the month, account or filters it is of) and is
//   handed what it last showed for that scope at once, worked out again in place for the budget
//   as it stands now. Another scope's data, or another budget's, never stands in for it.
// - Going from one thing to the next (another payee, month or range) is one step: the last stays
//   whole until the next is all in (Steady), and dims if that's slow.
// - A page with nothing to show yet is laid out from its first frame as it will be, so what comes
//   takes its place and nothing moves: bars where its words and figures go (Bar), or a spinner in
//   the room it will take (Placeholder), either only once it's slow.
// - Quick work says nothing; slow work lights the window's one progress line.
// - A read that fails keeps the last good data on screen and says so there.
// Pages use these rather than their own caches, delays and spinners (pageLoading.test.ts checks).

/** How long work goes unremarked: under this nothing on screen says it's working. */
export const SLOW_MS = 300;
/** How long the window is left alone before the main pages are worked out ahead. */
export const WARM_AFTER = 1500;
/**
 * How long typing must pause before a scope typed a key at a time is read (`typed`): the phones
 * wait the same before their loan previews and the Forecast treatment.
 */
export const TYPING_PAUSE_MS = 150;

type Entry = { deps: readonly unknown[]; data: unknown; stamp: number };
type Flight = { deps: readonly unknown[]; promise: Promise<unknown>; controller: AbortController; users: number; stamp: number };

// What is kept belongs to the budget open now: another budget's figures must never stand in for
// this one's, even for a frame, so opening another forgets everything (`keepPagesFor`). The epoch
// is in every key, so a read that started before can't land after.
let openBudget: string | null = null;
let epoch = 0;
/** Each page's last data by its scope, whichever snapshot of the budget it is of, most recent last. */
const last = new Map<string, Map<string, Entry>>();
/** Each snapshot's data by the snapshot itself (the budget object): undo brings back figures at once. */
let exact = new WeakMap<object, Map<string, Entry>>();
const flights = new Map<string, Flight>();
/** How many pages on screen show each key: what they show is never let go while they do. */
const shown = new Map<string, number>();
let stamps = 0;
// How many scopes each page keeps. By page, so looking through many payees doesn't let go of what
// Reports or the budget's months would have opened on.
const KEPT = 24;
const KEPT_PER_SNAPSHOT = 48;

const same = (a: readonly unknown[], b: readonly unknown[]) => a.length === b.length && a.every((v, i) => Object.is(v, b[i]));
/** The snapshot a page's data is of: the first object it depends on, the budget usually. */
const anchorOf = (deps: readonly unknown[]) => deps.find((d): d is object => typeof d === "object" && d !== null);
/** A page's data is of its budget (the epoch), its scope and the language in use (engines write text in it). */
const keyOf = (name: string, scope: unknown) =>
  `${epoch}\u0000${name}\u0000${getLanguage()}\u0000${typeof scope === "string" ? scope : JSON.stringify(scope ?? null)}`;
const pageOf = (key: string) => key.split("\u0000", 2)[1];
const keptOf = (key: string) => last.get(pageOf(key))?.get(key);

function lookup(key: string, deps: readonly unknown[]): { entry?: Entry; current: boolean } {
  const anchor = anchorOf(deps);
  const hit = anchor ? exact.get(anchor)?.get(key) : undefined;
  if (hit && same(hit.deps, deps)) return { entry: hit, current: true };
  const kept = keptOf(key);
  return kept ? { entry: kept, current: same(kept.deps, deps) } : { current: false };
}

/** Lets the oldest go past `size`, but never what a page on screen shows. */
function trim(map: Map<string, Entry>, size: number) {
  for (const key of map.keys()) {
    if (map.size <= size) return;
    if (!shown.has(key)) map.delete(key);
  }
}

function store(key: string, deps: readonly unknown[], data: unknown, stamp: number) {
  const entry = { deps, data, stamp };
  // A read that started earlier and finished later is of an older snapshot: it never replaces a newer one.
  let page = last.get(pageOf(key));
  if (!page) last.set(pageOf(key), (page = new Map()));
  const kept = page.get(key);
  if (!kept || kept.stamp <= stamp) {
    page.delete(key);
    page.set(key, entry);
    trim(page, KEPT);
  }
  const anchor = anchorOf(deps);
  if (!anchor) return;
  let snapshot = exact.get(anchor);
  if (!snapshot) exact.set(anchor, (snapshot = new Map()));
  const had = snapshot.get(key);
  if (had && had.stamp > stamp) return;
  snapshot.delete(key);
  snapshot.set(key, entry);
  trim(snapshot, KEPT_PER_SNAPSHOT);
}

/**
 * Reads `key` for `deps`, sharing a read already on its way for the same: a page opened while it
 * is worked out ahead waits for that rather than asking again. The read stops once no one wants it.
 */
function join(key: string, deps: readonly unknown[], load: (signal: AbortSignal) => Promise<unknown>, again = false) {
  let flight = flights.get(key);
  if (!flight || again || !same(flight.deps, deps) || flight.controller.signal.aborted) {
    const controller = new AbortController();
    const stamp = ++stamps;
    const born = epoch;
    // Asked at once (an async call runs to its first wait), with a throw becoming a failed read.
    const promise = (async () => load(controller.signal))()
      .then((data) => {
        // What came back is right for its scope and snapshot, even if no one is waiting for it now.
        if (born === epoch) store(key, deps, data, stamp);
        return data;
      });
    const started: Flight = { deps, promise, controller, users: 0, stamp };
    promise.then(
      () => flights.get(key) === started && flights.delete(key),
      () => flights.get(key) === started && flights.delete(key),
    );
    flights.set(key, (flight = started));
  }
  const mine = flight;
  mine.users++;
  let left = false;
  return {
    promise: mine.promise,
    signal: mine.controller.signal,
    stamp: mine.stamp,
    leave() {
      if (left) return;
      left = true;
      // Not at once: a page opening as the work ahead for it stops (one render) picks the read
      // up, rather than it being stopped and asked for again.
      if (--mine.users === 0) queueMicrotask(() => mine.users === 0 && mine.controller.abort());
    },
  };
}

/**
 * Tells the keep which budget is open; opening another forgets every page's data. The App shell
 * calls it as it renders, before any page does, so no page can be handed the last budget's data.
 */
export function keepPagesFor(budgetId: string) {
  if (budgetId === openBudget) return;
  openBudget = budgetId;
  forgetPages();
}

/** Forgets every page's data (another budget, or a test starting afresh). */
export function forgetPages() {
  epoch++;
  last.clear();
  exact = new WeakMap();
  for (const flight of flights.values()) flight.controller.abort();
  flights.clear();
  warming = Promise.resolve();
}

/**
 * Which budget's keep is open now, to take before a read that keepPage's result is kept from: a
 * read that finishes after another budget has opened mustn't be kept under it.
 */
export const keepEra = () => epoch;

export type PageData<T> = {
  /** What to show: this scope's data, for the budget as it stands or (`current` false) as it was. */
  data: T | undefined;
  /** `data` is for the exact snapshot asked for. Held data that isn't can't be acted on: show it inert. */
  current: boolean;
  /** Waiting has lasted long enough to say so (SLOW_MS). */
  slow: boolean;
  /** Why the last read for this scope and snapshot failed; `data` is still the last good one. */
  error: string | undefined;
  /** Reads it again; what's shown stays until the new data is in. */
  reload: () => void;
  /** Puts in what an action has just been told (a connection's new status, say): shown at once, and kept as if read. */
  set: (data: T) => void;
};

export type PageOptions = {
  /**
   * What it reads lives outside the budget, where nothing says when it changes: a connection to a
   * bank or a broker, the account online, the assistant's service. Each time a page opens, what's
   * kept shows at once, held (not `current`), and is read again in place.
   */
  service?: boolean;
  /**
   * What's typed into the fields the scope comes from (an amount in a preview), for a scope typed
   * a key at a time. Once it or the scope changes, the scope is read only when both have stayed the
   * same for TYPING_PAUSE_MS, so the engine isn't asked for a whole-budget read at every key (a key
   * that leaves the scope as it was, "1234" to "1234.", starts the pause over too); what was asked
   * for meanwhile is never read. The scope a page opens with, a read of it already on its way, a
   * reload and a new snapshot of the budget are read at once, as without it.
   */
  typed?: string;
};

/**
 * A page's data: `load` reads it, for `scope` (what it's of besides the budget: a month, an account,
 * filters, as a string or anything JSON can write) and `deps` (what makes it out of date when it
 * changes, as in a React effect: the budget, usually). It returns at once what it last had for that
 * scope, even of an older snapshot, and reads it again when that's not of these `deps`; another
 * scope's data is never returned. A read still on its way when the scope or deps change is
 * stopped (its signal aborts). A null `load` reads nothing.
 */
export function usePageData<T>(
  name: string,
  scope: unknown,
  load: ((signal: AbortSignal) => Promise<T>) | null,
  deps: readonly unknown[],
  { service = false, typed }: PageOptions = {},
): PageData<T> {
  const key = keyOf(name, scope);
  const loader = useRef(load);
  loader.current = load;
  const on = load !== null;
  // A number that changes when one of `deps` does, for the effect below.
  const seen = useRef({ deps, version: 0 });
  if (!same(seen.current.deps, deps)) seen.current = { deps, version: seen.current.version + 1 };
  const version = seen.current.version;
  const ask = `${key}\u0000${version}`;
  const [attempt, setAttempt] = useState(0);
  const [failure, setFailure] = useState<{ key: string; version: number; attempt: number; stamp: number; error: string } | null>(null);
  // This page's own read of what it shows has come back since it opened (a service's must have).
  const [readHere, setReadHere] = useState("");
  // Asked for again after a while of asking nothing (a list that opens and closes): read again too.
  if (!on && readHere) setReadHere("");
  const readNow = useRef(readHere);
  readNow.current = readHere;
  const [, landed] = useReducer((n: number) => n + 1, 0);
  const ran = useRef(attempt);
  // The scope this page was last at and what was typed for it (`typed`): when either changes, the
  // read waits for typing to pause.
  const lastKey = useRef(key);
  const lastTyped = useRef(typed);
  const looked = on ? lookup(key, deps) : { entry: undefined, current: false };
  const entry = looked.entry;
  const current = looked.current && (!service || readHere === ask);
  // A failure says so only while it's the latest word on this scope: a read or an action's news
  // since then (a later stamp) puts it right.
  const error =
    on && failure?.key === key && failure.version === version && failure.attempt === attempt && (!entry || failure.stamp > entry.stamp)
      ? failure.error
      : undefined;
  const slow = useLasted(on && !current && !error, SLOW_MS);
  // What a page on screen shows stays kept, however many others are read meanwhile.
  useEffect(() => {
    if (!on) return;
    shown.set(key, (shown.get(key) ?? 0) + 1);
    return () => {
      const left = (shown.get(key) ?? 1) - 1;
      if (left) shown.set(key, left);
      else shown.delete(key);
    };
  }, [key, on]);
  useEffect(() => {
    const moved = lastKey.current !== key || lastTyped.current !== typed;
    lastKey.current = key;
    lastTyped.current = typed;
    const run = loader.current;
    if (!run) return;
    const again = ran.current !== attempt;
    ran.current = attempt;
    const wanted = seen.current.deps;
    const kept = lookup(key, wanted);
    // Nothing to do when what's kept is of these deps (and, for a service, was read since the
    // page opened). Otherwise it's read. (What a page on screen shows is never let go: above.)
    if (!again && kept.current && (!service || readNow.current === ask)) return;
    let live = true;
    let flight: ReturnType<typeof join> | undefined;
    const read = () => {
      const mine = (flight = join(key, wanted, run, again));
      mine.promise.then(
        () => {
          if (!live) return;
          setReadHere(ask);
          setFailure((was) => (was?.key === key ? null : was));
          landed();
        },
        (e: unknown) => {
          if (live && !mine.signal.aborted) setFailure({ key, version, attempt, stamp: mine.stamp, error: errorText(e) });
        },
      );
    };
    // A typed scope that has just changed waits for typing to pause; another key starts over. One
    // already on its way (the key left it as it was) is joined.
    const going = flights.get(key);
    const joins = !!going && same(going.deps, wanted) && !going.controller.signal.aborted;
    const pause = typed !== undefined && moved && !again && !joins ? setTimeout(read, TYPING_PAUSE_MS) : undefined;
    if (pause === undefined) read();
    return () => {
      live = false;
      clearTimeout(pause);
      flight?.leave();
    };
  }, [key, version, attempt, on, typed]);
  return {
    data: entry?.data as T | undefined,
    current,
    slow,
    error,
    reload: () => setAttempt((n) => n + 1),
    set: (data: T) => {
      // Newer than any read on its way, which then can't replace it.
      store(key, seen.current.deps, data, ++stamps);
      setReadHere(ask);
      setFailure(null);
      landed();
    },
  };
}

/**
 * What a part of a page shows while it moves from one scope to the next (another category picked, one
 * more ticked, another key typed): the last scope's data until the next one's is in, however long that
 * is, so the part doesn't fold up and open again at each. It goes when the next fails, and is never
 * carried to another `within` (a month, or nothing being asked for any more) or budget. It's not of
 * what's picked now, so what shows it is inert until `page.current`, and dims once `page.slow`.
 */
export function useMeanwhile<T>(page: Pick<PageData<T>, "data" | "error">, within = ""): T | undefined {
  const last = useRef<{ era: number; within: string; data: T } | null>(null);
  if (page.data !== undefined) {
    last.current = { era: epoch, within, data: page.data };
    return page.data;
  }
  const kept = last.current;
  return kept && kept.era === epoch && kept.within === within && !page.error ? kept.data : undefined;
}

/**
 * What's kept for a page that keeps its own state as it changes (a conversation, which streams in
 * as it's read): `keptPage` gives the last that was kept for `scope`, `keepPage` keeps it. The same
 * keep as usePageData's, forgotten with it when another budget opens. `era` (keepEra, taken before
 * the read) drops what comes back after another budget has opened.
 */
export function keptPage<T>(name: string, scope: unknown): T | undefined {
  return keptOf(keyOf(name, scope))?.data as T | undefined;
}
export function keepPage<T>(name: string, scope: unknown, data: T, era = epoch) {
  if (era !== epoch) return;
  store(keyOf(name, scope), [], data, ++stamps);
}

// Work done ahead runs one read at a time, so the page in front waits behind one at most.
let warming: Promise<unknown> = Promise.resolve();

export type WarmOptions = {
  /** How long from now it starts (WARM_AFTER). */
  after?: number;
  /**
   * Whether the window is quiet enough: nothing being typed, saved or worked out. Until it says
   * so, each read waits another `after`, so work done ahead never goes before the person's own.
   */
  settled?: () => boolean;
};
/** What to work out next, once the page's data is in (or was kept): it returns what stops that. */
export type WarmNext<T> = (data: T) => (() => void)[];

/**
 * Works a page's data out ahead, so opening the page finds it: the App shell calls it for the main
 * pages once the window has settled. Once per scope: it reads nothing when anything is kept for
 * the scope (an older snapshot's figures open held and are worked out again in place) or a read
 * for it is on its way. Returns what stops it: call that when the scope changes or the page opens.
 */
export function warmPage<T>(
  name: string,
  scope: unknown,
  load: (signal: AbortSignal) => Promise<T>,
  deps: readonly unknown[],
  { after = WARM_AFTER, settled = () => true }: WarmOptions = {},
  then?: WarmNext<T>,
): () => void {
  let stopped = false;
  let more: (() => void)[] = [];
  const next = (data: T) => {
    if (!stopped && born === epoch && then) more = then(data);
  };
  let leave = () => {};
  let timer: ReturnType<typeof setTimeout> | undefined;
  const born = epoch;
  const wait = (ms: number) => new Promise<void>((resolve) => (timer = setTimeout(resolve, ms)));
  void wait(after).then(() => {
    warming = warming.then(async () => {
      while (!stopped && born === epoch && !settled()) await wait(Math.max(after, 250));
      if (stopped || born !== epoch) return;
      const key = keyOf(name, scope);
      const kept = keptOf(key);
      if (kept) return next(kept.data as T);
      if (flights.has(key)) return;
      const flight = join(key, deps, load);
      // Stopped, it holds up nothing after it, whether or not its read ever comes back.
      const left = new Promise<void>((resolve) => (leave = () => (flight.leave(), resolve())));
      await Promise.race([flight.promise.then((data) => next(data as T), () => {}), left]);
      leave();
    });
  });
  return () => {
    stopped = true;
    clearTimeout(timer);
    leave();
    more.forEach((stop) => stop());
  };
}

// The fixed slot for the progress line. Pages say when they're slow (PageProgress); the App shell
// draws one line in one place for all of them (PageProgressSlot), under the page header, over
// the page rather than pushing it down.
const slowPages = new Set<symbol>();
const slowListeners = new Set<() => void>();
const tellSlow = () => slowListeners.forEach((listener) => listener());
const SlotContext = createContext(false);
/**
 * A page kept out of sight, as it was, under another opened from it (Reports, under an account
 * opened from a report): nothing in it says it's slow, or takes the page header.
 */
export const PageHidden = createContext(false);

function ProgressLine({ on, label }: { on: boolean; label?: string }) {
  return (
    <>
      <div className={`page-progress${on ? " on" : ""}`} role={on ? "progressbar" : undefined} aria-label={on ? (label ?? t("Updating")) : undefined} aria-hidden={!on || undefined}>
        <i />
      </div>
      {/* What it's waiting for, said rather than shown: the line is all there is to see. */}
      {on && label && <span className="sr-only" role="status">{label}</span>}
    </>
  );
}

/**
 * Says the page is slow to load or refresh: pass the `slow` usePageData gives (or anything that
 * has already waited SLOW_MS). Under the App shell's slot it's drawn there, as the window's one
 * line; elsewhere it draws its own, over the top of what contains it.
 */
export function PageProgress({ active: wanted, label }: { active: boolean; label?: string }) {
  const slotted = useContext(SlotContext);
  const hidden = useContext(PageHidden);
  const active = wanted && !hidden;
  const token = useRef(Symbol("page"));
  useEffect(() => {
    if (!slotted || !active) return;
    const mine = token.current;
    slowPages.add(mine);
    tellSlow();
    return () => {
      slowPages.delete(mine);
      tellSlow();
    };
  }, [slotted, active]);
  return slotted ? null : <ProgressLine on={active} label={label} />;
}

/**
 * The window's one progress line, in a slot that's always there (it takes no room): lit while
 * any page under it says it's slow, or `active` (the month's totals being worked out, say).
 */
export function PageProgressSlot({ active = false, label, children }: { active?: boolean; label?: string; children: ReactNode }) {
  const anySlow = useSyncExternalStore(
    (listener) => {
      slowListeners.add(listener);
      return () => slowListeners.delete(listener);
    },
    () => slowPages.size > 0,
  );
  return (
    <SlotContext.Provider value>
      <div className="page-progress-slot">
        <ProgressLine on={active || anySlow} label={active ? label : undefined} />
      </div>
      {children}
    </SlotContext.Provider>
  );
}

/**
 * A spinner for something slow: render it while waiting. It keeps its room from the start and
 * shows only once the wait has lasted SLOW_MS, so a quick load never flashes it. `children` is
 * a few words to show with it, then. Where it's put on screen only once the wait is already slow (a
 * dialog that opens late), `wait={0}` shows it at once.
 */
export function SlowSpinner({ size = 16, label, children, className = "", wait = SLOW_MS }: { size?: number; label?: string; children?: ReactNode; className?: string; wait?: number }) {
  const lasted = useLasted(wait > 0, wait);
  const shown = wait <= 0 || lasted;
  return (
    <span className={`slow-spinner${shown ? " shown" : ""}${className ? ` ${className}` : ""}`} role={shown ? "status" : undefined} aria-label={shown && !children ? (label ?? t("Loading")) : undefined}>
      <LoaderCircle size={size} className="spin" aria-hidden />
      {/* Its words only once it shows: nothing is read out, or found, for a quick wait. */}
      {shown && children}
    </span>
  );
}

/**
 * The spinner of an action under way, in the control that started it (signing in, sending, a
 * sync): nothing until it has lasted SLOW_MS, so a quick one doesn't flash it or shift its label.
 */
export function BusySpinner({ busy, size = 14, icon: Icon }: { busy: boolean; size?: number; icon?: LucideIcon }) {
  const slow = useLasted(busy, SLOW_MS);
  // A control with an icon of its own (Sync's arrows) turns it, rather than adding a spinner.
  if (Icon) return <Icon size={size} className={slow ? "spin" : undefined} aria-hidden />;
  return slow ? <LoaderCircle size={size} className="spin" aria-hidden /> : null;
}

/**
 * A control's label while its action runs: `idle` until the action has lasted SLOW_MS, then
 * `working` ("Saving…"), so a quick save doesn't flash it.
 */
export function BusyLabel({ busy, idle, working }: { busy: boolean; idle: ReactNode; working: ReactNode }) {
  const slow = useLasted(busy, SLOW_MS);
  return <>{slow ? working : idle}</>;
}

/**
 * Content held from before (`when`: an older snapshot's, while it's worked out again or after
 * that failed): there to see, but it can't be used, and screen readers hear it's busy. Laid out as
 * if it weren't wrapped, so it can wrap part of a panel (its figures, not the controls over them).
 */
export function Held({ when, children }: { when: boolean; children: ReactNode }) {
  return (
    <div className="held" inert={when || undefined} aria-busy={when || undefined}>
      {children}
    </div>
  );
}

/**
 * A part that goes from one thing to another (another month, payee or range) in one step: while the
 * next one's figures are on their way (`waiting`), the last one stays whole, then gives way to them
 * all at once, so amounts don't blink out and back and nothing folds up between the two. Once that's
 * slow it dims, with the window's progress line lit, so its figures don't pass for the next one's.
 *
 * `of`: what kind of thing it is (a report's view), for a part that also goes between kinds laid out
 * differently: another kind stays only while the wait goes unnoticed. `room`: what shows with nothing
 * to keep, laid out as what's coming (Bar). End `waiting` when the read fails, to show it.
 */
export function Steady({ waiting, of = "", room, children }: { waiting: boolean; of?: string; room?: ReactNode; children: ReactNode }) {
  const last = useRef<{ era: number; of: string; children: ReactNode } | null>(null);
  const slow = useLasted(waiting, SLOW_MS);
  if (!waiting) last.current = { era: epoch, of, children };
  const was = last.current;
  const kept = waiting && was?.era === epoch && (was.of === of || !slow) ? was : null;
  // What stands in can't be used, by pointer or key, though the control last used keeps the keyboard.
  const unused = (e: SyntheticEvent) => {
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <>
      <PageProgress active={waiting && slow} />
      <div
        className={`held${kept ? " steady" : ""}${kept && slow ? " slow" : ""}`}
        aria-busy={waiting || undefined}
        onClickCapture={kept ? unused : undefined}
        onKeyDownCapture={kept ? (e) => typesIn(e) && unused(e) : undefined}
      >
        {kept ? kept.children : waiting && room !== undefined ? room : children}
      </div>
    </>
  );
}
/** A key that would write in a field, rather than move on from it or be the window's own. */
const typesIn = (e: KeyboardEvent) =>
  !e.metaKey && !e.ctrlKey && !e.altKey && !["Tab", "Escape"].includes(e.key) && e.target instanceof HTMLElement && e.target.matches("input, textarea, select");

/**
 * Where words or a figure will be: a bar in their place, `width` wide, drawn only once the wait is
 * long enough to notice. Its line is as tall as theirs from the start.
 */
export function Bar({ width }: { width: number | string }) {
  // A character of no width, so it takes a line of the text it stands for.
  return <span className="bar-room" style={{ width }} aria-hidden>{"\u200b"}</span>;
}

/** A card on its way, `height` tall as it will be, with a bar where its title goes. */
export function CardRoom({ height }: { height: number }) {
  return <section className="holdings-card" style={{ height }} aria-hidden><h3><Bar width={128} /></h3></section>;
}

/**
 * Room for content on its way, as tall as it will be where that's known, so its arrival doesn't
 * push what's below; a spinner in the middle once the wait is long enough to see.
 */
export function Placeholder({ height, spinner = true, className = "" }: { height?: number | string; spinner?: boolean; className?: string }) {
  return (
    <div className={`page-placeholder${className ? ` ${className}` : ""}`} style={height === undefined ? undefined : { minHeight: height }} aria-busy>
      {spinner && <SlowSpinner size={20} />}
    </div>
  );
}

/**
 * Keeps the room content took while what replaces it is on its way (`waiting`): another period's
 * figures, say, that can't stand in for these. The page keeps its size, rather than shrinking and
 * growing back. Put `ref` and `style` on what holds the content.
 */
export function useKeptRoom<T extends HTMLElement>(waiting: boolean): { ref: (el: T | null) => void; style: CSSProperties | undefined } {
  const height = useRef<number | undefined>(undefined);
  const waitingNow = useRef(waiting);
  waitingNow.current = waiting;
  const watching = useRef<ResizeObserver | undefined>(undefined);
  // Whichever element holds the content now (a view's own, say) is the one measured, as it changes size.
  const ref = useCallback((el: T | null) => {
    watching.current?.disconnect();
    watching.current = undefined;
    if (!el) return;
    const note = () => {
      if (!waitingNow.current) height.current = el.offsetHeight || height.current;
    };
    note();
    if (typeof ResizeObserver === "undefined") return;
    watching.current = new ResizeObserver(note);
    watching.current.observe(el);
  }, []);
  return { ref, style: waiting && height.current ? { minHeight: height.current } : undefined };
}

/**
 * Whether something that opens with its data (a dialog, a menu) is on screen: once `ready`, or
 * once it has waited SLOW_MS for it (it then opens saying it's working, and fills in), and from
 * then on. Opening a beat late beats opening empty and growing.
 */
export function useOpenWhenReady(ready: boolean): boolean {
  const late = useLasted(!ready, SLOW_MS);
  const [open, setOpen] = useState(ready);
  if (!open && (ready || late)) setOpen(true);
  return open;
}

/**
 * Whether `value` has changed since it was first shown: what's first on screen just shows, and
 * only later changes are drawn moving (a badge's pop). Never for an amount: one that changes just
 * reads the new figure where the old one was.
 */
export function useChanged(value: unknown): boolean {
  const first = useRef(value);
  const changed = useRef(false);
  if (!Object.is(first.current, value)) changed.current = true;
  return changed.current;
}
