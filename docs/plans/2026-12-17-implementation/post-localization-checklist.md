# Post-localization checklist · December 2026 (Requests 35, 36, 57, 58, 59)

[Gemini brief](gemini-localization.md) · [Gemini handoff](gemini-handoff.md) · [Tracker](tracker.md) · [Plan section 12](2026-12-17-urbudget-implementation-plan.md#verification) · [Privacy brief](10-privacy.md)

The lead works through this list after Gemini returns the localized candidate. Every item ends with a result recorded in the tracker: the commit, the command, the counts or what was seen. An item that can't run is reported as not run, with the reason. It is never marked passed.

**Candidate `c6ac37ec`** (on `lead/merge`; later commits there change only `docs/`), **baseline `6353eee2`**, the same as [the handoff](gemini-handoff.md)'s. The counts below that say "at `c6ac37ec`" are the failures expected before Gemini's pass.

## 1. What Gemini returns

- [ ] The exact Gemini model identifier.
- [ ] The commit Gemini worked from equals the candidate above. If it doesn't, stop and reconcile before anything else.
- [ ] The changed-key inventory per platform. It accounts for every row of [the consolidated inventory](inventory/consolidated.md), and every English change has its old and new form.
- [ ] English decisions: each one in "English decisions needing context" is answered, and any change of meaning has gone back to the feature owner.
- [ ] Completion per locale for all 13 targets: ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hant, zh-Hans.
- [ ] The remaining gaps, listed by key. A gap is open work, not a pass.

## 2. Catalog integrity

Only one catalog editor works at a time. Check the diff from the candidate to Gemini's commit before building.

- [ ] **iOS** (`Localizable`, `InfoPlist`, `AppShortcuts` `.xcstrings`):
  - Still in the repository's layout: `": "` separators, keys in insertion order, no Xcode reformatting. `git diff --stat` shows only lines that carry translations or approved English.
  - No `xcstringstool sync` or export rewrote the file.
  - Plural variations are complete for each locale's categories (Arabic: zero, one, two, few, many, other).
  - No `"state" : "new"` or `needs_review` is left on a shipped key.
- [ ] **Android:**
  - Resource names are unchanged, except for mappings recorded in Gemini's report.
  - Argument positions (`%1$s`) and `<plurals>` quantities are preserved.
  - Apostrophes and quotes are escaped.
  - No English copies stand in as translations.
- [ ] **Desktop:**
  - The catalog's keys equal the `t`/`tn` source keys.
  - `{placeholders}` are kept in every locale.
- [ ] **Rust engine:**
  - Error-code prefixes (`^[A-Z_]{3,}: `) are unchanged; the clients strip them for display (A2-F5).
  - Placeholders match English.
- [ ] **English changes landed everywhere:**
  - Every approved English edit is applied at each call site, in tests, snapshots and help.
  - Removed keys have no remaining consumer: `git grep` each one.
  - The changed-in-place Android keys have no stale translations: `payoff_review_next_installment`, `payoff_review_late_extra`, `payoff_keep_next`, `payoff_kept_next`, and any others in the consolidated inventory's bucket (c).

## 3. Language checks (all must pass, none weakened)

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core i18n::tests
npm --prefix desktop run test:ui -- src/i18n
node ios/scripts/check-translations.mjs
node ios/scripts/check-catalog-coverage.mjs <derivedData from an iOS build>
```

From `android/`: `./gradlew --no-daemon :app:testDebugUnitTest --tests app.urbudget.nativeapp.StringResourcesTest`

- [ ] Rust: `every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` passes. At `c6ac37ec` it fails, as expected: 216 keys missing in all 13 (280 lines in Arabic, a line per call site), and 6 of the 7 `i18n::tests` pass.
- [ ] Search's phrase catalogs: every `crates/urbudget-core/src/search/catalog/<lang>.json` has status `complete` (handoff §4.7), and `search::intents::tests::every_locale_has_phrases_for_every_intent` and `search::tests::every_english_positive_example_is_recognized_and_every_ambiguous_one_gives_no_single_answer` pass. At `c6ac37ec` the first fails, as expected: all 19 intents in all 13 languages.
- [ ] Desktop: `catalog.test.ts` passes in all 13 languages. At `c6ac37ec` it failed 26 times, as expected (26 failed, 27 passed across `src/i18n`). In each language:
  - "translates every string the code uses and has nothing unused" fails: 617 keys missing (736 call-site lines), then 3 unused entries;
  - "has plural forms exactly where the code counts" fails: 2 keys.
- [ ] Android: `StringResourcesTest.everyStringIsTranslated` passes. At `c6ac37ec` it failed, as expected: 589 names missing in `values-ar`, the first locale it checks. The other five tests passed.
- [ ] iOS: `check-translations.mjs` reports 0 problems. At `c6ac37ec` it reported 8,398:
  - 8,216 missing translations (632 keys);
  - 182 one-form translations of English that now varies by count (12 keys).

  The "Every string is translated" step in `ios-native.yml` (`df2b237d`) goes green.
- [ ] Android lint (`:app:lintDebug`) has no errors. At `c6ac37ec` its only errors were the 589 `MissingTranslation`; there must also be no new `StringFormatInvalid` or `PluralsCandidate`.

## 4. Builds and full suites

Repeat every command in [release-checks.md](reports/release-checks.md) on Gemini's commit, plus the lead's unit suites:

- [ ] Rust workspace: `cargo test --locked --manifest-path crates/Cargo.toml`.
- [ ] Tauri: `cargo test`, and the release build.
- [ ] Desktop: `npm run check`, `npm run qa:data`, the labeled QA budget and `check-qa-budget.mjs`.
- [ ] Android:
  - `:app:testDebugUnitTest :app:lintDebug :app:lintRelease :app:assembleDebug :app:assembleRelease :app:assembleDebugAndroidTest`;
  - the instrumented tests on a disposable emulator. They were never run during engineering: every emulator and device was in use.
- [ ] iOS:
  - the simulator suite on an iPhone and an iPad;
  - the Release build for `generic/platform=iOS`.
- [ ] Sync harness, local Worker only:
  - `sync-v2-instances.mjs --rounds 300` and `--legacy`;
  - `sync-v2-checks.mjs` with the three older builds (desktop v1.0.20, iOS v1.0.10, Android v1.0.11). No NOT RUN lines.
- [ ] Help: rebuild the guide assets with `web/scripts/app-guide.mjs` from the reviewed sources, and check them in every language the channel supports.

## 5. Functional regressions from translated text

- [ ] Every acceptance check in the tracker that was passed is still passed. Re-run the suites above; no check may regress to unexecuted.
- [ ] Tests that read English on screen still pass. Where an English string changed, the test was updated to the approved wording, never loosened.
- [ ] Parsing that depends on language still works in Arabic, German, Japanese and Polish:
  - amount entry (decimal and grouping separators);
  - dates;
  - the bank-message parsers' own language lists, which are separate from interface text.
- [ ] Search in Arabic, German, Japanese and Polish: a page alias, a question ("how much is left in {a category}") and a month typed in the language reach the same answer as in English, on desktop, iPhone and Android.
- [ ] Search's shared cases (`shared/fixtures/search-register.json`, the 64 register cases) and the target-change fixture (`shared/fixtures/target-changes.json`) still pass on every client.

## 6. Visual comparison with translated content

Repeat the visual reviewer's comparisons for every new or changed screen with real translations. The capture sets are in `captures/`; run the scenes the visual reviewer listed.

- [ ] **Arabic (RTL):**
  - mirrored navigation and chevrons;
  - isolated numbers and amounts inside sentences;
  - Western digits;
  - masked figures inside RTL sentences;
  - Search's results: a path's › separators and the scope chips read right to left, with amounts and dates isolated;
  - the strings the visual capture showed still in English at `6c7e21a6`: "Credit" in the sidebar, "Views", "Default subcategory", "No subcategory", the Needs updating note, "Rule subcategory".
- [ ] **Long languages** (German, Russian, Polish, French), for clipping and truncation in:
  - Quick assign's options;
  - the loan review lines and payoff plan;
  - the category sheet's subcategory rows, and the subcategory rows under their category on the budget;
  - Search UrBudget: the launcher's field and scope chips, a result row with its path and figure, Go to and Learn rows, attention groups, Related, and the register's search bar and chips;
  - the target editor's Changes ahead rows and "From {month}" header, and the new change's form (iPhone at the largest text size too);
  - the register filter bar and saved views;
  - Settings rows;
  - small widgets;
  - Dynamic Island and Lock Screen shopping run;
  - Android notifications;
  - tablet side panels and fold panes.
- [ ] **CJK** (ja, ko, zh-Hans, zh-Hant): line breaking, and both Chinese scripts checked separately.
- [ ] **Large type:** iOS largest accessibility size and Android 200% font, in English and one long language.
- [ ] **Chart readouts** and accessible chart descriptions in each script.
- [ ] **Plurals in place:** "1 …" / "2 …" / "5 …" / "11 …" / "21 …" on the counted strings. Use Arabic and Russian for the many-category cases, and the 27 iOS plural families from `inventory/ios-catalog.md`.
- [ ] **Platforms:** desktop light, dark, Arabic and large; iPhone; iPad; Android phone; Fold inner and outer; tablet.

## 7. Accessibility

- [ ] **VoiceOver on a real iPhone:**
  - every masked amount reads "Amount hidden" in English and Arabic;
  - masked fields read their title, then "Amount hidden", and a double-tap reveals;
  - the register's selection total in the navigation title, expected to read bullets (iOS sweep, "decided against"); decide whether it's acceptable;
  - chart descriptions.
- [ ] **TalkBack on a real Android device**, in English and Arabic:
  - the register, budget and account rows;
  - a sheet's "Pay •••";
  - toasts;
  - `PrivateAmountField`;
  - the bank-text eyes;
  - the SMS amount field label, known to read bullets.
- [ ] **Desktop with VoiceOver on macOS and Narrator on Windows:**
  - the three review eyes (name, pressed state, focus after toggling);
  - the line editor's masked cells;
  - the Fix tooltip.
- [ ] Focus order and return after the new sheets and dialogs, including the Reimburse redesign (`86e575a4` and the phones).

## 8. Final privacy audit (owner 10, brief step 5) on the localized build

From the three sweep reports (`reports/10-sweep-*.md`, the "Left for the final audit" sections):

- [ ] **App switcher and Recents.** On iOS the cover is on a real device, with the edit review, conflict viewer or loan planner open. On Android check API 33+ (`setRecentsScreenshotEnabled`) and earlier (the pause cover), with a revealed field: the reveal ends at remask.
- [ ] **iPad scene resumption** with amounts hidden: split view with the sidebar's totals, and a revealed field masked again after backgrounding.
- [ ] **Folds and tablets:** inner and outer screens, docked sheets, and rotation with a revealed field (it should mask again).
- [ ] **Multi-window desktop:** reveals end on blur and on a visibility change, with a second window, the assistant beside the budget, and a dialog open in the background.
- [ ] **Translated sentences with masked figures** in languages that reorder them: Arabic, German and Japanese. No figure or partial figure leaks through a reordered placeholder.
- [ ] **Shopping run** (P-shopping-run, owner's decision of 2026-12-17): it follows the widgets' settings. Check on each platform:
  - locked with "Hide amounts while locked": no figures;
  - "Show colours without amounts": no figures anywhere;
  - in-app Hide amounts: no effect.

  On a passcode-locked real iPhone: the Lock Screen, all three Dynamic Island sizes and StandBy. Watch the system redact the figures; the render test only shows that the views react to redaction. If it doesn't redact, treat "hide while locked" like colours only (one line, `ShoppingRuns.content`). On Android 15 and 16: the lock screen with the phone's "sensitive notifications" setting on and off, the public version, the status-bar figure on the system UI and on one maker's lock screen (e.g. Samsung), the always-on display, and switching the setting during a run.
- [ ] **Widgets on devices** with "Show colours without amounts", for December's 14 widgets.
- [ ] **Known, accepted limits.** Confirm each is still as described, and that translation didn't change it:
  - stale toasts keep a figure for a few seconds;
  - whole-file import errors quote the file's amount;
  - the width of the bank file's amount column;
  - Search matching digits while hidden.

## 9. Native and cross-device checks never run during engineering

- [ ] The plan's cross-device walkthrough, steps 1–7 (section 12), on synthetic budgets with local services.
- [ ] Windows and Linux desktop smoke checks: native save dialog, register return, keyboard edits, window state, reopened file.
- [ ] The Android ABIs other than arm64-v8a: the release build, as CI builds them.
- [ ] `npm run qa -- --labeled` driven through the real Tauri bridge.

## 10. Hand back to the owner

- [ ] The final report: implemented features, changed paths, test IDs, commands, results, limits, and the Gemini model and locale results.
- [ ] Publication, store submissions, marking Requests 35, 36, 57, 58 and 59 shipped, and telling requesters all stay with the owner. None of them is part of this checklist.
