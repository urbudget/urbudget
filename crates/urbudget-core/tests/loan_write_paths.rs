//! Review 3 fixes (Request 36). A3-3: a loan payment's match is checked against its cents on every
//! write path, not only by the typed loan writes. A3-4: a copy keeps no match, charge or occurrence.
//! `docs/plans/2026-12-17-implementation/reviews/area3-loans.md`. Synthetic data, money in hundredths.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use urbudget_core::commands::{self, Step};
use urbudget_core::domain::{Budget, Transaction};
use urbudget_core::loan_records::{self, IssueCode};
use urbudget_core::patch::Patch;
use urbudget_core::store::Store;
use urbudget_core::{import_sync, sync_merge, workflows, ynab};

/// What every path says when an edit changes a matched payment's cents and not its match.
const REFUSED: &str = "This loan payment is matched to its loan's plan, so its amount can't change on its own. Keep its amount, or delete it and record the payment again.";

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../shared/fixtures/loan-writes.json")).unwrap()
}

/// The shared loan fixture with January's 450.00 payment recorded and matched to the 2027-01-20
/// installment: transaction "jan", a cash-to-loan transfer with the match on its header.
fn matched() -> Budget {
    let b: Budget = serde_json::from_value(fixture()["budget"].clone()).unwrap();
    let b = commands::apply(b, "loanRecordPayment", &json!({"id": "jan", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20", "match": "2027-01-20"})).unwrap().budget;
    assert_eq!(loan_records::inspect(&b), vec![], "precondition: the budget reads");
    assert!(payment(&b).extra.contains_key("loanAllocations"), "precondition: the payment is matched");
    b
}

fn payment(b: &Budget) -> &Transaction {
    b.transactions.iter().find(|t| t.id == "jan").unwrap()
}

/// January's payment at 300.00 with its match left at 450.00: what a transaction editor sends.
fn cut(b: &Budget) -> Transaction {
    let mut t = payment(b).clone();
    t.amount = -30000;
    t.splits[0].amount = -30000;
    t
}

/// The budget with that edit made in place, as a whole-budget save or a patch would carry it.
fn cut_budget(b: &Budget) -> Budget {
    let mut after = b.clone();
    let edited = cut(b);
    *after.transactions.iter_mut().find(|t| t.id == "jan").unwrap() = edited;
    after
}

fn save_step(t: &Transaction) -> Step {
    serde_json::from_value(json!({"method": "saveTransaction", "params": {"transaction": t}})).unwrap()
}

#[test]
fn every_engine_path_refuses_new_cents_on_a_matched_payment() {
    let b = matched();
    // The phones' and the desktop's transaction saves.
    let error = commands::apply(b.clone(), "saveTransaction", &json!({"transaction": cut(&b)})).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "saveTransaction");
    let error = workflows::upsert_transaction(b.clone(), cut(&b)).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "the desktop register's upsert");
    // A patch, as a command and as an edit's step.
    let patch = Patch::diff(&b, &cut_budget(&b));
    let error = commands::apply(b.clone(), "applyPatch", &json!({"patch": patch})).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "applyPatch");
    let error = commands::apply_steps(b.clone(), vec![Step::Patch { patch: patch.clone() }]).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "a patch step");
    // A step after an ordinary one is still checked against the budget before it.
    let memo = { let mut t = payment(&b).clone(); t.memo = "January".into(); t };
    let error = commands::apply_steps(b.clone(), vec![save_step(&memo), Step::Patch { patch }]).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "a later step");

    // Edits that keep the money and its match together still save.
    let saved = commands::apply(b.clone(), "saveTransaction", &json!({"transaction": memo})).unwrap().budget;
    assert_eq!(payment(&saved).memo, "January");
    assert_eq!(loan_records::inspect(&saved), vec![]);
}

#[test]
fn every_store_save_refuses_it_and_keeps_what_was_saved() {
    let b = matched();
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let token = store.status().unwrap().token;
    let token = store.save(&b, &token).unwrap().token;
    store.load().unwrap();
    let unchanged = |store: &mut Store, what: &str| {
        let (saved, status) = store.saved().unwrap();
        assert_eq!(status.token, token, "{what}: nothing saved");
        assert_eq!(payment(&saved).amount, -45000, "{what}");
    };
    let bad = cut_budget(&b);
    // The phones: an edit's steps, a whole budget, a patch and a checked save.
    let error = store.edit_steps(&token, vec![save_step(&cut(&b))], "2027-01", Some("2027-01")).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "edit_steps");
    unchanged(&mut store, "edit_steps");
    let error = store.edit_whole(&token, bad.clone()).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "edit_whole");
    unchanged(&mut store, "edit_whole");
    let error = store.edit_patch(&token, Patch::diff(&b, &bad)).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "edit_patch");
    unchanged(&mut store, "edit_patch");
    let error = store.save_checked(&bad, &token).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "save_checked");
    unchanged(&mut store, "save_checked");
    // The desktop: an engine change to its draft is refused before the draft takes it.
    let error = store.change_draft(None, |_| Ok(bad.clone())).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "change_draft");
    assert!(!store.has_unsaved_draft(), "the draft is as it was");
    // A change made in the window alone is refused when it's committed, and stays in the draft
    // for the person to put right or undo.
    store.replace_draft(bad.clone()).unwrap();
    let error = store.commit(&token).err();
    assert_eq!(error.as_deref(), Some(REFUSED), "commit");
    assert!(store.has_unsaved_draft(), "the window's edit is kept, not lost");
    unchanged(&mut store, "commit");
}

#[test]
fn a_sync_merge_cannot_combine_one_sides_cents_with_the_others_match() {
    let base = matched();
    // Here the payment became 300.00 with its match (a valid change); there, the same 450.00
    // was rematched as extra principal (also valid). Together they'd credit 450.00 for 300.00.
    let mut local = base.clone();
    let mut changed = cut(&base);
    changed.extra.insert("loanAllocations".into(), json!([{"version": 1, "loanAccountId": "car", "kind": "installment",
        "dueDate": "2027-01-20", "amount": 30000}]));
    *local.transactions.iter_mut().find(|t| t.id == "jan").unwrap() = changed;
    assert_eq!(loan_records::inspect(&local), vec![], "precondition: here is valid");
    let mut remote = base.clone();
    remote.transactions.iter_mut().find(|t| t.id == "jan").unwrap().extra
        .insert("loanAllocations".into(), json!([{"version": 1, "loanAccountId": "car", "kind": "principalOnly", "amount": 45000}]));
    assert_eq!(loan_records::inspect(&remote), vec![], "precondition: there is valid");
    let merged = sync_merge::merge(Some(&base), &local, &remote, &sync_merge::Choices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["transaction/jan/amount"],
        "the money and its match are one choice");
    for (answer, amount) in [("local", -30000), ("cloud", -45000)] {
        let choices = BTreeMap::from([("transaction/jan/amount".to_string(), answer.to_string())]);
        let resolved = sync_merge::merge(Some(&base), &local, &remote, &choices).unwrap();
        assert!(resolved.conflicts.is_empty(), "{answer}");
        assert_eq!(payment(&resolved.budget).amount, amount, "{answer}");
        assert_eq!(loan_records::inspect(&resolved.budget), vec![], "{answer}: the result reads");
    }
}

/// A YNAB plan whose cash account paid 450.00 to an off-budget car loan; `amount` in milliunits.
fn ynab_export(amount: i64) -> Value {
    let row = |id: &str, account: &str, amount: i64, category: Value, transfer: Value, pair: Value, payee: &str| json!({
        "id": id, "account_id": account, "date": "2027-01-20", "amount": amount, "payee_id": payee, "memo": null, "cleared": "cleared",
        "approved": true, "flag_color": null, "category_id": category, "transfer_account_id": transfer, "transfer_transaction_id": pair, "deleted": false});
    json!({"data": {"server_knowledge": 1, "plan": {"id": "plan", "name": "Example", "currency_format": {"iso_code": "USD"}, "date_format": {"format": "YYYY-MM-DD"},
        "accounts": [
            {"id": "cash", "name": "Checking", "type": "checking", "on_budget": true, "closed": false, "deleted": false, "balance": 0, "cleared_balance": 0, "uncleared_balance": 0, "transfer_payee_id": "to-cash"},
            {"id": "car", "name": "Car loan", "type": "autoLoan", "on_budget": false, "closed": false, "deleted": false, "balance": 0, "cleared_balance": 0, "uncleared_balance": 0, "transfer_payee_id": "to-car"}],
        "category_groups": [{"id": "bills", "name": "Bills", "hidden": false, "deleted": false}],
        "categories": [{"id": "income", "name": "Inflow: Ready to Assign", "internal": true, "deleted": false},
            {"id": "auto", "name": "Auto", "category_group_id": "bills", "hidden": false, "deleted": false}],
        "payees": [{"id": "to-cash", "name": "Transfer : Checking", "transfer_account_id": "cash", "deleted": false},
            {"id": "to-car", "name": "Transfer : Car loan", "transfer_account_id": "car", "deleted": false},
            {"id": "work", "name": "Work", "deleted": false}],
        "transactions": [
            row("pay", "cash", -amount, json!("auto"), json!("car"), json!("pay-car"), "to-car"),
            row("pay-car", "car", amount, Value::Null, json!("cash"), json!("pay"), "to-cash"),
            row("salary", "cash", 50_000_000, json!("income"), Value::Null, Value::Null, "work")],
        "subtransactions": [], "scheduled_transactions": [], "scheduled_subtransactions": [],
        "months": [{"month": "2027-01-01", "note": null, "to_be_budgeted": 0, "deleted": false,
            "categories": [{"id": "auto", "name": "Auto", "budgeted": 0, "activity": -amount, "balance": -amount, "deleted": false}]}]}}})
}

#[test]
fn a_ynab_refresh_cannot_change_the_cents_of_a_payment_matched_here() {
    // Imported from YNAB, then matched to the loan here.
    let mut local = ynab::import_unverified(&ynab_export(450_000)).unwrap();
    let pay = local.transactions.iter().find(|t| t.transfer_account_id.as_deref() == Some("car")).unwrap().id.clone();
    local.extra.insert("loans".into(), json!([{"accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600,
        "monthlyPayment": 45000, "monthlyFees": 0, "rateHistory": []}]));
    let t = local.transactions.iter_mut().find(|t| t.id == pay).unwrap();
    assert_eq!(t.amount, -45000, "precondition: the import's cents");
    t.extra.insert("loanAllocations".into(), json!([{"version": 1, "loanAccountId": "car", "kind": "installment",
        "dueDate": "2027-01-20", "amount": 45000}]));
    assert_eq!(loan_records::inspect(&local), vec![], "precondition: the match reads");
    // YNAB then says 300.00. The merge alone takes YNAB's cents and keeps the match here...
    let remote = ynab::import_unverified(&ynab_export(300_000)).unwrap();
    let (merged, conflicts) = import_sync::merge_review(&local, remote, BTreeMap::new()).unwrap();
    assert!(conflicts.is_empty(), "{:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>());
    let issues: Vec<IssueCode> = loan_records::inspect(&merged).into_iter().map(|i| i.code).collect();
    assert_eq!(issues, [IssueCode::AllocationSum], "the combination the refresh would have saved");
    // ...so the refresh checks it as any write is checked before it saves (`ynab_capture`).
    assert_eq!(loan_records::validate_write(Some(&local), &merged).err().as_deref(), Some(REFUSED));
}

#[test]
fn a_copy_of_a_loan_charge_or_a_scheduled_entry_keeps_no_match() {
    let b = matched();
    let charge = b.transactions.iter()
        .find(|t| t.extra.get("loanCharge").is_some_and(|c| c["source"] == "generated"))
        .expect("precondition: January's interest is a generated charge")
        .id.clone();
    let mut occurrence = payment(&b).clone();
    occurrence.id = "posted".into();
    occurrence.extra.remove("loanAllocations");
    occurrence.extra.insert("scheduleId".into(), json!("car-transfer"));
    occurrence.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    let mut b = b;
    b.transactions.push(occurrence);
    let copied = workflows::apply(b.clone(), &json!({"type": "bulk", "ids": [charge, "posted", "jan"], "operation": "duplicate"})).unwrap();
    let copies: Vec<&Transaction> = copied.transactions.iter().filter(|t| t.id.starts_with("copy-")).collect();
    assert_eq!(copies.len(), 3);
    for copy in copies {
        for key in ["loanAllocations", "loanCharge", "loanInterest", "scheduleId", "scheduledDate"] {
            assert!(!copy.extra.contains_key(key), "{}: {key} copied", copy.id);
        }
    }
    assert_eq!(loan_records::inspect(&copied), vec![], "the copies are ordinary entries");
}
