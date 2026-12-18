//! The receipts the shared matcher finds for each of the search workload's keystrokes on All
//! accounts, with each line's resolved subcategory name, for reconciling another register's
//! counts against the matcher's (Search UrBudget, Request 57, S05's count check).
//!
//!     cargo run --release -p urbudget-core --example register_ids -- <workload.json> <out.json>
//!
//! Writes `{"ids": {keystroke: [id…]}, "children": {id: [name or ""…]}}`. Synthetic data only.
use serde_json::{json, Map, Value};
use urbudget_core::domain::Budget;
use urbudget_core::search::matcher::RegisterIndex;
use urbudget_core::search::query::{Query, ResolvedQuery};
use urbudget_core::subcategories;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (path, out) = (args.get(1).expect("the workload's path"), args.get(2).expect("the output path"));
    let document: Value = serde_json::from_slice(&std::fs::read(path).expect("read the workload")).expect("JSON");
    let today = document["today"].as_str().unwrap();
    let budget: Budget = serde_json::from_value(document["budget"].clone()).expect("a budget");
    let index = RegisterIndex::prepare(&budget);
    let mut ids = Map::new();
    for k in document["keystrokes"].as_array().unwrap().iter().map(|k| k.as_str().unwrap()) {
        let q = ResolvedQuery::resolve(&Query { text: k.into(), ..Default::default() }, "", today, index.format()).unwrap();
        let m = index.query(&q);
        ids.insert(k.into(), json!(m.indices().map(|i| index.ids()[i].clone()).collect::<Vec<_>>()));
    }
    let children = subcategories::Index::new(&budget);
    let lines = subcategories::Lines::new(&budget);
    let names: Map<String, Value> = budget.transactions.iter().map(|t| {
        (t.id.clone(), json!(t.splits.iter().map(|s| children.line_child(&lines, t, s).map_or(String::new(), |d| d.name.clone())).collect::<Vec<_>>()))
    }).collect();
    std::fs::write(out, serde_json::to_vec(&json!({"ids": ids, "children": names})).unwrap()).unwrap();
}
