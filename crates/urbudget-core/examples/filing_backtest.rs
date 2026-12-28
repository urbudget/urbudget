//! Read one budget JSON per line on stdin. Never emit a payee, category, date, amount or id.
//! The cutoff and partition are by day: never learn from the label under test or its peers.
use std::{
    collections::HashMap,
    io::{self, BufRead},
};
use urbudget_core::{domain::Budget, filing::History, workflows::bank_key};
#[derive(Default, Clone, Copy)]
struct Counts {
    n: usize,
    repeats: usize,
    proposed: usize,
    correct: usize,
    auto: usize,
    hit: usize,
    seen: usize,
    baseline: usize,
}
fn main() {
    let mut scores = [[Counts::default(); 3]; 2];
    let mut budgets = 0;
    for line in io::stdin().lock().lines() {
        let Ok(mut b) = serde_json::from_str::<Budget>(&line.unwrap_or_default()) else {
            eprintln!("Unreadable input budget");
            std::process::exit(1)
        };
        budgets += 1;
        b.transactions.sort_by(|a, b| a.date.cmp(&b.date));
        let mut index = History::empty(&b);
        let mut last = HashMap::new();
        let mut i = 0;
        let rows = &b.transactions;
        while i < rows.len() {
            let mut end = i + 1;
            while end < rows.len() && rows[end].date == rows[i].date {
                end += 1
            }
            if i * 5 >= rows.len() * 3 {
                let part = usize::from(i * 5 >= rows.len() * 4);
                for t in &rows[i..end] {
                    let Some(label) = index.label(t) else { continue };
                    let bank = t.extra.get("importedPayee").and_then(|s| s.as_str()).filter(|s| !s.trim().is_empty());
                    let name = bank.unwrap_or(&t.payee);
                    let prev = last.get(&bank_key(name));
                    let guess = index.suggest(&t.account_id, name, name, t.amount);
                    for which in [0, if bank.is_some() { 1 } else { 2 }] {
                        let c = &mut scores[part][which];
                        c.n += 1;
                        if let Some(p) = prev {
                            c.seen += 1;
                            c.baseline += usize::from(*p == label);
                        }
                        if let Some(g) = &guess {
                            c.proposed += 1;
                            c.correct += usize::from(g.category_id == label);
                            c.repeats += usize::from(g.total >= 3);
                            if g.automatic {
                                c.auto += 1;
                                c.hit += usize::from(g.category_id == label);
                            }
                        }
                    }
                }
            }
            for t in &rows[i..end] {
                if let Some(cat) = index.label(t) {
                    last.insert(bank_key(&t.payee), cat);
                    if let Some(raw) = t.extra.get("importedPayee").and_then(|v| v.as_str()) {
                        last.insert(bank_key(raw), cat);
                    }
                }
                index.observe(t);
            }
            i = end;
        }
    }
    println!("budgets={budgets}");
    for (phase, split) in ["validation", "test"].into_iter().zip(scores) {
        for (kind, c) in ["all", "original", "saved"].into_iter().zip(split) {
            println!(
                "{phase} {kind}: eligible={} last={}/{} suggested={}/{} automatic={}/{} repeated={}",
                c.n, c.baseline, c.seen, c.correct, c.proposed, c.hit, c.auto, c.repeats
            );
        }
    }
}
