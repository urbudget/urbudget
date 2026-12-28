//! The engine for the desktop's tests (desktop/src/testEngine.ts): one JSON request per line
//! on stdin, one JSON reply per line on stdout, in order, so a test reads what the app would.
//!
//!   cargo build -p urbudget-core --example test_engine
//!
//! A request is `{"id", "method", "budget"?, "params"?, "steps"?}`:
//! - `budget` is the budget to read (the register's queries and releases need none).
//! - `steps` are applied to a copy first (`commands::apply_steps`), as the desktop's `engine_read`
//!   reads what a form's steps would make.
//! - `method` is any of `commands::read`'s, or one of these:
//!   - `applySteps`: the budget `steps` make, as an edit saves it.
//!   - `registerPrepare`, `registerQuery` and `registerRelease`: the register's reads
//!     (`search::register`), with `params` as the desktop's commands of those names take them.
//!   - `sampleBudget`: the sample (`guide::practice::sample_budget`), with `params`
//!     `{month, today?, name?, currency?}` as the desktop's `sample_budget` takes them; no budget.
//!   - `budget_plan`: the planner's months (`plan::plan_with`), with the runtime's `{today, from, to, spending?}`.
//!   - `date_presets` and `saved_view_problems`: the runtime's methods of those names
//!     (`search::query::presets`, `search::views::problems_request`), with the same `params`, so
//!     the desktop's own copies of these rules are checked against them; the first needs no budget.
//!
//! The reply is `{"id", "ok": …}` or `{"id", "error": "…"}`. Synthetic data only.
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use urbudget_core::commands::{self, Step};
use urbudget_core::domain::Budget;
use urbudget_core::guide::practice;
use urbudget_core::plan;
use urbudget_core::search::{self, register::RegisterReads};

#[derive(Default)]
struct Engine {
    register: RegisterReads,
    prepared: u64,
}

impl Engine {
    fn answer(&mut self, request: &Value) -> Result<Value, String> {
        let method = request.get("method").and_then(Value::as_str).ok_or("no method")?;
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
        match method {
            "registerQuery" => return self.register.query(&params),
            "registerRelease" => {
                self.register.release(&params);
                return Ok(Value::Null);
            }
            "sampleBudget" => {
                let text = |key: &str| params.get(key).and_then(Value::as_str).map(str::to_owned);
                let month = text("month").ok_or("sampleBudget: month")?;
                return commands::encode(practice::sample_budget(&month, text("today").as_deref(), text("name"), text("currency"))?);
            }
            "date_presets" => {
                let today = params.get("today").and_then(Value::as_str).ok_or("date_presets: today")?;
                return Ok(json!({"presets": search::query::presets(today)?}));
            }
            _ => {}
        }
        let mut budget: Budget = serde_json::from_value(request.get("budget").cloned().ok_or("no budget")?).map_err(|e| format!("budget: {e}"))?;
        if let Some(steps) = request.get("steps").filter(|s| !s.is_null()) {
            let steps: Vec<Step> = serde_json::from_value(steps.clone()).map_err(|e| format!("steps: {e}"))?;
            budget = commands::apply_steps(budget, steps)?;
        }
        match method {
            "applySteps" => commands::encode(&budget),
            "budget_plan" => {
                let text = |key: &str| params.get(key).and_then(Value::as_str).ok_or(format!("budget_plan: {key}"));
                let spending = if params.get("spending").and_then(Value::as_str) == Some("usual") { plan::Spending::Usual } else { plan::Spending::Targets };
                commands::encode(plan::plan_with(&budget, text("today")?, text("from")?, text("to")?, spending)?)
            }
            "saved_view_problems" => commands::encode(search::views::problems_request(&budget, &params)?),
            "registerPrepare" => {
                self.prepared += 1;
                Ok(self.register.prepare(&budget, &format!("test-{}", self.prepared), Default::default()))
            }
            _ => commands::read(&budget, method, &params),
        }
    }
}

fn main() {
    let mut engine = Engine::default();
    let stdin = std::io::stdin();
    let mut out = std::io::BufWriter::new(std::io::stdout());
    // A panic is the request's error, not the end of the process.
    std::panic::set_hook(Box::new(|_| {}));
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Err(e) => json!({"id": Value::Null, "error": format!("request: {e}")}),
            Ok(request) => {
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                match catch_unwind(AssertUnwindSafe(|| engine.answer(&request))) {
                    Ok(Ok(value)) => json!({"id": id, "ok": value}),
                    Ok(Err(e)) => json!({"id": id, "error": e}),
                    Err(panic) => {
                        let text = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
                        json!({"id": id, "error": format!("panic: {}", text.unwrap_or_default())})
                    }
                }
            }
        };
        if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}
