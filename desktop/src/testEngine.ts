// The real engine in a test (scripts/test-engine.mjs runs crates/urbudget-core's `test_engine`
// example): what the app's host answers, for the budget a test hands it. Tests only.
import { act } from "@testing-library/react";
import { ask as askEngine, askSync as askEngineSync, pending } from "../scripts/test-engine.mjs";
import type { api } from "./bridge";
import { codeOf, EngineError } from "./engineCall";
import { members, type RegisterMatches, type RegisterPrepared, type RegisterQuery, type RegisterReads } from "./registerReads";
import type { Step } from "./steps";
import { today, type Budget } from "./types";

/** The test engine's refusal as the host's envelope gives one (engineCall.ts): its code apart from its message. */
function refusal(e: unknown) {
  const coded = e instanceof Error && /^([A-Z][A-Z0-9_]+):\s*([\s\S]*)$/.exec(e.message);
  return coded ? new EngineError(coded[1], coded[2]) : e;
}
type Request = Parameters<typeof askEngine>[0];
const ask = (request: Request): Promise<unknown> =>
  askEngine(request).catch((e: unknown) => {
    throw refusal(e);
  });
const askSync = (request: Request): unknown => {
  try {
    return askEngineSync(request);
  } catch (e) {
    throw refusal(e);
  }
};

/** One of `commands::read`'s methods on `budget`, after `steps` when there are any (the runtime's `query_budget`). */
export const engineRead = <T>(budget: Budget, method: string, params: Record<string, unknown> = {}, steps?: Step[]) =>
  ask({ method, budget, params, ...(steps?.length ? { steps } : {}) }) as Promise<T>;
/** As `engineRead`, answered before it returns: for what a component reads as it renders, where a test
 * has it answered at once (testSetup.ts). */
export const engineReadNow = <T>(budget: Budget, method: string, params: Record<string, unknown> = {}) =>
  askSync({ method, budget, params }) as T;
/** The budget `steps` make of `budget`, as an edit saves it (`commands::apply_steps`). */
export const applySteps = (budget: Budget, steps: Step[]) => ask({ method: "applySteps", budget, steps }) as Promise<Budget>;

/**
 * Waits for every read the engine was asked and the renders they bring, and for what those renders
 * ask in turn: what a person sees once the window has caught up.
 */
export async function settled() {
  for (let round = 0; round < 50; round++) {
    const asked = pending();
    if (!asked.length) return;
    await act(async () => void (await Promise.all(asked)));
  }
  throw new Error("The engine is still being asked after 50 rounds.");
}

type Api = typeof api;
/**
 * The bridge's engine calls, answered by the engine: what `withEngine` adds to a test's bridge mock,
 * and what testSetup.ts gives the bridge itself when a test mocks neither it nor Tauri.
 */
export const engineApi = {
  engineRead: ((budget: Budget, method: string, params?: Record<string, unknown>, signal?: AbortSignal, steps?: Step[]) =>
    answered(signal, () => engineRead(budget, method, params, steps))) as Api["engineRead"],
  budgetPlan: ((budget: Budget, today: string, from: string, to: string, signal?: AbortSignal, spending?: string, steps?: Step[]) =>
    answered(signal, () => engineRead(budget, "budget_plan", { today, from, to, spending }, steps))) as Api["budgetPlan"],
  payeeChoices: ((budget: Budget, signal?: AbortSignal) => answered(signal, () => engineRead(budget, "payeeChoices"))) as Api["payeeChoices"],
  needsCategory: ((budget: Budget, asOfDate: string, signal?: AbortSignal) =>
    answered(signal, () => engineRead(budget, "needsCategory", { asOfDate }))) as Api["needsCategory"],
  payeeRulePreview: ((budget: Budget, request: Record<string, unknown>, signal?: AbortSignal, steps?: Step[]) =>
    answered(signal, () => engineRead(budget, "payeeRulePreview", request, steps))) as Api["payeeRulePreview"],
  registerPrepare: (budget: Budget, signal?: AbortSignal) =>
    answered(signal, () => ask({ method: "registerPrepare", budget }) as Promise<RegisterPrepared>),
  registerQuery: (handle: string, query: RegisterQuery, account: string, today: string) =>
    ask({ method: "registerQuery", params: { handle, query, account, today } }) as Promise<RegisterMatches>,
  registerRelease: (handle: string) => ask({ method: "registerRelease", params: { handle } }) as Promise<null>,
  sampleBudget: ((month: string, options: { name?: string; currency?: string } = {}) =>
    ask({ method: "sampleBudget", params: { month, today: today(), ...options } })) as Api["sampleBudget"],
} satisfies Partial<Api>;

/**
 * The register's reads for `standInRegisterReads`, the engine's (search::register). By default it
 * also answers at once (`now`), so a test sees a register filtered in the same act as the typing;
 * `{ later: true }` answers only through promises, as the bridge does, for tests of the loading and
 * stale states. A budget is prepared once while its handle is open (`prepared` counts them). The
 * engine keeps only a few indexes (search::register KEEP), and every test's reads share it, so an
 * index it has let go is prepared again there under the same handle.
 */
export function registerStandIn(options: { later?: boolean } = {}): RegisterReads & { prepared: number } {
  const open = new Map<string, { budget: Budget; engine: string }>();
  const byBudget = new WeakMap<Budget, RegisterPrepared>();
  let next = 0;
  const engineIndex = (budget: Budget) => askSync({ method: "registerPrepare", budget }) as RegisterPrepared;
  const prepareNow = (budget: Budget): RegisterPrepared => {
    const known = byBudget.get(budget);
    if (known && open.has(known.handle)) return known;
    const made = engineIndex(budget);
    const prepared = { ...made, handle: `register-${++next}` };
    open.set(prepared.handle, { budget, engine: made.handle });
    byBudget.set(budget, prepared);
    reads.prepared++;
    return prepared;
  };
  const queryNow = (handle: string, query: RegisterQuery, account: string, today: string): RegisterMatches => {
    const found = open.get(handle);
    if (!found) throw new EngineError("REGISTER_NO_INDEX", handle);
    const ask = () => askSync({ method: "registerQuery", params: { handle: found.engine, query, account, today } }) as RegisterMatches;
    let reply: RegisterMatches;
    try {
      reply = ask();
    } catch (e) {
      if (codeOf(e) !== "REGISTER_NO_INDEX") throw e;
      found.engine = engineIndex(found.budget).handle;
      reply = ask();
    }
    return { ...reply, handle };
  };
  const reads: RegisterReads & { prepared: number } = {
    prepared: 0,
    prepare: async (budget: Budget) => prepareNow(budget),
    query: async (handle, query, account, today) => queryNow(handle, query, account, today),
    release: (handle: string) => {
      const found = open.get(handle);
      if (found) askSync({ method: "registerRelease", params: { handle: found.engine } });
      open.delete(handle);
    },
    ...(options.later ? {} : { now: { prepare: prepareNow, query: queryNow } }),
  };
  return reads;
}

/**
 * The engine's matches for `query` on `account`'s register of `b`: the transactions and schedules,
 * each with its index and its matched lines as `id:ordinal` (every line of it when the engine says
 * all of it matched).
 */
export function matchRegister(b: Budget, query: RegisterQuery, account: string, today: string) {
  const reads = registerStandIn();
  const prepared = reads.now!.prepare(b);
  const m = reads.now!.query(prepared.handle, query, account, today);
  const splits = new Map([...b.transactions, ...(b.schedules ?? []).map((s) => ({ ...s.transaction, id: s.id }))].map((t) => [t.id, t.splits.length]));
  const hits = (bits: string, ids: string[], partial: Record<string, number[]>) =>
    members(bits).map((index) => {
      const id = ids[index];
      const ordinals = partial[String(index)] ?? Array.from({ length: splits.get(id) || 1 }, (_, n) => n);
      return { index, id, lines: ordinals.map((n) => `${id}:${n}`) };
    });
  return {
    count: m.count,
    receivingRows: m.receivingRows,
    hits: hits(m.members, prepared.ids, m.lines),
    schedules: hits(m.scheduleMembers, prepared.schedules, m.scheduleLines),
  };
}

/** A test's bridge mock `api`, with the engine's answers for the calls it doesn't make itself (the same object). */
export const withEngine = <T extends object>(mock: T) => Object.assign(mock, { ...engineApi, ...mock });

/** As the bridge's queue does: an aborted read never reaches the engine, and its answer is never used. */
async function answered<T>(signal: AbortSignal | undefined, read: () => Promise<T>): Promise<T> {
  signal?.throwIfAborted();
  const value = await read();
  signal?.throwIfAborted();
  return value;
}
