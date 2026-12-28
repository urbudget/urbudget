// Where a search result goes on the desktop (Request 57; plan section 5, "Destinations and
// handlers"; contract.md section 4). Every registry key whose platforms include the desktop has a
// handler here, or an exclusion with its reason; routes.test.ts reads
// shared/fixtures/search-destinations.json and fails on a key with neither.
//
// A result opens through its key and typed arguments only, never a label, raw text or list
// position. Actions open the reviewable form, picker or control they name and never run it: Undo
// shows the Undo button, Quick assign opens on Budget beside its choices, a loan payment opens its
// form. Learn opens without saving progress or starting practice.
import { HIDDEN_GROUP } from "../categories";
import type { BudgetAction } from "../Guide";
import { openCheckin, openExplain, openLearn, openPageHelp, startTour, type PageTour } from "../guideState";
import { msg, msgc, t } from "../i18n";
import type { RegisterFilter } from "../Register";
import type { AttentionGroup } from "../needsCategory";
import { openRegisterHandoff, type HandoffChip } from "../registerHandoff";
import type { Tab as SettingsTab } from "../SettingsPage";
import type { Page } from "../Sidebar";
import type { DestinationArgs, HandlerInfo, SearchDestination } from "./contract";

/** What Reports opens on: a report and view, and a period (inclusive days or months). */
export type ReportOpen = { place: string; view?: string; from?: string; to?: string; month?: string; categoryId?: string; subcategoryId?: string };
/** Which accounts an action without an account offers to choose from. */
export type AccountNeed = "any" | "budget" | "loan" | "card" | "investment";
/** App's own dialogs search may open, each a reviewable form. */
export type NavDialog =
  | { kind: "account"; accountId?: string; loan?: boolean; note?: boolean }
  | { kind: "transaction"; accountId?: string; categoryId?: string; payee?: string; transfer?: boolean }
  | { kind: "reconcile"; accountId: string }
  | { kind: "payment"; accountId: string }
  | { kind: "loan"; accountId: string; action: "record" | "setup" | "plan" | "details" }
  | { kind: "loanCompare" }
  | { kind: "newBudget" }
  | { kind: "manageBudgets" }
  | { kind: "bankSync" };

/**
 * What App.tsx lets search do. Each opens a page, a dialog or a control and returns; none changes
 * the budget. `anchor` is a `data-search-anchor` (or a selector in ANCHORS) brought into view and
 * focused once it is there.
 */
export type SearchNav = {
  /** A budget is open (the app branch). Without one only the library, Learn and help open. */
  hasBudget: boolean;
  page(page: Page, anchor?: string): void;
  budget(o: { month?: string; action?: BudgetAction; anchor?: string }): void;
  register(accountId: string, filter?: RegisterFilter, anchor?: string): void;
  settings(tab: SettingsTab, anchor?: string): void;
  report(open: ReportOpen): void;
  dialog(d: NavDialog): void;
  /** The Learn page, at an anchor (a term, a task, the check-in). */
  learnPage(anchor?: string): void;
  importFile(accountId?: string): void;
  /** The assistant panel, or its settings. */
  assistant(settings?: boolean): void;
  /** Accounts, for a key that needs one and wasn't given it. */
  accounts(need: AccountNeed): { id: string; name: string }[];
  /** Saved views by id: whether it is there and can open (a repair opens its repair). */
  savedView(id: string, repair: boolean): boolean;
  /** A client attention group by its opaque handle (sync, imports, saved views): whether it opened. */
  attention(key: string, handle: string): boolean;
  /** The page search was opened on, for contextual help. */
  helpPage(): PageTour;
};

export type RouteResult =
  | { kind: "opened" }
  /** The key needs an account the destination didn't name: choose one, then `then(id)`. */
  | { kind: "pickAccount"; need: AccountNeed; then: (accountId: string) => RouteResult; only?: string[] }
  /** The record isn't there any more (or can't open here): say so in place. */
  | { kind: "missing" };

/**
 * The budget's own attention groups, by the key the shared read (attention.rs) gives each: their
 * handlers open exactly the group's members, read again as search opens one, never counted here.
 */
export const ENGINE_ATTENTION = ["budget.overspent", "budget.underfunded", "schedules.missed", "loans.repairs", "bills.funding", "reports.forecast"];
type Open = (a: DestinationArgs, nav: SearchNav, group?: AttentionGroup) => RouteResult | void;
export type Handler = {
  title: string;
  /** Where it lives, outermost first, each a catalog string. */
  breadcrumb?: string[];
  open: Open;
  /** Opens only with a budget (records and the budget's pages). Default true. */
  needsBudget?: boolean;
  /** A capability the window must have (the registry's, repeated so a test can check). */
  capability?: string;
};

const opened: RouteResult = { kind: "opened" };
/** Runs `then` with `a.accountId`, or asks for an account first. */
const withAccount =
  (need: AccountNeed, then: (accountId: string, a: DestinationArgs, nav: SearchNav) => void): Open =>
  (a, nav) => {
    if (a.accountId) {
      then(a.accountId, a, nav);
      return opened;
    }
    const choices = nav.accounts(need);
    if (choices.length === 1) {
      then(choices[0].id, a, nav);
      return opened;
    }
    return {
      kind: "pickAccount",
      need,
      then: (id) => {
        then(id, { ...a, accountId: id }, nav);
        return opened;
      },
    };
  };
const filterQuery =
  (kind: Exclude<HandoffChip["kind"], "dateRange" | "account" | "category" | "payeeIs">): Open =>
  (a, nav) =>
    openRegisterHandoff({ kind: "query", args: { accountId: a.accountId, filters: [{ kind }] } }, (id, f) => nav.register(id, f));
/**
 * Unapproved or Flagged through the day the shared read counts them (`to`, attention.rs): the
 * register's chip dated through that day, entered only (no scheduled entries), exactly what was
 * counted, as Needs a category opens. Without a day, the register's own chip.
 */
const countedThrough =
  (kind: "unapproved" | "flagged"): Open =>
  (a, nav) =>
    a.to
      ? nav.register(a.accountId ?? "all", { transient: { text: "", chips: [{ kind }, { kind: "dateRange", from: "", to: a.to }], lines: [], entered: true } })
      : filterQuery(kind)(a, nav);
const monthOf = (a: DestinationArgs) => a.month ?? (a.from ? a.from.slice(0, 7) : undefined);
/** A member's string field (the shared read's camelCase wire names). */
const field = (m: AttentionGroup["members"][number], name: string) => (typeof m[name] === "string" ? (m[name] as string) : undefined);
const memberIds = (group: AttentionGroup | undefined, kind: string, name: string) =>
  group ? [...new Set(group.members.filter((m) => m.kind === kind).map((m) => field(m, name)).filter((id): id is string => !!id))] : undefined;
/** Budget showing exactly a group's categories (Overspent, Underfunded, the bills to fund). */
const categoryView =
  (view: "overspent" | "underfunded", kind: string): Open =>
  (a, nav, group) => {
    const month = monthOf(a);
    const categoryIds = memberIds(group, kind, "categoryId");
    nav.budget({ month, action: { kind: "view", view, ...(categoryIds ? { categoryIds, month } : {}) } });
  };

// Breadcrumb parts (catalog strings).
const BUDGET = msg("Budget");
const TRANSACTIONS = msg("Transactions");
const REPORTS = msg("Reports");
const SETTINGS = msg("Settings & data");
const GENERAL = msg("General");
const IMPORT = msg("Import");
const BACKUP = msg("Backup & export");
const SYNC = msg("Account & sync");
const PAYEES = msg("Payees & rules");
const LEARN = msg("Learn");
const LIBRARY = msg("Budgets");
const SPENDING = msg("Spending");
const INCOME = msg("Income");
const NET_WORTH = msg("Net Worth");
const INVESTMENTS = msg("Investments");
const FORECAST = msg("Forecast");
const ATTENTION = msg("What needs attention");

const report =
  (place: string, view?: string): Open =>
  (a, nav) =>
    nav.report({
      place,
      view,
      from: a.from,
      to: a.to,
      month: a.month,
      // Spending by category opens on the answer's category, so it shows the same figure.
      ...(a.categoryId && place === "spending" && view === "categories" ? { categoryId: a.categoryId, ...(a.subcategoryId ? { subcategoryId: a.subcategoryId } : {}) } : {}),
    });
const settings =
  (tab: SettingsTab, anchor?: string): Open =>
  (_a, nav) =>
    nav.settings(tab, anchor);
const budgetAnchor =
  (anchor: string, action?: (a: DestinationArgs) => BudgetAction | undefined): Open =>
  (a, nav) =>
    nav.budget({ month: monthOf(a), anchor, action: action?.(a) });
const select = (a: DestinationArgs): BudgetAction | undefined => (a.categoryId ? { kind: "select", categoryId: a.categoryId } : undefined);
/**
 * A category's own control, for a key the desktop has only on a category (the registry's
 * `requiredOn.desktop`): search never offers it bare here, and one that comes bare anyway is missing.
 * Snoozing lands on the category's own Snooze button, and forecast treatment opens its target
 * editor on its own field.
 */
const onCategory =
  (anchor: string, kind: "moves" | "target" | "select"): Open =>
  (a, nav) =>
    a.categoryId ? nav.budget({ month: monthOf(a), anchor, action: { kind, categoryId: a.categoryId } }) : { kind: "missing" };

/**
 * The selectors an anchor name stands for, where the page's own markup already says what it is
 * (a class or `data-*` the page sets); other anchors are `[data-search-anchor="…"]` only.
 */
export const ANCHORS: Record<string, string> = {
  unassigned: '[data-tour="unassigned"]',
  quickAssign: ".quick-assign",
  undo: '[data-search-anchor="undo"]',
  redo: '[data-search-anchor="redo"]',
  schedules: ".schedules-button",
  // Budget: the first group's Add category, the hidden categories' group, the category search
  // selected and its notes and subcategories in the inspector, and the views of the list.
  newCategory: ".budget-group .group-add",
  hiddenGroup: `[data-group="${HIDDEN_GROUP}"]`,
  category: ".budget-row.selected",
  categoryNote: ".category-notes",
  subcategories: ".subcategory-manager",
  attention: ".budget-toolbar [role=tablist]",
  // Payees & rules: the Import rules tab; a payee's bank names.
  rules: '.payees-page [data-tab="rules"]',
  bankNames: ".payee-detail .bank-names",
  // An investment account: what it holds by currency.
  currencies: '.holdings-holds [data-tab="currency"]',
  // The desktop's YNAB export writes the plan and the register together.
  "settings.ynabPlan": '[data-search-anchor="settings.ynab"]',
};

export const HANDLERS: Record<string, Handler> = {
  // Reports: the report and view, with the period when one was named.
  "reports.overview": { title: msg("Reports"), open: report("overview") },
  "report.spending.categories": { title: msg("Spending by Category"), breadcrumb: [REPORTS, SPENDING], open: report("spending", "categories") },
  "report.spending.payees": { title: msg("Spending by Payee"), breadcrumb: [REPORTS, SPENDING], open: report("spending", "payees") },
  "report.spending.trends": { title: msg("Spending Over Time"), breadcrumb: [REPORTS, SPENDING], open: report("spending", "trends") },
  "report.spending.calendar": { title: msg("Spending Calendar"), breadcrumb: [REPORTS, SPENDING], open: report("spending", "calendar") },
  "report.income.incomeExpense": { title: msg("Income vs. Spending"), breadcrumb: [REPORTS, INCOME], open: report("income", "incomeExpense") },
  "report.income.sources": { title: msg("Income Sources"), breadcrumb: [REPORTS, INCOME], open: report("income", "sources") },
  "report.income.cashflow": { title: msg("Cash Flow"), breadcrumb: [REPORTS, INCOME], open: report("income", "cashflow") },
  "report.networth.networth": { title: msg("Net Worth Over Time"), breadcrumb: [REPORTS, NET_WORTH], open: report("networth", "networth") },
  "report.networth.balances": { title: msg("Net Worth by Account"), breadcrumb: [REPORTS, NET_WORTH], open: report("networth", "balances") },
  "report.balance.balance": { title: msg("Balance Sheet"), breadcrumb: [REPORTS], open: report("balance", "balance") },
  "report.investments.performance": { title: msg("Investment Performance"), breadcrumb: [REPORTS, INVESTMENTS], open: report("investments", "performance") },
  "report.investments.allocation": { title: msg("Investment Allocation"), breadcrumb: [REPORTS, INVESTMENTS], open: report("investments", "allocation") },
  "report.investments.earnings": { title: msg("Investment Income & Fees"), breadcrumb: [REPORTS, INVESTMENTS], open: report("investments", "earnings") },
  // Without savings or term deposits there's no such report, and Reports opens on its overview.
  "report.savings.balances": { title: msg("Savings & Deposits"), breadcrumb: [REPORTS], open: report("savingsDeposits", "savingsDeposits") },
  "report.savings.liquidity": { title: msg("Liquidity"), breadcrumb: [REPORTS, msg("Savings & Deposits")], open: report("savingsDeposits", "liquidity") },
  "report.forecast.forecast": { title: msg("Projected Balances"), breadcrumb: [REPORTS, FORECAST], open: report("forecast", "forecast") },
  "report.forecast.age": { title: msg("Cash Age"), breadcrumb: [REPORTS, FORECAST], open: report("forecast", "age") },

  // Budget.
  "budget.month": { title: msg("Budget"), open: (a, nav) => nav.budget({ month: monthOf(a) }) },
  "budget.unassigned": { title: msg("Unassigned"), breadcrumb: [BUDGET], open: budgetAnchor("unassigned") },
  // Movement history, snoozing and forecast treatment: a category's (requiredOn.desktop).
  "budget.moves": { title: msg("Movement history"), breadcrumb: [BUDGET], open: onCategory("moves", "moves") },
  "budget.moveMoney": {
    title: msg("Move money"),
    breadcrumb: [BUDGET],
    // The Move money popover, from the category or from Unassigned: it moves nothing until its own button.
    open: budgetAnchor("moveMoney", (a) => (a.categoryId ? { kind: "cover", categoryId: a.categoryId } : { kind: "assign" })),
  },
  "budget.undo": { title: msg("Undo"), breadcrumb: [BUDGET], open: (_a, nav) => nav.budget({ anchor: "undo" }) },
  "budget.redo": { title: msg("Redo"), breadcrumb: [BUDGET], open: (_a, nav) => nav.budget({ anchor: "redo" }) },
  "budget.quickAssign": { title: msg("Quick assign"), breadcrumb: [BUDGET], open: budgetAnchor("quickAssign") },
  "budget.reduceOverfunding": { title: msg("Reduce overfunding"), breadcrumb: [BUDGET, msg("Quick assign")], open: budgetAnchor("quickAssign") },
  "budget.onlyAvailable": { title: msg("Only use available money"), breadcrumb: [BUDGET, msg("Quick assign")], open: budgetAnchor("quickAssign", select) },
  "budget.snooze": { title: msg("Snooze a target"), breadcrumb: [BUDGET], open: onCategory("snooze", "select") },
  "budget.newGroup": { title: msg("New group"), breadcrumb: [BUDGET], open: budgetAnchor("newGroup") },
  "budget.newCategory": { title: msg("New category"), breadcrumb: [BUDGET], open: budgetAnchor("newCategory") },
  "budget.subcategories": { title: msg("Manage subcategories"), breadcrumb: [BUDGET], open: budgetAnchor("subcategories", select) },
  "budget.forecastTreatment": { title: msg("Forecast treatment"), breadcrumb: [BUDGET], open: onCategory("forecastTreatment", "target") },
  "budget.hiddenGroup": { title: msg("Hidden categories"), breadcrumb: [BUDGET], open: budgetAnchor("hiddenGroup") },
  "budget.category": { title: msg("Category"), breadcrumb: [BUDGET], open: budgetAnchor("category", select) },
  "budget.group": { title: msg("Group"), breadcrumb: [BUDGET], open: (a, nav) => nav.budget({ month: monthOf(a), anchor: `group:${a.group ?? ""}` }) },
  "budget.categoryActivity": {
    title: msg("Activity"),
    breadcrumb: [BUDGET],
    open: budgetAnchor("activity", (a) => (a.categoryId ? { kind: "activity", categoryId: a.categoryId } : undefined)),
  },
  "budget.explain": {
    title: msg("How it adds up"),
    breadcrumb: [BUDGET],
    open: (a, nav) => {
      nav.budget({ month: monthOf(a) });
      openExplain(a.categoryId ? { kind: "category", id: a.categoryId } : { kind: "unassigned" });
    },
  },
  "budget.target": { title: msg("Target"), breadcrumb: [BUDGET], open: budgetAnchor("target", (a) => ({ kind: "target", categoryId: a.categoryId })) },
  "budget.categoryNote": { title: msg("Category note"), breadcrumb: [BUDGET], open: budgetAnchor("categoryNote", select) },

  // Accounts.
  "accounts.add": { title: msg("Add account"), open: (_a, nav) => nav.dialog({ kind: "account" }) },
  "accounts.closeReopen": { title: msg("Close or reopen an account"), open: withAccount("any", (id, _a, nav) => nav.dialog({ kind: "account", accountId: id })) },
  "accounts.edit": { title: msg("Edit account"), open: withAccount("any", (id, _a, nav) => nav.dialog({ kind: "account", accountId: id })) },
  "accounts.register": { title: msg("Account"), open: (a, nav) => nav.register(a.accountId ?? "all") },
  // The account's form with its notes in focus.
  "accounts.note": { title: msg("Account note"), open: withAccount("any", (id, _a, nav) => nav.dialog({ kind: "account", accountId: id, note: true })) },
  "accounts.cardPayment": { title: msg("Card payment"), open: withAccount("card", (id, _a, nav) => nav.register(id)) },
  "accounts.payCard": { title: msg("Pay a card"), open: withAccount("card", (id, _a, nav) => nav.dialog({ kind: "payment", accountId: id })) },
  "accounts.reconcile": { title: msg("Reconcile"), open: withAccount("budget", (id, _a, nav) => nav.dialog({ kind: "reconcile", accountId: id })) },

  // Transactions.
  "transactions.add": { title: msg("Add transaction"), open: (a, nav) => nav.dialog({ kind: "transaction", accountId: a.accountId, categoryId: a.categoryId, payee: a.payee }) },
  "transactions.addIncome": { title: msg("Add income"), open: (a, nav) => nav.dialog({ kind: "transaction", accountId: a.accountId, categoryId: "__rta" }) },
  "transactions.transfer": { title: msg("Transfer"), open: (a, nav) => nav.dialog({ kind: "transaction", accountId: a.accountId, transfer: true }) },
  "transactions.all": { title: msg("Transactions"), open: (_a, nav) => nav.register("all") },
  // The register's own entry point (registerHandoff.ts): inspection only, and a temporary view of exactly its members.
  "transactions.focus": {
    title: msg("Transaction"),
    breadcrumb: [TRANSACTIONS],
    open: (a, nav) => {
      if (!a.transactionId) return { kind: "missing" };
      openRegisterHandoff({ kind: "focus", args: { ...a, transactionId: a.transactionId } }, (id, f) => nav.register(id, f));
    },
  },
  "transactions.query": {
    title: msg("Matching transactions"),
    breadcrumb: [TRANSACTIONS],
    open: (a, nav) => openRegisterHandoff({ kind: "query", args: a }, (id, f) => nav.register(id, f)),
  },
  "transactions.needsCategory": {
    title: msg("Needs a category"),
    breadcrumb: [TRANSACTIONS],
    // The engine dates it through the day the shared set counts (`to`): exactly what was counted,
    // entered only, as Budget's notice opens it. Without a day, the register's own chip.
    open: (a, nav) => (a.to ? nav.register(a.accountId ?? "all", { needsCategoryOn: a.to }) : filterQuery("needsCategory")(a, nav)),
  },
  "transactions.unapproved": { title: msg("Unapproved"), breadcrumb: [TRANSACTIONS], open: countedThrough("unapproved") },
  "transactions.flagged": { title: msg("Flagged"), breadcrumb: [TRANSACTIONS], open: countedThrough("flagged") },
  "transactions.splits": { title: msg("Split transactions"), breadcrumb: [TRANSACTIONS], open: filterQuery("split") },
  "transactions.inflow": { title: msg("Money in"), breadcrumb: [TRANSACTIONS], open: filterQuery("inflow") },
  "transactions.outflow": { title: msg("Money out"), breadcrumb: [TRANSACTIONS], open: filterQuery("outflow") },
  "transactions.transfers": { title: msg("Transfers"), breadcrumb: [TRANSACTIONS], open: filterQuery("transfer") },
  "transactions.savedView": {
    title: msg("Saved view"),
    breadcrumb: [TRANSACTIONS],
    open: (a, nav) => (a.savedViewId && nav.savedView(a.savedViewId, false) ? opened : { kind: "missing" }),
  },
  "transactions.savedViewRepair": {
    title: msg("Repair saved view"),
    breadcrumb: [TRANSACTIONS],
    open: (a, nav) => (a.savedViewId && nav.savedView(a.savedViewId, true) ? opened : { kind: "missing" }),
  },
  "payees.history": {
    title: msg("Payee history"),
    breadcrumb: [TRANSACTIONS],
    // The exact payee, as its chip: the register's temporary view of what it matches.
    open: (a, nav) =>
      a.payee
        ? openRegisterHandoff({ kind: "query", args: { accountId: a.accountId, filters: [{ kind: "payeeIs", payee: a.payee }] } }, (id, f) => nav.register(id, f))
        : { kind: "missing" },
  },

  // Scheduled: the register's Scheduled list, at the schedule and its date; nothing is entered or skipped.
  "schedules.list": { title: msg("Scheduled"), breadcrumb: [TRANSACTIONS], open: (a, nav) => nav.register(a.accountId ?? "all", undefined, "schedules") },
  "schedules.template": {
    title: msg("Scheduled transaction"),
    breadcrumb: [TRANSACTIONS, msg("Scheduled")],
    open: (a, nav) => nav.register(a.accountId ?? "all", undefined, `schedules:${a.scheduleId ?? ""}`),
  },
  "schedules.occurrence": {
    title: msg("Scheduled date"),
    breadcrumb: [TRANSACTIONS, msg("Scheduled")],
    open: (a, nav) => nav.register(a.accountId ?? "all", undefined, `schedules:${a.scheduleId ?? ""}:${a.dueDate ?? ""}`),
  },

  // Loans: by the account's id, asking for the loan when none was named.
  "loans.details": { title: msg("Loan details"), open: withAccount("loan", (id, _a, nav) => nav.register(id)) },
  "loans.setup": { title: msg("Set up a payoff plan"), open: withAccount("loan", (id, _a, nav) => nav.dialog({ kind: "loan", accountId: id, action: "setup" })) },
  "loans.editPlan": { title: msg("Edit payoff plan"), open: withAccount("loan", (id, _a, nav) => nav.dialog({ kind: "loan", accountId: id, action: "setup" })) },
  "loans.recordPayment": { title: msg("Record a loan payment"), open: withAccount("loan", (id, _a, nav) => nav.dialog({ kind: "loan", accountId: id, action: "record" })) },
  "loans.changePayment": { title: msg("Change the monthly payment"), open: withAccount("loan", (id, _a, nav) => nav.dialog({ kind: "loan", accountId: id, action: "details" })) },
  "loans.scenario": { title: msg("Try a one-off payment"), open: withAccount("loan", (id, _a, nav) => nav.dialog({ kind: "loan", accountId: id, action: "plan" })) },
  "loans.compare": { title: msg("Compare loans"), open: (_a, nav) => nav.dialog({ kind: "loanCompare" }) },

  // Payees.
  "payees.rules": { title: msg("Payees & rules"), open: (_a, nav) => nav.page("payees", "rules") },
  "payees.bankNames": { title: msg("Bank names"), breadcrumb: [PAYEES], open: (_a, nav) => nav.page("payees", "bankNames") },

  // Investments: the account's Holdings view, at the holding.
  "investments.holding": { title: msg("Holding"), open: withAccount("investment", (id, a, nav) => nav.register(id, undefined, `holding:${a.symbol ?? ""}`)) },
  "investments.currencies": { title: msg("Currency balances"), open: withAccount("investment", (id, _a, nav) => nav.register(id, undefined, "currencies")) },

  // Imports.
  "imports.bankFile": { title: msg("Import bank file"), open: (a, nav) => nav.importFile(a.accountId) },
  "imports.bankSync": { title: msg("Bank connections"), capability: "bankSync", open: (_a, nav) => nav.dialog({ kind: "bankSync" }) },
  "imports.simplefin": { title: msg("SimpleFIN"), breadcrumb: [msg("Bank connections")], capability: "bankSync", open: (_a, nav) => nav.dialog({ kind: "bankSync" }) },
  "imports.ibkr": { title: msg("Interactive Brokers"), breadcrumb: [SETTINGS, IMPORT], capability: "ibkr", open: settings("import", "ibkr") },
  "imports.ynab": { title: msg("Import from YNAB"), breadcrumb: [SETTINGS, IMPORT], open: settings("import", "ynab") },

  // The cloud account (Settings › Account & sync).
  "account.settings": { title: msg("Account"), breadcrumb: [SETTINGS, SYNC], capability: "cloudAccount", needsBudget: false, open: settings("sync", "account") },
  "account.devices": { title: msg("Devices"), breadcrumb: [SETTINGS, SYNC], capability: "cloudAccount", needsBudget: false, open: settings("sync", "devices") },
  "account.recovery": { title: msg("Recovery"), breadcrumb: [SETTINGS, SYNC], capability: "cloudAccount", needsBudget: false, open: settings("sync", "recovery") },
  "account.moveSync": { title: msg("Move to the new sync"), breadcrumb: [SETTINGS, SYNC], capability: "cloudAccount", needsBudget: false, open: settings("sync", "moveSync") },
  "account.sync": { title: msg("Sync"), breadcrumb: [SETTINGS, SYNC], capability: "cloudAccount", needsBudget: false, open: settings("sync", "sync") },
  "account.billing": { title: msgc("subscription", "Plan"), breadcrumb: [SETTINGS, SYNC], capability: "billing", needsBudget: false, open: settings("sync", "billing") },
  "account.delete": { title: msg("Delete account"), breadcrumb: [SETTINGS, SYNC], capability: "cloudAccount", needsBudget: false, open: settings("sync", "deleteAccount") },

  // The library.
  "library.open": { title: msg("Budgets"), needsBudget: false, open: (_a, nav) => nav.dialog({ kind: "manageBudgets" }) },
  "library.create": { title: msg("New budget"), needsBudget: false, open: (_a, nav) => nav.dialog({ kind: "newBudget" }) },
  "library.practice": { title: msg("Practice budget"), breadcrumb: [LIBRARY], needsBudget: false, open: (_a, nav) => nav.dialog({ kind: "manageBudgets" }) },
  "library.freshStart": { title: msg("Start over"), breadcrumb: [LIBRARY], open: (_a, nav) => nav.dialog({ kind: "manageBudgets" }) },
  "library.trash": { title: msg("Trash"), breadcrumb: [LIBRARY], needsBudget: false, open: (_a, nav) => nav.dialog({ kind: "manageBudgets" }) },

  // Backup and export: the row with the button, never the export itself.
  "data.backups": { title: msg("Backups"), breadcrumb: [SETTINGS, BACKUP], open: settings("backup", "backups") },
  "data.backupRetention": { title: msg("Backup retention"), breadcrumb: [SETTINGS, BACKUP], open: settings("backup", "backupRetention") },
  "export.register": { title: msg("Export transactions"), breadcrumb: [TRANSACTIONS], open: (a, nav) => nav.register(a.accountId ?? "all", undefined, "export") },
  "export.report": { title: msg("Export a report"), breadcrumb: [REPORTS], open: (_a, nav) => nav.report({ place: "overview" }) },
  "export.ynabPlan": { title: msg("Export the plan for YNAB"), breadcrumb: [SETTINGS, BACKUP], open: settings("backup", "ynabPlan") },
  "export.ynab": { title: msg("Export for YNAB"), breadcrumb: [SETTINGS, BACKUP], open: settings("backup", "ynab") },
  "export.budget": { title: msg("Full backup file"), breadcrumb: [SETTINGS, BACKUP], open: settings("backup", "fullBackup") },

  // Settings.
  "settings.theme": { title: msg("Theme"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "theme") },
  "settings.language": { title: msg("Language"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "language") },
  "settings.currency": { title: msg("Currency"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "budgetFormat") },
  "settings.numberFormat": { title: msg("Number format"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "budgetFormat") },
  "settings.dateFormat": { title: msg("Date format"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "budgetFormat") },
  "settings.hideAmounts": { title: msg("Hide amounts in the app"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "hideAmounts") },
  "settings.feedback": { title: msg("Send feedback"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "feedback") },
  "settings.shortcuts": { title: msg("Keyboard shortcuts"), breadcrumb: [SETTINGS], open: settings("shortcuts") },
  "settings.resetLayout": { title: msg("Reset layout"), breadcrumb: [SETTINGS, GENERAL], open: settings("general", "resetLayout") },
  "settings.updates": { title: msg("Updates"), breadcrumb: [SETTINGS, GENERAL], capability: "updates", open: settings("general", "updates") },
  "settings.aiConnectors": { title: msg("AI connectors"), breadcrumb: [SETTINGS, msg("Assistant")], capability: "aiConnectors", open: settings("assistant", "aiConnectors") },
  "assistant.open": { title: msg("Assistant"), capability: "assistant", open: (_a, nav) => nav.assistant() },
  "assistant.settings": { title: msg("Assistant settings"), breadcrumb: [SETTINGS], capability: "assistant", open: (_a, nav) => nav.assistant(true) },

  // Learn: a preview that saves nothing; a tour starts on its page.
  "learn.home": { title: msg("Learn"), needsBudget: false, open: (_a, nav) => nav.learnPage() },
  "learn.startHere": { title: msg("Start here"), breadcrumb: [LEARN], needsBudget: false, open: (_a, nav) => nav.learnPage("startHere") },
  "learn.item": {
    title: msg("Learn"),
    needsBudget: false,
    open: (a, nav) => {
      const id = a.learnId ?? "";
      if (!id) return { kind: "missing" };
      if (a.learnKind === "lesson") openLearn(id, false, false);
      else if (a.learnKind === "tour" && isTour(id) && nav.hasBudget) startTour(id);
      else nav.learnPage(`${a.learnKind ?? "term"}:${id}`);
    },
  },
  "learn.checkin": { title: msg("Weekly check-in"), breadcrumb: [LEARN], open: () => void openCheckin() },
  "help.contextual": {
    title: msg("Help"),
    open: (a, nav) => void openPageHelp(a.anchor && isTour(a.anchor) ? a.anchor : nav.helpPage()),
  },

  // What needs attention: each group opens exactly its members.
  "attention.overview": { title: msg("What needs attention"), open: (_a, nav) => nav.budget({ anchor: "attention" }) },
  "budget.overspent": { title: msg("Overspent categories"), breadcrumb: [ATTENTION], open: categoryView("overspent", "category") },
  "budget.underfunded": { title: msg("Underfunded categories"), breadcrumb: [ATTENTION], open: categoryView("underfunded", "category") },
  "schedules.missed": {
    title: msg("Missed payments"),
    breadcrumb: [ATTENTION],
    open: (a, nav, group) => {
      // The one named, else the group's first (oldest) schedule; a loan's opens its register.
      const first = group?.members.find((m) => m.kind === "arrears");
      const scheduleId = a.scheduleId ?? (a.accountId ? undefined : first && field(first, "scheduleId"));
      const loan = a.accountId ?? (scheduleId ? undefined : first && field(first, "loanAccountId"));
      nav.register(loan ?? "all", undefined, scheduleId ? `schedules:${scheduleId}` : loan ? undefined : "schedules");
    },
  },
  "loans.repairs": {
    title: msg("Loans to review"),
    breadcrumb: [ATTENTION],
    open: (a, nav, group) => {
      const loans = memberIds(group, "loan", "loanAccountId");
      if (a.accountId || !loans) return withAccount("loan", (id, _a, n) => n.register(id))(a, nav);
      if (!loans.length) return { kind: "missing" };
      if (loans.length === 1) return void nav.register(loans[0]);
      // Only the loans the group lists.
      return { kind: "pickAccount", need: "loan", only: loans, then: (id) => (nav.register(id), opened) };
    },
  },
  // A bill's money is its category's: Budget shows exactly the bills' categories, under Underfunded.
  // Bills with no category to show (or no group read) open the forecast, where every bill is.
  "bills.funding": {
    title: msg("Bills to fund"),
    breadcrumb: [ATTENTION],
    open: (a, nav, group) => {
      const categories = memberIds(group, "funding", "categoryId");
      const uncategorized = group?.members.some((m) => m.kind === "funding" && !field(m, "categoryId"));
      if (!categories?.length || uncategorized) return report("forecast", "forecast")(a, nav);
      return categoryView("underfunded", "funding")(a, nav, group);
    },
  },
  "reports.forecast": { title: msg("Forecast gaps"), breadcrumb: [ATTENTION], open: report("forecast", "forecast") },
  "sync.review": { title: msg("Sync to review"), breadcrumb: [ATTENTION], open: (a, nav) => (a.handle && nav.attention("sync.review", a.handle) ? opened : { kind: "missing" }) },
  "imports.review": { title: msg("Imports to review"), breadcrumb: [ATTENTION], open: (a, nav) => (a.handle && nav.attention("imports.review", a.handle) ? opened : { kind: "missing" }) },
  "savedViews.repair": {
    title: msg("Saved views to repair"),
    breadcrumb: [ATTENTION],
    open: (a, nav) => (a.savedViewId ? nav.savedView(a.savedViewId, true) : !!a.handle && nav.attention("savedViews.repair", a.handle)) ? opened : { kind: "missing" },
  },
};

const isTour = (id: string): id is PageTour => id === "budget" || id === "transactions" || id === "accounts" || id === "reports";

/** What the window can do (registry capabilities), from what it has. */
export function desktopCapabilities(has: { cloud: boolean; billing: boolean; updates: boolean; assistant: boolean; bankSync: boolean; ibkr: boolean }): string[] {
  const out: string[] = [];
  if (has.assistant) out.push("assistant", "aiConnectors");
  if (has.cloud) out.push("cloudAccount");
  if (has.billing) out.push("billing");
  if (has.bankSync) out.push("bankSync");
  if (has.ibkr) out.push("ibkr");
  if (has.updates) out.push("updates");
  return out;
}

/**
 * The handler list sent in the context, titles and breadcrumbs in the language shown: only keys
 * this window can open now (with a budget or without, with the capability).
 */
export function handlerList(hasBudget: boolean, capabilities: string[]): HandlerInfo[] {
  return Object.entries(HANDLERS)
    .filter(([, h]) => (hasBudget || h.needsBudget === false) && (!h.capability || capabilities.includes(h.capability)))
    .map(([key, h]) => ({ key, title: t(h.title), ...(h.breadcrumb ? { breadcrumb: h.breadcrumb.map((b) => t(b)) } : {}) }));
}

/** Opens a destination through its handler. Unknown keys and keys this window can't open are missing. */
export function route(destination: SearchDestination, nav: SearchNav, group?: AttentionGroup): RouteResult {
  const handler = HANDLERS[destination.key];
  if (!handler || (!nav.hasBudget && handler.needsBudget !== false)) return { kind: "missing" };
  return handler.open(destination.args, nav, group) ?? opened;
}
