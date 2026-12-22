//! Reuse one base and two immutable, locally authored actions in both runs.
use serde_json::{json, Value};
use urbudget_core::{domain::Budget, store::Store};

fn main() {
    let data: Value = serde_json::from_slice(
        &std::fs::read(std::env::args_os().nth(1).expect("expected claims.json")).unwrap(),
    )
    .unwrap();
    let base: Budget = serde_json::from_value(data["base"].clone()).unwrap();
    let edits = data["actions"].as_array().unwrap();
    assert_eq!(edits.len(), 2);
    let mut w1: urbudget_core::sync_storage::Writers =
        serde_json::from_value(data["writers"].clone()).unwrap();
    let mut w2 = w1.clone();
    let together = Store::apply_tracked(base.clone(), json!(edits), &mut w1).unwrap();
    let first = Store::apply_tracked(base, json!([edits[0]]), &mut w2).unwrap();
    // The first claim is displaced here. The encrypted checkpoint must
    // preserve enough evidence to re-establish it after the correction.
    let (checkpoint, mut w2) =
        serde_json::from_slice(&serde_json::to_vec(&(first, w2)).unwrap()).unwrap();
    let apart = Store::apply_tracked(checkpoint, json!([edits[1]]), &mut w2).unwrap();
    for (name, result) in [("together", &together), ("apart", &apart)] {
        let rows = serde_json::to_value(result).unwrap();
        let get = |id: &str| {
            rows["transactions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == id)
                .unwrap()["status"]
                .clone()
        };
        assert_eq!(get("X"), "cleared");
        assert_eq!(get("Y"), "uncleared");
        println!("{name} X={} Y={}", get("X"), get("Y"));
    }
    println!(
        "same budget = {}, same writer map = {}",
        together == apart,
        w1 == w2
    );
    assert!(
        together == apart && w1 == w2,
        "page boundaries changed replay"
    );
}
