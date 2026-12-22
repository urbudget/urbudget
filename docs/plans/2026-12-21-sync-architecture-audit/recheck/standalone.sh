#!/bin/sh
# Reuse the real SQLite writer, fixture and receipt helpers without editing the app's test tree.
set -eu
cd "$(dirname "$0")/../../../.."
root="$PWD"
here="$root/docs/plans/2026-12-21-sync-architecture-audit/recheck"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/crates/target}"
work="$CARGO_TARGET_DIR/recheck-frozen-undo"
mkdir -p "$work/src"
cat > "$work/Cargo.toml" <<MANIFEST
[workspace]
[package]
name = "recheck-frozen-undo"
edition = "2021"
version = "0.0.1"
[dependencies]
urbudget-core = { path = "$root/crates/urbudget-core", features = ["test-support"] }
rusqlite = { version = "0.38", features = ["bundled", "functions"] }
serde_json = "1"
tempfile = "3"
MANIFEST
cp "$root/crates/Cargo.lock" "$work/Cargo.lock"
cp "$root/crates/urbudget-core/tests/atomic_operations.rs" "$work/src/lib.rs"
cargo test --offline --manifest-path "$work/Cargo.toml" --lib recheck_frozen -- --nocapture
