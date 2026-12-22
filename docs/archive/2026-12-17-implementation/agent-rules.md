# Rules for implementation agents

[Tracker](../../plans/2026-12-17-implementation/tracker.md) · [Assignment board](../../plans/2026-12-17-implementation/README.md) · [Full prompt](2026-12-17-opus-5.5-implementation-prompt.md)

Every implementation agent follows these rules. The lead (the coordinating session) integrates branches, owns the tracker and resolves cross-brief conflicts.

## Read first

1. [The full prompt](2026-12-17-opus-5.5-implementation-prompt.md), sections 4 (UI consistency) and 5 (English and Gemini) in particular.
2. [The assignment board](../../plans/2026-12-17-implementation/README.md), including the shared-file ownership table.
3. Your brief and every master-plan section it names. Also [loan-records.md](../../plans/2026-12-17-implementation/loan-records.md) and [review-decisions.md](../../plans/2026-12-17-implementation/review-decisions.md) where relevant.
4. [gemini-localization.md](../../plans/2026-12-17-implementation/gemini-localization.md) for the text inventory format.
5. `CLAUDE.md`. Do **not** run `npm run requests`: the lead owns the Requests list.

## Your checkout

- You work in your own git worktree on your own branch, created from `claude/release-2026-12-integration`. Commit there. **Never push, never merge other branches, never touch the main checkout at `/Users/ahmedhoranieh/Documents/projects/urbudget` except to copy caches from it.**
- **Wave 2 and later:** your prompt names the integration commit you must start from. If `git merge-base --is-ancestor <commit> HEAD` fails, run `git merge --ff-only <commit>` first (your fresh worktree has nothing to lose). Merge `claude/release-2026-12-integration` into your branch again only when the lead tells you to.
- Seed build caches before the first build with APFS clones (seconds instead of minutes):

  ```sh
  MAIN=/Users/ahmedhoranieh/Documents/projects/urbudget
  mkdir -p crates/target && cp -c -R $MAIN/crates/target/debug crates/target/ 2>/dev/null
  cp -c -R $MAIN/desktop/node_modules desktop/ 2>/dev/null
  cp -c -R $MAIN/node_modules . 2>/dev/null; cp -c -R $MAIN/web/node_modules web/ 2>/dev/null
  # Tauri adapter check only:
  mkdir -p desktop/src-tauri && cp -c -R $MAIN/desktop/src-tauri/target desktop/src-tauri/ 2>/dev/null
  # iOS or Android builds only:
  cp -c -R $MAIN/crates/target/aarch64-apple-ios-sim crates/target/ 2>/dev/null
  mkdir -p android/app/build && cp -c -R $MAIN/android/app/build/rust-target android/app/build/ 2>/dev/null
  ```

- Disk is shared by many agents. Use `CARGO_INCREMENTAL=0` and `CARGO_BUILD_JOBS=4`. Keep iOS derived data inside your worktree (`-derivedDataPath build/dd`). Delete nothing outside your worktree.
- **Disk is tight** (about 20 GB free for every agent together). Always seed caches by cloning (above), never by building from scratch. Build only the platforms you changed. Run `df -h ~` before an iOS, Android or Tauri build: under 6 GB free, don't start it; finish what you can, commit, and say in your report which suites you could not run and why.
- **When you have finished** (final commit and report written), delete your build outputs and your simulator: `rm -rf crates/target desktop/src-tauri/target android/app/build android/.gradle build desktop/node_modules node_modules web/node_modules` and `xcrun simctl delete <your sim id>`. The lead rebuilds after merging. If the lead later asks you for fixes, seed the caches again.
- Commit in logical steps. Name the Request in the message (see the tracker's Requests table) and end every message with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Do not spawn further agents except read-only `Explore` searches.

## Build and test commands

| Area | Command |
| --- | --- |
| Rust | from `crates/`: `cargo test --locked -p urbudget-core -p urbudget-services` (narrow with `-p` and a test filter while iterating) |
| Desktop | from `desktop/`: `npx tsc --noEmit -p tsconfig.json` and `npx vitest run [path]` |
| Tauri adapter | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` |
| Android JVM | from `android/`: `JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=~/Library/Android/sdk NDK_HOME=~/Library/Android/sdk/ndk/30.0.16248370 bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` |
| iOS | create your own simulator once: `xcrun simctl create "UrBudget-<brief>" "iPhone 17"`; then `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<your sim id>" -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test` (`-only-testing:UrBudgetTests/<Class>` takes the XCTest class) |

New Swift files: add them to `ios/project.yml` inputs if needed **and** to `ios/UrBudget.xcodeproj/project.pbxproj` by hand (four entries beside a neighbour's). Do not run `xcodegen` in a worktree, it renames groups after the folder.

Baseline: Rust 1,055 passed; desktop 1,203 passed; Android 615 passed; iOS 415 passed. Do not leave a previously passing test failing. Expected missing-translation failures are the only exception, and you must list them by key.

Do not drive the GUI (simulator screens, Android emulator, browser pane, desktop app) unless your prompt says so. One agent at a time owns devices. Verify layout by reading the closest existing screen's code and reusing its components.

## Shared files

The board's shared-file table names an integrator for each shared file. Agents run in parallel, so you cannot hand a patch over live. When you must edit a file another brief integrates:

- keep the hunk small and self-contained, ideally a call into a function in a module you own;
- prefer new modules for new logic (`crates/urbudget-core/src/<topic>.rs`, a new `.tsx`, `.swift` or `.kt` file);
- list every such hunk under **Shared-file edits** in your report so the lead can review it at merge.

Agreed module names for wave 1 (create only the ones you own):

| Owner | Rust module | Purpose |
| --- | --- | --- |
| 01 | `format.rs`, `edit_review.rs`, `reconciled.rs` | Budget schema floor and adoption; typed preview/approval envelope and preview keys; F05 impact |
| 02 | `accounts.rs` | Account sections, membership, payment eligibility, loan capability |
| 03a | `subcategories.rs`, `payee_choice.rs` | Definitions, resolver, pair validation; payee suggestion with provenance |
| 05 | `calendar.rs`, `loan_records.rs`, `loan_charges.rs`, `occurrences.rs`, `loan_timeline.rs` | `CalculationContext`; record shapes and validation; charge IDs and classifier; bounded occurrence iterator; installment allocation and projection |
| 07 | `forecast_treatment.rs` | F11 eligibility, effective contribution, reasons |
| 08 | `spending.rs` | Shared spending visitor for reports, details and CSV |

Register a new module in `lib.rs` with one line; the lead resolves adjacent-line conflicts. Add new `commands.rs` methods as one arm each that calls into your module.

## English text

- Write clear draft English with existing terms (see `docs/LOCALIZATION-GLOSSARY.md`). Reuse an existing string when the meaning matches.
- Desktop: `t("…")` / `tn(…)` with English as the key. Rust: English in code through the existing `tr`/`t!` mechanism. Android: add keys to `android/app/src/main/res/values/strings.xml` only, inside a block commented `<!-- Brief NN -->` near the end. iOS: write English in Swift source; **do not commit changes to `ios/UrBudget/Localizable.xcstrings`, `InfoPlist.xcstrings` or `AppShortcuts.xcstrings`** (run `git checkout -- ios/UrBudget/*.xcstrings` before committing if a build touched them).
- Never edit a translated catalog, add an English copy as a translation, mark text untranslatable or weaken a test.
- Write your inventory to `docs/plans/2026-12-17-implementation/inventory/<brief>.md` using the table in [gemini-localization.md](../../plans/2026-12-17-implementation/gemini-localization.md#inventory): one row per new, changed, renamed or removed phrase or plural family, with key, call sites, old and new English, meaning, placeholders and constraints. Write "No user-visible text changed" if that is the case.

## UI consistency

Before building any interface, find the closest existing screen on that platform and reuse its components, tokens, spacing, typography, controls, states and accessibility patterns. Record for each surface: platform, the reference screen (file and component), what you reused, and any new component with the reason. Check light/dark, narrow/wide, large text and RTL in code. An existing user must not be able to tell the new feature apart by its styling.

## Privacy and data

Use synthetic data and disposable budgets only. No real budgets, bank messages, credentials or customer text anywhere (fixtures, logs, screenshots, commits). Use 10's privacy helpers where they exist on your branch; otherwise route amounts through the existing formatters so the privacy pass can cover them.

## Finish

Before you finish, run the full suites for every area you changed and commit. Write `docs/plans/2026-12-17-implementation/reports/<brief>-wave<N>.md` with:

1. **Branch and commits** (hashes).
2. **Delivered**: what works end to end, by platform.
3. **Contracts published**: types, functions, commands, wire keys and error prefixes with paths, so other briefs can use them.
4. **Shared-file edits** outside your ownership.
5. **Checks**: for each primary check you own, `passed`, `failed`, `blocked` or `unexecuted`, with the command or steps and evidence. Never call an unrun test passed.
6. **Tests run**: commands and counts.
7. **UI references** used, per surface.
8. **Outstanding work and dependencies**: exactly what remains, and which other brief it waits for. No silent placeholders: an unfinished path must be listed here.
9. **Defects found** elsewhere.

Your final message to the lead repeats the branch name, the worktree path, the commit list and a short summary of items 2, 5 and 8.
