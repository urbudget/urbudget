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
import { members, registerReads, type RegisterMatches, type RegisterPrepared, type RegisterQuery } from "./registerReads";
import type { Budget } from "./types";

export type RegisterMatch = {
  state: "off" | "loading" | "ready" | "stale";
  /** Matching receipts by id, with their matched lines' ordinals when only some matched. */
  receipts: Map<string, number[] | null>;
  /** Matching schedules by id, the same way. */
  schedules: Map<string, number[] | null>;
  count: number;
  receivingRows: number;
};
const OFF: RegisterMatch = { state: "off", receipts: new Map(), schedules: new Map(), count: 0, receivingRows: 0 };

type Index = { budget: Budget; prepared: RegisterPrepared };
type Answer = { index: Index; key: string; matches: RegisterMatches };

function read(index: Index, matches: RegisterMatches) {
  const map = (ids: string[], bits: string, lines: Record<string, number[]>) =>
    new Map(members(bits).map((i) => [ids[i], lines[String(i)] ?? null] as const));
  return {
    receipts: map(index.prepared.ids, matches.members, matches.lines),
    schedules: map(index.prepared.schedules, matches.scheduleMembers, matches.scheduleLines),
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
