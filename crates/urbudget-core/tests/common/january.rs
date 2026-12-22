//! A one-account budget in January 2027 and the small edits the merge and forecast tests make to
//! it: a checking account, one Food category, rows, assignments and a card.
#![allow(dead_code)]
use serde_json::{json, Value};
use urbudget_core::domain::{self, Budget};
use urbudget_core::engine;

pub const M: &str = "2027-01";
pub fn cash() -> Budget {
    serde_json::from_value(json!({"schemaVersion":3,"name":"Audit","currency":"USD","calculationAsOfMonth":M,
"accounts":[{"id":"cash","kind":"cash","name":"Checking","openingBalance":100000,"archived":false}],
"categories":[{"id":"food","name":"Food","group":"Everyday","target":0}],"transactions":[],"assignments":[]})).unwrap()
}
pub fn row(b: &mut Budget, id: &str, date: &str, n: i64) {
    let split = if n < 0 {
        json!({"categoryId":"food","amount":n})
    } else {
        json!({"categoryId":null,"unassigned":true,"amount":n})
    };
    b.transactions.push(serde_json::from_value(json!({"id":id,"accountId":"cash","payee":"Test","memo":"","date":date,"amount":n,"splits":[split],"status":"cleared"})).unwrap());
}
pub fn assign(b: &mut Budget, n: i64) {
    b.assignments
        .push(serde_json::from_value(json!({"categoryId":"food","amount":n,"month":M})).unwrap());
}
pub fn edit_income(b: &mut Budget, i: usize, n: i64) {
    b.transactions[i].amount = n;
    b.transactions[i].splits[0].amount = n;
}
pub fn ready(b: &Budget) -> i64 {
    domain::validate(b).unwrap();
    engine::calculate_at(b, M, M).unwrap().ready_to_assign
}
pub fn card(b: &mut Budget) {
    b.accounts.push(serde_json::from_value(json!({"id":"card","kind":"credit","name":"Credit","openingBalance":-1000,"archived":false})).unwrap());
    b.categories.push(
        serde_json::from_value(
            json!({"id":"pay","group":"Cards","name":"Pay","target":0,"paymentAccountId":"card"}),
        )
        .unwrap(),
    );
}
pub fn when(b: &mut Budget, month: &str) {
    b.extra.insert("calculationAsOfMonth".into(), json!(month));
}
pub fn cat(b: &mut Budget, id: &str, target: i64) {
    b.categories.push(
        serde_json::from_value(
            json!({"id":id,"name":id,"group":"Everyday","target":target,"goal":{"goal_type":"MF"}}),
        )
        .unwrap(),
    );
}
pub fn loan() -> Budget {
    let raw = include_str!("../../../../shared/fixtures/loan-writes.json");
    let data: Value = serde_json::from_str(&raw).unwrap();
    let mut b: Budget = serde_json::from_value(data["budget"].clone()).unwrap();
    urbudget_core::format::raise_to_floor(&mut b, 2);
    b
}
