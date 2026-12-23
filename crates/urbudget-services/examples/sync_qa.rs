//! One device for the sync scripts in web/scripts (sync-v2-instances.mjs, sync-v2-checks.mjs,
//! sync-v2-approval.mjs): the services on a data folder of its own, as the apps run them, so
//! several of these, each with its own folder and secrets vault, sync with a local server as
//! several devices would.
//!
//!   cargo build -p urbudget-services --example sync_qa --features keyring
//!   sync_qa device <folder>
//!
//! It answers one {"id"?, "method", "params"} line on stdin at a time with one
//! {"id"?, "ok", "value" | "error"} line, as the apps' service calls are answered
//! (`Runtime::dispatch`). URBUDGET_API picks the server.
//!
//! Test-only methods: `qa_legacy_setup`, `qa_legacy_publish` and `qa_legacy_download` write
//! what an app on the first sync protocol left on the server and its device
//! (`urbudget_services::cloud::legacy`), for the move to the new sync's tests.
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

fn main() {
    run(None)
}

pub fn run(memory: Option<fn() -> Value>) {
    if let Ok(requested)=std::env::var("URBUDGET_API") {
        assert_eq!(urbudget_services::cloud::site(), requested.trim_end_matches('/'),
            "This build cannot honor the QA endpoint. Refusing to run against another service.");
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("confirmed-counters"), Some(file)) if args.len() == 2 => {
            match urbudget_core::sync_storage::confirmed_counters(Path::new(file)) {
                Ok(counters) => println!("{counters}"),
                Err(_) => {
                    eprintln!("Could not verify the confirmed history.");
                    std::process::exit(1);
                }
            }
        }
        (Some("prepare-downgrade"), Some(file)) if args.len() == 2 => {
            match urbudget_core::sync_storage::expand_prepared_upload(Path::new(file)) {
                Ok(true) => println!("Expanded the pending upload for the previous reader."),
                Ok(false) => println!("No incremental upload awaiting delivery."),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            }
        }
        (Some("device"), Some(folder)) => device(Path::new(folder), memory),
        _ => {
            eprintln!("Usage: sync_qa device <folder> | confirmed-counters <budget.sqlite3> | prepare-downgrade <budget.sqlite3>");
            std::process::exit(2);
        }
    }
}

/// One device: the services on a data folder, answering one request per line. A request with an
/// "id" runs on a thread of its own and its answer carries the id, as the phone's service calls
/// run side by side (an edit while sync runs).
fn device(dir: &Path, memory: Option<fn() -> Value>) {
    #[cfg(feature = "history-qa")]
    {
        let url = reqwest::Url::parse(&urbudget_services::cloud::site()).expect("local QA origin");
        assert!(url.scheme() == "http" && url.host_str() == Some("127.0.0.1"));
        urbudget_core::sync_storage::history_qa::start(dir).expect("fresh local fixture");
    }
    let runtime: &'static urbudget_services::runtime::Runtime =
        Box::leak(Box::new(urbudget_services::runtime::Runtime::new(dir).expect("the services must start")));
    let out = std::sync::Arc::new(std::sync::Mutex::new(std::io::stdout()));
    let answer = move |request: Value, out: &std::sync::Mutex<std::io::Stdout>| {
        let method = request["method"].as_str().unwrap_or_default().to_owned();
        let params = request["params"].clone();
        let result = urbudget_services::block_on(async {
            #[cfg(feature = "history-qa")]
            if method == "qa_exit_at" {
                urbudget_core::sync_storage::history_qa::arm_exit(params["phase"].as_str().unwrap_or_default())?;
                return Ok(Value::Null);
            }
            if method == "qa_memory" {
                return memory.map(|snapshot| snapshot()).ok_or_else(|| "Use sync_memory_qa for memory profiling.".to_owned());
            }
            let legacy = urbudget_services::cloud::legacy::dispatch(&runtime.cloud, &runtime.db, &runtime.library, &method, &params);
            match legacy.await {
                Some(result) => result,
                None => runtime.dispatch(&method, params.clone()).await,
            }
        });
        let mut reply = match result {
            Ok(value) => {
                let mut reply = json!({"ok": true});
                reply["value"] = value;
                reply
            }
            Err(error) => json!({ "ok": false, "error": error }),
        };
        if !request["id"].is_null() {
            reply["id"] = request["id"].clone();
        }
        let mut out = out.lock().unwrap();
        writeln!(out, "{reply}").expect("the driver went away");
        out.flush().expect("the driver went away");
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let request: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if request["id"].is_null() {
            answer(request, &out);
        } else {
            let out = out.clone();
            std::thread::spawn(move || answer(request, &out));
        }
    }
}
