#!/bin/sh
# Run after the match-batched probe. Keep the temporary manifest out of the workspace.
set -eu
cd "$(dirname "$0")/../../.."
work="$PWD/crates/target/sync-architecture-audit"
test -s "$work/claims.json"
cat > "$work/Cargo.toml" <<'MANIFEST'
[workspace]
[package]
name = "audit-pages"
edition = "2021"
version = "0.0.1"
[[bin]]
name = "audit-pages"
path = "../../../docs/plans/2026-12-21-sync-architecture-audit/replay.rs"
[dependencies]
urbudget-core = { path = "../../urbudget-core", features = ["test-support"] }
serde_json = "1"
MANIFEST
cp crates/Cargo.lock "$work/Cargo.lock"
cargo run --manifest-path "$work/Cargo.toml" --target-dir "$PWD/crates/target" -- "$work/claims.json"
