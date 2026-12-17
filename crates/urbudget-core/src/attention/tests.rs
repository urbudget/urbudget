//! Search plan 7, build sequence: regression tests for the shared reads before anything else.
use super::*;
use crate::calendar::CalculationContext;
use crate::domain::{Account, AccountKind, Budget, Cleared, Split, Transaction};
use crate::guide::{explain, journey};
use crate::test_support::{purchase, sample};
use serde_json::json;

const SAMPLE: &str = include_str!("../../../../docs/plans/2026-12-17-search-review/search-sample.json");
const TODAY: &str = "2026-12-17";

fn search_sample() -> Budget {
    let b: Budget = serde_json::from_str(SAMPLE).unwrap();
    crate::domain::validate(&b).unwrap();
    b
}

/// The sample with only the two-leg Checking → Savings move (and the schedule template).
fn only_legs() -> Budget {
    let mut b = search_sample();
    b.transactions.retain(|t| t.id == "legs");
    b
}

#[test]
fn an_internal_split_transfer_needs_no_category_in_the_checkin() {
    let b = only_legs();
    let checkin = journey::checkin(&b, TODAY).unwrap();
    let step = checkin.steps.iter().find(|s| s.id == "categorize").unwrap();
    assert!(step.done, "{:?}", step.detail.text);
    assert_eq!(step.detail.text, "Everything has a category.");
}

#[test]
fn an_internal_split_transfer_is_not_waiting_for_a_category_in_the_first_month_guide() {
    // Five moves between two budget accounts, each split in two legs: none needs a category, so
    // the guide's "Waiting for a category" (five or more) must not show.
    let mut b = only_legs();
    let legs = b.transactions[0].clone();
    b.transactions.clear();
    for n in 0..5 {
        let mut t = legs.clone();
        t.id = format!("legs-{n}");
        t.date = format!("2026-12-1{n}");
        b.transactions.push(t);
    }
    let seen: Vec<String> = ["welcome", "overspent", "cardDebt", "newMonth", "income", "card", "allAssigned", "savingsMove"]
        .iter().map(|s| s.to_string()).collect();
    let tip = crate::guide::tip(&b, "2026-12", TODAY, &seen).unwrap();
    assert_ne!(tip.as_ref().map(|t| t.id), Some("toCategorize"), "{tip:?}");
}

fn october() -> CalculationContext {
    CalculationContext::new("2026-10", "2026-10-20").unwrap()
}

/// Cash pays the card by one line of a split, the other line a purchase in Food.
fn split_payment(b: &mut Budget) {
    let mut t = purchase();
    t.id = "split-pay".into();
    t.account_id = "cash".into();
    t.amount = -5_000;
    t.splits = vec![
        Split { extra: Default::default(), category_id: Some("food".into()), amount: -2_000 },
        Split { extra: json!({"transferAccountId": "card", "transferStatus": "cleared"}).as_object().unwrap().clone().into(), category_id: None, amount: -3_000 },
    ];
    b.transactions.push(t);
}

#[test]
fn a_split_card_payment_is_paid_to_the_card_in_how_it_adds_up() {
    let mut b = sample();
    split_payment(&mut b);
    let e = explain::explain(&b, &october(), &explain::Subject::Category { id: "payment".into() }).unwrap();
    assert_eq!(e.lines.iter().map(|l| l.amount).sum::<i64>(), e.total.amount, "{e:#?}");
    let paid = e.lines.iter().find(|l| l.label == "Paid to Card").map(|l| l.amount);
    assert_eq!(paid, Some(-3_000), "{e:#?}");
    // Nothing was bought on the card: what is set aside for purchases is 0.
    assert_eq!(e.lines.iter().find(|l| l.label == "Card purchases set aside").map(|l| l.amount), Some(0), "{e:#?}");
}

#[test]
fn a_split_move_between_two_cards_is_not_a_payment() {
    let mut b = sample();
    b.accounts.push(Account { extra: Default::default(), id: "card2".into(), name: "Store card".into(), kind: AccountKind::Credit, opening_balance: -20_000, archived: false });
    let mut payment2 = b.categories[1].clone();
    payment2.id = "payment2".into();
    payment2.name = "Store card payment".into();
    payment2.extra.insert("paymentAccountId".into(), json!("card2"));
    b.categories.push(payment2);
    b.transactions.push(Transaction {
        extra: Default::default(),
        id: "balance-move".into(),
        date: "2026-10-12".into(),
        account_id: "card2".into(),
        payee: String::new(),
        memo: String::new(),
        amount: -4_000,
        status: Cleared::Cleared,
        splits: vec![Split { extra: json!({"transferAccountId": "card", "transferStatus": "cleared"}).as_object().unwrap().clone().into(), category_id: None, amount: -4_000 }],
        transfer_account_id: None,
        transfer_status: None,
    });
    let e = explain::explain(&b, &october(), &explain::Subject::Category { id: "payment".into() }).unwrap();
    assert!(e.lines.iter().all(|l| !l.label.starts_with("Paid to")), "{e:#?}");
    assert_eq!(e.lines.iter().map(|l| l.amount).sum::<i64>(), e.total.amount);
}

// ---------------------------------------------------------------------------------------------
// The seven measured cases (search review, "Category count probe"): every count agrees with the
// ledger predicate through today.

/// The sample with only `small`, dated today and without its category (and the template).
fn only_small() -> Budget {
    let mut b = search_sample();
    b.transactions.retain(|t| t.id == "small");
    b.transactions[0].date = TODAY.into();
    b.transactions[0].splits[0].category_id = None;
    b
}

fn cases() -> Vec<(&'static str, Budget, usize)> {
    let mut transfer = only_small();
    transfer.accounts.iter_mut().find(|a| a.id == "savings").unwrap().kind = AccountKind::Tracking;
    {
        let t = &mut transfer.transactions[0];
        t.account_id = "savings".into();
        t.amount = 2_000;
        t.splits[0].amount = 2_000;
        t.transfer_account_id = Some("checking".into());
        t.status = Cleared::Cleared;
        t.transfer_status = Some(Cleared::Cleared);
    }
    let mut placeholder = only_small();
    placeholder.transactions[0].splits[0].category_id = Some("food".into());
    placeholder.categories.iter_mut().find(|c| c.id == "food").unwrap().name = "Uncategorized".into();
    let mut tomorrow = only_small();
    tomorrow.transactions[0].date = "2026-12-18".into();
    let mut deliberate = only_small();
    crate::ledger::set_category(&mut deliberate.transactions[0].splits[0], None);
    vec![
        ("original sample", search_sample(), 0),
        ("only the two-leg Checking → Savings move", only_legs(), 0),
        ("outflow from Checking recorded on a tracking account", transfer, 1),
        ("placeholder named Uncategorized in Everyday", placeholder, 1),
        ("expense missing a category tomorrow", tomorrow, 0),
        ("expense missing a category today", only_small(), 1),
        ("expense deliberately assigned to Unassigned", deliberate, 0),
    ]
}

#[test]
fn the_seven_measured_cases_count_the_same_everywhere() {
    for (name, b, expected) in cases() {
        crate::domain::validate(&b).unwrap();
        assert!(crate::schedules::read(&b).unwrap().len() == 1, "{name}: the template stays");
        let set = needs_category(&b, TODAY).unwrap();
        assert_eq!(set.count, expected, "{name}: shared read");
        assert_eq!(set.transactions.len(), expected, "{name}");
        // The weekly check-in.
        let checkin = journey::checkin(&b, TODAY).unwrap();
        let step = checkin.steps.iter().find(|s| s.id == "categorize").unwrap();
        assert_eq!(step.done, expected == 0, "{name}: check-in {:?}", step.detail.text);
        if expected == 1 {
            assert_eq!(step.detail.text, "1 transaction needs a category.", "{name}");
        }
        // The widgets.
        let snapshot = crate::widgets::snapshot(&b, TODAY).unwrap();
        assert_eq!(snapshot.needs_category, expected, "{name}: widget");
        // What needs attention.
        let read = attention(&b, &CalculationContext::new("2026-12", TODAY).unwrap(), &Options::default(), None, None).unwrap();
        let group = read.groups.iter().find(|g| g.kind == Kind::NeedsCategory).unwrap();
        assert_eq!(group.count, Some(expected), "{name}: attention");
        // Through the command every phone and the desktop call.
        let wire = crate::commands::read(&b, "needsCategory", &json!({"asOfDate": TODAY})).unwrap();
        assert_eq!(wire["count"], json!(expected), "{name}: needsCategory");
    }
}

#[test]
fn the_set_keeps_lines_and_the_budget_side_account() {
    let (_, transfer, _) = cases().remove(2);
    let set = needs_category(&transfer, TODAY).unwrap();
    let entry = &set.transactions[0];
    assert_eq!((entry.transaction_id.as_str(), entry.account_id.as_str()), ("small", "savings"));
    assert_eq!(entry.budget_account_ids, ["checking"], "the money left Checking");
    assert_eq!(entry.lines, [LineRef { ordinal: 0, line_key: "small:0".into(), account_id: "checking".into(), amount: 2_000 }]);
    assert_eq!(set.by_account, BTreeMap::from([("checking".to_owned(), 1)]));
    assert_eq!(set.amount, 2_000);
    // A split with two lines needing one counts once and keeps both lines.
    let mut b = only_small();
    let t = &mut b.transactions[0];
    t.amount = -3_000;
    t.splits = vec![
        Split { extra: Default::default(), category_id: None, amount: -1_000 },
        Split { extra: Default::default(), category_id: Some("home".into()), amount: -500 },
        Split { extra: Default::default(), category_id: None, amount: -1_500 },
    ];
    let set = needs_category(&b, TODAY).unwrap();
    assert_eq!(set.count, 1);
    assert_eq!(set.transactions[0].lines.iter().map(|l| l.line_key.as_str()).collect::<Vec<_>>(), ["small:0", "small:2"]);
    assert_eq!(set.amount, 2_500);
    // A missing subcategory alone never qualifies.
    let mut child = only_small();
    child.transactions[0].splits[0].category_id = Some("food".into());
    child.transactions[0].splits[0].extra.insert("subcategoryId".into(), json!("sc-missing"));
    assert_eq!(needs_category(&child, TODAY).unwrap().count, 0);
    // A starting balance never does either.
    let mut opening = only_small();
    let t = &mut opening.transactions[0];
    t.payee = "Starting Balance".into();
    t.extra.insert("startingBalance".into(), json!(true));
    assert_eq!(needs_category(&opening, TODAY).unwrap().count, 0);
    // Newest first.
    let mut two = only_small();
    let mut older = two.transactions[0].clone();
    older.id = "older".into();
    older.date = "2026-12-01".into();
    two.transactions.insert(0, older);
    let ids: Vec<_> = needs_category(&two, TODAY).unwrap().transactions.into_iter().map(|t| t.transaction_id).collect();
    assert_eq!(ids, ["small", "older"]);
    assert!(needs_category(&two, "2026-12-32").is_err());
    assert!(crate::commands::read(&two, "needsCategory", &json!({"asOfMonth": "2026-12"})).is_err(), "a day is required");
}

#[test]
fn the_guide_waits_for_five_before_it_says_so() {
    // The display threshold is the guide's own; the count under it is the shared one.
    let seen: Vec<String> = ["welcome", "overspent", "cardDebt", "newMonth", "income", "card", "allAssigned", "refund"]
        .iter().map(|s| s.to_string()).collect();
    let mut b = only_small();
    let small = b.transactions[0].clone();
    for n in 1..5 {
        let mut t = small.clone();
        t.id = format!("small-{n}");
        b.transactions.push(t);
    }
    let tip = |b: &Budget| crate::guide::tip(b, "2026-12", TODAY, &seen).unwrap().map(|t| (t.id, t.text));
    assert_eq!(needs_category(&b, TODAY).unwrap().count, 5);
    assert_eq!(tip(&b), Some(("toCategorize", "5 transactions need a category. Until then, your categories don't show what's left.".into())));
    b.transactions.pop();
    assert_ne!(tip(&b).map(|t| t.0), Some("toCategorize"), "four is under the threshold");
    // A fifth dated tomorrow isn't counted yet.
    let mut later = small.clone();
    later.id = "later".into();
    later.date = "2026-12-18".into();
    b.transactions.push(later);
    assert_ne!(tip(&b).map(|t| t.0), Some("toCategorize"));
}

// ---------------------------------------------------------------------------------------------
// A4 (implementation plan 11.1): the subcategory fixture's receipts at schema 3 on a disposable
// copy, as the search review's cross-check prepared it.

const SUBCATEGORIES: &str = include_str!("../../../../shared/fixtures/subcategories.json");

#[test]
fn the_a4_receipts_need_no_category_and_their_explanations_match() {
    let fixture: Value = serde_json::from_str(SUBCATEGORIES).unwrap();
    let mut b: Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
    b.transactions = serde_json::from_value(fixture["cases"]["A4"]["transactions"].clone()).unwrap();
    let before = b.schema_version;
    crate::format::raise_to_floor(&mut b, before);
    crate::domain::validate(&b).unwrap();
    assert_eq!(b.schema_version, 3);
    let context = CalculationContext::new("2026-10", "2026-10-31").unwrap();
    let summary = engine::calculate_in(&b, "2026-10", &context).unwrap();
    let row = |id: &str| summary.categories.iter().find(|c| c.id == id).unwrap().clone();
    assert_eq!((row("food").activity, row("food").available, row("card-payment").available), (-5_500, 44_500, 4_500));
    // How it adds up says the same numbers.
    let food = explain::explain(&b, &context, &explain::Subject::Category { id: "food".into() }).unwrap();
    assert_eq!(food.total.amount, 44_500);
    assert_eq!(food.lines.iter().map(|l| l.amount).sum::<i64>(), 44_500);
    let card = explain::explain(&b, &context, &explain::Subject::Category { id: "card-payment".into() }).unwrap();
    assert_eq!(card.total.amount, 4_500);
    assert_eq!(card.lines.iter().map(|l| l.amount).sum::<i64>(), 4_500);
    // Three categorized receipts and four lines: nothing needs a category.
    assert_eq!(b.transactions.len(), 3);
    assert_eq!(needs_category(&b, "2026-10-31").unwrap().count, 0);
    assert_eq!(crate::widgets::snapshot(&b, "2026-10-31").unwrap().needs_category, 0);
}

// ---------------------------------------------------------------------------------------------
// What needs attention

fn sample_attention(client: Option<&ClientAttentionState>, budget_id: Option<&str>) -> Attention {
    attention(&search_sample(), &CalculationContext::new("2026-12", TODAY).unwrap(), &Options::default(), client, budget_id).unwrap()
}

fn group(a: &Attention, kind: Kind) -> &Group {
    a.groups.iter().find(|g| g.kind == kind).unwrap()
}

#[test]
fn the_sample_lists_each_group_apart_with_its_members() {
    let a = sample_attention(None, None);
    assert_eq!((a.as_of_date.as_str(), a.month.as_str(), a.through.as_str()), (TODAY, "2026-12", "2026-12-24"));
    assert!(a.complete);
    assert!(!a.all_clear);
    let count = |kind| group(&a, kind).count;
    assert_eq!(count(Kind::Overspent), Some(0));
    assert_eq!(count(Kind::NeedsCategory), Some(0));
    assert_eq!(count(Kind::OverdueBills), Some(0), "the electricity bill is due today, not overdue");
    // Electricity is due today with nothing assigned: its funding is short by all of it.
    let funding = group(&a, Kind::FundingReview);
    assert_eq!(funding.members, [Member::Funding {
        key: Key::Schedule { schedule_id: "electric".into(), due_date: TODAY.into() },
        due_date: TODAY.into(), category_id: Some("power".into()), status: Status::Short, shortfall: Some(4_500), arrears: false,
    }]);
    assert_eq!(group(&a, Kind::Unapproved).members, [Member::Transaction { transaction_id: "mixed".into(), account_ids: vec!["checking".into()], line_keys: vec![] }]);
    // Each receiving leg keeps its own flag: both legs are flagged, on the Savings side.
    assert_eq!(group(&a, Kind::Flagged).members, [Member::Transaction { transaction_id: "legs".into(), account_ids: vec!["savings".into()], line_keys: vec!["legs:0".into(), "legs:1".into()] }]);
    assert_eq!(count(Kind::LoanRepairs), Some(0));
    assert_eq!(count(Kind::IncompleteForecast), Some(0));
    for g in &a.groups {
        assert!(!g.destination.is_empty(), "{:?}", g.kind);
    }
    // Wire shape.
    let wire = crate::commands::read(&search_sample(), "attention", &json!({"asOfDate": TODAY})).unwrap();
    assert_eq!(wire["groups"][0]["kind"], "overspent");
    assert_eq!(wire["allClear"], false);
    assert!(wire.get("total").is_none(), "groups never add up");
}

#[test]
fn overdue_bills_group_missed_payments_by_schedule_and_the_window_is_inclusive() {
    let b = search_sample();
    // On the 20th, the 17th's bill is missed.
    let a = attention(&b, &CalculationContext::new("2026-12", "2026-12-20").unwrap(), &Options::default(), None, None).unwrap();
    let missed = group(&a, Kind::OverdueBills);
    assert_eq!(missed.members, [Member::Arrears {
        schedule_id: Some("electric".into()), loan_account_id: None, category_id: Some("power".into()),
        count: 1, earliest: TODAY.into(), latest: TODAY.into(), total: 4_500, due_dates: vec![TODAY.into()],
    }]);
    // Seen on 10 December with a seven-day window, the 17th is in; on the 9th it isn't.
    let on = |day: &str| attention(&b, &CalculationContext::new("2026-12", day).unwrap(), &Options::default(), None, None).unwrap();
    assert_eq!(on("2026-12-10").through, TODAY);
    assert_eq!(group(&on("2026-12-10"), Kind::FundingReview).count, Some(1));
    assert_eq!(group(&on("2026-12-09"), Kind::FundingReview).count, Some(0));
}

#[test]
fn client_groups_merge_typed_and_never_make_an_all_clear_from_partial_data() {
    let mut b = search_sample();
    b.transactions.clear();
    b.extra.remove("schedules");
    let quiet = attention(&b, &CalculationContext::new("2026-12", TODAY).unwrap(), &Options::default(), None, None).unwrap();
    assert!(quiet.complete && quiet.all_clear, "{quiet:#?}");
    let state = |groups: Value| -> ClientAttentionState {
        serde_json::from_value(json!({"profileId": "local", "budgetId": "b1", "sourceRevision": "r7", "asOf": "2026-12-17T09:00:00Z", "groups": groups})).unwrap()
    };
    let read = |client: &ClientAttentionState, id: &str| attention(&b, &CalculationContext::new("2026-12", TODAY).unwrap(), &Options::default(), Some(client), Some(id));
    // Bank messages waiting: listed with its handle and the default key.
    let pending = state(json!([{"kind": "bankMessages", "availability": "complete", "count": 2, "handle": "sms"}]));
    let a = read(&pending, "b1").unwrap();
    let g = group(&a, Kind::BankMessages);
    assert_eq!((g.count, g.destination.as_str(), g.handle.as_deref()), (Some(2), "bankMessages.pending", Some("sms")));
    assert_eq!(a.client_revision.as_deref(), Some("r7"));
    assert!(!a.all_clear);
    // Sync couldn't be checked: no count, and no all-clear.
    let offline = state(json!([{"kind": "syncReview", "availability": "unavailable", "handle": "sync"}]));
    let a = read(&offline, "b1").unwrap();
    assert!(!a.complete && !a.all_clear);
    assert_eq!(group(&a, Kind::SyncReview).count, None);
    // Unsupported is left out; an empty, complete one keeps the all-clear.
    let none = state(json!([{"kind": "bankMessages", "availability": "unsupported", "handle": ""},
        {"kind": "savedViewRepair", "availability": "complete", "count": 0, "handle": "views"}]));
    let a = read(&none, "b1").unwrap();
    assert!(a.groups.iter().all(|g| g.kind != Kind::BankMessages));
    assert!(a.all_clear);
    // Another budget's summary is left out and said so.
    let a = read(&pending, "b2").unwrap();
    assert!(a.client_mismatch && !a.all_clear);
    assert!(a.groups.iter().all(|g| g.kind != Kind::BankMessages));
    // Only typed client kinds, once each; no count without one known; no raw text fields.
    for bad in [
        json!([{"kind": "overspent", "availability": "complete", "count": 1, "handle": "x"}]),
        json!([{"kind": "syncReview", "availability": "complete", "count": 1, "handle": "x"}, {"kind": "syncReview", "availability": "complete", "count": 1, "handle": "y"}]),
        json!([{"kind": "syncReview", "availability": "unavailable", "count": 1, "handle": "x"}]),
        json!([{"kind": "importReview", "availability": "complete", "count": 1, "handle": "x".repeat(129)}]),
    ] {
        assert!(read(&state(bad.clone()), "b1").is_err(), "{bad}");
    }
    assert!(serde_json::from_value::<ClientAttentionState>(json!({"profileId": "local", "budgetId": "b1", "sourceRevision": "r", "asOf": "t",
        "groups": [{"kind": "bankMessages", "availability": "complete", "count": 1, "handle": "h", "messages": ["Paid 20.00"]}]})).is_err());
}

#[test]
fn a_source_that_fails_is_unavailable_not_empty() {
    let mut b = search_sample();
    b.extra.insert("schedules".into(), json!("not a list"));
    let a = attention(&b, &CalculationContext::new("2026-12", TODAY).unwrap(), &Options::default(), None, None).unwrap();
    // The schedules can't be read: the walk says so, and nothing claims the bills are fine.
    assert!(!a.complete && !a.all_clear);
    let bills = group(&a, Kind::OverdueBills);
    assert!(matches!(bills.availability, Availability::Partial | Availability::Unavailable), "{bills:?}");
}

// ---------------------------------------------------------------------------------------------
// The counts the desktop's uncategorizedCounts made (uncategorized.test.ts), now this read's.

fn counting(transactions: Value) -> Budget {
    serde_json::from_value(json!({
        "schemaVersion": 2, "name": "Test", "currency": "SAR",
        "accounts": [
            {"id": "checking", "name": "checking", "kind": "cash", "openingBalance": 0, "archived": false},
            {"id": "savings", "name": "savings", "kind": "cash", "openingBalance": 0, "archived": false},
            {"id": "card", "name": "card", "kind": "credit", "openingBalance": 0, "archived": false},
            {"id": "loan", "name": "loan", "kind": "tracking", "openingBalance": 0, "archived": false}
        ],
        "categories": [
            {"id": "food", "name": "Food", "group": "Everyday", "target": 0},
            {"id": "pay", "name": "card", "group": "Credit Card Payments", "target": 0, "paymentAccountId": "card"}
        ],
        "transactions": transactions,
        "assignments": []
    }))
    .unwrap()
}

fn tx(id: &str, amount: i64, splits: Value, more: Value) -> Value {
    let splits: Vec<Value> = splits.as_array().unwrap().iter().map(|s| {
        let mut line = json!({"categoryId": null, "amount": amount});
        line.as_object_mut().unwrap().extend(s.as_object().unwrap().clone());
        line
    }).collect();
    let mut t = json!({"id": id, "date": "2026-10-15", "accountId": "checking", "payee": id, "memo": "", "amount": amount,
        "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null});
    t.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    t
}

#[test]
fn it_counts_them_by_the_budget_account_they_spend() {
    let b = counting(json!([
        tx("a", -100, json!([{}]), json!({})),
        tx("b", -200, json!([{}]), json!({})),
        tx("c", -300, json!([{}]), json!({"accountId": "card"})),
        tx("d", 300, json!([{}]), json!({"accountId": "loan", "transferAccountId": "checking"})),
        tx("e", -400, json!([{"categoryId": "food"}]), json!({})),
    ]));
    let set = needs_category(&b, "2026-10-20").unwrap();
    assert_eq!((set.count, set.amount), (4, 900));
    assert_eq!(set.by_account, BTreeMap::from([("checking".to_owned(), 3), ("card".to_owned(), 1)]));
}

#[test]
fn a_tracking_side_split_counts_once_for_every_account_it_spends_with_no_category() {
    let b = counting(json!([tx("several payments", 1000, json!([
        {"categoryId": "food", "amount": 100, "transferAccountId": "card"},
        {"amount": 200, "transferAccountId": "checking"},
        {"amount": 300, "transferAccountId": "checking"},
        {"amount": 400, "transferAccountId": "savings"},
    ]), json!({"accountId": "loan"}))]));
    let set = needs_category(&b, "2026-10-20").unwrap();
    assert_eq!((set.count, set.amount), (1, 900));
    assert_eq!(set.by_account, BTreeMap::from([("checking".to_owned(), 1), ("savings".to_owned(), 1)]));
    assert_eq!(set.transactions[0].budget_account_ids, ["checking", "savings"]);
    assert_eq!(set.transactions[0].lines.iter().map(|l| l.ordinal).collect::<Vec<_>>(), [1, 2, 3]);
}

// ---------------------------------------------------------------------------------------------
// The shared fixture every client checks its line rule and counts against.

#[test]
fn the_shared_fixture_is_the_engines_answer() {
    let path = format!("{}/../../shared/fixtures/needs-category.json", env!("CARGO_MANIFEST_DIR"));
    let mut fixture: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let day = fixture["asOfDate"].as_str().unwrap().to_owned();
    let write = std::env::var_os("URBUDGET_WRITE_FIXTURES").is_some();
    for case in fixture["cases"].as_array_mut().unwrap() {
        let b: Budget = serde_json::from_value(case["budget"].clone()).unwrap();
        crate::domain::validate(&b).unwrap();
        let read = crate::commands::read(&b, "needsCategory", &json!({"asOfDate": day})).unwrap();
        if write {
            case["read"] = read;
        } else {
            assert_eq!(case["read"], read, "{}", case["name"]);
        }
    }
    if write {
        std::fs::write(&path, serde_json::to_string_pretty(&fixture).unwrap() + "\n").unwrap();
    }
    let counts: Vec<u64> = fixture["cases"].as_array().unwrap().iter().map(|c| c["read"]["count"].as_u64().unwrap()).collect();
    assert_eq!(counts[..7], [0, 0, 1, 1, 0, 1, 0], "the seven measured cases");
}

#[test]
fn a_planned_loan_with_a_missed_minimum_shows_in_its_own_groups() {
    // The plan's car loan (loan_records::tests): a 350.00 minimum due on the 20th from January
    // 2027, funded from Auto, nothing paid or assigned. Seen on 5 February.
    let b = crate::loan_records::tests::planned(crate::loan_records::tests::plan());
    let a = attention(&b, &CalculationContext::new("2027-02", "2027-02-05").unwrap(), &Options::default(), None, None).unwrap();
    let missed = group(&a, Kind::OverdueBills);
    assert!(missed.members.iter().any(|m| matches!(m, Member::Arrears { loan_account_id: Some(l), earliest, .. } if l == "car" && earliest == "2027-01-20")), "{missed:#?}");
    let underfunded = group(&a, Kind::Underfunded);
    assert!(underfunded.members.iter().any(|m| matches!(m, Member::Category { category_id, .. } if category_id == "auto")), "{underfunded:#?}");
    assert_eq!(group(&a, Kind::LoanRepairs).count, Some(0));
    assert_eq!(group(&a, Kind::IncompleteForecast).count, Some(0), "{:#?}", group(&a, Kind::IncompleteForecast));
    assert!(a.complete && !a.all_clear);
}
