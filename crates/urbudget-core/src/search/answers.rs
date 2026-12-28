//! Answers to recognized questions (plan section 4, "Keep the numbers trustworthy"; section 5,
//! "For a recognized question, use the same Rust read that populates the destination").
//!
//! An answer is given only when the subject resolved to exactly one record and its read is
//! complete. Several candidates give a choices row; an incomplete read gives a partial answer
//! that never claims an all-clear. Figures are integer hundredths and ids: each client words the
//! `summary` sentence id and formats and masks the figures itself.
use super::contract::*;
use super::index::BudgetIndex;
use super::intents;
use super::registry::{contributions, to};
use super::{normalize, text};
use crate::calendar::CalculationContext;
use crate::domain::Summary;
use crate::payee_choice::Projection;
use chrono::{Duration, NaiveDate};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// Calculations and reads cached for one index revision, by calculation context: a new day or
/// month recalculates without reindexing a receipt.
#[derive(Default)]
pub struct Caches {
    summaries: Mutex<HashMap<String, Arc<Summary>>>,
    projection: OnceLock<Arc<Projection>>,
    accounts: OnceLock<Result<Arc<crate::accounts::View>, String>>,
    /// The shared bill, loan and attention reads, by context and window: seconds' worth of
    /// work on a large budget, the same for every keystroke of a question.
    reads: Mutex<HashMap<String, Arc<dyn std::any::Any + Send + Sync>>>,
}

impl Caches {
    /// `engine::calculate_in` for `month` seen on the context's day.
    pub fn summary(&self, b: &crate::domain::Budget, month: &str, ctx: &CalculationContext) -> Result<Arc<Summary>, String> {
        let key = format!("{month}|{}", ctx.key());
        if let Some(s) = self.summaries.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(s.clone());
        }
        let s = Arc::new(crate::engine::calculate_in(b, month, ctx)?);
        self.summaries.lock().unwrap_or_else(|e| e.into_inner()).insert(key, s.clone());
        Ok(s)
    }
    pub fn projection(&self, b: &crate::domain::Budget) -> Arc<Projection> {
        self.projection.get_or_init(|| Arc::new(crate::payee_choice::projection(b))).clone()
    }
    pub fn accounts(&self, b: &crate::domain::Budget) -> Result<Arc<crate::accounts::View>, String> {
        self.accounts.get_or_init(|| crate::accounts::view(b).map(Arc::new)).clone()
    }
    /// `read()` once per `key` for this index revision; a failed read is not kept.
    fn cached<T: Send + Sync + 'static>(&self, key: String, read: impl FnOnce() -> Result<T, String>) -> Result<Arc<T>, String> {
        if let Some(v) = self.reads.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
            if let Ok(v) = v.downcast::<T>() {
                return Ok(v);
            }
        }
        let v = Arc::new(read()?);
        self.reads.lock().unwrap_or_else(|e| e.into_inner()).insert(key, v.clone());
        Ok(v)
    }
    /// `occurrences::read` seen on the context's day, through `through`.
    pub fn occurrences(&self, b: &crate::domain::Budget, ctx: &CalculationContext, through: &str) -> Result<Arc<crate::occurrences::Occurrences>, String> {
        self.cached(format!("occurrences|{}|{through}", ctx.key()), || crate::occurrences::read(b, ctx, through))
    }
    /// The widget's short bills for `days` from `today`, and whether every bill's funding was known.
    pub fn short_bills(&self, b: &crate::domain::Budget, today: &str, days: u32) -> Result<Arc<(Vec<crate::widgets::Bill>, bool)>, String> {
        self.cached(format!("shortBills|{today}|{days}"), || crate::widgets::short_bills(b, today, days))
    }
    /// Hide a filter only on positive evidence it is complete and empty.
    /// The six built-in filters depend on the budget and local day, never on the
    /// client's private groups. Cache the decision for this index revision.
    pub(super) fn filter_empty(&self, b: &crate::domain::Budget, ctx: &CalculationContext, id: &str) -> bool {
        use crate::attention::{self, destination::*};
        let Ok((now, through)) = attention::window(ctx, &attention::Options::default()) else { return false };
        let empty = self.cached(format!("filter|{}|{id}", now.key()), || {
            Ok(match id {
                OVERSPENT | UNDERFUNDED => {
                    let summary = self.summary(b, &now.as_of_month, &now)?;
                    let (over, under, partial) = attention::category_members(b, &summary);
                    if id == OVERSPENT { over.is_empty() } else { !partial && under.is_empty() }
                }
                OVERDUE_BILLS => {
                    let occ = self.occurrences(b, &now, &through)?;
                    !occ.incomplete && attention::missed_payments(&occ).next().is_none()
                }
                FUNDING_REVIEW => {
                    let (occ, reserved) = crate::funding::bills(b, &now, &through)?;
                    !occ.incomplete && attention::funding_members(b, &occ, &reserved?).is_empty()
                }
                INCOMPLETE_FORECAST => {
                    let occ = self.occurrences(b, &now, &through)?;
                    attention::forecast_reasons(b, &occ).is_empty()
                }
                LOAN_REPAIRS => attention::loan_repairs(b, &now.as_of_date).is_empty(),
                _ => false,
            })
        });
        empty.is_ok_and(|v| *v)
    }
    /// `attention::attention` with the client's summary (keyed by its whole content).
    pub fn attention(&self, b: &crate::domain::Budget, ctx: &CalculationContext, client: Option<&ClientAttentionState>, budget_id: Option<&str>) -> Result<Arc<crate::attention::Attention>, String> {
        let client_key = client.and_then(|c| serde_json::to_string(c).ok()).unwrap_or_default();
        self.cached(format!("attention|{}|{}|{client_key}", ctx.key(), budget_id.unwrap_or("")),
            || crate::attention::attention(b, ctx, &crate::attention::Options::default(), client, budget_id))
    }
}

/// What an answer reads.
pub struct Ask<'a> {
    pub index: &'a BudgetIndex,
    pub ctx: &'a SearchContext,
    pub caches: &'a Caches,
    /// The client's attention summary, merged by the attention read (checked by services).
    pub client: Option<&'a ClientAttentionState>,
}

impl Ask<'_> {
    fn calc(&self) -> &CalculationContext {
        &self.ctx.calculation
    }
    fn revision(&self) -> String {
        self.index.identity.token.clone()
    }
    fn today(&self) -> Option<NaiveDate> {
        self.calc().has_day().then(|| self.calc().today().ok()).flatten()
    }
    fn viewed(&self) -> Period {
        intents::period_for("viewedMonth", self.calc()).expect("a valid context has a viewed month")
    }
}

/// A subject's candidates for a question.
#[derive(Debug, PartialEq, Eq)]
pub enum Resolution {
    One(SubjectRef),
    Many(Vec<SubjectRef>),
    None,
}

/// How well a record's name matches the subject words: exact, then word prefix.
fn closeness(folded: &str, words: &[String]) -> Option<u8> {
    let units = text::units(folded);
    if units == words {
        Some(2)
    } else if text::prefix_of(folded, words) {
        Some(1)
    } else {
        None
    }
}

/// The loan accounts: those with a loan record, and accounts typed as a debt. Read once per index
/// revision: `loan_records::read_loans` inspects every transaction, and ranking asks on each keystroke.
pub fn loan_accounts(ask: &Ask) -> Vec<String> {
    let read = ask.caches.cached("loanAccounts".into(), || {
        let b = &ask.index.budget;
        let mut ids: Vec<String> = crate::loan_records::read_loans(b).into_iter().filter_map(|l| l.account_id).collect();
        if let Ok(view) = ask.caches.accounts(b) {
            for a in &view.accounts {
                let debt = matches!(a.account_type, "mortgage" | "autoLoan" | "studentLoan" | "personalLoan" | "medicalDebt" | "otherDebt");
                if debt && !ids.contains(&a.id) {
                    ids.push(a.id.clone());
                }
            }
        }
        ids.retain(|id| ask.index.account(id).is_some());
        Ok(ids)
    });
    read.map(|ids| ids.as_ref().clone()).unwrap_or_default()
}

fn push(found: &mut Vec<(u8, SubjectRef)>, c: Option<u8>, s: SubjectRef) {
    if let Some(c) = c {
        found.push((c, s));
    }
}

/// The candidates `words` name for `intent`. The best closeness wins; ties are choices.
pub fn resolve(ask: &Ask, intent: IntentKey, words: &[String]) -> Resolution {
    let ix = ask.index;
    let lang = ask.ctx.language();
    let mut found: Vec<(u8, SubjectRef)> = vec![];
    let categories = |found: &mut Vec<(u8, SubjectRef)>, with_groups: bool| {
        for c in ix.categories.iter().filter(|c| c.payment_account.is_none()) {
            push(found, closeness(&c.folded, words), SubjectRef::Category { category_id: c.id.clone() });
        }
        for d in &ix.children {
            push(found, closeness(&d.folded, words), SubjectRef::Subcategory { category_id: d.category_id.clone(), subcategory_id: d.id.clone() });
        }
        if with_groups {
            for g in &ix.groups {
                // A group is named only exactly: "Bills" the group, never a prefix of one.
                push(found, closeness(&g.folded, words).filter(|c| *c == 2), SubjectRef::Group { group: g.name.clone() });
            }
        }
    };
    let generic_loan = intents::generic(words, "loan", lang);
    let generic_card = intents::generic(words, "card", lang);
    match intent {
        IntentKey::Spending | IntentKey::Refunds => {
            categories(&mut found, true);
            for p in &ix.payees {
                push(&mut found, closeness(&p.folded, words), SubjectRef::Payee { payee: p.name.clone() });
            }
        }
        IntentKey::Available | IntentKey::Explain => categories(&mut found, false),
        IntentKey::PayeeCategory => {
            for p in &ix.payees {
                push(&mut found, closeness(&p.folded, words), SubjectRef::Payee { payee: p.name.clone() });
            }
        }
        IntentKey::Balance => {
            for a in &ix.accounts {
                push(&mut found, closeness(&a.folded, words), SubjectRef::Account { account_id: a.id.clone() });
            }
        }
        IntentKey::CardPayment => {
            for a in ix.accounts.iter().filter(|a| a.kind == crate::domain::AccountKind::Credit) {
                push(&mut found, if generic_card { Some(2) } else { closeness(&a.folded, words) }, SubjectRef::Account { account_id: a.id.clone() });
            }
        }
        IntentKey::BillPaid => {
            for s in &ix.schedules {
                push(&mut found, closeness(&s.folded, words), SubjectRef::Schedule { schedule_id: s.id.clone() });
            }
            // A bill named by its category ("rent" for the Rent category's schedule).
            if found.is_empty() {
                for s in &ix.schedules {
                    let named = s.category_id.as_deref().and_then(|c| ix.category(c)).and_then(|c| closeness(&c.folded, words));
                    push(&mut found, named, SubjectRef::Schedule { schedule_id: s.id.clone() });
                }
            }
        }
        IntentKey::LoanPayoff | IntentKey::LoanOwed | IntentKey::ExtraPayment => {
            for id in loan_accounts(ask) {
                let a = ix.account(&id).expect("listed");
                push(&mut found, if generic_loan { Some(2) } else { closeness(&a.folded, words) }, SubjectRef::Loan { account_id: id.clone() });
            }
        }
        IntentKey::Holding => {
            for h in &ix.holdings {
                let symbol = normalize::discovery(&h.symbol);
                let c = if text::units(&symbol) == words { Some(2) } else { closeness(&normalize::discovery(&h.name), words) };
                push(&mut found, c, SubjectRef::Holding { account_id: h.account_id.clone(), symbol: h.symbol.clone() });
            }
        }
        _ => {}
    }
    let Some(best) = found.iter().map(|(c, _)| *c).max() else { return Resolution::None };
    let mut list: Vec<SubjectRef> = found.into_iter().filter(|(c, _)| *c == best).map(|(_, s)| s).collect();
    list.dedup();
    match list.len() {
        1 => Resolution::One(list.remove(0)),
        _ => Resolution::Many(list),
    }
}

// -------------------------------------------------------------------------------------------
// Rows

fn figure(role: &str) -> Figure {
    Figure { role: role.into(), amount: None, count: None, date: None, subject: None, detail: None }
}
fn amount(role: &str, value: i64) -> Figure {
    Figure { amount: Some(value), ..figure(role) }
}

/// The display title of a subject.
pub fn title(ix: &BudgetIndex, s: &SubjectRef) -> String {
    match s {
        SubjectRef::Category { category_id } => ix.category(category_id).map(|c| c.name.clone()).unwrap_or_default(),
        SubjectRef::Subcategory { category_id, subcategory_id } => ix.path(category_id, Some(subcategory_id)).last().cloned().unwrap_or_default(),
        SubjectRef::Group { group } => group.clone(),
        SubjectRef::Account { account_id } | SubjectRef::Loan { account_id } => ix.account(account_id).map(|a| a.name.clone()).unwrap_or_default(),
        SubjectRef::Payee { payee } => payee.clone(),
        SubjectRef::Schedule { schedule_id } => ix.schedules.iter().find(|s| &s.id == schedule_id).map(|s| s.payee.clone()).unwrap_or_default(),
        SubjectRef::Holding { symbol, .. } => symbol.clone(),
        SubjectRef::Term { term_id } => term_id.clone(),
        SubjectRef::Lesson { lesson_id } => lesson_id.clone(),
    }
}

/// A subject's title as a row shows it: [`title`], and a schedule with no payee named as the
/// register and the Schedules page name it, in the request's language ([`schedule_name`]).
pub fn shown_title(ix: &BudgetIndex, s: &SubjectRef, ctx: &SearchContext) -> String {
    match s {
        SubjectRef::Schedule { schedule_id } => ix.schedules.iter().find(|s| &s.id == schedule_id).map(|s| schedule_name(ix, s, ctx)).unwrap_or_default(),
        _ => title(ix, s),
    }
}

/// A schedule's name: its payee, or for one with none the words the register and the Schedules
/// page use, from the engine's own catalog. A transfer is "Transfer: {account}" everywhere; any
/// other is the desktop's Scheduled list's "No payee", and the phones' Schedules page's
/// "Scheduled transaction".
pub fn schedule_name(ix: &BudgetIndex, s: &super::index::ScheduleEntry, ctx: &SearchContext) -> String {
    if !s.payee.is_empty() {
        return s.payee.clone();
    }
    let peer = s.transfer_account_id.as_deref().filter(|p| !p.is_empty());
    crate::i18n::with_language(ctx.language(), || match (peer, ctx.platform) {
        (Some(peer), _) => crate::t!("Transfer: {account}", account = ix.account(peer).map(|a| a.name.clone()).unwrap_or_default()),
        (None, Platform::Desktop) => crate::i18n::tr("No payee").to_owned(),
        (None, _) => crate::i18n::tr("Scheduled transaction").to_owned(),
    })
}

/// The fields that place a subject (its path, account, ordinal among duplicates).
pub fn subject_fields(ix: &BudgetIndex, s: &SubjectRef) -> HitFields {
    let mut f = HitFields::default();
    match s {
        SubjectRef::Category { category_id } => {
            f.category_id = Some(category_id.clone());
            f.path = ix.path(category_id, None);
            if let Some(c) = ix.category(category_id) {
                f.ordinal = (c.ordinal > 1 || ix.categories.iter().any(|o| o.id != c.id && o.folded == c.folded)).then_some(c.ordinal);
                f.inactive = c.hidden;
            }
        }
        SubjectRef::Subcategory { category_id, subcategory_id } => {
            f.category_id = Some(category_id.clone());
            f.subcategory_id = Some(subcategory_id.clone());
            f.path = ix.path(category_id, Some(subcategory_id));
            if let Some(d) = ix.children.iter().find(|d| &d.id == subcategory_id) {
                f.inactive = d.archived;
                f.ordinal = (d.ordinal > 0).then_some(d.ordinal);
            }
        }
        SubjectRef::Group { group } => f.path = vec![group.clone()],
        SubjectRef::Account { account_id } | SubjectRef::Loan { account_id } => {
            f.account_id = Some(account_id.clone());
            f.inactive = ix.account(account_id).is_some_and(|a| a.archived);
        }
        SubjectRef::Schedule { schedule_id } => {
            if let Some(s) = ix.schedules.iter().find(|s| &s.id == schedule_id) {
                f.account_id = Some(s.account_id.clone());
                f.category_id = s.category_id.clone();
                f.date = s.next_date.clone();
                f.amount = Some(s.amount);
                f.inactive = s.paused;
            }
        }
        SubjectRef::Holding { account_id, symbol } => {
            f.account_id = Some(account_id.clone());
            f.labels.insert("symbol".into(), symbol.clone());
            if let Some(h) = ix.holdings.iter().find(|h| &h.account_id == account_id && &h.symbol == symbol) {
                f.amount = Some(h.value);
                f.labels.insert("valuationDate".into(), h.as_of.clone());
            }
        }
        _ => {}
    }
    f
}

/// The record destination of a subject.
pub fn subject_destination(ask: &Ask, s: &SubjectRef) -> Option<SearchDestination> {
    let month = Some(ask.calc().view_month.clone());
    Some(match s {
        SubjectRef::Category { category_id } => to("budget.category", DestinationArgs { category_id: Some(category_id.clone()), month, ..Default::default() }),
        SubjectRef::Subcategory { category_id, subcategory_id } => to("budget.category", DestinationArgs { category_id: Some(category_id.clone()), subcategory_id: Some(subcategory_id.clone()), month, ..Default::default() }),
        SubjectRef::Group { group } => to("budget.group", DestinationArgs { group: Some(group.clone()), month, ..Default::default() }),
        SubjectRef::Account { account_id } => to("accounts.register", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() }),
        SubjectRef::Loan { account_id } => to("loans.details", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() }),
        SubjectRef::Payee { payee } => to("payees.history", DestinationArgs { payee: Some(payee.clone()), ..Default::default() }),
        SubjectRef::Schedule { schedule_id } => to("schedules.template", DestinationArgs { schedule_id: Some(schedule_id.clone()), ..Default::default() }),
        SubjectRef::Holding { account_id, symbol } => to("investments.holding", DestinationArgs { account_id: Some(account_id.clone()), symbol: Some(symbol.clone()), ..Default::default() }),
        SubjectRef::Term { .. } | SubjectRef::Lesson { .. } => return None,
    })
}

fn subject_key(s: &SubjectRef) -> String {
    match s {
        SubjectRef::Category { category_id } => format!("category:{category_id}"),
        SubjectRef::Subcategory { subcategory_id, .. } => format!("subcategory:{subcategory_id}"),
        SubjectRef::Group { group } => format!("group:{group}"),
        SubjectRef::Account { account_id } => format!("account:{account_id}"),
        SubjectRef::Loan { account_id } => format!("loan:{account_id}"),
        SubjectRef::Payee { payee } => format!("payee:{payee}"),
        SubjectRef::Schedule { schedule_id } => format!("schedule:{schedule_id}"),
        SubjectRef::Holding { account_id, symbol } => format!("holding:{account_id}:{symbol}"),
        SubjectRef::Term { term_id } => format!("term:{term_id}"),
        SubjectRef::Lesson { lesson_id } => format!("lesson:{lesson_id}"),
    }
}

fn hit_kind(s: &SubjectRef) -> HitKind {
    match s {
        SubjectRef::Category { .. } => HitKind::Category,
        SubjectRef::Subcategory { .. } => HitKind::Subcategory,
        SubjectRef::Group { .. } => HitKind::Group,
        SubjectRef::Account { .. } => HitKind::Account,
        SubjectRef::Loan { .. } => HitKind::Loan,
        SubjectRef::Payee { .. } => HitKind::Payee,
        SubjectRef::Schedule { .. } => HitKind::Schedule,
        SubjectRef::Holding { .. } => HitKind::Holding,
        SubjectRef::Term { .. } => HitKind::Term,
        SubjectRef::Lesson { .. } => HitKind::Lesson,
    }
}

/// A row asking which subject was meant: one row per candidate, each with the question as a
/// link (`related` role `answer`) and its own record destination.
pub fn choices(ask: &Ask, intent: IntentKey, list: &[SubjectRef], period: Option<&Period>) -> SearchHit {
    let rows = list
        .iter()
        .map(|s| SearchHit {
            key: subject_key(s),
            kind: hit_kind(s),
            reason: MatchReason::Intent,
            title: shown_title(ask.index, s, ask.ctx),
            fields: subject_fields(ask.index, s),
            answer: None,
            choices: vec![],
            destination: subject_destination(ask, s),
            related: vec![Related { role: "answer".into(), destination: None, link: Some(QueryLink { intent, subject: Some(s.clone()), period: period.cloned() }), title: None }],
            score: 0,
        })
        .collect();
    SearchHit {
        key: format!("choices:{}", serde_json::to_value(intent).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()),
        kind: HitKind::Choices,
        reason: MatchReason::Intent,
        title: String::new(),
        fields: HitFields::default(),
        answer: None,
        choices: rows,
        destination: None,
        related: vec![],
        score: 0,
    }
}

fn answer_hit(ask: &Ask, intent: IntentKey, subject: Option<&SubjectRef>, answer: Answer, destination: Option<SearchDestination>, related: Vec<Related>) -> SearchHit {
    let mut fields = subject.map(|s| subject_fields(ask.index, s)).unwrap_or_default();
    if answer.partial {
        fields.labels.insert("status".into(), "partial".into());
    }
    let name = serde_json::to_value(intent).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    SearchHit {
        key: format!("answer:{name}:{}", subject.map(subject_key).unwrap_or_default()),
        kind: HitKind::Answer,
        reason: MatchReason::Intent,
        title: subject.map(|s| shown_title(ask.index, s, ask.ctx)).unwrap_or_default(),
        fields,
        answer: Some(answer),
        choices: vec![],
        destination,
        related,
        score: 0,
    }
}

fn base(ask: &Ask, intent: IntentKey, subject: Option<&SubjectRef>, period: Option<Period>, summary: &str) -> Answer {
    Answer {
        intent,
        subject: subject.cloned(),
        period,
        as_of: if ask.calc().has_day() { ask.calc().as_of_date.clone() } else { ask.calc().as_of_month.clone() },
        figures: vec![],
        summary: summary.into(),
        transactions: vec![],
        lines: vec![],
        partial: false,
    }
}

fn link(role: &str, intent: IntentKey, subject: Option<SubjectRef>, period: Option<Period>) -> Related {
    Related { role: role.into(), destination: None, link: Some(QueryLink { intent, subject, period }), title: None }
}
fn related(role: &str, d: SearchDestination) -> Related {
    Related { role: role.into(), destination: Some(d), link: None, title: None }
}

/// The answer to `intent` about `subject`, or None when the question has no answer here.
pub fn answer(ask: &Ask, intent: IntentKey, subject: Option<&SubjectRef>, period: Option<Period>) -> Result<Option<SearchHit>, String> {
    Ok(match intent {
        IntentKey::Spending => Some(spending(ask, subject, period.unwrap_or_else(|| ask.viewed()))?),
        IntentKey::Available => subject.map(|s| available(ask, s)).transpose()?.flatten(),
        IntentKey::Explain => subject.map(|s| explain(ask, s)).transpose()?.flatten(),
        IntentKey::Balance => subject.map(|s| balance(ask, s)).transpose()?.flatten(),
        IntentKey::PayeeCategory => subject.map(|s| payee_category(ask, s)).flatten(),
        IntentKey::Refunds => Some(refunds(ask, subject, period.unwrap_or_else(|| ask.viewed()))?),
        IntentKey::CardPayment => subject.map(|s| card_payment(ask, s)).transpose()?.flatten(),
        IntentKey::BillsDue => bills_due(ask, period)?,
        IntentKey::ShortBills => short_bills(ask, period)?,
        IntentKey::BillPaid => subject.map(|s| bill_paid(ask, s)).transpose()?.flatten(),
        IntentKey::LoanPayoff => subject.map(|s| loan_payoff(ask, s)).transpose()?.flatten(),
        IntentKey::LoanOwed => loan_owed(ask, subject, period)?,
        IntentKey::ExtraPayment => subject.map(|s| extra_payment(ask, s)).transpose()?.flatten(),
        IntentKey::Holding => subject.and_then(|s| holding(ask, s)),
        IntentKey::Attention => Some(attention(ask)?),
        IntentKey::Define | IntentKey::HowTo | IntentKey::Open => None,
    })
}

// -------------------------------------------------------------------------------------------
// Spending and categories

/// What a subject's spending reads: categories for the report, and the line test.
struct Scope {
    categories: Vec<String>,
    child: Option<String>,
    plain: bool,
    payee: Option<String>,
}

fn scope(ix: &BudgetIndex, subject: Option<&SubjectRef>) -> Scope {
    let mut s = Scope { categories: vec![], child: None, plain: false, payee: None };
    match subject {
        Some(SubjectRef::Category { category_id }) => s.categories = vec![category_id.clone()],
        Some(SubjectRef::Subcategory { category_id, subcategory_id }) => {
            s.categories = vec![category_id.clone()];
            s.child = Some(subcategory_id.clone());
        }
        Some(SubjectRef::Group { group }) => s.categories = ix.categories.iter().filter(|c| &c.group == group).map(|c| c.id.clone()).collect(),
        Some(SubjectRef::Payee { payee }) => s.payee = Some(payee.clone()),
        _ => {}
    }
    s
}

/// Spending over `period` through the Spending visitor: whole months as the report reads them,
/// a day range over its enclosing months with inclusive day bounds. Every contributing line is
/// kept for the register view.
fn spending_lines(ask: &Ask, subject: Option<&SubjectRef>, period: &Period, plain: bool) -> Result<(i64, Vec<LineRef>, Vec<String>), String> {
    let ix = ask.index;
    let mut sc = scope(ix, subject);
    sc.plain = plain;
    let month = |day: &str| day.get(..7).filter(|_| crate::domain::valid_date(day))
        .map(str::to_owned).ok_or_else(|| "Invalid search period".to_owned());
    let filter = crate::reports::Filter { from: month(&period.from)?, to: month(&period.to)?, account_ids: vec![], category_ids: sc.categories.clone() };
    let mut total = 0;
    let mut lines = vec![];
    let mut ids: Vec<String> = vec![];
    // The child each line counts under, as Reports' breakdown resolves it: a reference that
    // doesn't hold here is the parent's own spending.
    let lines_of = crate::subcategories::Lines::new(&ix.budget);
    let child_of = |l: &crate::spending::Line| ix.definitions.line_child(&lines_of, l.entry, l.split).map(|d| d.id.as_str());
    crate::spending::visit(&ix.budget, &filter, |l| {
        if !period.whole_months && (l.entry.date.as_str() < period.from.as_str() || l.entry.date.as_str() > period.to.as_str()) {
            return;
        }
        if let Some(child) = &sc.child {
            if child_of(l) != Some(child.as_str()) {
                return;
            }
        }
        if sc.plain && child_of(l).is_some() {
            return;
        }
        if let Some(p) = &sc.payee {
            if l.payee() != p {
                return;
            }
        }
        total += l.amount;
        lines.push(LineRef { line_key: l.line_key(), category_id: Some(l.category_id.to_owned()), subcategory_id: child_of(l).map(str::to_owned), amount: l.amount });
        if ids.last().map(String::as_str) != Some(l.saved_id) && !ids.iter().any(|i| i == l.saved_id) {
            ids.push(l.saved_id.to_owned());
        }
    })?;
    Ok((total, lines, ids))
}

fn spending(ask: &Ask, subject: Option<&SubjectRef>, period: Period) -> Result<SearchHit, String> {
    let (total, lines, ids) = spending_lines(ask, subject, &period, false)?;
    let mut a = base(ask, IntentKey::Spending, subject, Some(period.clone()), "spentAcross");
    a.figures = vec![amount("spent", total), Figure { count: Some(ids.len() as u32), ..figure("count") }];
    a.transactions = ids.clone();
    a.lines = lines.clone();
    let view = contributions(ids, lines.iter().map(|l| l.line_key.clone()).collect(), &ask.revision());
    // The scoped report reproduces whole months of a category or group; anything else opens the
    // contributing lines.
    let report = period.whole_months && matches!(subject, None | Some(SubjectRef::Category { .. }));
    let destination = if report {
        let category_id = match subject {
            Some(SubjectRef::Category { category_id }) => Some(category_id.clone()),
            _ => None,
        };
        to("report.spending.categories", DestinationArgs { from: Some(period.from.clone()), to: Some(period.to.clone()), category_id, ..Default::default() })
    } else {
        view.clone()
    };
    let mut rel = vec![related("register", view)];
    if let Some(s @ (SubjectRef::Category { .. } | SubjectRef::Subcategory { .. })) = subject {
        rel.push(link("available", IntentKey::Available, Some(s.clone()), None));
    }
    Ok(answer_hit(ask, IntentKey::Spending, subject, a, Some(destination), rel))
}

fn row<'s>(summary: &'s Summary, id: &str) -> Option<&'s crate::domain::CategorySummary> {
    summary.categories.iter().find(|c| c.id == id)
}

fn available(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let (category, child) = match subject {
        SubjectRef::Category { category_id } => (category_id, None),
        SubjectRef::Subcategory { category_id, subcategory_id } => (category_id, Some(subcategory_id)),
        _ => return Ok(None),
    };
    let ctx = ask.calc();
    let summary = ask.caches.summary(&ask.index.budget, &ctx.view_month, ctx)?;
    let Some(r) = row(&summary, category) else { return Ok(None) };
    let mut a = base(ask, IntentKey::Available, Some(subject), Some(ask.viewed()), if child.is_some() { "availableInParent" } else { "availableIn" });
    a.figures = vec![amount("available", r.available), amount("assigned", r.assigned), amount("activity", r.activity)];
    if child.is_some() {
        // A child has no money of its own: Available in its parent.
        a.figures[0].subject = Some(SubjectRef::Category { category_id: category.clone() });
    }
    let parent = SubjectRef::Category { category_id: category.clone() };
    let month = Some(ctx.view_month.clone());
    let mut rel = vec![
        link("spendingThisMonth", IntentKey::Spending, Some(subject.clone()), Some(ask.viewed())),
        related("howItAddsUp", to("budget.explain", DestinationArgs { category_id: Some(category.clone()), month: month.clone(), ..Default::default() })),
        related("activity", to("budget.categoryActivity", DestinationArgs { category_id: Some(category.clone()), month: month.clone(), ..Default::default() })),
    ];
    // The month's target: the base, or a change from a later month (target_changes.rs).
    let has_target = |c: &crate::domain::Category| {
        let c = crate::targets::for_month(c, &ctx.view_month);
        c.target != 0 || c.extra.contains_key("goal")
    };
    if child.is_none() && (r.effective_target.is_some() || ask.index.budget.categories.iter().any(|c| &c.id == category && has_target(c))) {
        rel.push(related("target", to("budget.target", DestinationArgs { category_id: Some(category.clone()), month, ..Default::default() })));
        if let Some(t) = &r.effective_target {
            a.figures.push(amount("target", t.amount));
            if let Some(extra) = crate::funding::removable(r) {
                a.figures.push(amount("removableSurplus", extra));
            }
            a.partial = t.incomplete;
        }
    }
    let destination = subject_destination(ask, if child.is_some() { subject } else { &parent });
    Ok(Some(answer_hit(ask, IntentKey::Available, Some(subject), a, destination, rel)))
}

fn explain(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let (SubjectRef::Category { category_id } | SubjectRef::Subcategory { category_id, .. }) = subject else { return Ok(None) };
    let ctx = ask.calc();
    let summary = ask.caches.summary(&ask.index.budget, &ctx.view_month, ctx)?;
    let Some(r) = row(&summary, category_id) else { return Ok(None) };
    let mut a = base(ask, IntentKey::Explain, Some(subject), Some(ask.viewed()), "howItAddsUp");
    a.figures = vec![amount("carried", r.carried), amount("assigned", r.assigned), amount("activity", r.activity), amount("available", r.available)];
    let moves = super::moves::category_moves(&ask.index.moves, category_id, &ctx.view_month, r.assigned);
    for (index, value) in moves.moves {
        a.figures.push(Figure { detail: Some(index.to_string()), ..amount("move", value) });
    }
    if let Some(rest) = moves.unitemized {
        a.figures.push(amount("notItemized", rest));
    }
    let d = to("budget.explain", DestinationArgs { category_id: Some(category_id.clone()), month: Some(ctx.view_month.clone()), ..Default::default() });
    Ok(Some(answer_hit(ask, IntentKey::Explain, Some(subject), a, Some(d), vec![related("moves", to("budget.moves", DestinationArgs { category_id: Some(category_id.clone()), month: Some(ctx.view_month.clone()), ..Default::default() }))])))
}

fn balance(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let (SubjectRef::Account { account_id } | SubjectRef::Loan { account_id }) = subject else { return Ok(None) };
    let view = ask.caches.accounts(&ask.index.budget)?;
    let Some(acc) = view.accounts.iter().find(|a| &a.id == account_id) else { return Ok(None) };
    let mut a = base(ask, IntentKey::Balance, Some(subject), None, "balanceOf");
    a.figures = vec![amount("balance", acc.balance)];
    let mut f = figure("section");
    f.detail = serde_json::to_value(acc.section).ok().and_then(|v| v.as_str().map(str::to_owned));
    a.figures.push(f);
    Ok(Some(answer_hit(ask, IntentKey::Balance, Some(subject), a, subject_destination(ask, &SubjectRef::Account { account_id: account_id.clone() }), vec![])))
}

/// Today's choice for a payee beside the categories its saved receipts are in. The past is
/// never attributed to today's rule.
fn payee_category(ask: &Ask, subject: &SubjectRef) -> Option<SearchHit> {
    let SubjectRef::Payee { payee } = subject else { return None };
    let ix = ask.index;
    let projection = ask.caches.projection(&ix.budget);
    let key = crate::workflows::normalize_payee(payee);
    let today = projection.contexts.get(crate::payee_choice::BUDGET_CONTEXT).and_then(|d| d.outflow.get(&key));
    let mut a = base(ask, IntentKey::PayeeCategory, Some(subject), None, "payeeChoice");
    let mut now = figure("today");
    match today {
        Some(c) => {
            now.detail = Some(match c.source {
                crate::payee_choice::Source::Default => "savedDefault".into(),
                crate::payee_choice::Source::History => "history".into(),
            });
            now.subject = Some(match &c.subcategory_id {
                Some(child) => SubjectRef::Subcategory { category_id: c.category_id.clone(), subcategory_id: child.clone() },
                None => SubjectRef::Category { category_id: c.category_id.clone() },
            });
        }
        None => now.detail = Some("none".into()),
    }
    a.figures.push(now);
    // Where its saved receipts went: categories by count, split payees included.
    let mut saved: BTreeMap<String, (u32, String)> = BTreeMap::new();
    for t in &ix.budget.transactions {
        for s in &t.splits {
            if crate::ledger::split_payee(t, s) != payee {
                continue;
            }
            if let Some(c) = s.category_id.as_deref() {
                let e = saved.entry(c.to_owned()).or_insert((0, String::new()));
                e.0 += 1;
                if t.date > e.1 {
                    e.1 = t.date.clone();
                }
            }
        }
    }
    let mut saved: Vec<(String, (u32, String))> = saved.into_iter().collect();
    saved.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(b.1 .1.cmp(&a.1 .1)));
    for (c, (count, last)) in saved {
        a.figures.push(Figure { count: Some(count), date: Some(last), subject: Some(SubjectRef::Category { category_id: c }), ..figure("saved") });
    }
    let rel = vec![related("payeeRules", to("payees.rules", DestinationArgs { payee: Some(payee.clone()), ..Default::default() }))];
    Some(answer_hit(ask, IntentKey::PayeeCategory, Some(subject), a, subject_destination(ask, subject), rel))
}

fn refunds(ask: &Ask, subject: Option<&SubjectRef>, period: Period) -> Result<SearchHit, String> {
    let (_, lines, _) = spending_lines(ask, subject, &period, false)?;
    let credits: Vec<LineRef> = lines.into_iter().filter(|l| l.amount < 0).collect();
    let mut a = base(ask, IntentKey::Refunds, subject, Some(period), "refunds");
    let mut ids: Vec<String> = vec![];
    let mut rel = vec![];
    for l in &credits {
        let id = l.line_key.rsplit_once(':').map(|(id, _)| id.to_owned()).unwrap_or_default();
        let date = ask.index.transaction(&id).map(|t| t.date.clone());
        a.figures.push(Figure {
            date,
            subject: l.category_id.clone().map(|c| match &l.subcategory_id {
                Some(child) => SubjectRef::Subcategory { category_id: c, subcategory_id: child.clone() },
                None => SubjectRef::Category { category_id: c },
            }),
            ..amount("refund", -l.amount)
        });
        // A credit linked to the expense it reimburses: that link, and no invented pairing.
        if let Some(t) = ask.index.transaction(&id) {
            for s in &t.splits {
                if let Some(expense) = crate::reimburse::link(s) {
                    if ask.index.transaction(expense).is_some() {
                        rel.push(related("reimburses", to("transactions.focus", DestinationArgs { transaction_id: Some(expense.to_owned()), revision: Some(ask.revision()), ..Default::default() })));
                    }
                }
            }
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    a.figures.insert(0, Figure { count: Some(ids.len() as u32), ..figure("count") });
    a.transactions = ids.clone();
    a.lines = credits.clone();
    let view = contributions(ids, credits.iter().map(|l| l.line_key.clone()).collect(), &ask.revision());
    Ok(answer_hit(ask, IntentKey::Refunds, subject, a, Some(view), rel))
}

fn card_payment(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let SubjectRef::Account { account_id } = subject else { return Ok(None) };
    let ix = ask.index;
    let Some(payment) = ix.categories.iter().find(|c| c.payment_account.as_deref() == Some(account_id.as_str())) else { return Ok(None) };
    let ctx = ask.calc();
    let summary = ask.caches.summary(&ix.budget, &ctx.view_month, ctx)?;
    let owed = summary.accounts.iter().find(|a| &a.id == account_id).map_or(0, |a| (-a.balance).max(0));
    let held = row(&summary, &payment.id).map_or(0, |r| r.available);
    let mut a = base(ask, IntentKey::CardPayment, Some(subject), Some(ask.viewed()), "cardPayment");
    a.figures = vec![amount("available", held), amount("owed", owed), amount("short", (owed - held).max(0))];
    let month = Some(ctx.view_month.clone());
    let rel = vec![
        related("howItAddsUp", to("budget.explain", DestinationArgs { category_id: Some(payment.id.clone()), month: month.clone(), ..Default::default() })),
        related("payCard", to("accounts.payCard", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() })),
    ];
    let d = to("accounts.cardPayment", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() });
    Ok(Some(answer_hit(ask, IntentKey::CardPayment, Some(subject), a, Some(d), rel)))
}

// -------------------------------------------------------------------------------------------
// Bills

fn days_after(ask: &Ask, days: i64) -> Option<String> {
    ask.today().map(|t| (t + Duration::days(days)).to_string())
}

fn window(ask: &Ask, period: Option<Period>) -> Option<Period> {
    period.or_else(|| intents::period_for("next7Days", ask.calc()))
}

fn bills_due(ask: &Ask, period: Option<Period>) -> Result<Option<SearchHit>, String> {
    let Some(period) = window(ask, period) else { return Ok(None) };
    if !ask.calc().has_day() {
        return Ok(None);
    }
    let occ = ask.caches.occurrences(&ask.index.budget, ask.calc(), &period.to)?;
    let mut a = base(ask, IntentKey::BillsDue, None, Some(period.clone()), "billsDue");
    let mut total = 0;
    let mut rows = vec![];
    for item in occ.items.iter().filter(|i| i.due_date.as_str() >= period.from.as_str() && i.due_date.as_str() <= period.to.as_str()) {
        let subject = match &item.key {
            crate::occurrences::Key::Schedule { schedule_id, .. } => SubjectRef::Schedule { schedule_id: schedule_id.clone() },
            crate::occurrences::Key::Loan { loan_account_id, .. } => SubjectRef::Loan { account_id: loan_account_id.clone() },
        };
        total += item.remaining;
        rows.push(Figure { date: Some(item.due_date.clone()), subject: Some(subject), detail: serde_json::to_value(item.status).ok().and_then(|v| v.as_str().map(str::to_owned)), ..amount("bill", item.remaining) });
    }
    a.figures.push(Figure { count: Some(rows.len() as u32), ..amount("total", total) });
    a.figures.extend(rows);
    // Arrears apart, grouped by schedule or loan with count, total and span.
    for ar in &occ.arrears {
        let subject = ar.schedule_id.clone().map(|schedule_id| SubjectRef::Schedule { schedule_id }).or_else(|| ar.loan_account_id.clone().map(|account_id| SubjectRef::Loan { account_id }));
        a.figures.push(Figure { count: Some(ar.count as u32), date: Some(ar.earliest.clone()), detail: Some(ar.latest.clone()), subject, ..amount("arrears", ar.total) });
    }
    a.partial = occ.incomplete;
    let rel = vec![link("shortBills", IntentKey::ShortBills, None, Some(period.clone()))];
    Ok(Some(answer_hit(ask, IntentKey::BillsDue, None, a, Some(to("schedules.list", DestinationArgs::default())), rel)))
}

/// The widget's own short-bill list for the window (3, 7 or 14 days).
fn short_bills(ask: &Ask, period: Option<Period>) -> Result<Option<SearchHit>, String> {
    if !ask.calc().has_day() {
        return Ok(None);
    }
    let days: u32 = match period.as_ref().map(|p| p.rule.as_str()) {
        Some("next3Days") => 3,
        Some("next14Days") => 14,
        _ => 7,
    };
    let period = intents::period_for(&format!("next{days}Days"), ask.calc());
    let read = ask.caches.short_bills(&ask.index.budget, &ask.calc().as_of_date, days)?;
    let (bills, complete) = (read.0.as_slice(), read.1);
    let summary = if bills.is_empty() { if complete { "noShortBills" } else { "shortBillsUnknown" } } else { "shortBills" };
    let mut a = base(ask, IntentKey::ShortBills, None, period, summary);
    a.figures.push(Figure { count: Some(bills.len() as u32), ..figure("count") });
    for b in bills {
        let subject = b.schedule_id.clone().map(|schedule_id| SubjectRef::Schedule { schedule_id }).or_else(|| b.loan_account_id.clone().map(|account_id| SubjectRef::Loan { account_id }));
        let overdue = b.due_date.as_deref().is_some_and(|d| d < ask.calc().as_of_date.as_str());
        a.figures.push(Figure {
            date: Some(b.due_date.clone().unwrap_or_else(|| b.date.clone())),
            subject,
            detail: overdue.then(|| "arrears".to_owned()),
            ..amount("short", b.shortfall.unwrap_or(b.short))
        });
    }
    a.partial = !complete;
    let d = to("bills.funding", DestinationArgs { from: Some(ask.calc().as_of_date.clone()), to: days_after(ask, i64::from(days)), ..Default::default() });
    Ok(Some(answer_hit(ask, IntentKey::ShortBills, None, a, Some(d), vec![])))
}

/// Only an explicit schedule link or a generated occurrence ID counts as a payment.
fn bill_paid(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let SubjectRef::Schedule { schedule_id } = subject else { return Ok(None) };
    let ix = ask.index;
    let Some(s) = ix.schedules.iter().find(|s| &s.id == schedule_id) else { return Ok(None) };
    let today = ask.calc().as_of_date.clone();
    let posted = ix
        .budget
        .transactions
        .iter()
        .filter_map(|t| {
            let (id, due) = crate::schedules::posted_occurrence(t)?;
            (id == schedule_id).then(|| (due.to_owned(), t))
        })
        .filter(|(due, _)| due.as_str() <= today.as_str())
        .max_by(|a, b| a.0.cmp(&b.0));
    let due_now = s.next_date.as_deref().filter(|d| !s.paused && *d <= today.as_str());
    // A payee's history only for a schedule that names one.
    let mut rel: Vec<Related> = (!s.payee.is_empty()).then(|| related("payeeHistory", to("payees.history", DestinationArgs { payee: Some(s.payee.clone()), ..Default::default() }))).into_iter().collect();
    rel.push(related("schedule", to("schedules.template", DestinationArgs { schedule_id: Some(schedule_id.clone()), ..Default::default() })));
    let (summary, date, destination) = match (due_now, &posted) {
        (None, Some((due, t))) => (
            "linkedEntry",
            due.clone(),
            to("transactions.focus", DestinationArgs { transaction_id: Some(t.id.clone()), revision: Some(ask.revision()), ..Default::default() }),
        ),
        (Some(due), _) => ("noLinkedEntry", due.to_owned(), to("schedules.occurrence", DestinationArgs { schedule_id: Some(schedule_id.clone()), due_date: Some(due.to_owned()), ..Default::default() })),
        (None, None) => ("noLinkedEntry", s.next_date.clone().unwrap_or_default(), to("schedules.template", DestinationArgs { schedule_id: Some(schedule_id.clone()), ..Default::default() })),
    };
    let mut a = base(ask, IntentKey::BillPaid, Some(subject), None, summary);
    let paid = posted.as_ref().filter(|_| summary == "linkedEntry").map(|(_, t)| t.amount.abs());
    a.figures.push(Figure { date: Some(date), amount: paid.or(Some(s.amount.abs())), ..figure("due") });
    if let Some((_, t)) = posted.as_ref().filter(|_| summary == "linkedEntry") {
        a.transactions = vec![t.id.clone()];
    }
    // Missed dates of this schedule, grouped.
    if ask.calc().has_day() {
        if let Ok(occ) = ask.caches.occurrences(&ix.budget, ask.calc(), &today) {
            for ar in occ.arrears.iter().filter(|ar| ar.schedule_id.as_deref() == Some(schedule_id.as_str())) {
                a.figures.push(Figure { count: Some(ar.count as u32), date: Some(ar.earliest.clone()), detail: Some(ar.latest.clone()), ..amount("arrears", ar.total) });
            }
        }
    }
    Ok(Some(answer_hit(ask, IntentKey::BillPaid, Some(subject), a, Some(destination), rel)))
}

// -------------------------------------------------------------------------------------------
// Loans and holdings

fn loan_read(ask: &Ask, account: &str) -> Result<crate::loan_reads::LoanRead, String> {
    crate::loan_reads::summary(&ask.index.budget, &json!({ "accountId": account, "context": ask.calc() }))
}

/// What is owed on a loan: the loan read's balance, or for an account with no loan record the
/// account's own balance as an amount owed.
fn owed(ask: &Ask, account: &str, read: Option<&crate::loan_reads::LoanRead>) -> i64 {
    match read.filter(|r| r.unavailable.is_none()) {
        Some(r) => r.balance,
        None => ask.caches.accounts(&ask.index.budget).ok().and_then(|v| v.accounts.iter().find(|a| a.id == account).map(|a| (-a.balance).max(0))).unwrap_or(0),
    }
}

fn loan_payoff(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let SubjectRef::Loan { account_id } = subject else { return Ok(None) };
    if !ask.calc().has_day() {
        return Ok(None);
    }
    let read = loan_read(ask, account_id)?;
    let details = to("loans.details", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() });
    let mut rel = vec![related("scenario", to("loans.scenario", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() }))];
    let planned = read.basis == crate::loan_reads::Basis::Plan;
    let a = match (&read.current, planned) {
        (Some(p), true) => {
            let mut a = base(ask, IntentKey::LoanPayoff, Some(subject), None, "loanPayoff");
            a.figures = vec![
                Figure { date: Some(p.payoff_date.clone()), ..figure("payoff") },
                Figure { count: Some(p.payments_left as u32), ..figure("paymentsLeft") },
                amount("regularMonthly", p.regular_monthly),
                amount("balance", read.balance),
            ];
            a.partial = read.incomplete;
            a
        }
        _ => {
            // No saved plan: the balance, any terms-based estimate, and Set up a plan. The
            // monthly requirement is unavailable.
            let mut a = base(ask, IntentKey::LoanPayoff, Some(subject), None, "planlessLoan");
            a.figures = vec![amount("balance", owed(ask, account_id, Some(&read)))];
            if let Some(p) = read.current.as_ref().filter(|_| read.unavailable.is_none()) {
                a.figures.push(Figure { date: Some(p.payoff_date.clone()), detail: Some("estimate".into()), ..figure("payoff") });
            }
            rel.insert(0, related("setUpPlan", to("loans.setup", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() })));
            a
        }
    };
    Ok(Some(answer_hit(ask, IntentKey::LoanPayoff, Some(subject), a, Some(details), rel)))
}

/// What is owed this month on each loan (or one): required remaining, earlier required arrears
/// and optional extras kept apart, from the loan's own timeline.
fn loan_owed(ask: &Ask, subject: Option<&SubjectRef>, period: Option<Period>) -> Result<Option<SearchHit>, String> {
    if !ask.calc().has_day() {
        return Ok(None);
    }
    let Some(period) = period.or_else(|| intents::period_for("thisMonth", ask.calc())) else { return Ok(None) };
    let loans: Vec<String> = match subject {
        Some(SubjectRef::Loan { account_id }) => vec![account_id.clone()],
        Some(_) => return Ok(None),
        None => loan_accounts(ask),
    };
    let mut a = base(ask, IntentKey::LoanOwed, subject, Some(period.clone()), "loanOwed");
    let (mut required, mut arrears, mut extra) = (0, 0, 0);
    for id in &loans {
        let s = Some(SubjectRef::Loan { account_id: id.clone() });
        match crate::loan_timeline::for_loan(&ask.index.budget, id, &ask.calc().as_of_date) {
            Ok(t) => {
                let (mut r, mut o, mut x) = (0, 0, 0);
                for i in &t.installments {
                    if i.due_date.as_str() < period.from.as_str() {
                        if i.overdue {
                            o += i.required_remaining();
                        }
                    } else if i.due_date.as_str() <= period.to.as_str() {
                        r += i.required_remaining();
                        x += i.extra_remaining();
                    }
                }
                a.figures.push(Figure { subject: s.clone(), ..amount("required", r) });
                a.figures.push(Figure { subject: s.clone(), ..amount("arrears", o) });
                a.figures.push(Figure { subject: s, ..amount("extra", x) });
                a.partial |= t.incomplete;
                (required, arrears, extra) = (required + r, arrears + o, extra + x);
            }
            Err(_) => {
                let read = loan_read(ask, id).ok();
                a.figures.push(Figure { amount: Some(owed(ask, id, read.as_ref())), subject: s, detail: Some("noPlan".into()), ..figure("planless") });
            }
        }
    }
    a.figures.splice(0..0, [amount("totalRequired", required), amount("totalArrears", arrears), amount("totalExtra", extra)]);
    let d = match subject {
        Some(SubjectRef::Loan { account_id }) => to("loans.details", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() }),
        _ => to("loans.compare", DestinationArgs::default()),
    };
    Ok(Some(answer_hit(ask, IntentKey::LoanOwed, subject, a, Some(d), vec![])))
}

fn extra_payment(ask: &Ask, subject: &SubjectRef) -> Result<Option<SearchHit>, String> {
    let SubjectRef::Loan { account_id } = subject else { return Ok(None) };
    if !ask.calc().has_day() {
        return Ok(None);
    }
    let read = loan_read(ask, account_id)?;
    let mut a = base(ask, IntentKey::ExtraPayment, Some(subject), None, "extraPayment");
    a.figures.push(amount("balance", owed(ask, account_id, Some(&read))));
    if let Some(p) = read.current.as_ref().filter(|_| read.basis == crate::loan_reads::Basis::Plan) {
        a.figures.push(amount("regularMonthly", p.regular_monthly));
    }
    let d = to("loans.scenario", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() });
    let rel = vec![related("recordPayment", to("loans.recordPayment", DestinationArgs { account_id: Some(account_id.clone()), ..Default::default() }))];
    Ok(Some(answer_hit(ask, IntentKey::ExtraPayment, Some(subject), a, Some(d), rel)))
}

fn holding(ask: &Ask, subject: &SubjectRef) -> Option<SearchHit> {
    let SubjectRef::Holding { account_id, symbol } = subject else { return None };
    let h = ask.index.holdings.iter().find(|h| &h.account_id == account_id && &h.symbol == symbol)?;
    let mut a = base(ask, IntentKey::Holding, Some(subject), None, "holdingValue");
    a.figures = vec![Figure { date: Some(h.as_of.clone()), ..amount("value", h.value) }];
    Some(answer_hit(ask, IntentKey::Holding, Some(subject), a, subject_destination(ask, subject), vec![]))
}

// -------------------------------------------------------------------------------------------
// Attention

/// The attention read (`attention::attention`), as the attention overview shows it: each group
/// its own figure (kind, availability, count when known) and destination, the client's groups
/// with their handles. Groups overlap and are never added into one total; a group whose read
/// failed is unavailable, and nothing is all clear unless the read says so.
fn attention(ask: &Ask) -> Result<SearchHit, String> {
    let ix = ask.index;
    let mut a = base(ask, IntentKey::Attention, None, None, "attention");
    let budget_id = ask.ctx.budget.as_ref().map(|b| b.id.as_str());
    let read = match ask.caches.attention(&ix.budget, ask.calc(), ask.client, budget_id) {
        Ok(read) => read,
        // A read that failed (no local day) is never all clear.
        Err(_) => {
            a.partial = true;
            return Ok(answer_hit(ask, IntentKey::Attention, None, a, Some(to("attention.overview", DestinationArgs::default())), vec![]));
        }
    };
    let name = |v: serde_json::Result<serde_json::Value>| v.ok().and_then(|v| v.as_str().map(str::to_owned));
    let mut rel = vec![];
    for g in &read.groups {
        let role = name(serde_json::to_value(g.kind)).unwrap_or_default();
        let complete_empty = g.availability == Availability::Complete && g.count == Some(0);
        if complete_empty {
            continue;
        }
        a.figures.push(Figure { count: g.count.map(|c| c as u32), detail: name(serde_json::to_value(g.availability)), ..figure(&role) });
        let args = match (g.kind, &g.handle) {
            (_, Some(handle)) => DestinationArgs { handle: Some(handle.clone()), ..Default::default() },
            (AttentionKind::Overspent | AttentionKind::Underfunded, None) => DestinationArgs { month: Some(read.month.clone()), ..Default::default() },
            // Counted through the as-of day: the list ends there too (later entries aren't counted).
            (AttentionKind::NeedsCategory | AttentionKind::Unapproved | AttentionKind::Flagged, None) => DestinationArgs { to: Some(read.as_of_date.clone()), ..Default::default() },
            _ => DestinationArgs::default(),
        };
        let d = SearchDestination { key: DestinationKey(g.destination.clone()), args };
        // A client's own key is shown only when it is registered with the arguments it needs.
        if super::registry::check(&d).is_ok() {
            rel.push(related(&role, d));
        }
    }
    a.partial = !read.complete || read.client_mismatch;
    if read.all_clear {
        a.summary = "nothingNeedsAttention".into();
    }
    Ok(answer_hit(ask, IntentKey::Attention, None, a, Some(to("attention.overview", DestinationArgs::default())), rel))
}

#[cfg(test)]
#[test]
fn a_missed_payments_prefix_does_not_materialize_the_attention_overview() {
    use super::tests::{engine, Env};
    let mut env = Env::new(engine(), "2026-12", "2026-12-17");
    env.ctx.platform = Platform::Android;
    env.ask("M");
    let keys = || env.caches.reads.lock().unwrap().keys().cloned().collect::<Vec<_>>();
    let first = keys();
    assert!(first.iter().any(|key| key.ends_with("|schedules.missed")), "{first:?}");
    assert!(!first.iter().any(|key| key.starts_with("attention|")));
    env.ask("What needs attention?");
    assert!(keys().iter().any(|key| key.starts_with("attention|")));
}
