// An edit's steps in a test: what useBudget's `transform` would commit, saved by the engine
// (testEngine.ts `applySteps`). A test can answer a command itself first (`byMethod`, often with a
// spy); a step it leaves (null) is the engine's.
import { vi } from "vitest";
import { patchSteps, type Step } from "./steps";
import { applySteps } from "./testEngine";
import type { Budget, Transaction } from "./types";
import type { Saved, Work } from "./useBudget";

type Params = Record<string, unknown>;
/** A command step on `b`: the budget after it, or null to leave it to the engine. */
export type StandIn = (b: Budget, method: string, params: Params) => Budget | null | Promise<Budget | null>;

/** Expand a sparse edit against current data, including explicit field removals. */
export function savedTransaction(b: Budget, params: Params): Transaction {
  const edit = params.transaction as Transaction;
  if (!Array.isArray(params.removeFields)) return edit;
  const current = b.transactions.find(row => row.id === edit.id);
  if (!current) throw new Error("The edited transaction no longer exists.");
  const t = { ...current, ...edit };
  for (const key of params.removeFields) Reflect.deleteProperty(t, key);
  return t;
}

/** A stand-in that sends each command to the function named after its method (often a spy), with the budget and the step's params. */
export const byMethod = (commands: Partial<Record<string, (b: Budget, params: Params) => Budget | null | Promise<Budget | null>>>): StandIn =>
  (b, method, params) => commands[method]?.(b, params) ?? null;

/** The steps `work` makes on `b`, as useBudget's transform reads them. */
export async function stepsOf(b: Budget, work: Work): Promise<Step[]> {
  const made = Array.isArray(work) ? work : await work(b);
  return Array.isArray(made) ? made : patchSteps(b, made);
}

/** `steps` applied to `b` in turn: a command `standIn` answers by it, every other step by the engine. */
export async function runSteps(b: Budget, steps: Step[], standIn?: StandIn): Promise<Budget> {
  for (const s of steps) b = ("method" in s && (await standIn?.(b, s.method, s.params))) || (await applySteps(b, [s]));
  return b;
}

/** The command steps among `steps`, as `{method, params}`. */
export const commandsOf = (steps: Step[]) => steps.flatMap((s) => ("method" in s ? [s] : []));
/** The workflow actions among `steps`. */
export const actionsOf = (steps: Step[]) => commandsOf(steps).filter((s) => s.method === "workflow").map((s) => s.params.action as Params);

/**
 * A `transform` for a component under test: runs each edit's steps on the budget `get` gives, hands
 * the result to `set` and returns it, as useBudget's does. `sent` keeps each edit's steps and
 * `actions()` / `commands()` every action and command step sent, in order.
 */
export function standInTransform(get: () => Budget, set: (b: Budget) => void = () => {}, standIn?: StandIn) {
  const sent: Step[][] = [];
  const transform = vi.fn(async (work: Work): Promise<Budget | void> => {
    const before = get();
    const steps = await stepsOf(before, work);
    if (!steps.length) return;
    sent.push(steps);
    const after = await runSteps(before, steps, standIn);
    set(after);
    return after;
  });
  return Object.assign(transform, {
    sent,
    actions: () => sent.flatMap(actionsOf),
    commands: () => sent.flatMap(commandsOf),
  });
}

/** The runtime's methods a test stands in for `saved` (`standInSaved`): a saving one makes the budget
 * after it; a reading one answers with whatever it returns. */
type SavedMethods = Partial<Record<string, (b: Budget, params: Params) => unknown>>;
/**
 * A `saved` (useBudget's) for a component under test: `commit` runs `methods[method]` on the
 * budget `get` gives and hands a changed one to `set`, replying as the runtime's saving methods do
 * (the budget saved, and the same revision for a change of nothing); `read` answers from
 * `methods[method]` with the same budget.
 */
export function standInSaved(get: () => Budget, set: (b: Budget) => void = () => {}, methods: SavedMethods = {}): Saved {
  const run = (method: string) => {
    const found = methods[method];
    if (!found) throw new Error(`No ${method} here.`);
    return found;
  };
  let revision = 1;
  return {
    read: vi.fn(async (method: string, params: Params = {}) => run(method)(get(), params)) as Saved["read"],
    commit: vi.fn(async (method: string, params: Params = {}) => {
      const before = get();
      const after = (await run(method)(before, params)) as Budget;
      if (after !== before) {
        revision++;
        set(after);
      }
      const patch = after === before ? {} : { changed: true };
      return { token: `0:${revision}`, savedAt: "", databasePath: "", undoAvailable: revision > 1, redoAvailable: false, patch, summary: null, budget: after };
    }) as unknown as Saved["commit"],
  };
}
