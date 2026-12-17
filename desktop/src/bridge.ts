import { invoke, isTauri } from "@tauri-apps/api/core";
import { apply, diff, type Patch } from "./patch";
import { today } from "./types";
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
  LoanProjection,
  Portfolio,
  Transaction,
  SavedYnabToken,
  YnabImportRequest,
  YnabPlan,
} from "./types";
import type { SetupAnswers, SetupPreview } from "./setup";
import type { Checkin, Explanation, ExplainSubject, Journey, Learn, LessonCard, TaskState, Tip } from "./guideState";
import type { ReimbursementDetails, ReimbursementPreview, ReimburseRequest } from "./reimbursements";
import type { CategoryReplacementPreview, PayeeRulePreview } from "./engineReads";
import type { AccountUpdateImpact, AccountUpdateRequest, CardPaymentRequest, NewAccountRequest } from "./accounts";
import type { Approval, Review } from "./EditReview";
import type { UnderfundedPreview } from "./quickAssignLimit";
import type { ForecastTreatment } from "./forecastTreatment";
import type { PayeeChoices } from "./payeeChoice";
import type { RegisterMatches, RegisterPrepared, RegisterQuery } from "./registerReads";
import type { SubcategoryRequest } from "./reports/subcategoryBreakdown";
import type { Attention, ClientAttentionState, NeedsCategory } from "./needsCategory";
export const desktop = isTauri();

// The engine writes the templates in its language, so they're asked once it has the window's and
// kept per language. One asked across a language switch may have come back in either, so it's
// asked again.
const lessons = new Map<Language, Promise<LessonCard[]>>();
/** The lesson's cards, asked once per language as the templates are. */
function guideLesson(): Promise<LessonCard[]> {
  const language = getLanguage();
  let cards = lessons.get(language);
  if (!cards) {
    cards = engineLanguageSet()
      .then(() => invoke<LessonCard[]>("guide_lesson"))
      .then((rows) => {
        if (getLanguage() === language) return rows;
        lessons.delete(language);
        return guideLesson();
      });
    cards.catch(() => lessons.delete(language));
    lessons.set(language, cards);
  }
  return cards;
}
const learns = new Map<Language, Promise<Learn>>();
/** Learn's lessons, glossary, tours and tasks, asked once per language as the lesson is. */
function guideLearn(): Promise<Learn> {
  const language = getLanguage();
  let learn = learns.get(language);
  if (!learn) {
    learn = engineLanguageSet()
      .then(() => invoke<Learn>("guide_learn"))
      .then((found) => {
        if (getLanguage() === language) return found;
        learns.delete(language);
        return guideLearn();
      });
    learn.catch(() => learns.delete(language));
    learns.set(language, learn);
  }
  return learn;
}
const templates = new Map<Language, Promise<BudgetTemplate[]>>();
function budgetTemplates(): Promise<BudgetTemplate[]> {
  const language = getLanguage();
  let list = templates.get(language);
  if (!list) {
    list = engineLanguageSet()
      .then(() => invoke<BudgetTemplate[]>("budget_templates"))
      .then((rows) => {
        if (getLanguage() === language) return rows;
        templates.delete(language);
        return budgetTemplates();
      });
    list.catch(() => templates.delete(language));
    templates.set(language, list);
  }
  return list;
}

// Rust holds a draft of the budget. `synced` is the budget object that draft
// matches; calls send the difference between their budget and `synced`, so an
// edit transfers only the records it touched. Every call goes through one queue,
// keeping patches, saves and reads in order. When the draft's state is unknown
// (a reset failed), the next call sends the complete budget once.
let synced: Budget | null = null;
let tail: Promise<unknown> = Promise.resolve();
function queue<T>(job: () => Promise<T>): Promise<T> {
  const run = tail.then(job, job);
  tail = run.catch(() => {});
  return run;
}
async function relative(budget: Budget): Promise<Patch | null> {
  if (!synced) {
    await invoke("replace_draft", { budget });
    synced = budget;
  }
  return diff(synced, budget);
}
/** Obsolete queued reads never reach Rust. An already-running command still completes before
 * the queue advances, preserving the order of draft changes and saves. */
export const read = <T>(budget: Budget, command: string, args: Record<string, unknown> = {}, signal?: AbortSignal) =>
  queue(async () => {
    signal?.throwIfAborted();
    const patch = await relative(budget);
    signal?.throwIfAborted();
    const result = await invoke<T>(command, { ...args, patch });
    signal?.throwIfAborted();
    return result;
  });
/** `read`, with the draft's patch under another argument name (search_refresh's `draftPatch`, whose
 * own `patch` is something else). Ordered with draft writes in the same queue. Request 57. */
export const readAs = <T>(budget: Budget, command: string, args: Record<string, unknown>, draftKey: string) =>
  queue(async () => invoke<T>(command, { ...args, [draftKey]: await relative(budget) }));
/** Runs a command that returns a patch, and applies it to `budget`. For feature modules. */
export const change = (budget: Budget, command: string, args: Record<string, unknown>) =>
  queue(async () => {
    const patch = await invoke<Patch>(command, {
      ...args,
      patch: await relative(budget),
    });
    return apply(budget, patch);
  });
/** Runs a command that replaces the draft with the budget it returns. */
export const reset = <T>(command: string, args: Record<string, unknown>, budget: (r: T) => Budget | null, clearOnNull = false) =>
  queue(async () => {
    try {
      const result = await invoke<T>(command, args);
      synced = budget(result) ?? (clearOnNull ? null : synced);
      return result;
    } catch (e) {
      synced = null;
      throw e;
    }
  });

export type Applied = { recoveryError?: string | null };
/** `asOfDate` refers the calculation to a day (a loan minimum past due, funding.rs); without
 * it, today is used when `asOfMonth` is this month. */
export type CalculationOptions = { asOfMonth?: string; asOfDate?: string; signal?: AbortSignal };
/** The calculation day for `options`: the one asked for, or today in today's month. */
const calculationDay = (options: CalculationOptions) =>
  options.asOfDate ?? (options.asOfMonth && today().startsWith(options.asOfMonth) ? today() : undefined);
/** An export, once the person has said yes to real figures while amounts are hidden; null (a cancel) if not. */
const asked = (run: () => Promise<string | null>) => confirmRealValues("export").then((go) => (go ? run() : null));

export const api = {
  load: () => reset<OpenSnapshot>("load_budget", { legacyBackupKeep: getPref("keepBackups") }, (s) => s.budget, true),
  /** Makes `budget` the draft. Rust writes the unsaved changes to its recovery file. */
  push: (budget: Budget) =>
    queue(async (): Promise<Applied> => {
      if (synced && budget === synced) return {};
      try {
        const patch = await relative(budget);
        const result = patch ? await invoke<Applied>("apply_patch", { patch }) : {};
        synced = budget;
        return result;
      } catch {
        // Fall back to sending everything; Rust's draft becomes exactly `budget`.
        const result = await invoke<Applied>("replace_draft", { budget });
        synced = budget;
        return result;
      }
    }),
  /** Saves the draft, writing only rows that changed since the last save. `approval` is the key
   * of the review the person saw (EditReview.tsx); `history` says the draft is the window's own
   * Undo or Redo, put back as it was saved. */
  commit: (expectedToken: string, approval?: Approval, history = false) =>
    queue(() => invoke<DatabaseStatus>("commit_budget", { expectedToken, ...(approval ? { approval } : {}), ...(history ? { history } : {}) })),
  /** The review of saving the draft with `patch` applied to it, without saving (edit_review.rs). */
  editPreview: (expectedToken: string, patch?: Patch | null) =>
    queue(() => invoke<Review>("edit_preview", { expectedToken, patch: patch ?? null })),
  status: () => invoke<DatabaseStatus>("database_status"),
  calculate: (budget: Budget, month: string, options: CalculationOptions = {}) =>
    read<Summary>(budget, "calculate_budget", { month, asOfMonth: options.asOfMonth, asOfDate: calculationDay(options) }, options.signal),
  validate: (budget: Budget) => read<void>(budget, "validate_budget"),
  recoveryRead: () =>
    invoke<{ budget: Budget; matches: boolean } | null>("read_recovery"),
  discardRecovery: () => invoke<void>("discard_recovery"),
  runSchedules: (expectedToken: string, through: string) =>
    reset<Snapshot>("run_schedules", { expectedToken, through }, (s) => s.budget),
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
    invoke<YnabPlan[]>("ynab_plans", { token, savedToken: savedToken ?? null }),
  /** YNAB tokens kept on this device, most recently used first. */
  ynabTokens: () => invoke<SavedYnabToken[]>("ynab_tokens"),
  forgetToken: (id: string) => invoke<void>("forget_ynab_token", { id }),
  /** What protects saved secrets on this computer, or null where they aren't kept (Linux with no keyring). */
  secretStore: () => invoke<string | null>("secret_store"),
  library: () => invoke<LibrarySnapshot>("library_snapshot"),
  listBudgets: async () => (await invoke<LibrarySnapshot>("library_snapshot")).entries,
  libraryAction: async (action: "trash" | "restore" | "evict" | "recover" | "review_deletion", id: string) => {
    const result = await invoke<LibraryMutation>("library_" + action, { id });
    window.dispatchEvent(new Event("urbudget-library-changed"));
    return result;
  },
  associateBudgets: (ids: string[]) => invoke("sync_enable", { enabled: true, ids }),
  /** The category templates a new budget can start with, in the language in use. */
  budgetTemplates,
  /** How it works: the method in five cards, in the language in use (guide.rs). */
  guideLesson,
  /** The tip a new budget is at today, or null (guide.rs). `seen` are the tips shown already. */
  guideTip: (budget: Budget, month: string, today: string, seen: string[], signal?: AbortSignal) =>
    engineLanguageSet().then(() => read<Tip | null>(budget, "guide_tip", { month, today, seen }, signal)),
  /** Learn's lessons, glossary, tours and practice tasks, in the language in use (guide/content.rs). */
  guideLearn,
  /** A new practice budget, the sample named Practice; nothing is saved (guide/practice.rs). */
  practiceBudget: (month: string, today: string, currency?: string) =>
    engineLanguageSet().then(() => invoke<Budget>("practice_budget", { month, today, currency: currency ?? null })),
  /** How Unassigned or a category's Available adds up (guide/explain.rs), seen today as Budget's
   * figures are (a loan minimum past due). */
  guideExplain: (budget: Budget, month: string, subject: ExplainSubject, signal?: AbortSignal) =>
    engineLanguageSet().then(() => read<Explanation>(budget, "guide_explain", { month, subject, asOfDate: today() }, signal)),
  /** What needs a category through `asOfDate`, the local day: the one set every count uses (attention.rs). */
  needsCategory: (budget: Budget, asOfDate: string, signal?: AbortSignal) =>
    read<NeedsCategory>(budget, "needs_category", { asOfDate }, signal),
  /** What needs attention on `asOfDate`, in groups that never add up (attention.rs); `client` adds this app's own. */
  attention: (budget: Budget, asOfDate: string, params: { horizonDays?: number; client?: ClientAttentionState; budgetId?: string } = {}, signal?: AbortSignal) =>
    engineLanguageSet().then(() => read<Attention>(budget, "attention", { asOfDate, params }, signal)),
  /** Which practice tasks the budget shows done (guide/practice.rs). */
  guideTasks: (budget: Budget, month: string, signal?: AbortSignal) => read<TaskState[]>(budget, "guide_tasks", { month }, signal),
  /** The first month's milestones, or null on a budget that isn't new (guide/journey.rs). */
  guideJourney: (budget: Budget, today: string, ticks: string[], signal?: AbortSignal) =>
    engineLanguageSet().then(() => read<Journey | null>(budget, "guide_journey", { today, ticks }, signal)),
  /** The weekly check-in's steps (guide/journey.rs). */
  guideCheckin: (budget: Budget, today: string, signal?: AbortSignal) =>
    engineLanguageSet().then(() => read<Checkin>(budget, "guide_checkin", { today }, signal)),
  /**
   * The budget a setup walkthrough's answers describe (setup.rs), named in the language in use.
   * Nothing is saved or assigned.
   */
  setupBudget: (answers: SetupAnswers) => engineLanguageSet().then(() => invoke<Budget>("setup_budget", { answers })),
  /** What Quick assign › Underfunded would give a budget that isn't in the library yet. */
  setupPreview: (budget: Budget, month: string) => invoke<SetupPreview>("setup_preview", { budget, month }),
  /** Saves a new budget file; the open budget is unchanged. Returns its id. */
  createBudget: (budget: Budget, source?: { budget: Budget; token: string }, localOnly = false) => source
    ? read<string>(source.budget, "create_budget", { budget, freshStartToken: source.token, localOnly })
    : invoke<string>("create_budget", { budget, localOnly: localOnly || !!budget.sample }),
  /** Switches the window to another budget (save the open one first). */
  openBudget: (id: string) => reset<OpenSnapshot>("library_open", { id }, (s) => s.budget, true),
  deleteBudget: async (id: string) => (await invoke<LibraryMutation>("library_trash", { id })).library.entries,
  /** Deletes a trashed budget for good. Only for a practice budget Start over replaced. */
  purgeBudget: async (id: string) => (await invoke<LibraryMutation>("library_purge", { id })).library.entries,
  /** Shows a file from the app's data folder, or an export it just saved, in the system file manager. */
  reveal: (path: string) => invoke<void>("reveal_path", { path }),
  importYnab: (exportData: unknown) =>
    invoke<Budget>("import_ynab_export", { exportData }),
  /**
   * A new, unsaved budget from YNAB's own export (its .zip, or the Register and Plan CSVs).
   * `dateOrder` is "dmy", "mdy" or "ymd", or null to detect it; `currency` applies when the
   * amounts carry no symbol.
   */
  importYnabFiles: (files: { name: string; bytes: number[] }[], dateOrder: string | null, currency: string) =>
    invoke<Budget>("import_ynab_files", { files, dateOrder, currency }),
  backup: () => invoke<string>("backup_database"),
  backupRetention: () => invoke<number>("backup_retention"),
  setBackupRetention: (keep: number) => invoke<void>("set_backup_retention", { keep }),
  restoreBackup: (budget: Budget, expectedToken: string) =>
    reset<Snapshot>("restore_budget", { budget, expectedToken }, (s) => s.budget),
  /** Deletes all but the newest `keep` backups. */
  pruneBackups: (keep: number) => invoke<number>("prune_backups", { keep }),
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
  upsertTransaction: (budget: Budget, transaction: Transaction) =>
    change(budget, "upsert_transaction", { transaction }),
  sourceLoanTerms: (budget: Budget, accountId: string) =>
    read<LoanTerms>(budget, "source_loan_terms", { accountId }),
  previewBank: (
    budget: Budget,
    account: string,
    content: string,
    format: string,
    dateFormat: string,
    /** For a CSV whose one Amount column writes purchases as positive numbers. */
    flipSigns: boolean,
    /** A CSV's columns as chosen; without them, the account's saved choice or the ones found by name. */
    columns: BankColumns | null = null,
  ) =>
    // Rows that could be the same transactions share one list of them (an account with thousands
    // of the same charge would otherwise send thousands of lists), and each row reads its own.
    read<CompactReview>(budget, "preview_bank_file", {
      account,
      content,
      format,
      dateFormat,
      flipSigns,
      columns,
    }).then(expand),
  /**
   * A statement that isn't UTF-8, as ISO-8859-1 (a character for each byte): its text in the encoding the
   * engine finds, or a workbook's sheet (the one named, else the one most like a statement) and its sheets.
   */
  decodeStatement: (latin1: string, sheet: string | null = null) =>
    invoke<{ text: string; encoding: string; sheet?: string; sheets?: string[] }>("decode_statement", { latin1, sheet }),
  /**
   * An import of a file into an account, read as the account's last file was (bank_statement.rs);
   * one the assistant `prepared` reads the standard way.
   */
  bankSession: (budget: Budget, account: string, content: string, session: string, budgetId: string, sheet: string | null, prepared = false) =>
    read<BankSession>(budget, "bank_session", { account, content, session, budget: budgetId, sheet, prepared }),
  /** The file as lines, each with what became of it. */
  bankStatement: (budget: Budget, account: string, content: string, session: BankSession, signal?: AbortSignal) =>
    read<Statement>(budget, "bank_statement", { account, content, session }, signal),
  /** The statement and the review of the lines that read; `lines[i]` is the line `rows[i]` is. */
  bankStatementPreview: (budget: Budget, account: string, content: string, session: BankSession) =>
    read<{ statement: Statement; review: CompactReview; lines: string[] }>(budget, "bank_statement_preview", { account, content, session }).then(
      ({ statement, review, lines }) => ({ statement, lines, rows: expand(review) }),
    ),
  /** Changes to an import where they still fit it, and what became of each. */
  bankApplyFixes: (budget: Budget, account: string, content: string, session: BankSession, fixes: BankFixes) =>
    read<{ session: BankSession; results: FixResult[] }>(budget, "bank_apply_fixes", { account, content, session, fixes }),
  /** A CSV's header row, first rows and the columns an import would read, for choosing them. */
  bankFileColumns: (budget: Budget, account: string, content: string, columns: BankColumns | null = null) =>
    read<BankFileLayout>(budget, "bank_file_columns", { account, content, columns }),
  importBank: (
    budget: Budget,
    account: string,
    choices: { row: BankRow; action: string; matchId: string | null }[],
    /** How the file read, for the account to keep for its next one. */
    remember: BankFileSettings | null = null,
  ) =>
    change(budget, "import_bank_file", {
      account,
      // The engine checks a match against the budget again; of the rows' candidates it needs only
      // whether the one chosen was an earlier bank row's.
      choices: choices.map(({ row, action, matchId }) => ({
        row: {
          ...row,
          candidates: [],
          candidateDetails: undefined,
          transferCandidates: undefined,
          previouslyMatchedCandidates: matchId && row.previouslyMatchedCandidates?.includes(matchId) ? [matchId] : undefined,
        },
        action,
        matchId,
      })),
      remember,
    }),
  action: (budget: Budget, action: Record<string, unknown>) =>
    change(budget, "budget_action", { action }),
  /** Which category each editor fills in for a payee, for this revision (payeeChoice.ts). */
  payeeChoices: (budget: Budget, signal?: AbortSignal) => read<PayeeChoices>(budget, "payee_choices", {}, signal),
  /** The register's matcher index for this revision of the draft (registerReads.ts): in the queue. */
  registerPrepare: (budget: Budget, signal?: AbortSignal) => read<RegisterPrepared>(budget, "register_prepare", {}, signal),
  /** A query on a prepared index, outside the queue: typing never waits for a save. */
  registerQuery: (handle: string, query: RegisterQuery, account: string, today: string) =>
    invoke<RegisterMatches>("register_query", { handle, query, account, today }),
  registerRelease: (handle: string) => invoke<null>("register_release", { handle }),
  /** An expense's reimbursements, what's left to come back, and money in that could be it. */
  reimbursement: (budget: Budget, expenseId: string, signal?: AbortSignal) =>
    read<ReimbursementDetails>(budget, "reimbursement_details", { expenseId }, signal),
  /** Money back for an expense, as a new deposit or out of one recorded already. */
  reimburse: (budget: Budget, request: ReimburseRequest) => change(budget, "reimburse_transaction", { request }),
  /** Brief 03b: what `reimburse` would write for the same request (reimburse::preview). */
  reimbursementPreview: (budget: Budget, request: ReimburseRequest, signal?: AbortSignal) =>
    read<ReimbursementPreview>(budget, "reimbursement_preview", { request }, signal),
  /** Brief 03b: what a rule edit and running the rules again would change (payee_rules::preview). */
  payeeRulePreview: (budget: Budget, request: { rule?: Record<string, unknown>; ruleIds?: string[] }, signal?: AbortSignal) =>
    read<PayeeRulePreview>(budget, "payee_rule_preview", { request }, signal),
  /** Brief 03b: what deleting a category into a replacement would do (category_replace::preview). */
  categoryReplacementPreview: (budget: Budget, request: Record<string, unknown>, signal?: AbortSignal) =>
    read<CategoryReplacementPreview>(budget, "category_replacement_preview", { request }, signal),
  unreimburse: (budget: Budget, transactionId: string, expenseId: string, deleteTransaction: boolean) =>
    change(budget, "unreimburse_transaction", { transactionId, expenseId, deleteTransaction }),
  /** Brief 02 (accounts.rs): a card paid from a budget cash account, as one transfer; refused,
   * never swapped, when either account can't take part. */
  cardPayment: (budget: Budget, payment: CardPaymentRequest) => change(budget, "card_payment", { payment }),
  /** The payment form's figures for a card, with the `revision` its payment sends back. */
  cardPaymentPreview: (budget: Budget, cardId: string, fromId?: string, month?: string) =>
    read<{ revision: string; defaultSource?: string | null; sources: string[] }>(budget, "card_payment_preview", { cardId, fromId: fromId ?? null, month: month ?? null }),
  /** An account and, for a card, its payment category, as one change. */
  accountCreate: (budget: Budget, account: NewAccountRequest) => change(budget, "account_create", { account }),
  /** An edit to an account with its payment category (by id), as one change. */
  accountUpdate: (budget: Budget, change_: AccountUpdateRequest) => change(budget, "account_update", { change: change_ }),
  /** What an account edit touches beyond the account. */
  accountUpdatePreview: (budget: Budget, change_: AccountUpdateRequest) =>
    read<AccountUpdateImpact>(budget, "account_update_preview", { change: change_ }),
  /**
   * What every quick-assign option would change for these categories, in one call: per option,
   * the categories whose Assigned changes, or null for an option that can't run.
   */
  autoAssignPreview: (budget: Budget, month: string, categories: string[], limitToAvailable: boolean, options: CalculationOptions = {}) =>
    read<Record<string, { id: string; before: number; after: number }[] | null>>(budget, "auto_assign_preview", {
      month,
      categories,
      limitToAvailable,
      asOfMonth: options.asOfMonth,
    }, options.signal),
  /**
   * Selected Underfunded in figures, with or without the limit to money that can be assigned
   * safely (quick_assign.rs): what it assigns, what stays needed, Unassigned before and after,
   * and what later months' assignments hold back.
   */
  underfundedPreview: (budget: Budget, month: string, categories: string[], limitToAvailable: boolean, options: CalculationOptions = {}) =>
    read<UnderfundedPreview>(budget, "underfunded_preview", { month, categories, limitToAvailable, asOfMonth: options.asOfMonth }, options.signal),
  /**
   * How the Forecast counts a category's target (forecast_treatment.rs), for the saved target or
   * the one being edited (`draft`): whether a choice applies, Automatic's and why, and each choice's effect.
   */
  forecastTreatment: (budget: Budget, categoryId: string, today: string, draft: { target: number; goal: Record<string, unknown> | null } | null, signal?: AbortSignal) =>
    read<ForecastTreatment>(budget, "forecast_treatment", { categoryId, today, draft }, signal),
  /** The actual summary after applying one option to an ephemeral native snapshot. */
  autoAssignResult: (budget: Budget, month: string, mode: string, categories: string[], limitToAvailable: boolean, options: CalculationOptions = {}) =>
    read<Summary>(budget, "preview_auto_assign_result", { month, mode, categories, limitToAvailable, asOfMonth: options.asOfMonth }, options.signal),
  reports: (budget: Budget, filter: ReportFilter, signal?: AbortSignal) =>
    read<Report>(budget, "calculate_reports", { filter }, signal),
  exportReports: (budget: Budget, filter: ReportFilter) =>
    asked(() => read<string | null>(budget, "export_reports", { filter })),
  /** A category's spending by subcategory, by month, as CSV where the person chooses (spending::csv). */
  exportSubcategories: (budget: Budget, request: SubcategoryRequest) =>
    asked(() => read<string | null>(budget, "export_subcategories", { request })),
  /** An investment account's page: how it did, what it holds, earned and was charged. Null for one no source fills. */
  investmentPage: (budget: Budget, accountId: string, signal?: AbortSignal) =>
    read<HoldingsPage | null>(budget, "investment_page", { accountId }, signal),
  /** The investment accounts together over the filter's months and accounts; its categories don't apply. */
  investmentsReport: (budget: Budget, filter: ReportFilter, signal?: AbortSignal) =>
    read<Portfolio>(budget, "investments_report", { filter, today: today() }, signal),
  /** Saves the investments report as CSV: its months, today's holdings, and the income by month. */
  exportInvestments: (budget: Budget, filter: ReportFilter) =>
    asked(() => read<string | null>(budget, "export_investments", { filter, today: today() })),
  previewSchedules: (
    budget: Budget,
    through: string,
    selected: string | null,
    skip: boolean,
  ) => change(budget, "preview_schedules", { through, selected, skip }),
  /** Brief 06: a loan read (loanSummary, loanPlanPreview, loanPaymentPreview, loanSchedule,
   * loanPlanSetup, loanCompare, loanUncharged) from the draft. */
  loanRead: <T>(budget: Budget, method: string, params: Record<string, unknown>, signal?: AbortSignal) =>
    read<T>(budget, "loan_read", { method, params }, signal),
  /** Brief 06: a typed loan write (loan_writes.rs), applied to `budget`; saved with brief 01's review. */
  loanChange: (budget: Budget, method: string, params: Record<string, unknown>) => change(budget, "loan_change", { method, params }),
  /** `lump` is a one-off paid with the first payment, after that month's interest and fees. */
  projectLoan: (
    balance: number,
    terms: LoanTerms,
    start: string,
    extra: number,
    lump = 0,
  ) => invoke<LoanProjection>("project_loan", { balance, terms, start, extra, lump }),
  loanPaymentByDate: (
    balance: number,
    terms: LoanTerms,
    start: string,
    due: string,
    lump = 0,
  ) => invoke<number>("loan_payment_by_date", { balance, terms, start, due, lump }),
  recordLoanPayment: (
    budget: Budget,
    terms: LoanTerms,
    from: string,
    amount: number,
    date: string,
    id: string,
  ) =>
    change(budget, "record_loan_payment", { terms, from, amount, date, id }),
  reconcile: (
    budget: Budget,
    accountId: string,
    balance: number,
    date: string,
    adjustmentId: string,
  ) =>
    change(budget, "reconcile_budget", {
      accountId,
      balance,
      date,
      adjustmentId,
    }),
};

export type OpenSnapshot = Omit<Snapshot, "budget"> & { budget: Budget | null };
export type LibrarySnapshot = { firstRun?: boolean; version: string; activeId: string | null; entries: BudgetListing[] };
export type LibraryMutation = { library: LibrarySnapshot; active: OpenSnapshot | null; recoveredId?: string };
export type BudgetListing = {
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
    market?: number;
    /** Money moved into investment accounts less what came back: neither spending nor income. */
    invested?: number;
    categories: Record<string, number>;
    incomeSources: Record<string, number>;
    accounts: Record<string, number>;
    /** What each investment account owed its broker (a margin loan): in `debt`, and in `assets` on top of its balance. */
    margin?: Record<string, number>;
  }[];
  categories: Record<string, number>;
  incomeSources: Record<string, number>;
  income: number;
  spending: number;
  invested?: number;
  ageOfMoney: number | null;
};

export type BankRow = {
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
const expand = ({ items, candidateSets }: CompactReview): BankRow[] =>
  items.map(({ candidateSet, ...row }) => ({ ...row, ...candidateSets[candidateSet] }));
/** A preview with each list of possible matches sent once, for every row it's for (bank_import.rs). */
type CompactReview = {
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
/** A CSV's columns, for choosing which holds what (bank_csv.rs). */
export type BankFileLayout = {
  /** "csv", or the format the file turned out to be in (an MT940 statement saved as .txt), with no columns. */
  format: string;
  headers: string[];
  /** The first rows under the header. */
  samples: string[][];
  /** What an import reads now: the account's saved choice when the file has those columns, or else the ones found by name. */
  columns: BankColumns;
  /** The columns are the account's saved choice. */
  saved: boolean;
  /** The account's date order, or else the only one every date in the file fits. */
  dateFormat?: string | null;
  flipSigns: boolean;
};
