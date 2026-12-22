#!/bin/sh
# Run the maintained regressions with the same dependencies as the engine.
set -eu
cd "$(dirname "$0")/../../../.."
if [ "$#" -eq 0 ]; then
    set -- receiver_requires_ownership_for_a_changed_field bulk_cost
fi
CARGO_INCREMENTAL=0 cargo test --locked --offline --release \
    --manifest-path crates/Cargo.toml -p urbudget-core --features test-support \
    --test atomic_operations -- --include-ignored --nocapture --test-threads=1 "$@"
