//! What needs the person (search plan 4, "One count for Needs a category" and "What needs
//! attention?"): one Needs-a-category set every count and list reads, and one attention read that
//! keeps each group's exact membership apart.
//!
//! **Needs a category** is `ledger::needs_category` on each line of each saved transaction dated
//! through the local as-of day. A transaction counts once however many of its lines qualify, and
//! keeps those lines (`"{transactionId}:{ordinal}"`, as `spending::Line::line_key`) and the budget
//! account each one spends. That covers moves in either direction across the budget's edge,
//! placeholder categories, starting balances and a deliberate Unassigned. A missing subcategory
//! alone never qualifies. Future entries and schedule templates are left out; they stay
//! searchable by name or date.
//!
//! **Attention** returns separate groups, each with its kind, availability, count when known,
//! exact members and a destination key. Groups may overlap (an overspent category can also hold a
//! short bill), so there is no total, and `all_clear` is true only when every group is complete
//! and empty. A group whose source fails is `unavailable`, never empty. Clients add their own
//! groups (`ClientAttentionState`) as typed summaries with an opaque local handle: no messages,
//! conflict contents or saved predicates cross into Rust.
use crate::calendar::{self, CalculationContext};
use crate::domain::{Budget, Transaction};
use crate::funding::{self, Status};
use crate::occurrences::{self, Incomplete, Key, Source};
use crate::{engine, ledger, loan_records, loan_timeline, t};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub fn category_ids(b: &Budget) -> HashSet<&str> {
    b.categories.iter().filter(|c| c.eligible_for_attention()).map(|c| c.id.as_str()).collect()
}

// ---------------------------------------------------------------------------------------------
// Needs a category

/// One line of a saved transaction that needs a category.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRef {
    /// The split's position in the saved record. It names the line within this revision only.
    pub ordinal: usize,
    /// `"{transactionId}:{ordinal}"`, the same key as `spending::Line::line_key`.
    pub line_key: String,
    /// The budget account whose money the line spends.
    pub account_id: String,
    /// What the line spends, seen from the budget (positive).
    pub amount: i64,
}

/// A saved transaction with at least one line that needs a category.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NeedsCategoryEntry {
    pub transaction_id: String,
    pub date: String,
    /// The account it is saved in (a tracking account for money that left the budget into it).
    pub account_id: String,
    /// The budget accounts its matching lines spend, each once, in line order.
    pub budget_account_ids: Vec<String>,
    /// What its matching lines spend together (positive).
    pub amount: i64,
    pub lines: Vec<LineRef>,
}

/// Every transaction that needs a category through `as_of_date`, newest first (within a day, in
/// the order saved).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NeedsCategory {
    pub as_of_date: String,
    /// How many transactions: each once.
    pub count: usize,
    /// What they spend with no category (positive).
    pub amount: i64,
    /// Per budget account, how many of the transactions spend its money with no category. A
    /// transaction whose lines spend two accounts counts once for each.
    pub by_account: BTreeMap<String, usize>,
    pub transactions: Vec<NeedsCategoryEntry>,
}

impl NeedsCategory {
    /// Whether the saved transaction `id` is in the set.
    pub fn contains(&self, id: &str) -> bool {
        self.transactions.iter().any(|t| t.transaction_id == id)
    }
}

/// The budget account a line that needs a category spends, and how much (positive). Only called
/// for a line `ledger::needs_category` accepted, so one side is on the budget.
fn spent_by(b: &Budget, t: &Transaction, s: &crate::domain::Split) -> (String, i64) {
    let on_budget = |id: &str| b.accounts.iter().any(|a| a.id == id && a.on_budget());
    if on_budget(&t.account_id) {
        (t.account_id.clone(), -s.amount)
    } else {
        let peer = ledger::transfer(s).or(t.transfer_account_id.as_deref()).unwrap_or_default();
        (peer.to_owned(), s.amount)
    }
}

/// The shared Needs-a-category read (see the module notes). `as_of_date` is the local day.
pub fn needs_category(b: &Budget, as_of_date: &str) -> Result<NeedsCategory, String> {
    calendar::parse_date(as_of_date)?;
    let mut out = NeedsCategory { as_of_date: as_of_date.to_owned(), ..Default::default() };
    for t in b.transactions.iter().filter(|t| t.date.as_str() <= as_of_date) {
        let mut lines = Vec::new();
        for (ordinal, s) in t.splits.iter().enumerate() {
            if ledger::needs_category(b, t, s) {
                let (account_id, amount) = spent_by(b, t, s);
                lines.push(LineRef { ordinal, line_key: format!("{}:{ordinal}", t.id), account_id, amount });
            }
        }
        if lines.is_empty() {
            continue;
        }
        let mut accounts: Vec<String> = Vec::new();
        for line in &lines {
            if !accounts.contains(&line.account_id) {
                accounts.push(line.account_id.clone());
            }
        }
        for account in &accounts {
            *out.by_account.entry(account.clone()).or_default() += 1;
        }
        let amount: i64 = lines.iter().map(|l| l.amount).sum();
        out.amount = out.amount.saturating_add(amount);
        out.transactions.push(NeedsCategoryEntry {
            transaction_id: t.id.clone(),
            date: t.date.clone(),
            account_id: t.account_id.clone(),
            budget_account_ids: accounts,
            amount,
            lines,
        });
    }
    out.count = out.transactions.len();
    out.transactions.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(out)
}

/// `needsCategory`: `{asOfDate}` (or `today`, or a `context` with a day).
pub fn needs_category_request(b: &Budget, p: &Value) -> Result<NeedsCategory, String> {
    let context = day_context(p)?;
    needs_category(b, &context.as_of_date)
}

fn day_context(p: &Value) -> Result<CalculationContext, String> {
    let context = CalculationContext::from_params(p, None)?;
    if !context.has_day() {
        return Err(t!("Choose valid dates."));
    }
    Ok(context)
}

// ---------------------------------------------------------------------------------------------
// Attention

/// How much of a group's membership is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    /// Every member is listed and the count is exact.
    Complete,
    /// The members listed are real, but some could not be checked: never read as all clear.
    Partial,
    /// The source could not be read now (offline, failed): no count.
    Unavailable,
    /// The platform or budget has no such feature. Such a group is left out of the read.
    Unsupported,
}

/// What a group is about. The first nine come from the budget; the rest only from a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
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

impl Kind {
    /// Whether a client may report this group (the budget's own are computed here).
    pub fn from_client(self) -> bool {
        matches!(self, Kind::SyncReview | Kind::ImportReview | Kind::SavedViewRepair | Kind::BankMessages)
    }
}

/// Stable destination keys for the groups this read computes. The search engine's
/// `DestinationKey` registry owns the full list; these names are the ones it registers for them.
pub mod destination {
    pub const OVERSPENT: &str = "budget.overspent";
    pub const UNDERFUNDED: &str = "budget.underfunded";
    pub const OVERDUE_BILLS: &str = "schedules.missed";
    pub const NEEDS_CATEGORY: &str = "transactions.needsCategory";
    pub const UNAPPROVED: &str = "transactions.unapproved";
    pub const FLAGGED: &str = "transactions.flagged";
    pub const LOAN_REPAIRS: &str = "loans.repairs";
    pub const FUNDING_REVIEW: &str = "bills.funding";
    pub const INCOMPLETE_FORECAST: &str = "reports.forecast";
    /// What a client's group names by default (it may send its own registered key).
    pub const SYNC_REVIEW: &str = "sync.review";
    pub const IMPORT_REVIEW: &str = "imports.review";
    pub const SAVED_VIEW_REPAIR: &str = "savedViews.repair";
    pub const BANK_MESSAGES: &str = "bankMessages.pending";
}

/// Why a loan is listed for repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoanIssue {
    /// Its record is damaged (`loan_records::LoanState::Repair`).
    Record,
    /// A newer app wrote it: update to change it.
    NewerVersion,
    /// Its saved plan reads, but its charges or coverage need a repair or a review
    /// (`loan_timeline::Repair`, `loan_timeline::Review`).
    Timeline,
}

/// One member of a group: what the group's list opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum Member {
    /// An overspent category (`amount` overspent) or an underfunded one (`amount` needed).
    /// `review` marks a linked loan goal whose target can't be worked out in full.
    Category {
        category_id: String,
        amount: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        review: Option<funding::Review>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        incomplete: bool,
    },
    /// A saved transaction, the accounts it is listed under and, where only some of its lines
    /// qualify, those lines (`"{id}:{ordinal}"`). No line keys means the whole receipt.
    Transaction { transaction_id: String, account_ids: Vec<String>, line_keys: Vec<String> },
    /// One schedule's (or one loan's) missed occurrences, oldest first.
    Arrears {
        #[serde(skip_serializing_if = "Option::is_none")]
        schedule_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        loan_account_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        category_id: Option<String>,
        count: usize,
        earliest: String,
        latest: String,
        total: i64,
        due_dates: Vec<String>,
    },
    /// A loan whose record, charges or coverage need the person.
    Loan { loan_account_id: String, issue: LoanIssue, repairs: usize, reviews: usize },
    /// A bill whose funding is short or unknown: one occurrence, or a schedule's arrears.
    Funding {
        key: Key,
        due_date: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        category_id: Option<String>,
        status: Status,
        #[serde(skip_serializing_if = "Option::is_none")]
        shortfall: Option<i64>,
        /// Missed occurrences (`key` names the first), not an upcoming one.
        arrears: bool,
    },
    /// Why the forecast's walk stopped early, and for a loan, which one.
    Forecast {
        reason: Incomplete,
        #[serde(skip_serializing_if = "Option::is_none")]
        loan_account_id: Option<String>,
    },
}

/// One group of the attention read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub kind: Kind,
    pub availability: Availability,
    /// How many members, when known: categories, transactions (each once), schedules or loans
    /// with missed payments, loans, bills, or forecast problems. A client group's own count.
    pub count: Option<usize>,
    /// The registered destination that opens exactly these members.
    pub destination: String,
    pub members: Vec<Member>,
    /// A client group's opaque handle to its members, revalidated by that client on opening.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
}

impl Group {
    fn of(kind: Kind, destination: &str, members: Vec<Member>, availability: Availability) -> Group {
        Group { kind, availability, count: Some(members.len()), destination: destination.to_owned(), members, handle: None }
    }
    fn unavailable(kind: Kind, destination: &str) -> Group {
        Group { kind, availability: Availability::Unavailable, count: None, destination: destination.to_owned(), members: vec![], handle: None }
    }
}

/// A client's own groups: services' sync and import summaries, saved-view problems and
/// Android's pending Bank messages. Typed summaries only: no message text, payee, amount,
/// conflict content or saved predicate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientAttentionState {
    /// The local profile and the budget the summary is of.
    pub profile_id: String,
    pub budget_id: String,
    /// The client's revision of what it summarized (its sync status token, saved-view list
    /// version and so on), echoed back so it can tell a stale reply.
    pub source_revision: String,
    /// When it was taken (RFC 3339 instant).
    pub as_of: String,
    pub groups: Vec<ClientGroup>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientGroup {
    pub kind: Kind,
    pub availability: Availability,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// A registered destination key; empty for the kind's default.
    #[serde(default)]
    pub destination: String,
    /// The client's opaque, local handle to exactly these members (at most 128 characters).
    pub handle: String,
}

/// The longest client handle or destination key accepted.
const MOST_CLIENT_TEXT: usize = 128;

impl ClientAttentionState {
    /// Checks the summary is typed as promised: only client kinds, each once, short opaque
    /// handles, a count only where one is known.
    pub fn validate(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        let invalid = || t!("Invalid attention summary.");
        if self.budget_id.is_empty() || self.groups.len() > 16 {
            return Err(invalid());
        }
        for g in &self.groups {
            if !g.kind.from_client() || !seen.insert(g.kind) || g.handle.chars().count() > MOST_CLIENT_TEXT
                || g.destination.chars().count() > MOST_CLIENT_TEXT
                || (g.count.is_some() && matches!(g.availability, Availability::Unavailable | Availability::Unsupported))
            {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

fn client_destination(kind: Kind) -> &'static str {
    match kind {
        Kind::SyncReview => destination::SYNC_REVIEW,
        Kind::ImportReview => destination::IMPORT_REVIEW,
        Kind::SavedViewRepair => destination::SAVED_VIEW_REPAIR,
        _ => destination::BANK_MESSAGES,
    }
}

/// What to read with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// How many days after the as-of day the bill windows run (the widgets' warning window,
    /// today through today + days inclusive). 7 when not given.
    pub horizon_days: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { horizon_days: 7 }
    }
}

/// The attention read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attention {
    pub as_of_date: String,
    /// The month the category groups are of: the as-of day's.
    pub month: String,
    /// The last day the bill windows include.
    pub through: String,
    /// Separate groups. They may overlap: never add their counts together.
    pub groups: Vec<Group>,
    /// Every group listed is complete.
    pub complete: bool,
    /// Every group is complete and empty. Never true from partial or missing data.
    pub all_clear: bool,
    /// The client summary's revision that was merged, when one was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_revision: Option<String>,
    /// A client summary was given for another budget and was left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub client_mismatch: bool,
}

/// All attention consumers use the as-of month, even when viewing another month.
pub(crate) fn window(context: &CalculationContext, options: &Options) -> Result<(CalculationContext, String), String> {
    context.validate()?;
    let today = context.today()?;
    let as_of = context.as_of_date.clone();
    let month = context.as_of_month.clone();
    let through = today
        .checked_add_signed(chrono::Duration::days(i64::from(options.horizon_days.min(366))))
        .ok_or_else(|| t!("Date exceeds supported range"))?
        .to_string();
    let now = CalculationContext::new(&month, &as_of)?;
    Ok((now, through))
}

/// The same membership rules serve the overview and the individual search filters.
/// A destination lookup must not build unrelated groups or walk the entire forecast.
pub(crate) fn category_members(b: &Budget, summary: &crate::domain::Summary) -> (Vec<Member>, Vec<Member>, bool) {
    let shown = category_ids(b);
    let mut over = Vec::new();
    let mut under = Vec::new();
    let mut partial = false;
    for row in &summary.categories {
        if !shown.contains(row.id.as_str()) {
            continue;
        }
        if row.available < 0 {
            over.push(Member::Category { category_id: row.id.clone(), amount: -row.available, review: None, incomplete: false });
            continue;
        }
        let review = row.effective_target.as_ref().and_then(|e| e.review);
        let incomplete = row.effective_target.as_ref().is_some_and(|e| e.incomplete);
        if review.is_some() || incomplete {
            partial = true;
        }
        if row.needed > 0 || review.is_some() || incomplete {
            under.push(Member::Category { category_id: row.id.clone(), amount: row.needed.max(0), review, incomplete });
        }
    }
    (over, under, partial)
}

pub(crate) fn missed_payments(occ: &occurrences::Occurrences) -> impl Iterator<Item = Member> + '_ {
    occ.arrears.iter().filter(|a| !a.inflow).map(|a| Member::Arrears {
        schedule_id: a.schedule_id.clone(),
        loan_account_id: a.loan_account_id.clone(),
        category_id: a.category_id.clone(),
        count: a.count,
        earliest: a.earliest.clone(),
        latest: a.latest.clone(),
        total: a.total,
        due_dates: a.missed.iter().map(|m| m.due_date.clone()).collect(),
    })
}

pub(crate) fn forecast_reasons(b: &Budget, occ: &occurrences::Occurrences) -> Vec<Member> {
    let as_of = &occ.as_of_date;
    let through = &occ.through;
    let mut reasons: Vec<Member> = occ.reasons.iter().filter(|r| **r != Incomplete::Loan)
        .map(|r| Member::Forecast { reason: *r, loan_account_id: None }).collect();
    for entry in loan_records::read_loans(b) {
        if let (Some(loan), Some(_)) = (entry.account_id.clone(), entry.plan()) {
            if loan_timeline::for_loan(b, &loan, as_of).map_or(true, |t| t.incomplete) {
                reasons.push(Member::Forecast { reason: Incomplete::Loan, loan_account_id: Some(loan) });
            }
        }
    }
    // The Forecast's own walk of planned loans (funding::loan_forecast): when it stops short
    // and no loan above says why, the group still says so, never complete.
    if funding::loan_forecast(b, as_of, through).incomplete
        && !reasons.iter().any(|r| matches!(r, Member::Forecast { reason: Incomplete::Loan, .. }))
    {
        reasons.push(Member::Forecast { reason: Incomplete::Loan, loan_account_id: None });
    }
    reasons
}

pub(crate) fn loan_repairs(b: &Budget, as_of: &str) -> Vec<Member> {
    let mut loans = Vec::new();
    for entry in loan_records::read_loans(b) {
        let Some(loan) = entry.account_id.clone() else { continue };
        let issue = match entry.state {
            loan_records::LoanState::Repair => Some((LoanIssue::Record, 0, 0)),
            loan_records::LoanState::Unsupported => Some((LoanIssue::NewerVersion, 0, 0)),
            loan_records::LoanState::Ready if entry.plan().is_some() => match loan_timeline::for_loan(b, &loan, as_of) {
                Ok(t) if !t.repairs.is_empty() || !t.reviews.is_empty() => Some((LoanIssue::Timeline, t.repairs.len(), t.reviews.len())),
                Ok(_) => None,
                Err(loan_timeline::Unavailable::NeedsRepair) => Some((LoanIssue::Record, 0, 0)),
                Err(loan_timeline::Unavailable::NewerVersion) => Some((LoanIssue::NewerVersion, 0, 0)),
                Err(_) => None,
            },
            loan_records::LoanState::Ready => None,
        };
        if let Some((issue, repairs, reviews)) = issue {
            loans.push(Member::Loan { loan_account_id: loan, issue, repairs, reviews });
        }
    }
    loans
}

/// What needs the person on the context's day. The category groups are of the as-of month (not
/// the viewed one); the bill windows run from the as-of day through `horizon_days` after it.
/// `budget_id` is the open budget's identity, checked against a client summary's.
pub fn attention(
    b: &Budget,
    context: &CalculationContext,
    options: &Options,
    client: Option<&ClientAttentionState>,
    budget_id: Option<&str>,
) -> Result<Attention, String> {
    let (now, through) = window(context, options)?;
    let month = now.as_of_month.clone();
    let as_of = now.as_of_date.clone();
    let mut groups = Vec::new();

    // Categories: overspent and underfunded in the as-of month.
    match engine::calculate_in(b, &month, &now) {
        Ok(summary) => {
            let (over, under, partial) = category_members(b, &summary);
            groups.push(Group::of(Kind::Overspent, destination::OVERSPENT, over, Availability::Complete));
            let mut underfunded = Group::of(Kind::Underfunded, destination::UNDERFUNDED, under,
                if partial { Availability::Partial } else { Availability::Complete });
            // A goal whose need can't be worked out is listed for review, not counted as short.
            underfunded.count = Some(underfunded.members.iter().filter(|m| matches!(m, Member::Category { amount, .. } if *amount > 0)).count());
            groups.push(underfunded);
        }
        Err(_) => {
            groups.push(Group::unavailable(Kind::Overspent, destination::OVERSPENT));
            groups.push(Group::unavailable(Kind::Underfunded, destination::UNDERFUNDED));
        }
    }

    // Bills: missed payments, funding, and whether the walk finished.
    match funding::bills(b, &now, &through) {
        Ok((occ, reservations)) => {
            let walked = if occ.incomplete { Availability::Partial } else { Availability::Complete };
            groups.push(Group::of(Kind::OverdueBills, destination::OVERDUE_BILLS, missed_payments(&occ).collect(), walked));
            match reservations {
                Ok(funded) => groups.push(Group::of(Kind::FundingReview, destination::FUNDING_REVIEW, funding_members(b, &occ, &funded), walked)),
                Err(_) => groups.push(Group::unavailable(Kind::FundingReview, destination::FUNDING_REVIEW)),
            }
            groups.push(Group::of(Kind::IncompleteForecast, destination::INCOMPLETE_FORECAST, forecast_reasons(b, &occ), Availability::Complete));
        }
        Err(_) => {
            groups.push(Group::unavailable(Kind::OverdueBills, destination::OVERDUE_BILLS));
            groups.push(Group::unavailable(Kind::FundingReview, destination::FUNDING_REVIEW));
            groups.push(Group::unavailable(Kind::IncompleteForecast, destination::INCOMPLETE_FORECAST));
        }
    }

    // Transactions to review, through the as-of day.
    let needs = needs_category(b, &as_of)?;
    let members = needs.transactions.iter().map(|t| Member::Transaction {
        transaction_id: t.transaction_id.clone(),
        account_ids: t.budget_account_ids.clone(),
        line_keys: t.lines.iter().map(|l| l.line_key.clone()).collect(),
    }).collect();
    groups.push(Group::of(Kind::NeedsCategory, destination::NEEDS_CATEGORY, members, Availability::Complete));
    let entered: Vec<&Transaction> = {
        let mut list: Vec<&Transaction> = b.transactions.iter().filter(|t| t.date.as_str() <= as_of.as_str()).collect();
        list.sort_by(|a, b| b.date.cmp(&a.date));
        list
    };
    let unapproved = entered.iter().filter(|t| t.awaiting_approval_by(&as_of))
        .map(|t| Member::Transaction { transaction_id: t.id.clone(), account_ids: vec![t.account_id.clone()], line_keys: vec![] })
        .collect();
    groups.push(Group::of(Kind::Unapproved, destination::UNAPPROVED, unapproved, Availability::Complete));
    let flagged = entered.iter().filter_map(|t| flagged(t)).collect();
    groups.push(Group::of(Kind::Flagged, destination::FLAGGED, flagged, Availability::Complete));

    // Loans that need a repair or a review.
    groups.push(Group::of(Kind::LoanRepairs, destination::LOAN_REPAIRS, loan_repairs(b, &as_of), Availability::Complete));

    // The client's own groups, for this budget only.
    let mut client_revision = None;
    let mut client_mismatch = false;
    if let Some(state) = client {
        state.validate()?;
        if budget_id.is_some_and(|id| id != state.budget_id) {
            client_mismatch = true;
        } else {
            client_revision = Some(state.source_revision.clone());
            for g in state.groups.iter().filter(|g| g.availability != Availability::Unsupported) {
                groups.push(Group {
                    kind: g.kind,
                    availability: g.availability,
                    count: g.count,
                    destination: if g.destination.is_empty() { client_destination(g.kind).to_owned() } else { g.destination.clone() },
                    members: vec![],
                    handle: Some(g.handle.clone()),
                });
            }
        }
    }

    let complete = groups.iter().all(|g| g.availability == Availability::Complete);
    let all_clear = complete && !client_mismatch && groups.iter().all(|g| g.count == Some(0));
    Ok(Attention { as_of_date: as_of, month, through, groups, complete, all_clear, client_revision, client_mismatch })
}

/// The sides of a transaction that carry a flag: the sending side's own (the whole receipt), and
/// on the receiving side of a transfer, each leg's (search plan 4.3).
fn flagged(t: &Transaction) -> Option<Member> {
    let set = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|f| !f.is_empty());
    let mut accounts = Vec::new();
    let mut lines = Vec::new();
    if set(t.extra.get("flag")) {
        accounts.push(t.account_id.clone());
    }
    if let Some(peer) = t.transfer_account_id.as_deref() {
        if set(t.extra.get("transferSource").and_then(|s| s.get("flag_color"))) && !accounts.iter().any(|a| a == peer) {
            accounts.push(peer.to_owned());
        }
    }
    for (i, s) in t.splits.iter().enumerate() {
        let Some(peer) = ledger::transfer(s) else { continue };
        if set(s.extra.get("transferSource").and_then(|v| v.get("flag_color"))) {
            lines.push(format!("{}:{i}", t.id));
            if !accounts.iter().any(|a| a == peer) {
                accounts.push(peer.to_owned());
            }
        }
    }
    (!accounts.is_empty()).then(|| Member::Transaction { transaction_id: t.id.clone(), account_ids: accounts, line_keys: lines })
}

/// Bills in the window, and missed ones, whose money is short or unknown, as the widgets' bill
/// warnings judge them before any display limit (search plan 4.7): money out only, a move
/// between two accounts only when it pays a loan, and a loan payment short only of its voluntary
/// extra left out. Unknown proves neither funding nor a shortfall.
pub(crate) fn funding_members(b: &Budget, occ: &occurrences::Occurrences, funded: &funding::Reservations) -> Vec<Member> {
    let transfers: HashSet<String> = crate::schedules::read(b).unwrap_or_default().into_iter()
        .filter(|s| s.transaction.transfer_account_id.as_deref().is_some_and(|p| !p.is_empty()))
        .map(|s| s.id)
        .collect();
    let moves = |schedule_id: &str| transfers.contains(schedule_id);
    let bill = |source: Source, key: &Key| match key {
        Key::Schedule { schedule_id, .. } => source == Source::LoanSchedule || !moves(schedule_id),
        Key::Loan { .. } => true,
    };
    let mut out = Vec::new();
    for a in funded.arrears.iter().filter(|a| !a.arrears.inflow && a.status != Status::Funded) {
        let key = match (&a.arrears.schedule_id, &a.arrears.loan_account_id) {
            (Some(s), _) => Key::Schedule { schedule_id: s.clone(), due_date: a.arrears.earliest.clone() },
            (None, Some(l)) => Key::Loan { loan_account_id: l.clone(), due_date: a.arrears.earliest.clone() },
            (None, None) => continue,
        };
        if !bill(a.arrears.source, &key) {
            continue;
        }
        out.push(Member::Funding { key, due_date: a.arrears.earliest.clone(), category_id: a.arrears.category_id.clone(),
            status: a.status, shortfall: a.shortfall, arrears: true });
    }
    let items: BTreeMap<&Key, &occurrences::Item> = occ.items.iter().map(|i| (&i.key, i)).collect();
    for r in funded.items.iter().filter(|r| r.remaining > 0 && r.status != Status::Funded) {
        let Some(item) = items.get(&r.key) else { continue };
        if item.amount >= 0 || !bill(item.source, &r.key) {
            continue;
        }
        if r.status == Status::Short {
            let optional = if item.source == Source::LoanPlan { (item.remaining - item.required).max(0) } else { 0 };
            if r.shortfall.unwrap_or(0) <= optional {
                continue;
            }
        }
        out.push(Member::Funding { key: r.key.clone(), due_date: r.due_date.clone(), category_id: r.category_id.clone(),
            status: r.status, shortfall: r.shortfall, arrears: false });
    }
    out
}

/// `attention`: `{asOfDate}` (or `today`, or a `context` with a day), optional `horizonDays`
/// (0–366, 7 when absent), and optional `client` (`ClientAttentionState`) with `budgetId`.
pub fn attention_request(b: &Budget, p: &Value) -> Result<Attention, String> {
    let context = day_context(p)?;
    let horizon_days = match p.get("horizonDays").filter(|v| !v.is_null()) {
        Some(v) => v.as_u64().filter(|d| *d <= 366).ok_or_else(|| t!("Invalid attention summary."))? as u32,
        None => 7,
    };
    let client: Option<ClientAttentionState> = crate::commands::optional(p, "client")?;
    let budget_id: Option<String> = crate::commands::optional(p, "budgetId")?;
    attention(b, &context, &Options { horizon_days }, client.as_ref(), budget_id.as_deref())
}

#[cfg(test)]
mod tests;
