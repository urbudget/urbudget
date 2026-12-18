# Engineering report · December 2026 release candidate (Requests 35, 36, 57, 58, 59)

> **18–19 Dec 2026:** the release now also carries Search UrBudget (Request 57), the Mac's Start month field (Request 58) and target changes from a later month (Request 59). §1 names the final candidate, `c6ac37ec`; §2 has a section for each request; §4.1b and §4.9b have the final candidate's suites and CI; §6 has the storage note; §8 adds what is still open. The 92-check matrix (§3) is December's; Search's S01–S15 are in the [Search tracker](../2026-12-17-search-review/tracker.md).

[Tracker](tracker.md) · [Plan](2026-12-17-urbudget-implementation-plan.md) · [Release checks](reports/release-checks.md) · [Gemini handoff](gemini-handoff.md) · [Post-localization checklist](post-localization-checklist.md)

This report covers deliverables 2–7 of the [prompt's §9](2026-12-17-opus-5.5-implementation-prompt.md), plus the candidate (item 1). Items 8–10 (inventory, Gemini handoff, checklist) are another agent's.

**How to read it:**

- **Sources.** Every file was read at `6da3067f`, the tip of `lead/merge` when this report was written. `tracker.md` last changed at `c59403ff`; since then `lead/merge` gained only the Gemini handoff, the inventory and the checklist's language-check counts.
- **Commits.** Each figure names the commit it was measured at. When this report quotes the tracker or a report, the figure is that file's, not a new measurement.
- **Nothing was built or run for this report.** The only commands were read-only: `git log`, `git diff --stat`, `git grep` for test names, and a listing of the git-ignored capture folder (§7).
- **Where sources disagree,** both figures are given. [Appendix A](#appendix-a-evidence-that-is-thin-stale-or-contradictory) collects these places.
- **Privacy.** All examples are synthetic. Requests are named by number only.

---

## 1. Candidate

| Item | Value |
| --- | --- |
| **Candidate** | **`c6ac37ec`** (`c6ac37ec565a905add59f57322dc16a4c18cd3bb`), on `lead/merge`, filled in by the lead on 19 Dec, the same as [gemini-handoff.md](gemini-handoff.md) §1. The full suites ran on it (§4.1b): Rust, desktop and Tauri at `e0a267b5`, whose code differs from `c6ac37ec` only in two Android and two iOS files, then Android and iOS again at the fixes. December's own candidate was `79a1dda9` (§4.1a). |
| Baseline for comparison | `6353eee2`. This is the merge of PR #105 (12 Dec 2026), which all three released apps' tags point to: `desktop-v1.0.20`, `ios-v1.0.10` and `android-v1.0.11`. It is the base for review 7, Android lint at base, the older `sync_qa` builds, the consolidated inventory and the Gemini handoff. |
| Plan's reviewed baseline | `a58384ea`. `main` at the start was `6d88dc5d`, which differs only in `docs/` ([tracker.md](tracker.md), Baseline). The tracker's baseline suites ran at `6d88dc5d`; see §4.1. Review 7 counts 26 commits between `6353eee2` and `a58384ea`. Both are ancestors of the candidate line. |
| Integration branch | `lead/merge`. The tracker's Baseline table calls it `claude/release-2026-12-integration`; locally that name points at `c59403ff`, on the same line. |
| Heads | `c59403ff` when this report started. `6da3067f` when it was written: the Gemini handoff draft, docs only. |
| Size against the baseline | `git diff --stat 6353eee2 c6ac37ec`: 1,062 files, +196,688 / −8,451, in 831 commits. Outside `docs/`: 761 files, +152,932 / −8,438. (December alone, at `c59403ff`: 691 files, +124,372 / −7,337.) |
| Search (Request 57) | Built on `lead/search`, with its own tracker, and merged into `lead/merge` after the owner decided on 18 Dec that everything releases together (superseding "Nothing from search enters `lead/merge`", 17 Dec). `lead/search` is fast-forwarded to `lead/merge`. |

**What was pushed, and why.** The owner approved pushing `lead/merge` and `lead/search` (not `main`) so that GitHub CI could run the iOS, desktop and sync workflows (tracker, Decisions, "Pushing the working branches", 2026-12-17).

- The lead pushed `lead/merge` at `2ee226f7`. The CI runs are in tracker log row "GitHub CI on the pushed `lead/merge` `2ee226f7`".
- Later the lead pushed `lead/merge` at `58dc6992` and `lead/search` at `3526a689` (tracker log, Xcode 26.6 fix row).
- The local remote-tracking ref `origin/lead/merge` is at `58dc6992`, so the tracker, handoff and inventory commits after it are not pushed, as far as this checkout knows.
- `ios-native`, `app` and `sync-v2` were started by hand.
- `android-native` was not started, because it uploads APKs to a public repository. Android checks stay local.

**What was not done:**

- No build was published.
- Nothing went to any store.
- No service was deployed and no production flag was changed.
- `main` was not pushed: the local remote-tracking ref `origin/main` is still `6d88dc5d`.
- No requester was contacted.
- Requests 35–56 stay `building` (tracker, Requests); Request 59 was set to `building` on 18 Dec, with the design doc in its details. Marking them shipped stays with the owner ([checklist §10](post-localization-checklist.md)).
- English review and translation wait for Gemini ([gemini-handoff.md](gemini-handoff.md)).

---

## 2. Summary of changes by assignment

Merges and their dates are in the tracker's [integration log](tracker.md#integration-log), and owners and statuses in its [Assignments](tracker.md#assignments). The Requests map is in [tracker.md](tracker.md#requests): 35 subcategories, 36 loan payoff, 37–56 one per account, bill and settings idea.

### 01 · Storage, sync and reconciled entries (F05)

- **Merged:**
  - wave 1 at `511d31d2` (head `72c19719`);
  - wave 2a at `ebe1ed2f` (`edc89ff0`);
  - wave 2b at `1c45906d` (`fff99ce8`);
  - storage and sync integration at `6948e746` (`3df0533c`).
- **What changed:**
  - a single format floor (`format::required`);
  - storage protocol 4 and the adoption flow;
  - update-required access;
  - typed patches and edit review (`CONFIRM_RECONCILED:`, `STALE_PREVIEW:`; `CONFIRM_UPGRADE:` was removed on 19 Dec, when upgrades became silent: §2, "Format upgrades and the sample");
  - F05 reconciled-entry protection;
  - sync merge of labels, funding, periods, payees and rules;
  - cloud protocol 2 handling;
  - YNAB repair;
  - client prompts, guarded Undo and conflict views.
- **Main paths:**
  - Rust: `crates/urbudget-core/src/{format,edit_review,reconciled,store,sync_storage,patch,budgets,sync_merge,import_sync}.rs` and `sync_merge/{labels,funding,periods}.rs`; services `cloud/v2.rs`, `cloud/sync.rs`, `runtime.rs`, `assistant/proposals.rs`.
  - Desktop: `EditReview.tsx`, `useBudget.ts`, `SyncConflicts.tsx`, `BudgetDialogs.tsx`, `patch.ts`.
  - iOS: `Core/BudgetPatch.swift`, `Core/EditReview.swift`, `BudgetStore.swift`, `LibraryView.swift`.
  - Android: `BudgetPatch.kt`, `EditReview.kt`, `ui/EditReviewDialog.kt`, `BudgetRepository.kt`, `SqliteBudgetStorage.kt`, `ui/CloudScreen.kt`.
  - Shared fixture: `shared/fixtures/patch-cases.json`.
- **Decisions:**
  - Schema floor source: the tracker's Decisions.
  - A budget marked mid-session (A2-F1): the lead's decision.
  - Restore and first adoption (A2-F3): the owner chose to keep restore a trusted, silent upgrade. On 19 Dec every upgrade became silent.
  - A declined review's message on every client: `61b51890`, `058bca24`.
- **Rows:**
  - X13-sync: fixed in `794e6b80`.
  - QA-merge-speed: fixed in `dc76235d`.
  - A2-F1, A2-F2 and A2-F4: fixed in `9d486934`.
  - A2-F5: fixed in `221ff0e7`.
- **Reports:** [01-wave1](reports/01-wave1.md), [01-wave2a](reports/01-wave2a.md), [01-wave2b](reports/01-wave2b.md), [01-wave3](reports/01-wave3.md).

### 02 · Accounts and payment sources (C01–C06, B05, X20)

- **Merged:** `b68210d6` (head `ea7a1145`).
- **What changed:** new `crates/urbudget-core/src/accounts.rs`, with account sections, signed opening balances, the card payment source, eligibility for loan details and the B05 purchase account. Fixture `shared/fixtures/accounts.json`.
- **Open items it handed on:**
  - lifecycle impact: engine to 05 wave 2, client display to 01 wave 2b;
  - card-payment revision from clients: 01 wave 2b;
  - competing-name review: 01 wave 2a, which no 01 report mentions (Appendix A).
- **Report:** [02-wave1](reports/02-wave1.md).

### 03a · Subcategories, split identity and entry (Request 35)

- **Merged:**
  - part 1 at `62c6b80b`;
  - part 2 at `a34aead3` (B01/B04 provenance);
  - wave 2 at `e0ce64f1`;
  - editors and reports integration at `7e3cf2a3`.
- **Main paths:** `subcategories.rs`, `split_identity.rs`, `payee_choice.rs`. Fixtures: `subcategories.json`, `subcategories-expected.json`, `payee-choices.json`.
- **Decisions:**
  - Loan reshaping moved to 06.
  - At `7e3cf2a3`, the phones treat `STALE_PREVIEW:` as a review only when the edit carried a review's key. This settles the overlap between 03b and 01.
  - Schedule posting never runs payee rules (lead).
- **Reports:** [03a-part1-wave1](reports/03a-part1-wave1.md), [03a2-wave1](reports/03a2-wave1.md), [03a-wave2](reports/03a-wave2.md), [03-wave3](reports/03-wave3.md).

### 03b · Payee rules, refunds, reimbursements and conversion

- **Merged:** `574db9b2` (head `19378ca9`, 11 commits).
- **Main paths:** `payee_rules.rs`, `reimburse.rs`, `category_replace.rs`; client follow-ups in the wave-3 integration.
- **Decisions:**
  - Payee rules and money marked Ready to Assign (R4-F2, fixed by the lead in `a7ee38df`).
  - Sync merge of payees and rules went to 01's integration.
- **Report:** [03b-wave2](reports/03b-wave2.md).

### 04 · Bank files, SimpleFIN and Android messages

- **Merged:** wave 2 at `13468853`; imports integration at `051f3a42`.
- **What changed:** B03 match evidence, review UIs, the reviewed SMS wrapper (`assistant/sms.rs`), and rules and refund evidence.
- **Lead fixes:**
  - duplicate Android string names in `76ed94db`;
  - R4-F1 (`bank_import::apply` keeping a child on a transfer) in `a7ee38df`.
- **Handed to 06:** import loan questions and the fee/escrow statement split.
- **Reports:** [04-wave2](reports/04-wave2.md), [04-wave3](reports/04-wave3.md).

### 05 · Scheduled bills and loan posting (Request 36)

- **Merged:**
  - wave 1 at `fba40d08`;
  - wave 2 at `b7d12107` (head `87ac10fd`);
  - loan write boundary (review 3) at `d752278c`: `3b33a5b0`, `2570f6fc`, `dd2ee5ce`.
- **What changed:**
  - calendar context, loan records, charges and the classifier, occurrences, timeline and reads;
  - twelve typed loan writes, planned charges, lifecycle impact and `sections.loans`.
  - Fixture `shared/fixtures/loan-writes.json`.
- **Decisions:**
  - `uses_new_records` was removed, so the format is the one floor.
  - Callers pass only new payment IDs to charge generation (tracker, Assignments).
- **Rows:**
  - A3-3 (critical): fixed in `3b33a5b0`.
  - A3-4: fixed in `2570f6fc`.
- **Reports:** [05-wave1](reports/05-wave1.md), [05-wave2](reports/05-wave2.md), [05-review-fixes](reports/05-review-fixes.md).

### 06 · Loan planning and repayment screens (Request 36)

- **Merged:**
  - first pass at `ced7ade5`, plus `818cac36` (the XcodeGen project);
  - wave 2 at `cac1055e`: waivers, `loanAllocate` at entry, repair actions, the phones' Forecast → plan, form state, A3-1/2/5/6/7/9 and A5-04…08;
  - the loan figure fixes A6-F8 and A6-F74 at `ee411349` (`28866f45`).
- **Main paths:** `loan_views.rs`, `ios/…/LoanPayoffViews.swift`, `android/…/ui/LoanPayoff.kt`; fixture `shared/fixtures/loan-payoff.json`.
- **Decision:** "interrupted edits recoverable" means retry-safe saves and form state that survives backgrounding, rotation and folding. It does not mean a half-typed form kept across a restart (lead, 17 Dec).
- **Reports:** [06-wave2](reports/06-wave2.md), [06-wave3](reports/06-wave3.md), [visual-fixes-loans](reports/visual-fixes-loans.md).

### 07 · Funding, Quick assign and Forecast

- **Merged:**
  - wave 1 at `4fb86624` (F11, B06, F08);
  - wave 2 at `bf4ea282` (effective target, reservations, Quick assign loan stages, B02);
  - review 1 fixes at `a428aa3a`: `e55ce022` for R1-01…04, `d57e4a56` for A3-8, `4291eef0`.
- **Main paths:** `forecast_treatment.rs`, `quick_assign.rs`, `funding.rs`. Fixtures: `forecast-due-now.json`, `loan-funding-x14.json`.
- **Decision:** R1-04, one outflow for a planned loan (Forecast reason "loan"). Released apps show a hidden-category line for the new reason until they update.
- **Left minor:** see §8.
- **Reports:** [07-wave1](reports/07-wave1.md), [07-wave2](reports/07-wave2.md), [07-review-fixes](reports/07-review-fixes.md).

### 08 · Reports, saved views and read tools

- **Merged:**
  - wave 1 at `1dc77e4c`, with fix `1f7d5128` (the spending visitor and F07 saved views);
  - wave 2 at `fbf2d483`: breakdown, selector, CSV, report origin, assistant and MCP reads, `project_loan`.
- **Main paths:** `crates/urbudget-core/src/spending/breakdown/`, `crates/urbudget-services/src/assistant/tools/labels/`, `assistant/mcp.rs`; desktop `reports/Subcategories.tsx`; phones' saved views.
- **Reports:** [08-wave1](reports/08-wave1.md), [08-wave2](reports/08-wave2.md).

### 09 · Weekly reminders and the widget snapshot contract (wave 1)

- **Merged:** `7f6faf8b` (F18 reminders, F19 bill window, B08 overdue date, snapshot contract).
- **Two defects it reports as "not fixed" are not in the tracker** ([09-wave1](reports/09-wave1.md) §9):
  - iPhone's Needs you all-clear text claims the bills have their money even when bill nudges are off.
  - Android's `ComingUpWidget` lists `data.upcoming` without Next bill's date filter. [09-wave2](reports/09-wave2.md) §9 repeats this one as still open.

### Widgets (09 wave 2) and the shopping run

- **Merged:** 09 wave 2 at `b22788d6`: reservations, occurrences, The usual pair, X17.
- **Lead fix:** `20b58fc9` lists `WidgetMore.swift` in `project.yml`.
- **Review 7 fix:** A7-F1, the widget snapshot works out the month once, in `d4bfd998`, merged at `15e5cd56`.
- **Shopping run privacy (P-shopping-run):**
  - fixed in `e3bb4260` (iPhone) and `e373b7d6` (Android), merged at `435623ca`;
  - the integration log has no row for this merge.
  - It follows the owner's decision of 17 Dec (tracker, Decisions); [report](reports/shopping-run-privacy.md).
- **Still open on Android:** what the lock screen shows (§8, risk 1).

### 10 · Amount privacy (F16)

- **Merged:** wave 1 at `b8201034`.
- **Privacy sweeps of the new surfaces:**
  - desktop at `7e7a56bc`: 42 surfaces, 7 leaks fixed;
  - Android at `749534f6`: 133 surfaces, 27 visible leaks and 56 screen-reader fixes;
  - iOS at `ebdc3d75`.
- **Tests added by the sweeps:** desktop 32, iOS 10 (`AmountPrivacyTests`), Android 11 (`PrivacySweepTest`) (tracker log).
- **Still to do:** the final audit (brief step 5) comes after translation ([checklist §8](post-localization-checklist.md)).
- **Reports:** [10-wave1](reports/10-wave1.md), [10-sweep-desktop](reports/10-sweep-desktop.md), [10-sweep-android](reports/10-sweep-android.md), [10-sweep-ios](reports/10-sweep-ios.md).

### Help and guide

- **Merged:** `14a097da`, plus `174ae0a4` (guide: iPhone What if).
- **What changed:** subcategory help and links, the assistant guide, Explain this number, and check-in for loans. 115 Rust keys are in `inventory/help.md`.
- **Lead decision:** the help agent's observations are not release defects.
- **Report:** [help-wave3](reports/help-wave3.md).

### QA tooling

- **Merged:** `35506086`, plus the lead's `337ba749` (reimbursement invariant compared by outcome).
- **What changed:**
  - an accounting invariant;
  - performance tests before and after (L11 in `desktop/src-tauri/tests/performance.rs`);
  - the labeled QA budget;
  - `web/scripts/sync-v2-checks.mjs`, with `--old` builds of the released apps.
- **What its first run found:** X13 failed and sync merge was 28–44% slower. Both were fixed (§6).
- **Report:** [qa-tooling](reports/qa-tooling.md).

### Search UrBudget (Request 57)

Built on `lead/search` and merged into `lead/merge` when the owner decided on 18 Dec 2026 that everything releases together. The [Search tracker](../2026-12-17-search-review/tracker.md) holds the S01–S15 matrix with the engine (R), desktop (D), iPhone/iPad (I) and Android (A) columns; each column's report is in `docs/plans/2026-12-17-search-review/reports/` (`checks-engine.md`, `checks-desktop.md`, `checks-desktop-window.md`, `checks-ios.md`, `checks-android.md`).

- **One matcher.** The register's search on every client and app-wide search use the engine's matcher (`search/matcher.rs`) and its index; the 64 shared cases in `shared/fixtures/search-register.json` run on all four.
- **Fixes from the checks:** the engine's named-account reading, Did you mean on free words only, `requiredOn`/`withoutBudget` in the registry, groups' totals counting a lifted best match, dated attention links (Needs a category, Unapproved, Flagged), snooze and forecast treatment with a category, unnamed scheduled payments; desktop answers, links and anchors, the Budget page's state after a trip; iOS's hang from a drill-down, newer saved views, language switches in order, Back keeping the page, Escape; Android's midnight, the focused receipt through the shared matcher, Ctrl+K over an editor, Escape, Due within, typing after coming back.
- **Saved views:** a view with fields or chip kinds a client doesn't know is a newer version's on every client: listed, never sent to the matcher, never rewritten (`register-contract.md` §4).
- **Open:** see §8 and the Search tracker (S05/S15 on the desktop, the 12 locales, screen readers, thumb reach).

### Start month on the Mac (Request 58)

The desktop target editor's Start month uses the month field (`desktop/src/ui/MonthInput.tsx`), so a target can start in a later month and earlier months aren't flagged. Request 59 covers the other half.

### Target changes from a later month (Request 59)

Design: [target-changes.md](target-changes.md). Reports: `reports/target-changes-{engine,desktop,ios,android}.md`.

- **Engine:** an optional `targetChanges` list on the category, advisory like F11's `forecastTreatment` (no schema raise); `target_changes::for_month` gives each month its version, and every read of a target for a month goes through it (the engine report lists each read); the month row's `targetChange`; the `setTargetChange` and `removeTargetChange` workflow actions; the assistant reads and sets the month's version. `shared/fixtures/target-changes.json` (9 cases) runs on the engine and all three apps.
- **Apps:** each editor edits the version in effect in the month shown ("From January 2027", Remove this change), lists Changes ahead, and adds a change from a later month; Remove target takes the changes with it and says how many. Not offered on linked loan goals or card payments.
- **Checked on screen:** the desktop review copy (December keeps 1,650.00, January asks for 1,800.00; Arabic), Android (English, Arabic) and iPhone/iPad (English, Arabic, the largest text size): `captures/target-changes-ios/` and the Android report's captures.
- **Known limit:** two devices that each add a different month before syncing make one conflict on `category/<id>/targetChanges`, answered with one side's whole list (as F11's field).

### Format upgrades and the sample (owner's decision, 19 Dec)

The owner, after seeing the sample budget ask to upgrade before its first subcategory: "just upgrade silently, and first time users should have the proper db schema." Merged at `bec4241b` (engine), `1b0ea4f8` (sample) and `8e678947` (apps and help).

- **No upgrade prompt.** An edit that needs budget schema 3 / storage protocol 4 (a first subcategory, a payoff plan, protected loan metadata, reconciled-entry protection) commits without asking. It still makes and verifies a backup first and adopts the format in the same transaction; a low disk or a missing backup still leaves the old file; Undo still never downgrades. `CONFIRM_UPGRADE:`, `Needs::Upgrade` and the engine's message are gone. The review still reports `upgrade` (it is part of the preview key); the apps ignore it. The reconciled-entry approval (F05) and `STALE_PREVIEW:` are unchanged.
- **New budgets start at 3/4.** `Budget::brand_new()` (`NEW_BUDGET_SCHEMA = 3`) for every budget made from nothing: blank, template, setup, the phones' `defaultBudget`, the sample and Practice, YNAB API and file imports, fresh start, and the desktop's `newBudget()` and Welcome. A file or budget that says no schema still reads as 2 (`ABSENT_BUDGET_SCHEMA`); existing files, downloads, restores and copies keep theirs until an edit needs 3.
- **Apps and help.** The upgrade and "move to the new sync" parts of the edit review are removed on all three apps, with 52 English strings (desktop 17, Android 18, iPhone 17; none had translations). The assistant guide says the budget updates itself and other devices need the newer UrBudget to keep editing it. Inventory: `inventory/never-synced-upgrade.md` (engine message), `inventory/no-upgrade-prompt.md`.
- **The sample.** Groceries has Fresh food (the weekly shop) and Pantry (a new "Spice market" purchase), with the second market trip left as No subcategory; Dining out has Dinners and Lunches (a new "Lunch near work"). Both new purchases are on the Everyday account, so every other figure, and Gifts as the one overspent category, stay as they were. Subcategory IDs start with `sc-sample-` (the engine requires `sc-`); purchase IDs keep `sample-`, which Learn uses. Inventory: `inventory/sample-subcategories.md` (six names).
- **Consequences.** A released app on another device can only read a new or upgraded budget until it updates (`UPDATE_REQUIRED:`). A legacy sync-1 account can't upload a new budget until it moves to the new sync: `seal_budget` refuses schema 3 and its sync note says to move. The Worker stores ciphertext and never reads the schema, so no deploy is needed for this.

### The lead's integration work

- **Merging:**
  - every merge in the tracker's integration log, with conflicts resolved by union or by hand;
  - semantic fixes, for example 08's `subcategoryId` in 03a's figures test;
  - `bridge.ts` exports that ask while hidden;
  - phones' `STALE_PREVIEW:` handling.
- **Reviews and their fixes:**
  - Review 1 (financial) → 07's review fixes, at `a428aa3a`.
  - Review 2 (storage) → `9d486934` (`114fc900`, `870765c4`, `2a959e6d`) and A2-F5 at `221ff0e7`.
  - Review 3 (loans) → 06 wave 2, the write-boundary fixer and the funding fixer.
  - Review 4 → `a7ee38df`.
  - Review 5 → `ba20075f`, plus `058bca24` (Android Try again).
  - Review 6 (visual) → four fixers (§7).
  - Review 7 → `15e5cd56`.
- **Lead fixes and smaller merges:**
  - `dcb6e80c`: the desktop loan register crash;
  - `65a4f195`: P-posted-scan (occurrence reads);
  - `86e575a4`, `d4f4617d`, `78fbccc2`: the Reimburse redesign (U-reimburse);
  - `3a713542`: V-record-wait;
  - `87c5d9de`: visual observations;
  - `07f682ed`: I-ios-catalog, 396 missing iOS keys added in English;
  - `25e9cbbe`: localization fixes (whole sentences, plurals, split keys);
  - `7913f202`: release checks;
  - `58dc6992`: the Xcode 26.6 type-check fix (`fb0483f5`, R-xcode-26).
- **Gemini handoff:** at `6da3067f`.

---

## 3. The 92-check acceptance matrix

**Counts (this report's mapping, from the tracker's statuses at `c59403ff`):**

| Status | Count | Tracker status |
| --- | ---: | --- |
| passed | 54 | passed (54) |
| partly | 19 | unexecuted |
| native-only | 19 | unexecuted |
| failed | 0 | failed (0) |
| not run | 0 | blocked (0); no check has no part run |
| **Total** | **92** | 54 passed + 38 unexecuted |

**The mapping rule.** No status is raised above the tracker's.

- **passed:** the tracker says passed. By its policy (Decisions, "Check status policy"), that means the whole check ran green in automated tests on the platforms named. Device and visual parts are listed as left; they are in §5.
- **partly:** the tracker says unexecuted, and at least one part that could run in automated tests on a host (Rust, a client unit suite or the sync harness) has not run or is not built.
- **native-only:** the tracker says unexecuted, and every part it still lists needs one of these:
  - a device or emulator;
  - an on-screen or visual step;
  - a screen reader;
  - an older app's screens;
  - the cross-device walkthrough.

**What a named test proves.** Every Rust, desktop, Android JVM and iOS test named below was in the lead's suites at `58dc6992`, where every failure was a translation check (§4.1). So each named test passed there too. Four kinds of check are not in those suites:

- the Tauri L11 timings, ignored by design;
- the sync harness (`sync-v2-checks.mjs`), whose latest run is [release-checks](reports/release-checks.md) step 6 at `faa2781d`, with the released builds;
- Android instrumented tests, never run apart from one class (§5.3);
- the iPad suite at the candidate. It last ran on the iOS visual fixer's branch, merged at `a84dcc6c`.

"Rev" is the revision in the tracker's row. "(agent)" means the agent's own run.

| Check | Status (tracker) | Evidence (rev) | What's left · notes |
| --- | --- | --- | --- |
| A1 | passed | Rust `a1_a_legacy_budget_loads_saves_and_calculates_as_before` (`subcategories/tests.rs`); shared fixture on desktop, Android and iOS unit (`62c6b80b`, agent) | Nothing listed. The row's revision predates the CSV (08) and the editors (03a wave 2); the test still runs. |
| A2 | passed | Rust `a2_a3_a4_match_the_hand_computed_figures`; Android `a2AndA3ReadOnTheBudgetAsTheParentsFiguresOnly`, iOS `testA2AndA3ReadOnTheBudgetAsTheParentsFiguresOnly` (`7e3cf2a3`, agent) | Nothing listed. |
| A3 | passed | Same tests as A2; the cash case is engine only (`7e3cf2a3`, agent) | Nothing listed. |
| A4 | passed | Rust `a4_rows_lines_and_selectors_match_the_shared_expected_figures` (`spending/breakdown/tests.rs`); desktop "A4/X11: shows Food…" (`reports/Subcategories.test.tsx`); Android `a4FoodsLinesShowTheirPathsAndARowNarrowsThem`; iOS `testA4FoodsDrillShowsPathsAndARowNarrowsIt` (`fbf2d483`, agent) | [08-wave1](reports/08-wave1.md) cites `a4_every_dimension_exposes_line_keys_and_subcategories`, which no longer exists. |
| A5 | **native-only** (unexecuted) | Engine passed; stale money back never reviewed on any client (`7e3cf2a3`, agent; [03b-wave2](reports/03b-wave2.md)) | Legacy Choose, markers, cancel, undo and redo on each client's screens. |
| A6 | passed | Rust `ties_go_to_the_first_child_and_category_shares_match_the_legacy_split` (`reimburse/detail_tests.rs`) (`574db9b2`, agent) | **Thin:** the row lists desktop, Android and iOS, but names no client test. |
| A7 | **partly** (unexecuted) | Desktop "A7: a line…" (`reports/Subcategories.test.tsx`) (`fbf2d483`, agent) | Tracker: "phone parts not separately tested". **Contradicted:** [08-wave2](reports/08-wave2.md) names Android `RegisterIndexTest.a7ACategoryAndItsChildMatchOnOneLineOnly` and iOS `SavedViewsTests.testACategoryAndItsChildMatchOnOneLineOnly`, and both exist at `6da3067f`. The lead decides whether they close A7. The Rust `a7_split_lines_…` that 08-wave1 cites no longer exists. |
| A8 | passed | Rust `a8_rename_archive_and_restore_a_child_used_by_a_schedule_then_post_it`; desktop UI; phone helpers (`e0ce64f1`, agent) | Nothing listed. |
| A9 | passed | Rust `a9_a_refund_only_month_is_negative_and_an_excluded_parent_shows_nothing`; desktop (`fbf2d483`, agent) | Rust and desktop only; the phones aren't in the row. |
| A10 | passed | iOS `testA10ClearAndAnotherParentLeaveNoChildBehind`, Android `a10ClearAndAnotherParentLeaveNoChildBehind`, desktop "A10 on the desktop…"; delete with replacement (03b) `replacing_funded_coffee_moves_the_money_the_same_way_with_or_without_the_label` (`7e3cf2a3`, agent) | Nothing listed. |
| A11 | passed | Rust `a11_additions_disjoint_edits_competing_labels_clears_and_renames_settle_without_asking`, `a11_two_devices_converge_after_two_further_syncs`. Harness A11 PASS: at `35506086` (row), and again at `faa2781d` (2.2 s, release-checks). | Note display on each app: "visual review". Review 6 doesn't record A11 by ID. |
| A12 | **partly** (unexecuted) | Merge side passed (`ebe1ed2f`, agent) | The import match parts, "with 04": no 04 report mentions A12. |
| A13 | **native-only** (unexecuted) | Rust `the_preview_counts_and_names_what_the_apply_changes` (`payee_rules/tests.rs`); iOS `PlanningTests.testRulePreviewsCountWhatReapplyingChanges`; desktop (`574db9b2`, agent) | Android against the real engine. Android's JVM tests use a stand-in, so this needs an instrumented run (§5.3). |
| A14 | passed | Rust `a_category_used_only_by_plans_or_defaults_is_not_deleted_as_unused`; iOS `testA14HidingTheParentKeepsEveryLinesPairAndPath`, Android `a14HidingTheParentKeepsEveryLinesPairAndPath` (`7e3cf2a3`, agent) | Nothing listed. |
| A15 | **partly** (unexecuted) | Harness A15 PASS: at `35506086` (row), and again at `faa2781d` (4 s, older builds v1.0.10 and v1.0.20). Review 2's `--only A15 --old` passed. | Orphan repair: "no repair action exists in this build" (release-checks). This is missing behaviour, not a device step. |
| A16 | **partly** (unexecuted) | Desktop "A16 full form / inline / schedule…" tests; label-only change and split identity after collapse (`e0ce64f1`, agent) | Resizing is unexecuted. The plan's A16 also asks for it. |
| A17 | passed | Rust `an_explicit_rules_child_fills_only_an_added_rows_empty_line` (`bank_import.rs`); Android unit (`051f3a42`, agent) | Nothing listed. |
| A18 | passed | Rust `a_banks_own_categories_give_no_category_and_no_subcategory` (`tests/bank_files.rs`) (`051f3a42`, agent) | Nothing listed. |
| A19 | **partly** (unexecuted) | Harness A19 PASS: at `35506086` (row), and again at `faa2781d` (3.5 s, older = v1.0.20). Review 2's `--old` run passed. | Clearing an incompatible child when a rule moves, in each app's rule form. The plan asks for "explicit clear on each phone". |
| A20 | passed | Rust `a20_a_label_only_schedule_edit_persists_after_restart_and_posts_once`; services `a20_a_proposal_moving_a_labeled_schedule_to_another_parent_leaves_no_stale_detail`; desktop "A20 schedule…" (`e0ce64f1`, agent) | Nothing listed. |
| A21 | **native-only** (unexecuted) | iOS `testA21TheRegistersScopeFollowsItsDatesAndARenameLeavesNoStaleChoice`, Android `a21TheRegistersScope…` (`7e3cf2a3`, agent) | Report → register → editor → Back, on devices. |
| A22 | passed | Rust `the_usual_takes_only_the_explicit_active_pair_and_a_tap_checks_it_again` (`widgets.rs`); Android `UsualPurchasesTest.aUsualKeepsItsSubcategoryOnlyWhileItStillHolds`, on the stand-in engine (`b22788d6`, agent) | **Thin:** the archived case is Rust only. |
| A23 | passed | Rust `a_deposit_near_the_line_limit_keeps_detail_reduces_it_or_refuses`; iOS `testMoneyBackNearTheLineLimitAsksBeforeReducingDetail`; desktop on a mock (`574db9b2`, agent) | Android isn't in the row. Review 5's A5-03 (Android's notice gave the line count, not 100) was fixed later, in review 5's fixes (`ba20075f`), after the row's revision. |
| A24 | passed | Rust `a24_zero_lines_offsetting_activity_accounts_and_empty_intersections_agree_everywhere`; desktop "A24: no rows, and no read…" (`fbf2d483`, agent) | Nothing listed. |
| A25 | passed | Rust `a25_the_csv_keeps_invariant_two_decimal_amounts_and_protects_formula_like_text` (`fbf2d483`, agent) | **Thin:** Rust only. |
| A26 | passed | Rust `a26_status_taps_keep_the_fast_path_and_a_stale_choice_never_rides_a_new_category`; services `a26_proposals_keep_or_drop_a_transactions_subcategory_and_never_set_one` (`e0ce64f1`, agent) | Nothing listed. |
| A27 | passed | Harness A27 PASS: at `35506086` (row), and again at `faa2781d` (1.1 s). Rust, desktop (mock), iOS (FFI). | **Thin:** the harness doesn't exercise the opt-in conversion (row and release-checks). |
| A28 | **partly** (unexecuted) | Rust `a28_a_conversion_merges_with_the_other_devices_edits_without_assigning_twice`, `a28_cancel_changes_nothing_and_undo_and_redo_move_the_whole_conversion`; services `a28_a_conversion_merges_once_with_the_other_devices_edits_on_protocol_1` (`6948e746`) | A protocol 2 scenario: none exists ([01-wave3](reports/01-wave3.md) §8). Also cancel and redo on screen. |
| A29 | passed | Five `a29_*` tests, including `a29_payee_and_rule_pairs_are_reviewed_as_complete_pairs` and `a29_payee_and_rule_pairs_sync_whole_on_protocol_1`. Harness `--only A29` PASS at `6948e746` (row), and again at `faa2781d` (1.7 s). | Nothing listed. |
| A30 | **partly** (unexecuted) | Rust `a_confirmation_the_budget_moved_past_is_stale` (`reimburse/detail_tests.rs`); desktop; iOS (`574db9b2`, agent) | Android and Tauri "compiled, not driven". |
| A31 | **native-only** (unexecuted) | Android unit: restore, sort, regroup, partial submit and the picker (`051f3a42`, agent) | A device run. |
| A32 | passed | Rust `a32_category_payee_and_day_give_the_same_lines_and_children_resolve_by_their_own_parent` (`fbf2d483`, agent) | **Thin:** the clients are "code level" (row). |
| A33 | passed | Services `a33_setup_report_search_and_payee_history_give_the_a4_figures`, `a33_the_subcategory_scopes_are_listed_and_answer_over_json_rpc` (`assistant/mcp.rs`) (`fbf2d483`, agent) | Nothing listed. |
| A34 | passed | Services `a34_scopes_that_dont_fit_are_refused_without_naming_a_label`, `a34_memos_selected_transactions_bank_texts_and_old_conversations_stay_parent_only` (`fbf2d483`, agent) | Nothing listed. |
| A35 | **partly** (unexecuted) | Services `a_settled_label_keeps_the_cloud_version_in_backups_once` (protocol 1) (`6948e746`). Harness A35 PASS at `faa2781d` (1.2 s, protocol 2). | Restore through the Backups screen (device). **Stale:** the row's "protocol 2 coverage pending" predates release-checks' protocol 2 A35 PASS. That run lists as not run the whole-version fallback with competing labels. |
| A36 | passed | Rust `a36_ids_are_allocated_checked_and_retried_without_duplicates` (`62c6b80b`, agent) | Nothing listed. |
| C01 | passed | Rust `c01_sections_membership_and_totals_match_the_fixture`; desktop "C01…"; Android `c01…`, iOS `testC01SectionsMembershipAndTotalsMatchTheSharedFixture` (`b68210d6`, agent) | Nothing listed. |
| C02 | **partly** (unexecuted) | Rust `c02_opening_balances_follow_the_mode_on_every_route`, `c02_signed_edits_and_imported_credit_are_never_flipped`; desktop "C02…"; iOS `testC02TheSignedOpeningMatchesTheEngineForTheSharedCases`; Android helper `c02…` (`b68210d6`, agent) | Android form tests. A sign-preview capture. |
| C03 | **partly** (unexecuted) | Rust `c03_a_card_is_paid_only_from_open_budget_cash_and_the_payment_is_not_income`, `c03_a_stale_choice_fails_before_any_change`; desktop "C03…"; iOS `testC03…`; Android helper `c03…` (`b68210d6`, agent) | The Android sheet. |
| C04 | passed | Rust `c04_moves_stay_within_a_section_and_keep_other_slots`; desktop "C04…" ×3; phones `c04…` (`b68210d6`, agent) | **Thin:** the row marks it passed although the YNAB refresh order is unexecuted. |
| C05 | **partly** (unexecuted) | Rust `c05_renaming_a_card_and_removing_its_limit_is_one_change_by_id`, `c05_close_reopen_and_type_changes_stay_within_the_kind`; desktop "C05…" (`b68210d6`, agent) | The competing-name sync review, assigned to "01 wave 2a": no 01 report mentions it. |
| C06 | passed | Rust `c06_only_a_real_tracked_debt_offers_new_loan_details`; phones `c06…` (`b68210d6`, agent) | Nothing listed. |
| L01 | **native-only** (unexecuted) | Engine and client parts: every entry point opens one plan form on the same quote; iOS `LoanPayoffTests.testTheScreensWordTheQuoteAndNeverGuessAPayoff` (`ced7ade5`) | The cross-device walkthrough: restart, sync, widgets. The row predates R1-01/R1-02 (`a428aa3a`) and A6-F8 (`ee411349`). |
| L02 | **native-only** (unexecuted) | Engine, including the "Missed period…" fixture case (06 `ca80f0cf`); client tests (`a428aa3a`) | An on-screen walkthrough (visual review). |
| L03 | **native-only** (unexecuted) | Engine; Record payment's allocation at entry on all clients (06 §2.2) (`a428aa3a`) | Screens (visual review). |
| L04 | **partly** (unexecuted) | Rust `a_gross_transfer_and_a_confirmed_principal_and_interest_split_leave_the_same_amount_owed` (`loan_timeline/tests.rs`); payment-lines sheet tests on all clients (`ced7ade5`) | A synced backdated case and second-sync convergence: a harness scenario, "with X13". |
| L05 | passed | Rust `l05_a_limited_quick_assign_covers_minimums_then_cards_then_the_extra` (`bf4ea282`, agent) | **Thin:** "client figures unit-tested", but no client test is named. |
| L06 | passed | Rust `limited_underfunded_funds_minimums_before_regular_targets_and_extras_last` (`funding/tests.rs`); desktop, Android, iOS (`bf4ea282`, agent) | Nothing listed. |
| L07 | **native-only** (unexecuted) | Rust `reshaping_a_loan_payments_lines_is_refused_until_a_remap_is_reviewed` (`split_identity.rs`); review of payment lines on all clients (`ced7ade5`) | Split, unsplit and convert, on screens. |
| L08 | **native-only** (unexecuted) | Rust `a_file_from_a_newer_app_is_only_read`; services `a_budget_from_a_newer_app_is_remembered_and_never_opened_for_writing` (`1c45906d`, agent). Since then, A2-F1's `a2_f1_a_newer_cloud_copy_mark_survives_a_restart` (services `tests/review_area2.rs`, merged `9d486934`). | Opening a newer file on a client. **Stale:** the row predates the A2-F1 fix. **Thin:** "clients hide Open" was checked in code only. |
| L09 | **native-only** (unexecuted) | Rust `subcategories_of_a_category_ynab_deleted_are_one_repair_choice` (`import_sync.rs`); services `protocol_1_refuses_to_publish_schema_3_but_syncs_the_rest` (`6948e746`) | Each client's display of the repair choice. Adopt, undo and restore on a second device. |
| L10 | **native-only** (unexecuted) | Engine; waivers, estimate removal and the repair answers (`loanRepairChoices`, `loanKeepCoverage`) on all clients (`a428aa3a`) | On screen (visual review). |
| L11 | **native-only** (unexecuted) | Tauri `l11_fifty_thousand_transactions_with_loans` (`desktop/src-tauri/tests/performance.rs`, ignored by design). At `35506086` on 50,611 transactions and 5 loans, all within bounds: month 45–48 ms, Quick assign 248–272, loan read 42–44, register edit 151–168 ([qa-tooling](reports/qa-tooling.md)). | Screen readers, right-to-left money, plurals and hidden balances. **Timings since then are only under load:** up to 1,240 / 1,442 ms, within bounds ([05-review-fixes](reports/05-review-fixes.md) §6); one failure at a load near 720 (Quick assign 3,026 > 3,000 ms), then a pass at a load near 150, 326 / 331 ms ([07-review-fixes](reports/07-review-fixes.md) §4). No quiet-machine run since (§5.6). |
| L12 | **native-only** (unexecuted) | Shared funding names every member; comparison order, ties, rates, fees and short limit tests (`ced7ade5`) | Detach, undo and closing and reopening the source, on screens. The row predates A6-F74 (`28866f45`), which changed the shared loan category's `scheduledExtra`. |
| X01 | passed | Rust `x01_distinct_features_on_two_plain_devices_converge_at_schema_3_and_f11_alone_stays_2`, `forecast_treatment_alone_keeps_schema_2_and_protocol_3`. Harness X01 PASS: at `35506086` (row), and again at `faa2781d` (2.4 s). | Dialog wording: visual review. |
| X02 | **native-only** (unexecuted) | Harness X02 PASS at `faa2781d` (2.7 s, protocols 2 and 1, older = v1.0.11); review 2's `--old` run | Old Keep local, joining later, an open SQLite connection and a pending receipt with an older build: "they need the devices" (release-checks). |
| X03 | passed | Four `x03_*` tests (`sync_merge/feature_tests.rs`). Harness `--only X03` PASS at `6948e746` (row), and again at `faa2781d` (1.4 s). | Nothing listed. |
| X04 | **partly** (unexecuted) | The loan disposition choice: Rust `a_funded_loan_category_needs_a_choice_and_keeps_its_payments_as_paid` (`574db9b2`, agent) | Saved-view repair and the F05 prompt. |
| X05 | **partly** (unexecuted) | Rust `x05_a_part_payment_matched_from_a_file_and_seen_again_leaves_300_due_and_one_charge` (`bank_import.rs`) (`051f3a42`, agent) | An SMS-specific run: the SMS review is modelled as a second import source. The row predates R1-01/R1-02 (`a428aa3a`), which name X05. |
| X06 | **native-only** (unexecuted) | Rust `x06_a_missed_december_bill_and_loan_payment_agree_with_the_forecast_target_and_reservations`, `x06_the_shared_forecast_fixture_on_the_widgets` (`b22788d6`, agent) | The "opens the correct occurrence" GUI step. |
| X07 | **partly** (unexecuted) | Brief 10 wave 1's tests (`b8201034`, agent) | Real VoiceOver and TalkBack. **Stale:** the row predates the privacy sweeps (`7e7a56bc`, `749534f6`, `ebdc3d75`), A5-01 (`9e29c537`: iOS `testEveryFileExportAsksFirstWhileAmountsAreHidden`, Android `everyFileSavedFromTheAppAsksFirstWhileAmountsAreHidden`) and review 6's 101 hidden captures. Its "new screens from other briefs" part may now be covered, but the row hasn't been re-assessed. |
| X08 | **partly** (unexecuted) | Engine part (`b7d12107`, agent) | The client and sync parts, "with 03a/01": no test is named. |
| X09 | **partly** (unexecuted) | Saved views: `savedViews.test.tsx`, `SavedViewsTest`, `SavedViewsTests` (`1dc77e4c`, agent) | The travel, check-in and widget parts (09). |
| X10 | **native-only** (unexecuted) | Existing suites unchanged on every merge (tracker log) (`ebe1ed2f`, agent) | Older published builds: only their `sync_qa` runtimes have run (release-checks), not the apps. |
| X11 | **native-only** (unexecuted) | A pinned month drills to its month and the child register on the phones (`7e3cf2a3`, agent) | Android state restoration and device Back. |
| X12 | **partly** (unexecuted) | Desktop "X12: a loan…" (`reports/Wealth.test.tsx`) (`fbf2d483`, agent) | The mobile rows ("06") are not recorded against X12. Also narrow widths, right to left, large text and toggling F16 while away. |
| X13 | passed | Rust `x13_a_full_posting_raced_against_a_part_payment_keeps_both_payments`; services `x13_a_raced_full_posting_and_part_payment_both_stay_on_protocol_1`; `a3_2_automatic_catch_up_holds_a_late_450_occurrence_for_review`; harness X13 PASS at `faa2781d` (2.7 s) | The row's "`--only X13,…` all PASS at `174ae0a4`" appears in no report; release-checks' later run supports it. |
| X14 | passed | Rust `x14_a_missed_january_needs_600_600_and_700_in_february_on_the_shared_fixture`; iOS `testX14…`, Android `x14…` (`bf4ea282`, agent) | **Stale:** A6-F74 regenerated the fixture (`28866f45`), after the row. The tests still pass at `58dc6992`. |
| X15 | **partly** (unexecuted) | Today equals the ledger; each open item once (`bf4ea282`, agent) | Automatic posting and bank-link confirmation are not driven. No test is named. |
| X16 | passed | Rust `a_match_is_suggested_only_within_three_days_and_with_the_merchant_said`, `an_unrelated_purchase_of_the_same_amount_ten_days_later_waits_for_a_choice` (`bank_import.rs`) (`13468853`, agent) | Nothing listed. |
| X17 | passed | Rust `x17_on_december_30_warnings_and_counts_follow_the_shared_funding` (`widgets.rs`) (`b22788d6`, agent) | Nothing listed. |
| X18 | passed | Services `undo_and_redo_of_a_protected_reconciled_change_are_reviewed_first` (`runtime.rs`); Android `EditReviewTest…`, iOS `EditReviewStoreTests…` (row). Harness X18 PASS at `6948e746` (row), and again at `faa2781d` (1.1 s). | On-screen review: visual review. |
| X19 | **native-only** (unexecuted) | Rust `x19_two_offline_links_to_one_category_are_one_choice_with_exact_outcomes`. Harness X19 PASS: at `35506086` (row), and again at `faa2781d` (3.4 s). | Cancel in the review, and the follow-up share edit, on 06's screens. |
| X20 | passed | Rust `x20_an_imported_tracking_card_keeps_its_type_and_no_loan_through_a_fresh_start`; desktop "X20…" ×2; phones `x20…` (`b68210d6`, agent) | A screen capture. |
| X21 | passed | Rust `two_fresh_starts_keep_identical_due_and_charge_facts` (`loan_timeline/tests.rs`). Harness X21 PASS at `6948e746`/`35506086` (row), and again at `faa2781d` (1.4 s). | Nothing listed. |
| X22 | **native-only** (unexecuted) | Rust `an_unmarked_payment_seven_days_early_is_asked_about_and_eight_days_is_principal`; the dated-ahead rule on all clients (`a428aa3a`) | The midnight rollover, on screen. |
| X23 | passed | Harness X23 PASS at `faa2781d` (3 s, older = v1.0.11). Review 2's `--old` run. Rust, services and clients (`35506086`). | The older apps' screens. |
| B01 | passed | All 24 scenarios of `shared/fixtures/payee-choices.json`, in Rust (`payee_choice.rs`), desktop (`payeeChoice.test.ts`), Android (`PayeeChoicesTest.everySharedScenarioRunsTheSame`) and iOS (`PayeeChoicesTests`); each loops over every scenario. Desktop UI tests too (`a34aead3`, agent). | The phone screens aren't driven. |
| B02 | passed | Shared fixture `forecast-due-now.json` on all four (`bf4ea282`, agent) | Nothing listed. |
| B03 | passed | The 210/120 balance example; no second debit on retry (`13468853`, agent) | Visual pending. |
| B04 | passed | The same scenarios as B01; the row-to-form hand-off on desktop (`a34aead3`, agent) | The phone screens aren't driven. |
| B05 | passed | Rust `b05_an_ordinary_purchase_starts_in_the_first_budget_account_cash_then_credit`; desktop "B05…" ×2; phones `b05…` (`b68210d6`, agent) | Nothing listed. |
| B06 | passed | Rust `b06_automatic_follows_the_group_and_an_explicit_choice_survives_a_rename` (`forecast_treatment.rs`); reason text tests on three clients (`4fb86624`, agent) | A device capture. The row predates R1-04's reason "loan" (`a428aa3a`). |
| B07 | passed | Rust `b07_a_january_bill_seen_on_december_30_is_known_partial_or_unknown` (`widgets.rs`); iOS `testB07ADecember30BillAcrossTheMonthEnd` (`b22788d6`, agent) | Nothing listed. |
| B08 | passed | The Rust 90 SAR, 18 Dec case; iOS and Android decoding tests (`7f6faf8b`, agent) | Device rendering. |
| F05 | passed | Rust `reconciled::tests` (300/90 → 112), `f05_and_f11_and_labels_survive_a_combined_merge`; clients: switch, Later, review (`1c45906d`, agent) | Device and visual. The row predates review 6's fixes. |
| F07 | passed | `savedViews.test.tsx` 12/12, `SavedViewsTest` 13/13, `SavedViewsTests` 13/13 (`1dc77e4c`, agent) | Device runs. |
| F08 | passed | Wave 1 cases plus the loan repeat (`bf4ea282`, agent) | Nothing listed. |
| F11 | passed | 11 Rust tests; `forecast_treatment_alone_keeps_schema_2_and_protocol_3` (`4fb86624`, agent) | A device capture. The row predates R1-04 (`a428aa3a`). |
| F16 | passed | Brief 10 wave 1's unit and component tests (`b8201034`, agent) | Screen readers and app-switcher previews. **Stale:** the row predates the three sweeps, A5-01 and review 6's hidden captures. Those added evidence; none contradicts the row. |
| F18 | passed | Android `GuideTest.theReminderKeepsToTheClockThroughItsChanges`, iOS `GuideTests.testOnlyOneReminderRequestWaits` (`7f6faf8b`, agent) | Delivery on a device. |
| F19 | passed | Rust `the_warning_window_takes_its_last_day_and_not_the_next` (`widgets.rs`) (`7f6faf8b`, agent) | Nothing listed. |

---

## 4. Builds, regressions and performance

### 4.1 Suites: baseline, latest lead run, and the release checks

| Suite | Baseline `6d88dc5d` (tracker) | Lead at `58dc6992` (tracker log, 18 Dec) | Release checks (`24d385f9` / `faa2781d`) |
| --- | --- | --- | --- |
| Rust core and services | 1,055 passed, 2 ignored | 1,436 passed, 1 failed (i18n), 3 ignored | Whole workspace at `24d385f9`: 1,488 passed, 1 failed (i18n), 4 ignored, with `--no-fail-fast`. Without that flag the run stops after core lib. |
| Desktop types | clean | `tsc` clean | `npm run check` builds (desktop 1.0.20; Vite chunk advisory, 4.40 MB) |
| Desktop UI (vitest) | 1,203 passed, 103 files | 1,437 passed, 26 failed (catalog) | `test:ui` 1,423 passed, 13 failed (catalog, before the localization fixes' plural test landed) |
| Tauri | — | not in the lead's row | 12 passed, 3 ignored; release build ok (45.6 MB, arm64) |
| Android JVM | 615 passed, 60 suites | 760 run, 1 failed (`StringResourcesTest`); device tests compile | Not run in step 4; the lead's suites cover it |
| iOS | 415 tests, 0 failures | 553 passed (Xcode 27.1, iPhone 17 Pro simulator); catalog coverage 3,276 strings | Release `generic/platform=iOS` unsigned: BUILD SUCCEEDED; iPad Pro 11 (M5), iOS 27.0: 543 passed (`faa2781d`) |
| Sync harness | not run at baseline | — | §4.6 |

- **Baseline failures:** none. The tracker says "No pre-existing failures."
- **The lead's verdict at `58dc6992`:** "Every failure is a translation check that waits for Gemini."
- **The iPad suite** last passed 553 on the iOS visual fixer's branch ([visual-fixes-ios](reports/visual-fixes-ios.md), merged `a84dcc6c`). It was not run at `58dc6992`, after `014e552b` and `fb0483f5` changed iOS.

### 4.1a The candidate's suites (lead, 18 Dec, at `4efd55bc`; the commits after it add only captures and documents)

| Suite | Command | Result |
| --- | --- | --- |
| Rust core and services | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,439 passed, 1 failed: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` (expected) |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | clean |
| Desktop UI | `npx vitest run` | 128 of 129 files passed; 26 failed, all in `src/i18n/catalog.test.ts` (13 languages × 2, expected) |
| Tauri | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml` | 12 passed, 3 ignored |
| Tauri release | `npx tauri build --no-bundle` | ok, arm64, 46.5 MB; 1 warning (`StoreInstallStatus` dead code, since the base); Vite's chunk-size advisory |
| Android JVM | `:app:testDebugUnitTest` (JDK 21, arm64-v8a) | 788 run, 1 failed: `StringResourcesTest.everyStringIsTranslated` (expected) |
| Android device tests | `:app:compileDebugAndroidTestKotlin` | compiles (not run: §5.3) |
| Android lint | `:app:lintDebug` | 464 errors, all `MissingTranslation` (expected); 875 warnings, 6 hints |
| Android release | `:app:assembleRelease` | ok: `app-release-unsigned.apk`, 36.2 MB, arm64-v8a, R8 |
| iOS, iPhone | `xcodebuild test`, Xcode 27, iPhone 17 Pro simulator (iOS 27.0) | 572 tests, 0 failures (`AmountPrivacyTests.testSearchAndWhatsSentKeepTheFigures`, reported failing by the iOS rows agent, passes) |
| iOS, iPad | `test-without-building` on the same build, iPad Pro 11-inch (M5), iOS 27.0 | 572 tests, 0 failures |
| iOS catalog coverage | `check-catalog-coverage.mjs` | 3,283 strings from 115 files and Info.plist: every one in its catalog |
| iOS translations | `check-translations.mjs` | exit 1: 3 catalogs, 3,372 strings, 5,993 problems (expected) |
| iOS release | Release, `generic/platform=iOS`, `CODE_SIGNING_ALLOWED=NO` | BUILD SUCCEEDED, 88 MB app; the 10 Swift warnings of §4.3 (LoanPlannerView's now at line 99) |
| Inventory | `consolidate.mjs --base 6353eee2 --head 4efd55bc` | 1,729 rows; untranslated keys at head: Rust 190, desktop 439, Android 464, iOS 459 (5,993 problems), none not covered |

Every failure is a translation check that waits for Gemini.

### 4.1b The final candidate's suites (lead, 19 Dec)

Rust, desktop and Tauri ran at `e0a267b5`. The Android run there found two Search problems (a wait the loading guard had no reason for, and a lint `RememberReturnType`), fixed at `ff7ae4e3`; reading the inventory's reuse list then found the iPhone's target-change "From" and "From %@" reusing keys translated for other meanings, given their own keys at `c6ac37ec`. Android ran again at `ff7ae4e3` and iOS at `c6ac37ec`. Neither fix touches Rust, desktop or Tauri.

| Suite | Command | At | Result |
| --- | --- | --- | --- |
| Rust core and services | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | `e0a267b5` | 1,568 passed, 4 ignored, 2 failed: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` and `search::intents::tests::every_locale_has_phrases_for_every_intent` (both expected) |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | `e0a267b5` | clean |
| Desktop UI | `npx vitest run --testTimeout=60000` | `e0a267b5` | 141 of 143 files passed, 1 skipped; 1,691 tests passed, 1 skipped, 26 failed, all in `src/i18n/catalog.test.ts` (13 languages × 2, expected) |
| Tauri | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml` | `e0a267b5` | 12 passed, 3 ignored |
| Tauri release | `npx tauri build --no-bundle` | `e0a267b5` | ok, arm64, 46.4 MB; 1 warning (`StoreInstallStatus`, since the base) |
| Android JVM | `:app:testDebugUnitTest` (JDK 21, arm64-v8a) | `ff7ae4e3` | 874 run, 1 skipped, 1 failed: `StringResourcesTest.everyStringIsTranslated` (expected). At `e0a267b5` `PageLoadingGuardTest` also failed (fixed) |
| Android device tests | `:app:compileDebugAndroidTestKotlin` | `ff7ae4e3` | compiles (not run: §5.3) |
| Android lint | `:app:lintDebug` | `ff7ae4e3` | 589 errors, all `MissingTranslation` (expected); 878 warnings, 6 hints. At `e0a267b5` also 1 `RememberReturnType` (fixed) |
| Android release | `:app:assembleRelease` | `ff7ae4e3` | ok: `app-release-unsigned.apk`, 36.2 MB, arm64-v8a, R8 |
| iOS, iPhone | `xcodebuild test`, iPhone 17 simulator (iOS 27.0) | `c6ac37ec` | 692 tests, 3 skipped, 0 failures (also 692 / 0 at `e0a267b5`) |
| iOS, iPad | `test-without-building`, iPad Pro 11-inch (M5) | `c6ac37ec` | 692 tests, 3 skipped, 0 failures (also at `e0a267b5`) |
| iOS catalog coverage | `check-catalog-coverage.mjs` | `c6ac37ec` | 3,469 strings from 129 files and Info.plist: every one in its catalog |
| iOS translations | `check-translations.mjs` | `c6ac37ec` | exit 1: 3 catalogs, 3,557 strings, 8,398 problems (expected) |
| iOS release | Release, `generic/platform=iOS`, `CODE_SIGNING_ALLOWED=NO` | `c6ac37ec` | BUILD SUCCEEDED, 93 MB app; 12 Swift warnings: December's 10 (§4.3) and 2 from Search, `RegisterMatching.swift:150` and `SearchSession.swift:248`, both errors-in-waiting for Swift 6 mode like R-swift6 |
| Inventory | `consolidate.mjs --base 6353eee2 --head c6ac37ec`, both inventory folders | `c6ac37ec` | 2,248 rows; untranslated at head: Rust 216 keys, desktop 617, Android 589, iOS 644 (8,398 problems), none not covered |

Every failure is a translation check that waits for Gemini. The skipped tests are opt-in timing runs: on iOS the register's typing bench, S05's comparison with December and S15; on Android the register's typing bench; on the desktop the typing bench file.

### 4.2 Expected translation failures, by exact test (at `c59403ff`, from [gemini-handoff.md](gemini-handoff.md) §5.3)

| Suite | Exact test or step | Result at `c59403ff` |
| --- | --- | --- |
| Rust | `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` (`crates/urbudget-core/src/i18n/tests.rs`) | 6 passed, 1 failed. 187 keys are missing in all 13 languages (250 lines for Arabic, one per call site); there are no unused entries. |
| Desktop | `desktop/src/i18n/catalog.test.ts` › translated catalogs › each language: "translates every string the code uses and has nothing unused" (13) and "has plural forms exactly where the code counts" (13) | 26 failed, 27 passed across `src/i18n`. Per language, 432 keys are missing, then 3 unused entries once those are added; 2 plural keys. |
| Android | `app.urbudget.nativeapp.StringResourcesTest.everyStringIsTranslated` | 1 of 6 failed: 460 names missing in `values-ar`, the first locale it checks. The inventory finds the same 460 in each locale. |
| Android lint | `lintRelease` `MissingTranslation` errors | 417 at `24d385f9` (release-checks), 446 at `25e9cbbe` (tracker log), 460 at `b97dd3ac` ([visual-fixes-android](reports/visual-fixes-android.md)). Not rerun at `c59403ff`. |
| iOS | `node ios/scripts/check-translations.mjs`, which is the "Every string is translated" step in `ios-native.yml` | Exit 1, 5,915 problems: 5,733 missing (441 keys × 13) and 182 "needs plural forms" (12 keys). |

**These counts disagree across sources, because each was measured at a later commit:**

- **iOS `check-translations`:**
  - 5,161 at `df2b237d` (the checklist before `6da3067f`);
  - 5,707 at `25e9cbbe` (tracker log);
  - 5,915 at `c59403ff` (handoff).
- **Desktop catalog failures:**
  - 13 failed, with 460 strings missing per locale, until `25e9cbbe`;
  - 26 failed after it;
  - by then 432 keys were missing per language.
- **Rust:**
  - 242 Arabic messages at `24d385f9`;
  - 250 lines, 187 keys at `c59403ff`.
- **CI at `2ee226f7`:** `catalog.test.ts` listed 11 languages. Local runs fail in all 13. The tracker doesn't explain the difference.

### 4.3 Pre-existing failures and warnings

- **Android lint at the base** `6353eee2`: 0 errors, 852 warnings, 5 hints (release-checks 4b).
- **Android lint at `24d385f9`:**
  - 417 errors, all `MissingTranslation`, on keys none of which exist at the base;
  - 869 warnings (+17) and 6 hints (+1);
  - `MissingQuantity` 700 → 704 (`report_cash_covers`);
  - `UseKtx` 63 → 69;
  - `UnusedResources` 3 → 10;
  - `AutoboxingStateCreation` 4 → 5.
- **Android lint at `b97dd3ac`:** 876 warnings. That is +3 `UnusedResources` for retired keys and 4 not attributed ([visual-fixes-android](reports/visual-fixes-android.md)).
- **Kotlin compiler:** 13 warnings, against 12 at the base. New: `ReportsScreen.kt:353` (a redundant `!= null`) and `BudgetViewModelFailureTest.kt:37` (an override's nullability).
- **Swift**, from the Release build at `faa2781d`: 10 warnings.
  - Swift 6 isolation: `Widgets/UsualPurchases.swift:39` and `:81`, `App/UrBudgetApp.swift:401`/`:405`.
  - Unused results in `UI/PageLoading.swift`.
  - `ReportsView.swift:381`.
  - New: `LoanPlannerView.swift:80`.
  - **The sources disagree on `:39`:**
    - release-checks says it is "new since the base (`ae1d2d70`)";
    - the tracker's R-swift6 row says both lines date from `156485f5` (6 Dec) and line 39 was "only rewrapped in December".
- **Tauri:** one warning, `StoreInstallStatus` dead code, unchanged since the base.
- **Gate ordering:** `npm run check` chains its steps with `&&`. While the i18n tests fail, `npm test` and `src-tauri` are not reached. Release-checks ran each part separately.

### 4.4 Release builds

All four were built at the release checks; the desktop, Android and iOS release builds were built again at the candidate (§4.1a). At the release checks:

| Platform | Commit | Command and result | Since then |
| --- | --- | --- | --- |
| Desktop / Tauri | `24d385f9` | `npm run check` build ok; Tauri release build ok (arm64, 45.6 MB) | `crates/` changed (A7-F1, A6-F8/F74: `funding.rs`, `widgets.rs`, `loan_reads.rs`), as did the desktop visual fixes. Not rebuilt. |
| Android | `24d385f9` | `lintRelease`, `assembleDebug`, `assembleRelease` and `assembleDebugAndroidTest`, arm64-v8a only, JDK 21. Four APKs built; `lintRelease` failed only on `MissingTranslation`. | 42 Android files changed, among them the shopping run (`e373b7d6`) and the visual fixes. Lint and R8 were not rerun at the candidate. Other ABIs and JDK 17 (CI's) were not run. |
| iOS | `faa2781d` | Release `generic/platform=iOS`, `CODE_SIGNING_ALLOWED=NO`: BUILD SUCCEEDED (87 MB app with the widget extension) | 38 iOS files changed (visual fixes, A6-F91, the Xcode 26.6 split). Not rebuilt locally. CI at `58dc6992`: placeholder in §4.7. |
| Web Worker | — | Not built: release-checks didn't run `web` `npm run check`, but CI's `sync-v2.yml` does | — |

### 4.5 Regressions

From [review 7](reviews/area7-performance-privacy-regressions.md), at `ebdc3d75` against `6353eee2`:

- **No regression.**
- **Deleted test lines** were read one by one; each has a reason in the plan.
- **No new skipped tests,** apart from three benchmarks that are ignored by design.
- **The default format is schema 2 / protocol 3** (`format.rs`). Since 19 Dec, new budgets start at schema 3 / protocol 4 and a file that says no schema still reads as 2 (§6).
- **Older budgets open:** a base QA budget stayed `schemaVersion` 2 after edits, and a base-created phone library round-trips.
- **Not checked by review 7:** iOS (not built), screen readers, Windows, the full Android suite and A7-F2 end to end in the Tauri app.

### 4.6 Sync harness ([release-checks](reports/release-checks.md) step 6, at `faa2781d`, local Worker on 127.0.0.1, synthetic `@example.test` accounts)

- **Current `sync_qa`:** `cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa`.
- **Older builds:** built once at `6353eee2`, then copied to `sync_qa-desktop-v1.0.20`, `sync_qa-ios-v1.0.10` and `sync_qa-android-v1.0.11`.
- **`node scripts/sync-v2-instances.mjs --rounds 300`:** 35 PASS.
- **`--legacy`:** 2 PASS.
- **`node scripts/sync-v2-checks.mjs --old … --old … --old …`:** `SUMMARY 14 passed, 0 failed, 0 not run`. That covers X01, A27, X23, A11, A35, A29, X03, X13, X19, X21, X18, A19, A15 and X02.
- **The harness's own not-run lines are in §5 and §6.** `crates/` has changed since `faa2781d` (§4.4), so the harness was not rerun at the candidate.

### 4.7 CI on the pushed branches

| Run | Branch and commit | Result (tracker) |
| --- | --- | --- |
| Sync protocol validation 50144086938 | `lead/merge` `2ee226f7` | Passed. `sync-v2.yml` on `windows-latest`: Worker check, `sync-v2-protocol.mjs`, `--rounds 300`, `--legacy`. It doesn't run `sync-v2-checks.mjs`. |
| App validation 50144069789 | `lead/merge` `2ee226f7` | Shared UI failed only in `catalog.test.ts` (11 languages listed; expected). Desktop was skipped by the workflow. |
| Native iOS 50144064302 | `lead/merge` `2ee226f7` | The bridge passed. **The iOS build failed on the runner's Xcode 26.6:** `AccountsView.swift:165` can't be type-checked in reasonable time, so no test ran. "Every string is translated" failed (expected). |
| Native iOS 50144076384 | Not in the integration log; named only in the R-xcode-26 row's "Found by" | No result recorded. The same row also names Search's problems: `UrBudgetApp.swift`'s scene chain, and `SearchSheet.swift` using the iOS 27-only `.topBarPinnedTrailing`. |

**The fix for R-xcode-26:** `fb0483f5`, merged at `58dc6992`.

- `AccountsView.body` was split into five pieces, from 1,493–1,655 ms to under 120 ms each on 27.1.
- `TransactionsList.withSheets` was split with `withEditors`, from 679–778 ms to 39 and 77 ms.
- `RootView.body` is unchanged: 26.6 compiled it at `2ee226f7`.
- Agent: 553 passed on Xcode 27.1, coverage 3,276.
- CI on 26.6 reported at `58dc6992` (run 50170984318): the build and simulator tests pass. The tracker's R-xcode-26 row is fixed for December.

**Runs at `58dc6992` and `3526a689` (lead, 18 Dec, read from GitHub):**

| Run | Workflow | Branch and commit | Result |
| --- | --- | --- | --- |
| 50170984318 | Native iOS | `lead/merge` `58dc6992` | **R-xcode-26 fixed.** Bridge passed; on Xcode 26.6 "Test on the iOS Simulator", "Every string the code uses is in its catalog" and "Build for devices (unsigned)" passed. Only "Every string is translated" failed (expected). |
| 50170990110 | App validation | `lead/merge` `58dc6992` | Shared UI failed only in `catalog.test.ts`: 26 failed, 1,437 passed, 126 of 127 files passed (expected). Desktop skipped by the workflow, as before. |
| 50171018970 | Sync protocol validation | `lead/merge` `58dc6992` | Passed. |
| 50170995824 | Native iOS | `lead/search` `3526a689` | Bridge passed; the iOS job was cancelled: "The job was not acquired by Runner of type hosted even after multiple attempts" (GitHub's macOS capacity, not the code). To dispatch again on Search. |
| 50171001812 | App validation | `lead/search` `3526a689` | Shared UI failed only in `catalog.test.ts` (expected). |

**Runs at the candidate** (`4efd55bc`, dispatched 18 Dec): App validation 50278138088, Native iOS 50278143511, Sync protocol validation 50278148959. Results: §4.9.

`android-native` was not dispatched (§1). Its Android CI coverage did not run: both ABIs, `preview`, and the `sync-lifecycle` emulator job.

### 4.8 Performance

**Base against candidate** (review 7, at `ebdc3d75`). The bench used CPU medians of 4 rounds, on rep (10,000 transactions), long (30,000) and l11 (50,000) budgets, with 1-minute loads of 15–300.

| Operation | × base (rep / long / l11) | Reading |
| --- | --- | --- |
| Open + light load | 0.95 / 1.07 / 1.02 | Within 0.95–1.12×, no consistent direction |
| Budget calculation | 1.00 / 1.10 / 1.01 | as above |
| Reports | 1.00 / 1.12 / 0.97 | as above |
| Register | 0.95 / 1.02 / 0.99 | as above |
| Forecast | 0.96 / 1.11 / 1.03 | as above |
| Sync merge | 1.06 / 1.04 / 1.05 | As above. This is after QA-merge-speed's fix (`dc76235d`: labeled 24.9 → 12.5 ms, plain 14.1 → 10.3 ms). |
| Widget snapshot | **1.70 / 1.94 / 1.84** | A7-F1, fixed (below) |
| Phone edit: status | 0.01 / 0.00 / 0.00 | 100–300× faster: the status fast path |
| Phone edit: line | 0.86 / 0.86 / 0.87 | 13–14% cheaper |
| Desktop save at 50,000 (memo / amount) | 1.12 / 1.16 | +11–14 ms CPU. Brief 01's commit review; kept as an observation. |

- **Reply size:** the budget calculation's reply grew 35% (l11 26 → 36 KB).
- **Growth:** December's own paths grow at most 2.1× per doubling, up to 100,611 transactions. No path is worse than linear.
- **The 2 GB lead** is refuted for the apps.

**A7-F1, widget snapshot ([review7-fixes](reports/review7-fixes.md)):**

- **Fix:** `d4bfd998`, merged at `15e5cd56`.
- **Measurement:** the review's bench, at loads of 7–20.
- **Results:** base 8.8 / 39.0 / 61.8 ms, before the fix 18.4 / 74.7 / 116.2, after 11.4 / 45.6 / 72.3.
  - After the fix it costs 0.61–0.62× what it did before.
  - Against the base, that is 1.30× on rep, a 2.6 ms difference, and 1.17× on long and l11.
- **What the remaining 17% is:** new work (the bill calendar, one more month), not a repeat.
- **Unchanged:** reply bytes, and all 43 earlier widget tests.

**A7-F2, desktop amount fields ([review7-fixes](reports/review7-fixes.md)):**

- **Fix:** `5ae67b7f`, merged at `15e5cd56`. `usePageData` waits 150 ms for typing to pause, as the phones do.
- **The problem:** the review measured 6 reads for typing "1234.56", with per-read CPU at 50,611 transactions of `loanCompare` 501 ms, `forecastTreatment` 211, `loanPlanSetup` 104 and `loanPaymentPreview` 68.
- **Tests:** `review_area7.test.tsx` 4/4 pass unchanged; 7 new tests.
- **Not done:** an end-to-end timing in the Tauri app (§5.6).

**P-posted-scan:**

- **Fix:** `65a4f195`.
- **The problem:** `occurrences::read` took 9.9 s on a 50,611-transaction budget.
- **After:** 0.15–0.3 s, measured on `lead/search` `4017ee63`.
- **Not timed:** the timeline and the import paths.

**L11:** see the matrix row. The Tauri timing test has had no quiet-machine run since the loan and funding fixes.

---

### 4.9 CI at the candidate (`lead/merge` `4efd55bc`, dispatched by the lead, 18 Dec)

| Run | Workflow | Result |
| --- | --- | --- |
| 50278138088 | App validation | Shared UI failed only in `catalog.test.ts`: 26 failed, 1,467 passed, 128 of 129 files (expected). Desktop skipped by the workflow while Shared UI fails (§4.3 gate ordering); the Tauri tests and release build ran locally (§4.1a). |
| 50278148959 | Sync protocol validation | Passed. |
| 50278143511 | Native iOS (Xcode 26.6) | Bridge (`cargo test -p urbudget-ios`) passed; "Test on the iOS Simulator", "Every string the code uses is in its catalog" and "Build for devices (unsigned)" passed. Only "Every string is translated" failed (expected). |

`android-native` was not dispatched: on `workflow_dispatch` it uploads APKs. Android ran locally (§4.1a).

### 4.9b CI at the final candidate (dispatched by the lead, 19 Dec)

| Run | Workflow | At | Result |
| --- | --- | --- | --- |
| 50393258673 | App validation | `e0a267b5` | Shared UI failed only in `catalog.test.ts` (26 failed, 13 languages × 2, expected); 141 files passed. Desktop skipped by the workflow while Shared UI fails (§4.3); the Tauri tests and release build ran locally (§4.1b). No desktop or shared code changed after `e0a267b5`. |
| 50393270644 | Sync protocol validation | `e0a267b5` | Passed. |
| 50396402711 | Native iOS (Xcode 26.6) | `2792e6d5` (code identical to `c6ac37ec`) | Bridge (`cargo test -p urbudget-ios`) passed; "Test on the iOS Simulator", "Every string the code uses is in its catalog" and "Build for devices (unsigned)" passed. Only "Every string is translated" failed (expected). |

`android-native` was not dispatched: on `workflow_dispatch` it uploads APKs. Android ran locally (§4.1b). A first iOS run at `e0a267b5` (50393265111) waited for a runner and was cancelled once `c6ac37ec` changed iOS.

## 5. Outstanding native checks

Each item gives:

- the host;
- the commands or steps, taken from the reports themselves;
- what passing looks like;
- the checks it closes.

Use synthetic budgets and local services only. Never point an old app at a live user budget (plan §12).

### 5.1 Real iPhone (passcode set, Face ID)

| Item | Steps | Passing looks like | Closes |
| --- | --- | --- | --- |
| Shopping run on the Lock Screen (P-shopping-run) | Start a run. Lock the phone and look before attention unlock. Check StandBy and the Dynamic Island in all three sizes. Toggle "Hide amounts while locked" and "Show colours without amounts" during the run ([shopping-run-privacy](reports/shopping-run-privacy.md) §8, [checklist §8](post-localization-checklist.md)). | Locked with "Hide amounts while locked": no figures, and the bar still shows. With colours only: no figures anywhere. The in-app Hide amounts has no effect. If the system doesn't redact, the fallback is one line: treat `hideLocked` like `noAmounts` in `ShoppingRuns.content`. | Owner decision of 17 Dec |
| VoiceOver | Masked amounts read "Amount hidden" in English and Arabic. Masked fields read their title, then "Amount hidden", and a double-tap reveals. Check chart descriptions and the selection total ([checklist §7](post-localization-checklist.md)). | As described | X07, F16, L11 (screen readers) |
| App switcher cover and widgets on the Home Screen | The cover with the edit review, the conflict viewer or the loan planner open. December's 14 widgets with "Show colours without amounts" ([checklist §8](post-localization-checklist.md)). | No figure shows | F16, X07 |

### 5.2 Android 15 and 16 (device, or an emulator with those images)

| Item | Steps | Passing looks like | Closes |
| --- | --- | --- | --- |
| Shopping-run notification | The lock screen with the phone's "sensitive notifications" setting on and off; the public version; the status-bar chip; AOD; one maker's lock screen; toggling "no amounts" during a run ([shopping-run-privacy](reports/shopping-run-privacy.md) §8). | **Not defined until the owner decides** (§8). The default AOSP setting shows figures on the lock screen, and an app can't force hiding. | P-shopping-run |
| TalkBack, in English and Arabic | Register, budget and account rows; "Pay •••"; toasts; `PrivateAmountField`; the bank-text eyes; the SMS amount field label (known to read bullets) | As described | X07, F16, L11 |
| Recents | API 33+ (`setRecentsScreenshotEnabled`) and earlier (the pause cover), with a revealed field | The reveal ends at remask | F16 |

### 5.3 Android emulator: instrumented tests

**What has run:** never as a suite. Only `ui.EngineEditUiTest#reimburseCardPurchaseAndReverseItsDeposit` ran once, on a throwaway emulator (tracker log, `d4f4617d`/`78fbccc2` row).

**What December changed:**

- `BudgetPatchFixtureTest` reads `shared/fixtures/patch-cases.json` from the test assets. That file changed in December (01).
- `ui/EngineEditUiTest` gained the Reimburse test.

**Commands, from [android/README.md](../../../android/README.md#instrumented-checks):**

- The README's form is PowerShell for the Windows host.
- On this Mac, use `bash gradlew` and the environment from release-checks.
- Use the emulator's ABI: the tracker's Android commands use `-PandroidAbis=arm64-v8a`.

```sh
# android/, with a disposable emulator running. Never use a connected*AndroidTest task.
bash gradlew :app:assembleDebug :app:assembleDebugAndroidTest -PandroidAbis=<emulator ABI>
adb -s emulator-5584 install -r app/build/outputs/apk/debug/app-debug.apk
adb -s emulator-5584 install -r -t app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
python app/src/androidTest/cases/run_edit_checks.py --out <scratch>/edit-checks
# Classes outside the script, one process each; read the output, not the exit code:
adb -s emulator-5584 shell am instrument -w -e class app.urbudget.nativeapp.BudgetPatchFixtureTest app.urbudget.nativeapp.test/androidx.test.runner.AndroidJUnitRunner
adb -s emulator-5584 shell am instrument -w -e class app.urbudget.nativeapp.NativeEngineTest app.urbudget.nativeapp.test/androidx.test.runner.AndroidJUnitRunner
# SyncV2RuntimeTest: a debug Rust build, cleared data, and the script's local server
bash android/gradlew -p android :app:assembleDebug :app:assembleDebugAndroidTest -PandroidAbis=<emulator ABI> -PrustDebug=true
adb -s emulator-5584 shell pm clear app.urbudget.nativeapp
ANDROID_SERIAL=emulator-5584 node web/scripts/sync-v2-android-ci.mjs
```

**Passing looks like:**

- Each class prints its exact `OK (n tests)`.
- The script's output holds none of its `BAD` marks.
- `SyncV2RuntimeTest` is not skipped: a plain `am instrument` without `-e syncQaOrigin` reads `OK (1 test)` and proves nothing.

**Closes:**

- A13, Android against the engine;
- the Android parts of A30 and C02/C03, where they are driven through the engine;
- the device run of A31.

### 5.4 Android emulator or device: screens

| Item | Closes |
| --- | --- |
| State restoration after process death, and device Back from a pinned month | X11 |
| Report → register → editor → Back | A21 |
| The saved SMS review: reopen, sort, partially submit and remap, on a device | A31 |
| The delete preview's eye (capture item 14), once decided | Capture item 14 |

### 5.5 iOS simulator and Xcode

| Item | Host and command | Passing looks like |
| --- | --- | --- |
| iPad suite at the candidate | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<iPad simulator>" -derivedDataPath <scratch>/ios-dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test`. Release-checks used an iPad Pro 11 (M5) on iOS 27.0, because 27.1 has no iPad types. | 0 failures. The last count was 553 on the fixer's branch. |
| Release build at the candidate | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -configuration Release -destination 'generic/platform=iOS' -derivedDataPath <scratch>/ios-dd CODE_SIGNING_ALLOWED=NO build` | BUILD SUCCEEDED; no new Swift warnings beyond the 10 in §4.3 |
| Xcode 26.6 | CI's `ios-native.yml` on `macos-latest`. This Mac has only 27.1. | The §4.7 placeholder |

### 5.6 macOS desktop app and host checks not rerun at the candidate

| Item | Command | Passing looks like | Closes |
| --- | --- | --- | --- |
| L11 on a quiet machine | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --test performance -- --ignored --nocapture` (plan §12) | Each median within its bound: month 1,500 ms, Quick assign 3,000, loan read 1,000, status tap 2,500, register edit 5,000 ([qa-tooling](reports/qa-tooling.md)). Record the 1-minute load. | L11 (timing part) |
| The labeled QA budget through the real Tauri bridge | `npm run qa -- --labeled`, in `desktop/` ([checklist §9](post-localization-checklist.md)) | The QA run passes; the labeled and plain budgets agree by outcome | Plan §12 desktop |
| A7-F2 end to end | Type an amount in Compare debts and Record payment on a large budget in the running app | One read after the pause, not one per key | A7-F2 (only bridge-tested so far) |
| Android lint and R8 at the candidate | Release-checks step 4's command, at the candidate | `lintRelease` errors only `MissingTranslation` until Gemini; warnings explained against 876 | §4.4 |
| Sync harness at the candidate | §4.6's three commands with the three `--old` builds | `SUMMARY 14 passed, 0 failed, 0 not run` | Re-confirms the sync rows after `crates/` changed |

### 5.7 Windows and Linux

| Item | Host | Steps | Closes |
| --- | --- | --- | --- |
| Desktop smoke | Windows (and the Store update path, `StoreInstallStatus`) | Native save dialog, register return, keyboard edits, window state, reopened file (plan §12, [checklist §9](post-localization-checklist.md)). CI's `app.yml` Windows job is the place for the build and tests. | Plan §12 |
| Desktop on Linux | Ubuntu (`app.yml`) | WebKitGTK build, `npm test`, `tauri build --debug --no-bundle`; the real-keyring test (`--features keyring -- --ignored keyring`) (release-checks §3) | Plan §12 |

### 5.8 Older published apps, against the local Worker

**Host:**

- desktop 1.0.20, iOS 1.0.10 and Android 1.0.11, installed on test devices;
- synthetic accounts;
- the local Worker only.

**What has run:** only their `sync_qa` runtimes. The older apps' screens have not been exercised (release-checks §3).

| Item | Steps | Passing looks like | Closes |
| --- | --- | --- | --- |
| Keep local after migration; joining later; an old open SQLite connection; a pending upload receipt | Upgrade one budget on a current device. Then act on each older app. | The older app is refused with the update message, and nothing is lost on either side | X02 |
| Older published builds in general | Plan §12 step 3: the offline and mixed-version cases from A11, A15, A29 and A35 | All copies converge without a second change on resync | X10, X23 (screens), A15, A19 |
| Restore through the Backups screen | Current app; second device | The restorable copy is first; the cloud's version is kept once | A35 |

### 5.9 Cross-device walkthrough and on-screen steps

**Plan §12 steps 1–7**, on synthetic budgets with local services, close the on-screen parts of these checks:

| Checks | What the walkthrough must cover |
| --- | --- |
| A5 | Legacy Choose, markers, cancel, undo and redo |
| A28 | Cancel and redo on screen |
| L01 | Restart, sync, widgets |
| L02, L03 | The screens |
| L07 | Split, unsplit, convert |
| L09 | Display of the repair, and a second device |
| L10 | The screens |
| L12 | Detach, undo, close and reopen the source |
| X06 | Opens the correct occurrence |
| X12 | Mobile rows, right to left, large text |
| X19 | Cancel and the share edit |
| X22 | Midnight rollover |
| B01, B04 | The phone screens |
| B03, B06, B08, F05, F07, F11, F18, X20 | Captures and delivery |

**Step 7's table** (old and new build combinations, screenshots) is the final report's.

### 5.10 Not native: automated parts still missing

These keep checks at "partly". They need code or tests on a host, not a device:

| Check | What's missing |
| --- | --- |
| A7 | Decide whether the named phone tests close it |
| A12 | The import match part |
| A15 | An orphan repair action; none exists |
| A16 | Resizing |
| A19 | The incompatible-child clear in each app's rule form |
| A28 | A protocol 2 harness scenario |
| A30 | Android and Tauri not driven |
| A35 | The whole-version fallback with competing labels |
| C02, C03 | The Android form and sheet |
| C05 | The competing-name sync review |
| L04 | A synced backdated case |
| X04 | Saved-view repair and the F05 prompt |
| X05 | An SMS-specific run |
| X07 | Re-assess against the sweeps |
| X08 | The client and sync parts |
| X09 | Travel, check-in, widgets |
| X12 | The mobile rows |
| X15 | Automatic posting and bank-link confirmation |

---

## 6. Storage, migration, compatibility and recovery

**Format versions** (`crates/urbudget-core/src/format.rs`):

| Constant | Value |
| --- | --- |
| `DEFAULT_BUDGET_SCHEMA` | 2 |
| `MAX_BUDGET_SCHEMA` | 3 |
| `DEFAULT_STORAGE_PROTOCOL` | 3 |
| `MAX_STORAGE_PROTOCOL` | 4 |
| `UPDATE_REQUIRED` | `"UPDATE_REQUIRED:"` |

- **The floor:** `format::required` / `required_by_patch` is the only floor function (tracker, Decisions). `loan_records::uses_new_records` was removed (05 wave 2 merge).
- **Cloud protocols:** sync protocols 1 and 2 are separate from these file versions.

**Existing budgets stay at schema 2 / protocol 3 until an edit needs more; new budgets start at 3/4** (owner, 19 Dec; §2 "Format upgrades and the sample"):

- F11 alone stays 3/— (`forecast_treatment_alone_keeps_schema_2_and_protocol_3`).
- Target changes (Request 59) are an advisory category extra the same way: `set_adds_a_later_month_sorted_with_its_creation_month` asserts schema 2 on an existing budget. An older app keeps the list on every edit and reads the base target in later months; removing the target on an older app makes the list ignored everywhere (`an_older_app_keeps_the_list_and_removing_the_target_ignores_it`). Sync merges the list as one category field (`target_changes_merge_as_a_category_extra`); a YNAB refresh that replaces the base keeps later changes (`a_refresh_that_replaces_the_base_target_keeps_later_changes`); Fresh Start keeps them, and is itself a new budget at 3 (`fresh_start_keeps_the_changes`).
- Review 7 confirmed it on a base-made QA budget: still `schemaVersion` 2 after status, memo and assignment edits.
- Review 7 also confirmed it on a base-made phone library: saved at storage 3 and reopened by the base build.
- A new budget is 4/3 from its first save, with the 36 triggers and no backup (`a_new_budget_is_schema_3_and_protocol_4_from_its_first_save`; `new_budgets_start_in_the_newer_format_and_an_old_one_upgrades_without_asking` in `runtime.rs`). A file or budget without a schema reads as 2 (`a_file_or_budget_without_a_schema_reads_as_schema_2`).

**Schema 3 / protocol 4 on an existing file only by an edit that needs it, without asking.** From [01-wave1](reports/01-wave1.md)'s case table, as changed on 19 Dec (`format::storage` tests; notation is protocol / schema):

| Case | Result |
| --- | --- |
| Ordinary legacy open | 3/—, same token and layout (`opening_a_legacy_file_changes_nothing`) |
| First subcategory in an old file (`an_old_files_first_subcategory_commits_without_asking_after_a_verified_backup`) | 4/3, with 36 `storage_v4_*` triggers (12 tables × insert/update/delete) and one verified backup that opens as 3/—; no question |
| Turning on reconciled-entry protection (`adopting_by_protection_asks_nothing_but_its_reconciled_entries_still_ask`) | 4/3 without asking; a later change to its reconciled entries asks (`CONFIRM_RECONCILED:`) |
| Stale reconciled approval | Unchanged, `STALE_PREVIEW:` (`edit_review` tests) |
| Disk failure inside the write; backup can't be made (`a_failed_write_or_a_missing_backup_leaves_the_old_file`) | Unchanged |
| Undo, then Redo after adoption | Stays 4/3, content restored (`undo_after_adoption_restores_the_content_and_keeps_the_format`) |
| Restore of a schema-3 backup | 4/3 with a pre-restore backup |
| Fresh Start from any source; a synced copy with schema-3 content | 4/3 |
| An old open connection after adoption | Writes refused by the triggers (`an_older_app_holding_the_file_open_is_refused_once_it_is_adopted`) |
| A newer file (protocol 5 or schema 4) | Unchanged, `read_only` (`a_file_from_a_newer_app_is_only_read`) |
| A protocol-1 upload of schema 3 | Refused at seal (`protocol_1_refuses_to_publish_schema_3_but_syncs_the_rest`) |

The labeled QA budget gave storage 4 / schema 3, refused without approval with `CONFIRM_UPGRADE:` (release-checks 2d, before 19 Dec); its QA scripts (`qa_labeled.rs`, `seed_apply.rs`, `check-qa-budget.mjs`) now expect the edit to commit, and `sync-v2-checks.mjs` X01/X23 expect no question (syntax-checked, not run against the Worker).

**Sync and older builds:**

- **Release-checks step 6** (§4.6), at `faa2781d`, with the three released builds' `sync_qa`: 14 of 14 passed.
  - X23: the older build keeps an F11-only budget editable; an adopted budget is refused with `UPDATE_REQUIRED`.
  - A15 and A19: the older build is refused in both orders.
  - X02: protocols 2 and 1.
- **Review 2** says that 11 harness checks really ran and passed, plus A15, A19, X02 and X23 against the released build (`--only … --old`, all passed).
- **The harness's false PASS without `--old`** (A2-F4) was fixed in `2a959e6d`: it now prints NOT RUN lines and a SUMMARY line, and exits 2.
- **X13:** a full posting raced against a part payment kept one payment until `794e6b80`. It now keeps both, with one charge, converged ([qa-tooling](reports/qa-tooling.md) failed; release-checks PASS).

**Recovery paths:**

| Path | Status |
| --- | --- |
| Undo and Redo | Reviewed when protected (X18). A declined review keeps both stacks and shows "Not saved…" with Try again on every client (`61b51890`, `058bca24`; R5-tryagain). |
| A2-F1 | A newer cloud copy now leaves a `cloud_update_required` mark that only sync clears. The budget stays closed at start, every store write is refused (11 paths tested), and posting waits. The lead's decision: mid-session, it stays on screen but read-only. |
| A2-F2 | A kept whole version takes the higher of the two formats (`a2_f2_keeping_this_devices_whole_version_keeps_the_clouds_newer_schema`). |
| A2-F3 | Restore stays a trusted, silent upgrade. This was the owner's choice, an explicit exception to plan 5.2. Synced devices on older apps then need the update. |
| A2-F5 | Android no longer shows engine codes (`221ff0e7`). |
| Review 2, "checked and found correct" | Format and adoption, who can adopt, older builds, undo and recovery, F05, sync merge, protocol 1, Fresh Start, library. |

**Remaining risk:**

1. **Older apps' screens were never exercised,** only their runtimes (§5.8). X02's four sub-cases need devices.
2. **Store lag.** A device waiting for its update temporarily loses access to an upgraded budget. [review-decisions.md](review-decisions.md) says to "coordinate store approval before publication and offer Later at adoption". After an A2-F3 restore, older devices need the update without anyone having been asked.
3. **Loan checks don't run on whole-budget saves.** `Store::save` / `save_at` stay trusted, without the loan-record check, for restore, a new budget, Fresh Start and a recovered copy ([05-review-fixes](reports/05-review-fixes.md) §2). **This disagrees with the tracker's A3-3 row,** which says "every … store save … checks loan records". The same report's §7 leaves:
   - the reassignment UI;
   - `validate_merge` tolerance;
   - the YNAB conflict choice;
   - pre-existing damage blocking edits.
4. **Review 2's "not checked" list:**
   - Protocol 1 doesn't record `update_required` in the library.
   - An occurrence claimed through an *edited* entry against a new posting on the other device doesn't reach the coverage review (`funding.rs::coverage` reads only `cx.added`). Not filed, because no client write does this today.
   - Merge and store performance under load were not measured.
5. **The harness's gaps:**
   - The protocol-1 harness doesn't apply `seal_budget` on upload ([01-wave3](reports/01-wave3.md) §9.5).
   - There is no A28 protocol 2 scenario.
   - There is no A15 orphan-repair action.
6. **Released apps show a hidden-category line** for Forecast reason "loan" until they update (R1-04 decision).
7. **Android's sync runtime on a device** (`SyncV2RuntimeTest`, CI's `sync-lifecycle`) has not run (§5.3).

---

## 7. Visual consistency (interim)

**Interim.** The post-fix re-takes are in progress, and none is recorded in a committed file. iPhone has not been re-taken since its fixes merged.

### 7.1 Review 6

[reviews/area6-visual.md](reviews/area6-visual.md): report `70451f1b`, merged at `4f3c894f`.

- **Code read at:** `2ee226f7`.
- **Captures:** at `6c7e21a6`, `07624262`, `86e575a4` and `ebdc3d75`.
- **References:** 196 baseline captures at `6d88dc5d` ([ui-references.md](ui-references.md), git-ignored `reports/release-2026-12/reference/`). [visual/captures.md](visual/captures.md) maps each capture to its reference.

**Findings: 10 major, 67 minor, 24 cosmetic.** The majors:

| ID | Platforms | Finding |
| --- | --- | --- |
| A6-F1 | desktop, iPhone, iPad | Arabic paths read child first |
| A6-F2 | desktop | Activity popover overlap |
| A6-F3 | desktop | Statement note |
| A6-F4 | desktop (major); phones (minor) | Forecast loan row cut |
| A6-F5 | iPad, iPhone, Android | Delete category before/after at large text |
| A6-F6 | iPad | Close account clips its action |
| A6-F7 | Android | Reconciled help cut |
| A6-F8 | all clients | Two different "Owed" figures |
| A6-F9 | Android (major), iPhone (minor) | Unassigned banner. Pre-existing |
| A6-F10 | Android | Ring at font scale 2.0. Pre-existing |

### 7.2 Fixes

| Fixer | Merged | Result | Checks |
| --- | --- | --- | --- |
| Desktop ([report](reports/visual-fixes-desktop.md)) | `67a19214` (head `408537bd`) | 51 of 52 desktop findings, including pre-existing F63, F64 and F82 | tsc clean; 1,437 passed, 26 failed (catalog) |
| iPhone and iPad ([report](reports/visual-fixes-ios.md)) | `a84dcc6c` (head `75175365`) | 47 of 50. Amounts keep U+00A0 / U+2060 (16 assertions updated); 12 English keys; `VisualReviewFixesTests` (8) | iPhone 553, iPad 553; coverage 3,276 |
| Android ([report](reports/visual-fixes-android.md)) | `6b2cb122` (head `768e6dca`) | 41 fixed, including pre-existing F9, F10, F53, F57, F60, F66, F67. F12 applied to Android too. A6-F68 in part. | 760 run, 1 failed (`StringResourcesTest`); `androidTest` compiles; lint 460 `MissingTranslation` |
| Loan figures ([report](reports/visual-fixes-loans.md)) | `ee411349` (`28866f45`) | A6-F8: one Owed, the engine quote's, naming its estimate ("Includes $39.53 of estimated interest and fees."). A6-F74: `earlierScheduledExtra`; X14 fixture regenerated. | Rust 1,436/1; desktop 1,425/26; Android 751/1; iOS 545 |
| From the re-takes | `a6de9f71`, `014e552b` | A6-F35 (desktop: the report's subcategory-name rule cut the inspector's names). A6-F91 (iPad and iPhone: the loan form's Set up payoff plan symbol). | In the lead's `58dc6992` suites |

### 7.3 Re-takes so far

- **At `ebdc3d75`:** every Amounts-hidden capture on desktop, iPhone and Android (the iPad set had none), plus the sweeps' fixed surfaces ([captures.md](visual/captures.md)). What they showed:
  - the category delete's month fixed (observation 2);
  - iPhone's editable amounts masked (observation 13).
- **At `e81b3c38`:** Android's re-takes from review 6 that didn't wait for a fix. 33 images, recorded at `96776a4e`.
- **After the fixes (18 Dec):** not in any committed file. These are only the files in the git-ignored folder `reports/release-2026-12/after/`, read at 01:48 on 18 Dec:

  | Platform | Fixes merged at | Files modified after that merge | Newest |
  | --- | --- | ---: | --- |
  | desktop | 00:40 | 82 (00:52–01:11) | 01:11 |
  | iPad | 00:47 | 88 (00:50–01:12) | 01:12 |
  | iPhone | 00:47 | 0 | 22:58 on 17 Dec |
  | Android | 00:50 | 115 (00:54–01:48), still being written | 01:48 |

  What these re-takes showed is recorded only in commits and in the tracker:
  - A6-F35 and A6-F91, "seen in the re-takes", fixed;
  - A6-F52 "reproduced in the re-takes" (open).

- **Counts disagree between sources:**
  - review 6 counted iPhone 254 and Android 251;
  - `captures.md`'s Counts table says 245 and 270;
  - the folder now holds 254 and 280;
  - `captures.md` still says "the iPad set has none" for hidden captures.

### 7.4 Still open

| Item | Platform | Owner (tracker) |
| --- | --- | --- |
| A6-F52: with the inspector opened by a tap, the budget toolbar folds into "•••" and the month drops to its own row; opened by route, the whole toolbar shows | iPad | Lead (iOS fixer after R-xcode-26) |
| A6-F65: dark filled buttons have low contrast; the cause is app-wide tokens. Pre-existing. | desktop | Owner (design) |
| A6-F68, the rest: tab labels, sheet titles, the top bar subtitle and budget rows cut at 1.3×. They are shared components with fixed sizes. Pre-existing. | Android | Lead, after December |
| Capture item 14: the delete preview has no eye to show hidden amounts | Android | Lead |

Captures still missing ([captures.md](visual/captures.md), "Outstanding visual checks"):

- sync conflict;
- library update-required;
- YNAB, SimpleFIN and IBKR;
- assistant;
- privacy cover;
- widgets (iPhone's 10 widget references weren't re-captured);
- narrow desktop.

### 7.5 Justified deviations

| Item | Deviation and reason |
| --- | --- |
| A6-F15 | Fixed only on the flagged surface. Desktop's `money()` keeps an ordinary space, because 28 test files compare its output. |
| A6-F36 | Compare debts stays at the minimums until an amount is typed; desktop only. |
| A6-F65 | Left for the owner: app-wide tokens. |
| A6-F68 | Partly left as pre-existing: shared fixed-size components. |
| A6-F8 | Settled by plan 9.3, brief 06 step 2, A3-5 and A3-9, with no owner decision needed. The register keeps its balance (plan 9.5, 9.6). |
| Desktop `-large` captures | Not representative: CSS zoom misplaces popovers. |

### 7.6 Hidden-amount privacy

- **Review 6:** no figure or sign leaks in **101** Amounts-hidden captures: desktop 31, iPhone 37, Android 33.
- **iPad:** the lead states there are **48 more on iPad**, also with no figure or sign.
  - 48 iPad `-hidden` files exist in the git-ignored folder, all dated after 00:47 on 18 Dec.
  - **No committed file records them or their review.** Treat that result as the lead's statement until it is recorded.
- **Android:** the folder holds 40 `-hidden` files, against review 6's 33. 16 were modified after 00:40 on 18 Dec, and their review is not recorded either.

---

## 8. Open defects and risks

**Open rows in the tracker's [Open defects](tracker.md#open-defects)** (`c59403ff`):

| ID | Area | Owner | Status and note |
| --- | --- | --- | --- |
| R-unused-keys | Catalogs | Lead: the removal list goes in the Gemini handoff | Open. Unused entries: 3 desktop entries in all 13 locales, 7 Android strings, and 4 replaced by `_count` plurals. |
| R-plural-many | Android plurals | Gemini, in the handoff | Open. `report_cash_covers` has no `many` form in es, fr, it and pt-BR; 175 older plurals lack it too. |
| R-swift6 | iOS | Lead | Open, minor. `UsualPurchases.swift:39`/`:81`: a warning today, an error in Swift 6 mode. The two sources disagree on when `:39` appeared (§4.3). |
| A6-F52 | iPad | Lead (iOS fixer after R-xcode-26) | Open; reproduced in the re-takes. |
| R-xcode-26 | iOS, Xcode 26.6 | Lead (two fixers) | **Still marked open.** December's part merged at `58dc6992` (`fb0483f5`); CI results are pending (§4.7). Search's part (`UrBudgetApp.swift`, `SearchSheet.swift`'s `.topBarPinnedTrailing`) is `lead/search`'s. |
| A6-F68 | Android, font scale 1.3–2.0 | Lead, after December | Open, pre-existing. |
| Capture item 14 | Android | Lead | Open. |
| A6-F65 | Desktop, dark | Owner (design) | Open, pre-existing. |
| A3-9, the remainder | Loans, due list | 06 wave 2 owned the row; no owner is named for the remainder | "Projection and reservation of the last occurrence still lack the posting cap", open minor. |

**Reported elsewhere but not in the tracker:**

| Source | Item | Suggested owner |
| --- | --- | --- |
| [09-wave1](reports/09-wave1.md) §9 | iPhone Needs you's all-clear text claims the bills have their money when bill nudges are off | Lead to file |
| [09-wave1](reports/09-wave1.md) §9; [09-wave2](reports/09-wave2.md) §9 | Android `ComingUpWidget` lists `data.upcoming` without Next bill's date filter. It matters only with an earlier app's file. | Lead to file |
| [07-review-fixes](reports/07-review-fixes.md) (tracker Assignments, 07 review fixes) | Left minor: non-transfer templates; template category ≠ plan category; an occurrence over a month early; a future-dated payoff; loan payments entered as expenses | Lead |
| [05-review-fixes](reports/05-review-fixes.md) | Whole-budget saves without the loan check, and the other items in §6 risk 3 | Lead |

**Open after Search and target changes (19 Dec):**

| Item | Area | Status |
| --- | --- | --- |
| Escape steps back in Search on iPhone and iPad | iOS, Request 57 | Fixed in code with a test, but the test framework's Escape never reaches the app on a simulator. Needs one check with a real keyboard (an iPad, or the Simulator app's hardware keyboard). |
| `PrivacySettingsUiTest` finds two switches where it expects one | Android instrumented | Unresolved; seen by the target-changes agent on an emulator, outside its change. The instrumented suite as a whole has not run (§5.3). |
| Search's 13 phrase catalogs are `pending` | Engine, Request 57 | Gemini's (handoff §4.7). Until then people typing in another language get English phrase matching; their own names still match. |
| "Update required" offers every destination | Search, all clients | Minor, open. A budget from a newer app still lists every Go to destination. |
| The desktop's test double decides no-budget offers itself | Desktop tests, Request 57 | Minor, open: `double.ts` doesn't ask the registry's `withoutBudget`, so a registry change could pass the desktop's unit tests. The engine's own tests cover the registry. |
| Two devices add different target-change months before syncing | Sync, Request 59 | Known limit, documented in [target-changes.md](target-changes.md): one conflict on the category's `targetChanges`, answered with one side's whole list. |
| Rows stack at accessibility text sizes | iOS, Request 59 | The shared row now puts the amount under the title at those sizes; the category sheet, loan payoff and YNAB import rows use it too and were not checked on screen. At the largest size the Due day picker shows "Last d…month" (the system picker; Request 3's row, not this change). |
| Desktop search's first result after launch | Desktop, Request 57 | Passes (452–508 ms against 1 s). Asking again after about 100 ms instead of 300 ms in `SearchDialog.tsx` would bring it to about 0.3 s; not done. |
| A new or upgraded budget on other devices | Sync, all clients (19 Dec decision) | By design: a released app on another device only reads it (`UPDATE_REQUIRED:`) until it updates; nothing tells the person before it happens. |
| A new budget on a legacy sync-1 account | Sync 1 | By design: `seal_budget` refuses schema 3, so it doesn't upload until the account moves to the new sync; the sync note says so. The upgrade review's "Move to the new sync" button is gone with the prompt; Account & sync still offers the move. |
| Release-checks step 6 and `sync-v2-checks.mjs` after 19 Dec | Sync harness | Not rerun: older builds against budgets that now start at schema 3. X01/X23 were updated and syntax-checked only. |
| `assistant::auth::tests::a_waiting_callback_is_taken_after_the_deadline` | Services tests | Timing flake, unchanged in this release: failed once in three runs on 19 Dec (a zero deadline races the queued connection). |

**Risks and decisions waiting:**

1. **Android shopping-run lock screen.** The owner decided on 18 Dec: follow the phone's own lock-screen setting. What follows is the earlier state, kept for the record.
   - The tracker marks P-shopping-run fixed, "as the option the owner chose said".
   - The fixer's report says **"Owner decision needed"**: on a phone left at AOSP defaults, the lock screen shows the figures; Android has no "Hide amounts while locked" switch; and the Android 16 chip keeps its figure.
   - Until the owner confirms, the owner's 17 Dec rule ("While locked, no figures with 'Hide amounts while locked'") is not met on Android by default.
   - The Settings › Widgets wording still describes widgets only ([shopping-run-privacy](reports/shopping-run-privacy.md) §8).
2. **iPhone shopping-run redaction has never been observed;** it needs a passcode-locked real phone (§5.1).
3. **Builds and harness are stale against the candidate.**
   - Android lint and R8, the Tauri release build, the iOS Release build and the sync harness all predate `crates/`, Android and iOS changes (§4.4).
   - No Android instrumented suite has run.
   - Windows and Linux have not run.
   - Android CI was not dispatched.
4. **L11 timing.** It failed once under heavy load and has no quiet-machine run since the loan and funding fixes (§3, §5.6).
5. **Translation gates.** Every expected failure belongs to Gemini (§4.2). Any later English change reopens the affected checks.
6. **Visual work is interim** (§7). Things still to record:
   - the re-takes and their review;
   - the 48 iPad hidden captures;
   - A6-F52.

---

## Appendix A. Evidence that is thin, stale or contradictory

**Contradictory:**

- **A7.** The tracker says the phone parts weren't tested. [08-wave2](reports/08-wave2.md) names Android and iOS tests, which exist.
- **A3-3 row against [05-review-fixes](reports/05-review-fixes.md) §2.** The row says every store save checks loan records; the report says `Store::save` / `save_at` stay trusted.
- **P-shopping-run.** The tracker says fixed as the owner chose. The report says an owner decision is still needed on Android.
- **[10-wave1](reports/10-wave1.md) on notifications.** It says no Android notification carried amounts. Review 7 and P-shopping-run found the shopping run's did, as it did at the base.
- **R-swift6.** Release-checks says `UsualPurchases.swift:39` is new in `ae1d2d70`. The tracker says it dates from `156485f5` and was only rewrapped.
- **A2-F1's in-session behaviour.** [review2-fixes](reports/review2-fixes.md) lists it under "Choices for the owner". The tracker records it as the lead's decision.
- **Capture counts.** iPhone: 254 (review 6, the folder) against 245 (`captures.md`). Android: 251 / 270 / 280.
- **Translation counts** change from commit to commit (§4.2). CI listed 11 failing catalog languages; local runs fail in 13.
- **Tracker line 54** (01) says "Protocol 2 end to end and older published builds still to run". Release-checks ran protocol 2 with the older builds' `sync_qa`, though not their apps.

**Stale:**

- **Rows with revisions older than the latest evidence:**
  - The sync rows A11, A15, A19, A27, A29, A35, X01, X02, X03, X13, X18, X19, X21 and X23 cite `35506086`, `6948e746` or `174ae0a4`. Release-checks re-ran all 14 at `faa2781d` with the released builds.
  - A35's "protocol 2 coverage pending" predates that run.
  - L08 predates A2-F1.
  - X14 predates its regenerated fixture.
  - X07 and F16 predate the sweeps, A5-01 and the hidden captures.
  - L01, X05 and X06 predate R1-01/R1-02.
  - B06 and F11 predate R1-04.
  - L12 predates A6-F74.
- **Tracker line 76** still says reviews 2, 7 and 6 are "queued". Lines 71, 74 and 75 have "—" for Integrated at.
- **R-xcode-26** is still "open" after its fix merged; CI is pending.
- **Release builds, Android lint and the harness** predate the candidate (§4.4).
- **`captures.md`** doesn't record the post-fix re-takes, and still says the iPad has no hidden captures.

**Thin:**

- **Passed rows with a part the row itself marks unexecuted or untested:**
  - A6: no client test named;
  - A22: archived case Rust only;
  - A25: Rust only;
  - A27: opt-in conversion not in the harness;
  - A32: clients code level;
  - C04: YNAB refresh order;
  - L05: no client test named.
- **X13.** The "`--only …` PASS at `174ae0a4`" appears in no report.
- **Test names cited by [08-wave1](reports/08-wave1.md) that no longer exist:** `a4_every_dimension_exposes_line_keys_and_subcategories`, `a7_split_lines_keep_their_saved_ordinals_and_skip_transfer_legs`.
- **Pointers to work no report records:**
  - C05's competing-name review → 01 wave 2a;
  - A12's import part → 04.
- **The 48 iPad hidden captures** and every post-fix re-take have no committed record (§7).
- **The shopping-run merge `435623ca`** has no integration-log row.
- **[09-wave1](reports/09-wave1.md)'s two unfixed defects** aren't in the tracker.
