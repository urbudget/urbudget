import { diff, type Patch } from "./patch";
import { today, type BankFileSettings, type Budget, type Transaction } from "./types";
import type { BankRow } from "./bridge";

/**
 * A step of an edit (edit_history.rs): one of the engine's changing methods (`commands::apply`, such as
 * `{method: "workflow", params: {action}}`), or a patch. An edit's steps run in order and are saved
 * as one change, with one Undo.
 */
export type Step = { method: string; params: Record<string, unknown> } | { patch: Patch };
/** One of the engine's changing methods (`commands::apply`) as a step. */
export const step = (method: string, params: Record<string, unknown>): Step => ({ method, params });
/** One of the engine's workflow actions (workflows.rs) as a step. */
export const workflow = (action: Record<string, unknown>): Step => step("workflow", { action });
/** What turns `before` into `after`, as a patch step, or none when they're the same. */
export const patchSteps = (before: Budget, after: Budget): Step[] => {
  const patch = diff(before, after);
  return patch ? [{ patch }] : [];
};
/** A transaction saved; dated after today, it becomes a scheduled one (`saveTransaction`'s `through`). */
export function transactionStep(transaction: Transaction, original?: Transaction): Step {
  if (!original) return step("saveTransaction", { transaction, through: today() });
  const fields = Object.fromEntries(Object.entries(transaction).filter(([key, value]) =>
    key === "id" || JSON.stringify(original[key as keyof Transaction]) !== JSON.stringify(value)));
  const removeFields = Object.keys(original).filter(key => !(key in transaction) || transaction[key as keyof Transaction] === undefined);
  return step("saveTransaction", { transaction: fields, removeFields, through: today() });
}
/** The schedules due through `through` entered (`applySchedules`); with `selected`, that schedule's
 * next occurrence, dated `through`, entered or, with `skip`, skipped. */
export const schedulesStep = (through: string, selected: string | null, skip: boolean): Step =>
  step("applySchedules", { through, selected, skip });
/** Everything due of one schedule entered, each on its own date; the others wait for their own entering. */
export const enterDueStep = (only: string): Step => step("applySchedules", { through: today(), only });
/** A bank file's reviewed rows into `account` (`bankApply`). `remember` is how the file read, for the
 * account to keep for its next one. */
export function bankImportStep(account: string, choices: { row: BankRow; action: string; matchId: string | null }[], remember: BankFileSettings | null = null): Step {
  // The engine checks a match against the budget again; of the rows' candidates it needs only
  // whether the one chosen was an earlier bank row's.
  const sent = choices.map(({ row, action, matchId }) => ({
    row: {
      ...row,
      candidates: [],
      candidateDetails: undefined,
      transferCandidates: undefined,
      previouslyMatchedCandidates: matchId && row.previouslyMatchedCandidates?.includes(matchId) ? [matchId] : undefined,
    },
    action,
    matchId,
  }));
  return step("bankApply", { accountId: account, choices: sent, remember });
}
