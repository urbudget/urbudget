import { invoke, isTauri } from "@tauri-apps/api/core";
import { setAuthoringLimit } from "./budgetFeatures";
import { engineCall } from "./engineCall";
import { apply, diff, type Patch } from "./patch";
import type { Step } from "./steps";
import { today } from "./types";
import type { DateFormat, NumberFormat } from "./format";
import { getPref } from "./prefs";
import { confirmRealValues } from "./privacy";
import { engineLanguageSet, getLanguage, type Language } from "./i18n";
import type {
  BankColumns,
  BankFileSettings,
  Budget,
  BudgetTemplate,
  DatabaseStatus,
  Snapshot,
  Summary,
  ImportResult,
  LoanTerms,
  HoldingsPage,
  SavedYnabToken,
  YnabImportRequest,
  YnabPlan,
} from "./types";
import type { SetupAnswers, SetupPlan } from "./setup";
import type { Checkin, Explanation, ExplainSubject, Journey, Learn, LessonCard, TaskState, Tip } from "./guideState";
import type { ReimbursementDetails, ReimbursementPreview, ReimburseRequest } from "./reimbursements";
import type { CategoryReplacementPreview, PayeeRulePreview } from "./engineReads";
import type { AccountUpdateImpact, AccountUpdateRequest } from "./accounts";
import type { Approval, Review } from "./EditReview";
import type { AutoAssignEffect, AutoAssignPreview, UnderfundedPreview } from "./quickAssignLimit";
import type { SchedulesSummary } from "./SchedulesModal";
import type { ForecastTreatment } from "./forecastTreatment";
import type { TargetForm } from "./TargetFields";
import type { Plan } from "./Planner";
import type { PayeeChoices } from "./payeeChoice";
import type { RegisterMatches, RegisterPrepared, RegisterQuery } from "./registerReads";
import type { SubcategoryRequest } from "./reports/subcategoryBreakdown";
import type { Attention, NeedsCategory } from "./needsCategory";
import type { ClientAttentionState } from "./search/contract";
export const desktop = isTauri();

export { engineCall };

// The engine writes these in its language, so each is asked once it has the window's and kept per
// language. One asked across a language switch may have come back in either, so it's asked again.
const inLanguage = new Map<string, Promise<unknown>>();
function askInLanguage<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  const language: Language = getLanguage();
  const key = `${language}:${method}`;
  let found = inLanguage.get(key) as Promise<T> | undefined;
  if (!found) {
    found = engineLanguageSet()
      .then(() => engineCall<T>(method, params))
      .then((value) => {
        if (getLanguage() === language) return value;
        inLanguage.delete(key);
        return askInLanguage<T>(method, params);
      });
    found.catch(() => inLanguage.delete(key));
    inLanguage.set(key, found);
  }
  return found;
}

// Rust holds the open budget. `synced` is the budget object it matches: the saved budget, as
// the window last received it (a load, an edit's reply). A read sends the difference between its
// budget and `synced`, so one made on a budget the window hasn't saved yet (an edit waiting to be
// sent) reads that budget, and one on the saved budget sends nothing. When Rust's state is unknown
// (a reset failed), the next read loads the budget again first.
let synced: Budget | null = null;
// Every call takes its turn, keeping edits and reads in order. The engine's reads change nothing, so
// those asked for between two edits go side by side (`beside`), a few at once: one that takes a while
// on a large budget doesn't hold up the rest of the page. Everything else goes alone (`queue`), after
// all that was asked for before it and before all that's asked for after.
const SIDE_BY_SIDE = 4;
const done = () => {};
/** The last call that goes alone. */
let tail: Promise<unknown> = Promise.resolve();
/** The reads asked for since. */
const reads = new Set<Promise<unknown>>();
let running = 0;
const waiting: (() => void)[] = [];
function queue<T>(job: () => Promise<T>): Promise<T> {
  const run = Promise.all([tail, ...reads]).then(job);
  tail = run.then(done, done);
  return run;
}
function beside<T>(job: () => Promise<T>): Promise<T> {
  const run = tail.then(async () => {
    if (running < SIDE_BY_SIDE) running++;
    else await new Promise<void>((go) => waiting.push(go));
    try {
      return await job();
    } finally {
      const next = waiting.shift();
      if (next) next();
      else running--;
    }
  });
  const over: Promise<unknown> = run.then(done, done).then(() => reads.delete(over));
  reads.add(over);
  return run;
}
const loadArgs = () => ({ light: true, legacyBackupKeep: getPref("keepBackups") });
let loading: Promise<void> | null = null;
async function relative(budget: Budget): Promise<Patch | null> {
  if (!synced) {
    loading ??= engineCall<OpenSnapshot>("load_budget", loadArgs())
      .then((opened) => void (synced = opened.budget))
      .finally(() => (loading = null));
    await loading;
  }
  return synced && diff(synced, budget);
}
/** `budget`'s difference from the saved budget, then `run` with it, in its turn. Obsolete reads still
 * waiting never reach Rust. An already-running command still completes before an edit goes,
 * preserving the order of reads and saves. */
const drafted = <T>(budget: Budget, run: (patch: Patch | null) => Promise<T>, signal?: AbortSignal, turn = queue) =>
  turn(async () => {
    signal?.throwIfAborted();
    const patch = await relative(budget);
    signal?.throwIfAborted();
    const result = await run(patch);
    signal?.throwIfAborted();
    return result;
  });
/** One of the host's own commands (an export, the bank reviews) of `budget`: its difference from
 * the saved budget goes as `patch`. */
export const read = <T>(budget: Budget, command: string, args: Record<string, unknown> = {}, signal?: AbortSignal) =>
  drafted(budget, (patch) => invoke<T>(command, { ...args, patch }), signal);
/** `engineCall` of `budget` as the window has it: its difference from the saved budget goes with
 * the method's parameters as `patch`, or under `draftKey` (search_refresh's `draftPatch`, whose
 * own `patch` is something else). */
export const engineAsk = <T>(budget: Budget, method: string, params: Record<string, unknown> = {}, signal?: AbortSignal, draftKey = "patch") =>
  drafted(budget, (patch) => engineCall<T>(method, { ...params, [draftKey]: patch }), signal, READS.has(method) ? beside : queue);
/** The methods that only read the budget they're asked about, so they can go side by side. */
const READS = new Set(["query_budget", "budget_plan", "register_prepare"]);
/**
 * One of the engine's reads (`commands::read`, as the phones ask them with `query_budget`) of
 * `budget`. With `steps`, of the budget they would make: what a form shows before it saves them.
 */
export const engineRead = <T>(budget: Budget, method: string, params: Record<string, unknown> = {}, signal?: AbortSignal, steps?: Step[]) =>
  engineAsk<T>(budget, "query_budget", { method, params, ...(steps?.length ? { steps } : {}) }, signal);
/** One of the assistant's methods (the services' assistant/dispatch.rs), by the name the phones send. */
export const assistantCall = <T>(method: string, params: Record<string, unknown> = {}) => engineCall<T>(method, params);
/** `assistantCall` of `budget` as the window has it (`engineAsk`): for the methods that read the budget. */
export const assistantRead = <T>(budget: Budget, method: string, params: Record<string, unknown> = {}) =>
  engineAsk<T>(budget, method, params);
/** One of the library's methods (`library_*`, `editor_*`), by the name the phones send (runtime.rs). */
export const libraryCall = <T>(method: string, params: Record<string, unknown> = {}) => engineCall<T>(method, params);
/** Runs a method that replaces the budget Rust has with the one it returns. */
export const reset = <T>(method: string, params: Record<string, unknown>, budget: (r: T) => Budget | null, clearOnNull = false) =>
  queue(async () => {
    try {
      const result = await engineCall<T>(method, params);
      const opened = budget(result);
      setAuthoringLimit(opened, result);
      synced = opened ?? (clearOnNull ? null : synced);
      return result;
    } catch (e) {
      synced = null;
      throw e;
    }
  });

/** What edits, Undo and Redo are made at (edit_history.rs): the revision they expect, the month whose
 * totals come back, and today, so those totals are the ones `calculate` gives; and the key of the
 * review the person approved, for one that needs it. */
export type EditAt = { expectedToken: string; month: string; asOfMonth?: string; asOfDate?: string; approval?: Approval };
/** The revision an edit, Undo or Redo saved, and whether Undo and Redo are available there. */
export type HistoryStatus = DatabaseStatus & { isNew?: boolean; undoAvailable: boolean; redoAvailable: boolean };
/** An edit's reply: what it changed, applied to the budget it was made on (`budget`), and the
 * month's totals after it (null after an Undo whose totals failed: calculate them). */
export type Edited = HistoryStatus & { patch: Patch; summary: Summary | null; budget: Budget };
/** A change that needs the person's approval, sent without it (or with a key gone stale): nothing
 * was saved, and this is its review (edit_review.rs). Sent again with its key, it's saved. */
export type Reviewed = { review: Review };
/** Runs an edit, Undo or Redo (or another of the runtime's saving methods) on `base`, the saved
 * budget the window has: its reply's change is applied to it, and the result is what Rust now has.
 * A change of nothing leaves `base` itself. One that needs approval comes back as its review. */
type EditReply = { editResult?: { version: number; kind: string; baseToken?: string }; token: string; budget?: Budget; patch?: Patch };
// Decode and apply as one step. A snapshot replaces the view even when the
// producer omitted its redundant empty patch. Invalid replies require a reload.
function decodeEdit(base: Budget, reply: EditReply, expected: unknown): Pick<Edited, "budget" | "patch"> | null {
  const result = reply.editResult;
  const record = (v: unknown) => v !== null && typeof v === "object" && !Array.isArray(v);
  if (result !== undefined) {
    if (result?.version !== 1 || typeof reply.token !== "string" || !reply.token) return null;
    if (result.kind === "snapshot") {
      if (!reply.budget || !record(reply.budget) || "baseToken" in result
        || (reply.patch !== undefined && (!record(reply.patch) || Object.keys(reply.patch).length))) return null;
      return { budget: reply.budget, patch: {} };
    }
    if ("budget" in reply || !reply.patch || !record(reply.patch) || typeof expected !== "string"
      || !expected || result.baseToken !== expected) return null;
    if (result.kind !== "patch" && !(result.kind === "unchanged" && reply.token === expected && !Object.keys(reply.patch).length)) return null;
  }
  const patch = reply.patch ?? {};
  return { budget: reply.budget ?? (Object.keys(patch).length ? apply(base, patch) : base), patch };
}

const edited = <T extends object = object>(base: Budget, method: string, params: Record<string, unknown>) =>
  queue(async (): Promise<(Edited & T) | Reviewed> => {
    const identity = ["edit_budget", "undo_budget", "redo_budget", "restore_recovery"].includes(method)
      ? { requestId: crypto.randomUUID() } : {};
    const reply = await engineCall<(Omit<Edited, "budget"> & { budget?: Budget } & T) | Reviewed>(method, { ...identity, ...params, light: true });
    if ("review" in reply) return reply;
    const change = decodeEdit(base, reply, params.expectedToken);
    if (!change) {
      synced = null;
      const fresh = await engineCall<Snapshot & HistoryStatus>("load_budget", loadArgs());
      setAuthoringLimit(fresh.budget, fresh);
      synced = fresh.budget;
      return { ...reply, ...fresh, patch: {}, summary: null };
    }
    setAuthoringLimit(change.budget, reply, base);
    synced = change.budget;
    return { ...reply, ...change };
  });
/** `asOfDate` refers the calculation to a day (a loan minimum past due, funding.rs); without
 * it, today is used when `asOfMonth` is this month. */
export type CalculationOptions = { asOfMonth?: string; asOfDate?: string; signal?: AbortSignal };
/** The calculation day for `options`: the one asked for, or today in today's month. */
const calculationDay = (options: CalculationOptions) =>
  options.asOfDate ?? (options.asOfMonth && today().startsWith(options.asOfMonth) ? today() : undefined);
/** An export, once the person has said yes to real figures while amounts are hidden; null (a cancel) if not. */
const asked = (run: () => Promise<string | null>) => confirmRealValues("export").then((go) => (go ? run() : null));

type RefreshReply = OpenSnapshot | (Omit<OpenSnapshot, "budget"> & EditReply & {
  editResult: NonNullable<EditReply["editResult"]>;
});

// Only the native transaction-only receive path opts in. A mismatched host
// or interrupted transition falls back to an ordinary open.
function receivedSnapshot(base: Budget, from: string, to: string, reply: RefreshReply): OpenSnapshot | null {
  if (!("editResult" in reply)) return reply.budget === undefined ? null : reply;
  const rows = reply.patch?.transactions;
  if (reply.editResult?.kind !== "patch" || reply.token !== to || !rows || rows.order !== undefined
    || Object.keys(reply.patch!).length !== 1 || !Array.isArray(rows.delete) || !Array.isArray(rows.upsert)
    || !rows.delete.every(id => typeof id === "string") || !rows.upsert.every(row => typeof row?.id === "string")) return null;
  const change = decodeEdit(base, reply, from);
  return change && { ...reply, budget: change.budget };
}

export const api = {
  load: (revision?: { from: string; to: string; base: Budget | null }) =>
    queue(async (): Promise<OpenSnapshot> => {
      try {
        // Resolve the base inside the queue. A switch or another edit might have
        // completed since the caller observed the change.
        const base = revision?.base;
        if (revision && base && base === synced && revision.from && revision.from !== revision.to
          && revision.from.split(":")[0] === revision.to.split(":")[0]) {
          const reply = await engineCall<RefreshReply>("load_budget", { ...loadArgs(), sinceToken: revision.from });
          const snapshot = receivedSnapshot(base, revision.from, revision.to, reply);
          if (snapshot) {
            setAuthoringLimit(snapshot.budget, snapshot);
            synced = snapshot.budget;
            return snapshot;
          }
        }
        const snapshot = await engineCall<OpenSnapshot>("load_budget", loadArgs());
        setAuthoringLimit(snapshot.budget, snapshot);
        synced = snapshot.budget;
        return snapshot;
      } catch (e) {
        synced = null;
        throw e;
      }
    }),
  /** Saves `steps` on `base` as one edit with one Undo (edit_history.rs). `approval` is the key of the
   * review the person saw (EditReview.tsx), for an edit that needs one. Not `undoable`: setup
   * nobody made by hand, with no Undo, and the history starts again after it. */
  editBudget: (base: Budget, at: EditAt, steps: Step[], undoable = true) =>
    edited(base, "edit_budget", { ...at, steps, ...(undoable ? {} : { undoable: false }) }),
  /** Undoes the latest edit, or redoes the latest undone one, on `base`. */
  undoBudget: (base: Budget, at: EditAt) => edited(base, "undo_budget", at),
  redoBudget: (base: Budget, at: EditAt) => edited(base, "redo_budget", at),
  /** One of the runtime's own saving methods (`ibkr_apply`, `assistant_notes_commit`, …) on `base`,
   * with `params` and where it's made: its change is one edit with one Undo, as `editBudget`'s. */
  commit: <T extends object = object>(base: Budget, method: string, params: Record<string, unknown>) => edited<T>(base, method, params),
  /** The open budget's revision and whether Undo and Redo are available there. */
  historyStatus: () => engineCall<HistoryStatus>("native_budget_status"),
  status: () => engineCall<DatabaseStatus>("database_status"),
  /** A month's figures, its rows' target words in the language in use (asked once the engine has it). */
  calculate: (budget: Budget, month: string, options: CalculationOptions = {}) =>
    engineLanguageSet().then(() =>
      engineRead<Summary>(budget, "calculate", { month, asOfMonth: options.asOfMonth, asOfDate: calculationDay(options) }, options.signal)),
  /** Checks `budget` as the engine checks a budget it's sent. */
  validate: (budget: Budget) => engineRead<void>(budget, "validate"),
  recoveryRead: () =>
    engineCall<{ budget: Budget; matches: boolean } | null>("read_recovery"),
  discardRecovery: () => engineCall<void>("discard_recovery"),
  /** Saves the recovery file's change on `base` as one edit with one Undo, and the file goes
   * (edit_history.rs `restore_recovery`): `editBudget`'s reply. One kept on an older revision is refused. */
  restoreRecovery: (base: Budget, at: EditAt) => edited(base, "restore_recovery", at),
  syncYnab: ({ token, planId, replace, remember, savedToken, tokenLabel }: YnabImportRequest, expectedToken: string) =>
    reset<ImportResult>(
      "sync_ynab",
      {
        token,
        planId,
        expectedToken,
        replace,
        rememberToken: !!remember,
        tokenLabel: tokenLabel ?? null,
        savedToken: savedToken ?? null,
      },
      // A review leaves the saved budget, which the window already shows.
      (r) => (r.reviewId ? null : r.snapshot.budget),
    ),
  /** Saves an import whose totals differ from YNAB's, once the person has seen them. */
  acceptYnab: (reviewId: string, expectedToken: string) =>
    reset<ImportResult>("accept_ynab_import", { reviewId, expectedToken }, (r) => (r.reviewId ? null : r.snapshot.budget)),
  resolveYnab: (
    reviewId: string,
    choices: Record<string, string>,
    expectedToken: string,
  ) =>
    reset<ImportResult>(
      "resolve_ynab",
      { reviewId, choices, expectedToken },
      (r) => r.snapshot.budget,
    ),
  /** The plans a YNAB token can read, most recently edited first. */
  ynabPlans: (token: string, savedToken?: string) =>
    engineCall<YnabPlan[]>("ynab_plans", { token, savedToken: savedToken ?? null }),
  /** YNAB tokens kept on this device, most recently used first. */
  ynabTokens: () => engineCall<SavedYnabToken[]>("ynab_tokens"),
  forgetToken: (id: string) => engineCall<void>("forget_ynab_token", { id }),
  /** What protects saved secrets on this computer, or null where they aren't kept (Linux with no keyring). */
  secretStore: () => invoke<string | null>("secret_store"),
  library: () => libraryCall<LibrarySnapshot>("library_snapshot"),
  listBudgets: async () => (await libraryCall<LibrarySnapshot>("library_snapshot")).entries,
  libraryAction: async (action: "trash" | "restore" | "evict" | "recover" | "purge", id: string, previousSecret?: string) => {
    const result = await libraryCall<LibraryMutation>("library_" + action, previousSecret ? { id, previousSecret } : { id });
    window.dispatchEvent(new Event("urbudget-library-changed"));
    return result;
  },
  /** Deletes for good the budgets put in Trash on this device; the ones it couldn't are in `failed`. */
  emptyTrash: async () => {
    const result = await libraryCall<LibraryMutation & { deleted: number; failed: { id: string; error: string }[] }>("library_empty_trash");
    window.dispatchEvent(new Event("urbudget-library-changed"));
    return result;
  },
  /** The category templates a new budget can start with, in the language in use. */
  budgetTemplates: () => askInLanguage<{ templates: BudgetTemplate[] }>("budgetTemplates").then((r) => r.templates),
  /** How it works: the method in five cards, in the language in use (guide.rs). */
  guideLesson: () => askInLanguage<{ cards: LessonCard[] }>("guideLesson").then((r) => r.cards),
  /** The tip a new budget is at today, or null (guide.rs). `seen` are the tips shown already. */
  guideTip: (budget: Budget, month: string, today: string, seen: string[], signal?: AbortSignal) =>
    engineLanguageSet().then(() => engineRead<Tip | null>(budget, "guideTip", { month, today, seen }, signal)),
  /** Learn's lessons, glossary, tours and practice tasks, in the language in use (guide/content.rs). */
  guideLearn: () => askInLanguage<Learn>("guideLearn", { platform: "desktop" }),
  /** A new practice budget, the sample named Practice; nothing is saved (guide/practice.rs). */
  practiceBudget: (month: string, today: string, currency?: string) =>
    engineLanguageSet().then(() => engineCall<Budget>("practiceBudget", { month, today, currency: currency ?? null })),
  /** How Unassigned or a category's Available adds up (guide/explain.rs), seen today as Budget's
   * figures are (a loan minimum past due). */
  guideExplain: (budget: Budget, month: string, subject: ExplainSubject, signal?: AbortSignal) =>
    engineLanguageSet().then(() => engineRead<Explanation>(budget, "guideExplain", { month, subject, asOfDate: today() }, signal)),
  /** What needs a category through `asOfDate`, the local day: the one set every count uses (attention.rs). */
  needsCategory: (budget: Budget, asOfDate: string, signal?: AbortSignal) =>
    engineRead<NeedsCategory>(budget, "needsCategory", { asOfDate }, signal),
  /** What needs attention on `asOfDate`, in groups that never add up (attention.rs); `client` adds this app's own. */
  attention: (budget: Budget, asOfDate: string, params: { horizonDays?: number; client?: ClientAttentionState; budgetId?: string } = {}, signal?: AbortSignal) =>
    engineLanguageSet().then(() => engineRead<Attention>(budget, "attention", { ...params, asOfDate }, signal)),
  /** Which practice tasks the budget shows done (guide/practice.rs). */
  guideTasks: (budget: Budget, month: string, signal?: AbortSignal) => engineRead<TaskState[]>(budget, "guideTasks", { month }, signal),
  /** The first month's milestones, or null on a budget that isn't new (guide/journey.rs). */
  guideJourney: (budget: Budget, today: string, ticks: string[], signal?: AbortSignal) =>
    engineLanguageSet().then(() => engineRead<Journey | null>(budget, "guideJourney", { today, ticks }, signal)),
  /** The weekly check-in's steps (guide/journey.rs). */
  guideCheckin: (budget: Budget, today: string, signal?: AbortSignal) =>
    engineLanguageSet().then(() => engineRead<Checkin>(budget, "guideCheckin", { today }, signal)),
  /**
   * The budget a setup walkthrough's answers describe (setup.rs), named in the language in use.
   * Nothing is saved or assigned.
   */
  setupBudget: (answers: SetupAnswers) => engineLanguageSet().then(() => engineCall<Budget>("setupBudget", { answers })),
  /** The engine's sample budget for `month` (practice.rs, the phones' too), named in the language
   * in use, with nothing dated after today. Nothing is saved. */
  sampleBudget: (month: string, options: { name?: string; currency?: string } = {}) =>
    engineLanguageSet().then(() => engineCall<Budget>("sampleBudget", { month, today: today(), ...options })),
  /** That budget with what giving its money jobs in `month` would do, before it's in the library. */
  setupDraft: (answers: SetupAnswers, month: string) =>
    engineLanguageSet().then(() => engineCall<{ budget: Budget; plan: SetupPlan }>("setupDraft", { answers, month })),
  /** The same plan for a budget that exists (setup/open.rs). */
  setupPlan: (budget: Budget, month: string) => engineRead<SetupPlan>(budget, "setupPlan", { month }),
  /** Saves a new budget file; the open budget is unchanged. Returns its id. */
  createBudget: (budget: Budget, localOnly = false) => engineCall<string>("create_budget", { budget, localOnly: localOnly || !!budget.sample }),
  restoreAsNew: (budget: Budget) => engineCall<string>("create_budget", { budget, restoreCopy: true }),
  /**
   * Fresh Start, as the phones make it (fresh_start.rs): a new budget from the saved one at
   * revision `expectedToken`, named `name`, its settled history through `asOf` as opening
   * balances, in its currency and formats; with `localOnly`, kept on this device only. Returns its
   * id; the open budget is unchanged.
   */
  freshStart: (name: string, asOf: string, expectedToken: string, localOnly = false) =>
    queue(() => engineCall<string>("fresh_start", { name, asOf, expectedToken, localOnly })),
  /** Switches the window to another budget (save the open one first). */
  openBudget: (id: string) => reset<OpenSnapshot>("library_open", { id }, (s) => s.budget, true),
  deleteBudget: async (id: string) => (await libraryCall<LibraryMutation>("library_trash", { id })).library.entries,
  /** Deletes a trashed budget for good. Only for a practice budget Start over replaced. */
  purgeBudget: async (id: string) => (await libraryCall<LibraryMutation>("library_purge", { id })).library.entries,
  /** Shows a file from the app's data folder, or an export it just saved, in the system file manager. */
  reveal: (path: string) => invoke<void>("reveal_path", { path }),
  importYnab: (exportData: unknown) =>
    engineCall<Budget>("importYnab", { export: exportData }),
  /**
   * A new, unsaved budget from YNAB's own export (its .zip, or the Register and Plan CSVs).
   * `dateOrder` is "dmy", "mdy" or "ymd", or null to detect it; `currency` applies when the
   * amounts carry no symbol.
   */
  importYnabFiles: (files: { name: string; bytes: number[] }[], dateOrder: string | null, currency: string) =>
    engineCall<Budget>("importYnabFiles", { files, dateOrder, currency }),
  /** A copy of the budget's database file in its backups folder; returns its path. */
  backup: () => engineCall<string>("backup_database", { database: true }),
  backupRetention: () => engineCall<number>("backup_retention"),
  setBackupRetention: (keep: number) => engineCall<void>("set_backup_retention", { keep }),
  /** Replaces the open budget with a backup's as one change with one Undo (the store backs the
   * budget up first). */
  restoreBackup: (budget: Budget, expectedToken: string) =>
    reset<Snapshot & HistoryStatus>("restore_budget", { budget, expectedToken, light: true }, (s) => s.budget),
  /** The open budget's backups folder, newest first: the database copies and the phones' .json ones. */
  listBackups: () => engineCall<Backup[]>("list_backups"),
  /** `restoreBackup` with one of those files. */
  restoreBackupFile: (path: string, expectedToken: string) =>
    reset<Snapshot & HistoryStatus>("restore_backup_file", { path, expectedToken, light: true }, (s) => s.budget),
  // Exports open a save panel in Downloads and return where the file went, or null when cancelled.
  // While amounts are hidden each asks first (privacy.ts): the file has the real figures. No is a cancel.
  export: (budget: Budget) => asked(() => read<string | null>(budget, "export_budget")),
  /** Preserve an invalid unsaved draft for repair; ordinary backup exports still validate. */
  exportRecoveryDraft: (budget: Budget) => asked(() => read<string | null>(budget, "export_budget", { recovery: true })),
  /** A folder with YNAB's Register and Plan CSVs. */
  exportYnab: (budget: Budget) => asked(() => read<string | null>(budget, "export_ynab_csv")),
  /** One account's transactions (or all), optionally just the listed ones, as a register CSV. */
  exportTransactions: (budget: Budget, accountId: string | null, ids: string[] | null) =>
    asked(() => read<string | null>(budget, "export_transactions", { accountId, ids })),
  /** Saves a CSV the app made (a template), suggesting `name`. */
  writeExport: (name: string, contents: string) => invoke<string | null>("write_export", { name, contents }),
  sourceLoanTerms: (budget: Budget, accountId: string) =>
    engineRead<LoanTerms>(budget, "loanTerms", { accountId }),
  /** What a budget made from an import in `currency` takes from `like`, the open budget: the fields
   * to set on it (a field left out is left as the import made it; a number format without its
   * symbol shows it in the currency's usual position). */
  importFormats: (currency: string, like: Pick<Budget, "currency" | "numberFormat" | "dateFormat">) =>
    engineCall<{ numberFormat?: Partial<NumberFormat>; dateFormat?: DateFormat }>("import_formats", {
      currency,
      like: { currency: like.currency, numberFormat: like.numberFormat ?? null, dateFormat: like.dateFormat ?? null },
    }),
  /**
   * A statement file's bytes (base64): its text in the encoding the engine finds, or a workbook's
   * sheet (the one named, else the one most like a statement) and its sheets.
   */
  decodeStatement: (base64: string, sheet: string | null = null) =>
    engineCall<{ text: string; encoding: string; sheet?: string; sheets?: string[] }>("decode_statement", { base64, sheet }),
  /**
   * An import of a file into an account, read as the account's last file was (bank_statement.rs);
   * one the assistant `prepared` reads the standard way.
   */
  bankSession: (budget: Budget, account: string, content: string, session: string, budgetId: string, sheet: string | null, prepared = false) =>
    engineRead<BankSession>(budget, "bankSession", { accountId: account, content, sessionId: session, budgetId, sheet, prepared }),
  /** The file as lines, each with what became of it. */
  bankStatement: (budget: Budget, account: string, content: string, session: BankSession, signal?: AbortSignal) =>
    engineRead<Statement>(budget, "bankStatement", { accountId: account, content, session }, signal),
  /** The statement and the review of the lines that read; `lines[i]` is the line `rows[i]` is. */
  bankStatementPreview: (budget: Budget, account: string, content: string, session: BankSession) =>
    engineRead<{ statement: Statement; review: CompactReview; lines: string[] }>(budget, "bankImportPreview", { accountId: account, content, session }).then(
      ({ statement, review, lines }) => ({ statement, lines, rows: expand(review) }),
    ),
  /** Changes to an import where they still fit it, and what became of each. */
  bankApplyFixes: (budget: Budget, account: string, content: string, session: BankSession, fixes: BankFixes) =>
    engineRead<{ session: BankSession; results: FixResult[] }>(budget, "bankApplyFixes", { accountId: account, content, session, fixes }),
  /** Which category each editor fills in for a payee, for this revision (payeeChoice.ts). */
  payeeChoices: (budget: Budget, signal?: AbortSignal) => engineRead<PayeeChoices>(budget, "payeeChoices", {}, signal),
  /** The register's matcher index for this revision of the draft (registerReads.ts): in the queue. */
  registerPrepare: (budget: Budget, signal?: AbortSignal) => engineAsk<RegisterPrepared>(budget, "register_prepare", {}, signal),
  /** A query on a prepared index, outside the queue: typing never waits for a save. */
  registerQuery: (handle: string, query: RegisterQuery, account: string, today: string) =>
    engineCall<RegisterMatches>("register_query", { handle, query, account, today }),
  registerRelease: (handle: string) => engineCall<null>("register_release", { handle }),
  /** An expense's reimbursements, what's left to come back, and money in that could be it. */
  reimbursement: (budget: Budget, expenseId: string, signal?: AbortSignal) =>
    engineRead<ReimbursementDetails>(budget, "reimbursement", { expenseId }, signal),
  /** Brief 03b: what `reimburse` would write for the same request (reimburse::preview). */
  reimbursementPreview: (budget: Budget, request: ReimburseRequest, signal?: AbortSignal) =>
    engineRead<ReimbursementPreview>(budget, "reimbursementPreview", request, signal),
  /** Brief 03b: what a rule edit and running the rules again would change (payee_rules::preview),
   * after `steps` when they're given. */
  payeeRulePreview: (budget: Budget, request: { rule?: Record<string, unknown>; ruleIds?: string[] }, signal?: AbortSignal, steps?: Step[]) =>
    engineRead<PayeeRulePreview>(budget, "payeeRulePreview", request, signal, steps),
  /** Brief 03b: what deleting a category into a replacement would do (category_replace::preview). */
  categoryReplacementPreview: (budget: Budget, request: Record<string, unknown>, signal?: AbortSignal) =>
    engineRead<CategoryReplacementPreview>(budget, "categoryReplacementPreview", request, signal),
  /** The payment form's figures for a card, with the `revision` its payment sends back. */
  cardPaymentPreview: (budget: Budget, cardId: string, fromId?: string, month?: string) =>
    engineRead<{ revision: string; defaultSource?: string | null; sources: string[]; cardEligible: boolean; owed: number; aside: number | null }>(budget, "cardPaymentPreview", { cardId, fromId: fromId ?? null, month: month ?? null }),
  /** What an account edit touches beyond the account. */
  accountUpdatePreview: (budget: Budget, change: AccountUpdateRequest) =>
    engineRead<AccountUpdateImpact>(budget, "accountUpdatePreview", change),
  /**
   * What every Quick assign option would do to these categories, in one call (quick_assign.rs
   * `autoAssignOptions`): per option, what it adds in all and how many categories it changes, or
   * null for an option that can't run.
   */
  autoAssignOptions: (budget: Budget, month: string, categories: string[], limitToAvailable: boolean, options: CalculationOptions = {}) =>
    engineRead<Record<string, AutoAssignEffect | null>>(budget, "autoAssignOptions",
      { month, categories, limitToAvailable, asOfMonth: options.asOfMonth, asOfDate: calculationDay(options) }, options.signal),
  /**
   * One Quick assign option in figures, as the `autoAssign` action with the same parameters would
   * do it (quick_assign.rs `autoAssignPreview`): each category it changes, Unassigned before and
   * after, and what a confirmation checks.
   */
  autoAssignPreview: (budget: Budget, month: string, mode: string, categories: string[], limitToAvailable: boolean, options: CalculationOptions = {}) =>
    engineRead<AutoAssignPreview>(budget, "autoAssignPreview",
      { month, mode, categories, limitToAvailable, asOfMonth: options.asOfMonth, asOfDate: calculationDay(options) }, options.signal),
  /**
   * Selected Underfunded in figures, with or without the limit to money that can be assigned
   * safely (quick_assign.rs): what it assigns, what stays needed, Unassigned before and after,
   * and what later months' assignments hold back.
   */
  underfundedPreview: (budget: Budget, month: string, categories: string[], limitToAvailable: boolean, options: CalculationOptions = {}) =>
    engineRead<UnderfundedPreview>(budget, "underfundedPreview", { month, categories, limitToAvailable, asOfMonth: options.asOfMonth }, options.signal),
  /**
   * A period's months, category by category, later ones rolled forward from the targets with what
   * the Forecast expects (plan.rs): a category's Plan page and the Budget calendar (Requests 72, 73).
   */
  /** `spending` "usual": later months' everyday spending as recent months went, where that's more than targets ask.
   * With `steps`, the plan of the budget they would make (the Plan page's changes not applied yet). */
  budgetPlan: (budget: Budget, today: string, from: string, to: string, signal?: AbortSignal, spending?: "targets" | "usual", steps?: Step[]) =>
    engineAsk<Plan>(budget, "budget_plan", { today, from, to, ...(spending === "usual" ? { spending } : {}), ...(steps?.length ? { steps } : {}) }, signal),
  /**
   * How the Forecast counts a category's target (forecast_treatment.rs), for the saved target or
   * the one a target editor's `form` would save (target_changes/form.rs; null for the saved one):
   * whether a choice applies, Automatic's and why, and each choice's effect. With `steps`, for the
   * budget they would make.
   */
  forecastTreatment: (budget: Budget, categoryId: string, today: string, form: TargetForm | null, signal?: AbortSignal, steps?: Step[]) =>
    engineRead<ForecastTreatment>(budget, "forecastTreatment", { categoryId, today, form }, signal, steps),
  reports: (budget: Budget, filter: ReportFilter, signal?: AbortSignal) =>
    // With today, the calendar's days end on it and its month, still going, isn't compared (reports/figures.rs).
    engineRead<Report>(budget, "reports", { ...filter, today: today() }, signal),
  exportReports: (budget: Budget, filter: ReportFilter) =>
    asked(() => read<string | null>(budget, "export_reports", { filter })),
  /** A category's spending by subcategory, by month, as CSV where the person chooses (spending::csv). */
  exportSubcategories: (budget: Budget, request: SubcategoryRequest) =>
    asked(() => read<string | null>(budget, "export_subcategories", { request })),
  /** An investment account's page: how it did, what it holds, earned and was charged. Null for one no source fills. */
  investmentPage: (budget: Budget, accountId: string, signal?: AbortSignal) =>
    engineRead<HoldingsPage | null>(budget, "investmentPage", { accountId }, signal),
  /** Saves the investments report as CSV: its months, today's holdings, and the income by month. */
  exportInvestments: (budget: Budget, filter: ReportFilter, savings = false) =>
    asked(() => read<string | null>(budget, "export_investments", { filter, today: today(), savings })),
  /** One of the engine's reads (`engineRead`): a loan's figures, a target editor's fields, a report's lines. */
  engineRead,
  /** The schedules due in the `days` days from `today` (schedules.rs `schedulesSummary`). */
  schedulesSummary: (budget: Budget, today: string, days: number, signal?: AbortSignal) =>
    engineRead<SchedulesSummary>(budget, "schedulesSummary", { today, days }, signal),
};

export type OpenSnapshot = Omit<Snapshot, "budget"> & { budget: Budget | null };
export type Backup = { name: string; path: string; bytes: number };
export type LibrarySnapshot = { hasSavedWork?: boolean; firstRun?: boolean; version: string; activeId: string | null; entries: BudgetListing[] };
export type LibraryMutation = { library: LibrarySnapshot; active: OpenSnapshot | null; recoveredId?: string };
export type BudgetListing = {
  recoveryCopy?: boolean;
  copyLabel?: string;
  group?: "attention" | "mine" | "guest" | "trash";
  groupTitle?: string;
  previousKey?: boolean;
  /** Stable resource ID when published. Local commands continue to use id. */
  budgetUid?: string;
  /** Someone else's budget that can't be read here now: for want of the account, or of its sync key. */
  closed?: "signIn" | "unlock";
  access?: { roleLabel?: string; role: "owner" | "editor" | "viewer"; accessRevision: string; canRead: boolean; canWrite: boolean; canManage: boolean };
  scope?: "local" | "account";
  accountId?: string;
  lifecycle?: "active" | "trashed" | "purged" | "recovery";
  availability?: "local" | "remote" | "evicted" | "unavailable";
  pending?: boolean;
  status?: string;
  id: string;
  name: string;
  currency: string;
  current: boolean;
  lastOpened: string | null;
  path: string;
  missing: boolean;
  /** A newer UrBudget saved it: it opens only to read (format.rs). */
  updateRequired?: boolean;
};

export type ReportFilter = {
  from: string;
  to: string;
  accountIds: string[];
  categoryIds: string[];
};
export type Report = {
  months: {
    month: string;
    income: number;
    spending: number;
    netIncome: number;
    assets: number;
    debt: number;
    netWorth: number;
    /** What markets changed the investment accounts by that month. */
    market: number;
    /** Money moved into investment accounts less what came back: neither spending nor income. */
    invested: number;
    categories: Record<string, number>;
    incomeSources: Record<string, number>;
    accounts: Record<string, number>;
    /** What each investment account owed its broker (a margin loan): in `debt`, and in `assets` on top of its balance. */
    margin: Record<string, number>;
  }[];
  categories: Record<string, number>;
  incomeSources: Record<string, number>;
  income: number;
  spending: number;
  invested: number;
  ageOfMoney: number | null;
};

export type BankRow = {
  filing?: { group?: string | null; suggestion: import("./BankCategories").FilingSuggestion | null };
  reviewedFiling?: import("./BankCategories").FilingPick;
  id: string;
  date: string;
  payee: string;
  transferAccountId?: string | null;
  memo: string;
  amount: number;
  duplicate: boolean;
  candidates: string[];
  previouslyMatchedCandidates?: string[];
  /** A split leg's place when reviewed (good for that revision only) and its saved `legId`. */
  candidateDetails?: { id: string; transactionId: string; splitIndex: number; legId?: string }[];
  /** Candidates in another account that matching makes into a transfer with this one. */
  transferCandidates?: string[];
  /** The bank text backs the transfer up, so it's chosen; otherwise it's only suggested. */
  transferSure?: boolean;
  idless?: boolean;
  possibleDuplicate?: boolean;
  groupId?: string;
  /** A stable ID for a deliberately separate, otherwise identical ID-less transaction. */
  importId?: string;
  /** The payee a rule gives the row, when it differs from the bank's. */
  rename?: string;
  /** The category the payee rules give it. */
  categoryId?: string;
  /** When the bank says it happened (bank sync), which becomes its createdAt; a file has none. */
  at?: string;
  /** More IDs it's known by: a line that read only once fixed, by the line as the file wrote it. */
  aliases?: string[];
  /** The batch it belongs to, by the ID of its entry as one transaction. */
  batch?: string;
  /** The purchase it may be a refund of; imported, it takes that purchase's category when it has none. */
  refundOf?: RefundOf;
  /**
   * On a planned loan's own account, the lender's charge this row is for one installment: imported
   * as new, it's that installment's statement, in place of the estimates it replaces.
   */
  statementCharge?: StatementCharge;
  /**
   * The unentered occurrence of a saved schedule it may be: never suggested, it's the person's to
   * confirm with the `schedule` action, which adds the row as that occurrence.
   */
  scheduleLink?: { scheduleId: string; scheduledDate: string; payee: string };
  /** How far from `amount` the same money may be recorded elsewhere: a broker's deposit in another currency. */
  near?: number;
  /**
   * What the review suggests until the user chooses (bank_import.rs). Sent back with a choice only
   * when the choice is this suggestion, left to the review: the engine then works it out again.
   */
  suggestedAction?: "skip" | "new" | "review" | "match" | "";
  suggestedMatchId?: string;
  /** Why (`bank_import::reason`). */
  matchReason?: MatchReason;
};
/** Why the review suggests what it does for a row (`bank_import::reason`). */
export type MatchReason =
  | "known"
  | "possibleDuplicate"
  | "noCandidates"
  | "sameMerchant"
  | "payeeRule"
  | "scheduled"
  | "sameTransfer"
  | "transferSure"
  | "transferSuggested"
  | "previouslyMatched"
  | "ambiguous"
  | "sharedCandidate"
  | "nearAmount"
  | "structural"
  | "noMerchantEvidence"
  | "dateGap"
  | "";
/** A lender's charge read as one installment's statement (`bank_import::StatementCharge`). Cents. */
export type StatementCharge = {
  dueDate: string;
  interest: number;
  fees: number;
  escrow: number;
  /** The generated estimates it replaces, and what they came to. */
  replaces: string[];
  estimated: number;
};
export type RefundOf = {
  id: string;
  date: string;
  payee: string;
  /** Cents, negative. */
  amount: number;
  /** The purchases' category, when they agree on one. */
  categoryId?: string;
  /** Their active subcategory of it, when every one has the same one. */
  subcategoryId?: string;
  /** How many purchases it may be a refund of. */
  purchases: number;
};
/** Rows read from a compact review, each with its own list of possible matches. */
export const expand = ({ items, candidateSets }: CompactReview): BankRow[] =>
  items.map(({ candidateSet, ...row }) => ({ ...row, ...candidateSets[candidateSet] }));
/** A preview with each list of possible matches sent once, for every row it's for (bank_import.rs). */
export type CompactReview = {
  items: (BankRow & { candidateSet: number })[];
  candidateSets: Pick<BankRow, "candidates" | "previouslyMatchedCandidates" | "candidateDetails" | "transferCandidates" | "transferSure">[];
};
/** A part of a transaction a line gives. */
export type BankField = "date" | "payee" | "memo" | "amount" | "transferAccountId";
/** Why a line isn't imported unless someone includes it (bank_statement.rs). */
export type LeftOutReason =
  | "pending"
  | "declined"
  | "otherAccount"
  | "otherCurrency"
  | "ownBalances"
  | "balance"
  | "aboveHeader"
  | "noDate"
  | "noAmount"
  | "zero"
  | "corrected"
  | "repeatedHeader"
  | "inWholeBatch"
  | "imported";
/** What became of a line. */
export type LineStatus =
  | { kind: "ready" }
  | { kind: "attention"; field: BankField; column?: number | null; reason: string }
  | { kind: "leftOut"; reason: LeftOutReason; detail: string };
export type BankScope = { session: string; budget: string; account: string; file: string };
/** Everything that changes how a file's cells read. */
export type BankStructure = {
  format: string;
  sheet?: string | null;
  source?: string | null;
  headerLine?: number | null;
  columns?: BankColumns | null;
  dateOrder: { order: string; confirmed: boolean };
  flipSigns: boolean;
  signsByType?: boolean | null;
  wholeBatches?: string[];
};
/** An import in progress (bank_statement.rs): pass it back as it came. */
export type BankSession = {
  scope: BankScope;
  revision: number;
  structure: BankStructure;
  edits: { cells: Record<string, Record<string, string>>; fields: Record<string, Record<string, string>>; include: string[] };
  versions: Record<string, number>;
};
export type StatementLine = {
  /** Where it starts in the file (a CSV), or which record it is (`t1`, `e1.2`). */
  id: string;
  version: number;
  /** Its cells with any fixes: a CSV's, or a statement's fields. */
  cells: string[];
  /** Its cells as the file writes them, when some were fixed. */
  original?: string[];
  fields: Record<Exclude<BankField, "transferAccountId">, string> & { transferAccountId?: string };
  status: LineStatus;
  included?: boolean;
  fixed?: boolean;
  batch?: number;
};
export type BatchInfo = { entry: string; line?: number; payments: number[]; total?: number; addsUp?: boolean; asOne: boolean };
export type Statement = {
  scope: BankScope;
  revision: number;
  structure: BankStructure;
  format: string;
  sources?: { label: string; currency?: string; lines: number }[];
  source?: number;
  headers: string[];
  columns?: BankColumns;
  headerLine?: number;
  /** The columns are the account's saved choice. */
  saved?: boolean;
  order: string;
  lines: StatementLine[];
  counts: { ready: number; attention: number; leftOut: Partial<Record<LeftOutReason, number>> };
  dateOrder?: { order: string; example: string; unconfirmed: boolean };
  signs?: { byType: boolean; unconfirmed: boolean };
  currency?: string;
  batches?: BatchInfo[];
  /** What the account keeps for its next file, once this one is imported. */
  remember: BankFileSettings;
};
/** Changes to an import, made against one revision of it. */
export type BankFixes = {
  scope: BankScope;
  baseRevision: number;
  baseStructure: BankStructure;
  structure?: BankStructure | null;
  cells?: { line: string; lineVersion: number; column: number; from: string; to: string }[];
  fields?: { line: string; lineVersion: number; field: BankField; from: string; to: string }[];
  include?: { line: string; lineVersion: number; include: boolean }[];
  revert?: { line: string; lineVersion: number }[];
};
export type FixResult = { line?: string; fix: string; applied: boolean; problem?: string };
