//! `urbudget --mcp`: the assistant's read tools as an MCP server on stdin/stdout, for apps
//! like Claude Desktop. It reads the saved budget each time and never changes it; changes are
//! made in UrBudget, where they can be reviewed.
use super::attachments::Files;
use super::tools;
use crate::store::Store;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;

const PROTOCOL: &str = "2025-06-18";
/// Tools that only read. Proposals need the app's review, and attachments need its panel.
const READ_ONLY: &[&str] = &["get_month", "find_transactions", "payee_history", "get_report", "get_forecast", "get_setup", "get_holdings", "get_term_deposits", "get_liquidity", "get_savings_report", "get_investments_report", "project_loan"];

/// Where the app keeps its data: the same folder Tauri chooses for `com.localbudget.desktop`.
fn data_dir() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--data-dir") {
        return args.get(i + 1).map(PathBuf::from);
    }
    if let Some(dir) = std::env::var_os("LOCAL_BUDGET_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    const ID: &str = "com.localbudget.desktop";
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(ID))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support").join(ID))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join(ID))
    }
}

/// The open budget as last saved, and whether memos may be shared.
fn budget() -> Result<(crate::domain::Budget, bool), String> {
    let dir = data_dir().ok_or("Couldn't find UrBudget's data folder. Pass --data-dir.")?;
    let (id, path) = crate::budgets::Budgets::peek(&dir)?;
    let mut store = Store::open_budget(&path, &id)?;
    let budget = store.load()?.budget;
    let share_memos = std::fs::read(dir.join("assistant.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
        .and_then(|v| v["shareMemos"].as_bool())
        .unwrap_or(true);
    Ok((budget, share_memos))
}

fn list() -> Value {
    let tools: Vec<Value> = tools::specs()
        .into_iter()
        .filter(|s| READ_ONLY.contains(&s.name))
        .map(|s| json!({
            "name": s.name,
            "description": s.description,
            "inputSchema": s.parameters,
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        }))
        .collect();
    json!({ "tools": tools })
}

fn call(params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    if !READ_ONLY.contains(&name) {
        return json!({ "content": [{ "type": "text", "text": format!("Unknown tool {name}.") }], "isError": true });
    }
    let (budget, share_memos) = match budget() {
        Ok(b) => b,
        Err(e) => return json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    };
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    answer(params, &budget, share_memos, &today)
}

/// One `tools/call` on a budget: a read-only tool with the arguments as sent (the tool itself
/// refuses what doesn't fit; nothing here widens or fills in a scope).
fn answer(params: &Value, budget: &crate::domain::Budget, share_memos: bool, today: &str) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    if !READ_ONLY.contains(&name) {
        return json!({ "content": [{ "type": "text", "text": format!("Unknown tool {name}.") }], "isError": true });
    }
    let args = params.get("arguments").filter(|a| a.is_object()).cloned().unwrap_or(json!({}));
    let files = Files::empty();
    let ctx = tools::Context { budget, today, month: &today[..7], share_memos, files: &files, bank_sync: &Value::Null, import: None, platform: super::guide::Platform::Desktop, selected: &[] };
    let outcome = tools::call(name, &args, &ctx);
    let failed = outcome.output.get("error").is_some();
    json!({
        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&outcome.output).unwrap_or_default() }],
        "isError": failed,
    })
}

/// Answers one JSON-RPC message; None for notifications.
pub fn handle(message: &Value) -> Option<Value> {
    let id = message.get("id").cloned()?;
    let method = message["method"].as_str().unwrap_or_default();
    let result = match method {
        "initialize" => json!({
            "protocolVersion": message["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "urbudget", "title": "UrBudget", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Read-only access to the budget open in UrBudget: months, transactions, reports, forecasts and setup. Amounts are decimal strings in the budget's currency; negative is money out. To change anything, the user does it in UrBudget, whose own assistant can propose changes for review.",
        }),
        "ping" => json!({}),
        "tools/list" => list(),
        "tools/call" => call(&message["params"]),
        _ => {
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {method}") } }))
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Serves until stdin closes.
pub fn serve() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(&message),
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } })),
        };
        if let Some(reply) = reply {
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_read_tools_and_answers_initialize() {
        let init = handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } })).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        let listed = handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        let names: Vec<&str> = listed["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"get_month") && names.contains(&"get_investments_report"));
        assert!(!names.iter().any(|n| n.starts_with("propose")));
        assert!(handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let refused = handle(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "propose_budget_moves" } })).unwrap();
        assert_eq!(refused["result"]["isError"], true);
    }

    const FIXTURE: &str = include_str!("../../../../shared/fixtures/subcategories.json");
    /// The shared A4 budget: Food's $45 Groceries and $5 Coffee on one card receipt, $10 cash with
    /// no detail and a $5 Groceries refund.
    fn a4() -> crate::domain::Budget {
        let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
        let mut b: crate::domain::Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
        b.transactions = serde_json::from_value(fixture["cases"]["A4"]["transactions"].clone()).unwrap();
        b
    }
    fn text(reply: &Value) -> Value {
        serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn a33_the_subcategory_scopes_are_listed_and_answer_over_json_rpc() {
        let listed = handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).unwrap();
        let tools = listed["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, READ_ONLY, "no tool added, none that proposes");
        let schema = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["inputSchema"].clone();
        assert!(schema("get_setup")["properties"].get("parentCategoryId").is_some());
        assert!(schema("get_report")["properties"].get("subcategory").is_some());
        assert!(schema("find_transactions")["properties"].get("includeSubcategories").is_some());
        assert!(schema("payee_history")["properties"].get("parentCategoryId").is_some());
        assert!(tools.iter().all(|t| t["inputSchema"]["additionalProperties"] == false));
        let b = a4();
        let call = |name: &str, arguments: Value| answer(&json!({ "name": name, "arguments": arguments }), &b, true, "2026-10-16");
        let report = call("get_report", json!({ "from": "2026-10", "to": "2026-10", "parentCategoryId": "food" }));
        assert_eq!(report["isError"], false);
        let report = text(&report);
        assert_eq!(report["spent"], "55.00");
        let rows: Vec<(Value, String)> = report["subcategories"].as_array().unwrap().iter()
            .map(|r| (r["subcategoryId"].clone(), r["spent"].as_str().unwrap().to_owned())).collect();
        assert_eq!(rows, [(json!("sc-groceries"), "40.00".into()), (json!("sc-coffee"), "5.00".into()), (Value::Null, "10.00".into())]);
        let lines = text(&call("find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-coffee" } })));
        assert_eq!((lines["total"].clone(), lines["transactions"][0]["amount"].clone()), (json!(1), json!("-50.00")));
        assert_eq!(lines["transactions"][0]["lines"], json!([{ "lineKey": "a4-receipt:1", "subcategoryId": "sc-coffee", "subcategory": "Coffee", "amount": "-5.00" }]));
        // A child where a category goes, a wrong parent's child, a proposing tool: errors, nothing named.
        for (name, arguments) in [
            ("get_report", json!({ "from": "2026-10", "to": "2026-10", "parentCategoryId": "sc-coffee" })),
            ("find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-lunch" } })),
            ("find_transactions", json!({ "subcategory": { "mode": "none" } })),
            ("get_setup", json!({ "parentCategoryId": "food", "subcategory": { "mode": "none" } })),
            ("propose_category_changes", json!({})),
            ("get_subcategories", json!({ "parentCategoryId": "food" })),
        ] {
            let reply = call(name, arguments.clone());
            assert_eq!(reply["isError"], true, "{name} {arguments}");
            let said = reply["content"][0]["text"].as_str().unwrap();
            assert!(!["Lunch", "Groceries", "Coffee", "Old label"].iter().any(|n| said.contains(n)), "{said}");
        }
    }
}
