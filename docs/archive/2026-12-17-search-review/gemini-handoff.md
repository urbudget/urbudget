# Gemini handoff · Search UrBudget (Request 57)

> **Superseded on 18 Dec 2026.** Everything releases together, so Search's localization goes in the one December handoff, [`../2026-12-17-implementation/gemini-handoff.md`](../2026-12-17-implementation/gemini-handoff.md), which folds in the material below (§2.3, §4.4, §4.7, §4.8, §6.10, §7.8, §7.9 there). Gemini works from that document; this one is kept for the record.

**Lead:** at handoff, replace each `CANDIDATE` below with the candidate commit. If it is later than `afd91b2d`, regenerate the inventory first (§5.1).

[Plan](../../plans/2026-12-17-app-wide-search.md) · [Tracker](../../plans/2026-12-17-search-review/tracker.md) · Consolidated inventory (kept out of Git: `reports/plans-evidence/2026-12-17-search-review/inventory/consolidated.md`) · [December's brief](../../plans/2026-12-17-implementation/gemini-localization.md) · [Language guide](../../LOCALIZATION.md) · [Glossary](../../LOCALIZATION-GLOSSARY.md)

December's handoff was written on `lead/merge` after this branch left it, so it isn't in this branch: read it with `git show lead/merge:docs/plans/2026-12-17-implementation/gemini-handoff.md`.

This document gives Gemini what it needs for the English review and the 13 translations of Search UrBudget, which comes after the December release. It names the commits, says what Search changed and where, gives the rules for each catalog (including Search's new phrase catalogs), and points to the full string list and the checks that must pass. It also explains the English choices that need context and lists the gaps already known. Every example is synthetic.

**December comes first.** Search is built on `lead/search`, which contains December up to `58dc6992`. December's strings get their own Gemini pass (December's handoff, above); this one covers only what Search adds. Until December's translations are merged into the candidate, every check below also reports December's keys. §5.3 says which are whose.

## 1. Candidate and baseline

| | |
| --- | --- |
| Repository | `urbudget/urbudget`; the lead's checkout is `/Users/ahmedhoranieh/Documents/projects/urbudget` |
| Branch | `lead/search` |
| Candidate (work from this commit) | `CANDIDATE` |
| Baseline | `58dc6992` (`58dc6992ee6c8bff51bc9ed0ebe99a99439bc633`): where `lead/search` left `lead/merge`, December's branch (`git merge-base lead/merge lead/search`) |
| Inventory and suite counts taken at | `afd91b2d` (`lead/search` at `50549013`, plus Search's help and release notes) |
| Range to review | `git diff 58dc6992...CANDIDATE` (three dots: from the merge-base) |

The work goes in two passes, in this order:

1. **English.** Edit and verify every new English string in context, including accessibility text, help and the phrase catalog's English. Answer each item in §6.
2. **Translations.** Apply the final English in all 13 non-English locales, in every affected catalog: ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hant, zh-Hans. Then write the 13 phrase catalogs (§4.5).

Preserve program behavior and financial meaning. Product decisions, publishing and store listings stay with the lead.

## 2. Scope

### 2.1 By platform

"Rows" counts the strings Search added that are still in use, from the consolidated inventory (kept out of Git: `reports/plans-evidence/2026-12-17-search-review/inventory/consolidated.md`). "Untranslated" is what each platform's check reports at `afd91b2d`, split into Search's keys and December's.

| Platform | Catalogs | Rows | Untranslated at `afd91b2d` |
| --- | --- | --- | --- |
| Rust engine | `crates/urbudget-core/src/i18n/{arabic,spanish,german,french,portuguese_br,japanese,korean,italian,turkish,polish,russian,chinese_hant,chinese_hans}.rs` | 4 | 208 keys in all 13 (engine and help together): Search 21, December 187 |
| Help (the Learn lesson, in the engine) | The same Rust catalogs. Source: `crates/urbudget-core/src/guide/content.rs`, `search_lesson` | 17 | Included in the 208 |
| Desktop | `desktop/src/i18n/{ar,es,de,fr,pt-BR,ja,ko,it,tr,pl,ru,zh-Hant,zh-Hans}.ts` | 156 | 588 keys in all 13: Search 156, December 432. Also December's 2 entries of the wrong kind and 3 unused entries |
| Android | `android/app/src/main/res/values-{ar,es,de,fr,pt-rBR,ja,ko,it,tr,pl,ru,b+zh+Hant,b+zh+Hans}/strings.xml` | 110 | 570 names in all 13: Search 110, December 460 |
| iOS and iPadOS | `ios/UrBudget/Localizable.xcstrings` (`InfoPlist` and `AppShortcuts` unchanged) | 167, plus 2 no longer used | 620 keys: Search 167, December 453 |
| Phrase catalogs (new) | `crates/urbudget-core/src/search/catalog/{ar,es,de,fr,pt-BR,ja,ko,it,tr,pl,ru,zh-Hant,zh-Hans}.json` | 174 | All 13 are `pending` and empty: 247 gaps (19 per language) |
| Registry titles | `crates/urbudget-core/src/search/registry.rs` | 137 | Not translated (§4.6) |

No Search row arrived translated. The website's getting-started page gained one sentence (English only), and the phones' guide page was regenerated with `web/scripts/app-guide.mjs`. The assistant's guide (`crates/urbudget-services/src/assistant/guide.md`) has a new `search` topic and four updated ones; it is English only and has no catalog.

### 2.2 By area

Rows still in use, by the inventory that lists them. Every row is untranslated in all 13 locales.

| Area | Changed surfaces | Rust | Help | Desktop | Android | iOS | Phrases |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [Desktop search](inventory/desktop.md) | The launchers (the sidebar's **Search UrBudget** field, the collapsed sidebar's magnifier, the top row without a sidebar), the search dialog (field, scope tabs All, Transactions, Budget, Go to and Learn, what was understood, suggestions, groups and best match, answers with their dates, Related, See all matching transactions, loading, no matches, unavailable, Did you mean, Show amounts in this answer, Matched memo), the guards' messages, Search all of UrBudget under Payees & rules and Learn's glossary, Search Learn in a page's help, the shortcut in Settings › Shortcuts | | | 137 | | | |
| [Matcher, register search and saved views](inventory/matcher.md) | The desktop register's chips (`is:split` and the kinds), its Search results pill, count and missing notices; a saved view made by a newer version | | | 18 | | | |
| [iPhone and iPad search](inventory/ios.md) | The magnifier on every page, the full-height sheet and the iPad panel, scope chips, answers and attention groups with their counts, notices, the register's search-and-filter bar behind the new sliders button (“Search and filter transactions”) | | | | | 167 | |
| [Android search](inventory/android.md) | The magnifier in every top bar and the More sheet's header, the search screen (scope tabs, groups, Related and Hide related, answers, attention), the register opened from search, Search all of UrBudget and Search Learn | | | | 110 | | |
| [Engine and phrase catalog](inventory/engine.md) | The words people type to reach a destination or ask a question; the registry's fallback titles | | | | | | 174 |
| [Money back in the register search](inventory/reimbursed.md) | "Reimbursed", "{amount} reimbursed" and "Reimbursement", matched by the engine and never shown | 3 | | | | | |
| [Shared reads](inventory/shared-reads.md) | One engine error, "Invalid attention summary." | 1 | | | | | |
| [Help](inventory/help.md) | The Learn lesson Search UrBudget, worded for each app | | 17 | | | | |
| Lead-added | `desktop/src/search/capture.tsx`, a development harness (§7.3) | | | 1 | | | |

### 2.3 Platform exclusions

The registry lists, for each of the 137 destinations, the platforms that have it and the capabilities it needs (`registry.rs`, `Spec::offered`); the engine offers a destination only where both hold. Every client has a handler for every destination on its platform and names no exclusion: desktop 132 (`desktop/src/search/routes.ts`, `EXCLUSIONS = {}`), iPhone and iPad 130 (`SearchRoutes.excluded` is empty), Android 129 (`SearchRoutes.HANDLERS`). Thirteen destinations aren't on all three:

| Destination | Platforms | Why |
| --- | --- | --- |
| `budget.hiddenGroup`, `settings.shortcuts`, `settings.resetLayout` | Desktop | Desktop-only: Hidden categories, Keyboard shortcuts, Reset layout |
| `settings.updates`, `settings.aiConnectors` | Desktop, with the `updates` and `aiConnectors` capabilities | In-app updates exist only in direct downloads; AI connectors only on desktop. Android declares neither |
| `payees.bankNames`, `export.ynab`, `export.ynabPlan` | Desktop and iPhone | Bank names and the YNAB exports aren't on Android |
| `settings.widgets`, `settings.dueWithin`, `learn.checkinReminder` | iPhone and Android (`widgets` for the first) | Widgets (with their Due within) and the weekly check-in reminder are phone features |
| `imports.bankMessages`, `bankMessages.pending` | Android, with `bankMessages` | Reading bank text messages is Android only |

For translation this means: a client string for one of these exists only on its platforms (don't add it elsewhere), and the phrase catalog's aliases for them are written once per language, like every other destination's. The Learn lesson and the release notes are worded per platform; the iPhone's text never names another platform.

## 3. Language documents

Read these first:

- [docs/LOCALIZATION.md](../../LOCALIZATION.md): the languages, what is never translated, Arabic style, and the Arabic glossary.
- [docs/LOCALIZATION-GLOSSARY.md](../../LOCALIZATION-GLOSSARY.md): the general rules, style for each language, the Tier 1 and Tier 2 glossaries.
- December's handoff (`git show lead/merge:docs/plans/2026-12-17-implementation/gemini-handoff.md`), §4 and §7.8: the same catalogs, and the glossary gaps December left.

Search's new terms aren't in either glossary yet (§7.8). Choose one term per idea, use it on all three apps, and add it to the glossary in the same change.

## 4. Rules for each catalog

The client catalogs follow December's rules unchanged (its §4.1 to §4.6: iOS, Android, desktop, Rust, Arabic formatting, changing English). The rules that matter most are repeated here.

### 4.1 iOS (`.xcstrings`)

- Edit only with a script that loads the file as JSON and writes it back with exactly `json.dumps(data, indent=2, ensure_ascii=False, separators=(',', ': ')) + '\n'`. Check that it round-trips byte for byte before the first edit. Never open a catalog in Xcode and never run `xcstringstool`.
- Every translated unit is `"state": "translated"`.
- Plurals: Arabic zero, one, two, few, many, other; pl and ru one, few, many, other; ja, ko, zh-Hant and zh-Hans other; the rest one, other. Search's attention lines and answers count (`%lld overdue bills`, `%lld bills to fund`, `%@ spent across %lld transactions`): each needs its forms.
- Arabic: wrap every `%@` in U+2068 … U+2069 yourself. Integers (`%lld`) need no wrapping. Western digits only.

### 4.2 Android (`values*/strings.xml`)

- Translate under the same name in each `values-*` folder. Keep every `%1$s` and its number; reorder freely. Escape apostrophes and quotes.
- `<plurals>` cover each locale's quantities (`search_attention_*` count).
- `arabicReadsRightToLeft`: a string starts with an Arabic word, has no "→", and no bare figure outside an isolate.

### 4.3 Desktop (`desktop/src/i18n/*.ts`)

- `t(key)`: the key is the English, `{placeholders}` kept by name. `tn(count, one, other)`: the key is the **other** form and the value the locale's CLDR forms. `tc(context, key)`: key `"key (context)"`.
- `catalog.test.ts` fails on a missing key, an unused key, or the wrong kind.

### 4.4 Rust (`crates/urbudget-core/src/i18n/*.rs`)

- Keys are the exact English (`t!`, `tr`), in `MESSAGES`; `{placeholders}` must match. Error-code prefixes stay as they are.
- **"Reimbursed", "{amount} reimbursed" and "Reimbursement" are matched, never shown.** The register's search finds money paid back by these words in the app's language. Translate each **exactly as that language's apps already translate the row label it names**, character for character, so the word a person reads on a row is the word that finds it: desktop `"Reimbursed"`, `"{amount} reimbursed"`, `"Reimbursement"`; iPhone `Reimbursed`, `%@ reimbursed`, `Reimbursement`; Android `reimburse_chip_full`, `reimburse_chip_partial`, `reimburse_chip_deposit`. Copy, don't write new translations. zh-Hans first needs a decision (§6.1).

### 4.5 The phrase catalogs (`crates/urbudget-core/src/search/catalog/<lang>.json`) — new

These hold the words people **type** to reach a destination or ask a question, one file per language. `en.json` is complete (status `complete`); the 13 others have the same structure, empty, with status `pending`, and until one is filled, requests in that language use the English phrases. The [engine inventory](inventory/engine.md) explains each part; the consolidated inventory has one row for each of the 174 parts with what it's for.

- **Write each language's own phrases.** Don't translate word for word, and don't copy English into another language's file. Phrases are matched, never shown.
- **Folding.** Everything is folded before matching: lowercase, accents and Arabic marks removed, punctuation dropped, Chinese, Japanese and Korean split into characters, Arabic-Indic digits mapped to Western ones. Write ordinary spelling, with Western digits.
- **Slots.** Keep `{subject}`, `{period}`, `{any}`, `{month}` and `{year}` exactly, in the order the language needs. `{subject}` is a category, payee, account, loan, holding or Learn term; `{period}` a phrase from `periods` or a month; `{any}` ignored text.
- **Parts.** `destinations.<key>` (117 keys: aliases for a page, setting, action or attention group; the person sees the client's own title, not these); `intents.<intent>.patterns` (18 questions); `intents.<intent>.examples.positive` and `.ambiguous` (test sentences); `periods.<rule>` (12 fixed rule names), `periodPrefixes`, `months` and `monthsShort` (exactly 12 each, January first; a language without short names repeats the long ones), `monthTemplates` (`{month} {year}`; Chinese, Japanese and Korean use their own order, `{year}年{month}`); `fillers`, `slots.loan`, `slots.card`, `cues.learn`, `cues.open`.
- **Don't collide.** An alias that matches two destinations makes them tie; a pattern must not also fit another intent's question; a filler must not be a meaningful word in names.
- **Test sentences keep the fixture's names in English** in every language (the budget in `search/tests.rs`): Groceries, Fuel, Maple Market, Visa, Rent, Insurance, Mortgage, Checking, Brokerage, AAPL, VTI. They are the person's data, not app text; only the words around them change. English also has deliberately unanswerable sentences (“How do I xyzzy?”) among its ambiguous examples: write the language's own.
- **Keep the product's terms.** Each language's words for Available, Unassigned and Assigned as the glossaries give them. UrBudget, SimpleFIN, YNAB and IBKR stay as they are.
- **Set `status` to `complete`** when every intent has patterns and both kinds of example, `periods` is filled and `months` has 12. From then on `search::tests::every_english_positive_example_is_recognized_and_every_ambiguous_one_gives_no_single_answer` asks that language's examples on the test fixture: each positive one must be recognized as its intent, and each ambiguous one must not give one confident answer. Leave `version` as it is, and replace `about`'s “Pending…” note with `en.json`'s `about`, which describes any language's file.
- These are plain JSON files: two-space indentation, UTF-8, no escaping of non-ASCII.

### 4.6 The registry's titles: no translation

`registry.rs` gives each destination an English title (the last argument of `spec(…)`). It is a fallback for tests and for a client that sends no title of its own. Desktop and iPhone send their own localized title for every destination they open. **Android sends its own for only 8 of its 129** (App.kt's `searchTitles`), so Android shows the other 121 in English in every language. That's a client gap for the lead (§7.1), not a string to translate here: leave `registry.rs` alone.

### 4.7 Changing English

On desktop, Rust and iOS the key **is** the English: a change is a new key at every call site, in tests that read it and in all 14 catalogs, with the mapping recorded. On Android, change the value under the same name and all 13 translations together. In `en.json`, a changed phrase is just a changed phrase, but the English examples must still pass the example test. Keep the same wording for the same thing on all three apps unless a platform term differs ("this computer", "this device").

## 5. The material

### 5.1 The consolidated inventory

- inventory/consolidated.md (kept out of Git: `reports/plans-evidence/2026-12-17-search-review/inventory/consolidated.md`) is the full list; consolidated.json (kept out of Git: `reports/plans-evidence/2026-12-17-search-review/inventory/consolidated.json`) is its machine-readable form.
- The generator is [inventory/consolidate.mjs](inventory/consolidate.mjs), December's script for Search. It reads git at the merge-base and the head, extracts English from December's five surfaces and two of Search's (the phrase catalogs and the registry's titles), and matches each string to the Search agents' inventories (the other `inventory/*.md`) and the lead's notes ([consolidate-notes.json](inventory/consolidate-notes.json)).
- To regenerate at the candidate, from the repository root:

  ```sh
  node docs/plans/2026-12-17-search-review/inventory/consolidate.mjs --base lead/merge --head CANDIDATE
  ```

  It needs the desktop's TypeScript (`desktop/node_modules`, or another worktree's). By default it compares from where the head left `lead/merge`, so it lists only what Search adds.
- At `afd91b2d` it lists 769 rows: rust 4, help 19 (17 Learn strings, the getting-started paragraph, and that paragraph's old version), desktop 156, android 110, ios 169 (2 no longer used), phrases 174, registry 137.

The columns are December's: brief and surface; source path and key, with call sites; action and English; meaning and interaction, with its source in brackets; substitutions and variants; constraints. **lead-added** marks a string no Search inventory listed, with the lead's meaning. **TODO-meaning** would mark a string with no meaning yet. There are none.

### 5.2 The buckets

Every item in (b) to (f) carries a lead verdict in `consolidated.md`.

| Bucket | At `afd91b2d` | What it holds and what to do |
| --- | --- | --- |
| (a) In the diff, in no Search inventory | 1 | `desktop/src/search/capture.tsx`'s “Welcome to UrBudget” (§7.3) |
| (b) Inventory rows with no diff entry | 11 | Nine iOS rows that list existing keys as new (reused, unchanged), the engine's untranslated errors and the assistant's guide (both no translation by design). Nothing to translate |
| (c) English changed under an unchanged key, or reworded | 0 | — |
| (d) Removed, or no longer used | 3 | iOS “Category: %@” and “Filters and actions” (the old register filter menu; §7.2), and the getting-started paragraph's old version (English only) |
| (e) The same English with different meanings | 22, plus a reuse check of 221 keys | All fit except one reuse: iOS “Search” (§6.3). Read the verdicts |
| (f) Placeholder or plural differences between platforms | 9 | All intended: desktop's attention titles carry no count (it shows the count beside them), the phones' sentences do; desktop's “{amount} overspent” is money, iOS's “%lld overspent” a count |

"English decisions needing context", at the end of `consolidated.md`, lists every open English question with its call site.

### 5.3 The checks

Run from the repository root unless a line says otherwise. All must pass at the end, and none may be weakened. The counts are at `afd91b2d`; each splits into Search's keys and December's.

| Check | Command | At `afd91b2d` |
| --- | --- | --- |
| Rust | `cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core i18n` | 6 passed, 1 failed: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`. Its message lists 272 lines for Arabic, one per call site: 208 distinct keys, 21 Search's (4 engine, 17 help) and 187 December's. No unused entries |
| Phrase catalogs | `cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --lib search` | 54 passed, 1 failed: `search::intents::tests::every_locale_has_phrases_for_every_intent`, 247 gaps (each of 13 languages × 18 intents, and its periods and months). The example test passes for English only; it checks each language once its status is `complete` |
| Desktop | `cd desktop && npx vitest run src/i18n` | 3 files, 53 tests: 26 failed, 27 passed, all in `catalog.test.ts`, two per language. “Translates every string the code uses and has nothing unused”: 690 call sites, 588 distinct keys (Search 156, December 432), and December's 3 unused entries. “Has plural forms exactly where the code counts”: December's 2 keys |
| Android | From `android/`: `./gradlew --no-daemon :app:testDebugUnitTest --tests app.urbudget.nativeapp.StringResourcesTest` | `everyStringIsTranslated` fails: 570 names missing in each of the 13 folders (Search 110, December 460). This count came from comparing `values/` with each `values-*/` folder directly (not from Gradle, to spare a build) and from the inventory's own replica of the test; both found the same 570 |
| iOS | `node ios/scripts/check-translations.mjs` | Exit 1: "3 catalogs, 3533 strings (126 with plural forms) across 13 languages: 8086 problems", over 620 keys (Search 167, December 453). It prints the first 60 problems |

Every key each check reports is covered: by Search's rows, or by December's committed inventory at `lead/merge` or `58dc6992` (`consolidated.md`, "Against the test suites' missing-translation lists": none not covered by either). Once December's translations are in the candidate, the checks report Search's keys only: Rust 21, desktop 156, Android 110, iOS 167, phrases 247.

For the full suites at `3526a689` (the tracker's): Rust 1,517 passed, 2 failed (the two above), 3 ignored; desktop 1,588 passed, 26 failed (`catalog.test.ts`), 1 skipped; Android 820 run, 1 failed (`StringResourcesTest`), 1 skipped; iOS (Xcode 27.1) 628 run, 1 skipped, 0 failures. The help checks on this branch: `cargo test -p urbudget-services assistant::guide` (3 passed), `cargo test -p urbudget-core --lib guide` (57 passed), and `cd web && npx vitest run test/site.test.ts` (74 passed; it checks the phones' guide page is regenerated). Also run Android lint (`:app:lintDebug`): no new `MissingTranslation`, `StringFormatInvalid` or `PluralsCandidate`. The lead reruns builds, `ios/scripts/check-catalog-coverage.mjs` after an iOS build, and the behavior tests.

## 6. English decisions needing context

### 6.1 Money back in zh-Hans: 已报销 or 已归还 (the tracker's Decisions, 17 December)

The owner brought "Reimbursed" and "Reimbursement" back to the register search on every platform. The engine matches the words the rows show, in the app's language (§4.4). In Simplified Chinese the apps disagree today:

- desktop writes "Reimbursed" and "{amount} reimbursed" with **已报销**;
- iPhone and Android write them with **已归还**.

“Reimbursement” (money received for an expense) is 报销 on all three already.

The engine can hold only one. Choose one wording, apply it to all three apps' row labels (desktop `zh-Hans.ts`; iPhone `Localizable.xcstrings`; Android `values-b+zh+Hans`'s `reimburse_chip_full` and `reimburse_chip_partial`), and then give the engine's three keys in `chinese_hans.rs` exactly those words. 已报销 suggests an expense claim paid by an employer; 已归还 money handed back. UrBudget's Reimburse covers both (a friend's share of a dinner, a work trip), so pick the one that reads right for both, and say which in your report. Every other language already agrees across the apps: copy the existing words.

### 6.2 The phrase catalog is matched, not shown

Its English is lowercase, without punctuation, and full of near-synonyms on purpose ("move money", "move funds", "transfer between categories"). Review it for what people would type, not for style. Questions are casual: no politeness formulas. A month name with no year means the latest such month up to now; "next week" means today through 7 days from today, as the bill warnings count, not the next calendar week.

### 6.3 iPhone "Search": a button and a noun

`Search` was translated for a search button, a verb in some languages (de "Suchen"). Search now also uses it as a noun, naming search's temporary list in the register's title ("Search · 12 transactions", `ios/UrBudget/Screens/Transactions/TransactionsList.swift:1062`). Either give the list its own key (an English change: record it) or a translation that fits both.

### 6.4 "Search UrBudget" is the feature's name

It names the launcher on every app, the lesson, and the assistant's guide. Translate it once per language as an imperative or a noun phrase, whichever the platform's own search fields use, and keep it identical on all three apps and in the lesson. "Search all of UrBudget" and "Search Learn" are its two scoped forms.

### 6.5 Words the help quotes

The Learn lesson and the assistant's guide name controls by their visible words: Search UrBudget, Hide amounts, the scope tabs. After translating a label, check the lesson's sentence that names it (`content.rs`, `search_lesson`) uses the same words.

### 6.6 Scope tabs and group headings share words with pages

All, Transactions, Budget, Go to and Learn are search's scope tabs; Payees, Categories, Accounts, Loans, Holdings, Saved views and Needs attention are its group headings. Most reuse the page's own word (bucket (e)). Where a language needs a different form for a tab that narrows a search, give the tab its own key rather than changing the page's.

## 7. Known gaps

### 7.1 Android shows 121 destination titles in English

Android sends localized titles for only 8 destinations (`android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt`, `searchTitles`); for the other 121 of its 129, the engine falls back to `registry.rs`'s English. In every other language, Android's Go to results show English titles until the client sends its own. The inventory's registry rows say which (meaning column). Not for Gemini: the lead decides whether Android names them from its existing strings.

### 7.2 Keys no longer used

iOS `Category: %@` and `Filters and actions` (the register's old filter menu, replaced by the search bar's chips). Xcode keeps them as stale; remove them after checking with `git grep`. No other platform has unused Search keys. December's 3 unused desktop entries and 2 wrong-kind keys belong to December's pass.

### 7.3 A development string in the desktop catalog

`desktop/src/search/capture.tsx` is the visual reviewer's capture harness, loaded only by `search-capture.html`, which no build includes. It wraps "Welcome to UrBudget" in `t()`, so `catalog.test.ts` asks for 13 translations of text no release shows. Translate it plainly, or the lead drops the `t()`; don't skip it, or the check fails.

### 7.4 The phrase catalogs start empty

All 13 are `pending`. Until each is filled, a person typing in that language gets English phrase matching only: names of their own categories and payees still match, but questions and page aliases work only in English.

### 7.5 Bucket (e) verdicts

All fit, with two notes: desktop's "Split transactions" must be a noun phrase in both places (a destination's title and the `is:split` chip), never the verb; Android's "Needs attention" names a bank connection in one place and the budget's attention group in the other, so a language that must name the subject translates each for its own. Eight lowercase iOS keys the reuse check found (`account`, `activity`, `approval`, `assigned`, `available`, `balance`, `category`, `period`) are wire values in code, not text.

### 7.6 Bucket (f) mismatches

All 9 are intended; keep each platform's arguments (§5.2).

### 7.7 TODO-meaning

None. Every row has a meaning: from a Search inventory, the registry's own spec, or the lead's notes.

### 7.8 Glossary gaps

Search's terms are in neither glossary: Search UrBudget; the scope tabs (All, Go to); Related; Did you mean; Matched memo; Show amounts in this answer; the attention groups (Overdue bills, Underfunded categories, Bills to fund, Forecast gaps, Imports to review, Saved views to repair); "needs attention" (Arabic has it); and December's gaps that Search reuses (saved view, hide amounts, check-in). zh-Hans still has no column or style section. Add every term you settle on, in the same change as the translations.

## 8. What Gemini returns

1. **The exact model identifier,** as the API or CLI reports it. Name the model itself, not its family. If you can't run as Gemini, stop and say so. No other model may stand in.
2. **Commits.** The candidate you worked from (it must equal `CANDIDATE`), and your commits on top of it.
3. **English changes:** a table of platform, key or name, old English, new English, call sites changed, and why. Include the phrase catalog's English if you changed it.
4. **Key mappings,** per platform: every key renamed, split, merged or removed, old to new, including §7.2.
5. **English decisions:** an answer to every item in §6 and in "English decisions needing context", with the zh-Hans wording chosen in §6.1.
6. **Completion per locale:** for each platform, the phrase catalogs included, and each of the 13 locales, keys translated out of keys required. Use 100% only when that platform's check passes.
7. **Test output:** the summary lines of the checks in §5.3, as printed, and Android lint's result.
8. **Glossary additions,** with the terms for each language.
9. **Remaining gaps, listed by key.** A gap is open work, not a pass. Never copy English as a translation, or English phrases into another language's catalog, to close one.

## 9. Prompt for Gemini

> You are doing the English review and localization of Search UrBudget (Request 57), the app-wide search in UrBudget's desktop, iPhone and iPad, and Android apps. Work in the repository at commit `CANDIDATE` on `lead/search`, and compare it with the baseline `58dc6992`, where it left December's branch: `git diff 58dc6992...CANDIDATE`.
>
> Read `docs/plans/2026-12-17-search-review/gemini-handoff.md` first, then December's handoff (`git show lead/merge:docs/plans/2026-12-17-implementation/gemini-handoff.md`; its catalog rules apply unchanged), `docs/LOCALIZATION.md` and `docs/LOCALIZATION-GLOSSARY.md`. Your list of strings is `docs/plans/2026-12-17-search-review/inventory/consolidated.md`. Each row gives the key, every call site, the meaning, the placeholders and the constraints. Check it against the diff, and regenerate it with the command in the handoff if the candidate is newer than `afd91b2d`.
>
> First, English. Read every new English string in context at its call sites, including accessibility labels, the search answers, the Learn lesson and the phrase catalog `crates/urbudget-core/src/search/catalog/en.json`. Make it clear, consistent across the three apps and true to the financial meaning. Answer every English decision in section 6 of the handoff, starting with the Simplified Chinese wording for money paid back. On desktop, Rust and iOS the key is the English, so a change is a new key: change it at every call site, in tests that read it and in every catalog, and record the mapping. Android resource names stay the same.
>
> Then translate the final English into all 13 locales: ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hant and zh-Hans. Cover every affected catalog: the Rust engine files, the desktop `i18n/*.ts` files, Android's `values-*/strings.xml` and the iOS `.xcstrings`. The engine's "Reimbursed", "{amount} reimbursed" and "Reimbursement" copy each language's existing row labels exactly. Then fill the 13 phrase catalogs `search/catalog/<lang>.json` with phrases natural in each language, never word-for-word and never English, keeping the slots and the fixture's English names in examples, and set each one's status to `complete`. Leave `registry.rs` untranslated. Follow the glossary, and add any term you settle on. Give each locale its plural forms. Remove the unused iOS keys in section 7 after checking them with `git grep`.
>
> Rules you must keep:
>
> - Edit `.xcstrings` files only with a script that writes `json.dumps(data, indent=2, ensure_ascii=False, separators=(',', ': ')) + '\n'`. Never use Xcode or `xcstringstool`.
> - In Arabic iOS translations, wrap every `%@` in U+2068 … U+2069.
> - Elsewhere, add no direction marks, list separators, no-break spaces or word joiners: the code adds them.
> - Keep every placeholder, argument number, slot (`{subject}`, `{period}`, `{any}`, `{month}`, `{year}`) and error-code prefix.
> - Use Western digits.
> - Never copy English as a translation.
>
> Verify with the checks in section 5.3 of the handoff until they pass, without weakening any test; the phrase catalogs pass when `every_locale_has_phrases_for_every_intent` and the example test both pass. Then run Android lint.
>
> Don't change program behavior, product decisions or anything outside text and catalogs. Don't push to `main` or `lead/merge`, and don't publish.
>
> Report back:
>
> - your exact model identifier;
> - the candidate commit and your commits;
> - the English changes and key mappings, by platform;
> - your answers to the English decisions;
> - completion per platform and locale, the phrase catalogs included;
> - the checks' output;
> - your glossary additions;
> - every remaining gap, by key.
