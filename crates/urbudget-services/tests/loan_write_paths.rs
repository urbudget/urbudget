//! Review 3, A3-3 (Request 36): every app's save (`edit_budget`) refuses an edit that changes a
//! matched loan payment's cents without its match, and nothing is saved. Synthetic data, money in
//! hundredths.
use serde_json::{json, Value};
use urbudget_core::domain::Budget;
use urbudget_core::patch::Patch;
use urbudget_services::runtime::Runtime;

const REFUSED: &str = "This loan payment is matched to its loan's plan, so its amount can't change on its own. Keep its amount, or delete it and record the payment again.";

fn fixture() -> Budget {
    let f: Value = serde_json::from_str(include_str!("../../../shared/fixtures/loan-writes.json")).unwrap();
    serde_json::from_value(f["budget"].clone()).unwrap()
}

fn edit(steps: Value, token: &Value) -> Value {
    json!({"steps": steps, "expectedToken": token, "month": "2027-01", "asOfMonth": "2027-01"})
}

#[test]
fn the_phones_saves_refuse_new_cents_on_a_matched_payment() {
    let folder = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(folder.path()).unwrap();
    runtime.call("save_budget", json!({"budget": fixture(), "expectedToken": ""})).unwrap();
    let token = runtime.call("load_budget", json!({})).unwrap()["token"].clone();
    // The loan screen records January's 450.00 payment, matched to its installment.
    let record = json!([{"method": "loanRecordPayment", "params": {"id": "jan", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20", "match": "2027-01-20"}}]);
    runtime.call("edit_budget", edit(record, &token)).unwrap();
    let loaded = runtime.call("load_budget", json!({})).unwrap();
    let (token, before): (Value, Budget) = (loaded["token"].clone(), serde_json::from_value(loaded["budget"].clone()).unwrap());
    let jan = before.transactions.iter().find(|t| t.id == "jan").unwrap().clone();
    assert!(jan.extra.contains_key("loanAllocations"), "precondition: the payment is matched");
    let mut cut = jan.clone();
    cut.amount = -30000;
    cut.splits[0].amount = -30000;
    let mut after = before.clone();
    *after.transactions.iter_mut().find(|t| t.id == "jan").unwrap() = cut.clone();

    // The transaction editors (`saveTransaction` in an edit) and a patch step.
    let steps = json!([{"method": "saveTransaction", "params": {"transaction": cut, "through": "2027-01-20"}}]);
    assert_eq!(runtime.call("edit_budget", edit(steps, &token)).err().as_deref(), Some(REFUSED), "edit_budget");
    let patch = Patch::diff(&before, &after);
    assert_eq!(runtime.call("edit_budget", edit(json!([{"patch": patch}]), &token)).err().as_deref(), Some(REFUSED), "a patch step");

    // Nothing was saved, and the history has nothing new to undo.
    let (saved, status) = runtime.db.store().unwrap().saved().unwrap();
    assert_eq!(json!(status.token), token);
    assert_eq!(saved.transactions.iter().find(|t| t.id == "jan").unwrap().amount, -45000);
    runtime.call("undo_budget", json!({"expectedToken": token, "month": "2027-01"})).unwrap();
    let undone = runtime.db.store().unwrap().saved().unwrap().0;
    assert!(undone.transactions.iter().all(|t| t.id != "jan"), "Undo takes back the payment itself, the last saved change");
}
