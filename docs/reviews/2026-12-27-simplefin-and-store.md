# UrBudget 1.2.0 local qualification

## Microsoft Store updates

In 1.1.1, the app queried Windows for available packages twice before transferring them. During the second lookup, which could wait up to 30 seconds, the app already said “Downloading”. The timeout logic could also miss genuine progress when Windows advanced package byte counters without updating its overall percentage. After a successful transfer, the header still said “Update”. Automatic installation normally waited for 15 inactive minutes in the background or an exit. These findings explain app-side delay and ambiguous status. We have no Windows timing trace from the reported download.

The Store path now discovers and starts downloading in one native call. It checks eligibility again at installation. The transfer meter tracks bytes per package and only displays a byte total once all package sizes are known. After 15 seconds without progress the interface explains that it is waiting for the Store. The Store must confirm readiness before “Restart to update” appears, even at 100%.

With automatic updates enabled and Windows permitting silent installation, UrBudget can apply the update on close or after two safe minutes in the background. It checks every ten seconds and respects active work, save and backup guards, focus changes and consent requirements. A failed automatic check or transfer gets one retry after ten minutes. Standalone builds retain the 15-minute policy.

**Windows qualification still required.** The existing release will use its current updater to install the first package with these changes. Test that package updating to a higher version in a private Store flight on a dedicated Windows profile. Record elapsed discovery, first byte, last byte, Store confirmation and relaunch separately using the timed probe and app observations. Cover stalled and interrupted transfers, consent, returning during a save, automatic installation, exit and successful reopening with edits intact. See [the Store checklist](../../desktop/README.md#verifying-an-updater-change). No Store package or production configuration changed in this pass.

## SimpleFIN

1. **History and recovery.** Track completeness for each linked account across requested windows. A failed or missing account keeps its prior cursor, balances and holdings, while complete accounts can proceed. “Check older activity” persists the selected backfill until successful. Existing sync dates remain valid without a destructive migration.
2. **Categorization.** Historical hints distinguish specific merchants behind payment processors. A generic processor cannot trigger a bulk assignment. Clients use the same grouping decision and preserve explicit choices and rules. Assistant use remains optional.
3. **Setup and connections.** Separate saving a connection from loading its first account list. Offer a unique matching destination or atomic creation and linking. Preview signed activity and opening balance. Unknown balances require a manual choice. Disconnecting a device keeps budget links and recorded imports. Unlinking an account is a separate action.
4. **Review.** Desktop, Android and iOS retain local choices for up to seven days, bounded to eight drafts. Reuse depends on the budget, linked accounts, categories, rows and match candidates. Changed inputs invalidate stale submissions. Retries preserve duplicate protection.
5. **Simulated bank.** Run connect, link, import and verify in separate processes using an isolated profile. Each device recovered from the first listing failure, previewed two windows over 60 days, linked checking and card accounts, excluded pending activity, handled two merchants behind a processor, a refund and a mirrored payment, and recovered a missing card response. The final ledger contained six posted rows after retry. Disconnect preserved the ledger and links.

## Evidence and limits

| Check | Result |
| --- | --- |
| Rust core, services and banking integration | 1,933 passed, four benchmarks ignored |
| Local mixed versions and fault injection | 16 passed, including 1.1.1, 1.2.0, interrupted upgrade, imports, savings and rebase |
| Desktop | 1,889 passed, one skipped. TypeScript passed |
| Android | 1,007 unit tests passed |
| Mac, Galaxy Fold8 and iPhone 16 Pro Max | All four phases passed on each device, repeated after changes |
| Translation validation | 6,135 shared keys, 13 translated locales and English. Three iOS catalogs checked |
| Windows updater | Three native meter tests passed on Mac. Desktop tests used simulated Store events. The isolated updater and test sources type-checked for Windows MSVC against Tauri and Windows bindings with localization stubbed. The full cross-build lacked Windows SDK headers |

The Mac ran the service in separate processes and the desktop UI in component tests. The phones used separate debug apps, the native bridges and native review preparation and submission code. These checks did not cover a full touch walkthrough, a real SimpleFIN token exchange, the platform credential stores or Windows Store delivery. Temporary phone apps were removed. No personal budgets were used.

### Repeat the local service fixture

From the root of this checkout, use a fresh temporary directory with offline dependencies available. The preparation script modifies a private source copy to supply deterministic responses and a disposable credential marker. Never package that copy or use a personal profile.

```sh
set -eu
out=$(mktemp -d)
python3 scripts/qa-simplefin/prepare.py "$out"
mkdir "$out/profile"
export URBUDGET_SITE=http://127.0.0.1:9765
export CARGO_TARGET_DIR="$out/target"
cargo build --offline --locked --manifest-path "$out/crates/Cargo.toml" -p urbudget-services --features feature-release --example bank_walk
for phase in connect link import verify
do
  "$out/target/debug/examples/bank_walk" "$out/profile" "$phase"
done
```

Confirm that each phase reports a successful result. The native harness sources are in [scripts/qa-simplefin](../../scripts/qa-simplefin).
