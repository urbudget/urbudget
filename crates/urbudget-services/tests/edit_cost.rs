//! What one edit costs a phone through `edit_budget`, on the synthetic budgets the benchmarks share
//! (`test_support::search_workload::fixture`). No user budgets or machine-specific paths.
//! Run: cargo test -p urbudget-services --release --test edit_cost -- --ignored --nocapture
use serde_json::{json, Value};
use std::time::Instant;
use urbudget_core::domain::Budget;
use urbudget_core::test_support::search_workload::fixture;
use urbudget_services::runtime::Runtime;

/// Timed clear taps per budget, after one that warms the caches.
const TAPS: usize = 21;

fn median(mut elapsed: Vec<f64>) -> f64 {
    elapsed.sort_by(f64::total_cmp);
    elapsed[elapsed.len() / 2]
}

/// One `edit_budget` as the service's JNI entry runs it: the request's text parsed, the reply's
/// written. Returns the reply, how long that took in ms, and the reply's size. Reading it is Kotlin's.
fn timed_edit(runtime: &Runtime, step: Value, token: &str, month: &str) -> (Value, f64, usize) {
    let request = json!({"steps":[step],"expectedToken":token,"month":month,"asOfMonth":month}).to_string();
    let start = Instant::now();
    let reply = runtime.call("edit_budget", serde_json::from_str(&request).unwrap()).unwrap();
    let text = reply.to_string();
    let took = start.elapsed().as_secs_f64() * 1000.0;
    (reply, took, text.len())
}

/// Clear taps through `edit_budget`. Returns their median, in ms.
fn measure(scenario: &str, budget: &Budget, month: &str) -> f64 {
    let folder = std::env::temp_dir().join(format!("urbudget-edit-cost-{}-{scenario}", std::process::id()));
    let runtime = Runtime::new(&folder).unwrap();
    let call = |method: &str, p: Value| runtime.call(method, p).unwrap();
    call("save_budget", json!({"budget":budget,"expectedToken":""}));
    let opened = call("load_budget", json!({}));
    let mut token = opened["token"].as_str().unwrap().to_owned();
    println!("fixture {scenario}: {} transactions, {:.2} MB", budget.transactions.len(), opened["budget"].to_string().len() as f64 / 1_000_000.0);
    let id = "tx-000001"; // A plain expense from the cash account.
    let mut status = "";
    let (mut editing, mut replies) = (vec![], vec![]);
    for tap in 0..=TAPS {
        status = if tap % 2 == 0 { "uncleared" } else { "cleared" };
        let step = json!({"method":"workflow","params":{"action":{"type":"bulk","ids":[id],"operation":"status","value":status,"accountId":"all"}}});
        let (reply, took, bytes) = timed_edit(&runtime, step, &token, month);
        token = reply["token"].as_str().unwrap().to_owned();
        if tap > 0 {
            editing.push(took);
            replies.push(bytes as f64);
        }
    }
    // Timings of work that didn't land would mean nothing.
    let saved = call("load_budget", json!({}));
    let rows = saved["budget"]["transactions"].as_array().unwrap();
    assert_eq!(rows.len(), budget.transactions.len());
    let row = rows.iter().find(|t| t["id"] == id).unwrap();
    assert_eq!(row["status"], status);
    assert!(row.get("source").is_some_and(Value::is_object), "the edit lost the row's source");

    let edit = median(editing.clone());
    println!("{scenario}/edit_budget: median {edit:.3} ms, worst {:.3} ms, reply {:.0} bytes", editing.iter().copied().fold(0.0, f64::max), median(replies));
    drop(runtime);
    let _ = std::fs::remove_dir_all(&folder);
    edit
}

/// `diff_extras` sends the whole of any changed extra, so an assign's reply carries every
/// `moneyMoves` row there is, and that list only grows.
fn measure_money_moves(budget: &Budget, month: &str) {
    for rows in [0, 1_000, 5_000] {
        let mut budget = budget.clone();
        let moves: Vec<Value> = (0..rows).map(|n| json!({"at":"2026-10-01T08:00:00+00:00","month":month,"description":format!("Updated assigned amount for Category {}", n % 60),
            "kind":"assign","changes":[{"categoryId":format!("c{}", n % 60),"amount":100}]})).collect();
        budget.extra.insert("moneyMoves".into(), json!(moves));
        let folder = std::env::temp_dir().join(format!("urbudget-edit-cost-{}-moves-{rows}", std::process::id()));
        let runtime = Runtime::new(&folder).unwrap();
        let call = |method: &str, p: Value| runtime.call(method, p).unwrap();
        call("save_budget", json!({"budget":budget,"expectedToken":""}));
        let mut token = call("load_budget", json!({}))["token"].as_str().unwrap().to_owned();
        let (mut editing, mut replies) = (vec![], vec![]);
        for tap in 0..=TAPS {
            let step = json!({"method":"workflow","params":{"action":{"type":"assignAmount","month":month,"categoryId":"c1","amount":20_000 + tap as i64}}});
            let (reply, took, bytes) = timed_edit(&runtime, step, &token, month);
            token = reply["token"].as_str().unwrap().to_owned();
            if tap > 0 {
                editing.push(took);
                replies.push(bytes as f64);
            }
        }
        println!("{rows} money moves/edit_budget assign: median {:.3} ms, reply {:.0} bytes", median(editing), median(replies));
        drop(runtime);
        let _ = std::fs::remove_dir_all(&folder);
    }
}

#[test]
#[ignore = "synthetic edit timing; run explicitly with --ignored --nocapture"]
fn one_edit_at_two_budget_sizes() {
    // The same shape but for the ledger, so the difference is the size of the history.
    let (fold, _, month) = fixture(2_742, 36, 60, 12);
    let (long, _, _) = fixture(10_000, 36, 60, 12);
    let at_fold = measure("fold-sized", &fold, &month);
    let at_long = measure("long-history", &long, &month);
    println!("edit_budget at 10,000 transactions costs {:.2}x its cost at 2,742", at_long / at_fold);
    measure_money_moves(&fold, &month);
}
