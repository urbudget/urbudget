/**
 * Which of the register's receipts and lines a query matches, from the shared matcher
 * (registerReads.ts; Search UrBudget, Request 57). The index is prepared once per budget revision;
 * each change of the query asks it again, once, as soon as the field changes. The register keeps
 * its own rows, order and account scope and shows only what this says matches.
 *
 * States, each shown differently: `off` (nothing to match: every row), `loading` (the first index
 * isn't ready: no row is shown as a match), `ready`, and `stale` (an edit changed the budget since
 * these matches were read: the rows stay where they are, but amounts that depend on the set, bulk
 * actions and export wait for the refreshed matches).
 *
 * While a newer query's matches are on their way, the last ones read stay (`current` false), as
 * the window's own deferred filter kept its last rows: the list changes once per answer, in a
 * transition typing can interrupt, and an answer to an older query is never shown after a newer
 * one was asked.
 */
import { startTransition, useEffect, useMemo, useRef, useState } from "react";
import { api } from "./bridge";
import { codeOf } from "./engineCall";
import { registerReads, type RegisterMatches, type RegisterPrepared, type RegisterQuery } from "./registerReads";
import type { Budget } from "./types";

/**
 * Matching receipts (or schedules) by id: undefined when it doesn't match, null when all of it
 * does, or the ordinals of the lines that matched on their own. Read straight from the reply's
 * bitset, so a keystroke that matches most of a large budget builds nothing that size.
 */
export type Members = {
  get(id: string): number[] | null | undefined;
  has(id: string): boolean;
  /** The same by place in `places` (a register works its rows' places out once per prepare). */
  at(place: number): number[] | null | undefined;
};
export type RegisterMatch = {
  state: "off" | "loading" | "ready" | "stale";
  /** The query these matches answer ("" for none): another means another list of rows. */
  key: string;
  /** Whether they answer the query asked now; false while a newer one's are on their way. */
  current: boolean;
  /** Each receipt id's place, the same object for as long as one prepare answers. */
  places: Map<string, number> | null;
  receipts: Members;
  schedules: Members;
  count: number;
  receivingRows: number;
};
const NONE: Members = { get: () => undefined, has: () => false, at: () => undefined };
const OFF: RegisterMatch = { state: "off", key: "", current: true, places: null, receipts: NONE, schedules: NONE, count: 0, receivingRows: 0 };
/** Every row, while the first matches since the field was empty are on their way. */
const ASKED: RegisterMatch = { ...OFF, current: false };
const LOADING: RegisterMatch = { ...OFF, state: "loading", current: false };

type Index = { budget: Budget; prepared: RegisterPrepared };
type Answer = { index: Index; account: string; key: string; matches: RegisterMatches };

/** Each id's place in a prepare's list, worked out once per prepare. */
const places = new WeakMap<string[], Map<string, number>>();
const placeOf = (ids: string[]) => {
  let found = places.get(ids);
  if (!found) places.set(ids, (found = new Map(ids.map((id, i) => [id, i]))));
  return found;
};
function set(ids: string[], bits: string, lines: Record<string, number[]>): Members {
  const raw = atob(bits);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const at = placeOf(ids);
  // Bit i of the set is `ids[i]`, least significant bit first (register-contract.md section 3).
  const of = (i: number) => (i < 0 || !(bytes[i >> 3] & (1 << (i & 7))) ? undefined : (lines[i] ?? null));
  const get = (id: string) => of(at.get(id) ?? -1);
  return { get, has: (id) => get(id) !== undefined, at: of };
}
function read(index: Index, matches: RegisterMatches) {
  return {
    places: placeOf(index.prepared.ids),
    receipts: set(index.prepared.ids, matches.members, matches.lines),
    schedules: set(index.prepared.schedules, matches.scheduleMembers, matches.scheduleLines),
    count: matches.count,
    receivingRows: matches.receivingRows,
  };
}

/**
 * `query` null: nothing to match. `today` is the local day the query's dates and "needs a category"
 * read. `arriving`: the register opened on this query (the budget's Review, a saved view), so there
 * is no list to keep while its matches are worked out: every row for a frame would be a flash.
 */
export function useRegisterMatch(budget: Budget, account: string, query: RegisterQuery | null, today: string, arriving = false): RegisterMatch {
  const reads = registerReads(api);
  const key = query ? JSON.stringify([account, today, query]) : "";
  const [index, setIndex] = useState<Index | null>(null);
  // The last matches read: shown until the next arrive, and set in a transition, so the register's
  // list is worked out once per answer in a render typing can interrupt. Null: none since the
  // field was last empty.
  const [answer, setAnswer] = useState<Answer | null>(null);
  const handles = useRef<string[]>([]);
  // Prepares this revision once something is being matched; the last index answers meanwhile.
  const now = reads.now;
  useEffect(() => {
    if (!query || now || index?.budget === budget) return;
    const abort = new AbortController();
    reads.prepare(budget, abort.signal).then(
      (prepared) => {
        if (abort.signal.aborted) return reads.release(prepared.handle);
        handles.current.push(prepared.handle);
        setIndex({ budget, prepared });
      },
      () => {},
    );
    return () => abort.abort();
  }, [budget, !!query, index]);
  // One engine call per change of the query (or of the index), sent once the field has it; only
  // the reply to the query still asked is taken.
  useEffect(() => {
    if (now) return;
    if (!query) {
      // Nothing to match: every row again, in a transition as an answer is.
      if (answer) startTransition(() => setAnswer(null));
      return;
    }
    if (!index) return;
    let live = true;
    reads.query(index.prepared.handle, query, account === "all" ? "" : account, today).then(
      (matches) => {
        if (!live) return;
        startTransition(() => setAnswer({ index, account, key, matches }));
        // Older revisions' indexes go once this one has answered.
        for (const h of handles.current.filter((h) => h !== index.prepared.handle)) reads.release(h);
        handles.current = [index.prepared.handle];
      },
      (e: unknown) => {
        // Released or dropped by the engine: prepare it again.
        if (live && codeOf(e) === "REGISTER_NO_INDEX") setIndex(null);
      },
    );
    return () => void (live = false);
  }, [index, key]);
  useEffect(() => () => handles.current.forEach((h) => reads.release(h)), []);
  // The matches themselves change only with an answer, so the register's list isn't worked out
  // again while the next is on its way.
  const found = useMemo(() => (answer ? read(answer.index, answer.matches) : null), [answer]);
  // Another account's matches say nothing about this one's rows.
  const shown = answer?.account === account ? found : null;
  const fresh = !answer || answer.index.budget === budget;
  const asked = !!query && !!answer && answer.key === key;
  const prepared = !!index && !arriving;
  return useMemo((): RegisterMatch => {
    if (now) {
      if (!query) return OFF;
      const prepared = now.prepare(budget);
      return { state: "ready", key, current: true, ...read({ budget, prepared }, now.query(prepared.handle, query, account === "all" ? "" : account, today)) };
    }
    if (answer && shown) return { state: fresh ? "ready" : "stale", key: answer.key, current: asked, ...shown };
    if (!query) return OFF;
    return prepared ? ASKED : LOADING;
  }, [now ? key : "", now ? budget : null, now, shown, fresh, asked, !query, prepared]);
}
