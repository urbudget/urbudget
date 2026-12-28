//! Search engine evidence (Request 57): the review's checks S07, S08, S09, S10 and S13 on the
//! synthetic fixtures. Each test names its check. Fixtures:
//! - `shared/fixtures/search-sample.json`: the review's December budget.
//! - `shared/fixtures/search-engine.json`: English names for ranking, choices, bills, loans and
//!   holdings, as of 17 December 2026.
//! - `shared/fixtures/subcategories.json`, case A4, raised to schema 3.
use super::answers::Caches;
use super::contract::*;
use super::index::BudgetIndex;
use super::learn;
use super::run::{search, Binding, BudgetSource, Sources};
use crate::calendar::CalculationContext;
use crate::domain::Budget;
use std::sync::Arc;

const SAMPLE: &str = include_str!("../../../../shared/fixtures/search-sample.json");
const ENGINE: &str = include_str!("../../../../shared/fixtures/search-engine.json");
const SUBCATEGORIES: &str = include_str!("../../../../shared/fixtures/subcategories.json");

/// The review's sample budget (S07).
pub fn sample() -> Budget {
    let b: Budget = serde_json::from_str(SAMPLE).unwrap();
    crate::domain::validate(&b).unwrap();
    b
}

/// The engine fixture.
pub fn engine() -> Budget {
    let doc: serde_json::Value = serde_json::from_str(ENGINE).unwrap();
    let b: Budget = serde_json::from_value(doc["budget"].clone()).unwrap();
    crate::domain::validate(&b).unwrap();
    b
}

/// Subcategory case A4 at schema 3 (S08).
pub fn a4() -> Budget {
    let doc: serde_json::Value = serde_json::from_str(SUBCATEGORIES).unwrap();
    let mut b: Budget = serde_json::from_value(doc["budget"].clone()).unwrap();
    b.transactions = serde_json::from_value(doc["cases"]["A4"]["transactions"].clone()).unwrap();
    crate::format::raise_to_floor(&mut b, 0);
    b.schema_version = b.schema_version.max(3);
    crate::domain::validate(&b).unwrap();
    b
}

pub struct Env {
    pub index: BudgetIndex,
    pub caches: Caches,
    pub ctx: SearchContext,
    pub saved_views: Vec<SavedViewRef>,
    pub attention: Option<ClientAttentionState>,
}

pub fn context(platform: Platform, view_month: &str, today: &str) -> SearchContext {
    SearchContext {
        scene: "main".into(),
        profile: String::new(),
        budget: Some(BudgetIdentity { id: "budget-1".into(), token: "token-1".into(), draft_generation: 0 }),
        access: Access::Open,
        platform,
        capabilities: vec![],
        handlers: vec![],
        language: "en".into(),
        attention_revision: None,
        formatting: Formatting::default(),
        privacy: Privacy::default(),
        calculation: CalculationContext::new(view_month, today).unwrap(),
        page: PageContext::default(),
    }
}

impl Env {
    pub fn new(b: Budget, view_month: &str, today: &str) -> Self {
        let ctx = context(Platform::Desktop, view_month, today);
        let index = BudgetIndex::build(Arc::new(b), ctx.budget.clone().unwrap());
        Env { index, caches: Caches::default(), ctx, saved_views: vec![], attention: None }
    }
    pub fn request(&self, req: &SearchRequest) -> SearchPage {
        let learn = learn::index(self.ctx.platform, self.ctx.language());
        let src = Sources { budget: BudgetSource::Ready(&self.index, &self.caches), learn: &learn, saved_views: Some(&self.saved_views), attention: self.attention.as_ref() };
        let binding = Binding { session: "s1".into(), request: req.request, context_key: self.ctx.key(), language_epoch: 1 };
        search(&self.ctx, req, &src, &binding, &|| false).unwrap()
    }
    pub fn ask(&self, text: &str) -> SearchPage {
        self.request(&SearchRequest { session: "s1".into(), request: 1, text: text.into(), ..Default::default() })
    }
    pub fn link(&self, link: QueryLink) -> SearchPage {
        self.request(&SearchRequest { session: "s1".into(), request: 2, link: Some(link), ..Default::default() })
    }
}

pub fn answer(page: &SearchPage) -> &Answer {
    page.best.as_ref().and_then(|b| b.answer.as_ref()).unwrap_or_else(|| panic!("no answer: {:#?}", page.best))
}
pub fn figure(a: &Answer, role: &str) -> Option<i64> {
    a.figures.iter().find(|f| f.role == role).and_then(|f| f.amount)
}
pub fn count(a: &Answer, role: &str) -> Option<u32> {
    a.figures.iter().find(|f| f.role == role).and_then(|f| f.count)
}
fn keys(page: &SearchPage, kind: GroupKind) -> Vec<String> {
    page.groups.iter().find(|g| g.kind == kind).map(|g| g.hits.iter().map(|h| h.key.clone()).collect()).unwrap_or_default()
}

/// S07: both paths to December Groceries give one answer from one read.
#[test]
fn s07_both_paths_to_december_groceries_agree() {
    let env = Env::new(sample(), "2026-12", "2026-12-17");
    // Path 1: the typed question.
    let typed = env.ask("How much did I spend on groceries in December 2026?");
    let a = answer(&typed);
    assert_eq!(a.subject, Some(SubjectRef::Category { category_id: "food".into() }));
    assert_eq!(figure(a, "spent"), Some(6420));
    let lines: Vec<(&str, i64)> = a.lines.iter().map(|l| (l.line_key.as_str(), l.amount)).collect();
    assert_eq!(lines, vec![("small:0", 2000), ("mixed:0", 5420), ("credit:0", -1000)]);
    // Path 2: the category row's Spending this month, run as a link.
    let row = env.ask("groceries");
    let best = row.best.as_ref().unwrap();
    assert_eq!((best.kind, best.key.as_str(), best.fields.available), (HitKind::Category, "category:food", Some(13580)));
    let spending = best.related.iter().find(|r| r.role == "spendingThisMonth").and_then(|r| r.link.clone()).unwrap();
    let linked = env.link(spending);
    let b = answer(&linked);
    assert_eq!((b.figures.clone(), b.lines.clone(), b.transactions.clone()), (a.figures.clone(), a.lines.clone(), a.transactions.clone()));
    // Available from the same month's calculation.
    let left = env.ask("How much is left in groceries?");
    let c = answer(&left);
    assert_eq!((figure(c, "available"), figure(c, "assigned"), figure(c, "activity")), (Some(13580), Some(20000), Some(-6420)));
    // The answer opens the scoped report; its register view lists exactly the contributions.
    let d = typed.best.as_ref().unwrap().destination.as_ref().unwrap();
    assert_eq!(d.key.as_str(), "report.spending.categories");
    let view = typed.best.as_ref().unwrap().related.iter().find(|r| r.role == "register").and_then(|r| r.destination.clone()).unwrap();
    assert_eq!(view.args.transaction_ids, Some(vec!["small".to_owned(), "mixed".to_owned(), "credit".to_owned()]));
    assert!(view.args.filters.is_empty());
}

/// S08: the schema 3 subcategory fixture A4.
#[test]
fn s08_subcategory_answers_match_the_resolver() {
    let env = Env::new(a4(), "2026-10", "2026-10-20");
    let spent = |text: &str| figure(answer(&env.ask(text)), "spent");
    assert_eq!(spent("How much did I spend on food & drinks?"), Some(5500));
    assert_eq!(spent("How much did I spend on groceries?"), Some(4000));
    assert_eq!(spent("How much did I spend on coffee?"), Some(500));
    // No subcategory: the parent's plain lines.
    let plain = env.link(QueryLink { intent: IntentKey::Spending, subject: Some(SubjectRef::Category { category_id: "food".into() }), period: None });
    assert_eq!(figure(answer(&plain), "spent"), Some(5500));
    // A child has Available in its parent.
    let left = env.ask("How much is left in groceries?");
    let a = answer(&left);
    assert_eq!((a.summary.as_str(), figure(a, "available")), ("availableInParent", Some(44500)));
    assert_eq!(a.figures[0].subject, Some(SubjectRef::Category { category_id: "food".into() }));
    // The card's payment reserve.
    let card = env.ask("Why is my card payment short?");
    let c = answer(&card);
    assert_eq!(figure(c, "available"), Some(4500));
    // The children are searchable by path, with the parent's Available.
    let row = env.ask("coffee");
    let best = row.best.as_ref().unwrap();
    assert_eq!((best.kind, best.fields.path.clone(), best.fields.available), (HitKind::Subcategory, vec!["Everyday".to_owned(), "Food & Drinks".to_owned(), "Coffee".to_owned()], Some(44500)));
}

#[test]
fn s08_plain_spending_counts_only_lines_without_a_child() {
    let env = Env::new(a4(), "2026-10", "2026-10-20");
    let ask = super::answers::Ask { index: &env.index, ctx: &env.ctx, caches: &env.caches, client: None };
    let p = super::intents::period_for("viewedMonth", &env.ctx.calculation).unwrap();
    let hit = super::answers::answer(&ask, IntentKey::Spending, Some(&SubjectRef::Category { category_id: "food".into() }), Some(p)).unwrap().unwrap();
    let a = hit.answer.unwrap();
    let plain: i64 = a.lines.iter().filter(|l| l.subcategory_id.is_none()).map(|l| l.amount).sum();
    assert_eq!(plain, 1000);
}

/// S10: ambiguity gives choices, never one answer.
#[test]
fn s10_ambiguous_names_ask_which_one() {
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    let fuel = env.ask("How much did I spend on fuel last month?");
    let best = fuel.best.as_ref().unwrap();
    assert_eq!(best.kind, HitKind::Choices);
    let paths: Vec<Vec<String>> = best.choices.iter().map(|c| c.fields.path.clone()).collect();
    assert_eq!(paths, vec![vec!["Everyday".to_owned(), "Fuel".to_owned()], vec!["Travel".to_owned(), "Fuel".to_owned()]]);
    // Picking one runs the same question for it, with the period kept.
    let pick = best.choices[0].related[0].link.clone().unwrap();
    assert_eq!(pick.period.as_ref().unwrap().from, "2026-11-01");
    assert_eq!(figure(answer(&env.link(pick)), "spent"), Some(6000));
    // Two cards: which one.
    assert_eq!(env.ask("Why is my card payment short?").best.unwrap().kind, HitKind::Choices);
    // The same symbol in two accounts.
    let vti = env.ask("What is VTI worth?").best.unwrap();
    assert_eq!((vti.kind, vti.choices.len()), (HitKind::Choices, 2));
    // Two loans: which one.
    assert_eq!(env.ask("When will I finish my loan?").best.unwrap().kind, HitKind::Choices);
    // A name no record has: no answer, no financial conclusion.
    let none = env.ask("How much did I spend on xyzzy?");
    assert!(none.best.as_ref().is_none_or(|b| b.answer.is_none() && b.kind != HitKind::Choices));
}

/// S10: the plan's ranking examples.
#[test]
fn s10_ranking_examples() {
    let mut b = engine();
    b.categories.push(crate::domain::Category { extra: Default::default(), id: "avail".into(), name: "Available".into(), group: "Everyday".into(), target: 0 });
    let env = Env::new(b, "2026-12", "2026-12-17");
    // `Available`: the exact category first; the definition and lesson still shown.
    let page = env.ask("Available");
    assert_eq!(page.best.as_ref().unwrap().key, "category:avail");
    let learn = keys(&page, GroupKind::Learn);
    assert!(learn.contains(&"term:available".to_owned()), "{learn:?}");
    // `what does available mean`: the definition, linked to its lesson.
    let page = env.ask("what does available mean");
    let best = page.best.as_ref().unwrap();
    assert_eq!((best.key.as_str(), best.reason), ("term:available", MatchReason::Intent));
    assert!(best.related.iter().any(|r| r.role == "lesson"));
    // `open reports`: Reports, with Learn's Reports content beside it.
    let page = env.ask("open reports");
    assert_eq!(page.best.as_ref().unwrap().key, "destination:reports.overview");
    assert!(keys(&page, GroupKind::Learn).iter().any(|k| k.ends_with(":reports")));
    // `Mapel`: a correction offered, the query kept.
    let page = env.ask("Mapel");
    assert!(page.suggestions.iter().any(|s| matches!(s, Suggestion::Correction { text, replaces } if text == "Maple" && replaces == "mapel")), "{:?}", page.suggestions);
    // `03/04` in a day-month budget: a labelled date choice, no year assumed.
    let page = env.ask("03/04");
    assert!(page.suggestions.contains(&Suggestion::Date { day: 3, month: 4, year: None, phrase: "03/04".into(), date_format: "dmy".into() }), "{:?}", page.suggestions);
    // A payee prefix: the payee before its purchases, the shorter name first.
    let page = env.ask("Maple");
    assert_eq!(page.best.as_ref().unwrap().key, "payee:Maple Market");
    assert_eq!(keys(&page, GroupKind::Payees), vec!["payee:Maple Market Express".to_owned()]);
}

/// S10 on the review sample: `Maple last month` offers November as a chip, and the chip finds
/// Maple Market Express.
#[test]
fn s10_maple_last_month_offers_november() {
    let env = Env::new(sample(), "2026-12", "2026-12-17");
    let page = env.ask("Maple last month");
    let Some(Suggestion::Period { period, phrase }) = page.suggestions.iter().find(|s| matches!(s, Suggestion::Period { .. })) else { panic!("{:?}", page.suggestions) };
    assert_eq!((period.from.as_str(), period.to.as_str(), phrase.as_str()), ("2026-11-01", "2026-11-30", "last month"));
    let chip = FilterChip::DateRange { from: period.from.clone(), to: period.to.clone() };
    let applied = env.request(&SearchRequest { session: "s1".into(), request: 3, text: "Maple".into(), filters: vec![chip], scope: Scope::Transactions, ..Default::default() });
    assert_eq!(keys(&applied, GroupKind::Transactions), vec!["transaction:other".to_owned()]);
}

/// A date choice is offered only for a day its month has: no 31 February or 31 April, and 29
/// February only in a leap year, or with no year typed.
#[test]
fn a_date_choice_needs_a_day_the_month_has() {
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    let date = |text: &str| env.ask(text).suggestions.into_iter().find(|s| matches!(s, Suggestion::Date { .. }));
    let day = |day, month, year: Option<i32>, phrase: &str| Some(Suggestion::Date { day, month, year, phrase: phrase.into(), date_format: "dmy".into() });
    for none in ["31/02/2026", "30/02/2026", "29/02/2026", "29/02/2100", "31/04/2026", "31/06", "31/09/2026", "31/11", "30/02", "0/05/2026", "32/01/2026"] {
        assert_eq!(date(none), None, "{none}");
    }
    assert_eq!(date("28/02/2026"), day(28, 2, Some(2026), "28/02/2026"));
    assert_eq!(date("29/02/2024"), day(29, 2, Some(2024), "29/02/2024"));
    assert_eq!(date("29/02/2000"), day(29, 2, Some(2000), "29/02/2000"));
    assert_eq!(date("29/02"), day(29, 2, None, "29/02"));
    assert_eq!(date("30/04/2026"), day(30, 4, Some(2026), "30/04/2026"));
    assert_eq!(date("31/12/2026"), day(31, 12, Some(2026), "31/12/2026"));
    assert_eq!(date("31/01"), day(31, 1, None, "31/01"));
}

#[test]
fn an_arabic_article_is_a_suggestion_only() {
    let mut b = engine();
    b.categories[0].name = "بقالة".into();
    let page = Env::new(b, "2026-12", "2026-12-17").ask("البقالة");
    assert!(page.suggestions.iter().any(|s| matches!(s, Suggestion::Correction { text, .. } if text == "بقالة")));
}

#[test]
fn bill_paid_recognizes_a_bank_entry_with_an_explicit_schedule_link() {
    let mut b = engine();
    let rent = b.transactions.iter_mut().find(|t| t.id == "scheduled:rent:2026-12-01").unwrap();
    rent.id = "bank-rent".into();
    rent.extra.insert("scheduleId".into(), "rent".into());
    rent.extra.insert("scheduledDate".into(), "2026-12-01".into());
    let page = Env::new(b, "2026-12", "2026-12-17").ask("Did I pay rent?");
    assert_eq!(answer(&page).transactions, ["bank-rent"]);
}

/// S09: bills, linked entries, short bills and loans that run today.
#[test]
fn s09_bills_and_loans() {
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    // Older posts can be identified by their exact scheduled id.
    let rent = env.ask("Did I pay rent?");
    let a = answer(&rent);
    assert_eq!(a.summary, "linkedEntry");
    assert_eq!(a.transactions, vec!["scheduled:rent:2026-12-01".to_owned()]);
    // Electricity: due on the 20th with 30 of 45 held: short, inside the widget's 7-day window.
    let due = env.ask("What's due in the next 7 days?");
    let d = answer(&due);
    let p = d.period.as_ref().unwrap();
    assert_eq!((p.from.as_str(), p.to.as_str()), ("2026-12-17", "2026-12-24"));
    assert!(d.figures.iter().any(|f| f.role == "bill" && f.subject == Some(SubjectRef::Schedule { schedule_id: "electric".into() })), "{:?}", d.figures);
    let short = env.ask("Which bills are short?");
    let s = answer(&short);
    assert_eq!(s.summary, "shortBills");
    let (widget, _) = crate::widgets::short_bills(&env.index.budget, "2026-12-17", 7).unwrap();
    assert_eq!(count(s, "count"), Some(widget.len() as u32));
    // A paused bill stays searchable, marked inactive.
    let page = env.ask("insurance");
    let rows: Vec<&SearchHit> = page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).collect();
    let paused = rows.iter().find(|h| h.key == "schedule:insurance").unwrap();
    assert_eq!((paused.kind, paused.fields.inactive), (HitKind::Schedule, true));
    // Two bills with one payee: which one.
    assert_eq!(env.ask("Did I pay insurance?").best.unwrap().kind, HitKind::Choices);
    // A loan without a plan: balance and Set up a plan, no monthly requirement.
    let car = env.ask("When will I finish my car loan?");
    let c = answer(&car);
    assert_eq!(c.summary, "planlessLoan");
    assert_eq!(figure(c, "balance"), Some(1_500_000), "{:?}", c.figures);
    assert!(c.figures.iter().all(|f| f.role != "regularMonthly"), "no monthly requirement without a plan");
    assert!(car.best.as_ref().unwrap().related.iter().any(|r| r.role == "setUpPlan"));
    // A loan with a plan: the payoff from the loan read the details page shows.
    let mortgage = env.ask("When will I finish my mortgage?");
    let m = answer(&mortgage);
    let read = crate::loan_reads::summary(&env.index.budget, &serde_json::json!({"accountId": "mortgage", "context": env.ctx.calculation})).unwrap();
    let current = read.current.unwrap();
    assert_eq!(m.summary, "loanPayoff");
    assert_eq!(m.figures.iter().find(|f| f.role == "payoff").and_then(|f| f.date.clone()), Some(current.payoff_date));
    assert_eq!(count(m, "paymentsLeft"), Some(current.payments_left as u32));
    assert_eq!(figure(m, "regularMonthly"), Some(150_000));
    assert_eq!(mortgage.best.as_ref().unwrap().destination.as_ref().unwrap().key.as_str(), "loans.details");
    // What is owed this month: the plan's December installment, nothing overdue, no extras; the
    // planless car loan listed apart with its balance.
    let owe = env.ask("What do I owe this month?");
    let o = answer(&owe);
    assert_eq!((figure(o, "totalRequired"), figure(o, "totalArrears"), figure(o, "totalExtra")), (Some(150_000), Some(0), Some(0)));
    let planless = o.figures.iter().find(|f| f.role == "planless").unwrap();
    assert_eq!((planless.amount, planless.subject.clone()), (Some(1_500_000), Some(SubjectRef::Loan { account_id: "car".into() })));
    // An extra payment opens the one-off payment form, never records anything.
    let extra = env.ask("Extra payment on my mortgage");
    assert_eq!(extra.best.as_ref().unwrap().destination.as_ref().unwrap().key.as_str(), "loans.scenario");
}

/// S09: a window never widens. On 17 December the seven-day window holds the 24th and not the
/// 25th, and "today" is one day.
#[test]
fn s09_a_window_never_widens() {
    let mut b = engine();
    let schedules = b.extra.get_mut("schedules").unwrap().as_array_mut().unwrap();
    let electric = schedules.iter().find(|s| s["id"] == "electric").unwrap().clone();
    for (id, day) in [("water", "2026-12-24"), ("gym", "2026-12-25"), ("parking", "2026-12-17")] {
        let mut s = electric.clone();
        s["id"] = serde_json::json!(id);
        s["nextDate"] = serde_json::json!(day);
        s["anchorDate"] = serde_json::json!(day);
        s["transaction"]["id"] = serde_json::json!(format!("{id}-template"));
        s["transaction"]["date"] = serde_json::json!(day);
        s["transaction"]["payee"] = serde_json::json!(id);
        schedules.push(s);
    }
    let env = Env::new(b, "2026-12", "2026-12-17");
    let bills = |page: &SearchPage| -> Vec<String> {
        answer(page).figures.iter().filter(|f| f.role == "bill").filter_map(|f| match &f.subject {
            Some(SubjectRef::Schedule { schedule_id }) => Some(schedule_id.clone()),
            _ => None,
        }).collect()
    };
    let week = env.ask("What's due in the next 7 days?");
    let p = answer(&week).period.clone().unwrap();
    assert_eq!((p.from.as_str(), p.to.as_str()), ("2026-12-17", "2026-12-24"));
    let listed = bills(&week);
    assert!(listed.contains(&"water".to_owned()) && listed.contains(&"parking".to_owned()), "{listed:?}");
    assert!(!listed.contains(&"gym".to_owned()), "the 25th is outside the window: {listed:?}");
    let today = env.ask("What's due today?");
    let p = answer(&today).period.clone().unwrap();
    assert_eq!((p.from.as_str(), p.to.as_str()), ("2026-12-17", "2026-12-17"));
    assert_eq!(bills(&today), vec!["parking".to_owned()]);
}

/// S13 (engine parts): privacy, access and scripts.
#[test]
fn s13_private_rows_need_access_and_hidden_amounts_hide_excerpts() {
    let mut env = Env::new(sample(), "2026-12", "2026-12-17");
    env.ctx.privacy.hide_amounts = true;
    let transaction = |page: &SearchPage| -> SearchHit {
        page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).find(|h| h.kind == HitKind::Transaction).cloned().unwrap()
    };
    let row = transaction(&env.ask("apples"));
    assert_eq!((row.fields.matched, row.fields.excerpt.clone()), (Some(MatchedField::Memo), None));
    env.ctx.privacy.hide_amounts = false;
    let row = transaction(&env.ask("apples"));
    assert_eq!(row.fields.excerpt.as_deref(), Some("apples"));
    // Update required: app and Learn only.
    env.ctx.access = Access::UpdateRequired;
    for text in ["groceries", "How much did I spend on groceries?", "maple", "54.20"] {
        let page = env.ask(text);
        assert!(page.groups.iter().all(|g| !g.kind.private()), "{text}: {:?}", page.groups.iter().map(|g| g.kind).collect::<Vec<_>>());
        assert!(page.best.as_ref().is_none_or(|b| b.answer.is_none() && b.kind != HitKind::Choices), "{text}");
        assert_eq!(page.sources.iter().find(|s| s.source == SourceKind::Budget).unwrap().state, SourceState::Unavailable);
    }
}

#[test]
fn s13_scripts_match_their_plain_spellings() {
    let env = Env::new(sample(), "2026-12", "2026-12-17");
    for (query, expected) in [
        ("بقالة", "transaction:small"),
        ("بَقَّالَة", "transaction:small"),
        ("ｍａｐｌｅ", "payee:Maple Market"),
        ("MAPLE", "payee:Maple Market"),
        ("cafe", "transaction:other"),
        ("ＣＡＦＥ", "transaction:other"),
    ] {
        let page = env.ask(query);
        let all: Vec<String> = page.best.iter().map(|b| b.key.clone()).chain(page.groups.iter().flat_map(|g| g.hits.iter().map(|h| h.key.clone()))).collect();
        assert!(all.contains(&expected.to_owned()), "{query}: {all:?}");
    }
}

#[test]
fn every_destination_a_page_returns_is_registered_and_offered() {
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    for text in ["groceries", "maple", "visa", "mortgage", "vti", "rent", "reports", "how do i split a transaction", "What needs attention?", "Which bills are short?", "When will I finish my mortgage?", "What do I owe this month?", "What would Maple Market get today and why?", "Where did that refund go?", "How does groceries add up?", "How much is in checking?", "What is AAPL worth?", "Extra payment on my mortgage"] {
        let page = env.ask(text);
        let hits = page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter()));
        for h in hits {
            for d in h.destination.iter().chain(h.related.iter().filter_map(|r| r.destination.as_ref())).chain(h.choices.iter().filter_map(|c| c.destination.as_ref())) {
                let spec = super::registry::check(d).unwrap_or_else(|e| panic!("{text}: {e}"));
                assert!(spec.on(Platform::Desktop), "{text}: {}", d.key.as_str());
            }
        }
    }
}

#[test]
fn every_english_positive_example_is_recognized_and_every_ambiguous_one_gives_no_single_answer() {
    // English, and every other language once its catalog is complete (Gemini's pass): each
    // language's examples, asked in that language, on the same fixture.
    use crate::i18n::Language;
    for lang in std::iter::once(Language::English).chain(Language::ALL_TRANSLATED) {
        let catalog = super::intents::catalog(lang);
        if catalog.raw.status != "complete" {
            continue;
        }
        let mut env = Env::new(engine(), "2026-12", "2026-12-17");
        env.ctx.language = lang.code().to_owned();
        let code = lang.code();
        for (name, phrases) in &catalog.raw.intents {
            for p in &phrases.examples.positive {
                let page = env.ask(p);
                let intent = page.interpretation.intent.map(|i| serde_json::to_value(i).unwrap().as_str().unwrap().to_owned());
                assert_eq!(intent.as_deref(), Some(name.as_str()), "{code}: {p}");
            }
            for p in &phrases.examples.ambiguous {
                let page = env.ask(p);
                let single = page.best.as_ref().is_some_and(|b| b.answer.as_ref().is_some_and(|a| a.subject.is_some() && !a.partial));
                assert!(!single || page.interpretation.intent.map(|i| serde_json::to_value(i).unwrap().as_str().unwrap().to_owned()).as_deref() != Some(name.as_str()), "{code}: {name}: {p:?} gave one answer: {:#?}", page.best);
            }
        }
    }
}


/// S04 (engine side): the attention answer is the attention read's groups, and the
/// Needs-a-category chip lists the shared set's transactions and lines.
#[test]
fn s04_attention_and_needs_a_category_come_from_the_shared_reads() {
    let mut env = Env::new(engine(), "2026-12", "2026-12-17");
    let budget_id = env.ctx.budget.as_ref().map(|b| b.id.clone());
    let read = crate::attention::attention(&env.index.budget, &env.ctx.calculation, &crate::attention::Options::default(), None, budget_id.as_deref()).unwrap();
    let page = env.ask("What needs attention?");
    let a = answer(&page);
    let kind = |k: AttentionKind| serde_json::to_value(k).unwrap().as_str().unwrap().to_owned();
    let expected: Vec<(String, Option<u32>)> = read.groups.iter()
        .filter(|g| !(g.availability == Availability::Complete && g.count == Some(0)))
        .map(|g| (kind(g.kind), g.count.map(|c| c as u32))).collect();
    let shown: Vec<(String, Option<u32>)> = a.figures.iter().map(|f| (f.role.clone(), f.count)).collect();
    assert_eq!(shown, expected);
    assert!(shown.contains(&("needsCategory".into(), Some(1))), "{shown:?}");
    assert_eq!(a.summary == "nothingNeedsAttention", read.all_clear);
    // The chip: exactly the shared set.
    let needs = crate::attention::needs_category(&env.index.budget, "2026-12-17").unwrap();
    let page = env.request(&SearchRequest { session: "s1".into(), request: 3, filters: vec![FilterChip::NeedsCategory], ..Default::default() });
    let mut listed: Vec<String> = page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter()))
        .filter_map(|h| h.key.strip_prefix("transaction:").map(str::to_owned)).collect();
    listed.sort();
    let mut shared: Vec<String> = needs.transactions.iter().map(|t| t.transaction_id.clone()).collect();
    shared.sort();
    assert_eq!(listed, shared);
    // A client summary of another budget is left out and the answer never reads all clear.
    env.attention = Some(ClientAttentionState { profile_id: String::new(), budget_id: "other".into(), source_revision: "r".into(), as_of: "2026-12-17T09:00:00Z".into(), groups: vec![] });
    let page = env.ask("What needs attention?");
    assert!(answer(&page).partial);
    assert_ne!(answer(&page).summary, "nothingNeedsAttention");
}

/// S14: holdings' broker identifiers (`conid`, `isin`) are never indexed: the fixture's fake
/// values find nothing, while the symbol and name still do.
#[test]
fn s14_holding_identifiers_are_never_searchable() {
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    for text in ["secret", "secret-conid-VTI", "conid"] {
        let page = env.ask(text);
        let budget_rows: Vec<String> = page.groups.iter().filter(|g| g.kind.private()).flat_map(|g| g.hits.iter().map(|h| h.key.clone()))
            .chain(page.best.iter().map(|b| b.key.clone()).filter(|k| ["holding:", "transaction:", "payee:", "account:", "category:", "schedule:", "loan:"].iter().any(|p| k.starts_with(p))))
            .collect();
        assert!(budget_rows.is_empty(), "{text}: {budget_rows:?}");
    }
    let vti = env.ask("vti");
    let found: Vec<String> = vti.best.iter().map(|b| b.key.clone()).chain(keys(&vti, GroupKind::Holdings)).collect();
    assert!(found.iter().any(|k| k.starts_with("holding:")), "{found:?}");
}

// ---------------------------------------------------------------------------------------------
// The Transactions group on the matcher (contract section 6): one membership with See all.

fn transactions_page(env: &Env, text: &str, filters: Vec<FilterChip>) -> SearchPage {
    env.request(&SearchRequest { session: "s1".into(), request: 4, text: text.into(), filters, scope: Scope::Transactions, group: Some(GroupKind::Transactions), page_size: Some(MAX_PAGE_SIZE), ..Default::default() })
}

/// Receipts and their lines, a whole receipt's as every line it has.
type Listed = Vec<(String, Vec<String>)>;

/// The Transactions group's rows, with a row that names no lines read as its whole receipt.
fn group_rows(env: &Env, page: &SearchPage) -> Listed {
    let mut rows: Listed = page.groups.iter().filter(|g| g.kind == GroupKind::Transactions).flat_map(|g| g.hits.iter()).map(|h| {
        let id = h.key.strip_prefix("transaction:").unwrap().to_owned();
        let lines = if h.fields.lines.is_empty() {
            (0..env.index.transaction(&id).unwrap().splits.len()).map(|n| format!("{id}:{n}")).collect()
        } else {
            h.fields.lines.iter().map(|l| l.line_key.clone()).collect()
        };
        (id, lines)
    }).collect();
    rows.sort();
    rows
}

/// A See all destination as the desktop register opens it (`desktop/src/registerHandoff.ts`,
/// `handoffFilters`: the last date chip's days, chips as terms) on All accounts, read by a
/// register index of its own: what the person sees after choosing See all.
fn opened_by_register(env: &Env, d: &SearchDestination, today: &str) -> Listed {
    use super::matcher::RegisterIndex;
    use super::query::{AmountScope, Dates, Kind, Needed, Query, ResolvedQuery, SubcategorySelector, Term};
    assert_eq!(d.key.as_str(), "transactions.query");
    let a = &d.args;
    let (mut from, mut to, mut terms) = (None, None, vec![]);
    for chip in &a.filters {
        terms.push(match chip {
            FilterChip::DateRange { from: f, to: t } => {
                (from, to) = (Some(f.clone()), Some(t.clone()));
                continue;
            }
            FilterChip::Account { account_id } => Term::Account { value: "name".into(), id: Some(account_id.clone()) },
            FilterChip::Category { category_id, subcategory_id, plain } => Term::Category { value: "name".into(), id: Some(category_id.clone()),
                subcategory: if *plain { Some(SubcategorySelector::None) } else { subcategory_id.clone().map(|id| SubcategorySelector::Id { id }) }, detail: None },
            FilterChip::PayeeIs { payee } => Term::Payee { value: payee.clone(), exact: true },
            FilterChip::Inflow => Term::Kind { value: Kind::Inflow, scope: AmountScope::Receipt },
            FilterChip::Outflow => Term::Kind { value: Kind::Outflow, scope: AmountScope::Receipt },
            FilterChip::Split => Term::Kind { value: Kind::Split, scope: AmountScope::Receipt },
            FilterChip::Transfer => Term::Kind { value: Kind::Transfer, scope: AmountScope::Receipt },
            FilterChip::NeedsCategory => Term::Categorization { value: Needed::Needed },
            FilterChip::Unapproved => Term::Approval { value: Needed::Needed },
            FilterChip::Flagged => Term::Flag { value: "any".into() },
        });
    }
    let dates = (from.is_some() || to.is_some()).then(|| Dates { preset: "custom".into(), from, to });
    let query = Query { text: a.text.clone().unwrap_or_default(), terms, dates };
    let register = RegisterIndex::prepare(&env.index.budget);
    let q = ResolvedQuery::resolve(&query, "", today, register.format()).unwrap();
    let mut rows: Listed = register.hits(&q, &register.query(&q)).into_iter().map(|h| (h.id, h.lines)).collect();
    rows.sort();
    rows
}

/// Every Transactions group equals what its See all opens in the register, receipt for receipt
/// and line for line, and its total is the register's count (S01: "recheck against global Search
/// and See all"; plan section 5, "Use one matcher").
#[test]
fn the_transactions_group_is_what_see_all_opens() {
    let groceries = FilterChip::Category { category_id: "food".into(), subcategory_id: None, plain: false };
    let november = FilterChip::DateRange { from: "2026-11-01".into(), to: "2026-11-30".into() };
    let cases: Vec<(Budget, &str, Vec<FilterChip>)> = vec![
        (sample(), "maple", vec![]),
        (sample(), "Market Maple", vec![]),
        (sample(), "apples", vec![]),
        (sample(), "72.40", vec![]),
        (sample(), "٧٢٫٤٠", vec![]),
        (sample(), "54.20", vec![]),
        (sample(), "cafe", vec![]),
        (sample(), "بقالة", vec![]),
        (sample(), "Checking", vec![]),
        (sample(), "Elm counter", vec![]),
        (sample(), "payee:\"Maple Market\"", vec![]),
        (sample(), ">20", vec![]),
        (sample(), "<=72.40", vec![]),
        (sample(), "is:split", vec![]),
        (sample(), "\"Maple Market Express\"", vec![]),
        (sample(), "soap", vec![groceries.clone()]),
        (sample(), "72.40", vec![groceries.clone()]),
        (sample(), "", vec![groceries.clone()]),
        (sample(), "", vec![FilterChip::Category { category_id: "food".into(), subcategory_id: None, plain: true }]),
        (sample(), "", vec![FilterChip::PayeeIs { payee: "Maple Market".into() }]),
        (sample(), "maple", vec![november.clone()]),
        (sample(), "", vec![FilterChip::Inflow]),
        (sample(), "", vec![FilterChip::Outflow, FilterChip::Split]),
        (sample(), "", vec![FilterChip::Transfer]),
        (sample(), "", vec![FilterChip::Unapproved]),
        (sample(), "", vec![FilterChip::Account { account_id: "savings".into() }]),
        (engine(), "fuel", vec![]),
        (engine(), "maple", vec![]),
        (engine(), "", vec![FilterChip::NeedsCategory]),
        (engine(), "", vec![FilterChip::Flagged]),
    ];
    for (b, text, filters) in cases {
        let env = Env::new(b, "2026-12", "2026-12-17");
        let page = transactions_page(&env, text, filters.clone());
        let group = page.groups.iter().find(|g| g.kind == GroupKind::Transactions);
        let see_all = group.and_then(|g| g.see_all.clone())
            .unwrap_or_else(|| super::registry::to("transactions.query", DestinationArgs { text: Some(text.into()), filters: filters.clone(), ..Default::default() }));
        let opened = opened_by_register(&env, &see_all, "2026-12-17");
        assert_eq!(group_rows(&env, &page), opened, "{text:?} {filters:?}");
        assert_eq!(group.and_then(|g| g.total).unwrap_or(0) as usize, opened.len(), "{text:?} {filters:?}");
    }
}

/// The adapter's cases, now the matcher's (plan section 4, "Receipts"): a line matches with its
/// own fields and the receipt's shared ones; chips narrow to lines; every word must match.
#[test]
fn transactions_are_the_matchers_receipts_and_lines() {
    let env = Env::new(sample(), "2026-12", "2026-12-17");
    let find = |text: &str, filters: Vec<FilterChip>| -> Vec<(String, Vec<String>, Option<MatchedField>)> {
        let page = transactions_page(&env, text, filters);
        page.groups.iter().flat_map(|g| g.hits.iter()).map(|h| (h.key.clone(), h.fields.lines.iter().map(|l| l.line_key.clone()).collect(), h.fields.matched)).collect()
    };
    let one = |key: &str, lines: &[&str], field: MatchedField| vec![(key.to_owned(), lines.iter().map(|l| l.to_string()).collect::<Vec<_>>(), Some(field))];
    // Split amount 54.20 finds the grocery line of the mixed receipt.
    assert_eq!(find("54.20", vec![]), one("transaction:mixed", &["mixed:0"], MatchedField::Amount));
    // Receipt amount 72.40 plus Groceries finds the purchase, on its grocery line.
    let groceries = FilterChip::Category { category_id: "food".into(), subcategory_id: None, plain: false };
    assert_eq!(find("72.40", vec![groceries.clone()]), one("transaction:mixed", &["mixed:0"], MatchedField::Amount));
    // A split amount of 18.20 plus Groceries finds nothing, and Groceries plus soap nothing.
    assert!(find("18.20", vec![groceries.clone()]).is_empty());
    assert!(find("soap", vec![groceries]).is_empty());
    // A memo with Arabic marks matches its bare spelling; the whole receipt, by its memo.
    assert_eq!(find("بقالة", vec![]), one("transaction:small", &[], MatchedField::Memo));
    // A split's own payee: the Household line.
    assert_eq!(find("Elm counter", vec![]), one("transaction:mixed", &["mixed:1"], MatchedField::Payee));
    // Every word must match, in any order.
    assert_eq!(find("market maple", vec![]).len(), 3);
    assert!(find("maple vault", vec![]).is_empty());
    // All accounts read each receipt from its own account, as See all's register does: a
    // receiving leg's memo is found in the account it reaches, not here (the Savings register
    // finds the 30 leg: `search::index::tests::only_allowlisted_fields_are_indexed`).
    assert!(find("reserve", vec![]).is_empty());
    // A typed field prefix and a strict bound are the register's terms, not words.
    let page = transactions_page(&env, ">72.40", vec![]);
    assert!(page.groups.iter().all(|g| g.kind != GroupKind::Transactions), "nothing is over 72.40 in the sample");
    assert_eq!(find("payee:\"Maple Market Express\"", vec![]).iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), vec!["transaction:other"]);
}

/// The Needs-a-category chip lists the shared set through the context's day, never a later
/// entry, and its See all ends on that day so the register opens the same receipts (the plain
/// register chip finds later entries too: register contract section 2).
#[test]
fn needs_a_category_counts_through_the_day_in_search_and_see_all() {
    let mut b = sample();
    for (id, date) in [("small", "2026-12-17"), ("credit", "2026-12-18")] {
        let t = b.transactions.iter_mut().find(|t| t.id == id).unwrap();
        t.date = date.into();
        t.splits[0].category_id = None;
    }
    let env = Env::new(b, "2026-12", "2026-12-17");
    let page = transactions_page(&env, "", vec![FilterChip::NeedsCategory]);
    let shared = crate::attention::needs_category(&env.index.budget, "2026-12-17").unwrap();
    let mut expected: Listed = shared.transactions.iter().map(|t| (t.transaction_id.clone(), t.lines.iter().map(|l| l.line_key.clone()).collect())).collect();
    expected.sort();
    assert_eq!(expected.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["small"], "the 18th's entry is tomorrow's");
    assert_eq!(group_rows(&env, &page), expected);
    let see_all = page.groups[0].see_all.clone().unwrap();
    assert!(see_all.args.filters.contains(&FilterChip::DateRange { from: "2026-11-28".into(), to: "2026-12-17".into() }), "{:?}", see_all.args.filters);
    assert_eq!(opened_by_register(&env, &see_all, "2026-12-17"), expected);
}

/// A broad query builds only the rows a page shows, yet its total counts every match and its
/// pages, by cursor, list every receipt once in rank order (newer first, then the id).
#[test]
fn a_broad_query_pages_through_every_match() {
    let mut b = sample();
    let template = b.transactions.iter().find(|t| t.id == "small").unwrap().clone();
    for n in 0..450 {
        let mut t = template.clone();
        t.id = format!("bulk{n:03}");
        t.date = format!("2026-{:02}-{:02}", 1 + n % 11, 1 + n % 28);
        b.transactions.push(t);
    }
    crate::domain::validate(&b).unwrap();
    let env = Env::new(b, "2026-12", "2026-12-17");
    let mut seen: Vec<SearchHit> = vec![];
    let mut cursor = None;
    for request in 10.. {
        let page = env.request(&SearchRequest { session: "s1".into(), request, text: "maple".into(), scope: Scope::Transactions, group: Some(GroupKind::Transactions),
            page_size: Some(MAX_PAGE_SIZE), cursor: cursor.clone(), ..Default::default() });
        let group = page.groups.iter().find(|g| g.kind == GroupKind::Transactions).unwrap();
        assert_eq!(group.total, Some(453), "the matches before paging");
        seen.extend(group.hits.iter().cloned());
        cursor = page.next_cursor.clone();
        assert_eq!(cursor.is_some(), group.more);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), 453);
    let mut keys: Vec<&str> = seen.iter().map(|h| h.key.as_str()).collect();
    let order: Vec<(String, String)> = seen.iter().map(|h| (h.fields.date.clone().unwrap(), h.key.clone())).collect();
    let mut sorted = order.clone();
    sorted.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    assert_eq!(order, sorted);
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 453, "each receipt once");
    // In All, three rows and the same total.
    let all = env.ask("maple");
    let group = all.groups.iter().find(|g| g.kind == GroupKind::Transactions).unwrap();
    assert_eq!((group.hits.len(), group.total, group.more), (ALL_GROUP_ROWS, Some(453), true));
}

// ---------------------------------------------------------------------------------------------
// S08, S09 and S10: the parts the first engine pass left open (reports/engine-2.md).

/// The subcategory fixture's `lines` budget at schema 3: valid, archived, plain, null, unknown,
/// duplicate-ID, other-parent and ineligible references, two same-named children of Dining Out,
/// a placeholder's child and a deleted category's.
fn references() -> Budget {
    let doc: serde_json::Value = serde_json::from_str(SUBCATEGORIES).unwrap();
    let mut b: Budget = serde_json::from_value(doc["lines"]["budget"].clone()).unwrap();
    crate::format::raise_to_floor(&mut b, 0);
    b.schema_version = b.schema_version.max(3);
    crate::domain::validate(&b).unwrap();
    b
}

fn every_row(page: &SearchPage) -> Vec<&SearchHit> {
    page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).flat_map(|h| std::iter::once(h).chain(h.choices.iter())).collect()
}

/// S08: duplicate, archived and invalid references. Spending answers count each line under the
/// child the shared resolver gives it, as the Reports breakdown does; a reference that doesn't
/// hold is the parent's own spending; children that can't be picked aren't offered.
#[test]
fn s08_duplicate_archived_and_invalid_references_read_as_the_breakdown_does() {
    use super::answers::{answer as run_answer, Ask};
    let b = references();
    let env = Env::new(b.clone(), "2026-10", "2026-10-20");
    let ask = Ask { index: &env.index, ctx: &env.ctx, caches: &env.caches, client: None };
    let month = super::intents::period_for("viewedMonth", &env.ctx.calculation).unwrap();
    let spend = |s: SubjectRef| run_answer(&ask, IntentKey::Spending, Some(&s), Some(month.clone())).unwrap().unwrap().answer.unwrap();
    type Line = (String, Option<String>, i64);
    for parent in ["food", "dining"] {
        let report = crate::spending::breakdown(&b, &crate::spending::Request {
            from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![], category_ids: vec![], parent_category_id: parent.into(), selector: None,
        }).unwrap();
        let a = spend(SubjectRef::Category { category_id: parent.into() });
        assert_eq!(figure(&a, "spent"), Some(report.total), "{parent}");
        let mut got: Vec<Line> = a.lines.iter().map(|l| (l.line_key.clone(), l.subcategory_id.clone(), l.amount)).collect();
        let filter = crate::reports::Filter { from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![], category_ids: vec![] };
        let mut want: Vec<Line> = crate::reports::details(&b, &filter, "category", parent).unwrap().iter().map(|l| (l.line_key.clone(), l.subcategory_id.clone(), l.amount)).collect();
        got.sort();
        want.sort();
        assert_eq!(got, want, "{parent}: every line under the child the resolver gives it");
        for row in &report.rows {
            let plain: i64 = a.lines.iter().filter(|l| l.subcategory_id == row.bucket.subcategory_id).map(|l| l.amount).sum();
            assert_eq!(plain, row.amount, "{parent} {:?}", row.bucket);
            if let Some(child) = &row.bucket.subcategory_id {
                let c = spend(SubjectRef::Subcategory { category_id: parent.into(), subcategory_id: child.clone() });
                assert_eq!(figure(&c, "spent"), Some(row.amount), "{child}");
            }
        }
    }
    // What that means here: Coffee is the valid line and the boundary transfer's; Old label is
    // archived and still counts; unknown, duplicate-ID and null references are Food's own.
    let food = spend(SubjectRef::Category { category_id: "food".into() });
    let under = |child: Option<&str>| -> Vec<&str> {
        let mut keys: Vec<&str> = food.lines.iter().filter(|l| l.subcategory_id.as_deref() == child).map(|l| l.line_key.as_str()).collect();
        keys.sort();
        keys
    };
    assert_eq!(under(Some("sc-coffee")), vec!["r-boundary:0", "r-valid:0"]);
    assert_eq!(under(Some("sc-old")), vec!["r-archived:0"]);
    for own in ["r-unknown:0", "r-ambiguous:0", "r-null:0", "r-plain:0", "r-split:1"] {
        assert!(under(None).contains(&own), "{own} is Food's own spending: {:?}", under(None));
    }
    // Coffee named on a Dining Out line is Dining Out's own.
    let dining = spend(SubjectRef::Category { category_id: "dining".into() });
    assert!(dining.lines.iter().any(|l| l.line_key == "r-other-parent:0" && l.subcategory_id.is_none()), "{:?}", dining.lines);
    // A duplicate ID can't be picked: neither definition is offered, and a stale link to it
    // counts nothing (never Food's lines that name it). Nor is a deleted category's child.
    for text in ["copy one", "copy two", "orphan"] {
        let page = env.ask(text);
        assert!(every_row(&page).iter().all(|h| h.kind != HitKind::Subcategory), "{text}: {:?}", every_row(&page).iter().map(|h| &h.key).collect::<Vec<_>>());
    }
    let stale = spend(SubjectRef::Subcategory { category_id: "food".into(), subcategory_id: "sc-dup".into() });
    assert_eq!((figure(&stale, "spent"), stale.lines.len()), (Some(0), 0));
    // An archived child stays findable, marked inactive, with its path.
    let page = env.ask("old label");
    let old = every_row(&page).into_iter().find(|h| h.key == "subcategory:sc-old").expect("Old label is offered");
    assert_eq!((old.fields.inactive, old.fields.path.clone()), (true, vec!["Everyday".to_owned(), "Food & Drinks".to_owned(), "Old label".to_owned()]));
    // Two children of one parent with one name: which one, each with its ordinal (ID order).
    let snacks = env.ask("How much did I spend on snacks?");
    let best = snacks.best.as_ref().unwrap();
    assert_eq!(best.kind, HitKind::Choices);
    let mut told: Vec<(Option<String>, Option<u32>)> = best.choices.iter().map(|c| (c.fields.subcategory_id.clone(), c.fields.ordinal)).collect();
    told.sort();
    assert_eq!(told, vec![(Some("sc-snacks-a".into()), Some(1)), (Some("sc-snacks-b".into()), Some(2))]);
    // A transaction row names the child its line resolves to, or none.
    let rows = transactions_page(&env, "cafe", vec![]);
    let child: std::collections::BTreeMap<&str, Option<&str>> = rows.groups.iter().flat_map(|g| g.hits.iter()).map(|h| (h.key.as_str(), h.fields.subcategory_id.as_deref())).collect();
    assert_eq!(child.get("transaction:r-valid"), Some(&Some("sc-coffee")));
    assert_eq!(child.get("transaction:r-unknown"), Some(&None));
    assert_eq!(child.get("transaction:r-ambiguous"), Some(&None));
}

/// The engine fixture with a mortgage plan from `first_due`, accepting `accepted` a month
/// (above the 1,500.00 minimum is an optional extra).
fn with_plan(mut b: Budget, first_due: &str, accepted: i64) -> Budget {
    let loans = b.extra.get_mut("loans").unwrap().as_array_mut().unwrap();
    let plan = &mut loans[0]["payoffPlan"];
    plan["acceptedMonthly"] = serde_json::json!(accepted);
    plan["firstDueDate"] = serde_json::json!(first_due);
    plan["effectiveMonth"] = serde_json::json!(&first_due[..7]);
    plan["dueDay"] = serde_json::json!(first_due[8..].parse::<u32>().unwrap());
    b
}

fn tx(id: &str, date: &str, account: &str, payee: &str, amount: i64, splits: serde_json::Value) -> crate::domain::Transaction {
    serde_json::from_value(serde_json::json!({"id": id, "date": date, "accountId": account, "payee": payee, "memo": "", "amount": amount, "status": "cleared", "splits": splits})).unwrap()
}

/// S09 at the Search level: unmarked partial payments, optional-only shortfalls, split card
/// payments and unknown funding, each against the shared read Search answers from.
#[test]
fn s09_partials_optional_shortfalls_card_splits_and_unknown_funding() {
    // Unmarked partial payment: 600.00 to the mortgage on 10 December, linked to nothing, pays
    // the oldest open installment first (November's, missed), so November is 900.00 behind and
    // December's 1,500.00 is still due.
    let mut b = with_plan(engine(), "2026-11-28", 150_000);
    b.transactions.push(tx("t-part", "2026-12-10", "checking", "Mortgage", -60_000, serde_json::json!([{"categoryId": "house", "amount": -60_000, "transferAccountId": "mortgage"}])));
    crate::domain::validate(&b).unwrap();
    let env = Env::new(b, "2026-12", "2026-12-17");
    let owe = answer(&env.ask("What do I owe this month?")).clone();
    let timeline = crate::loan_timeline::for_loan(&env.index.budget, "mortgage", "2026-12-17").unwrap();
    let november = timeline.installments.iter().find(|i| i.due_date == "2026-11-28").unwrap();
    let december = timeline.installments.iter().find(|i| i.due_date == "2026-12-28").unwrap();
    assert_eq!((november.required_remaining(), december.required_remaining()), (90_000, 150_000), "oldest first");
    assert_eq!((figure(&owe, "totalArrears"), figure(&owe, "totalRequired")), (Some(90_000), Some(150_000)), "{:?}", owe.figures);

    // Optional-only shortfall: a 1,700.00 plan (200.00 optional) due on the 20th with only the
    // 1,500.00 minimum held is not short; 1,400.00 held is.
    let short = |held: i64| {
        let mut b = with_plan(engine(), "2026-12-20", 170_000);
        b.assignments.iter_mut().find(|a| a.category_id == "house").unwrap().amount = held;
        let env = Env::new(b, "2026-12", "2026-12-17");
        let page = env.ask("Which bills are short?");
        let a = answer(&page).clone();
        let (widget, _) = crate::widgets::short_bills(&env.index.budget, "2026-12-17", 7).unwrap();
        let listed: Vec<Option<SubjectRef>> = a.figures.iter().filter(|f| f.role == "short").map(|f| f.subject.clone()).collect();
        let warned: Vec<Option<SubjectRef>> = widget.iter().map(|w| w.schedule_id.clone().map(|schedule_id| SubjectRef::Schedule { schedule_id }).or_else(|| w.loan_account_id.clone().map(|account_id| SubjectRef::Loan { account_id }))).collect();
        assert_eq!(listed, warned, "Search lists the widget's warnings");
        (listed.contains(&Some(SubjectRef::Loan { account_id: "mortgage".into() })), a.figures.iter().find(|f| f.subject == Some(SubjectRef::Loan { account_id: "mortgage".into() })).and_then(|f| f.amount))
    };
    assert_eq!(short(150_000), (false, None), "only the optional extra is short");
    assert_eq!(short(140_000), (true, Some(30_000)), "the minimum is short by 100.00 and the extra by 200.00");

    // A split card payment: 20.00 of groceries and 30.00 paid to Visa on one Checking receipt.
    let mut b = engine();
    b.transactions.push(tx("t-split", "2026-12-12", "checking", "Market and card", -5000, serde_json::json!([{"categoryId": "food", "amount": -2000}, {"categoryId": null, "amount": -3000, "transferAccountId": "visa"}])));
    crate::domain::validate(&b).unwrap();
    let env = Env::new(b, "2026-12", "2026-12-17");
    let card = env.link(QueryLink { intent: IntentKey::CardPayment, subject: Some(SubjectRef::Account { account_id: "visa".into() }), period: None });
    let c = answer(&card);
    let summary = crate::engine::calculate_in(&env.index.budget, "2026-12", &env.ctx.calculation).unwrap();
    let visa = summary.accounts.iter().find(|a| a.id == "visa").unwrap();
    assert_eq!(visa.balance, 0, "the split's 30.00 paid the Express purchase");
    assert_eq!((figure(c, "owed"), figure(c, "short")), (Some(0), Some(0)));
    let held = summary.categories.iter().find(|r| r.id == "visaPay").unwrap().available;
    assert_eq!(figure(c, "available"), Some(held));
    // Groceries count the 20.00 line only; the card payment is no spending.
    let groceries = answer(&env.ask("How much did I spend on groceries this month?")).clone();
    assert!(groceries.lines.iter().any(|l| l.line_key == "t-split:0" && l.amount == 2000));
    assert!(groceries.lines.iter().all(|l| l.line_key != "t-split:1"));
    // And the payment's line is found by the card's name.
    let found = transactions_page(&env, "visa", vec![]);
    let row = found.groups.iter().flat_map(|g| g.hits.iter()).find(|h| h.key == "transaction:t-split").expect("the split card payment");
    assert_eq!(row.fields.lines.iter().map(|l| l.line_key.as_str()).collect::<Vec<_>>(), vec!["t-split:1"]);

    // Unknown funding: the same split as a bill due on the 19th has no one category to check.
    // It is listed as due, never as short, and the short-bill answer says it is incomplete
    // rather than that nothing is short.
    let mut b = engine();
    b.assignments.iter_mut().find(|a| a.category_id == "power").unwrap().amount = 4500;
    let schedules = b.extra.get_mut("schedules").unwrap().as_array_mut().unwrap();
    schedules.push(serde_json::json!({"id": "card-split", "nextDate": "2026-12-19", "anchorDate": "2026-12-19", "frequency": "monthly", "paused": false,
        "transaction": {"id": "card-split-template", "date": "2026-12-19", "accountId": "checking", "payee": "Market and card", "memo": "", "amount": -5000, "status": "uncleared",
            "splits": [{"categoryId": "food", "amount": -2000}, {"categoryId": null, "amount": -3000, "transferAccountId": "visa"}]}}));
    let env = Env::new(b, "2026-12", "2026-12-17");
    let (widget, complete) = crate::widgets::short_bills(&env.index.budget, "2026-12-17", 7).unwrap();
    assert!(widget.is_empty() && !complete, "the widget knows nothing is short only partly");
    let s = answer(&env.ask("Which bills are short?")).clone();
    assert_eq!((s.summary.as_str(), s.partial, count(&s, "count")), ("shortBillsUnknown", true, Some(0)));
    let due = answer(&env.ask("What's due in the next 7 days?")).clone();
    assert!(due.figures.iter().any(|f| f.role == "bill" && f.subject == Some(SubjectRef::Schedule { schedule_id: "card-split".into() }) && f.amount == Some(5000)), "{:?}", due.figures);
}

/// S10: credits with and without a valid reimbursement link, a payee whose saved default changed,
/// and a payee with no evidence at all.
#[test]
fn s10_credits_defaults_and_missing_evidence() {
    let mut b = engine();
    // A credit that pays back Maple Market's receipt, and one whose expense was deleted.
    b.transactions.push(tx("t-payback", "2026-12-08", "checking", "Sam", 1500, serde_json::json!([{"categoryId": "food", "amount": 1500, "reimburses": "t-maple"}])));
    b.transactions.push(tx("t-orphan", "2026-12-09", "checking", "Alex", 700, serde_json::json!([{"categoryId": "food", "amount": 700, "reimburses": "t-deleted"}])));
    // Maple Market's saved default is now Household; its receipts went to Groceries.
    b.extra.insert("payees".into(), serde_json::json!([{"id": "p-maple", "name": "Maple Market", "categoryId": "home"}]));
    crate::domain::validate(&b).unwrap();
    let env = Env::new(b, "2026-12", "2026-12-17");
    let page = env.ask("Where did that refund go?");
    let refunds = answer(&page).clone();
    let credited: Vec<(&str, i64)> = refunds.lines.iter().map(|l| (l.line_key.as_str(), l.amount)).collect();
    assert_eq!(credited.len(), 3, "{credited:?}");
    for want in [("t-refund:0", -1200), ("t-payback:0", -1500), ("t-orphan:0", -700)] {
        assert!(credited.contains(&want), "{want:?} in {credited:?}");
    }
    // Linked: the credit opens the expense it pays back. Unlinked, or linked to nothing that
    // exists: the credit alone, no pairing invented.
    let best = page.best.as_ref().unwrap();
    let opened: Vec<Option<String>> = best.related.iter().filter(|r| r.role == "reimburses").map(|r| r.destination.as_ref().and_then(|d| d.args.transaction_id.clone())).collect();
    assert_eq!(opened, vec![Some("t-maple".to_owned())]);
    // Changed default: today's choice is the saved default, the past stays where it went.
    let maple = answer(&env.ask("What would Maple Market get today?")).clone();
    let today = maple.figures.iter().find(|f| f.role == "today").unwrap();
    assert_eq!((today.detail.as_deref(), today.subject.clone()), (Some("savedDefault"), Some(SubjectRef::Category { category_id: "home".into() })));
    let saved: Vec<(Option<SubjectRef>, Option<u32>)> = maple.figures.iter().filter(|f| f.role == "saved").map(|f| (f.subject.clone(), f.count)).collect();
    assert_eq!(saved, vec![(Some(SubjectRef::Category { category_id: "food".into() }), Some(1))]);
    // History alone: Shell's last posting.
    let shell = answer(&env.ask("What would Shell get today?")).clone();
    let today = shell.figures.iter().find(|f| f.role == "today").unwrap();
    assert_eq!((today.detail.as_deref(), today.subject.clone()), (Some("history"), Some(SubjectRef::Category { category_id: "fuel".into() })));
    // No evidence: the uncategorized kiosk purchase gives no choice and no saved category.
    let kiosk = answer(&env.ask("What would Corner kiosk get today?")).clone();
    let today = kiosk.figures.iter().find(|f| f.role == "today").unwrap();
    assert_eq!((today.detail.as_deref(), today.subject.clone()), (Some("none"), None));
    assert!(kiosk.figures.iter().all(|f| f.role != "saved"), "{:?}", kiosk.figures);
}

// ---------------------------------------------------------------------------------------------
// Follow-ups after the app columns (reports/checks-ios.md, "Outside iOS, for the lead" 2–4).

/// Every key a page shows: the best match and every group's rows.
fn page_keys(page: &SearchPage) -> Vec<String> {
    page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).map(|h| h.key.clone()).collect()
}

/// S01: a best match lifted out of its group is still one of that group's matches. The group's
/// total counts it, in All and in a scope, and equals what the expanded group ("Show all N") and
/// See all list, so a client shows the total as it is. Learn's and Go to's lifted rows too.
#[test]
fn a_best_match_lifted_out_of_its_group_is_in_the_groups_total() {
    let env = Env::new(sample(), "2026-12", "2026-12-17");
    let cases: [(&str, Vec<FilterChip>, GroupKind); 6] = [
        ("<72.40", vec![], GroupKind::Transactions),
        ("<=72.40", vec![], GroupKind::Transactions),
        ("Checking", vec![], GroupKind::Transactions),
        ("", vec![FilterChip::Category { category_id: "food".into(), subcategory_id: None, plain: false }], GroupKind::Transactions),
        ("how do i split a transaction", vec![], GroupKind::Learn),
        ("open reports", vec![], GroupKind::GoTo),
    ];
    let mut lifted = 0;
    for (text, filters, kind) in cases {
        let expanded = env.request(&SearchRequest { session: "s1".into(), request: 5, text: text.into(), filters: filters.clone(), group: Some(kind), page_size: Some(MAX_PAGE_SIZE), ..Default::default() });
        let all_rows = expanded.groups.iter().find(|g| g.kind == kind).unwrap_or_else(|| panic!("{text}: no {kind:?} group"));
        let every: Vec<String> = all_rows.hits.iter().map(|h| h.key.clone()).collect();
        assert_eq!(all_rows.total, Some(every.len() as u32), "{text}: expanded");
        for scope in [Scope::All, kind.scope()] {
            let page = env.request(&SearchRequest { session: "s1".into(), request: 6, text: text.into(), filters: filters.clone(), scope, ..Default::default() });
            let best = page.best.as_ref().filter(|b| every.contains(&b.key));
            let group = page.groups.iter().find(|g| g.kind == kind);
            let listed: Vec<String> = best.iter().map(|b| b.key.clone()).chain(group.iter().flat_map(|g| g.hits.iter().map(|h| h.key.clone()))).collect();
            assert!(listed.iter().all(|k| every.contains(k)), "{text} {scope:?}: {listed:?} in {every:?}");
            match group {
                Some(g) => {
                    assert_eq!(g.total, all_rows.total, "{text} {scope:?}: the total counts the best match too");
                    assert_eq!(g.more, listed.len() < every.len(), "{text} {scope:?}: more");
                    if let Some(see_all) = &g.see_all {
                        assert_eq!(opened_by_register(&env, see_all, "2026-12-17").len(), every.len(), "{text} {scope:?}: See all");
                    }
                }
                // The best match was the group's only match.
                None => assert_eq!(listed.len(), every.len(), "{text} {scope:?}"),
            }
            lifted += usize::from(best.is_some());
        }
    }
    assert!(lifted >= 8, "the cases lift a best match out of the group: {lifted}");
}

/// S01: a scope's first page lifts its best match out; the pages after it, by cursor, start after
/// the last row shown, so every receipt is listed once and the count is the total.
#[test]
fn a_scopes_pages_after_a_lifted_best_match_list_every_receipt_once() {
    let mut b = sample();
    let template = b.transactions.iter().find(|t| t.id == "small").unwrap().clone();
    for n in 0..120 {
        let mut t = template.clone();
        t.id = format!("bulk{n:03}");
        t.date = format!("2026-{:02}-{:02}", 1 + n % 11, 1 + n % 28);
        b.transactions.push(t);
    }
    crate::domain::validate(&b).unwrap();
    let env = Env::new(b, "2026-12", "2026-12-17");
    let groceries = vec![FilterChip::Category { category_id: "food".into(), subcategory_id: None, plain: false }];
    let first = env.request(&SearchRequest { session: "s1".into(), request: 20, filters: groceries.clone(), scope: Scope::Transactions, page_size: Some(50), ..Default::default() });
    let best = first.best.clone().expect("a best match");
    let group = first.groups.iter().find(|g| g.kind == GroupKind::Transactions).unwrap();
    let total = group.total.unwrap() as usize;
    assert_eq!((group.hits.len(), group.more), (50, true));
    let mut seen: Vec<String> = std::iter::once(best.key.clone()).chain(group.hits.iter().map(|h| h.key.clone())).collect();
    let mut cursor = first.next_cursor.clone();
    for request in 21.. {
        let Some(c) = cursor.clone() else { break };
        let page = env.request(&SearchRequest { session: "s1".into(), request, filters: groceries.clone(), scope: Scope::Transactions, group: Some(GroupKind::Transactions),
            page_size: Some(50), cursor: Some(c), ..Default::default() });
        let group = page.groups.iter().find(|g| g.kind == GroupKind::Transactions).unwrap();
        assert_eq!(group.total, Some(total as u32));
        seen.extend(group.hits.iter().map(|h| h.key.clone()));
        cursor = page.next_cursor.clone();
        assert_eq!(cursor.is_some(), group.more);
    }
    assert_eq!(seen.len(), total, "{seen:?}");
    let mut once = seen.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), total, "each receipt once");
}

/// S04: every Needs-a-category destination the engine gives (the attention answer's group and Go
/// to's "Needs a category") carries `to`, the day the shared set counts through, and the register
/// reading the chip through that day lists exactly the set: never a later entry.
#[test]
fn needs_a_category_opens_through_the_day_it_counts() {
    use super::matcher::RegisterIndex;
    use super::query::{Dates, Needed, Query, ResolvedQuery, Term};
    let mut b = sample();
    for (id, date) in [("small", "2026-12-17"), ("credit", "2026-12-18")] {
        let t = b.transactions.iter_mut().find(|t| t.id == id).unwrap();
        t.date = date.into();
        t.splits[0].category_id = None;
    }
    let env = Env::new(b, "2026-12", "2026-12-17");
    let shared = crate::attention::needs_category(&env.index.budget, "2026-12-17").unwrap();
    let counted: Vec<String> = shared.transactions.iter().map(|t| t.transaction_id.clone()).collect();
    assert_eq!(counted, vec!["small".to_owned()], "the 18th's entry is tomorrow's");
    let register = RegisterIndex::prepare(&env.index.budget);
    let opens = |d: &SearchDestination| -> Vec<String> {
        assert_eq!(d.key.as_str(), "transactions.needsCategory");
        super::registry::check(d).unwrap();
        let to = d.args.to.clone().unwrap_or_else(|| panic!("no `to`: {d:?}"));
        let query = Query { text: String::new(), terms: vec![Term::Categorization { value: Needed::Needed }], dates: Some(Dates { preset: "custom".into(), from: None, to: Some(to) }) };
        let q = ResolvedQuery::resolve(&query, "", "2026-12-17", register.format()).unwrap();
        let mut ids: Vec<String> = register.query(&q).indices().map(|i| register.ids()[i].clone()).collect();
        ids.sort();
        ids
    };
    // The attention answer's group.
    let page = env.ask("What needs attention?");
    let link = page.best.as_ref().unwrap().related.iter().find(|r| r.role == "needsCategory").and_then(|r| r.destination.clone()).unwrap();
    assert_eq!(link.args.to.as_deref(), Some("2026-12-17"));
    assert_eq!(opens(&link), counted);
    // Go to, by name.
    let page = env.request(&SearchRequest { session: "s1".into(), request: 7, text: "uncategorized".into(), scope: Scope::GoTo, ..Default::default() });
    let go = page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).find(|h| h.key == "destination:transactions.needsCategory")
        .and_then(|h| h.destination.clone()).unwrap_or_else(|| panic!("{:?}", page_keys(&page)));
    assert_eq!(go.args.to.as_deref(), Some("2026-12-17"));
    assert_eq!(opens(&go), counted);
}

/// S06, S14: with no budget open, Go to offers only what opens without one (the registry's
/// `WITHOUT_BUDGET`): typing "add" on Welcome offers no budget form and, on iPhone and iPad, no
/// Devices, while the library, Learn and the app's settings still answer.
#[test]
fn with_no_budget_go_to_offers_only_what_opens_without_one() {
    use super::registry::{self, get};
    let mut env = Env::new(engine(), "2026-12", "2026-12-17");
    env.ctx.capabilities = vec!["cloudAccount".into(), "billing".into()];
    // Go to's whole list for the words, not only All's first rows.
    let offered = |env: &Env, text: &str| -> Vec<String> {
        let page = env.request(&SearchRequest { session: "s1".into(), request: 8, text: text.into(), scope: Scope::GoTo, page_size: Some(MAX_PAGE_SIZE), ..Default::default() });
        page_keys(&page).into_iter().filter_map(|k| k.strip_prefix("destination:").map(str::to_owned)).collect()
    };
    let budget_forms = ["accounts.add", "transactions.addIncome", "budget.newGroup"];
    env.ctx.platform = Platform::Ios;
    let open = offered(&env, "add");
    for key in budget_forms.iter().chain(["account.devices"].iter()) {
        assert!(open.contains(&key.to_string()), "with a budget, \"add\" offers {key}: {open:?}");
    }
    env.ctx.access = Access::NoBudget;
    env.ctx.budget = None;
    for platform in Platform::ALL {
        env.ctx.platform = platform;
        for text in ["add", "devices", "new budget", "learn", "change language", "theme", "reports", "uncategorized", "budget", "account", "transactions"] {
            for key in offered(&env, text) {
                assert!(!get(&key).unwrap().needs_budget(platform), "{platform:?} \"{text}\" offers {key} with no budget");
            }
        }
        let add = offered(&env, "add");
        assert!(budget_forms.iter().all(|k| !add.contains(&k.to_string())), "{platform:?}: {add:?}");
        assert_eq!(add.contains(&"account.devices".to_owned()), platform != Platform::Ios, "{platform:?}: {add:?}");
        assert!(offered(&env, "new budget").contains(&"library.create".to_owned()), "{platform:?}");
        assert!(offered(&env, "change language").contains(&"settings.language".to_owned()), "{platform:?}");
        // On All too: a budget's form ("add expense" is Add transaction's) isn't offered, and what
        // opens without a budget still is.
        let keys = page_keys(&env.ask("add expense"));
        assert!(!keys.iter().any(|k| k == "destination:transactions.add"), "{platform:?}: {keys:?}");
        assert!(page_keys(&env.ask("new budget")).iter().any(|k| k == "destination:library.create"), "{platform:?}");
    }
    // An open budget offers them again.
    env.ctx.access = Access::Open;
    env.ctx.budget = Some(BudgetIdentity { id: "budget-1".into(), token: "token-1".into(), draft_generation: 0 });
    env.ctx.platform = Platform::Ios;
    assert_eq!(offered(&env, "add"), open);
    // The export says where each opens without a budget; absent, nowhere.
    let exported = serde_json::to_value(registry::export()).unwrap();
    let entry = |id: &str| exported["destinations"].as_array().unwrap().iter().find(|d| d["id"] == id).unwrap().clone();
    assert_eq!(entry("library.create")["withoutBudget"], serde_json::json!(["desktop", "ios", "android"]));
    assert_eq!(entry("account.devices")["withoutBudget"], serde_json::json!(["desktop", "android"]));
    assert!(entry("budget.newGroup").get("withoutBudget").is_none());
    assert!(entry("transactions.needsCategory").get("withoutBudget").is_none());
}

#[test]
fn filter_visibility_agrees_with_the_overview_across_days_and_partial_data() {
    use crate::attention::{self, Availability};
    use super::registry;
    let mut broken = engine();
    broken.extra.insert("schedules".into(), serde_json::json!({"unreadable": true}));
    for b in [Budget::default(), sample(), engine(), broken] {
        let cache = Caches::default();
        // Reuse the same revision with a different local day and a different viewed month.
        for day in ["2026-12-17", "2027-01-05", "2026-12-17"] {
            let ctx = CalculationContext::new("2025-11", day).unwrap();
            let overview = attention::attention(&b, &ctx, &Default::default(), None, None).unwrap();
            for spec in registry::SPECS.iter().filter(|s| s.group == GroupKind::Attention && s.kind == registry::Kind::Filter) {
                let group = overview.groups.iter().find(|g| g.destination == spec.id).unwrap();
                let empty = group.availability == Availability::Complete && group.count == Some(0);
                assert_eq!(cache.filter_empty(&b, &ctx, spec.id), empty, "{} on {day}", spec.id);
            }
            assert!(!cache.filter_empty(&b, &ctx, "unknown"));
        }
    }
}
