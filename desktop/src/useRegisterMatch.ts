/**
 * Which of the register's receipts and lines a query matches, from the shared matcher
 * (registerReads.ts; Search UrBudget, Request 57). The index is prepared once per budget revision;
 * each change of the query asks it again. The register keeps its own rows, order and account
 * scope and shows only what this says matches.
 *
 * States, each shown differently: `off` (nothing to match: every row), `loading` (the first index
 * isn't ready: no row is shown as a match), `ready`, and `stale` (an edit changed the budget since
 * these matches were read: the rows stay where they are, but amounts that depend on the set, bulk
 * actions and export wait for the refreshed matches).
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "./bridge";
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
  /** Each receipt id's place, the same object for as long as one prepare answers. */
  places: Map<string, number> | null;
  receipts: Members;
  schedules: Members;
  count: number;
  receivingRows: number;
};
const NONE: Members = { get: () => undefined, has: () => false, at: () => undefined };
const OFF: RegisterMatch = { state: "off", places: null, receipts: NONE, schedules: NONE, count: 0, receivingRows: 0 };

type Index = { budget: Budget; prepared: RegisterPrepared };
type Answer = { index: Index; key: string; matches: RegisterMatches };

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

/** `query` null: nothing to match. `today` is the local day the query's dates and "needs a category" read. */
export function useRegisterMatch(budget: Budget, account: string, query: RegisterQuery | null, today: string): RegisterMatch {
  const reads = registerReads(api);
  const key = query ? JSON.stringify([account, today, query]) : "";
  const [index, setIndex] = useState<Index | null>(null);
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
  useEffect(() => {
    if (!query || now || !index) return;
    let live = true;
    reads.query(index.prepared.handle, query, account === "all" ? "" : account, today).then(
      (matches) => {
        if (!live) return;
        setAnswer({ index, key, matches });
        // Older revisions' indexes go once this one has answered.
        for (const h of handles.current.filter((h) => h !== index.prepared.handle)) reads.release(h);
        handles.current = [index.prepared.handle];
      },
      (e: unknown) => {
        // Released or dropped by the engine: prepare it again.
        if (live && String(e).includes("REGISTER_NO_INDEX")) setIndex(null);
      },
    );
    return () => void (live = false);
  }, [index, key]);
  useEffect(() => () => handles.current.forEach((h) => reads.release(h)), []);
  return useMemo((): RegisterMatch => {
    if (!query) return OFF;
    if (now) {
      const prepared = now.prepare(budget);
      return { state: "ready", ...read({ budget, prepared }, now.query(prepared.handle, query, account === "all" ? "" : account, today)) };
    }
    if (!answer) return { ...OFF, state: "loading" };
    return { state: answer.index.budget === budget ? "ready" : "stale", ...read(answer.index, answer.matches) };
  }, [key, answer, budget, now]);
}
