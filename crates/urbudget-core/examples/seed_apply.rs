//! Screenshot seeds through the engine (`scripts/screenshots/release-seed.mjs`): reads a budget
//! from portable JSON or a `budget.sqlite3`, runs a list of engine methods on it, and writes
//! portable JSON or saves it back into the SQLite file through the real store. The records a
//! method makes (loan plans and their schedules, generated loan charges, a lender's statement,
//! reimbursement lines) are then exactly what the apps make, and every result is validated.
//!
//!   cargo run -p urbudget-core --example seed_apply -- --in <budget.json|budget.sqlite3>
//!       [--budget <budget.json>] [--steps <steps.json>] [--out <out.json>] [--save]
//!
//! - `--in`: the budget to start from. A `.sqlite3` file is opened with `Store`, which migrates
//!   its storage as the app would.
//! - `--budget`: replaces the content read from `--in` (with `--save`, to write a budget the
//!   script built into the SQLite file it read).
//! - `--steps`: a JSON array of `{"method": …, "params": {…}}`. Changing methods go through
//!   `commands::apply`; reading methods through `commands::read`, and their answer is printed on
//!   stderr as `read <method>: <json>` (to check what a screen will show).
//! - `--out`: writes the result as portable JSON, its `schemaVersion` raised to what the content
//!   needs (`format::raise_to_floor`).
//! - `--save`: saves the result into the `--in` SQLite file as one edit, approving the upgrade
//!   review the way the app's prompt does when the content needs budget schema 3.
//!
//! Synthetic data only.
use serde_json::{json, Value};
use std::path::Path;
use urbudget_core::domain::{validate, Budget};
use urbudget_core::edit_review::{Approval, CONFIRM_UPGRADE};
use urbudget_core::store::Store;
use urbudget_core::{commands, format};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let result = run(value("--in"), value("--budget"), value("--steps"), value("--out"), args.iter().any(|a| a == "--save"));
    if let Err(e) = result {
        eprintln!("seed_apply: {e}");
        std::process::exit(1);
    }
}

fn read_file(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn run(input: Option<String>, content: Option<String>, steps: Option<String>, out: Option<String>, save: bool) -> Result<(), String> {
    let input = input.ok_or("--in is required")?;
    let sqlite = input.ends_with(".sqlite3");
    if save && !sqlite {
        return Err("--save needs a .sqlite3 --in".into());
    }
    let mut budget: Budget = match &content {
        Some(path) => serde_json::from_str(&read_file(path)?).map_err(|e| format!("{path}: {e}"))?,
        None if sqlite => Store::open(Path::new(&input))?.load()?.budget,
        None => serde_json::from_str(&read_file(&input)?).map_err(|e| format!("{input}: {e}"))?,
    };
    if let Some(path) = steps {
        let list: Vec<Value> = serde_json::from_str(&read_file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        for (i, step) in list.iter().enumerate() {
            let method = step["method"].as_str().ok_or_else(|| format!("step {i}: no method"))?;
            let params = step.get("params").cloned().unwrap_or_else(|| json!({}));
            if commands::changes_budget(method) {
                budget = commands::apply(budget, method, &params).map(|o| o.budget).map_err(|e| format!("step {i} ({method}): {e}"))?;
            } else {
                let answer = commands::read(&budget, method, &params).map_err(|e| format!("step {i} ({method}): {e}"))?;
                eprintln!("read {method}: {answer}");
            }
        }
    }
    validate(&budget)?;
    let current = budget.schema_version;
    format::raise_to_floor(&mut budget, current);
    if let Some(path) = out {
        let text = serde_json::to_string_pretty(&budget).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
    }
    if save {
        let mut store = Store::open(Path::new(&input))?;
        let snapshot = store.load()?;
        match store.edit_whole(&snapshot.token, budget.clone()) {
            Ok(_) => {}
            Err(e) if e.starts_with(CONFIRM_UPGRADE) => {
                let review = store.preview_budget(&snapshot.token, budget.clone())?;
                let approval = Approval { preview_key: review.preview_key.clone() };
                store.approved(Some(approval), |s| s.edit_whole(&snapshot.token, budget))?;
            }
            Err(e) => return Err(e),
        }
        let after = Store::read_only(Path::new(&input), "", false)?;
        eprintln!("saved {input}: storage {} schema {}", after.storage, after.schema);
    }
    Ok(())
}
