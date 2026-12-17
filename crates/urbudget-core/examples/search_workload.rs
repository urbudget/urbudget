//! Writes the shared search workload (`test_support::search_workload`) as JSON, for the register
//! and search timings on every client (Request 57, S05 and S15). Synthetic data only.
//!
//!   cargo run -p urbudget-core --features test-support --example search_workload -- <out.json>
//!
//! Prints the file's SHA-256, so each client's run can say which workload it read.
use sha2::{Digest, Sha256};
use urbudget_core::test_support::search_workload;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: search_workload <out.json>");
        std::process::exit(2);
    };
    let started = std::time::Instant::now();
    let budget = search_workload::build();
    let bytes = serde_json::to_vec(&search_workload::document(&budget)).expect("the workload serializes");
    if let Some(dir) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(dir).expect("the folder for the workload");
    }
    std::fs::write(&path, &bytes).expect("the workload is written");
    println!(
        "{path}: {} transactions, {} bytes, sha256 {:x}, built in {:.1} s",
        budget.transactions.len(),
        bytes.len(),
        Sha256::digest(&bytes),
        started.elapsed().as_secs_f64()
    );
}
