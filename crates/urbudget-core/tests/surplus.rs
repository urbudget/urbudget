// Generate real transaction rows and previews for the client parity check.
use serde_json::{json, Value};
use urbudget_core::{
    domain::{self, Budget},
    engine, workflows,
};
#[test]
fn reduction_matches_advertised_surplus_in_144_cases() {
    let m = "2027-01";
    let mut cases = vec![];
    for kind in ["MF", "NEED", "TB"] {
        for snoozed in [false, true] {
            for assigned in [5000, 10000, 15000, 30000] {
                for prior in [0, 5000] {
                    for spent in [0, 2500, 16000] {
                        let mut goal = json!({"goal_type":kind,"goal_creation_month":"2026-12-01"});
                        if kind == "NEED" {
                            goal["goal_cadence"] = json!(1);
                            goal["goal_needs_whole_amount"] = json!(true);
                        }
                        if snoozed {
                            goal["goal_snoozed_at"] = json!("2027-01-01");
                        }
                        let mut entries = Vec::<Value>::new();
                        if spent > 0 {
                            entries.push(json!({"id":"t0","payee":"shop","memo":"","accountId":"cash","date":"2027-01-05","amount":-spent,"status":"cleared","splits":[{"categoryId":"food","amount":-spent}]}))
                        }
                        let b:Budget=serde_json::from_value(json!({"schemaVersion":3,"name":"Demo","currency":"USD","calculationAsOfMonth":m,
                            "accounts":[{"id":"cash","name":"Checking","kind":"cash","archived":false,"openingBalance":100000}],
                            "categories":[{"id":"food","group":"Living","name":"Food","target":10000,"goal":goal}],
                            "transactions":entries,"assignments":[{"month":"2026-12","categoryId":"food","amount":prior},{"month":m,"categoryId":"food","amount":assigned}]})).unwrap();
                        domain::validate(&b).unwrap();
                        let summary = engine::calculate(&b, m).unwrap();
                        let pre =
                            workflows::auto_assign_preview(&b, m, &["food".into()], true).unwrap();
                        let other =
                            workflows::auto_assign_preview(&b, m, &["food".into()], false).unwrap();
                        assert_eq!(
                            json!(pre["reduceOverfunding"]),
                            json!(other["reduceOverfunding"])
                        );
                        let change: i64 = pre["reduceOverfunding"]
                            .as_ref()
                            .unwrap()
                            .iter()
                            .map(|c| c.before - c.after)
                            .sum();
                        let after=workflows::apply(b.clone(),&json!({"type":"autoAssign","mode":"reduceOverfunding","month":m,"categories":["food"],"limitToAvailable":true})).unwrap();
                        let actual = assigned
                            - after
                                .assignments
                                .iter()
                                .filter(|a| a.month == m)
                                .map(|a| a.amount)
                                .sum::<i64>();
                        assert_eq!(change, actual);
                        let row = json!(&summary.categories[0]);
                        cases.push(json!({"category":b.categories[0], "row":{
                            "id":"food","assigned":row["assigned"],"available":row["available"],
                            "targetFundingRequired":row["targetFundingRequired"],
                            "removableSurplus":row["removableSurplus"]
                        }, "removed":actual}));
                        assert_eq!(summary.categories[0].removable_surplus, actual, "{kind}, snoozed={snoozed}, assigned={assigned}, prior={prior}, spent={spent}");
                        if assigned == 15000 && prior == 0 && spent == 0 {
                            assert_eq!(actual, 5000);
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases.len(), 144);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../shared/fixtures/target-surplus.json");
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        let rows = cases
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(",\n");
        std::fs::write(&path, format!("[\n{rows}\n]\n")).unwrap();
    }
    let saved: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(cases, saved);
}
