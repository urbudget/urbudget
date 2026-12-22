//! Register typing on the shared search workload through the core's register reads
//! (`search::register`, Search UrBudget check S05): the index prepared once, then every keystroke
//! of the workload answered as the clients ask it (`register_query`'s reply, JSON included).
//!
//!     cargo run --release -p urbudget-core --example register_bench -- crates/target/search-workload/workload.json [label] [out.json] [account]
//!
//! One warm-up pass and three timed passes; p50 and p95 over all timed keystrokes, as the
//! clients' benchmarks report them. With `URBUDGET_REGISTER_REPLIES=<path>` it also writes the
//! prepare's reply and each keystroke's query reply, for the desktop benchmark to answer with the
//! engine's own matches (desktop/src/registerTyping.bench.test.tsx).
use serde_json::{json, Value};
use std::time::Instant;
use urbudget_core::domain::Budget;
use urbudget_core::search::register::RegisterReads;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("the workload's path");
    let label = args.get(2).cloned().unwrap_or_default();
    let account = args.get(4).cloned().unwrap_or_default();
    let document: Value = serde_json::from_slice(&std::fs::read(path).expect("read the workload")).expect("JSON");
    let today = document["today"].as_str().unwrap().to_owned();
    let keystrokes: Vec<String> = document["keystrokes"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_owned()).collect();
    let budget: Budget = serde_json::from_value(document["budget"].clone()).expect("a budget");

    let reads = RegisterReads::default();
    let started = Instant::now();
    let prepared = reads.prepare(&budget, "bench", Default::default());
    let prepare_ms = started.elapsed().as_secs_f64() * 1000.0;
    let handle = prepared["handle"].as_str().unwrap().to_owned();
    let reply_bytes = serde_json::to_vec(&prepared).unwrap().len();

    let mut samples = vec![];
    let mut by_phrase: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
    let mut phrases: Vec<Vec<&str>> = vec![];
    for k in &keystrokes {
        if k.chars().count() == 1 || phrases.is_empty() {
            phrases.push(vec![]);
        }
        phrases.last_mut().unwrap().push(k);
    }
    let mut found = 0u64;
    let mut largest = 0usize;
    for pass in 0..4 {
        for phrase in &phrases {
            for keys in phrase {
                let params = json!({"handle": handle, "query": {"text": keys, "terms": []}, "account": account, "today": today});
                let started = Instant::now();
                let reply = reads.query(&params).unwrap();
                let text = serde_json::to_string(&reply).unwrap();
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                found += reply["count"].as_u64().unwrap();
                largest = largest.max(text.len());
                if pass == 0 {
                    continue;
                }
                samples.push(ms);
                by_phrase.entry(phrase.last().unwrap().to_string()).or_default().push(ms);
            }
        }
    }
    if let Ok(out) = std::env::var("URBUDGET_REGISTER_REPLIES") {
        let replies: serde_json::Map<String, Value> = keystrokes.iter().chain(std::iter::once(&String::new())).map(|k| {
            let params = json!({"handle": handle, "query": {"text": k, "terms": []}, "account": account, "today": today});
            (k.clone(), reads.query(&params).unwrap())
        }).collect();
        std::fs::write(out, serde_json::to_vec(&json!({"account": account, "today": today, "prepared": prepared, "replies": replies})).unwrap()).unwrap();
    }
    let percentile = |sorted: &[f64], p: f64| sorted[((p * sorted.len() as f64).ceil() as usize).max(1) - 1];
    let round = |v: f64| (v * 10.0).round() / 10.0;
    samples.sort_by(f64::total_cmp);
    let phrases: serde_json::Map<String, Value> = by_phrase.into_iter().map(|(name, mut v)| {
        v.sort_by(f64::total_cmp);
        (name, json!({"p50": round(percentile(&v, 0.5)), "p95": round(percentile(&v, 0.95))}))
    }).collect();
    let result = json!({
        "client": "core",
        "label": label,
        "environment": format!("host, release, search::register (resolve, query, reply JSON){}", if account.is_empty() { String::new() } else { format!(", account {account}") }),
        "transactions": budget.transactions.len(),
        "keystrokes": keystrokes.len(),
        "samples": samples.len(),
        "initialMs": round(prepare_ms),
        "prepareReplyBytes": reply_bytes,
        "largestQueryReplyBytes": largest,
        "p50": round(percentile(&samples, 0.5)),
        "p95": round(percentile(&samples, 0.95)),
        "max": round(*samples.last().unwrap()),
        "phrases": phrases,
        "found": found,
    });
    println!("register-typing {result}");
    if let Some(out) = args.get(3).filter(|o| !o.is_empty()) {
        std::fs::write(out, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    }
}
