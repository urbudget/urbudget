//! The destination registry (plan section 2, "Destination coverage"; section 5, "Route checks").
//!
//! Every place search can open is one [`Spec`] with a stable id, the platforms that have it, the
//! capabilities it needs, the typed arguments it takes and an English title. Its familiar aliases,
//! in every language, live in the phrase catalog (`catalog/<lang>.json`), never here.
//!
//! Each client keeps a handler for every key its platform supports, or names the capability that
//! excludes it. `shared/fixtures/search-destinations.json` is this registry as JSON (written by
//! `UPDATE_FIXTURES=1 cargo test -p urbudget-core search::registry`); every client's route test
//! reads it, so a key without a handler fails that client's build.
//!
//! Opening a destination never acts: an action opens a reviewable form or picker.
use super::contract::{DestinationArgs, DestinationKey, GroupKind, Platform, SearchDestination};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The capability switches a client can declare (`SearchContext.capabilities`).
pub const CAPABILITIES: &[&str] = &[
    // The assistant is in this build.
    "assistant",
    // The urbudget.app account: sign-in, devices, recovery, the new sync.
    "cloudAccount",
    // Plan and subscription management.
    "billing",
    // SimpleFIN bank connections.
    "bankSync",
    // Interactive Brokers.
    "ibkr",
    // In-app update controls (direct downloads; not a store build).
    "updates",
    // Home screen widgets.
    "widgets",
    // Bank messages (SMS) on Android.
    "bankMessages",
    // AI connectors (MCP) on desktop.
    "aiConnectors",
];

/// A destination's argument names, as `DestinationArgs` spells them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Arg {
    AccountId,
    CategoryId,
    SubcategoryId,
    Group,
    Month,
    From,
    To,
    TransactionId,
    LineKeys,
    TransactionIds,
    Payee,
    ScheduleId,
    DueDate,
    Symbol,
    SavedViewId,
    LearnKind,
    LearnId,
    Anchor,
    Handle,
    Filters,
    Text,
    Revision,
}

/// How a destination is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A page or section, found by its name.
    Page,
    /// A setting, found by its name; opens with its anchor in view.
    Setting,
    /// A reviewable form or picker, found by its name. Search never runs it.
    Action,
    /// A register filter, found by its name.
    Filter,
    /// A record's place: reached only from a record row, with its ids.
    Record,
    /// A Learn item, reached from a Learn row.
    Learn,
}

/// One registered destination.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    pub id: &'static str,
    pub group: GroupKind,
    /// The plan's coverage area ("reports", "budget", "accounts", "loans", "payees", "imports",
    /// "account", "library", "settings", "learn", "transactions", "attention", "schedules").
    pub area: &'static str,
    pub kind: Kind,
    pub platforms: &'static [Platform],
    pub capabilities: &'static [&'static str],
    pub required: &'static [Arg],
    pub optional: &'static [Arg],
    /// English title. Clients show their own visible title (`HandlerInfo.title`); this is the
    /// fallback for matching.
    pub title: &'static str,
}

const ALL: &[Platform] = &[Platform::Desktop, Platform::Ios, Platform::Android];
const DESKTOP: &[Platform] = &[Platform::Desktop];
const PHONES: &[Platform] = &[Platform::Ios, Platform::Android];
const NOT_ANDROID: &[Platform] = &[Platform::Desktop, Platform::Ios];
const ANDROID: &[Platform] = &[Platform::Android];
const NONE: &[Arg] = &[];
const NO_CAPS: &[&str] = &[];

use Arg as A;
use GroupKind::{Accounts as GAccounts, Attention as GAttention, Bills as GBills, Categories as GCategories, GoTo, Holdings as GHoldings, Learn as GLearn, Loans as GLoans, Payees as GPayees, SavedViews as GSavedViews, Transactions as GTransactions};
use Kind::{Action, Filter, Learn, Page, Record, Setting};

#[allow(clippy::too_many_arguments)]
const fn spec(
    id: &'static str,
    group: GroupKind,
    area: &'static str,
    kind: Kind,
    platforms: &'static [Platform],
    capabilities: &'static [&'static str],
    required: &'static [Arg],
    optional: &'static [Arg],
    title: &'static str,
) -> Spec {
    Spec { id, group, area, kind, platforms, capabilities, required, optional, title }
}

const PERIOD: &[Arg] = &[A::From, A::To, A::CategoryId, A::SubcategoryId, A::AccountId];
const PERIOD_ONLY: &[Arg] = &[A::From, A::To];

/// Every destination, in the coverage table's order.
pub static SPECS: &[Spec] = &[
    // Reports: Overview and the 15 report views (desktop/src/Reports.tsx ids).
    spec("reports.overview", GoTo, "reports", Page, ALL, NO_CAPS, NONE, NONE, "Reports"),
    spec("report.spending.categories", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD, "Spending by category"),
    spec("report.spending.payees", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD, "Spending by payee"),
    spec("report.spending.trends", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD, "Spending over time"),
    spec("report.spending.calendar", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD, "Spending calendar"),
    spec("report.income.incomeExpense", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD, "Income vs. spending"),
    spec("report.income.sources", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD_ONLY, "Income sources"),
    spec("report.income.cashflow", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD, "In and out"),
    spec("report.networth.networth", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD_ONLY, "Net worth over time"),
    spec("report.networth.balances", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD_ONLY, "Net worth by account"),
    spec("report.balance.balance", GoTo, "reports", Page, ALL, NO_CAPS, NONE, &[A::Month], "Balance sheet"),
    spec("report.investments.performance", GoTo, "reports", Page, ALL, NO_CAPS, NONE, &[A::From, A::To, A::AccountId], "Investment performance"),
    spec("report.investments.allocation", GoTo, "reports", Page, ALL, NO_CAPS, NONE, &[A::AccountId], "Investment allocation"),
    spec("report.investments.earnings", GoTo, "reports", Page, ALL, NO_CAPS, NONE, &[A::From, A::To, A::AccountId], "Investment income and costs"),
    spec("report.forecast.forecast", GoTo, "reports", Page, ALL, NO_CAPS, NONE, NONE, "Forecast balances"),
    spec("report.forecast.age", GoTo, "reports", Page, ALL, NO_CAPS, NONE, PERIOD_ONLY, "Cash age"),
    // Budget.
    spec("budget.month", GoTo, "budget", Page, ALL, NO_CAPS, NONE, &[A::Month], "Budget"),
    spec("budget.unassigned", GoTo, "budget", Page, ALL, NO_CAPS, NONE, &[A::Month], "Unassigned"),
    spec("budget.moves", GoTo, "budget", Page, ALL, NO_CAPS, NONE, &[A::Month, A::CategoryId], "Movement history"),
    spec("budget.moveMoney", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::Month, A::CategoryId], "Move money"),
    spec("budget.undo", GoTo, "budget", Action, ALL, NO_CAPS, NONE, NONE, "Undo"),
    spec("budget.redo", GoTo, "budget", Action, ALL, NO_CAPS, NONE, NONE, "Redo"),
    spec("budget.quickAssign", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::Month], "Quick assign"),
    spec("budget.reduceOverfunding", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::Month], "Reduce overfunding"),
    spec("budget.onlyAvailable", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::Month, A::CategoryId], "Only use available money"),
    spec("budget.snooze", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::CategoryId, A::Month], "Snooze a target"),
    spec("budget.newGroup", GoTo, "budget", Action, ALL, NO_CAPS, NONE, NONE, "New group"),
    spec("budget.newCategory", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::Group], "New category"),
    spec("budget.subcategories", GoTo, "budget", Action, ALL, NO_CAPS, NONE, &[A::CategoryId], "Manage subcategories"),
    spec("budget.forecastTreatment", GoTo, "budget", Setting, ALL, NO_CAPS, NONE, &[A::CategoryId], "Forecast treatment"),
    spec("budget.hiddenGroup", GoTo, "budget", Page, DESKTOP, NO_CAPS, NONE, NONE, "Hidden categories"),
    spec("budget.category", GCategories, "budget", Record, ALL, NO_CAPS, &[A::CategoryId], &[A::Month, A::SubcategoryId], "Category"),
    spec("budget.group", GCategories, "budget", Record, ALL, NO_CAPS, &[A::Group], &[A::Month], "Group"),
    spec("budget.categoryActivity", GCategories, "budget", Record, ALL, NO_CAPS, &[A::CategoryId], &[A::Month, A::SubcategoryId, A::From, A::To], "Activity"),
    spec("budget.explain", GCategories, "budget", Record, ALL, NO_CAPS, NONE, &[A::CategoryId, A::Month], "How it adds up"),
    spec("budget.target", GCategories, "budget", Record, ALL, NO_CAPS, &[A::CategoryId], &[A::Month], "Target"),
    spec("budget.categoryNote", GCategories, "budget", Record, ALL, NO_CAPS, &[A::CategoryId], NONE, "Category note"),
    // Accounts and entry.
    spec("accounts.add", GoTo, "accounts", Action, ALL, NO_CAPS, NONE, NONE, "Add account"),
    spec("accounts.closeReopen", GoTo, "accounts", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Close or reopen an account"),
    spec("accounts.edit", GoTo, "accounts", Setting, ALL, NO_CAPS, NONE, &[A::AccountId, A::Anchor], "Edit account"),
    // Desktop has no setting for it (check S11).
    spec("accounts.reconciledConfirm", GoTo, "accounts", Setting, PHONES, NO_CAPS, NONE, &[A::AccountId], "Confirm changes to reconciled entries"),
    spec("accounts.register", GAccounts, "accounts", Record, ALL, NO_CAPS, &[A::AccountId], NONE, "Account"),
    spec("accounts.note", GAccounts, "accounts", Record, ALL, NO_CAPS, &[A::AccountId], NONE, "Account note"),
    spec("accounts.cardPayment", GoTo, "accounts", Page, ALL, NO_CAPS, NONE, &[A::AccountId], "Card payment"),
    spec("accounts.payCard", GoTo, "accounts", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Pay a card"),
    spec("accounts.reconcile", GoTo, "accounts", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Reconcile"),
    spec("transactions.add", GoTo, "transactions", Action, ALL, NO_CAPS, NONE, &[A::AccountId, A::CategoryId, A::Payee], "Add transaction"),
    spec("transactions.addIncome", GoTo, "transactions", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Add income"),
    spec("transactions.transfer", GoTo, "transactions", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Transfer"),
    spec("transactions.all", GoTo, "transactions", Page, ALL, NO_CAPS, NONE, NONE, "Transactions"),
    spec("transactions.focus", GTransactions, "transactions", Record, ALL, NO_CAPS, &[A::TransactionId], &[A::AccountId, A::LineKeys, A::Revision], "Transaction"),
    spec("transactions.query", GTransactions, "transactions", Record, ALL, NO_CAPS, NONE, &[A::Text, A::Filters, A::TransactionIds, A::LineKeys, A::AccountId, A::Revision], "Matching transactions"),
    // `to`: the day the shared set counts through (`attention::needs_category`), so the list is
    // what was counted; the register's own chip finds later entries too.
    spec("transactions.needsCategory", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId, A::To], "Needs a category"),
    // Unapproved and Flagged are counted through the as-of day too (`attention.rs`): `to` dates
    // their lists the same way.
    spec("transactions.unapproved", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId, A::To], "Unapproved"),
    spec("transactions.flagged", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId, A::To], "Flagged"),
    spec("transactions.splits", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId], "Split transactions"),
    spec("transactions.inflow", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId], "Money in"),
    spec("transactions.outflow", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId], "Money out"),
    spec("transactions.transfers", GoTo, "transactions", Filter, ALL, NO_CAPS, NONE, &[A::AccountId], "Transfers"),
    spec("transactions.savedView", GSavedViews, "transactions", Record, ALL, NO_CAPS, &[A::SavedViewId], NONE, "Saved view"),
    spec("transactions.savedViewRepair", GSavedViews, "transactions", Record, ALL, NO_CAPS, &[A::SavedViewId], NONE, "Repair saved view"),
    spec("payees.history", GPayees, "payees", Record, ALL, NO_CAPS, &[A::Payee], &[A::AccountId], "Payee history"),
    // Bills and schedules.
    spec("schedules.list", GoTo, "schedules", Page, ALL, NO_CAPS, NONE, &[A::AccountId], "Scheduled"),
    spec("schedules.template", GBills, "schedules", Record, ALL, NO_CAPS, &[A::ScheduleId], &[A::AccountId], "Scheduled transaction"),
    spec("schedules.occurrence", GBills, "schedules", Record, ALL, NO_CAPS, &[A::ScheduleId, A::DueDate], &[A::AccountId], "Scheduled date"),
    // Loans.
    spec("loans.details", GLoans, "loans", Record, ALL, NO_CAPS, &[A::AccountId], NONE, "Loan details"),
    spec("loans.setup", GoTo, "loans", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Set up a payoff plan"),
    spec("loans.editPlan", GoTo, "loans", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Edit payoff plan"),
    spec("loans.recordPayment", GoTo, "loans", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Record a loan payment"),
    spec("loans.changePayment", GoTo, "loans", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Change the monthly payment"),
    spec("loans.scenario", GoTo, "loans", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Try a one-off payment"),
    spec("loans.compare", GoTo, "loans", Page, ALL, NO_CAPS, NONE, NONE, "Compare loans"),
    // Payees and investments.
    spec("payees.rules", GoTo, "payees", Page, ALL, NO_CAPS, NONE, &[A::Payee], "Payees & rules"),
    spec("payees.bankNames", GoTo, "payees", Page, NOT_ANDROID, NO_CAPS, NONE, &[A::Payee], "Bank names"),
    // Desktop names flags only from a row's flag menu (check S11).
    spec("settings.flagNames", GoTo, "payees", Setting, PHONES, NO_CAPS, NONE, NONE, "Flag names"),
    spec("investments.holding", GHoldings, "investments", Record, ALL, NO_CAPS, &[A::AccountId, A::Symbol], NONE, "Holding"),
    spec("investments.currencies", GHoldings, "investments", Record, ALL, NO_CAPS, &[A::AccountId], NONE, "Currency balances"),
    // Desktop shows no pending investment activity (check S11).
    spec("investments.pending", GHoldings, "investments", Record, PHONES, NO_CAPS, &[A::AccountId], NONE, "Pending investment activity"),
    // Imports and connections.
    spec("imports.bankFile", GoTo, "imports", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Import bank file"),
    spec("imports.bankSync", GoTo, "imports", Page, ALL, &["bankSync"], NONE, NONE, "Bank connections"),
    spec("imports.simplefin", GoTo, "imports", Page, ALL, &["bankSync"], NONE, NONE, "SimpleFIN"),
    spec("imports.ibkr", GoTo, "imports", Page, ALL, &["ibkr"], NONE, NONE, "Interactive Brokers"),
    spec("imports.ynab", GoTo, "imports", Action, ALL, NO_CAPS, NONE, NONE, "Import from YNAB"),
    spec("imports.syncConflicts", GoTo, "imports", Page, ALL, NO_CAPS, NONE, NONE, "Sync conflicts"),
    spec("imports.bankMessages", GoTo, "imports", Page, ANDROID, &["bankMessages"], NONE, NONE, "Bank messages"),
    // Account and sync.
    spec("account.settings", GoTo, "account", Page, ALL, &["cloudAccount"], NONE, NONE, "Account"),
    spec("account.devices", GoTo, "account", Page, ALL, &["cloudAccount"], NONE, NONE, "Devices"),
    spec("account.recovery", GoTo, "account", Setting, ALL, &["cloudAccount"], NONE, NONE, "Recovery"),
    spec("account.moveSync", GoTo, "account", Action, ALL, &["cloudAccount"], NONE, NONE, "Move to the new sync"),
    spec("account.sync", GoTo, "account", Page, ALL, &["cloudAccount"], NONE, NONE, "Sync"),
    spec("account.billing", GoTo, "account", Page, ALL, &["billing"], NONE, NONE, "Plan"),
    spec("account.delete", GoTo, "account", Setting, ALL, &["cloudAccount"], NONE, NONE, "Delete account"),
    // Library and data.
    spec("library.open", GoTo, "library", Page, ALL, NO_CAPS, NONE, NONE, "Budgets"),
    spec("library.create", GoTo, "library", Action, ALL, NO_CAPS, NONE, NONE, "New budget"),
    spec("library.practice", GoTo, "library", Action, ALL, NO_CAPS, NONE, NONE, "Practice budget"),
    spec("library.freshStart", GoTo, "library", Action, ALL, NO_CAPS, NONE, NONE, "Start over"),
    spec("library.trash", GoTo, "library", Page, ALL, NO_CAPS, NONE, NONE, "Trash"),
    spec("data.backups", GoTo, "library", Page, ALL, NO_CAPS, NONE, NONE, "Backups"),
    spec("data.backupRetention", GoTo, "library", Setting, ALL, NO_CAPS, NONE, NONE, "Backup retention"),
    spec("export.register", GoTo, "library", Action, ALL, NO_CAPS, NONE, &[A::AccountId], "Export transactions"),
    spec("export.report", GoTo, "library", Action, ALL, NO_CAPS, NONE, NONE, "Export a report"),
    spec("export.ynabPlan", GoTo, "library", Action, NOT_ANDROID, NO_CAPS, NONE, NONE, "Export the plan for YNAB"),
    spec("export.ynab", GoTo, "library", Action, NOT_ANDROID, NO_CAPS, NONE, NONE, "Export for YNAB"),
    spec("export.budget", GoTo, "library", Action, ALL, NO_CAPS, NONE, NONE, "Full backup file"),
    // App settings.
    spec("settings.theme", GoTo, "settings", Setting, ALL, NO_CAPS, NONE, NONE, "Theme"),
    spec("settings.language", GoTo, "settings", Setting, ALL, NO_CAPS, NONE, NONE, "Language"),
    spec("settings.currency", GoTo, "settings", Setting, ALL, NO_CAPS, NONE, NONE, "Currency"),
    spec("settings.numberFormat", GoTo, "settings", Setting, ALL, NO_CAPS, NONE, NONE, "Number format"),
    spec("settings.dateFormat", GoTo, "settings", Setting, ALL, NO_CAPS, NONE, NONE, "Date format"),
    spec("settings.hideAmounts", GoTo, "settings", Setting, ALL, NO_CAPS, NONE, NONE, "Hide amounts in the app"),
    spec("settings.feedback", GoTo, "settings", Action, ALL, NO_CAPS, NONE, NONE, "Send feedback"),
    spec("settings.shortcuts", GoTo, "settings", Page, DESKTOP, NO_CAPS, NONE, NONE, "Keyboard shortcuts"),
    spec("settings.resetLayout", GoTo, "settings", Action, DESKTOP, NO_CAPS, NONE, NONE, "Reset layout"),
    spec("settings.updates", GoTo, "settings", Setting, DESKTOP, &["updates"], NONE, NONE, "Updates"),
    spec("settings.aiConnectors", GoTo, "settings", Setting, DESKTOP, &["aiConnectors"], NONE, NONE, "AI connectors"),
    spec("settings.widgets", GoTo, "settings", Setting, PHONES, &["widgets"], NONE, NONE, "Widgets"),
    spec("settings.dueWithin", GoTo, "settings", Setting, PHONES, NO_CAPS, NONE, NONE, "Due within"),
    spec("assistant.open", GoTo, "settings", Page, ALL, &["assistant"], NONE, NONE, "Assistant"),
    spec("assistant.settings", GoTo, "settings", Setting, ALL, &["assistant"], NONE, NONE, "Assistant settings"),
    // Learn and help.
    spec("learn.home", GLearn, "learn", Page, ALL, NO_CAPS, NONE, NONE, "Learn"),
    spec("learn.startHere", GLearn, "learn", Page, ALL, NO_CAPS, NONE, NONE, "Start here"),
    spec("learn.item", GLearn, "learn", Learn, ALL, NO_CAPS, &[A::LearnKind, A::LearnId], NONE, "Learn"),
    // Desktop's Learn has no First month section (check S11).
    spec("learn.milestones", GLearn, "learn", Page, PHONES, NO_CAPS, NONE, NONE, "First month"),
    spec("learn.checkin", GLearn, "learn", Page, ALL, NO_CAPS, NONE, NONE, "Weekly check-in"),
    spec("learn.checkinReminder", GLearn, "learn", Setting, PHONES, NO_CAPS, NONE, NONE, "Check-in reminder"),
    spec("help.contextual", GLearn, "learn", Page, ALL, NO_CAPS, NONE, &[A::Anchor], "Help"),
    // What needs attention.
    spec("attention.overview", GAttention, "attention", Page, ALL, NO_CAPS, NONE, NONE, "What needs attention"),
    // Each attention group opens exactly its members (`attention::destination`): the budget's
    // own groups by these keys and the needsCategory, unapproved and flagged filters above; a
    // client's groups by its opaque handle, which that client revalidates on opening.
    spec("budget.overspent", GAttention, "attention", Filter, ALL, NO_CAPS, NONE, &[A::Month], "Overspent categories"),
    spec("budget.underfunded", GAttention, "attention", Filter, ALL, NO_CAPS, NONE, &[A::Month], "Underfunded categories"),
    spec("schedules.missed", GAttention, "attention", Filter, ALL, NO_CAPS, NONE, &[A::ScheduleId, A::AccountId], "Missed payments"),
    spec("loans.repairs", GAttention, "attention", Filter, ALL, NO_CAPS, NONE, &[A::AccountId], "Loans to review"),
    spec("bills.funding", GAttention, "attention", Filter, ALL, NO_CAPS, NONE, &[A::From, A::To], "Bills to fund"),
    spec("reports.forecast", GAttention, "attention", Filter, ALL, NO_CAPS, NONE, &[A::AccountId], "Forecast gaps"),
    spec("sync.review", GAttention, "attention", Record, ALL, NO_CAPS, &[A::Handle], NONE, "Sync to review"),
    spec("imports.review", GAttention, "attention", Record, ALL, NO_CAPS, &[A::Handle], NONE, "Imports to review"),
    spec("savedViews.repair", GAttention, "attention", Record, ALL, NO_CAPS, &[A::Handle], &[A::SavedViewId], "Saved views to repair"),
    spec("bankMessages.pending", GAttention, "attention", Record, ANDROID, &["bankMessages"], &[A::Handle], NONE, "Bank messages to review"),
];

/// Arguments a destination needs on one platform though the others open it without them. The
/// desktop has movement history, snoozing and forecast treatment only on a category (check S11),
/// so it is never offered them by name alone. Search offers them with a category instead: a
/// category row's links, an answer that names it, and a query that names both ("snooze rent",
/// "rent forecast treatment"; [`Spec::on_a_category`]).
pub const NEEDS_ON: &[(&str, Platform, &[Arg])] = &[
    ("budget.moves", Platform::Desktop, &[A::CategoryId]),
    ("budget.snooze", Platform::Desktop, &[A::CategoryId]),
    ("budget.forecastTreatment", Platform::Desktop, &[A::CategoryId]),
];

const NOT_IOS: &[Platform] = &[Platform::Desktop, Platform::Android];

/// What opens with no budget (Welcome, an empty library), on the platforms named: the library,
/// Learn, the app's own settings and, where it's a page outside any budget, the cloud account.
/// Every other destination is the open budget's (its records, pages, forms, reports, imports,
/// exports, formats and flags) and needs one: with `Access::NoBudget` search never offers it in
/// Go to (`Spec::needs_budget`; exported as `withoutBudget`, absent when it needs a budget
/// everywhere). A client still sends only the handlers it can open (`HandlerInfo`).
pub const WITHOUT_BUDGET: &[(&str, &[Platform])] = &[
    ("library.open", ALL),
    ("library.create", ALL),
    ("library.practice", ALL),
    ("library.trash", ALL),
    ("learn.home", ALL),
    ("learn.startHere", ALL),
    ("learn.item", ALL),
    ("settings.theme", ALL),
    ("settings.language", ALL),
    ("settings.hideAmounts", ALL),
    ("settings.feedback", ALL),
    // Account & sync is a page of its own before there's a budget on the desktop and Android; on
    // iPhone and iPad it's under More, inside a budget.
    ("account.settings", NOT_IOS),
    ("account.devices", NOT_IOS),
    ("account.recovery", NOT_IOS),
    ("account.moveSync", NOT_IOS),
    ("account.sync", NOT_IOS),
    ("account.billing", NOT_IOS),
    ("account.delete", NOT_IOS),
];

/// The registry, by id.
pub fn by_id() -> &'static HashMap<&'static str, &'static Spec> {
    static MAP: OnceLock<HashMap<&'static str, &'static Spec>> = OnceLock::new();
    MAP.get_or_init(|| SPECS.iter().map(|s| (s.id, s)).collect())
}

pub fn get(key: &str) -> Option<&'static Spec> {
    by_id().get(key).copied()
}

impl Spec {
    pub fn on(&self, platform: Platform) -> bool {
        self.platforms.contains(&platform)
    }
    /// Whether a client with these capabilities on this platform may be offered it.
    pub fn offered(&self, platform: Platform, has: impl Fn(&str) -> bool) -> bool {
        self.on(platform) && self.capabilities.iter().all(|c| has(c))
    }
    /// Found by typing its name (not only from a record row).
    pub fn listed(&self) -> bool {
        !matches!(self.kind, Kind::Record | Kind::Learn)
    }
    /// What it needs on `platform` beyond its own required arguments ([`NEEDS_ON`]).
    pub fn needs_on(&self, platform: Platform) -> &'static [Arg] {
        NEEDS_ON.iter().find(|(id, p, _)| *id == self.id && *p == platform).map_or(&[], |(_, _, args)| args)
    }
    /// A place that is a category's on some platform ([`NEEDS_ON`]): offered with one when a
    /// query names both.
    pub fn on_a_category(&self) -> bool {
        NEEDS_ON.iter().any(|(id, _, args)| *id == self.id && args.contains(&A::CategoryId))
    }
    /// Whether it needs an open budget on `platform` ([`WITHOUT_BUDGET`]).
    pub fn needs_budget(&self, platform: Platform) -> bool {
        !WITHOUT_BUDGET.iter().any(|(id, on)| *id == self.id && on.contains(&platform))
    }
    /// Whether `d` has what this platform needs to land on a control.
    pub fn complete_on(&self, platform: Platform, d: &SearchDestination) -> bool {
        let given = present(&d.args);
        self.needs_on(platform).iter().all(|a| given.contains(a))
    }
}

fn present(args: &DestinationArgs) -> Vec<Arg> {
    let mut out = vec![];
    let mut put = |set: bool, arg: Arg| if set { out.push(arg) };
    put(args.account_id.is_some(), A::AccountId);
    put(args.category_id.is_some(), A::CategoryId);
    put(args.subcategory_id.is_some(), A::SubcategoryId);
    put(args.group.is_some(), A::Group);
    put(args.month.is_some(), A::Month);
    put(args.from.is_some(), A::From);
    put(args.to.is_some(), A::To);
    put(args.transaction_id.is_some(), A::TransactionId);
    put(!args.line_keys.is_empty(), A::LineKeys);
    put(args.transaction_ids.is_some(), A::TransactionIds);
    put(args.payee.is_some(), A::Payee);
    put(args.schedule_id.is_some(), A::ScheduleId);
    put(args.due_date.is_some(), A::DueDate);
    put(args.symbol.is_some(), A::Symbol);
    put(args.saved_view_id.is_some(), A::SavedViewId);
    put(args.learn_kind.is_some(), A::LearnKind);
    put(args.learn_id.is_some(), A::LearnId);
    put(args.anchor.is_some(), A::Anchor);
    put(args.handle.is_some(), A::Handle);
    put(!args.filters.is_empty(), A::Filters);
    put(args.text.is_some(), A::Text);
    put(args.revision.is_some(), A::Revision);
    out
}

/// Refuses a destination whose key isn't registered or whose arguments don't match its spec.
pub fn check(d: &SearchDestination) -> Result<&'static Spec, String> {
    let bad = |why: String| format!("{} {why}", super::contract::errors::BAD_DESTINATION);
    let spec = get(d.key.as_str()).ok_or_else(|| bad(format!("unknown key {}", d.key.as_str())))?;
    let given = present(&d.args);
    if let Some(missing) = spec.required.iter().find(|a| !given.contains(a)) {
        return Err(bad(format!("{} needs {missing:?}", spec.id)));
    }
    if let Some(extra) = given.iter().find(|a| !spec.required.contains(a) && !spec.optional.contains(a)) {
        return Err(bad(format!("{} doesn't take {extra:?}", spec.id)));
    }
    Ok(spec)
}

/// A destination for `key` with `args`. Debug builds check the spec (a wrong route is a bug).
pub fn to(key: &str, args: DestinationArgs) -> SearchDestination {
    let d = SearchDestination { key: DestinationKey::new(key), args };
    debug_assert!(check(&d).is_ok(), "{:?}", check(&d).err());
    d
}

/// An answer's "see these transactions": a temporary register view of exactly `ids` (the
/// answer's contributions, `[]` when there are none) and their contributing lines, read at
/// `revision`. No filters: the ids are the whole membership.
pub fn contributions(ids: Vec<String>, line_keys: Vec<String>, revision: &str) -> SearchDestination {
    to("transactions.query", DestinationArgs { transaction_ids: Some(ids), line_keys, revision: Some(revision.to_owned()), ..Default::default() })
}

/// The registry as clients read it: every spec with its English aliases from the phrase catalog.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub contract: u32,
    pub catalog_version: u32,
    pub capabilities: &'static [&'static str],
    pub destinations: Vec<ExportedSpec>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedSpec {
    #[serde(flatten)]
    pub spec: &'static Spec,
    pub aliases: Vec<String>,
    /// [`NEEDS_ON`]: by platform, what it needs there beyond `required`. Absent when nothing.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub required_on: std::collections::BTreeMap<Platform, &'static [Arg]>,
    /// [`WITHOUT_BUDGET`]: the platforms where it opens with no budget. Absent: it needs one on
    /// every platform, and isn't offered with `access: noBudget`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without_budget: Vec<Platform>,
}

pub fn export() -> Export {
    let english = super::intents::catalog(crate::i18n::Language::English);
    Export {
        contract: super::contract::CONTRACT_VERSION,
        catalog_version: english.version,
        capabilities: CAPABILITIES,
        destinations: SPECS
            .iter()
            .map(|spec| ExportedSpec {
                spec,
                aliases: english.destinations.get(spec.id).cloned().unwrap_or_default(),
                required_on: Platform::ALL.into_iter().filter(|p| !spec.needs_on(*p).is_empty()).map(|p| (p, spec.needs_on(p))).collect(),
                without_budget: spec.platforms.iter().copied().filter(|p| !spec.needs_budget(*p)).collect(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const FIXTURE: &str = "../../shared/fixtures/search-destinations.json";

    #[test]
    fn ids_are_unique_and_capabilities_known() {
        let mut seen = HashSet::new();
        for s in SPECS {
            assert!(seen.insert(s.id), "duplicate {}", s.id);
            assert!(!s.platforms.is_empty(), "{} has no platform", s.id);
            for c in s.capabilities {
                assert!(CAPABILITIES.contains(c), "{} needs unknown capability {c}", s.id);
            }
            for a in s.required {
                assert!(!s.optional.contains(a), "{} lists {a:?} twice", s.id);
            }
        }
    }

    #[test]
    fn the_coverage_table_is_registered() {
        // Reports: Overview and 15 views.
        assert_eq!(SPECS.iter().filter(|s| s.id.starts_with("report.")).count(), 15);
        assert!(get("reports.overview").is_some());
        // "Move funds" and "Move money" are one key (their aliases are in the catalog).
        assert_eq!(SPECS.iter().filter(|s| s.id.contains("move") && s.area == "budget" && s.kind == Kind::Action).count(), 1);
        // Android has no bank names and no Plan or YNAB export; bank messages are Android's alone.
        for id in ["payees.bankNames", "export.ynabPlan", "export.ynab"] {
            assert!(!get(id).unwrap().on(Platform::Android), "{id}");
            assert!(get(id).unwrap().on(Platform::Desktop) && get(id).unwrap().on(Platform::Ios), "{id}");
        }
        assert_eq!(get("imports.bankMessages").unwrap().platforms, &[Platform::Android]);
        // Desktop alone: Hidden group, shortcuts, reset layout, updates, AI connectors.
        for id in ["budget.hiddenGroup", "settings.shortcuts", "settings.resetLayout", "settings.updates", "settings.aiConnectors"] {
            assert_eq!(get(id).unwrap().platforms, &[Platform::Desktop], "{id}");
        }
        // Phones alone: widgets, Due within, check-in reminder.
        for id in ["settings.widgets", "settings.dueWithin", "learn.checkinReminder"] {
            assert_eq!(get(id).unwrap().platforms, &[Platform::Ios, Platform::Android], "{id}");
        }
    }

    #[test]
    fn an_answer_with_no_contributions_opens_an_empty_view() {
        let d = contributions(vec![], vec![], "token-1");
        let json = serde_json::to_value(&d).unwrap();
        assert_eq!(json["key"], "transactions.query");
        assert_eq!(json["args"]["transactionIds"], serde_json::json!([]));
        assert!(json["args"].get("filters").is_none(), "{json}");
        assert!(check(&d).is_ok());
        // Absent ids stay absent: no id restriction.
        let open = serde_json::to_value(to("transactions.query", DestinationArgs { text: Some("maple".into()), ..Default::default() })).unwrap();
        assert!(open["args"].get("transactionIds").is_none());
        let back: SearchDestination = serde_json::from_value(json).unwrap();
        assert_eq!(back.args.transaction_ids, Some(vec![]));
    }

    #[test]
    fn arguments_are_checked() {
        let ok = SearchDestination { key: DestinationKey::new("accounts.register"), args: DestinationArgs { account_id: Some("a".into()), ..Default::default() } };
        assert!(check(&ok).is_ok());
        let missing = SearchDestination { key: DestinationKey::new("accounts.register"), args: DestinationArgs::default() };
        assert!(check(&missing).unwrap_err().starts_with(super::super::contract::errors::BAD_DESTINATION));
        let extra = SearchDestination { key: DestinationKey::new("settings.theme"), args: DestinationArgs { account_id: Some("a".into()), ..Default::default() } };
        assert!(check(&extra).is_err());
        let unknown = SearchDestination { key: DestinationKey::new("nowhere"), args: DestinationArgs::default() };
        assert!(check(&unknown).is_err());
    }

    /// The exported registry clients test their handler lists against. `UPDATE_FIXTURES=1`
    /// writes it after a deliberate change.
    #[test]
    fn the_exported_registry_matches_the_shared_fixture() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
        let generated = serde_json::to_string_pretty(&export()).unwrap() + "\n";
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::write(&path, &generated).unwrap();
        }
        let saved = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(saved, generated, "UPDATE_FIXTURES=1 after a deliberate change to the registry or the English catalog");
    }
}
