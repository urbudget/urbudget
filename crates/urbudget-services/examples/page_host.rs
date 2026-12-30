//! Answers the desktop capture script's engine calls, one JSON line in and one out.
//! The private pipe closes when the script exits, including after an interrupted capture.
//!
//!     cargo run --manifest-path crates/Cargo.toml -p urbudget-services --example page_host -- <folder>

use std::io::{self, BufRead, Write};
use std::path::Path;

use urbudget_services::runtime::Runtime;

fn main() -> io::Result<()> {
    let folder = std::env::args_os().nth(1).expect("page_host <folder>");
    std::fs::create_dir_all(&folder)?;
    let runtime = Runtime::new(Path::new(&folder)).expect("the engine");
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let mut call: serde_json::Value = serde_json::from_str(&line?)?;
        let params = match call["params"].take() {
            obj @ serde_json::Value::Object(_) => obj,
            _ => serde_json::json!({}),
        };
        let reply = runtime.answer_now(call["method"].as_str().unwrap_or(""), params);
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}
