//! Search engine evidence (Request 57): the review's checks S07, S08, S09, S10 and S13 on the
//! synthetic fixtures. Each test names its check. Fixtures:
//! - `docs/plans/2026-12-17-search-review/search-sample.json`: the review's December budget.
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

const SAMPLE: &str = include_str!("../../../../docs/plans/2026-12-17-search-review/search-sample.json");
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

/// S09: bills, linked entries, short bills and loans that run today.
#[test]
fn s09_bills_and_loans() {
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    // Linked entry only for the exact scheduled id.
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
