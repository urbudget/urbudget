//! Search UrBudget's wire contract (Request 57; plan section 5, "One query from input to
//! destination"). Everything a client sends to search and everything it gets back is one of these
//! types, serialized camelCase. The prose contract with examples is
//! `docs/plans/2026-12-17-search-review/contract.md`.
//!
//! Rules every type here keeps:
//! - **No route by label.** A result opens through a registered [`DestinationKey`] and typed
//!   [`DestinationArgs`], never a title, raw text or list position.
//! - **Amounts are integer hundredths.** The engine never formats money; each client formats and
//!   masks (Hide amounts) on its own side.
//! - **Every reply is bound** to its session, context key, language epoch and request number. A
//!   client drops any reply whose binding isn't its latest request's.
//! - **Private rows need access.** With [`Access::UpdateRequired`] or [`Access::NoBudget`] a page
//!   has no budget rows, calculations or answers: only app destinations and Learn.
use crate::calendar::CalculationContext;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The version of this contract. Clients send it in `search_open`; a mismatch is refused.
pub const CONTRACT_VERSION: u32 = 2;
/// The most rows one group returns in a page, whatever `pageSize` asks.
pub const MAX_PAGE_SIZE: u32 = 200;
/// Rows per group in All before the group is expanded (plan section 3, "Type").
pub const ALL_GROUP_ROWS: usize = 3;

/// Which app is asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Desktop,
    Ios,
    Android,
}
impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Desktop, Platform::Ios, Platform::Android];
    /// The Learn catalog this app shows (guide/content.rs).
    pub fn learn(self) -> crate::guide::content::Platform {
        match self {
            Platform::Desktop => crate::guide::content::Platform::Desktop,
            Platform::Ios => crate::guide::content::Platform::Iphone,
            Platform::Android => crate::guide::content::Platform::Android,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Platform::Desktop => "desktop",
            Platform::Ios => "ios",
            Platform::Android => "android",
        }
    }
}

/// What search may read of the active budget (plan section 6, "Scope").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    /// An ordinary budget this build can read and write.
    Open,
    /// The practice budget: searchable like any other, and as disposable.
    Practice,
    /// A newer UrBudget made the active budget (`Listing.update_required`): no private rows,
    /// calculations or answers; help and update options only.
    UpdateRequired,
    /// No budget open (Welcome, empty library): setup and guidance only.
    #[default]
    NoBudget,
}
impl Access {
    /// Whether the budget's own records may be indexed and shown.
    pub fn private_rows(self) -> bool {
        matches!(self, Access::Open | Access::Practice)
    }
}

/// Which budget, at which saved revision and which window draft, a session indexes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetIdentity {
    /// The library's budget id (`Store::id`).
    pub id: String,
    /// The committed save token (`{budget}:{revision}:{data_version}`).
    pub token: String,
    /// The client's draft counter: desktop bumps it whenever the window's draft changes before a
    /// commit. Phones send 0 (their draft is always the committed budget).
    #[serde(default)]
    pub draft_generation: u64,
}

/// Display formats the engine must read the person's input in. Absent fields come from the
/// budget (`numberFormat`, `dateFormat`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Formatting {
    /// "iso", "dmy", "mdy" or "dmmmy", as the budget stores `dateFormat`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_format: Option<String>,
    /// "." or ",", as the budget stores `numberFormat.decimal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimal: Option<String>,
}

/// The device's privacy policy (plan section 6, "Hide amounts", "Personal text").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Privacy {
    /// Hide amounts in the app is on: memo excerpts are withheld (a row says only that its memo
    /// matched). Amounts still match and are still returned; the client masks them.
    #[serde(default)]
    pub hide_amounts: bool,
}

/// A destination this client can open, with its own visible title and breadcrumb in its UI
/// language. Search shows these, not the registry's English titles.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandlerInfo {
    pub key: DestinationKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breadcrumb: Vec<String>,
}

/// Where the person opened search from, for contextual suggestions and tie-breaking.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageContext {
    /// "budget", "transactions", "accounts", "reports", "learn", "settings", "more", "assistant",
    /// "payees", "welcome" or another page id the client uses.
    #[serde(default)]
    pub page: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
}

/// Everything a search depends on besides the typed text (plan section 5 table, `SearchContext`).
/// A reply is bound to [`SearchContext::key`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchContext {
    /// The scene (iOS), activity window (Android) or webview window (desktop): one session each.
    pub scene: String,
    /// The local profile (desktop and phones keep one; "" is the default profile).
    #[serde(default)]
    pub profile: String,
    /// The active budget; None with no budget open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<BudgetIdentity>,
    pub access: Access,
    pub platform: Platform,
    /// Feature switches this build has (see `registry::CAPABILITIES`). A destination that needs a
    /// capability the client lacks is never offered.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Destinations this client can open, with their visible titles.
    #[serde(default)]
    pub handlers: Vec<HandlerInfo>,
    /// The UI language captured when the request was made ("en", "ar", "zh-Hant"...).
    pub language: String,
    /// The attention summary's revision the client last supplied (`ClientAttentionState`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention_revision: Option<String>,
    #[serde(default)]
    pub formatting: Formatting,
    #[serde(default)]
    pub privacy: Privacy,
    /// The viewed month and the local as-of day. Category summaries use `view_month`; relative
    /// dates and due windows use `as_of_date`.
    pub calculation: CalculationContext,
    #[serde(default)]
    pub page: PageContext,
}
impl SearchContext {
    /// A stable key of everything that can change a reply: replies and cursors carry it.
    pub fn key(&self) -> String {
        use sha2::{Digest, Sha256};
        let text = serde_json::to_string(self).unwrap_or_default();
        let digest = Sha256::digest(text.as_bytes());
        digest.iter().take(12).map(|b| format!("{b:02x}")).collect()
    }
    pub fn has(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }
    pub fn language(&self) -> crate::i18n::Language {
        crate::i18n::Language::from_code(&self.language)
    }
}

// ---------------------------------------------------------------------------------------------
// Client-supplied sources

/// A saved register view, by name and id, as the client's store lists it for the active profile
/// and budget (plan section 5, "Saved views"). Its predicates stay in the client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedViewRef {
    pub id: String,
    pub name: String,
    /// "" for all accounts, else the account id (the view's top-level `account`).
    #[serde(default)]
    pub account: String,
    /// The view can't run as saved (unknown schema, missing reference): it opens its repair.
    #[serde(default)]
    pub broken: bool,
}

/// How completely a source or group could answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    #[default]
    Complete,
    Partial,
    Unavailable,
    Unsupported,
}

/// What an attention group is about (the shared-reads agent's `attention::Kind`; the JSON is
/// the same). The first nine come from the budget; the last four only from a client.
/// Adapter: becomes a re-export of `crate::attention::Kind` when that branch merges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttentionKind {
    Overspent,
    Underfunded,
    OverdueBills,
    NeedsCategory,
    Unapproved,
    Flagged,
    LoanRepairs,
    FundingReview,
    IncompleteForecast,
    SyncReview,
    ImportReview,
    SavedViewRepair,
    BankMessages,
}
impl AttentionKind {
    /// Whether a client may report this group (the budget's own are computed in Rust).
    pub fn from_client(self) -> bool {
        matches!(self, Self::SyncReview | Self::ImportReview | Self::SavedViewRepair | Self::BankMessages)
    }
}

/// One of a client's own attention groups (`attention::ClientGroup`): a typed summary with an
/// opaque local handle. No message text, payee, amount, conflict content or saved predicate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientAttentionGroup {
    pub kind: AttentionKind,
    pub availability: Availability,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// A registered destination key; empty for the kind's default.
    #[serde(default)]
    pub destination: String,
    /// The client's opaque, local handle to exactly these members (at most 128 characters).
    pub handle: String,
}

/// A client's attention summary (`attention::ClientAttentionState`, the same JSON): services'
/// sync and import summaries, saved-view problems and Android's pending Bank messages. The
/// budget's own groups (overspent, bills, loans...) are computed in Rust, never sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientAttentionState {
    pub profile_id: String,
    pub budget_id: String,
    /// The client's revision of what it summarized, echoed back to tell a stale reply.
    pub source_revision: String,
    /// When it was taken (RFC 3339 instant).
    pub as_of: String,
    pub groups: Vec<ClientAttentionGroup>,
}

/// The sources a client supplies beside the budget.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientSources {
    #[serde(default)]
    pub saved_views: Vec<SavedViewRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention: Option<ClientAttentionState>,
}

// ---------------------------------------------------------------------------------------------
// Request

/// Which results a search covers (plan section 3, "Type").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    #[default]
    All,
    /// Receipts, payees and saved views.
    Transactions,
    /// Categories, groups, accounts, bills, loans and holdings.
    Budget,
    /// Reports, settings and actions.
    GoTo,
    /// Lessons, glossary, tours and practice.
    Learn,
}

/// A group of rows in a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    Payees,
    Transactions,
    SavedViews,
    Categories,
    Accounts,
    Bills,
    Loans,
    Holdings,
    Attention,
    GoTo,
    Learn,
}
impl GroupKind {
    /// The scope that narrows to this group.
    pub fn scope(self) -> Scope {
        match self {
            GroupKind::Payees | GroupKind::Transactions | GroupKind::SavedViews => Scope::Transactions,
            GroupKind::Categories | GroupKind::Accounts | GroupKind::Bills | GroupKind::Loans | GroupKind::Holdings
            | GroupKind::Attention => Scope::Budget,
            GroupKind::GoTo => Scope::GoTo,
            GroupKind::Learn => Scope::Learn,
        }
    }
    /// Whether the group reads the budget (and so needs [`Access::private_rows`]).
    pub fn private(self) -> bool {
        !matches!(self, GroupKind::GoTo | GroupKind::Learn)
    }
}

/// One explicit filter chip. Adapter: the matcher agent's `ResolvedQuery` owns the full filter
/// model (amount sides, strict bounds, status, flags, child selector); these are the chips global
/// search offers and applies until that contract merges.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum FilterChip {
    /// Inclusive local days, `YYYY-MM-DD`.
    DateRange { from: String, to: String },
    Account { account_id: String },
    /// A category; `subcategory_id` narrows to one child, `plain` to No subcategory.
    Category {
        category_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subcategory_id: Option<String>,
        #[serde(default)]
        plain: bool,
    },
    /// The exact stored payee spelling (Payee is).
    PayeeIs { payee: String },
    /// Money in or out on the visible account side.
    Inflow,
    Outflow,
    Split,
    Transfer,
    NeedsCategory,
    Unapproved,
    Flagged,
}

/// A follow-up a result offers that runs as a query, not a screen: "Spending this month" under a
/// category. Choosing it sends it back as [`SearchRequest::link`]; typing the equivalent question
/// resolves to the same link, so both give the same answer from the same read.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryLink {
    pub intent: IntentKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
}

/// One keystroke's (or one choice's) search (plan section 5 table, `SearchRequest`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub session: String,
    /// Strictly increasing within a session. A request at or below the last seen one is stale.
    pub request: u64,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<QueryLink>,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<FilterChip>,
    /// Rows per group when a group is expanded or a scope is chosen; All shows three.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u32>,
    /// Expand one group in place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupKind>,
    /// From a previous page's `nextCursor`, for the same group, text and context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Interpretation

/// A recognized question (plan section 4, "Only recognized phrases produce an answer").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IntentKey {
    /// How much did I spend on {subject} {period}?
    Spending,
    /// How much is left in {category}?
    Available,
    /// How does {category} add up?
    Explain,
    /// What does {term} mean?
    Define,
    /// How do I {task}?
    HowTo,
    /// Open {destination}.
    Open,
    /// What would {payee} get today, and why?
    PayeeCategory,
    /// Where did that refund go?
    Refunds,
    /// Why is my card payment short?
    CardPayment,
    /// What's due {period}?
    BillsDue,
    /// Which bills are short?
    ShortBills,
    /// Did I pay {bill}?
    BillPaid,
    /// When will I finish {loan}?
    LoanPayoff,
    /// What do I owe this month?
    LoanOwed,
    /// Extra payment: a scenario or a payment.
    ExtraPayment,
    /// What is {holding} worth?
    Holding,
    /// What needs attention?
    Attention,
    /// How much is in {account}?
    Balance,
}

/// A resolved subject: exactly one record.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum SubjectRef {
    Category { category_id: String },
    Subcategory { category_id: String, subcategory_id: String },
    Group { group: String },
    Account { account_id: String },
    /// The exact stored payee spelling.
    Payee { payee: String },
    Schedule { schedule_id: String },
    Loan { account_id: String },
    Holding { account_id: String, symbol: String },
    Term { term_id: String },
    Lesson { lesson_id: String },
}

/// A resolved period: inclusive local days. `months` is set when it is whole months, which is
/// what a report can reproduce.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    pub from: String,
    pub to: String,
    /// The rule it came from ("thisMonth", "lastMonth", "month", "next7Days"...), so a saved
    /// preset can advance; "fixed" for typed dates.
    pub rule: String,
    #[serde(default)]
    pub whole_months: bool,
}

/// What the engine understood the text to be (plan section 5 table, `ResolvedQuery`). Adapter:
/// the matcher agent's `ResolvedQuery` is the canonical query; at merge it is embedded here as
/// `query` and these fields stay as the intent layer around it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interpretation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<IntentKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    /// Applied filters, as chips.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<FilterChip>,
    /// The words still matched as text, folded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<String>,
    /// The catalog version that recognized the intent.
    #[serde(default)]
    pub catalog_version: u32,
}

// ---------------------------------------------------------------------------------------------
// Page

/// Where a source stands for this request (plan section 3, "Recover").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceState {
    /// Still preparing: show what other sources have and keep the focused row stable.
    Loading,
    #[default]
    Complete,
    /// Some of it answered (a limit was reached, or a read was incomplete).
    Partial,
    /// It can't answer now (no access, a read failed). Offer retry.
    Unavailable,
}

/// The independent sources a page draws on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    App,
    Learn,
    Budget,
    SavedViews,
    Attention,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub source: SourceKind,
    pub state: SourceState,
}

/// Why a row matched (plan section 4 ranking tiers, best first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchReason {
    /// A recognized question's answer or choices.
    Intent,
    /// An explicit filter (amount, date, chip).
    Filter,
    /// The whole name or title.
    Exact,
    /// Every word starts a word of the name, the first at its start.
    Prefix,
    /// Every word is somewhere in the row's text.
    Words,
    /// A familiar alias of a destination.
    Alias,
}

/// What a row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HitKind {
    Answer,
    Choices,
    Transaction,
    Payee,
    SavedView,
    Category,
    Subcategory,
    Group,
    Account,
    Schedule,
    Loan,
    Holding,
    MoneyMove,
    Note,
    AttentionGroup,
    Destination,
    Lesson,
    Term,
    Tour,
    FormTour,
    Task,
}

/// Which field of a row matched, for highlighting (no excerpt while amounts are hidden).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchedField {
    Name,
    Payee,
    Memo,
    Category,
    Account,
    Amount,
    Date,
    Note,
    Text,
}

/// A saved transaction's line that matched: its key within this revision (`spending::Line::line_key`,
/// `{savedId}:{ordinal}`) and, for a transfer, the leg.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRef {
    pub line_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    /// Signed as stored on the visible account side.
    pub amount: i64,
}

/// Display fields of a row: ids and raw values only. Clients format, translate and mask.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    /// Parent path for a category or child: group, category, child. Duplicates carry an ordinal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<u32>,
    /// The row's own amount, in hundredths, signed as the register shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// A category's Available in `month`, an account's balance, a holding's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    /// How many transactions or rows the row stands for (a payee's receipts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LineRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched: Option<MatchedField>,
    /// The matching text, only while amounts are visible (plan section 6, "Personal text").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Hidden category, archived child, closed account, paused schedule: still searchable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inactive: bool,
    /// Extra labels by name ("section", "status", "flag", "valuationDate", "symbol", "kind").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
}

/// A destination with typed arguments (plan section 5 table, `SearchDestination`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchDestination {
    pub key: DestinationKey,
    #[serde(default)]
    pub args: DestinationArgs,
}

/// A registered destination's id ("report.spending.categories"). See `registry`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DestinationKey(pub String);
impl DestinationKey {
    pub fn new(id: &str) -> Self {
        Self(id.to_owned())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The typed arguments a destination can take. Each key's spec in the registry says which it
/// requires and which it accepts; `registry::check` refuses anything else.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// A budget month, `YYYY-MM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    /// Inclusive local days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction_id: Option<String>,
    /// Lines to expand and highlight in a focused receipt, or the contributing lines a temporary
    /// register view shows. Keys hold only within `revision`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_keys: Vec<String>,
    /// The saved transaction ids of a temporary view (an answer's contributions). Authoritative
    /// when present: `[]` is an empty view, never the whole register, and `filters` only narrow
    /// within the ids. Absent means no id restriction (a See all of a search's own scope).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction_ids: Option<Vec<String>>,
    /// The exact stored payee spelling (Payee is).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    /// A schedule occurrence's original due date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_view_id: Option<String>,
    /// Learn content: "lesson", "term", "tour", "form", "task".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learn_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learn_id: Option<String>,
    /// A setting's or field's scroll anchor within the destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// A client attention group's opaque member handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// Filter chips for a temporary register query (See all).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<FilterChip>,
    /// The search text a temporary register query carries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The budget token the ids were read at, for revalidation on opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

/// A link under a row: another destination, or a follow-up query.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Related {
    /// What the link does, as a stable id the client titles ("spendingThisMonth", "howItAddsUp",
    /// "activity", "target", "lesson", "definition", "payeeHistory", "scenario", "recordPayment").
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<SearchDestination>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<QueryLink>,
    /// For a Learn link, the client's or catalog's title in the request language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// One figure of an answer: a role the client labels and an amount in hundredths (or a count).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Figure {
    /// "spent", "available", "assigned", "activity", "balance", "remaining", "required",
    /// "arrears", "extra", "short", "reserved", "value", "count", "total"...
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The record it is about, when an answer lists several (one row per loan or schedule).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// A structured answer (plan section 2, "One experience for keywords and questions"). Its
/// figures come from the same Rust read as its destination; `supporting` names the records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub intent: IntentKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    /// The as-of day the figures were read on.
    pub as_of: String,
    pub figures: Vec<Figure>,
    /// A stable id of the sentence the client shows ("spentAcross", "availableIn", "noLinkedEntry",
    /// "linkedEntry", "planlessLoan"...). See the contract doc.
    pub summary: String,
    /// Saved transaction ids behind the figures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transactions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LineRef>,
    /// The answer stands on partial evidence (an incomplete read): label it so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
}

/// A row (plan section 5 table, `SearchHit`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// Stable within a revision: `{kind}:{id}` (a Learn item `{kind}:{id}` too; `term:unassigned`
    /// and `lesson:unassigned` differ).
    pub key: String,
    pub kind: HitKind,
    pub reason: MatchReason,
    /// The record's own name (payee, category, account, schedule payee, holding name) or, for a
    /// destination or Learn item, the client's title (else the catalog's in the request language).
    pub title: String,
    #[serde(default)]
    pub fields: HitFields,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// A choice between records, in the best-match slot: each choice is a row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<SearchHit>,
    /// None only for a Choices row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<SearchDestination>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Related>,
    /// The ranking score, for tests and diagnostics (higher first).
    #[serde(skip)]
    pub score: i64,
}

/// One group of rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub kind: GroupKind,
    pub hits: Vec<SearchHit>,
    /// All matches before paging, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
    /// More rows than shown: offer expansion (or "See all matching transactions").
    pub more: bool,
    pub state: SourceState,
    /// "See all" for Transactions: a temporary register view with the same scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub see_all: Option<SearchDestination>,
}

/// A suggestion beside the results: never applied without a choice (plan section 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum Suggestion {
    /// A strong name match for a misspelling. The original query stays until it is chosen.
    Correction { text: String, replaces: String },
    /// A recognized period, offered as a chip.
    Period { period: Period, phrase: String },
    /// A day and month typed in the budget's date format; the year is the person's to choose.
    Date {
        day: u32,
        month: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        year: Option<i32>,
        phrase: String,
        date_format: String,
    },
    /// A record-shaped word offered as a filter chip ("Groceries Checking").
    Filter { chip: FilterChip, phrase: String },
}

/// A page of results (plan section 5 table, `SearchPage`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub contract: u32,
    pub session: String,
    pub request: u64,
    pub context_key: String,
    pub language_epoch: u32,
    pub interpretation: Interpretation,
    /// The best match: an answer, a choice between records, or the top row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best: Option<SearchHit>,
    pub groups: Vec<Group>,
    pub sources: Vec<SourceStatus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Suggestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// The page was cut short because a newer request superseded it: drop it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub superseded: bool,
}

/// Error prefixes the search commands return, untranslated (clients match them).
pub mod errors {
    /// The request number is not above the session's latest.
    pub const STALE_REQUEST: &str = "SEARCH_STALE_REQUEST:";
    /// The session is unknown or expired: open a new one.
    pub const NO_SESSION: &str = "SEARCH_NO_SESSION:";
    /// The context's budget identity differs from the prepared one: refresh or reopen.
    pub const STALE_CONTEXT: &str = "SEARCH_STALE_CONTEXT:";
    /// The contract version differs.
    pub const VERSION: &str = "SEARCH_VERSION:";
    /// A destination's arguments don't match its registered spec.
    pub const BAD_DESTINATION: &str = "SEARCH_BAD_DESTINATION:";
}
