import { supportsPlans } from "./budgetFeatures";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  LoaderCircle,
  MessageSquareText,
  Redo2,
  RefreshCw,
  Settings2,
  TriangleAlert,
  Undo2,
} from "lucide-react";
import { useBudget, type SyncState } from "./useBudget";
import { api, desktop, type Backup } from "./bridge";
import { backupTitle } from "./Backups";
import { schedulesStep, step, workflow, type Step } from "./steps";
import { forgetRemovedBudgets, loadViews, problemsOf, profileKey, stateOf } from "./savedViews";
import { useToday } from "./SavedViewsButton";
import { SearchHost, SearchLauncher, type SearchBranch } from "./search/SearchHost";
import { desktopCapabilities, HANDLERS, type ReportOpen, type SearchNav } from "./search/routes";
import { holdingAccounts } from "./reports/portfolio";
import type { Names } from "./search/answers";
import { AssistantBoundary, AssistantPanel, useAssistantWidth, type Request as AssistantRequest } from "./assistant/Assistant";
import { assistant, type Card, type Proposal } from "./assistant/api";
import { hasUnsent } from "./assistant/composer";
import { LoanActionsContext, loanTerms, type LoanActions } from "./Planning";
import { InvestmentActionsContext, useDailyIbkrSync, warmHoldings, type InvestmentActions } from "./Investments";
import { LoanPlanner } from "./LoanPlanner";
import { LoanPaymentForm } from "./LoanPayment";
import { LoanCompare } from "./LoanCompare";
import { LoanEstimateRemove, LoanReshape, LoanStatement } from "./LoanReshape";
import { ATTACH_LIMIT, categorizeText, fixImportText, importHelpText, type Uncategorized } from "./BankImport";
import { ImportPage, type ImportState } from "./import/ImportPage";
import { applyToLatest, fixesNote } from "./import/model";
import { NeedsCategory } from "./BankCategories";
import { BankSync, BankSyncDetails, syncHelpText } from "./BankSync";
import { Payees, warmPayees } from "./PayeesPage";
import { warmDepositAccounts } from "./deposits";
import { warmPlan } from "./plan/model";
import { Reports, warmReports } from "./Reports";
import { BudgetPage } from "./BudgetPage";
import type { PlannerDrafts } from "./Planner";
import { SettingsPage, type Tab as SettingsTab } from "./SettingsPage";
import { BudgetAccess, budgetAccess } from "./budgetAccess";
import { useCloud } from "./cloud";
import { SyncChip, ViewOnlyChip } from "./CloudBadges";
import { SyncSettings } from "./CloudSettings";
import { useEditorCheckpoint, flushAllEditorDrafts } from "./editorCheckpoint";
import { useAutomaticUpdate, useUpdatedNotice, useUpdates } from "./updates";
import { reportingSignal, useReporting } from "./useReporting";
import { useUsageCounts } from "./usage";
import { UpdateChip, UpdateInstalling } from "./UpdateNotice";
import { TransactionsPage, saveTransaction, scheduledMessage } from "./Register";
import { Sidebar, useSidebarLayout, type Page } from "./Sidebar";
import { ManageBudgetsDialog, NewBudgetDialog } from "./BudgetDialogs";
import { SampleBanner, Welcome, FirstRunWelcome, isUntouched } from "./Welcome";
import { SetupWalkthrough, type SetupSession } from "./SetupWalkthrough";
import { accountChange, type AccountUpdateRequest } from "./accounts";
import { accountIn, useAccountView } from "./accountView";
import { EditReviewDialog, impactLines, ReviewDeclined, useNotSavedMessage } from "./EditReview";
import { localeDefaults } from "./locale";
import { AccountForm, CategoryForm, Modal, ReconcileForm, TransactionForm, typedInRow } from "./forms";
import { configureFormat, errorText, formatDate, money, monthName, shiftMonth } from "./format";
import { childPath, groupNames } from "./categories";
import { HeaderSlotElements, Menu, MonthPicker, PageProgressSlot, SlowSpinner, backShortcut, keepPagesFor, useBack, useToast } from "./ui";
import { useTheme } from "./theme";
import { useLearnPayee } from "./useLearnPayee";
import { useSteady } from "./useSteady";
import { useCategoryCreator } from "./NewCategory";
import { CardPaymentForm } from "./CardPayment";
import { GuideHost, requestBudgetAction, type BudgetPageState } from "./Guide";
import { LearnPage } from "./GuideLearn";
import { PracticeBar } from "./GuideHabit";
import { checkinReturn, GuideActionsContext, openLesson, usePracticeId, type GuideActions, type PageTour } from "./guideState";
import { useNeedsCategory } from "./needsCategory";
import { getPref, resetLayout, usePref } from "./prefs";
import { TitleBar, customTitleBar } from "./WindowControls";
import { keyLabel, os } from "./platform";
import { getDirection, list, msg, t, tn, useLanguage } from "./i18n";
import type { Leaving } from "./Unsaved";
import { id, today, type Account, type Budget, type Category, type Transaction } from "./types";
import type { RegisterFilter } from "./Register";
import { textWidth } from "./ui/columns";
import { HideAmountsButton, useAmountsHidden, useHidAmountsNotice } from "./ui/privacy";
import { remaskForBudget } from "./privacy";
import { PrivacyPrompt } from "./PrivacyPrompt";
import "./shell.css";

/** How long after the last change the window counts as quiet, for work done ahead. */
const QUIET_AFTER = 3000;
/** The month title's room: as wide as the widest of its year's months. */
const monthWidth = (month: string) => {
  if (!month) return undefined;
  const names = Array.from({ length: 12 }, (_, i) => monthName(`${month.slice(0, 4)}-${String(i + 1).padStart(2, "0")}`));
  return { "--month-width": `${Math.ceil(Math.max(...names.map((name) => textWidth(name, 17, 600))))}px` } as CSSProperties;
};

// `guided`: opened from the guide (its first month, the check-in, a tip), so the form's tour
// starts by itself the first time (GuideTour.tsx).
type Dialog =
  | { type: "account"; account?: Account; focusLoan?: boolean; focusNote?: boolean; guided?: boolean }
  | { type: "loanPayment"; account: Account }
  | { type: "planner"; account: Account; initial?: "plan" }
  // A loan's planner asked for while the month's totals are worked out, opened once they're in.
  | { type: "loanWaiting"; account: Account; action: "plan" | "setup" }
  | { type: "loanCompare" }
  | { type: "loanReshape"; transactionId: string; loanAccountId: string }
  | { type: "loanStatement"; transactionId: string; loanAccountId: string }
  | { type: "loanEstimate"; transactionId: string; loanAccountId: string }
  | { type: "category"; category?: Category }
  | { type: "transaction"; transaction?: Transaction; prefill?: { accountId?: string; categoryId?: string; payee?: string; transfer?: boolean }; isNew?: boolean; repeat?: string; guided?: boolean; typed?: boolean }
  | { type: "reconcile"; account: Account }
  | { type: "payment"; account: Account }
  | { type: "bankSync"; account?: Account }
  | { type: "bankSyncDetails"; account: Account }
  | { type: "needsCategory" }
  | { type: "newBudget" }
  | { type: "manageBudgets" }
  | {
      type: "confirm";
      title: string;
      text: string;
      action: () => void | Promise<void>;
      label: string;
    }
  | null;
const syncLabels: Record<SyncState, string> = {
  loading: msg("Opening…"),
  saved: msg("Saved"),
  pending: msg("Unsaved"),
  saving: msg("Saving…"),
  conflict: msg("Changed elsewhere"),
  error: msg("Couldn't save"),
};
const titles: Record<Page, string> = {
  budget: msg("Budget"),
  transactions: msg("Transactions"),
  // The old Loan planner page, which now opens a loan's register (App).
  loans: msg("Loan details"),
  reports: msg("Reports"),
  payees: msg("Payees & rules"),
  learn: msg("Learn"),
  settings: msg("Settings & data"),
  import: msg("Import a bank file"),
};
/** A register filter's identity, for search to tell a new one from the one it opened (Request 57). */
const filterIds = new WeakMap<object, number>();
let filterCount = 0;
const filterKey = (filter: object | undefined) => {
  if (!filter) return 0;
  let n = filterIds.get(filter);
  if (n === undefined) filterIds.set(filter, (n = ++filterCount));
  return n;
};
const kindLabel = (a: Account) =>
  a.kind === "credit" ? t("Credit card") : a.kind === "tracking" ? t("Tracking account") : t("Cash account");

/** Recovery must remain reachable when a month or draft cannot be calculated. */
function CalculationRecovery({ month, currentMonth, changeMonth, model, exportDraft, openBudget, closeEditor }: {
  month: string; currentMonth: string; changeMonth: (month: string) => void;
  model: ReturnType<typeof useBudget>; exportDraft: () => Promise<void>;
  openBudget: (id: string) => Promise<void>; closeEditor: () => void;
}) {
  const [reload, setReload] = useState(false);
  const [budgets, setBudgets] = useState(false);
  const busy = !!model.operation || !!model.recovery;
  const navigate = (next: string) => { closeEditor(); changeMonth(next); };
  const fetch = async () => { closeEditor(); await model.fetchDatabase(); setReload(false); };
  return (
    <section className="calculation-recovery" aria-label={t("Calculation recovery")}>
      <div className="modal-actions">
        <button className="secondary" aria-label={t("Previous month")} onClick={() => navigate(shiftMonth(month, -1))}><ChevronLeft size={15} /></button>
        {/* A button as the ones beside it ("month-button" has no style of its own). */}
        <MonthPicker className="secondary" value={month} onChange={navigate} text={monthName(month, "short")} label={t("Choose budget month")} />
        <button className="secondary" aria-label={t("Next month")} onClick={() => navigate(shiftMonth(month, 1))}><ChevronRight size={15} /></button>
        <button className="secondary" onClick={() => navigate(currentMonth)} disabled={month === currentMonth}>{t("Current month")}</button>
      </div>
      <div className="modal-actions">
        <button className="secondary" disabled={!model.canUndo || busy || model.sync === "conflict"} onClick={() => { closeEditor(); model.undo(); }}>{t("Undo")}</button>
        <button className="secondary" disabled={!model.canRedo || busy || model.sync === "conflict"} onClick={() => { closeEditor(); model.redo(); }}>{t("Redo")}</button>
        <button className="secondary" onClick={() => void exportDraft()}>{t("Export draft")}</button>
        <button className="secondary" disabled={busy} onClick={() => model.dirty() ? setReload(true) : void fetch()}>{t("Reload saved budget")}</button>
        <button className="secondary" disabled={busy} onClick={() => setBudgets(true)}>{t("Open another budget")}</button>
      </div>
      {reload && <Modal title={t("Reload from disk?")} close={() => setReload(false)}>
        <p>{t("This replaces your unsaved changes with the saved budget. Export them first if you want to keep both.")}</p>
        <div className="modal-actions">
          <button className="secondary" onClick={() => setReload(false)}>{t("Cancel")}</button>
          <button className="primary" onClick={() => void fetch()}>{t("Discard changes & reload")}</button>
        </div>
      </Modal>}
      {budgets && <ManageBudgetsDialog close={() => setBudgets(false)} open={openBudget} />}
    </section>
  );
}

/** Runs `run` once, as it's shown: for a request kept until what it decides from is in. */
function RunOnce({ run }: { run: () => void }) {
  const ran = useRef(false);
  useEffect(() => {
    if (ran.current) return;
    ran.current = true;
    run();
  });
  return null;
}

/**
 * A form that opens once the totals it starts from are in, then stays open, inert, while the
 * budget recalculates: its own save sets the budget, and a refused save must find the form still
 * there with its answer.
 */
function OnceReady({ ready, children }: { ready: boolean; children: ReactNode }) {
  const [opened, setOpened] = useState(ready);
  useEffect(() => {
    if (ready) setOpened(true);
  }, [ready]);
  if (!opened && !ready) return null;
  return <div inert={!ready || undefined} aria-busy={!ready || undefined} style={{ display: "contents" }}>{children}</div>;
}

/** A dialog the user cannot dismiss: it waits for an operation or a decision. */
function Blocking({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="modal-shade">
      <div className="modal" role="dialog" aria-modal="true" aria-label={title}>
        <div className="modal-heading">
          <h2>{title}</h2>
        </div>
        {children}
      </div>
    </div>
  );
}

function SyncStatus({
  sync,
  onSave,
  onReload,
  onSettings,
}: {
  sync: SyncState;
  onSave: () => void;
  onReload: () => void;
  onSettings: () => void;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        ref={button}
        className={`sync-status ${sync}`}
        aria-expanded={open}
        title={t("Saving status")}
        onClick={() => setOpen(!open)}
      >
        {sync === "saving" ? <LoaderCircle size={13} className="spin" /> : <span className="dot" />}
        <span className="header-label">{t(syncLabels[sync])}</span>
      </button>
      <Menu
        open={open}
        onClose={() => setOpen(false)}
        anchor={button}
        placement="bottom-end"
        label={t("Saving")}
        items={[
          { label: t("Save now"), icon: <Check size={14} />, hint: keyLabel("Ctrl+S"), disabled: sync === "conflict", onSelect: onSave },
          { label: t("Reload from disk"), icon: <RefreshCw size={14} />, onSelect: onReload },
          "separator",
          { label: t("Settings & data"), icon: <Settings2 size={14} />, onSelect: onSettings },
        ]}
      />
    </>
  );
}

export default function App() {
  // The whole window renders again in a newly chosen language, keeping everything open.
  const language = useLanguage();
  const [month, setMonth] = useState(today().slice(0, 7));
  // Another month fills the target editor open on Budget again: with something typed in it, it asks first.
  const targetLeaving = useRef<Leaving | null>(null);
  const leaveTarget = (go: () => void) => {
    const leaving = targetLeaving.current;
    if (!leaving) return go();
    leaving.leave(() => {
      // Asked once: what `go` does next on the page doesn't ask again.
      leaving.changed.current = false;
      go();
    });
  };
  const goToMonth = (to: string) => leaveTarget(() => setMonth(to));
  const [dialog, showDialog] = useState<Dialog>(null);
  const writeBlocked = useRef(false);
  // The setup walkthrough, when it has the window: on answers for a budget not made yet, or on the open budget.
  const [setup, setSetup] = useState<SetupSession | null>(null);
  const [planningEditor, setPlanningEditor] = useState(false);
  // The Budget calendar or a category's plan in place of the budget's table: its months are its own,
  // so the month header steps aside for the page's name while it's open.
  const [plannerOpen, setPlannerOpen] = useState(false);
  // The sidebar unmounts Budget. Keep unapplied changes in this window,
  // partitioned by budget, until explicitly applied or discarded.
  const [plans, setPlans] = useState(() => new Map<string, PlannerDrafts["steps"]>());
  const [importing, setImporting] = useState<ImportState | null>(null);
  const toast = useToast();
  const setDialog = useCallback((next: Dialog) => {
    if (next && writeBlocked.current && ["account","transaction","category","reconcile","payment","loanPayment","bankSync"].includes(next.type)) {
      toast({message: t("You can view this budget, but not change it. Its owner can make you an editor.")});
      return;
    }
    showDialog(next);
  }, [toast]);
  const model = useBudget(
    month,
    !!importing?.session || planningEditor ||
      (!!dialog && !["confirm", "newBudget", "manageBudgets", "planner", "loanWaiting"].includes(dialog.type)),
    writeBlocked,
  );
  const { budget, summary: currentSummary, edit, sync, metadata, budgetId } = model;
  // What pages keep of what they showed is of the budget open: opening another forgets it, here,
  // before any page renders, so none can show the last budget's figures even for a frame.
  keepPagesFor(budgetId);
  const planDrafts: PlannerDrafts = {
    steps: plans.get(budgetId) ?? [],
    setSteps: (update) => setPlans((prev) => {
      const next = new Map(prev);
      const steps = typeof update === "function" ? update(prev.get(budgetId) ?? []) : update;
      if (steps.length) next.set(budgetId, steps);
      else next.delete(budgetId);
      return next;
    }),
  };
  // Hide amounts (F16): the window renders again when it changes, and another budget ends every reveal.
  useAmountsHidden();
  remaskForBudget(budgetId);
  // Hiding them says so, with a button that shows them again (Request 64).
  useHidAmountsNotice();
  // The budget's Interactive Brokers accounts sync once a day, shortly after the app opens.
  useDailyIbkrSync(budget, model.saved);
  const summary = currentSummary ?? model.displaySummary;
  // The month the Budget page shows: the one asked for once its figures are in, the last one until then.
  const shownMonth = currentSummary ? month : model.displayMonth;
  // What the window shows of a save in progress: nothing for a quick one (most take ~50 ms), so
  // adding a transaction doesn't flash a dialog, a spinner and greyed-out buttons.
  const operation = useSteady(model.operation, (o) => !!o);
  // Longer than the 400 ms autosave delay, so an ordinary edit doesn't blink "Unsaved".
  const shownSync = useSteady(sync, (s) => s === "saving" || s === "pending", 700);
  // Every edit recalculates the month, usually in a few ms, so "Updating totals" shows only when
  // that's slow, and only then does the page go inert. Going inert at every edit dropped the
  // keyboard's place (Enter after an amount moves to the next, which then lost focus) and the
  // pointer's hover; edits made meanwhile are turned away anyway (editCalculated).
  const calculating = useSteady(!currentSummary, (c) => c);
  const learn = useLearnPayee(model.transform, model.undo);
  // "Create category" in the transaction dialog's category field.
  const newCategory = useCategoryCreator(budget, model.transform);
  const cloud = useCloud({
    dirty: model.dirty,
    sync,
    operation: model.operation,
    token: metadata?.token ?? "",
    closeUnreadable: async id => {
      if (await model.closeUnreadable(id)) {
        setDialog(null);
        setPlanningEditor(false);
      }
    },
    fetchDatabase: model.refreshDatabase,
    canAdoptIncoming: model.canAdoptIncoming,
    budgetId,
  });
  const permissions = budgetAccess(cloud.status?.library, budgetId);
  writeBlocked.current = permissions.readOnly;
  useEffect(() => {
    if (!permissions.readOnly) return;
    showDialog(prev => prev && ["account","transaction","category","reconcile","payment","loanPayment","bankSync"].includes(prev.type) ? null : prev);
  }, [permissions.readOnly]);
  // Saved views are the open budget's for the signed-in profile; a budget removed for good takes its own along.
  const viewsProfile = desktop ? (cloud.status ? profileKey(cloud.status.email) : null) : "local";
  useEffect(() => { if (cloud.status?.library) forgetRemovedBudgets(cloud.status.library); }, [cloud.status?.library]);
  const flushEditor = useEditorCheckpoint(budgetId,
    dialog && ["account", "category", "transaction", "reconcile", "payment", "loanPayment", "planner"].includes(dialog.type) ? dialog.type : planningEditor ? "inline" : null,
    {revision: metadata?.token, record: dialog, month, assignments: budget?.assignments}, error => toast({ message: errorText(error), tone: "error" }), undefined,
    planningEditor ? "main input, main textarea, main select, [aria-modal=true] input, [aria-modal=true] textarea, [aria-modal=true] select" : undefined);
  const flushImport = useEditorCheckpoint(budgetId, importing ? "bankImport" : null, {revision: metadata?.token, account: importing?.account},
    error => toast({ message: errorText(error), tone: "error" }), importing ? {...importing, content: undefined, file: importing.file ? {name: importing.file.name, size: importing.file.size} : undefined} : undefined,
    ".import-page input, .import-page textarea, .import-page select");
  model.setExitDrain(async () => { await flushEditor(); await flushImport(); await flushAllEditorDrafts(); await cloud.syncNow(); });
  const updates = useUpdates();
  useUsageCounts();
  useReporting(updates);
  const startPage = (): Page => (getPref("startPage") === "transactions" ? "transactions" : "budget");
  const [page, setPage] = useState<Page>(startPage);
  useEffect(() => {
    if (!desktop || !budgetId) return;
    if (page === "reports") reportingSignal("reports");
    if (page === "budget" && plannerOpen) reportingSignal("plan");
  }, [page, plannerOpen, budgetId]);
  // Reports, Payees, the Budget calendar and the accounts with a page of their own (savings,
  // certificates, investments) are worked out ahead, so opening one, or a report's tab, finds the figures:
  // once for the budget, month and language (an edit since leaves them held, worked out again in
  // place when the page opens), never by the page that's open, which reads its own, and only while the window is quiet, so it
  // never goes ahead of a save or a recalculation in the engine's one queue. (The register's
  // default view and the sidebar read nothing that isn't already in the budget; the budget
  // switcher reads its list as the budget opens.)
  const lastChange = useRef(0);
  useEffect(() => {
    lastChange.current = Date.now();
  }, [budget]);
  const quiet = useRef<() => boolean>(() => false);
  quiet.current = () => !!currentSummary && sync === "saved" && !model.operation && Date.now() - lastChange.current > QUIET_AFTER;
  const opened = useRef(budget);
  opened.current = budget;
  useEffect(() => {
    if (!opened.current) return;
    const options = { settled: () => quiet.current() };
    const stops = [
      ...(page === "payees" ? [] : [warmPayees(opened.current, options)]),
      ...warmDepositAccounts(opened.current, options),
      ...warmHoldings(opened.current, options),
      warmPlan(opened.current, options),
      ...(page === "reports" ? [] : [warmReports(opened.current, budgetId, month, options)]),
    ];
    return () => stops.forEach((stop) => stop());
  }, [budgetId, page, month, language, !!budget]);
  // A bank file being imported is kept while someone looks elsewhere.
  /** The assistant has a message being written or sent (AssistantPanel's onWorking). */
  const assistantWorking = useRef(false);
  // The import as it is now, for the assistant's fixes that land after a change of the user's.
  const importingNow = useRef(importing);
  importingNow.current = importing;
  const openImport = (next: ImportState) => {
    // One import at a time: an unfinished one is where the next starts.
    if (!importing?.session || next.file) setImporting(next);
    setPage("import");
  };
  const [accountId, setAccountId] = useState("all");
  const [registerFilter, setRegisterFilter] = useState<RegisterFilter | undefined>();
  /**
   * A page opened from a report: an account's, or the register on a figure's transactions. It is
   * the report's child: the report stays as it was, out of sight (and of the budget as it was, so
   * nothing is worked out for it meanwhile), the sidebar keeps Reports chosen, and Back (the
   * header's button, Alt+Left, ⌘[, the mouse's back button) returns to it. Going anywhere else
   * leaves it behind. `back` names what Back returns to.
   */
  const [fromReport, setFromReport] = useState<{ accountId: string; back: string; budget: Budget } | null>(null);
  const childOfReport = fromReport && page === "transactions" && accountId === fromReport.accountId ? fromReport : null;
  // A trip from search to a result (Request 57): what was open stays as it was, to go back to.
  const [searchTrip, setSearchTrip] = useState<{ reports: boolean } | null>(null);
  const [reportOpen, setReportOpen] = useState<(ReportOpen & { key: number }) | undefined>();
  // Search's day, kept current (a timer, and coming back to the window): past midnight, an open
  // search asks again as of the new day (plan section 4, "Refresh at local midnight and on resume").
  const searchDay = useToday();
  useEffect(() => {
    if (fromReport && !childOfReport && !searchTrip) setFromReport(null);
  }, [fromReport, childOfReport, searchTrip]);
  // What search opened Reports on applies once: Reports opened again later starts as it usually
  // does, not on that search's period and category.
  const reportsShown = page === "reports" || !!fromReport || !!searchTrip?.reports;
  useEffect(() => {
    if (!reportsShown) setReportOpen(undefined);
  }, [reportsShown]);
  const backToReport = () => {
    // Keep handling Back while editing so the webview can't navigate away from the draft.
    if (planningEditor) return;
    setFromReport(null);
    setPage("reports");
  };
  useBack(childOfReport ? backToReport : null);
  const layout = useSidebarLayout();
  // A computer's page header: slots for a page's own controls (HeaderSlot), after the title and
  // beside undo and redo.
  const [headerSlot, setHeaderSlot] = useState<HTMLElement | null>(null);
  const [headerActions, setHeaderActions] = useState<HTMLElement | null>(null);
  const headerSlots = useMemo(() => ({ title: headerSlot, actions: headerActions }), [headerSlot, headerActions]);
  const [theme, setTheme] = useTheme();
  // A change whose review was declined (EditReview.tsx) saved nothing, and isn't an error to show:
  // its own message says so and offers Try again.
  const fail = (e: unknown, prefix = "") => { if (!(e instanceof ReviewDeclined)) toast({ message: prefix + errorText(e), tone: "error" }); };
  useNotSavedMessage(model.notSaved, model.tryAgain);
  const [assistantOpen, setAssistantOpen] = useState(() => {
    try {
      return localStorage.getItem("lb:assistant:open") === "1";
    } catch {
      return false;
    }
  });
  const [assistantRequest, setAssistantRequest] = useState<AssistantRequest | null>(null);
  // The user opened the panel themselves (rather than it being open from last time): the
  // keyboard goes to its message field, and back to its button when it closes.
  const [assistantByUser, setAssistantByUser] = useState(false);
  const assistantToggle = useRef<HTMLButtonElement>(null);
  const assistantWasOpen = useRef(assistantOpen);
  useEffect(() => {
    // Only when closing left the keyboard nowhere: it was in the panel.
    if (assistantWasOpen.current && !assistantOpen && (!document.activeElement || document.activeElement === document.body)) assistantToggle.current?.focus();
    assistantWasOpen.current = assistantOpen;
  }, [assistantOpen]);
  /** The one category selected on the Budget page, which a message to the assistant says is in view. */
  const [selectedCategory, setSelectedCategory] = useState<string | null>(null);
  /** Budget's view and selection as it last showed them: what search's Back brings back. */
  const budgetState = useRef<BudgetPageState | null>(null);
  const [highlight, setHighlight] = useState<Card["highlight"] | null>(null);
  /** The categories a card's "Show in the budget" went to, marked on the Budget page in that month until it's left. */
  const [shown, setShown] = useState<{ month: string; categories: string[] } | null>(null);
  const [settingsTab, setSettingsTab] = useState<{ tab: SettingsTab; key: number; sharingId?: string } | null>(null);
  const openSettings = (tab: SettingsTab, sharingId?: string) => {
    setSettingsTab({ tab, key: Date.now(), sharingId });
    setPage("settings");
  };
  /** The tour points at Budget's controls, so it starts there. */
  // Never so wide that the page between it and the sidebar has no room left.
  const assistantWidth = useAssistantWidth(layout.width);
  // The assistant's changes applied in this window, each with the number of its edit. The history
  // moving that edit to undone says the window's Undo took the change back, and back to done that
  // its Redo made it again: the card is marked to match, whichever button or key did it. A card's
  // own Undo shows only while its edit is the latest.
  const appliedCards = useRef<{ threadId: string; id: string; edit: number; undone: boolean }[]>([]);
  const budgetNow = useRef(budget);
  budgetNow.current = budget;
  const latestEdit = model.edits.done.at(-1);
  useEffect(() => {
    for (const card of appliedCards.current) {
      if (!(card.undone ? model.edits.done : model.edits.undone).includes(card.edit)) continue;
      card.undone = !card.undone;
      // The panel hears of it from the mark itself. A card that can't take the step (its
      // conversation was deleted, it was set aside since) stays as it is.
      void assistant.mark(card.threadId, card.id, card.undone ? "undone" : "applied").catch(() => {});
    }
  }, [model.edits]);
  const showAssistant = (open: boolean) => {
    setAssistantOpen(open);
    if (open) setAssistantByUser(true);
    try {
      localStorage.setItem("lb:assistant:open", open ? "1" : "0");
    } catch {
      /* not remembered */
    }
    if (!open) {
      setHighlight(null);
      setShown(null);
    }
  };
  // The marks a card's "Show in the budget" left go when the page or the month it showed is left.
  useEffect(() => {
    if (shown && (page !== "budget" || month !== shown.month)) setShown(null);
  }, [page, month, shown]);
  /** Opens the assistant, optionally with a question, a selection or files ready to send. */
  const ask = (request: Omit<AssistantRequest, "key"> = {}) => {
    showAssistant(true);
    setAssistantRequest({ ...request, key: Date.now() });
  };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "j") {
        e.preventDefault();
        setAssistantByUser(true);
        setAssistantOpen((open) => {
          try {
            localStorage.setItem("lb:assistant:open", open ? "0" : "1");
          } catch {
            /* not remembered */
          }
          if (open) setHighlight(null);
          return !open;
        });
      }
    };
    // A file dropped anywhere else in the window goes to the assistant.
    const over = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
    };
    const drop = (e: DragEvent) => {
      if (e.defaultPrevented || !e.dataTransfer?.files.length) return;
      e.preventDefault();
      ask({ files: [...e.dataTransfer.files] });
    };
    window.addEventListener("keydown", key);
    window.addEventListener("dragover", over);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("dragover", over);
      window.removeEventListener("drop", drop);
    };
  }, []);
  const close = () => setDialog(null);
  const editCategory = useCallback((category: Category) => setDialog({ type: "category", category }), []);
  const balances = useMemo(() => new Map((summary?.accounts ?? []).map((a) => [a.id, a])), [summary?.accounts]);
  // The accounts as the engine reads them: where a purchase or a bank's file starts, which have loans.
  const accountView = useAccountView(budget);
  const registerView = useAccountView(budget, { scope: accountId !== "all" ? accountId : undefined });
  // This month's available amounts, shown beside categories when picking one.
  const available = useMemo(
    () => new Map((summary?.categories ?? []).map((c) => [c.id, c.available])),
    [summary?.categories],
  );
  // Real group names only: "Hidden categories" is a display group, never a category's group.
  const groups = useMemo(() => (budget ? groupNames(budget) : []), [budget?.categories, budget?.groupOrder]);
  // A first launch's empty budget starts in the system's currency and formats, not the built-in
  // ones: once per budget, with no Undo (nobody made it by hand), so the first Undo isn't of it.
  const localized = useRef(new Set<string>());
  useEffect(() => {
    if (!budget || !model.ready || !isUntouched(budget) || localized.current.has(budgetId)) return;
    localized.current.add(budgetId);
    model.settle((d) => void Object.assign(d, localeDefaults()));
  }, [budget, model.ready]);
  // A different budget starts on the start page (Settings › General).
  useEffect(() => {
    setPage(startPage());
    setImporting(null);
    setFromReport(null);
    setAccountId("all");
    setRegisterFilter(undefined);
    setMonth(today().slice(0, 7));
  }, [budgetId]);
  // Loans live on their accounts now; the old Loan planner page opens the first loan's register
  // (one with details first), else the budget.
  useEffect(() => {
    if (page !== "loans" || !budget || !accountView) return;
    const open = budget.accounts.filter((a) => !a.archived);
    const loan =
      open.find((a) => loanTerms(budget, a.id)) ?? open.find((a) => accountIn(accountView, a.id)?.loanCapable);
    setRegisterFilter(undefined);
    if (loan) setAccountId(loan.id);
    setPage(loan ? "transactions" : "budget");
  }, [page, budget, accountView]);

  const confirm = (title: string, text: string, label: string, action: () => void | Promise<void>) =>
    setDialog({ type: "confirm", title, text, label, action });
  // Brief 01: what an account's close, reopen or type change touches beyond the account, asked
  // over whatever is open (the account form stays open beneath it). Resolves whether to go ahead.
  const [impactQuestion, setImpactQuestion] = useState<{ title: string; lines: string[]; label: string; answer: (go: boolean) => void } | null>(null);
  const askImpact = (title: string, lines: string[], label: string) =>
    new Promise<boolean>((resolve) => setImpactQuestion({ title, lines, label, answer: (go) => { setImpactQuestion(null); resolve(go); } }));
  /** Whether to go ahead with an account edit that closes, reopens or retypes it: said first when
   * it touches anything beyond the account (accounts.rs `update_impact`), at once otherwise. */
  const accountImpactAllows = async (b: Budget, change: AccountUpdateRequest, name: string) => {
    if (change.archived === undefined && change.accountType === undefined) return true;
    const lines = impactLines(await api.accountUpdatePreview(b, change), b);
    if (!lines.length) return true;
    const [title, label] = change.archived === true
      ? [t("Close {account}?", { account: name }), t("Close account")]
      : change.archived === false
        ? [t("Reopen {account}?", { account: name }), t("Reopen account")]
        : [t("Change the type of {account}?", { account: name }), t("Change type")];
    return askImpact(title, lines, label);
  };
  /** Closes or reopens an account as one change, once what it touches is said. Whether it did. */
  const setAccountArchived = async (account: Account, archived: boolean) => {
    const change = { id: account.id, archived };
    try {
      if (!budgetNow.current || !(await accountImpactAllows(budgetNow.current, change, account.name))) return false;
      await model.transform([step("accountUpdate", change)]);
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  };
  const exportDraft = async (value: Budget | null = budget, recovery = false) => {
    if (!value) return;
    try {
      const path = recovery ? await api.exportRecoveryDraft(value) : await api.export(value);
      if (!path) return;
      toast({
        message: recovery ? t("Recovery draft exported.") : t("Full backup exported."),
        action: { label: t("Show in folder"), onClick: () => void api.reveal(path).catch(fail) },
      });
    } catch (e) {
      fail(e);
    }
  };
  const exportAccount = (account: Account) => {
    if (!budget) return;
    void api
      .exportTransactions(budget, account.id, null)
      .then((path) => {
        if (path)
          toast({
            message: t("Exported {account}.", { account: account.name }),
            action: { label: t("Show in folder"), onClick: () => void api.reveal(path).catch(fail) },
          });
      })
      .catch((e) => fail(e));
  };
  const reload = () => {
    if (model.dirty())
      confirm(
        t("Reload from disk?"),
        t("This replaces your unsaved changes with the saved budget. Export them first if you want to keep both."),
        t("Discard changes & reload"),
        model.fetchDatabase,
      );
    else void model.fetchDatabase();
  };
  // Saves the budget (and makes the on-close backup) before the installer replaces the app.
  const installUpdate = (automatic = false) => {
    if (plans.size) {
      if (!automatic) fail(new Error(t("Changes not applied yet")));
      return;
    }
    if (importing?.file || importing?.session || assistantWorking.current || hasUnsent(budgetId)) {
      if (!automatic) fail(new Error(t("Finish your import or assistant work before installing an update.")));
      return;
    }
    void updates
      .install(model.installUpdate, automatic)
      .catch((e) => fail(e, t("Couldn't install the update: ")));
  };
  // Unless Settings › General says not to, a downloaded update installs by itself: a Store one
  // when the window closes, after the budget is saved,
  const [autoUpdate] = usePref("autoUpdate");
  const { channel: updateChannel, installOnExit } = updates;
  const automaticUpdate = autoUpdate && updates.automatic;
  useEffect(() => {
    model.setExitTask(!plans.size && automaticUpdate && updateChannel === "microsoftStore" ? installOnExit : null);
  });
  // or any once UrBudget has sat unused in the background with nothing to lose: no unsaved
  // change, no dialog or form open, no import under way (on its page or not) and nothing unsent
  // in the assistant (its panel open or not), none of which a restart keeps.
  useAutomaticUpdate(
    automaticUpdate,
    () =>
      !model.operation &&
      !model.dirty() &&
      !cloud.syncing &&
      !dialog &&
      !planningEditor &&
      !plans.size &&
      !(importing?.file || importing?.session) &&
      !assistantWorking.current &&
      !hasUnsent(budgetId) &&
      !document.querySelector('[aria-modal="true"]') &&
      !document.activeElement?.matches("input, textarea, select, [contenteditable]"),
    () => installUpdate(true),
    updateChannel === "microsoftStore",
  );
  useUpdatedNotice((version) => toast({ message: t("UrBudget was updated to version {version}.", { version }) }));
  const switchBudget = (id: string) =>
    model.switchBudget(id).catch((e) => {
      fail(e, t("Couldn't open that budget: "));
      throw e;
    });
  // The guide's buttons that open the app's own dialogs and pages (guideState.ts).
  const guideActions: GuideActions = {
    categorize: () => {
      setAccountId("all");
      setRegisterFilter({ needsCategoryOn: today() });
      setPage("transactions");
      categorizing.current = true;
    },
    reconcile: (id) => {
      const account = budget?.accounts.find((a) => a.id === id);
      // Kept while the month's totals are worked out: the form shows once they're in (below).
      if (account) setDialog({ type: "reconcile", account });
    },
    add: () => setDialog({ type: "transaction", isNew: true, guided: true }),
    import: () => {
      // A bank's file goes into an account the money is spent from: the first budget account, Cash then Credit.
      const account = accountView?.purchaseDefault;
      if (account) openImport({ account });
      else openSettings("import");
    },
    addAccount: () => setDialog({ type: "account", guided: true }),
    openBudget: switchBudget,
    budgetId,
  };
  // A check-in step's Reconcile or Add a transaction: back to the check-in when its dialog closes,
  // saved or not (checkinReturn).
  const shownDialog = useRef<string | undefined>(undefined);
  useEffect(() => {
    const was = shownDialog.current;
    shownDialog.current = dialog?.type;
    if ((was === "reconcile" || was === "transaction") && dialog?.type !== was) checkinReturn.done();
  }, [dialog?.type]);
  // Its Categorize: back once nothing needs a category, or on leaving the list of what does.
  const categorizing = useRef(false);
  // The one Needs-a-category set (needsCategory.ts); while it isn't known yet, nothing is done.
  const waiting = useNeedsCategory(budget)?.count;
  useEffect(() => {
    if (!categorizing.current || (page === "transactions" && accountId === "all" && (waiting ?? 1) > 0)) return;
    categorizing.current = false;
    checkinReturn.done();
  }, [page, accountId, waiting]);
  // Learn is a page: the guide's way to it, at the glossary when a word asked for it.
  const [learnFocus, setLearnFocus] = useState({ n: 0, glossary: false });
  const toLearnPage = useCallback((glossary: boolean) => {
    setLearnFocus((now) => ({ n: now.n + 1, glossary }));
    setPage("learn");
  }, []);
  // Accounts live in the sidebar, on every page: their tour stays where it is.
  const toGuidePage = useCallback((guide: PageTour) => {
    if (guide !== "accounts") setPage(guide);
  }, []);
  const practiceId = usePracticeId();
  const loadImport = async (file: File) => {
    try {
      const raw = JSON.parse(await file.text());
      const imported = raw.data?.plan || raw.data?.budget ? await api.importYnab(raw) : (raw as Budget);
      await api.validate(imported);
      confirm(
        t("Restore from this backup?"),
        t("Replace “{current}” with “{backup}” ({accounts}, {transactions})? A backup of the current budget is made first.", {
          current: String(budget?.name),
          backup: imported.name,
          accounts: tn(imported.accounts.length, "{count} account", "{count} accounts"),
          transactions: tn(imported.transactions.length, "{count} transaction", "{count} transactions"),
        }),
        t("Back up & restore"),
        () => model.restoreBackup(imported),
      );
    } catch (e) {
      fail(e, t("Couldn't read that file: "));
    }
  };

  /** Puts one of the budget's own backups back in its place, once confirmed; its Undo is offered after. */
  const restoreOwnBackup = (backup: Backup) =>
    confirm(
      t("Restore from this backup?"),
      t("This replaces the open budget with the backup from {arg1}. The current budget is backed up before replacement. A newer change will stop this restore for review.", { arg1: backupTitle(backup) }),
      t("Back up & restore"),
      async () => {
        await model.restoreBackup(backup.path);
        toast({ message: t("Backup restored"), action: { label: t("Undo"), onClick: model.undo } });
      },
    );

  // The walkthrough is the window's whole page: before a budget exists, while the one it made
  // opens, and on an open budget. Its one filled button is the only one on screen.
  if (model.ready && setup && (setup.mode === "draft" || budget || model.operation)) {
    if (budget) configureFormat(budget);
    return (
      <div className="empty-library-page setup-page">
        {customTitleBar && <div className="empty-library-titlebar"><TitleBar /></div>}
        <div className="setup-scroll">
          <SetupWalkthrough
            session={setup}
            onSession={setSetup}
            budget={budget}
            budgetId={budgetId}
            summary={currentSummary}
            month={model.calculationMonth ?? today().slice(0, 7)}
            edit={edit}
            transform={model.transform}
            openBudget={switchBudget}
            // It ends on Budget, where its card or its arrival line is.
            close={() => {
              setSetup(null);
              setPage("budget");
            }}
          />
        </div>
      </div>
    );
  }
  const syncSettings = <SyncSettings cloud={cloud} budgetId="" isClean={() => true} manageBudgets={() => setDialog({ type: "manageBudgets" })} openBudget={switchBudget} />;
  // Search without a budget (Request 57): the library, setup and guidance only.
  const searchCapabilities = desktopCapabilities({
    cloud: desktop, billing: desktop && !!cloud.status?.email, updates: desktop, assistant: desktop, bankSync: desktop, ibkr: desktop,
  });
  const searchNames: Names = {
    category: (id) => budget?.categories.find((c) => c.id === id)?.name,
    subcategory: (categoryId, id) => (budget ? childPath(budget, categoryId, id) : undefined),
    account: (id) => budget?.accounts.find((a) => a.id === id)?.name,
    crumb: (key) => HANDLERS[key]?.breadcrumb?.map((b) => t(b)).join(" › "),
  };
  const searchProps = (branch: SearchBranch, nav: SearchNav, origin: () => unknown, restore: (o: unknown) => void, location: string) => ({
    branch, nav, budget, budgetId, token: metadata?.token ?? "", practice: !!practiceId && budgetId === practiceId,
    profile: viewsProfile ?? "local", views: budgetId && viewsProfile ? { profile: viewsProfile, budget: budgetId } : null,
    page, accountId, categoryId: page === "budget" ? (selectedCategory ?? undefined) : undefined, month, today: searchDay,
    capabilities: searchCapabilities, guard: searchGuard, location, origin, restore,
    onTrip: (active: boolean) => setSearchTrip(active ? { reports: page === "reports" } : null), names: searchNames,
  });
  const searchGuard = () => {
    if (planningEditor || (dialog && ["account", "category", "transaction", "reconcile", "payment", "loanPayment", "planner"].includes(dialog.type)))
      return t("Save or cancel the edit first, then search.");
    if (dialog?.type === "confirm" || model.reviewing) return t("Answer the question on screen first, then search.");
    if (document.querySelector(".guide-tour")) return t("Finish or close the tour first, then search.");
    if (document.querySelector(".bulk-bar") || document.querySelectorAll(".budget-row.selected").length > 1) return t("Clear the selection first, then search.");
    if ([...document.querySelectorAll(".modal, [aria-modal='true']")].some((m) => !m.closest("[hidden]"))) return t("Close the open dialog first, then search.");
    return null;
  };
  /** Where there's no sidebar: the launcher in the macOS title bar, else a row of its own at the top. */
  const searchTopRow = (bar: ReactNode) => (
    <>
      {customTitleBar && <div className="empty-library-titlebar"><TitleBar>{os === "macos" && <SearchLauncher variant="top" />}</TitleBar></div>}
      {!(customTitleBar && os === "macos") && <div className="search-top-row">{bar}<SearchLauncher variant="top" /></div>}
    </>
  );
  const libraryNav: SearchNav = {
    hasBudget: false,
    page: () => {},
    budget: () => {},
    register: () => {},
    settings: () => {},
    report: () => {},
    dialog: (d) => {
      if (d.kind === "newBudget") setDialog({ type: "newBudget" });
      else if (d.kind === "manageBudgets") setDialog({ type: "manageBudgets" });
    },
    learnPage: () => openLesson(),
    importFile: () => {},
    assistant: () => {},
    accounts: () => [],
    savedView: () => false,
    attention: () => false,
    helpPage: () => "budget",
  };
  if (model.ready && !budget) return (
    <SearchHost {...searchProps(cloud.status?.library?.firstRun ? "firstRun" : "library", libraryNav, () => null, () => {}, `library|${dialog?.type ?? ""}`)}>
    <div className="empty-library-page">
      {searchTopRow(null)}
      {cloud.status?.library?.firstRun ? <FirstRunWelcome openBudget={switchBudget} onSetup={() => setSetup({ mode: "draft" })} sync={syncSettings} /> : <><div className="settings-page">
      <h1>{t("Budget library")}</h1>
      <p>{t("Create a budget or open one from your account library.")}</p>
      <button className="primary" onClick={() => setDialog({ type: "newBudget" })}>{t("New budget")}</button>{" "}
      <button className="secondary" onClick={() => setDialog({ type: "manageBudgets" })}>{t("Budgets")}</button>
      </div>
      <div className="settings-page">{syncSettings}</div></>}
      {dialog?.type === "newBudget" && <NewBudgetDialog close={close} open={switchBudget} />}
      {dialog?.type === "manageBudgets" && <ManageBudgetsDialog close={close} open={switchBudget} changed={model.refreshDatabase} onNew={() => setDialog({ type: "newBudget" })} />}
      <GuideHost toPage={() => {}} />
    </div>
    </SearchHost>
  );
  if (!budget || !summary)
    return (
      <div className="loading-screen">
        {customTitleBar && (
          <div className="loading-titlebar">
            <TitleBar />
          </div>
        )}
        <h1>UrBudget</h1>
        <p>{model.calculationError ? t("Could not calculate {month}: {error}", { month: monthName(month), error: model.calculationError }) : model.error || (budget ? t("Updating {month} totals…", { month: monthName(month) }) : t("Opening your budget…"))}</p>
        {model.calculationError ? (
          <button className="primary" onClick={model.retryCalculation}>{t("Retry calculation")}</button>
        ) : model.error ? (
          <button className="primary" onClick={() => location.reload()}>
            {t("Try again")}
          </button>
        ) : (
          <SlowSpinner size={24} />
        )}
        <PrivacyPrompt />
        {budget && model.calculationError && <CalculationRecovery
          month={month} currentMonth={model.calculationMonth ?? today().slice(0, 7)} changeMonth={setMonth}
          model={model} exportDraft={() => exportDraft(budget, true)} openBudget={switchBudget} closeEditor={close}
        />}
      </div>
    );
  const formatKey = configureFormat(budget);
  const currentAccount = budget.accounts.find((a) => a.id === accountId);
  const navigateAccount = (account: string) => {
    setFromReport(null);
    setAccountId(account);
    setPage("transactions");
    setRegisterFilter(undefined);
  };
  /** Opens an account's page, or with a filter the register, as a child of the report open now. */
  const openFromReport = (account: string, back: string, filter?: RegisterFilter) => {
    setFromReport({ accountId: account, back, budget });
    setAccountId(account);
    setRegisterFilter(filter);
    setPage("transactions");
  };
  const thisMonth = model.calculationMonth ?? today().slice(0, 7);
  // An edit made while the month's totals are worked out again (an amount typed just after the
  // last) goes in: it changes the draft, which the engine works the totals out from, not the
  // figures on screen. Only a slow recalculation makes the page inert (above).
  const editCalculated: typeof edit = (...args) => {
    if (writeBlocked.current) { toast({message: t("You can view this budget, but not change it. Its owner can make you an editor.")}); return; }
    edit(...args);
  };
  const transformCalculated: typeof model.transform = (work) => writeBlocked.current
    ? Promise.reject(new Error(t("You can view this budget, but not change it. Its owner can make you an editor."))) : currentSummary
    ? model.transform(work) : Promise.reject(new Error(t("Wait for the budget calculation to finish before changing these amounts.")));
  // A loan's actions, from its register, its payment category and its account menus. Without
  // details saved, each opens the account form at them.
  // A press while the month's totals are worked out is never lost (V-record-wait): the payment
  // form opens at once, busy until they're in (below); the planner, which decides from them, waits.
  const loanActions: LoanActions = {
    record: (a) => setDialog(loanTerms(budget, a.id) ? { type: "loanPayment", account: a } : { type: "account", account: a, focusLoan: true }),
    plan: (a) => {
      if (!currentSummary) return setDialog({ type: "loanWaiting", account: a, action: "plan" });
      // Nothing to plan without details, or once it's paid off.
      const owed = -(balances.get(a.id)?.balance ?? a.openingBalance);
      if (!loanTerms(budget, a.id) || owed <= 0) return setDialog({ type: "account", account: a, focusLoan: true });
      if (page !== "transactions" || accountId !== a.id) navigateAccount(a.id);
      setDialog({ type: "planner", account: a });
    },
    details: (a) => setDialog({ type: "account", account: a, focusLoan: true }),
    // Brief 06: the plan, typed loan writes with brief 01's review, the comparison and the
    // payment-lines review.
    setup: (a) => {
      if (!currentSummary) return setDialog({ type: "loanWaiting", account: a, action: "setup" });
      const owed = -(balances.get(a.id)?.balance ?? a.openingBalance);
      if (!loanTerms(budget, a.id) || owed <= 0) return setDialog({ type: "account", account: a, focusLoan: true });
      setDialog({ type: "planner", account: a, initial: "plan" });
    },
    change: async (method, params, done) => {
      await transformCalculated([step(method, params)]);
      toast({ message: done, action: { label: t("Undo"), onClick: model.undo } });
    },
    compare: () => setDialog({ type: "loanCompare" }),
    reshape: (transactionId, loanAccountId) => setDialog({ type: "loanReshape", transactionId, loanAccountId }),
    statement: (transactionId, loanAccountId) => setDialog({ type: "loanStatement", transactionId, loanAccountId }),
    writes: async (writes, done) => {
      await transformCalculated(writes.map((w) => step(w.method, w.params)));
      toast({ message: done, action: { label: t("Undo"), onClick: model.undo } });
    },
    removeEstimate: (transactionId, loanAccountId) => setDialog({ type: "loanEstimate", transactionId, loanAccountId }),
    skipOccurrence: async (scheduleId, scheduledDate) => {
      await transformCalculated([schedulesStep(scheduledDate, scheduleId, true)]);
      toast({ message: t("Skipped the scheduled transfer due {date}.", { date: formatDate(scheduledDate) }), action: { label: t("Undo"), onClick: model.undo } });
    },
  };
  // Where search's results go (Request 57, search/routes.ts): pages, dialogs and controls, never a change.
  const searchNav: SearchNav = {
    hasBudget: true,
    page: (next) => leaveTarget(() => setPage(next)),
    budget: ({ month: m, action }) => {
      const go = () => {
        if (m) setMonth(m);
        setPage("budget");
        if (action) requestBudgetAction(action);
      };
      if (m && m !== month) leaveTarget(go);
      else go();
    },
    register: (account, filter) => leaveTarget(() => {
      setAccountId(account);
      setRegisterFilter(filter);
      setPage("transactions");
    }),
    settings: (tab) => leaveTarget(() => openSettings(tab)),
    report: (open) => leaveTarget(() => {
      setReportOpen({ ...open, key: Date.now() });
      setPage("reports");
    }),
    dialog: (d) => {
      const account = "accountId" in d && d.accountId ? budget.accounts.find((a) => a.id === d.accountId) : undefined;
      if (d.kind === "account") setDialog(account ? { type: "account", account, focusLoan: d.loan, focusNote: d.note } : { type: "account" });
      else if (d.kind === "transaction") setDialog({ type: "transaction", isNew: true, prefill: d });
      else if (d.kind === "reconcile" && account) setDialog({ type: "reconcile", account });
      else if (d.kind === "payment" && account) setDialog({ type: "payment", account });
      else if (d.kind === "loan" && account) {
        if (!supportsPlans(budget)) loanActions.details(account);
        else if (d.action === "record") loanActions.record(account);
        else if (d.action === "setup") (loanActions.setup ?? loanActions.plan)(account);
        else if (d.action === "plan") loanActions.plan(account);
        else loanActions.details(account);
      } else if (d.kind === "loanCompare") setDialog({ type: "loanCompare" });
      else if (d.kind === "newBudget") setDialog({ type: "newBudget" });
      else if (d.kind === "manageBudgets") setDialog({ type: "manageBudgets" });
      else if (d.kind === "bankSync") setDialog({ type: "bankSync" });
    },
    learnPage: (anchor) => toLearnPage(!!anchor?.startsWith("term:")),
    importFile: (account) => {
      const target = account ?? accountView?.purchaseDefault;
      if (target) openImport({ account: target });
      else openSettings("import");
    },
    assistant: (settings) => (settings ? openSettings("assistant") : showAssistant(true)),
    accounts: (need) =>
      budget.accounts
        .filter((a) => !a.archived)
        .filter((a) =>
          need === "loan" ? !!accountIn(accountView, a.id)?.loanCapable
          : need === "card" ? a.kind === "credit"
          : need === "budget" ? a.kind !== "tracking"
          : need === "investment" ? holdingAccounts(budget).some((h) => h.id === a.id)
          : true,
        )
        .map((a) => ({ id: a.id, name: a.name })),
    savedView: (viewId, repair) => {
      const views = budgetId && viewsProfile ? loadViews({ profile: viewsProfile, budget: budgetId }) : [];
      const view = views.find((v) => v.id === viewId);
      if (!view) return false;
      const account = view.account && budget.accounts.some((a) => a.id === view.account) ? view.account : "all";
      setAccountId(account);
      // A view with a problem opens its register, where the saved views button offers the repair.
      setRegisterFilter(repair || problemsOf(view, budget).length ? undefined : { view: { id: view.id, state: stateOf(view, budget) } });
      setPage("transactions");
      return true;
    },
    attention: (key, handle) => {
      if (key === "imports.review" && handle === "import" && importing) return void setPage("import"), true;
      if (key === "savedViews.repair" && handle === "saved-views") return void setPage("transactions"), true;
      return false;
    },
    helpPage: () => (page === "transactions" ? "transactions" : page === "reports" ? "reports" : "budget"),
  };
  // Budget's own view and selection come back with it, as the register's filters do.
  const searchOrigin = () => ({ page, accountId, registerFilter, month, fromReport, budget: page === "budget" ? budgetState.current : null });
  const searchRestore = (o: unknown) => {
    const at = o as ReturnType<typeof searchOrigin> | null;
    if (!at) return;
    setMonth(at.month);
    setAccountId(at.accountId);
    setRegisterFilter(at.registerFilter);
    setFromReport(at.fromReport);
    setPage(at.page);
    if (at.page === "budget" && at.budget) requestBudgetAction({ kind: "restore", state: at.budget });
  };
  const searchLocation = `${page}|${accountId}|${month}|${filterKey(registerFilter)}|${settingsTab?.key ?? ""}`;
  // An investment account's header syncs it and opens where its connection is set up.
  const investmentActions: InvestmentActions = { transform: model.transform, saved: model.saved, settings: () => openSettings("import"), ask: (request) => ask(request) };
  const dialogLoan = dialog && (dialog.type === "planner" || dialog.type === "loanPayment") ? loanTerms(budget, dialog.account.id) : undefined;

  /** The import in progress, when it's the one a card's fixes are for. */
  const importFor = (p: Proposal) =>
    p.fixes && importing?.session && importing.content !== undefined && p.fixes.scope.session === importing.session.scope.session ? importing : null;
  /**
   * Fixes the assistant proposed for the import in progress: applied there, where each still
   * fits. The card says what became of them: applied when any took, with a note naming the ones
   * that didn't; left waiting, with the same note, when none did.
   */
  const applyFix = async (threadId: string, p: Proposal): Promise<Proposal> => {
    const fixes = p.fixes;
    const open = importing?.session && importing.content !== undefined ? importing : null;
    if (!fixes || !open?.session || open.content === undefined) throw new Error(t("Open the import these fixes are for."));
    if (fixes.scope.session !== open.session.scope.session) throw new Error(t("These fixes are for another import."));
    // Made on the import as it is when they land: a change of the user's meanwhile stays.
    const applied = await applyToLatest(
      () => importingNow.current?.session,
      (base) => api.bankApplyFixes(budget!, open.account, open.content!, base, fixes),
    );
    if (!applied) throw new Error(t("These fixes are for another import."));
    const lines = applied.results.filter((r) => r.applied && r.line).map((r) => r.line!);
    setImporting((was) =>
      was?.session === applied.base
        ? { ...was, session: applied.session, view: "editor", assisted: [...new Set([...(was.assisted ?? []), ...lines])] }
        : was,
    );
    setPage("import");
    const done = applied.results.filter((r) => r.applied).length;
    // Which didn't take is the card's to say, where it stays to be read: not a toast's.
    const note = fixesNote(p.card.rows, fixes, applied.results);
    if (note) return assistant.mark(threadId, p.id, done ? "applied" : p.status, note);
    toast({ message: done === 1 ? t("Applied the fix to the import.") : tn(done, "Applied {count} fix to the import.", "Applied {count} fixes to the import.") });
    return assistant.mark(threadId, p.id, "applied");
  };
  /**
   * Applies an assistant proposal as one undoable change, its card marked applied with it (the
   * runtime's `assistant_apply_commit`), so one that couldn't be made stays as it was. When the
   * budget moved past the card, the card comes back changed instead, and says why.
   */
  const applyProposal = async (threadId: string, p: Proposal): Promise<Proposal> => {
    if (p.kind === "fix") return applyFix(threadId, p);
    if (!currentSummary) throw new Error(t("Wait for the budget calculation to finish before applying these changes."));
    let reply: Awaited<ReturnType<typeof assistant.apply>>;
    try {
      reply = await assistant.apply(model.saved, threadId, p.id);
    } catch (e) {
      // Its review was declined (EditReview.tsx): nothing was saved, and the card stays to apply later.
      if (e instanceof ReviewDeclined) return p;
      throw e;
    }
    const marked = reply.proposal;
    const edit = model.lastEdit();
    if (!reply.patch || edit === null) return marked;
    const card = { threadId, id: p.id, edit, undone: false };
    // As many as the window's Undo goes back.
    appliedCards.current = [...appliedCards.current.filter((c) => c.id !== p.id), card].slice(-30);
    toast({
      message: t("Applied: {proposal}", { proposal: p.title }),
      // As the card's Undo: only while its change is still the budget's latest.
      action: { label: t("Undo"), onClick: () => void undoProposal(threadId, p).catch(fail) },
    });
    return marked;
  };
  /**
   * Takes an applied proposal's change back with the window's Undo, and marks the card undone
   * only when that ran: not when another change has been made since (Undo would take that one
   * back), nor while something is being saved.
   */
  const undoProposal = async (threadId: string, p: Proposal): Promise<Proposal> => {
    const card = appliedCards.current.find((c) => c.id === p.id && c.threadId === threadId && !c.undone);
    if (!card || card.edit !== model.lastEdit()) throw new Error(t("Not undone: the budget has changed since it was applied."));
    // One that could change a protected reconciled entry is reviewed first; marked once it's saved.
    const undone = await model.travelNow();
    // Declined at its review: the change stays, and so does the card.
    if (undone === "declined") return p;
    if (undone === "busy") throw new Error(t("Finish the current operation or recovery first."));
    if (undone === "failed") throw new Error(t("Not undone: the budget has changed since it was applied."));
    card.undone = true;
    return assistant.mark(threadId, p.id, "undone");
  };
  /** Opens the assistant with an import's uncategorized transactions attached and a request ready to send. */
  const categorize = (uncategorized: Uncategorized) =>
    ask({ text: categorizeText(uncategorized), selected: uncategorized.ids.slice(0, ATTACH_LIMIT) });
  const reviewImport = async (threadId: string, p: Proposal) => {
    // Already open: it's shown as it was left, not started over.
    if (importing?.proposal?.threadId === threadId && importing.proposal.id === p.id) return setPage("import");
    const open = async () => {
      const file = await assistant.importFile(threadId, p.id);
      const account = budget.accounts.find((a) => a.id === file.account);
      if (!account) throw new Error(t("That account no longer exists."));
      openImport({ account: account.id, file: new File([file.csv], file.name, { type: "text/csv" }), proposal: { threadId, id: p.id } });
    };
    // Reviewing this file takes the place of an import in progress. One with fixes made to its
    // lines, or choices made in its review, isn't replaced without asking.
    const changed = !!importing?.session && (importing.session.revision > 0 || Object.keys(importing.choices?.picked ?? {}).length > 0);
    if (changed)
      confirm(
        t("Replace the import in progress?"),
        t("The import into {account} has changes that haven't been imported yet. Reviewing this file takes its place, and those changes are lost.", {
          account: budget.accounts.find((a) => a.id === importing?.account)?.name ?? "",
        }),
        t("Review import"),
        open,
      );
    else await open().catch(fail);
  };
  /**
   * Goes to what an assistant's card names: a page of the window; its transactions in the
   * register (the account they are all in, or all accounts), selected, with the first in view;
   * otherwise the Budget page in its month, with its categories marked.
   */
  const showInBudget = (named: Card["highlight"]) => {
    // A page the assistant points to. The window shows accounts, loans and what's scheduled in
    // the register, bank and broker connections in Settings, the budget library in its dialog, and
    // the months ahead in the Budget page's calendar; the rest have pages of their own.
    const account = named.account && budget.accounts.some((a) => a.id === named.account) ? named.account : undefined;
    const place = named.page;
    if (place === "plan") {
      setPage("budget");
      requestBudgetAction({ kind: "calendar" });
      return;
    }
    if (place === "library") return setDialog({ type: "manageBudgets" });
    if (place === "sync") return openSettings("sync");
    if (place === "learn") return toLearnPage(false);
    if (place === "reports" || place === "payees" || place === "settings" || place === "investments" || place === "bankConnections") {
      setPage(place === "reports" || place === "payees" ? place : "settings");
      return;
    }
    if (place === "accounts" || place === "loans" || place === "scheduled" || place === "bankMessages" || (place === "transactions" && !named.transactions.length)) {
      setAccountId(account ?? "all");
      setRegisterFilter(undefined);
      setPage("transactions");
      return;
    }
    if (named.transactions.length) {
      const wanted = new Set(named.transactions);
      const accounts = new Set(budget.transactions.filter((tx) => wanted.has(tx.id)).map((tx) => tx.accountId));
      setAccountId(accounts.size === 1 ? [...accounts][0] : "all");
      setRegisterFilter({ select: named.transactions });
      setPage("transactions");
    } else if (named.categories.length || place) {
      // The Budget page, for a page this version doesn't know too.
      const at = named.month ?? month;
      const go = () => {
        setMonth(at);
        setPage("budget");
        if (plannerOpen) requestBudgetAction({ kind: "table" });
        if (!named.categories.length) return;
        setShown({ month: at, categories: named.categories });
        // Once the page is there, the first of them is brought into view.
        const first = named.categories[0];
        setTimeout(() => [...document.querySelectorAll<HTMLElement>("[data-category]")].find((row) => row.dataset.category === first)?.scrollIntoView?.({ block: "nearest" }));
      };
      if (at !== month) leaveTarget(go);
      else go();
    }
  };
  const highlightStyle = (() => {
    if (!assistantOpen || (!highlight && !shown)) return "";
    const esc = (v: string) => (typeof CSS !== "undefined" && CSS.escape ? CSS.escape(v) : v.replace(/["\\]/g, "\\$&"));
    // What the latest waiting card would change, and what a card's "Show in the budget" went to.
    const categories =
      page === "budget"
        ? [...(highlight && (!highlight.month || highlight.month === month) ? highlight.categories : []), ...(shown?.month === month ? shown.categories : [])]
        : [];
    const selectors = [
      ...categories.map((c) => `[data-category="${esc(c)}"] > *`),
      ...(page === "transactions" && highlight ? highlight.transactions.map((t) => `[id="reg-${esc(t)}"]`) : []),
    ];
    return selectors.length
      ? `${selectors.join(",")}{background:var(--accent-soft)!important;box-shadow:inset ${getDirection() === "rtl" ? -3 : 3}px 0 0 var(--accent)}`
      : "";
  })();

  const title =
    page === "budget" && plannerOpen ? (
      <h1>{t("Budget")}</h1>
    ) : page === "budget" ? (
      <div className="month-nav" data-tour="month" style={monthWidth(shownMonth)}>
        <button className="icon-button" aria-label={t("Previous month")} onClick={() => goToMonth(shiftMonth(month, -1))}>
          <ChevronLeft size={16} />
        </button>
        <h1>
          <span className="month-long">{monthName(shownMonth)}</span>
          <span className="month-short">{monthName(shownMonth, "short")}</span>
        </h1>
        <button className="icon-button" aria-label={t("Next month")} onClick={() => goToMonth(shiftMonth(month, 1))}>
          <ChevronRight size={16} />
        </button>
        <MonthPicker value={month} onChange={goToMonth} label={t("Choose budget month")} />
        {/* Always there, so going to another month doesn't push the note beside it along. */}
        <button className="link-button" disabled={month === thisMonth} onClick={() => goToMonth(thisMonth)}>
          {t("Today")}
        </button>
      </div>
    ) : page === "transactions" ? (
      <>
      {childOfReport && (
        <button
          className="header-button header-back"
          disabled={planningEditor}
          title={planningEditor ? t("Resolve unsaved changes before continuing.") : `${t("Back to {name}", { name: childOfReport.back })} (${backShortcut()})`}
          onClick={backToReport}
        >
          <ChevronLeft size={16} aria-hidden />
          <span className="header-label">{t("Back to {name}", { name: childOfReport.back })}</span>
        </button>
      )}
      <div className="title-stack">
        <h1>{currentAccount?.name ?? t("All transactions")}</h1>
        <span>
          {currentAccount
            ? currentAccount.archived
              ? t("{kind} · Closed", { kind: kindLabel(currentAccount) })
              : kindLabel(currentAccount)
            : tn(budget.accounts.length, "{count} account", "{count} accounts")}
        </span>
      </div>
      </>
    ) : (
      <h1>{t(titles[page])}</h1>
    );

  // On Windows these sit in the title bar beside the window buttons; elsewhere, in the header.
  const saveStatus = (
    <SyncStatus sync={shownSync} onSave={() => void model.flush()} onReload={reload} onSettings={() => setPage("settings")} />
  );
  const assistantButton = (
    <button
      ref={assistantToggle}
      className="assistant-toggle"
      aria-pressed={assistantOpen}
      title={keyLabel(t("Assistant (Ctrl+J)"))}
      onClick={() => showAssistant(!assistantOpen)}
    >
      <MessageSquareText size={15} />
      <span className="header-label">{t("Assistant")}</span>
    </button>
  );

  const cloudChips = (
    <>
      <UpdateChip updates={updates} onOpen={() => openSettings("general")} onRestart={() => installUpdate()} />
      {permissions.hasSavedWork && <button className="secondary" onClick={() => setDialog({type:"manageBudgets"})}>{t("Review saved work")}</button>}
      <ViewOnlyChip cloud={cloud} onOpen={() => openSettings("sync")} />
      <SyncChip cloud={cloud} onOpen={() => openSettings("sync")} />
    </>
  );

  return (
    <SearchHost
      {...searchProps("app", searchNav, searchOrigin, searchRestore, searchLocation)}
      readAttention={() => api.attention(budget, today(), { budgetId: budgetId ?? undefined })}
      attention={() => {
        // This window's own attention groups: an unfinished import, saved views that can't run as saved.
        const brokenViews = budgetId && viewsProfile ? loadViews({ profile: viewsProfile, budget: budgetId }).filter((v) => problemsOf(v, budget).length).length : 0;
        return [
        ...(importing?.session ? [{ kind: "importReview" as const, availability: "complete" as const, destination: "imports.review", handle: "import" }] : []),
        ...(brokenViews ? [{ kind: "savedViewRepair" as const, availability: "complete" as const, count: brokenViews, destination: "savedViews.repair", handle: "saved-views" }] : []),
        ];
      }}
    >
    <BudgetAccess.Provider value={permissions}>
    <HeaderSlotElements.Provider value={headerSlots}>
    <GuideActionsContext.Provider value={guideActions}>
    <LoanActionsContext.Provider value={supportsPlans(budget) ? loanActions : null}>
    <InvestmentActionsContext.Provider value={investmentActions}>
    <div
      className={`app-shell${assistantOpen ? " with-assistant" : ""}${customTitleBar ? " has-titlebar" : ""}`}
      style={{ "--sidebar-width": `${layout.width}px`, "--assistant-width": `${assistantWidth.width}px` } as CSSProperties}
    >
      {customTitleBar && (
        <TitleBar>
          {cloudChips}
          {saveStatus}
          {assistantButton}
        </TitleBar>
      )}
      {highlightStyle && <style>{highlightStyle}</style>}
      <Sidebar
        budget={budget}
        budgetId={budgetId}
        balances={balances}
        totals={summary?.accountTotals}
        // A page opened from a report is inside Reports.
        page={childOfReport ? "reports" : page}
        accountId={accountId}
        layout={layout}
        edit={edit}
        transform={model.transform}
        onNavigate={(next) => {
          // Budget, with its calendar or a plan open over it: back to the table.
          if (next === "budget" && page === "budget" && plannerOpen) requestBudgetAction({ kind: "table" });
          if (next !== page) leaveTarget(() => setPage(next));
        }}
        importing={importing ? (budget.accounts.find((a) => a.id === importing.account)?.name ?? "") : undefined}
        onAccount={(account) => leaveTarget(() => navigateAccount(account))}
        onAddAccount={() => setDialog({ type: "account" })}
        onEditAccount={(account) => setDialog({ type: "account", account })}
        // Kept while the month's totals are worked out, as the register's: the form shows once they're in.
        onReconcile={(account) => setDialog({ type: "reconcile", account })}
        onExportAccount={permissions.canManage ? exportAccount : undefined}
        onSync={(account) => setDialog({ type: "bankSync", account })}
        onSyncDetails={(account) => setDialog({ type: "bankSyncDetails", account })}
        onLoan={supportsPlans(budget) ? loanActions.plan : loanActions.details}
        onSetArchived={setAccountArchived}
        onSwitchBudget={(id) => leaveTarget(() => void switchBudget(id).catch(() => {}))}
        onSharing={() => leaveTarget(() => openSettings("sync", budgetId))}
        onNewBudget={() => setDialog({ type: "newBudget" })}
        onManageBudgets={() => setDialog({ type: "manageBudgets" })}
      />

      <main className="main-area">
        <header className="app-header">
          <div className="header-title">{title}</div>
          <div className="header-slot" ref={setHeaderSlot} />
          <div className="header-actions">
            {!customTitleBar && cloudChips}
            {!customTitleBar && saveStatus}
            <div className="header-page-actions" ref={setHeaderActions} />
            <HideAmountsButton />
            <button
              className="icon-button"
              data-search-anchor="undo"
              aria-label={t("Undo")}
              title={keyLabel(t("Undo (Ctrl+Z)"))}
              disabled={!model.canUndo || !!operation || sync === "conflict"}
              onClick={model.undo}
            >
              <Undo2 size={16} />
            </button>
            <button
              className="icon-button"
              data-search-anchor="redo"
              aria-label={t("Redo")}
              title={keyLabel(t("Redo (Ctrl+Shift+Z)"))}
              disabled={!model.canRedo || !!operation || sync === "conflict"}
              onClick={model.redo}
            >
              <Redo2 size={16} />
            </button>
            {!customTitleBar && assistantButton}
          </div>
        </header>
        <SampleBanner
          budget={budget}
          budgetId={budgetId}
          openBudget={switchBudget}
          onNewBudget={() => setDialog({ type: "newBudget" })}
        />
        {(sync === "conflict" || model.error) && (
          <div className="alert" role="alert">
            <TriangleAlert size={16} />
            <span>{model.error}</span>
            {sync === "conflict" ? (
              <>
                <button className="secondary" onClick={() => void exportDraft()}>
                  {t("Export unsaved changes")}
                </button>
                <button className="secondary" onClick={reload}>
                  {t("Reload from disk")}
                </button>
              </>
            ) : sync === "error" ? (
              <button className="secondary" onClick={() => void model.flush()}>
                {t("Retry")}
              </button>
            ) : (
              <button className="secondary" onClick={model.dismissError}>
                {t("Dismiss")}
              </button>
            )}
          </div>
        )}
        {/* The window's one progress line: the month's totals when they're slow (the page is inert
            meanwhile), or a page being slow to load or refresh. */}
        <PageProgressSlot active={calculating} label={t("Updating {month} totals…", { month: monthName(month) })}>
        {budget && practiceId && budgetId === practiceId && ["budget", "transactions"].includes(page) && <PracticeBar budget={budget} />}
        <div key={formatKey} inert={calculating && ["budget", "transactions"].includes(page)} aria-busy={!currentSummary} className={`page-scroll${page === "transactions" || page === "budget" || page === "reports" ? " fill" : ""}`}>
          {/* A budget with no accounts isn't set up, whatever made it: one page offers the walkthrough. */}
          {page === "budget" && !budget.accounts.length && (
            <Welcome
              key={budgetId}
              budget={budget}
              budgetId={budgetId}
              transform={model.transform}
              openBudget={switchBudget}
              onSetup={() => setSetup({ mode: "budget", step: 1 })}
              onAddAccount={() => setDialog({ type: "account" })}
              importYnab={model.importYnab}
              acceptYnab={model.acceptYnab}
              resolveYnab={model.resolveYnab}
              onAsk={(text) => ask({ text })}
            />
          )}
          {page === "budget" && budget.accounts.length > 0 && (
            <BudgetPage
              planDrafts={planDrafts}
              onPlanner={setPlannerOpen}
              onMonth={goToMonth}
              targetLeaving={targetLeaving}
              budget={budget}
              budgetId={budgetId}
              undo={model.undo}
              summary={summary}
              month={shownMonth}
              edit={editCalculated}
              transform={transformCalculated}
              onEditorChange={setPlanningEditor}
              onEditCategory={editCategory}
              onSelection={setSelectedCategory}
              onState={(state) => (budgetState.current = state)}
              onAsk={(names) =>
                ask({ text: t("Help me with {categories} this month.", { categories: names.length === 1 ? names[0] : list(names) }) })
              }
              onOpenRegister={({ accountId: account, ...filter }) => {
                setAccountId(account);
                setRegisterFilter(filter);
                setPage("transactions");
              }}
              onSetup={(step) => setSetup({ mode: "budget", step })}
              onKeepUp={(route) => {
                // A bank's file goes into an account the money is spent from: the first budget account, Cash then Credit.
                const account = accountView?.purchaseDefault;
                if (route === "type") setDialog({ type: "transaction", isNew: true });
                else if (route === "file" && account) openImport({ account });
                else openSettings("import");
              }}
              onPayCard={(id) => {
                const card = budget.accounts.find((a) => a.id === id);
                if (card) setDialog({ type: "payment", account: card });
              }}
              onOpenLiquidity={() => {
                setReportOpen({ place: "savingsDeposits", view: "liquidity", key: Date.now() });
                setPage("reports");
              }}
            />
          )}
          {page === "transactions" && (
            <TransactionsPage
              key={budgetId}
              budget={budget}
              accountId={accountId}
              account={currentAccount}
              summary={balances.get(accountId)}
              netWorth={summary.netWorth}
              edit={editCalculated}
              transform={transformCalculated}
              initialFilter={registerFilter}
              available={available}
              undo={model.undo}
              onEditorChange={setPlanningEditor}
              onAsk={(ids) => ask({ selected: ids })}
              onNeedsCategory={() => setDialog({ type: "needsCategory" })}
              onEditAccount={(account) => setDialog({ type: "account", account })}
              onReconcile={(account) => setDialog({ type: "reconcile", account })}
              onPayCard={(account) => setDialog({ type: "payment", account })}
              onOpenTransfer={(account, id) => {
                setAccountId(account);
                setRegisterFilter({ focus: id });
              }}
              views={budgetId && viewsProfile ? { profile: viewsProfile, budget: budgetId } : null}
              onOpenView={(account, filter) => {
                setAccountId(account);
                setRegisterFilter(filter);
              }}
              onImport={(account) => openImport({ account: account.id })}
              onSync={(account) => setDialog({ type: "bankSync", account })}
              onEdit={(transaction) => {
                const saved = budget.transactions.find((x) => x.id === transaction.id);
                setDialog({ type: "transaction", transaction, typed: !!saved && typedInRow(transaction, saved) });
              }}
              onAddDialog={(transaction, repeat) => setDialog({ type: "transaction", transaction, isNew: true, repeat, typed: !!transaction && typedInRow(transaction) })}
            />
          )}
          {(page === "reports" || fromReport || searchTrip?.reports) && (
            <Reports
              open={reportOpen}
              budget={page !== "reports" && fromReport ? fromReport.budget : budget}
              budgetId={budgetId}
              month={month}
              onInspect={(filter, back) => openFromReport("all", back, filter)}
              onOpenAccount={(account, back) => openFromReport(account, back)}
              edit={edit}
              away={page !== "reports"}
            />
          )}
          {page === "payees" && (
            <Payees
              budgetId={budgetId}
              budget={budget}
              edit={edit}
              transform={model.transform}
              undo={model.undo}
              onOpen={({ transactionId, accountId: account }) => {
                setAccountId(account);
                setRegisterFilter({ focus: transactionId });
                setPage("transactions");
              }}
            />
          )}
          {page === "learn" && <LearnPage key={learnFocus.n} budget={budget} focus={learnFocus.glossary ? "glossary" : null} toBudget={() => setPage("budget")} />}
          {page === "import" && importing && (
            <ImportPage
              budget={budget}
              available={available}
              budgetId={budgetId}
              state={importing}
              onState={(next) => setImporting((was) => (typeof next === "function" ? (was ? next(was) : was) : next))}
              transform={model.transform}
              onImported={(count, uncategorized) => {
                const from = importing.proposal;
                // The file's card says it was imported; the open panel hears of it from the mark.
                if (from) void assistant.mark(from.threadId, from.id, "applied").catch(() => {});
                setImporting(null);
                setAccountId(importing.account);
                setRegisterFilter(undefined);
                setPage("transactions");
                // The check-in's Import a file, done: back to it for the next step.
                checkinReturn.done();
                toast({
                  message: tn(count, "Imported {count} transaction for review.", "Imported {count} transactions for review."),
                  action: { label: t("Undo"), onClick: model.undo },
                  offer: uncategorized.ids.length ? { label: t("Categorize with the assistant"), onClick: () => categorize(uncategorized) } : undefined,
                });
              }}
              onCancel={() => {
                setImporting(null);
                setPage("transactions");
                checkinReturn.done();
              }}
              onAskAssistant={
                // A file the assistant already converted goes back to it from its own card instead.
                importing.proposal ? undefined : (file, problem, account) => ask({ text: importHelpText(account, problem), files: [file] })
              }
              onFixWithAssistant={() => ask({ text: fixImportText() })}
            />
          )}
          {page === "settings" && (
            <SettingsPage
              key={settingsTab?.key}
              initialTab={settingsTab?.tab}
              sharingId={settingsTab?.sharingId}
              onManageBudgets={() => setDialog({ type: "manageBudgets" })}
              budget={budget}
              sync={sync}
              syncLabel={t(syncLabels[sync])}
              metadata={metadata}
              edit={edit}
              transform={model.transform}
              saved={model.saved}
              flush={model.flush}
              onReload={reload}
              onExport={() => void exportDraft()}
              onImportFile={(file) => void loadImport(file)}
              onRestoreBackup={restoreOwnBackup}
              importYnab={model.importYnab}
              acceptYnab={model.acceptYnab}
              resolveYnab={model.resolveYnab}
              onAsk={(text) => ask({ text })}
              openBudget={switchBudget}
              onNeedsCategory={() => setDialog({ type: "needsCategory" })}
              onBankSync={() => setDialog({ type: "bankSync" })}
              onBankImport={() => openImport({ account: registerView?.purchaseDefault ?? "" })}
              theme={theme}
              setTheme={setTheme}
              cloud={cloud}
              updates={updates}
              onInstallUpdate={() => installUpdate()}
              budgetId={budgetId}
              isClean={() => !model.dirty() && sync === "saved"}
              onResetLayout={() => {
                resetLayout();
                layout.setWidth(236);
                if (layout.collapsed) layout.toggle();
              }}
            />
          )}
        </div>
        </PageProgressSlot>
      </main>
      {assistantOpen && (
        <AssistantBoundary budgetId={budgetId} onClose={() => showAssistant(false)}>
          <AssistantPanel
            onWorking={(working) => {
              assistantWorking.current = working;
            }}
            budget={budget}
            budgetId={budgetId}
            summary={summary}
            autoFocus={assistantByUser}
            screen={{
              page,
              month,
              accountId: page === "transactions" ? accountId : null,
              categoryId: page === "budget" ? selectedCategory : null,
              // The bank file on the Import page: the assistant is told its lines, as they read when a message is sent.
              import:
                page === "import" && importing?.session && importing.content !== undefined
                  ? { account: importing.account, content: importing.content, session: importing.session }
                  : undefined,
            }}
            request={assistantRequest}
            // Taken once: closing and reopening the panel doesn't attach or ask it again.
            onRequestTaken={() => setAssistantRequest(null)}
            width={assistantWidth.width}
            onResize={assistantWidth.setWidth}
            onClose={() => showAssistant(false)}
            onOpenSettings={() => openSettings("assistant")}
            onApply={applyProposal}
            onUndo={undoProposal}
            canUndo={(p) => appliedCards.current.some((c) => c.id === p.id && !c.undone && c.edit === latestEdit)}
            canApplyFix={(p) => !!importFor(p)}
            onReviewImport={(threadId, p) => void reviewImport(threadId, p)}
            onHighlight={setHighlight}
            onShow={showInBudget}
          />
        </AssistantBoundary>
      )}

      {/* Clicks wait while anything is saving; the dialog shows only if it takes a while. */}
      {model.operation && !operation && updates.phase !== "installing" && <div className="operation-guard" aria-hidden />}
      {operation && updates.phase !== "installing" && (
        <Blocking title={t(operation)}>
          <p role="status">{t("Please keep this window open; this only takes a moment.")}</p>
          {/* It opens only once the save has lasted (useSteady): the spinner shows with it. */}
          <SlowSpinner size={24} wait={0} />
        </Blocking>
      )}
      {updates.phase === "installing" && (
        <Blocking title={t("Installing the update")}>
          <UpdateInstalling updates={updates} onClose={() => void getCurrentWindow().close().catch(fail)} />
        </Blocking>
      )}
      {model.recovery && (
        <Blocking title={t("Restore unsaved changes?")}>
          <p>
            {t("UrBudget closed before some changes were saved. Restore them to continue where you left off, or keep the saved budget.")}
          </p>
          <div className="modal-actions">
            <button className="secondary" onClick={() => void exportDraft(model.recovery!.budget)}>
              {t("Export them")}
            </button>
            <button className="secondary" onClick={() => void model.fetchDatabase()}>
              {t("Keep saved budget")}
            </button>
            <button className="primary" onClick={() => void model.restoreRecovery().catch((e) => fail(e))}>
              {t("Restore changes")}
            </button>
          </div>
        </Blocking>
      )}
      {currentSummary && dialog?.type === "newBudget" && (
        <NewBudgetDialog current={{ budget, freshStart: model.freshStart }} close={close} open={switchBudget} />
      )}
      {dialog?.type === "manageBudgets" && (
        <ManageBudgetsDialog
          close={close}
          open={switchBudget}
          changed={model.refreshDatabase}
          onNew={() => setTimeout(() => setDialog({ type: "newBudget" }))}
          onSharing={(id) => openSettings("sync", id)}
        />
      )}
      {dialog?.type === "account" && (
        <AccountForm
          initial={dialog.account}
          budget={budget}
          focusLoan={dialog.focusLoan}
          focusNote={dialog.focusNote}
          guided={dialog.guided}
          close={close}
          save={async (account, loan, opening) => {
            const initial = dialog.account;
            // A close, reopen or type change says first what else it touches (brief 01).
            const before = initial && budgetNow.current?.accounts.find((a) => a.id === account.id);
            if (before && budgetNow.current && !(await accountImpactAllows(budgetNow.current, accountChange(before, account), before.name))) return;
            // One change in the engine (accounts.rs): the account with its payment category (a card's
            // follows its name, by id), and with the loan's details when they changed.
            await model.transform((b) => {
              const existing = initial && b.accounts.find((a) => a.id === account.id);
              const steps: Step[] = [existing
                ? step("accountUpdate", accountChange(existing, account))
                : step("accountCreate", {
                    id: account.id,
                    name: account.name,
                    accountType: account.accountType ?? "checking",
                    balance: opening?.balance ?? account.openingBalance,
                    balanceMode: opening?.balanceMode ?? "signed",
                    note: account.note || null,
                    netWorth: account.netWorth,
                    ...(account.accountType === "termDeposit" ? { onBudget: account.onBudget === true } : {}),
                    creditLimit: account.creditLimit ?? null,
                  })];
              // A loan's details (loan_writes.rs): saved with its plan kept, or (null) taken away with
              // its plan. Saving the account alone leaves them as they were.
              if (loan)
                steps.push(step("loanSavePlan", {
                  accountId: account.id,
                  terms: { categoryId: loan.categoryId, annualRateBasisPoints: loan.annualRateBasisPoints, monthlyPayment: loan.monthlyPayment, monthlyFees: loan.monthlyFees, rateHistory: loan.rateHistory ?? [] },
                }));
              else if (loan === null) steps.push(step("loanRemoveTerms", { accountId: account.id }));
              // F05: asking before its reconciled entries change.
              const protect = account.confirmReconciledChanges === true;
              if (existing && protect !== (existing.confirmReconciledChanges === true))
                steps.push(workflow({ type: "setReconciledProtection", accountId: account.id, enabled: protect }));
              return steps;
            });
            close();
          }}
        />
      )}
      {dialog?.type === "category" && (
        <CategoryForm
          initial={dialog.category}
          // The list is the same in every month, so the figures shown until this month's come will do.
          versions={summary?.categories.find(row => row.id === dialog.category?.id)?.targetVersions}
          groups={groups}
          budget={budget}
          transform={model.transform}
          month={month}
          currentMonth={thisMonth}
          close={close}
        />
      )}
      {/* The guide's dialogs and tours, opened from a tip, Settings, a page's help or the welcome page. */}
      <GuideHost toPage={toGuidePage} toLearn={toLearnPage} budget={budget ?? undefined} month={shownMonth} />
      {dialog?.type === "transaction" && (
        <TransactionForm
          budget={budget}
          initial={dialog.transaction}
          prefill={dialog.prefill}
          isNew={dialog.isNew ?? !dialog.transaction}
          repeatable={dialog.isNew ?? !dialog.transaction}
          initialRepeat={dialog.repeat}
          guided={dialog.guided}
          handedOver={dialog.typed}
          defaultAccount={currentAccount?.id}
          close={close}
          onCreateCategory={newCategory.create}
          save={async (transaction, repeat) => {
            let before: Budget | undefined;
            await model.transform((b) => {
              before = b;
              return saveTransaction(transaction, repeat);
            });
            close();
            if (before) learn(before, transaction);
            const message = scheduledMessage(transaction, repeat);
            if (message) toast({ message, action: { label: t("Undo"), onClick: model.undo } });
          }}
        />
      )}
      {newCategory.dialog}
      {dialog?.type === "bankSync" && (
        <Modal title={t("Sync with your bank")} close={close} wide>
          <BankSync
            budget={budget}
            balances={balances}
            available={available}
            first={dialog.account?.id}
            transform={model.transform}
            saved={model.saved}
            close={close}
            onAsk={(account, problem) => {
              close();
              ask({ text: syncHelpText(account.name, problem) });
            }}
            onCategorize={categorize}
          />
        </Modal>
      )}
      {dialog?.type === "bankSyncDetails" && (
        <Modal title={t("Bank sync · {account}", { account: dialog.account.name })} close={close}>
          <BankSyncDetails
            budget={budget}
            account={budget.accounts.find((a) => a.id === dialog.account.id) ?? dialog.account}
            balances={balances}
            transform={model.transform}
            undo={model.undo}
            onSync={() => setDialog({ type: "bankSync", account: dialog.account })}
            onSettings={() => {
              close();
              openSettings("import");
            }}
            onAsk={() => {
              close();
              ask({ text: syncHelpText(dialog.account.name) });
            }}
            close={close}
          />
        </Modal>
      )}
      {dialog?.type === "needsCategory" && (
        <NeedsCategory
          budget={budget}
          available={available}
          transform={model.transform}
          undo={model.undo}
          ask={(ids) => ask({ text: t("Suggest categories for these purchases. Use my previous choices and flag uncertain suggestions. Do not approve transactions."), selected: ids })}
          close={close}
        />
      )}
      {dialog?.type === "reconcile" && (
        <OnceReady ready={!!currentSummary}>
        <ReconcileForm
          account={dialog.account}
          cleared={balances.get(dialog.account.id)?.clearedThroughToday ?? balances.get(dialog.account.id)?.cleared ?? dialog.account.openingBalance}
          money={money}
          close={close}
          save={async (balance) => {
            const cutoff = today();
            const adjustmentId = id();
            await transformCalculated((current) => {
              if (current !== budget) throw new Error(t("Wait for the budget calculation to finish before changing these amounts."));
              return [step("reconcile", { accountId: dialog.account.id, balance, date: cutoff, adjustmentId })];
            });
            close();
          }}
        />
        </OnceReady>
      )}
      {dialog?.type === "payment" && (
        <div inert={!currentSummary || undefined} aria-busy={!currentSummary || undefined} style={{ display: "contents" }}>
        <CardPaymentForm
          preview={api.cardPaymentPreview}
          budget={budget}
          card={dialog.account}
          balances={balances}
          close={close}
          onAddAccount={() => setDialog({ type: "account" })}
          pay={async (payment, revision, choice) => {
            // Checked and recorded in the engine (accounts.rs card_payment); dated ahead, it waits as a scheduled payment.
            // `revision` is what the form was shown: a card, source or payment category changed since is refused.
            await transformCalculated([
              step("cardPayment", {
                choice,
                revision,
                id: payment.id,
                cardId: payment.transferAccountId!,
                fromId: payment.accountId,
                amount: -payment.amount,
                date: payment.date,
                memo: payment.memo,
                status: payment.status,
                through: today(),
              }),
            ]);
            close();
            const from = budget.accounts.find((a) => a.id === payment.accountId)?.name ?? "";
            const paid = { amount: money(-payment.amount), card: dialog.account.name, account: from };
            toast({
              // Dated ahead, it's a scheduled payment.
              message: payment.date > today()
                ? t("Scheduled {amount} to {card} from {account} for {date}.", { ...paid, date: formatDate(payment.date) })
                : t("Paid {amount} to {card} from {account}.", paid),
              action: { label: t("Undo"), onClick: model.undo },
            });
          }}
        />
        </div>
      )}
      {dialog?.type === "loanPayment" && dialogLoan && (
        <div inert={!currentSummary || undefined} aria-busy={!currentSummary || undefined} style={{ display: "contents" }}>
        <LoanPaymentForm
          budget={budget}
          loan={dialog.account}
          terms={dialogLoan}
          balances={balances}
          close={close}
          record={async (p) => {
            await transformCalculated([
              // loan_writes.rs's loanRecordPayment. Without a plan, a category chosen here becomes the
              // loan's payment category when its own is empty or gone (`relink`); a plan's category is
              // never relinked by one payment.
              step("loanRecordPayment", {
                id: p.id,
                loanAccountId: p.terms.accountId,
                fromAccountId: p.from,
                amount: p.amount,
                date: p.date,
                asOfDate: today(),
                categoryId: p.categoryId,
                ...(p.match ? { match: p.match } : {}),
                ...(p.costs ? { costs: p.costs } : {}),
                relink: true,
              }),
            ]);
            close();
            toast({
              message: p.date > today()
                ? t("Recorded a {amount} payment to {account} for {date}.", { amount: money(p.amount), account: dialog.account.name, date: formatDate(p.date) })
                : t("Recorded a {amount} payment to {account}.", { amount: money(p.amount), account: dialog.account.name }),
              action: { label: t("Undo"), onClick: model.undo },
            });
          }}
        />
        </div>
      )}
      {/* The planner asked for before the totals were in: decided now, from them (loanActions). */}
      {currentSummary && dialog?.type === "loanWaiting" && (
        <RunOnce run={() => {
          const account = budget.accounts.find((a) => a.id === dialog.account.id);
          if (account) loanActions[dialog.action]?.(account);
          else close();
        }} />
      )}
      {currentSummary && dialog?.type === "planner" && dialogLoan && (
        <LoanPlanner
          budget={budget}
          account={dialog.account}
          terms={dialogLoan}
          close={close}
          initial={dialog.initial}
        />
      )}
      {currentSummary && dialog?.type === "loanCompare" && <LoanCompare budget={budget} close={close} />}
      {currentSummary && dialog?.type === "loanReshape" && (
        <LoanReshape budget={budget} transactionId={dialog.transactionId} loanAccountId={dialog.loanAccountId} close={close} />
      )}
      {currentSummary && dialog?.type === "loanStatement" && (
        <LoanStatement budget={budget} transactionId={dialog.transactionId} loanAccountId={dialog.loanAccountId} close={close} />
      )}
      {currentSummary && dialog?.type === "loanEstimate" && (
        <LoanEstimateRemove budget={budget} transactionId={dialog.transactionId} loanAccountId={dialog.loanAccountId} close={close} />
      )}
      <PrivacyPrompt />
      {impactQuestion && (
        <Modal title={impactQuestion.title} close={() => impactQuestion.answer(false)}>
          <ul className="edit-review-other">
            {impactQuestion.lines.map((line) => <li key={line}>{line}</li>)}
          </ul>
          <div className="modal-actions">
            <button className="secondary" onClick={() => impactQuestion.answer(false)}>
              {t("Cancel")}
            </button>
            <button className="primary" onClick={() => impactQuestion.answer(true)}>
              {impactQuestion.label}
            </button>
          </div>
        </Modal>
      )}
      {model.reviewing && (
        <EditReviewDialog review={model.reviewing.review} answer={(answer) => model.reviewing?.answer(answer)} />
      )}
      {dialog?.type === "confirm" && (
        <Modal title={dialog.title} close={close}>
          <p>{dialog.text}</p>
          <div className="modal-actions">
            <button className="secondary" onClick={close}>
              {t("Cancel")}
            </button>
            <button
              className="primary"
              onClick={async () => {
                try {
                  await dialog.action();
                  close();
                } catch (e) {
                  fail(e);
                }
              }}
            >
              {dialog.label}
            </button>
          </div>
        </Modal>
      )}
    </div>
    </InvestmentActionsContext.Provider>
    </LoanActionsContext.Provider>
    </GuideActionsContext.Provider>
    </HeaderSlotElements.Provider>
    </BudgetAccess.Provider>
    </SearchHost>
  );
}
