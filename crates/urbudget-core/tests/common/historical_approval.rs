//! Only the historical two-snapshot merger consumes these preview receipts.
//! Model its input here so current clients never persist the preview.
use serde_json::json;
use urbudget_core::{domain::Budget, quick_assign::{self, UnderfundedPreview}, workflows};

pub fn attach(budget: &mut Budget, q: &UnderfundedPreview) {
    let moves = budget.extra.get_mut("moneyMoves").unwrap().as_array_mut().unwrap();
    let movement = moves.last_mut().unwrap();
    assert!(movement.get("approval").is_none());
    movement["approval"] = json!({
        "version": 1, "mode": "underfunded", "limitToAvailable": q.limit_to_available,
        "asOfMonth": q.as_of_month, "asOfDate": q.as_of_date, "capacity": q.capacity,
        "unassignedAfter": q.unassigned_after, "futureReadyToAssign": q.future_ready_to_assign,
        "futureShortfalls": q.future_shortfalls,
    });
}

pub fn underfunded(b: &Budget, month: &str, c: &str) -> Budget {
    let ids = vec![c.to_string()];
    let q = quick_assign::underfunded_preview(b, month, &ids, true, None).unwrap();
    assert!(q.future_shortfalls.is_empty());
    assert!(q.unassigned_after >= 0);
    let mut action = json!({"type":"autoAssign","mode":"underfunded","month":month,"categories":ids,"limitToAvailable":true,
 "expectedChanges":q.changes,"expectedUnassignedAfter":q.unassigned_after,"expectedAsOfMonth":q.as_of_month,
 "expectedFunding":{"capacity":q.capacity,"futureReadyToAssign":q.future_ready_to_assign,"futureShortfalls":q.future_shortfalls}});
    if let Some(day) = &q.as_of_date {
        action["expectedAsOfDate"] = json!(day);
    }
    let mut v = workflows::apply(b.clone(), &action).unwrap();
    attach(&mut v, &q);
    v.extra
        .insert("calculationAsOfMonth".into(), json!(q.as_of_month));
    v
}
