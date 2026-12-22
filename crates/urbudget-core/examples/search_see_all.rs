//! Search's register views on the shared search workload (Search UrBudget, Request 57, checks S07
//! and S01): what a Transactions group lists against what its **See all** opens, and an answer's
//! "see these transactions" view, at 50,000 transactions.
//!
//!     cargo run --release -p urbudget-core --example search_see_all -- crates/target/search-workload/workload.json [label] [out.json]
//!
//! - **See all**: for every keystroke state of the workload, alone and with chips, the Transactions
//!   group in its own scope (one page of 200) beside `register_query` on All accounts for the
//!   group's See all (text, and chips as the desktop register turns them into terms). The group's
//!   total must be the register's count. Both are timed; one warm-up pass and three timed passes.
//! - **S07's view**: "How much did I spend on Groceries 0 this month?", then its register view,
//!   the exact ids (`transactionIds`) read back from the index; the answer's count must be the
//!   view's size.
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;
use urbudget_core::calendar::CalculationContext;
use urbudget_core::domain::Budget;
use urbudget_core::search::answers::Caches;
use urbudget_core::search::contract::*;
use urbudget_core::search::index::BudgetIndex;
use urbudget_core::search::register::RegisterReads;
use urbudget_core::search::run::{search, Binding, BudgetSource, Sources};

/// A See all destination's text and chips as the desktop register sends them
/// (`desktop/src/registerHandoff.ts`, `handoffFilters`): the last date chip's days, chips as terms.
fn handoff(d: &SearchDestination) -> Value {
    let mut terms = vec![];
    let mut dates = Value::Null;
    for chip in &d.args.filters {
        terms.push(match chip {
            FilterChip::DateRange { from, to } => {
                dates = json!({"preset": "custom", "from": from, "to": to});
                continue;
            }
            FilterChip::Account { account_id } => json!({"field": "account", "value": "", "id": account_id}),
            FilterChip::Category { category_id, subcategory_id, plain } => {
                let mut t = json!({"field": "category", "value": "", "id": category_id});
                if *plain {
                    t["subcategory"] = json!({"mode": "none"});
                } else if let Some(id) = subcategory_id {
                    t["subcategory"] = json!({"mode": "id", "id": id});
                }
                t
            }
            FilterChip::PayeeIs { payee } => json!({"field": "payee", "value": payee, "exact": true}),
            FilterChip::Inflow => json!({"field": "kind", "value": "inflow"}),
            FilterChip::Outflow => json!({"field": "kind", "value": "outflow"}),
            FilterChip::Split => json!({"field": "kind", "value": "split"}),
            FilterChip::Transfer => json!({"field": "kind", "value": "transfer"}),
            FilterChip::NeedsCategory => json!({"field": "categorization", "value": "needed"}),
            FilterChip::Unapproved => json!({"field": "approval", "value": "needed"}),
            FilterChip::Flagged => json!({"field": "flag", "value": "any"}),
        });
    }
    let mut query = json!({"text": d.args.text.clone().unwrap_or_default(), "terms": terms});
    if !dates.is_null() {
        query["dates"] = dates;
    }
    query
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("the workload's path");
    let label = args.get(2).cloned().unwrap_or_default();
    let document: Value = serde_json::from_slice(&std::fs::read(path).expect("read the workload")).expect("JSON");
    let today = document["today"].as_str().unwrap().to_owned();
    let keystrokes: Vec<String> = document["keystrokes"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_owned()).collect();
    let budget: Budget = serde_json::from_value(document["budget"].clone()).expect("a budget");
    let transactions = budget.transactions.len();

    let identity = BudgetIdentity { id: "bench".into(), token: "bench".into(), draft_generation: 0 };
    let ctx = SearchContext {
        scene: "main".into(),
        profile: String::new(),
        budget: Some(identity.clone()),
        access: Access::Open,
        platform: Platform::Desktop,
        capabilities: vec![],
        handlers: vec![],
        language: "en".into(),
        attention_revision: None,
        formatting: Formatting::default(),
        privacy: Privacy::default(),
        calculation: CalculationContext::new(&today[..7], &today).unwrap(),
        page: PageContext::default(),
    };
    let budget = Arc::new(budget);
    let started = Instant::now();
    let index = BudgetIndex::build(budget.clone(), identity);
    let index_ms = started.elapsed().as_secs_f64() * 1000.0;
    let reads = RegisterReads::default();
    let started = Instant::now();
    let prepared = reads.prepare(&budget, "bench", Default::default());
    let prepare_ms = started.elapsed().as_secs_f64() * 1000.0;
    let handle = prepared["handle"].as_str().unwrap().to_owned();
    let caches = Caches::default();
    let learn = urbudget_core::search::learn::index(ctx.platform, ctx.language());
    let src = Sources { budget: BudgetSource::Ready(&index, &caches), learn: &learn, saved_views: None, attention: None };
    let mut request = 0u64;
    let mut ask = |req: SearchRequest| {
        request += 1;
        let binding = Binding { session: "bench".into(), request, context_key: ctx.key(), language_epoch: 1 };
        search(&ctx, &SearchRequest { request, ..req }, &src, &binding, &|| false).unwrap()
    };

    // Chips a person adds: a category, a month, Needs a category and Outflow.
    let chips: Vec<(&str, Vec<FilterChip>)> = vec![
        ("none", vec![]),
        ("category", vec![FilterChip::Category { category_id: budget.categories[0].id.clone(), subcategory_id: None, plain: false }]),
        ("month", vec![FilterChip::DateRange { from: format!("{}-01", &today[..7]), to: today.clone() }]),
        ("needsCategory", vec![FilterChip::NeedsCategory]),
        ("outflow", vec![FilterChip::Outflow]),
    ];
    let mut states: Vec<String> = keystrokes.clone();
    states.dedup();
    let mut group_ms = vec![];
    let mut register_ms = vec![];
    let mut compared = 0usize;
    let mut differ: Vec<Value> = vec![];
    for pass in 0..4 {
        for (name, filters) in &chips {
            for text in &states {
                let req = SearchRequest { session: "bench".into(), text: text.clone(), filters: filters.clone(), scope: Scope::Transactions,
                    group: Some(GroupKind::Transactions), page_size: Some(MAX_PAGE_SIZE), ..Default::default() };
                let started = Instant::now();
                let page = ask(req);
                let g = started.elapsed().as_secs_f64() * 1000.0;
                let group = page.groups.iter().find(|g| g.kind == GroupKind::Transactions);
                let total = group.and_then(|g| g.total).unwrap_or(0) as u64;
                let see_all = group.and_then(|g| g.see_all.clone()).unwrap_or_else(|| {
                    urbudget_core::search::registry::to("transactions.query", DestinationArgs { text: Some(text.clone()), filters: filters.clone(), ..Default::default() })
                });
                let params = json!({"handle": handle, "query": handoff(&see_all), "account": "", "today": today});
                let started = Instant::now();
                let reply = reads.query(&params).unwrap();
                let r = started.elapsed().as_secs_f64() * 1000.0;
                let count = reply["count"].as_u64().unwrap();
                if pass == 0 {
                    compared += 1;
                    if count != total {
                        differ.push(json!({"text": text, "chips": name, "group": total, "seeAll": count}));
                    }
                    continue;
                }
                group_ms.push(g);
                register_ms.push(r);
            }
        }
    }

    // S07: the answer, then its exact-ids view.
    let question = "How much did I spend on Groceries 0 this month?";
    let mut answer_ms = vec![];
    let mut view = json!({});
    for pass in 0..4 {
        let started = Instant::now();
        let page = ask(SearchRequest { session: "bench".into(), text: question.into(), ..Default::default() });
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let best = page.best.as_ref().expect("an answer");
        let answer = best.answer.as_ref().expect("an answer");
        let opened = best.related.iter().find(|r| r.role == "register").and_then(|r| r.destination.clone()).expect("a register view");
        let started = Instant::now();
        let ids = opened.args.transaction_ids.clone().unwrap_or_default();
        let rows: Vec<&urbudget_core::domain::Transaction> = ids.iter().filter_map(|id| index.transaction(id)).collect();
        let open_ms = started.elapsed().as_secs_f64() * 1000.0;
        let counted = answer.figures.iter().find(|f| f.role == "count").and_then(|f| f.count).unwrap_or(0) as usize;
        if pass == 0 {
            view = json!({
                "question": question,
                "spent": answer.figures.iter().find(|f| f.role == "spent").and_then(|f| f.amount),
                "count": counted,
                "viewIds": ids.len(),
                "rowsFound": rows.len(),
                "lines": answer.lines.len(),
                "filters": opened.args.filters.len(),
                "agree": counted == ids.len() && ids.len() == rows.len(),
                "firstMs": (ms * 10.0).round() / 10.0,
                "openMs": (open_ms * 1000.0).round() / 1000.0,
            });
        } else {
            answer_ms.push(ms);
        }
    }

    let percentile = |v: &mut Vec<f64>, p: f64| {
        v.sort_by(f64::total_cmp);
        let x = v[((p * v.len() as f64).ceil() as usize).max(1) - 1];
        (x * 10.0).round() / 10.0
    };
    view["warmP50Ms"] = json!(percentile(&mut answer_ms, 0.5));
    let result = json!({
        "label": label,
        "environment": "host, release, search::run::search (Transactions scope, 200 rows) and search::register",
        "transactions": transactions,
        "indexMs": (index_ms * 10.0).round() / 10.0,
        "registerPrepareMs": (prepare_ms * 10.0).round() / 10.0,
        "seeAll": {
            "compared": compared,
            "differ": differ.len(),
            "examples": differ.iter().take(12).cloned().collect::<Vec<_>>(),
            "groupP50Ms": percentile(&mut group_ms.clone(), 0.5),
            "groupP95Ms": percentile(&mut group_ms, 0.95),
            "registerP50Ms": percentile(&mut register_ms.clone(), 0.5),
            "registerP95Ms": percentile(&mut register_ms, 0.95),
        },
        "s07View": view,
    });
    println!("search-see-all {result}");
    if let Some(out) = args.get(3).filter(|o| !o.is_empty()) {
        std::fs::write(out, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    }
}
