use super::*;
use crate::domain::{calculate, Assignment};
use crate::patch::Patch;
use serde_json::json;

const FIXTURE: &str = include_str!("../../../../shared/fixtures/accounts.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}
fn budget(case: &str) -> Budget {
    serde_json::from_value(fixture()[case]["budget"].clone()).unwrap()
}
fn account<'a>(b: &'a Budget, id: &str) -> &'a Account {
    b.accounts.iter().find(|a| a.id == id).unwrap_or_else(|| panic!("no account {id}"))
}
/// Accounts as the fixture's move and purchase cases give them: an id, a kind, archived, and
/// `onBudget` when it's false.
fn accounts_of(rows: &Value) -> Vec<Account> {
    rows.as_array().unwrap().iter().map(|row| {
        let mut record = row.clone();
        record["name"] = record["id"].clone();
        record["openingBalance"] = json!(0);
        serde_json::from_value(record).unwrap()
    }).collect()
}
fn bare(accounts: Vec<Account>) -> Budget {
    Budget { accounts, ..Budget::default() }
}

#[test]
fn c01_sections_membership_and_totals_match_the_fixture() {
    let fixture = fixture();
    let b = budget("c01");
    domain::validate(&b).unwrap();
    let seen = view(&b).unwrap();
    let expected = &fixture["c01"]["expected"];
    assert_eq!(serde_json::to_value(&seen.accounts).unwrap().as_array().unwrap().iter().map(|a| {
        let mut a = a.clone();
        for key in ["kind", "archived", "editingType", "hasTerms", "reportGroup"] {
            a.as_object_mut().unwrap().remove(key);
        }
        a
    }).collect::<Vec<_>>(), expected["accounts"].as_array().unwrap().clone());
    // The reports' filter groups: closed first, then by whether the money is in the budget.
    for a in &seen.accounts {
        let expected = if a.archived { ReportGroup::Closed } else if a.on_budget { ReportGroup::Budget } else { ReportGroup::Tracking };
        assert_eq!(a.report_group, expected, "{}", a.id);
    }
    assert_eq!(serde_json::to_value(&seen.sections).unwrap(), expected["sections"]);
    assert_eq!(seen.included_total, expected["includedTotal"].as_i64().unwrap());
    assert_eq!(seen.purchase_default.as_deref(), expected["purchaseDefault"].as_str());
    // The sections' totals are net worth, and the cash subtotal is what's there to assign at first.
    let summary = calculate(&b, fixture["c01"]["month"].as_str().unwrap()).unwrap();
    assert_eq!(summary.net_worth, seen.included_total);
    assert_eq!(summary.ready_to_assign, expected["readyToAssign"].as_i64().unwrap());
    // Both budget kinds stay selectable in the Forecast: open accounts in the budget, by id.
    let forecast_ids: Vec<String> = b.accounts.iter().filter(|a| purchase_eligible(a)).map(|a| a.id.clone()).collect();
    assert_eq!(serde_json::to_value(&forecast_ids).unwrap(), expected["forecastAccountIds"]);
    let forecast = crate::reports::forecast_for_accounts(&b, "2026-12-17", "2027-01-17", &forecast_ids).unwrap();
    for id in ["checking", "card", "loc", "savings"] {
        assert!(forecast.balances.contains_key(id), "{id} is in the Forecast");
    }
    for (card, sources) in expected["cardSources"].as_object().unwrap() {
        let preview = card_payment_preview(&b, card, None, Some("2026-12")).unwrap();
        assert_eq!(serde_json::to_value(&preview.sources).unwrap(), *sources, "{card}");
    }
}

#[test]
fn x20_an_imported_tracking_card_keeps_its_type_and_no_loan_through_a_fresh_start() {
    let fixture = fixture();
    let source = budget("x20");
    domain::validate(&source).unwrap();
    let expected = &fixture["x20"]["expected"];
    let seen = view(&source).unwrap();
    let rows = serde_json::to_value(&seen.accounts).unwrap();
    for (row, want) in rows.as_array().unwrap().iter().zip(expected["accounts"].as_array().unwrap()) {
        for (key, value) in want.as_object().unwrap() {
            assert_eq!(&row[key], value, "{} {key}", want["id"]);
        }
    }
    assert_eq!(seen.purchase_default.as_deref(), expected["purchaseDefault"].as_str());
    assert_eq!(serde_json::to_value(card_payment_preview(&source, "visa", None, Some("2026-12")).unwrap().sources).unwrap(), expected["cardSources"]["visa"]);

    // The phones' fresh start, from the full record.
    let next = crate::fresh_start::create(&source, "Fresh", "2026-12-17").unwrap();
    // The desktop's: the window's copy has already dropped the source data.
    let mut window = source.clone();
    for a in &mut window.accounts { a.extra.remove("source"); }
    let prepared = crate::fresh_start::prepare(window, &source).unwrap();
    for b in [&next, &prepared] {
        let card = account(b, "trackedCard");
        let want = &expected["afterFreshStart"]["trackedCard"];
        assert!(!card.extra.contains_key("source"));
        assert_eq!(card.extra["accountType"], want["accountType"]);
        assert_eq!(serde_json::to_value(card.kind).unwrap(), want["kind"]);
        assert_eq!(card.on_budget(), want["onBudget"].as_bool().unwrap());
        assert_eq!(loan_capable(b, card, card.opening_balance), want["loanCapable"].as_bool().unwrap());
        assert!(loan_capable(b, account(b, "mortgage"), -15_000_000));
        assert!(!has_terms(b, "trackedCard"), "no loan details are made");
        // Every other account's membership is as it was.
        for a in &source.accounts {
            let after = account(b, &a.id);
            assert_eq!((after.kind, after.on_budget(), after.in_net_worth(), after.archived), (a.kind, a.on_budget(), a.in_net_worth(), a.archived), "{}", a.id);
        }
    }
    // Without the preserved type, the capitalized balance alone would have read as a debt.
    let mut stripped = account(&next, "trackedCard").clone();
    stripped.extra.remove("accountType");
    assert_eq!(account_type(&stripped, -40_000), "otherDebt");
}

#[test]
fn a_fresh_start_keeps_an_explicit_type_and_leaves_an_account_without_evidence_alone() {
    let mut source = budget("x20");
    // A type chosen in the app wins over what the import said.
    source.accounts[1].extra.insert("accountType".into(), json!("otherDebt"));
    // A tracking account with nothing but a negative balance.
    source.accounts.push(serde_json::from_value(json!({"id": "iou", "name": "IOU", "kind": "tracking", "openingBalance": -500, "archived": false})).unwrap());
    // YNAB's otherLiability.
    source.accounts.push(serde_json::from_value(json!({"id": "other", "name": "Other", "kind": "tracking", "openingBalance": -900, "archived": false,
        "source": {"type": "otherLiability"}})).unwrap());
    let next = crate::fresh_start::create(&source, "Fresh", "2026-12-17").unwrap();
    assert_eq!(account(&next, "trackedCard").extra["accountType"], "otherDebt");
    assert!(!account(&next, "iou").extra.contains_key("accountType"));
    assert_eq!(account(&next, "other").extra["accountType"], "otherDebt");
    assert!(next.extra.get("loans").is_none());
}

fn created(type_: &str, balance: i64, mode: Option<BalanceMode>) -> Result<Budget, String> {
    create(Budget::default(), NewAccount {
        on_budget: false,
        id: "new".into(), name: "New".into(), account_type: type_.into(), balance, balance_mode: mode,
        note: None, net_worth: None, credit_limit: None, payment_category_id: Some("pay-new".into()),
    })
}

#[test]
fn c02_opening_balances_follow_the_mode_on_every_route() {
    for case in fixture()["c02"].as_array().unwrap() {
        let type_ = case["type"].as_str().unwrap();
        let balance = case["balance"].as_i64().unwrap();
        let mode: Option<BalanceMode> = serde_json::from_value(case["mode"].clone()).unwrap();
        let want = case["expected"].as_i64().unwrap();
        let got = match case["route"].as_str().unwrap() {
            "create" => account(&created(type_, balance, mode).unwrap(), "new").opening_balance,
            "setup" => {
                let mut row = json!({"name": "New", "type": type_, "balance": balance});
                if let Some(mode) = mode { row["balanceMode"] = json!(mode); }
                let answers: crate::setup::Answers = serde_json::from_value(json!({"currency": "SAR", "accounts": [row]})).unwrap();
                crate::setup::build(&answers).unwrap().accounts[0].opening_balance
            }
            route => panic!("{route}"),
        };
        assert_eq!(got, want, "{case}");
    }
    // A new card owing 300 is a -300 balance once: the account and its payment category in one change.
    let b = created("creditCard", 30_000, Some(BalanceMode::Owed)).unwrap();
    assert_eq!((b.accounts.len(), b.categories.len()), (1, 1));
    assert_eq!(b.categories[0].payment_account(), Some("new"));
    assert_eq!((b.categories[0].id.as_str(), b.categories[0].name.as_str(), b.categories[0].group.as_str()), ("pay-new", "New", CARD_PAYMENTS));
    assert_eq!(account(&b, "new").extra["onBudget"], true);
    // Too large to hold, or with no size at all, is refused rather than wrapped.
    for mode in [Some(BalanceMode::Owed), Some(BalanceMode::Positive)] {
        assert!(created("creditCard", i64::MIN, mode).is_err());
    }
    assert!(signed_opening(i64::MIN, None, true).is_err());
    assert!(created("somethingElse", 0, None).is_err());
    assert!(created("creditCard", 100, Some(BalanceMode::Owed)).and_then(|b| create(b, NewAccount {
        on_budget: false,
        id: "new".into(), name: "Again".into(), account_type: "checking".into(), balance: 0, balance_mode: None,
        note: None, net_worth: None, credit_limit: None, payment_category_id: None,
    })).is_err(), "an id in use");
}

#[test]
fn c02_signed_edits_and_imported_credit_are_never_flipped() {
    let mut b = budget("c01");
    // An overpaid card imported with a real credit.
    b.accounts[0].opening_balance = 2_500;
    let before = b.clone();
    // Renaming it leaves its balance alone.
    let renamed = update(b.clone(), AccountUpdate { id: "card".into(), name: Some("Card".into()), ..Default::default() }).unwrap();
    assert_eq!(account(&renamed, "card").opening_balance, 2_500);
    // A signed balance edit is kept as given, either way.
    for opening in [-30_000, 30_000, 0] {
        let edited = update(b.clone(), AccountUpdate { id: "card".into(), opening_balance: Some(opening), ..Default::default() }).unwrap();
        assert_eq!(account(&edited, "card").opening_balance, opening);
    }
    assert_eq!(b, before);
}

/// Checking explicitly out of the budget, savings in it, and 300 set aside for the card.
fn c03() -> Budget {
    let mut b = budget("x20");
    b.accounts.retain(|a| ["visa", "offChecking", "savings"].contains(&a.id.as_str()));
    // Checking first, so a picker that took the first cash account would take it.
    b.accounts.sort_by_key(|a| match a.id.as_str() { "offChecking" => 0, "savings" => 1, _ => 2 });
    b.accounts.iter_mut().find(|a| a.id == "visa").unwrap().opening_balance = -30_000;
    b.assignments.push(Assignment { extra: Map::new(), month: "2026-12".into(), category_id: "pay-visa".into(), amount: 30_000 });
    domain::validate(&b).unwrap();
    b
}
fn pay(from: &str, amount: i64) -> CardPayment {
    CardPayment { id: "pay-1".into(), card_id: "visa".into(), from_id: from.into(), amount, date: "2026-12-17".into(),
        memo: String::new(), status: None, through: None, choice: None, revision: None }
}

#[test]
fn c03_a_card_is_paid_only_from_open_budget_cash_and_the_payment_is_not_income() {
    let b = c03();
    let preview = card_payment_preview(&b, "visa", None, Some("2026-12")).unwrap();
    assert!(preview.card_eligible);
    assert_eq!(preview.sources, ["savings"]);
    assert_eq!(preview.default_source.as_deref(), Some("savings"));
    assert_eq!((preview.owed, preview.aside), (30_000, Some(30_000)));

    // The off-budget account is refused before anything changes, never swapped for savings.
    let refused = card_payment(b.clone(), pay("offChecking", 30_000)).unwrap_err();
    assert!(refused.contains("Joint checking"), "{refused}");
    assert!(card_payment(b.clone(), pay("savings", 0)).is_err());
    assert!(card_payment(b.clone(), pay("visa", 100)).is_err(), "a card can't pay itself");
    let mut bad_date = pay("savings", 100);
    bad_date.date = "2026-13-01".into();
    assert!(card_payment(b.clone(), bad_date).is_err());

    let before = calculate(&b, "2026-12").unwrap();
    let paid = card_payment(b.clone(), pay("savings", 30_000)).unwrap();
    let after = calculate(&paid, "2026-12").unwrap();
    let t = paid.transactions.iter().find(|t| t.id == "pay-1").unwrap();
    assert!(t.splits.is_empty(), "no spending or income line");
    assert_eq!((t.account_id.as_str(), t.transfer_account_id.as_deref(), t.amount), ("savings", Some("visa"), -30_000));
    assert_eq!((t.status, t.transfer_status), (Cleared::Uncleared, Some(Cleared::Uncleared)));
    assert_eq!(t.extra["approved"], true);
    assert!(t.created_at().is_some());
    assert_eq!(after.income, before.income, "zero income");
    let available = |s: &domain::Summary| s.categories.iter().find(|c| c.id == "pay-visa").unwrap().available;
    assert_eq!(available(&before) - available(&after), 30_000, "300 of the reserve is used");
    assert_eq!(after.ready_to_assign, before.ready_to_assign);
    let balance = |s: &domain::Summary, id: &str| s.accounts.iter().find(|a| a.id == id).unwrap().balance;
    assert_eq!((balance(&after, "visa"), balance(&after, "savings")), (0, 170_000));

    // The status the form set is kept on the paying side.
    let mut cleared = pay("savings", 100);
    cleared.status = Some(Cleared::Cleared);
    let saved = card_payment(b.clone(), cleared).unwrap();
    assert_eq!(saved.transactions.last().unwrap().status, Cleared::Cleared);

    // Dated ahead with `through`, it waits as a scheduled payment.
    let mut ahead = pay("savings", 100);
    ahead.date = "2027-01-05".into();
    ahead.through = Some("2026-12-17".into());
    let scheduled = card_payment(b.clone(), ahead.clone()).unwrap();
    assert!(scheduled.transactions.iter().all(|t| t.id != "pay-1"));
    assert_eq!(crate::schedules::read(&scheduled).unwrap().len(), 1);
    // Sent again (a retry), it's still one payment.
    let again = card_payment(scheduled.clone(), ahead).unwrap();
    assert_eq!(again, scheduled);
}

#[test]
fn c03_a_stale_choice_fails_before_any_change() {
    let b = c03();
    let shown = card_payment_preview(&b, "visa", Some("savings"), Some("2026-12")).unwrap();
    let mut bound = pay("savings", 100);
    bound.revision = Some(shown.revision.clone());
    assert!(card_payment(b.clone(), bound.clone()).is_ok());
    // Savings was taken out of the budget on another device meanwhile.
    let mut moved = b.clone();
    moved.accounts.iter_mut().find(|a| a.id == "savings").unwrap().extra.insert("onBudget".into(), json!(false));
    assert!(card_payment(moved.clone(), pay("savings", 100)).is_err());
    assert!(card_payment(moved, bound.clone()).is_err());
    // Its name changed: the same choice, but not what was shown.
    let mut renamed = b.clone();
    renamed.accounts.iter_mut().find(|a| a.id == "savings").unwrap().name = "Rainy day".into();
    assert!(card_payment(renamed, bound).unwrap_err().starts_with("CONFLICT:"));
    // The only eligible account closed: nothing to pay from.
    let mut closed = b.clone();
    closed.accounts.iter_mut().find(|a| a.id == "savings").unwrap().archived = true;
    assert!(card_payment_preview(&closed, "visa", None, Some("2026-12")).unwrap().sources.is_empty());
    assert!(card_payment(closed, pay("savings", 100)).is_err());
    // A closed card, or one out of the budget, takes no payment here.
    let mut closed_card = b.clone();
    closed_card.accounts.iter_mut().find(|a| a.id == "visa").unwrap().archived = true;
    let preview = card_payment_preview(&closed_card, "visa", None, Some("2026-12")).unwrap();
    assert!(!preview.card_eligible && preview.sources.is_empty());
    assert!(card_payment(closed_card, pay("savings", 100)).is_err());
}

#[test]
fn c04_moves_stay_within_a_section_and_keep_other_slots() {
    for case in fixture()["c04"].as_array().unwrap() {
        let accounts = accounts_of(&case["accounts"]);
        let m = &case["move"];
        let expected: Option<Vec<String>> = m.get("expectedSection").map(|e| serde_json::from_value(e.clone()).unwrap());
        let got = move_within_section(&accounts, m["id"].as_str().unwrap(), m["neighbour"].as_str().unwrap(), m["after"].as_bool().unwrap(), expected.as_deref());
        assert_eq!(serde_json::to_value(&got).unwrap(), case["expected"], "{}", case["name"]);
    }
}

#[test]
fn b05_an_ordinary_purchase_starts_in_the_first_budget_account_cash_then_credit() {
    for case in fixture()["b05"].as_array().unwrap() {
        let b = bare(accounts_of(&case["accounts"]));
        let context: PurchaseContext = serde_json::from_value(case.get("context").cloned().unwrap_or(json!({}))).unwrap();
        assert_eq!(serde_json::to_value(purchase_account(&b, &context)).unwrap(), case["expected"], "{}", case["name"]);
    }
}

/// A budget with a Visa card limited to 5,000, its payment category, and an unrelated category
/// called Visa.
fn visa() -> Budget {
    let mut b = budget("x20");
    let card = b.accounts.iter_mut().find(|a| a.id == "visa").unwrap();
    card.extra.insert("creditLimit".into(), json!(500_000));
    card.extra.insert("bankNickname".into(), json!("kept"));
    b.categories.push(Category { extra: Map::new(), id: "visa-perks".into(), name: "Visa".into(), group: "Wants".into(), target: 0 });
    domain::validate(&b).unwrap();
    b
}

#[test]
fn c05_renaming_a_card_and_removing_its_limit_is_one_change_by_id() {
    let before = visa();
    let change: AccountUpdate = serde_json::from_value(json!({"id": "visa", "name": " Travel ", "creditLimit": null})).unwrap();
    let impact = update_impact(&before, &change).unwrap();
    assert_eq!(impact.payment_category, Some(("pay-visa".to_owned(), "Travel".to_owned())));
    let after = update(before.clone(), change).unwrap();
    let card = account(&after, "visa");
    assert_eq!(card.name, "Travel");
    assert!(!card.extra.contains_key("creditLimit"));
    assert_eq!(card.extra["bankNickname"], "kept", "keys this edit doesn't name stay");
    assert_eq!((card.kind, card.on_budget()), (AccountKind::Credit, true));
    let names: Vec<(&str, &str)> = after.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
    assert_eq!(names, [("pay-visa", "Travel"), ("visa-perks", "Visa")], "the same-named category isn't renamed");
    // One change: its inverse takes back the limit and both names together.
    let inverse = Patch::diff(&after, &before);
    let mut undone = after.clone();
    inverse.apply(&mut undone);
    assert_eq!(undone, before);
    assert_eq!(Patch::diff(&before, &after).categories.unwrap().upsert.len(), 1);

    // An edit that keeps the name keeps a payment category renamed on its own.
    let mut labelled = before.clone();
    labelled.categories.iter_mut().find(|c| c.id == "pay-visa").unwrap().name = "Visa bill".into();
    let kept = update(labelled, serde_json::from_value(json!({"id": "visa", "name": "Visa", "creditLimit": 600000})).unwrap()).unwrap();
    assert_eq!(kept.categories.iter().find(|c| c.id == "pay-visa").unwrap().name, "Visa bill");
    assert_eq!(account(&kept, "visa").extra["creditLimit"], 600_000);
    // Left out, the limit stays.
    let untouched = update(before.clone(), serde_json::from_value(json!({"id": "visa", "note": "Travel card"})).unwrap()).unwrap();
    assert_eq!(account(&untouched, "visa").extra["creditLimit"], 500_000);
    assert!(update(before.clone(), serde_json::from_value(json!({"id": "visa", "creditLimit": 0})).unwrap()).is_err());
    assert!(serde_json::from_value::<AccountUpdate>(json!({"id": "visa", "kind": "cash"})).is_err(), "kind isn't editable");
}

#[test]
fn c05_close_reopen_and_type_changes_stay_within_the_kind() {
    let b = visa();
    let closed = update(b.clone(), AccountUpdate { id: "visa".into(), archived: Some(true), ..Default::default() }).unwrap();
    assert!(account(&closed, "visa").archived);
    assert_eq!(section(account(&closed, "visa")), Section::Closed);
    let reopened = update(closed, AccountUpdate { id: "visa".into(), archived: Some(false), ..Default::default() }).unwrap();
    assert_eq!(reopened, b, "reopening puts it back as it was");
    // Another type of the same kind; never another kind.
    let retyped = update(b.clone(), AccountUpdate { id: "visa".into(), account_type: Some("lineOfCredit".into()), ..Default::default() }).unwrap();
    assert_eq!((account(&retyped, "visa").extra["accountType"].as_str(), account(&retyped, "visa").kind), (Some("lineOfCredit"), AccountKind::Credit));
    let refused = update(b.clone(), AccountUpdate { id: "visa".into(), account_type: Some("checking".into()), ..Default::default() }).unwrap_err();
    assert!(refused.contains("Visa"), "{refused}");
    assert!(update(b.clone(), AccountUpdate { id: "missing".into(), ..Default::default() }).is_err());
    // A card with no payment category gets one when it's edited, as the desktop's form did.
    let mut orphan = b.clone();
    orphan.categories.retain(|c| c.id != "pay-visa");
    let mended = update(orphan, AccountUpdate { id: "visa".into(), note: Some(String::new()), ..Default::default() }).unwrap();
    assert_eq!(mended.categories.iter().filter(|c| c.payment_account() == Some("visa")).count(), 1);
    // Only a tracking account can be left out of net worth.
    let counted = update(b.clone(), AccountUpdate { id: "visa".into(), net_worth: Some(false), ..Default::default() }).unwrap();
    assert!(account(&counted, "visa").in_net_worth());
}

#[test]
fn c06_only_a_real_tracked_debt_offers_new_loan_details() {
    let b = budget("x20");
    let balances = balances(&b).unwrap();
    let capable = |b: &Budget, id: &str| loan_capable(b, account(b, id), balances[id]);
    assert!(!capable(&b, "trackedCard"), "an imported tracking card");
    assert!(capable(&b, "mortgage"));
    assert!(!capable(&b, "visa") && !capable(&b, "savings"));
    // An exceptional terms record stays reachable.
    let mut with_terms = b.clone();
    with_terms.extra.insert("loans".into(), json!([{"accountId": "trackedCard", "categoryId": "", "annualRateBasisPoints": 2400, "monthlyPayment": 5000, "monthlyFees": 0}]));
    assert!(capable(&with_terms, "trackedCard"));
    // After a fresh start, the same.
    let next = crate::fresh_start::create(&b, "Fresh", "2026-12-17").unwrap();
    assert!(!loan_capable(&next, account(&next, "trackedCard"), -40_000));
    assert!(loan_capable(&next, account(&next, "mortgage"), -15_000_000));
    // A tracking type change rechecks it, and the kind, membership and net worth setting stay.
    let change = AccountUpdate { id: "trackedCard".into(), account_type: Some("personalLoan".into()), ..Default::default() };
    let impact = update_impact(&next, &change).unwrap();
    assert!(!impact.loan_capable_before && impact.loan_capable_after);
    let retyped = update(next.clone(), change).unwrap();
    let card = account(&retyped, "trackedCard");
    assert_eq!((card.kind, card.on_budget(), card.in_net_worth()), (AccountKind::Tracking, false, true));
    assert!(loan_capable(&retyped, card, -40_000));
    assert_eq!(retyped.categories, next.categories, "no payment category for a tracking account");
    let back = update(retyped, AccountUpdate { id: "trackedCard".into(), account_type: Some("vehicle".into()), ..Default::default() }).unwrap();
    assert!(!loan_capable(&back, account(&back, "trackedCard"), -40_000));
    // Sending back the imported card type it already has is no change.
    assert!(update(next.clone(), AccountUpdate { id: "trackedCard".into(), account_type: Some("creditCard".into()), name: Some("Store".into()), ..Default::default() }).is_ok());
}

#[test]
fn the_engine_methods_reach_these_operations() {
    use crate::commands::{apply, read};
    let b = c03();
    let viewed = serde_json::to_value(crate::accounts::view(&b).unwrap()).unwrap();
    assert_eq!(viewed["purchaseDefault"], "savings");
    assert_eq!(viewed["sections"][0]["section"], "cash");
    let preview = read(&b, "cardPaymentPreview", &json!({"cardId": "visa", "fromId": "savings", "month": "2026-12"})).unwrap();
    assert_eq!(preview["sources"], json!(["savings"]));
    let paid = apply(b.clone(), "cardPayment", &json!({"id": "p", "cardId": "visa", "fromId": "savings", "amount": 100, "date": "2026-12-17", "revision": preview["revision"]})).unwrap();
    assert_eq!(paid.budget.transactions.len(), 1);
    assert!(apply(b.clone(), "cardPayment", &json!({"id": "p", "cardId": "visa", "fromId": "offChecking", "amount": 100, "date": "2026-12-17"})).is_err());
    let made = apply(b.clone(), "accountCreate", &json!({"id": "amex", "name": "Amex", "accountType": "creditCard", "balance": 30000, "balanceMode": "owed"})).unwrap();
    assert_eq!(account(&made.budget, "amex").opening_balance, -30_000);
    let edited = apply(made.budget, "accountUpdate", &json!({"id": "amex", "name": "Travel"})).unwrap();
    assert!(edited.budget.categories.iter().any(|c| c.payment_account() == Some("amex") && c.name == "Travel"));
    let context = serde_json::from_value(json!({"scope": "offChecking"})).unwrap();
    assert_eq!(purchase_account(&b, &context).as_deref(), Some("offChecking"));
    assert_eq!(read(&b, "accountUpdatePreview", &json!({"id": "visa", "name": "Travel"})).unwrap()["paymentCategory"], json!(["pay-visa", "Travel"]));
}

#[test]
fn account_view_read_matches_the_fixture() {
    use crate::commands::read;
    for case in ["c01", "x20"] {
        let b = budget(case);
        assert_eq!(read(&b, "accountView", &json!({})).unwrap(), serde_json::to_value(view(&b).unwrap()).unwrap(), "{case}");
    }
}

#[test]
fn view_types_table_has_18_types_with_kind_liability_and_loan() {
    let types = serde_json::to_value(view(&budget("c01")).unwrap().types).unwrap();
    let rows = types.as_array().unwrap();
    assert_eq!(rows.len(), 18);
    let row = |t: &str| rows.iter().find(|r| r["type"] == t).unwrap_or_else(|| panic!("no {t}")).clone();
    assert_eq!(row("checking"), json!({"type": "checking", "kind": "cash", "liability": false, "loan": false}));
    assert_eq!(row("creditCard"), json!({"type": "creditCard", "kind": "credit", "liability": true, "loan": false}));
    assert_eq!(row("mortgage"), json!({"type": "mortgage", "kind": "tracking", "liability": true, "loan": true}));
    assert_eq!(row("termDeposit"), json!({"type": "termDeposit", "kind": "tracking", "liability": false, "loan": false}));
    assert_eq!(row("vehicle"), json!({"type": "vehicle", "kind": "tracking", "liability": false, "loan": false}));
    let loans: Vec<&str> = rows.iter().filter(|r| r["loan"] == true).map(|r| r["type"].as_str().unwrap()).collect();
    assert_eq!(loans, ["mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt"]);
}

#[test]
fn editing_type_falls_back_to_the_kind_guess_when_the_imported_type_is_another_kind() {
    let b = budget("x20");
    let seen = view(&b).unwrap();
    let row = |id: &str| seen.accounts.iter().find(|a| a.id == id).unwrap();
    // A tracked card imported as a credit card is named one, but its form opens on a tracking type.
    assert_eq!((row("trackedCard").account_type, row("trackedCard").editing_type), ("creditCard", "otherDebt"));
    let mut paid_off = b.clone();
    paid_off.accounts.iter_mut().find(|a| a.id == "trackedCard").unwrap().opening_balance = 10_000;
    assert_eq!(editing_type(account(&paid_off, "trackedCard"), 10_000), "otherAsset");
    // A type of the account's own kind opens as it is.
    assert_eq!((row("mortgage").editing_type, row("visa").editing_type, row("savings").editing_type), ("mortgage", "creditCard", "savings"));
    let mut with_terms = b.clone();
    with_terms.extra.insert("loans".into(), json!([{"accountId": "mortgage", "categoryId": "", "annualRateBasisPoints": 400, "monthlyPayment": 90000, "monthlyFees": 0}]));
    let terms = view(&with_terms).unwrap();
    assert!(terms.accounts.iter().find(|a| a.id == "mortgage").unwrap().has_terms);
    assert!(!terms.accounts.iter().find(|a| a.id == "visa").unwrap().has_terms);
}

#[test]
fn purchase_context_in_the_read_picks_existing_then_draft_scope_previous() {
    use crate::commands::read;
    let b = c03();
    let default = |p: Value| read(&b, "accountView", &p).unwrap()["purchaseDefault"].clone();
    assert_eq!(default(json!({})), "savings");
    assert_eq!(default(json!({"purchase": {"previous": "offChecking"}})), "offChecking");
    assert_eq!(default(json!({"purchase": {"scope": "offChecking", "previous": "savings"}})), "offChecking");
    assert_eq!(default(json!({"purchase": {"draft": "visa", "scope": "offChecking"}})), "visa");
    assert_eq!(default(json!({"purchase": {"existing": "offChecking", "draft": "visa"}})), "offChecking");
    // One that doesn't exist gives way to the next.
    assert_eq!(default(json!({"purchase": {"draft": "gone", "previous": "offChecking"}})), "offChecking");
}

/// Cash: checking, savings; Credit: card; Tracking: house; in that saved order, interleaved.
fn ordered() -> Budget {
    bare(accounts_of(&json!([
        {"id": "checking", "kind": "cash", "archived": false},
        {"id": "card", "kind": "credit", "archived": false},
        {"id": "savings", "kind": "cash", "archived": false},
        {"id": "house", "kind": "tracking", "archived": false},
        {"id": "wallet", "kind": "cash", "archived": false}
    ])))
}

fn ids(b: &Budget) -> Vec<&str> {
    b.accounts.iter().map(|a| a.id.as_str()).collect()
}

#[test]
fn move_account_action_reorders_only_its_section() {
    let mut b = ordered();
    move_account(&mut b, &json!({"type": "moveAccount", "id": "wallet", "neighbour": "checking", "after": false,
        "shown": ["checking", "savings", "wallet"]})).unwrap();
    assert_eq!(ids(&b), ["wallet", "card", "checking", "house", "savings"]);
    // Through the workflow, with the accounts kept whole.
    let mut sample = crate::test_support::sample();
    sample.accounts.push(Account { extra: Map::new(), id: "savings".into(), name: "Savings".into(), kind: AccountKind::Cash, opening_balance: 5, archived: false });
    let moved = crate::workflows::apply(sample.clone(), &json!({"type": "moveAccount", "id": "savings", "neighbour": "cash", "after": false})).unwrap();
    assert_eq!(ids(&moved), ["savings", "card", "cash"]);
    assert_eq!(moved.accounts.iter().find(|a| a.id == "savings").unwrap(), sample.accounts.last().unwrap());
}

#[test]
fn move_account_with_a_stale_shown_order_changes_nothing() {
    let before = ordered();
    let mut b = before.clone();
    move_account(&mut b, &json!({"id": "wallet", "neighbour": "checking", "after": false, "shown": ["savings", "checking", "wallet"]})).unwrap();
    assert_eq!(b, before);
    // Nor does a move that leaves it where it is, or one of an account gone meanwhile.
    move_account(&mut b, &json!({"id": "savings", "neighbour": "checking", "after": true})).unwrap();
    move_account(&mut b, &json!({"id": "gone", "neighbour": "checking", "after": true})).unwrap();
    assert_eq!(b, before);
    // Unchanged, it is no edit: nothing to save or undo.
    let sample = crate::test_support::sample();
    let unchanged = crate::workflows::apply(sample.clone(), &json!({"type": "moveAccount", "id": "cash", "neighbour": "card", "after": true})).unwrap();
    assert!(Patch::diff(&sample, &unchanged).is_empty());
}

#[test]
fn move_account_across_sections_changes_nothing() {
    let before = ordered();
    let mut b = before.clone();
    move_account(&mut b, &json!({"id": "card", "neighbour": "checking", "after": false})).unwrap();
    move_account(&mut b, &json!({"id": "house", "neighbour": "wallet", "after": true})).unwrap();
    assert_eq!(b, before);
    assert!(move_account(&mut b, &json!({"neighbour": "checking"})).is_err(), "an account to move is needed");
}

#[test]
fn account_update_balance_mode_owed_negates() {
    let b = visa();
    let owed = |entered: i64, mode: Value| {
        let change: AccountUpdate = serde_json::from_value(json!({"id": "visa", "openingBalance": entered, "balanceMode": mode})).unwrap();
        account(&update(b.clone(), change).unwrap(), "visa").opening_balance
    };
    assert_eq!((owed(30_000, json!("owed")), owed(-30_000, json!("owed"))), (-30_000, -30_000));
    assert_eq!((owed(-500, json!("positive")), owed(-500, json!("signed")), owed(-500, Value::Null)), (500, -500, -500));
    let commanded = crate::commands::apply(b.clone(), "accountUpdate", &json!({"id": "visa", "openingBalance": 12_345, "balanceMode": "owed"})).unwrap();
    assert_eq!(account(&commanded.budget, "visa").opening_balance, -12_345);
    assert!(update(b, serde_json::from_value(json!({"id": "visa", "openingBalance": i64::MAX, "balanceMode": "signed"})).unwrap()).is_err());
}

#[test]
fn an_account_kept_out_of_the_budget_is_in_the_reports_tracking_group() {
    let accounts = accounts_of(&json!([
        {"id": "checking", "kind": "cash", "archived": false},
        {"id": "outside", "kind": "cash", "archived": false, "onBudget": false},
        {"id": "broker", "kind": "tracking", "archived": false},
        {"id": "old", "kind": "credit", "archived": true}
    ]));
    let groups: Vec<ReportGroup> = accounts.iter().map(report_group).collect();
    assert_eq!(groups, [ReportGroup::Budget, ReportGroup::Tracking, ReportGroup::Tracking, ReportGroup::Closed]);
    let seen = serde_json::to_value(view(&bare(accounts)).unwrap().accounts).unwrap();
    let wire: Vec<&str> = seen.as_array().unwrap().iter().map(|a| a["reportGroup"].as_str().unwrap()).collect();
    assert_eq!(wire, ["budget", "tracking", "tracking", "closed"]);
}
