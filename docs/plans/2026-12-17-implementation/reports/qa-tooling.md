# QA tooling (plan section 12): invariant, performance, labeled QA data and the sync harness

Requests 35 and 36. Host for every run: **macOS 27.0.1 on Apple silicon (darwin arm64), Node v24.14.1**. This is not the plan's Windows runner, and nothing here was run on Windows.

The base is integration commit `87f144c1` (fast-forwarded before any work). All data is synthetic, and sync accounts are `@example.test`. Every sync run used the local workerd from `web/scripts/sync-v2-local.mjs` on 127.0.0.1. Nothing remote was used.

## 1. Branch and commits

- **Branch:** `worktree-agent-ad6a5a3953da57366`
- **Worktree:** `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-ad6a5a3953da57366`

| Commit | Part |
| --- | --- |
| `8ea61293` | Part 1: accounting invariant and labeled performance |
| `f49983ac` | Part 2: labeled QA budget through the real store |
| `fd11b20a` | Part 3: cross-device checks on the local sync harness |
| (the commit that adds this file) | Report |

## 2. Delivered

### Part 1: accounting invariant and performance (Rust)

**The invariant.** `crates/urbudget-core/src/test_support/invariant.rs` checks that labels never change money:

- Subcategory definitions and line children may only refine figures.
- Every budget read must come out the same with and without them:
  - month summaries and history;
  - reports and details (without `subcategoryId`);
  - Forecast, occurrences and Quick assign;
  - loan reads.
- Each read is compared by SHA-256 of its canonical JSON.
- `label` adds definitions for every parent: two plain children, a duplicate name and an archived child.
- It then labels lines with a mix of choices:
  - valid children, a duplicate-named child and an archived child;
  - another parent's child;
  - an unknown ID and a malformed reference;
  - a child on a line with no category.
- `strip` removes the labels again.

**Where the invariant runs.**

- Every budget in `shared/fixtures/` (at least 40, including A2, A3, A3 cash and A4).
- The loan-writes cases, replayed on a labeled copy.
- A4 reimbursements, as grouped allocations:
  - a new deposit;
  - a refund carved from an existing pay-in;
  - a reversal.
- Category replacement, compared with the A27 control (50000/46000/4000, reserve from 2500).
- The seeded generated budgets in `desktop/src-tauri/tests/performance.rs`.

**Extended generated budgets** (performance.rs, a new `extended()` built on the existing generator) add:

- subcategories;
- split receipts, including one with 100 lines;
- monthly labeled schedules;
- 2–3 loans, each with a plan and payments recorded through `loanRecordPayment`.

The existing plain fixture, its test and its hashes are unchanged.

**New tests in `desktop/src-tauri/tests/performance.rs`:**

- `generated_budgets_keep_the_accounting_invariant` (runs by default).
- `labeled_budget_performance` (ignored). It times plain, extended-unlabeled and labeled versions of the representative and long-history budgets:
  - load, picker index and search;
  - resolving lines and payee projection;
  - saving a line through the real store;
  - report, with and without breakdown;
  - Forecast and sync merge.
- `l11_fifty_thousand_transactions_with_loans` (ignored): 50,611 transactions with 5 loans. It times month navigation, Quick assign, a loan read, a status tap and a register edit, each against a fixed bound.

### Part 2: labeled QA data

**The `--labeled` flag.** `desktop/scripts/qa/make-qa-budget.mjs --labeled [folder]` (default `../migration-qa-labeled`) writes the ordinary QA budget, then labels it through the real Rust store. The new example `crates/urbudget-core/examples/qa_labeled.rs` does the labeling. The edit goes through `Store::edit_whole`:

- Without approval it is refused with `CONFIRM_UPGRADE:`, and the example checks that refusal.
- With approval from `preview_budget` it upgrades the file to budget schema 3 / storage protocol 4 and makes the verified backup.

**What the labeled budget contains:**

- The A4 setup (Food & Drinks with Groceries, Coffee and an archived child), with the A4 receipt, cash purchase and refund.
- Labeled 2026 split receipts and two labeled refunds.
- Payee defaults (savePayee) and payee rules with children.
- A labeled monthly schedule (`qa-lulu-monthly`, 3 lines).
- A home loan with a plan, a recorded payment and its planned charge. The QA car loan is overpaid, so it is left alone.
- F05 reconciled protection on "Al Rajhi Current".
- F11 set-aside on Vacation.

**The default output is byte-identical.** The table-content hash of the default database (with `saved_at` masked) is `eeac26e5fb208d52b627dd29b884b6b964318fd285ab7ca77201964400817ea7` before and after this change. It is user_version 2 with 2491 transactions. The showcase output is identical too (`36c7c004…`).

**Headless check.** `desktop/scripts/qa/check-qa-budget.mjs` (`node --test`) covers both files:

- The plain control is storage 2 / schema 2, and a copy opened through the store becomes storage 3 / schema 2.
- The labeled file is storage 4 / schema 3, with 7 more transactions and 7 subcategories.
- Its A4 spending equals `shared/fixtures/subcategories-expected.json` `cases.A4.spending`.

`npm run qa -- --labeled` (`desktop/scripts/qa/desktop.mjs`) opens the desktop app on the labeled folder. The lead runs that; I did not drive the app.

### Part 3: sync harness

`web/scripts/sync-v2-checks.mjs` sets up each check the same way:

- It starts the local Worker and asserts the host is 127.0.0.1.
- It creates one synthetic account per check, inserted into local D1 and signed in with the dev code.
- It runs each device as a real `sync_qa` service process with its own SQLite store and budget folder, behind a fault proxy (offline and protocol-1 switches).

It covers **A11, A15, A19, A27, A29, A35, X01, X02, X03, X13, X18, X19, X21 and X23**:

- `--old <path>` (repeatable) gives older builds of `sync_qa`. A15, A19, X02 and X23 run them as some of the devices.
- `--only A11,X01` runs a subset.
- Each check prints what it proved, the protocol, the versions mixed, the devices and what it could not run.
- The run ends with one JSON summary and exits 1 if any check fails.

**Older builds.**

- The tags `desktop-v1.0.20`, `ios-v1.0.10` and `android-v1.0.11` all point to `6353eee2`, with the same `crates` tree `a9dd7e94`. Deduplicated by Rust tree, that is one build.
- I built it once in a detached worktree with its own `CARGO_TARGET_DIR`.
- It is copied (APFS clone) to three distinct paths, `sync_qa-desktop-v1.0.20`, `sync_qa-ios-v1.0.10` and `sync_qa-android-v1.0.11`. All three have sha256 `31155e8da0b4e4ffef3b7863ae5817733dcd9b5818e3c531ff931926dfd3e34e`.
- The scenarios pick a path by platform name: older desktop in A19, older iPhone in A15, older Android in X02 and X23.
- These binaries talked only to the local Worker.

## 3. Contracts published

- **The invariant module.** `urbudget_core::test_support::invariant` (behind the existing `test_support` module; `pub mod invariant;`) provides:
  - `SYNTHETIC` (`"sc-inv-"`), `has_labels(&Budget)`, `strip(&Budget) -> Budget` and `label(&Budget) -> Budget`;
  - `Scope { as_of, months, today, through, filters, categories, payees, loans }` and `Scope::of(&Budget)`;
  - `figures(&Budget, &Scope) -> BTreeMap<String, String>` (read name to SHA-256);
  - `assert_same_figures(a, b, scope, what)`;
  - `check(&Budget)` (labels then strips and asserts both against the original);
  - `allocations(&Budget)`.
- **The labeling example.** `cargo run -p urbudget-core --example qa_labeled -- label <db>` or `-- check <db>`. `check` prints JSON facts: storage, schema, counts and the A4 breakdown.
- **The QA budget scripts.**
  - `node scripts/qa/make-qa-budget.mjs [--labeled] [folder]`: a labeling failure removes the database and exits 1.
  - `npm run qa -- --labeled` opens the desktop app on the labeled folder.
  - `node --test scripts/qa/check-qa-budget.mjs` is the headless check. It is deliberately not named `*.test.*`, so vitest does not collect it.
- **The sync checks.** `node scripts/sync-v2-checks.mjs [--only IDS] [--old PATH]…`:
  - `URBUDGET_SYNC_QA_OLD` also gives older builds (separated by the path delimiter).
  - `SYNC_V2_CHECKS_PORT` sets the port (default 8790).
  - It needs `cargo build --manifest-path ../crates/Cargo.toml -p urbudget-services --example sync_qa` first.
  - Each check gets its own synthetic account. Before each sign-in the harness clears local D1 `rate_limits`, because every sign-in comes from 127.0.0.1 and the local sign-in limit stopped the suite after about a dozen accounts.
- **No product contracts changed.** I added no error prefixes, wire keys, user-visible English or catalog entries.

## 4. Shared-file edits

| File | Hunk |
| --- | --- |
| `crates/urbudget-core/src/test_support.rs` | `+pub mod invariant;` (2 lines). |
| `desktop/src-tauri/tests/performance.rs` | Additions only: helpers (`months_between`, `ordinary`, `extended`, `time`, `stored`, `save_line`, `record`, `operations`) and three tests. The existing test, its fixture and its expected hashes are unchanged. |
| `desktop/scripts/qa/make-qa-budget.mjs` | `--labeled` flag and folder argument; after writing, runs the `qa_labeled` example. The default path is untouched (hash above). |
| `desktop/scripts/qa/desktop.mjs` | `--labeled` chooses `../migration-qa-labeled` (8 lines). |

New files: `invariant.rs`, `invariant/tests.rs`, `examples/qa_labeled.rs`, `check-qa-budget.mjs` and `web/scripts/sync-v2-checks.mjs`.

## 5. Checks

### Part 3, per check ID

These are the results of the final run, `sync-v2-checks-final`:

- 13 passed, 1 failed, in 50.9 s.
- Every check ran on protocol 2; X02 also ran protocol 1.
- **"Current"** means this branch's `sync_qa`.
- **"Old"** means `sync_qa` built at `6353eee2` (the three release tags).
- **What the harness proves** is the Rust runtime that every client calls for sync, store and edits (the `sync_qa` example over the services runtime). It does not drive any app screen.

| Check | What the harness proves | Protocol | Versions | Result | Still needs real editors on devices |
| --- | --- | --- | --- | --- | --- |
| X01 | <ul><li>F11 alone stays 2/3.</li><li>The first label, plan or F05 makes one upgrade and one verified backup, in three orders.</li><li>A refusal, or a backup that fails, leaves 2/3.</li><li>Undo keeps the format.</li><li>Sync, reopen, restore and Fresh Start keep both the floor and the data.</li></ul> | 2 | current | passed | <ul><li>The upgrade dialog's wording and Later/Continue on each app.</li></ul> |
| A27 | <ul><li>Replacing funded Coffee by Food & Drinks on one device shows, after sync on the other: $500 assigned, $460 available, $40 reserved (from $25).</li><li>No Coffee path remains.</li><li>A plain destination purchase stays plain.</li><li>Undo restores both envelopes and the $25 reserve everywhere.</li></ul> | 2 | current | passed | <ul><li>"Keep as a subcategory" (opt-in conversion) is not run: it is brief 03b's and not in this build.</li><li>The delete dialog on each app.</li></ul> |
| X23 | <ul><li>A budget with F11 alone stays editable by the older build without migration and keeps F11.</li><li>"Later" on F05 for another budget changes nothing.</li><li>Confirmed F05 adopts 3/4. The older build then gets `UPDATE_REQUIRED` for that budget only, and its other budget stays "synced".</li><li>The older build's local edit never reaches the cloud.</li></ul> | 2 | current + old (Android path) | passed | <ul><li>The older apps' screens and the F05 prompt on each app.</li></ul> |
| A11 | <ul><li>Independent additions merge.</li><li>A relabel merges with a bank clearing on a third device.</li><li>An explicit clear survives.</li><li>Competing labels and renames settle for the merging device without a dialog, in both directions, with one recovery note.</li><li>Devices converge after two more syncs.</li><li>A genuine amount conflict still asks, with both paths.</li></ul> | 2 | current (3 devices) | passed | <ul><li>The note's display on each app.</li><li>Simultaneous loan repayments: see X13.</li></ul> |
| A35 | <ul><li>An automatically settled label keeps a restorable copy first.</li><li>A backup folder that can't be written fails the merge safely (state "error"); the retry succeeds.</li><li>The other label can be read in the copy on its own.</li><li>There is one recovery note.</li><li>A no-op sync makes no second copy or upload.</li></ul> | 2 | current | passed | <ul><li>The whole-version fallback with competing labels is not run (the existing whole-budget fallback scenario covers the fallback without labels).</li><li>Opening the copy from Backups on each app.</li></ul> |
| A29 | <ul><li>A payee and rule moved to Dining on one device and given Food › Bakery on the other give one review, with a complete pair per side and never Dining › Bakery.</li><li>The same holds from Coffee, with the moving side clearing.</li><li>A payee rename against a new child merges.</li><li>Same-name additions keep intact defaults.</li></ul> | 2 | current | passed | <ul><li>The conflict viewer on each app.</li></ul> |
| X03 | <ul><li>A loan plan with a payment and charge (device 1), subcategories and a relabel (device 2) and a bank clearing of the same purchase (device 3) all survive with no review.</li><li>There is one charge, and the bank ID is kept.</li><li>A second sync changes nothing.</li></ul> | 2 | current (3 devices) | passed | <ul><li>Conflicting goals, schedules or parents are covered by X19 and A29.</li><li>The clients' screens.</li></ul> |
| X13 | <ul><li>A 150 part payment retried once is one payment.</li><li>The residual 200 posts under `scheduled:car-transfer:2026-10-18`, with one period charge and the next template unchanged (35000 on 2026-11-18).</li><li>Syncing twice is idempotent.</li><li>**Race:** a full offline posting against the part payment does **not** keep both payments (section 9).</li></ul> | 2 | current | **failed** | <ul><li>The 350/450 schedules with a 350 minimum, late extras, skip, reversal, undo, rematch and Fresh Start of partials are engine cases (`shared/fixtures/loan-writes.json`, brief 05).</li><li>The coverage review screen on each app.</li></ul> |
| X19 | <ul><li>X attached locally and Y in the cloud to unused C asks one choice.</li><li>"Local" keeps X and restores Y's base link; "cloud" keeps Y and restores X's.</li><li>With confirmed member Z, both answers keep Z.</li><li>A stale answer is refused.</li><li>The second sync is clean.</li></ul> | 2 | current | passed | <ul><li>Cancel in the review UI and the follow-up "share X and Y" edit with its own confirmation and Undo (brief 06 screens).</li></ul> |
| X21 | <ul><li>A waiver on a planned loan survives a retry and syncs once.</li><li>Two Fresh Starts keep loans, plans and the amount owed (1,166,000 before and after) with no double counting.</li><li>A planless loan payment keeps the budget at 2/3.</li></ul> | 2 | current | passed | <ul><li>Moving a legacy charge, two components on one date, a statement imported in both orders, and a deleted estimate with a later partial are engine and import cases (briefs 05 and 04).</li></ul> |
| X18 | <ul><li>A protected delete, its Undo and its Redo each need their own approval.</li><li>A refused Undo pops nothing.</li><li>An approval goes stale when the revision moves: `STALE_PREVIEW: …`, and nothing changes.</li><li>An ordinary memo edit undoes at once.</li><li>Undo restores a transfer whose reconciled incoming leg is protected.</li><li>The other device converges.</li></ul> | 2 | current | passed | <ul><li>The approval sheets and Undo/Redo controls on each app.</li></ul> |
| A19 | <ul><li>**Schema-2 control:** the older desktop's rule rewrite without the child is accepted and loses the child and an unknown field everywhere (the old loss, reproduced).</li><li>**Upgraded:** a phone's labeled rule makes the budget schema 3. The older desktop gets `UPDATE_REQUIRED`, and its rewrite stays on its own copy and never arrives.</li><li>The updated desktop keeps a compatible child and `futureField`.</li><li>Explicit clears on two phones both survive.</li></ul> | 2 | 3 current + old desktop | passed | <ul><li>Clearing an incompatible child when a rule moves to another parent is not run as the plan words it (section 8).</li><li>Each app's rule form.</li></ul> |
| A15 | <ul><li>**Schema-2 control:** the older build's parent change and category delete leave a Food child on a Dining line (the old loss, reproduced).</li><li>**Upgraded, in both orders:** the older build gets `UPDATE_REQUIRED` for that budget, keeps its queued work and keeps syncing others.</li><li>After it updates (restarted on the current binary, same folder), its queued work merges.</li><li>The older parent change reaches review as `transaction/p1/amount` and is kept.</li><li>A Fresh Start of an upgraded budget is refused to a device still on the older build.</li></ul> | 2 | current + old (iPhone path, then updated) + old (desktop path) | passed | <ul><li>Repairing orphaned historical fields on a supported device is not run: this build has no repair action.</li><li>The update prompt on each app.</li></ul> |
| X02 | <ul><li>**Protocol 2:** an older device with a stale conflict and a queued edit is refused the upgraded budget. Its stale "keep local" is refused ("The budget changed since these conflicts were reviewed…"), its edit stays on the device and is never published. After the update, the edit merges and the conflict is asked again.</li><li>**Protocol 1:** a schema-3 upload is refused ("This budget uses features older UrBudget apps can't sync. Move to the new sync…"). Declining the move keeps it refused with the edit kept. After `sync_upgrade` it publishes, and the other device gets the labels.</li></ul> | 2 and 1 | current + old (Android path, then updated) | passed | <ul><li>With an older build, these are not run: "Keep local" after migration, joining later, an old open SQLite connection and a pending upload receipt. The existing `sync-v2-instances.mjs` scenarios cover them for the current build.</li><li>The move prompt on each app.</li></ul> |

### Part 1

| Item | Result | Evidence |
| --- | --- | --- |
| Invariant on every shared fixture | passed | `cargo test --locked -p urbudget-core --lib test_support::invariant`: 6 passed. |
| Invariant on the generated budgets (plain and extended) | passed | `generated_budgets_keep_the_accounting_invariant`. |
| A4 reimbursements as grouped allocations | passed | Invariant test (new deposit, carved refund, reversal). |
| Conversion as replacement plus the A27 control | passed | Invariant test. |
| Opt-in conversion | blocked | Brief 03b. |
| L11 bounds | passed | 3 serial runs; the worst medians are below. |
| Regressions over 20% | **flagged** | Section 9. |

### Part 2

| Item | Result | Evidence |
| --- | --- | --- |
| Default output byte-identical | passed | Hashes above. |
| Labeled file through the real store (3/4) | passed | `check-qa-budget.mjs`. |
| Plain control opens as schema 2 | passed | `check-qa-budget.mjs`. |
| A4 figures | passed | `check-qa-budget.mjs` against the shared expected JSON. |

## 6. Tests run

Commands are run from the worktree. Rust runs use `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`. Times are wall clock.

### Rust and node suites

| What | Command | Result and time |
| --- | --- | --- |
| Invariant | `cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --lib test_support::invariant` | 6 passed (build 16 s, run 0.23 s) |
| Performance, default | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --test performance` | 1 passed, 3 ignored (1:04 with build; tests 0.9 s) |
| Performance, ignored | same `-- --ignored --test-threads=1 --nocapture` | 3 passed, including the existing test's unchanged hashes (27–46 s per run, 4 runs) |
| Rust core, full | `cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --no-fail-fast --tests --examples` | Lib: 869 passed, **1 failed (expected `i18n::tests::every_message_in_the_code_is_translated…`; its list has no entries from my files)**, 2 ignored.<br>Integration tests: 5 + 5 + 8 + 1 + 4 + 25 + 4, all passed.<br>`qa_labeled` builds (1:19). |
| Rest of the workspace | `cargo test --locked --manifest-path crates/Cargo.toml --workspace --exclude urbudget-core --no-fail-fast` | All passed: android 12 + 2 + 35 + 1 ignored + 2 + 1; ios 4; services 330 + 4 + 3 + 7. |
| Desktop Tauri | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --no-fail-fast` | All passed: lib 5; `performance` 1 passed, 3 ignored; `updater_transport` 6 (1:19) |
| Part 2 headless check | `node --test scripts/qa/check-qa-budget.mjs` (desktop/) | 1 pass (15.5 s) |
| Old `sync_qa` | `cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa`, in `git worktree add --detach <scratch>/release-6353eee2 6353eee2` with its own `CARGO_TARGET_DIR` | Built in 18.1 s |
| Current `sync_qa` | same, in this worktree | Built in 16.6 s |
| Existing harness | `node scripts/sync-v2-instances.mjs --rounds 300` (web/) | 35 PASS, exit 0 (2:00) |
| Existing harness, legacy | `node scripts/sync-v2-instances.mjs --legacy` | 2 PASS, exit 0 (6.9 s) |
| New checks | `node scripts/sync-v2-checks.mjs --old …/sync_qa-desktop-v1.0.20 --old …/sync_qa-ios-v1.0.10 --old …/sync_qa-android-v1.0.11` | 13 PASS, 1 FAIL (X13), exit 1 (50.9 s) |

### Performance before/after (plain)

- **Method.**
  - Baseline is `a58384ea` (worktree in scratch), against this branch's HEAD.
  - The existing `performance` test was built in both trees and run alternately for 5 rounds.
  - A scratch harness with the same operations (not committed) was built in both trees and run alternately for 8 rounds.
  - The machine was shared with other agents, so I report medians of medians, with the ratio of minimums in brackets.
- **Existing test.** Every row is within ±8%, and the hashes are identical in both trees.
- **Scratch harness, all fixtures** (representative, long-history, L11-plain):
  - load, save a line, status tap, report and Forecast: ratios 0.93–1.04;
  - month navigation: 0.92–1.08.
- **Sync merge** is the exception:

| Fixture | Baseline | HEAD | Ratio |
| --- | --- | --- | --- |
| representative | 9.28 ms | 12.08 ms | **1.30** (1.24) |
| long-history | 34.78 ms | 44.65 ms | **1.28** (1.37) |
| L11-plain | 54.32 ms | 78.43 ms | **1.44** (1.50) |

### Labeled vs the same content unlabeled

These are best-of-two serial runs of `labeled_budget_performance`, in ms.

| Operation | Representative (plain / extended / labeled) | Ratio | Long-history (plain / extended / labeled) | Ratio |
| --- | --- | --- | --- | --- |
| load | 28.0 / 29.2 / 32.0 | 1.10 | 86.9 / 91.3 / 101.7 | 1.11 |
| picker index | 0.002 / 0.002 / 0.050 | n/a (µs) | 0.003 / 0.003 / 0.081 | n/a (µs) |
| search | 0.001 / 0.001 / 0.029 | n/a (µs) | 0.001 / 0.001 / 0.046 | n/a (µs) |
| resolve lines | 0.38 / 0.38 / 0.83 | 2.17 | 1.24 / 1.24 / 2.91 | **2.35** |
| payee projection | 0.80 / 0.80 / 0.89 | 1.11 | 3.20 / 3.26 / 3.97 | 1.22 |
| save a line (store) | 22.7 / 23.9 / 28.2 | 1.18 | 77.3 / 80.3 / 101.7 | **1.27** |
| report | 8.4 / 8.8 / 9.8 | 1.12 | 30.2 / 31.4 / 34.1 | 1.09 |
| breakdown | 4.6 / 4.8 / 5.1 | 1.06 | 15.4 / 16.3 / 18.7 | 1.15 |
| report + breakdown | 12.9 / 13.6 / 14.5 | 1.06 | 45.9 / 47.4 / 53.2 | 1.12 |
| Forecast | 13.2 / 13.3 / 14.0 | 1.05 | 45.8 / 47.8 / 51.6 | 1.08 |
| sync merge | 11.3 / 12.4 / 20.2 | **1.63** | 44.2 / 48.4 / 72.7 | **1.50** |

### L11

50,611 transactions with 5 loans. These are the worst medians across 3 serial runs, against each bound:

| Operation | Worst median | Bound |
| --- | --- | --- |
| month navigation | 45–48 ms | 1500 ms |
| Quick assign | 248–272 ms | 3000 ms |
| loan read | 42–44 ms | 1000 ms |
| status tap | 0.3 ms | 2500 ms |
| register edit | 151–168 ms | 5000 ms |

Not run:

- Android, iOS and desktop UI suites: I changed no app code.
- Windows.
- `npm run qa` and device checks (the lead's).

## 7. UI references

None. This work has no UI.

## 8. Outstanding work and dependencies

**X13's race fails** (section 9). This needs a sync merge decision from brief 01's owner (`sync_merge/funding.rs::coverage`). The check is written to the plan's wording and will pass once both payments are kept.

**A19, an incompatible child on a moved rule.**

- A whole-budget save that moves a rule to Dining while it keeps Food's Bakery is stored as sent by the service.
- Plan line 167 puts the clear in each app's deliberate rule save.
- The harness can't reach those forms, so this is recorded as not run, not as passed. It needs the apps' rule forms (brief 02/03 clients).

**A15, repair of orphaned historical fields.** This build has no repair action, so it is not run.

**A27, opt-in conversion.** Blocked on brief 03b.

**X02 with an older build:** these are not run:

- old "Keep local" after migration;
- joining later;
- an old open SQLite connection;
- a pending upload receipt.

They need devices running the older apps.

**Real editors on devices.** Every row in section 5 lists what the harness can't show: dialogs, review screens, notes, prompts and rule forms on each app. Those are for the lead's device pass.

**Windows.** Nothing ran on Windows. The plan's Windows runner remains to do.

**Sync-merge regressions** (section 9) are flagged, not fixed. They have not been profiled.

## 9. Defects found

1. **X13: a race drops a real payment (brief 01, sync merge).**
   - Device A records a 15000 part payment (`partial-car-transfer`, 2026-10-17, occurrence `car-transfer`/2026-10-18). Offline, device B posts the full 35000 for the same occurrence.
   - The merge raises `coverage/car-transfer/2026-10-18` plus a `transaction/loan-charge:…/amount` conflict.
   - Either answer keeps only the chosen side's payment. Keeping local gives `scheduled:car-transfer:2026-10-18 -35000` and one charge; the 15000 transfer is gone from both devices.
   - It happens both when B's posting is the schedule's own (Apply schedules) and when someone enters it by hand (`loanRecordPayment` with the occurrence, `full-car-transfer`).
   - The plan's X13 says "Preserve both real payments in a race". loan-records.md "Atomic merge" item 3 says "Permit distinct confirmed partial transfers" and "Never deduplicate merely by period".
   - `coverage()` treats a whole posting plus any partial as over-claimed and discards the rejected side's transactions. I did not change it: that is not my brief.
2. **Sync merge is 28–44% slower than baseline `a58384ea` on plain budgets** (representative, long-history and L11-plain; table above). Nothing else moved more than 8%.
   - Not profiled. Likely sources, from reading the code since the baseline:
     - in `sync_merge/funding.rs`: `coverage` (three sets of every transaction ID on every merge) and `loan_evidence` per record;
     - `Names::new` per side;
     - `loan_records::validate_merge` and `review_repayments`.
   - Commits 25267e25 and c7909a7e are the suspects.
3. **Labeled budgets, more than 20% slower than the same content unlabeled:**
   - sync merge, +50–63%;
   - saving a line on long-history, +27% (80 → 102 ms);
   - resolving lines, ×2.2–2.4 (small in absolute terms: 1.2 → 2.9 ms);
   - payee projection on long-history, +22%.

   All are well within the L11 bounds. Flagged as the brief asks, since they exceed 20%.
4. **Local Worker sign-in limit.** The local Worker's sign-in limit stops a harness that signs in more than about a dozen accounts from 127.0.0.1. The new harness clears local `rate_limits` before each account. This is not a product defect, and it is noted for anyone adding scenarios.
