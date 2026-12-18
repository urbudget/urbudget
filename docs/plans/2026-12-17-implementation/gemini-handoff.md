# Gemini handoff · December 2026 release (Requests 35, 36, 57, 58, 59)

**Candidate:** `c6ac37ec` on `lead/merge`. Every count below was regenerated at it, and the full suites ran at it (engineering report §4.1b).

> **Candidate moved to `8e678947` (19 Dec).** Work from `8e678947` or later. The owner decided that budgets upgrade to the newer format without asking and that new budgets start in it, and the sample budget got subcategories. For you that means:
> - **Removed:** the upgrade prompt's English, 17 desktop keys, 18 Android strings and 17 iPhone keys, none of which had translations (`inventory/no-upgrade-prompt.md`), plus the engine's "This change needs the newer budget format…" message (`inventory/never-synced-upgrade.md`).
> - **Added:** six sample-budget names in the engine catalogs: Fresh food, Pantry, Dinners, Lunches, Spice market, Lunch near work (`inventory/sample-subcategories.md`).
> - **Reworded:** three lines of the assistant guide (`crates/urbudget-services/src/assistant/guide.md`, English only).
>
> At `8e678947` the checks report 221 Rust keys, 600 desktop keys, 571 Android names (lint: 571 `MissingTranslation`) and 627 iOS keys (3,540 strings, 8,177 problems). The consolidated inventory has 2,201 rows. The per-brief table in §2.2 and the counts below it are still at `c6ac37ec`; the checks are what count.

**One release, one handoff.** The owner decided on 18 Dec 2026 that everything releases together. This handoff now covers all of it in one pass: December's work (Requests 35 and 36), Search UrBudget (Request 57), the Mac's Start month field (Request 58) and target changes from a later month (Request 59). It replaces the separate Search handoff (`docs/plans/2026-12-17-search-review/gemini-handoff.md`), whose Search-only material is folded in below.

[Brief](gemini-localization.md) · [Consolidated inventory](inventory/consolidated.md) · [Language guide](../../LOCALIZATION.md) · [Glossary](../../LOCALIZATION-GLOSSARY.md) · [Post-localization checklist](post-localization-checklist.md) · [Tracker](tracker.md) · [Search tracker](../2026-12-17-search-review/tracker.md) · [Target changes](target-changes.md)

This document gives Gemini what it needs for the final English review and for all 13 translations of the December release. It names the commits, says what changed and where, gives the rules for each catalog, and points to the full string list and the checks that must pass. It also explains the English choices that need context and lists the gaps already known. Every example is synthetic.

## 1. Candidate and baseline

| | |
| --- | --- |
| Repository | `urbudget/urbudget`; the lead's checkout is `/Users/ahmedhoranieh/Documents/projects/urbudget` |
| Candidate (work from this commit) | `c6ac37ec` (`c6ac37ec565a905add59f57322dc16a4c18cd3bb`), on `lead/merge`. Later commits on `lead/merge` change only `docs/`, screenshots and `scripts/screenshots/`: `git diff --stat c6ac37ec origin/lead/merge -- . ':!docs' ':!scripts/screenshots'` must print nothing. Start from the tip of `lead/merge` and report it |
| Baseline | `6353eee2` (`6353eee2e5a1ec6d769b496c23375a335410e1e9`) |
| Inventory and suite counts taken at | `c6ac37ec`, where the full suites also ran (engineering report §4.1b) |
| Range to review | `git diff 6353eee2..c6ac37ec` |

The work goes in two passes, in this order:

1. **English.** Edit and verify every new or changed English string in context, including accessibility text and help. Answer each item in §6.
2. **Translations.** Apply the final English in all 13 non-English locales, in every affected catalog: ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hant, zh-Hans.

Preserve program behavior and financial meaning. Product decisions, publishing and store listings stay with the lead.

## 2. Scope

### 2.1 By platform

"Rows" counts the strings this range added or changed that are still in use, from the [consolidated inventory](inventory/consolidated.md). "Untranslated" is what each platform's check reports at `c6ac37ec`.

| Platform | Catalogs | Rows | Untranslated at `c6ac37ec` |
| --- | --- | --- | --- |
| Rust engine (also covers `desktop/src-tauri`) | `crates/urbudget-core/src/i18n/{arabic,spanish,german,french,portuguese_br,japanese,korean,italian,turkish,polish,russian,chinese_hant,chinese_hans}.rs` | 85 | 216 keys in all 13 (engine and help together) |
| Help (the guide and lessons, in the engine) | The same Rust catalogs. Sources: `crates/urbudget-core/src/guide/content.rs` (112), `explain.rs` (11), `journey.rs` (8). One more row is the website's getting-started page, English only | 132 | Included in the 216 |
| Search's phrase catalogs | `crates/urbudget-core/src/search/catalog/<lang>.json` (§4.7) | 19 intents | All 19 in all 13 (247 gaps) |
| Desktop | `desktop/src/i18n/{ar,es,de,fr,pt-BR,ja,ko,it,tr,pl,ru,zh-Hant,zh-Hans}.ts` | 658 | 617 keys in all 13. Also 2 entries of the wrong kind and 3 unused entries |
| Android and Glance | `android/app/src/main/res/values-{ar,es,de,fr,pt-rBR,ja,ko,it,tr,pl,ru,b+zh+Hant,b+zh+Hans}/strings.xml` | 627 | 589 names in all 13 |
| iOS, WidgetKit, Live Activity and shortcuts | `ios/UrBudget/Localizable.xcstrings`, `InfoPlist.xcstrings` (one new key, `CFBundleName`), `AppShortcuts.xcstrings` (unchanged) | 692 | 644 keys: 632 missing in all 13, and 12 whose English now varies by count while their translations don't |

Some rows arrived already translated: 41 on desktop, 38 on Android and 47 on iOS. These are mostly the reports work and the target progress setting. The website's getting-started page gained one sentence about Search (English only, like the rest of that page), and the phones' guide page was regenerated from it with `web/scripts/app-guide.mjs`.

### 2.2 By brief

Rows still untranslated in all 13 locales, by the brief or request whose inventory lists them. The columns add up to §2.1's counts: Rust and Help to 216, desktop to 617, Android to 589 and iOS to 632. Not in the table:

- 12 iOS keys whose English gained plural forms (§7.4), which make iOS 644;
- iOS `CFBundleName` ("UrBudget", a name that is never translated);
- two desktop keys whose 13 translations exist but are the wrong kind (§7.4), one from Help and one from the localization fixes;
- Request 58 (the Mac's Start month field), which reuses the month field and adds no string.

| Brief | Changed surfaces | Rust | Help | Desktop | Android | iOS |
| --- | --- | --- | --- | --- | --- | --- |
| [01](01-storage-sync-and-protection.md) Storage, sync and protection | The review sheet before a change (every client), what closing or deleting an account affects, the desktop sync conflict viewer, YNAB refresh review, the reconciled-entry protection setting, sync notes | 19 | | 50 | 54 | 46 |
| [02](02-accounts.md) Accounts | New account forms, the account type picker, the card payment form, the setup walkthrough | 2 | | 5 | 4 | 3 |
| [03](03-transaction-entry.md) Transaction entry, with 03a subcategories | Subcategory pickers and paths, create and rename errors, a category's Activity, bulk categorize | 13 | | 16 | 26 | 20 |
| Subcategory rows on the budget (03a follow-up, §6.8a) | Subcategories as rows under their category on every client, with their add and arrange controls ([desktop](inventory/subcategory-rows-desktop.md), [iOS](inventory/subcategory-rows-ios.md), [Android](inventory/subcategory-rows-android.md)) | | 3 | 16 | 5 | 6 |
| [03b](03b-rules-and-reimbursements.md) Rules and reimbursements | Import rules and payee defaults, the Reimburse sheet, deleting a category with a replacement | 19 | | 28 | 30 | 28 |
| [04](04-imports.md) Imports | Import review on every client (bank file, bank connections, Interactive Brokers, assistant), bank message chips, the YNAB import | | | 16 | 21 | 14 |
| [05](05-occurrences-and-posting.md) Occurrences and posting | Engine errors and reads for loan records | 10 | | | 1 | |
| [06](06-payoff-experience.md) Payoff experience | The loan header and its quote, the payoff plan form, the payoff planner, Compare debts, Pay a loan, review payment lines, waivers and charges. This is the largest set | 1 | | 207 | 205 | 204 |
| [07](07-funding-and-forecast.md) Funding and Forecast | The target editor, Quick assign, the budget inspector, the Forecast, desktop help | 9 | | 39 | 38 | 45 |
| [08](08-reports-and-views.md) Reports and views | Saved views (menu and sheet), repair dialogs, report details | 4 | | 18 | 26 | 19 |
| [09](09-widgets-and-reminders.md) Widgets and reminders | Settings › Widgets, widget nudges, the weekly check-in reminder (phones only) | | | | 15 | 17 |
| [10](10-privacy.md) Amount privacy | The Hide amounts switch and its help, hidden messages, the share prompt, hidden amounts in conflicts | | | 23 | 25 | 20 |
| Search UrBudget (Request 57) | The launcher and its results on every client, Go to and Learn, attention groups, the register's search bar, chips and saved views, the Learn lesson and the assistant's guide ([Search inventories](../2026-12-17-search-review/inventory/)) | 4 | 17 | 157 | 111 | 176 |
| Target changes from a later month (Request 59) | The target editor's Changes ahead and its change form, the month row's line, the engine's refusals and the tour stop ([desktop](inventory/target-changes-desktop.md), [iOS](inventory/target-changes-ios.md), [Android](inventory/target-changes-android.md), [engine](inventory/target-changes-engine.md)) | 4 | 1 | 26 | 14 | 16 |
| Help | The guide and lessons ([inventory](inventory/help.md)) | | 110 | | 1 | |
| Visual fixes (review 6, `A6-…`) | Wording fixes from the visual review on every client ([desktop](inventory/visual-fixes-desktop.md), [iOS](inventory/visual-fixes-ios.md), [Android](inventory/visual-fixes-android.md), [loans](inventory/visual-fixes-loans.md)) | | | 14 | 13 | 16 |
| Lead integration | Two desktop strings from merges ([lead](inventory/lead.md)) | | | 2 | | |
| Reports work, no agent inventory | Balance sheet, Investing, Inspection, Holdings, report math. The lead wrote the meanings. Almost all arrived translated: 33 rows on desktop, 34 on Android and 43 on iOS, of which only one on iOS is untranslated | | | | | 1 |

Cross-cutting surfaces, counted by call-site path among the untranslated rows. These rows are already in the table above.

- **Widgets and the shopping run:** Android 12 (Glance and the shopping-run notification); iOS 15 (WidgetKit and the Live Activity).
- **Assistant UI:** Rust 1, desktop 6, Android 8, iOS 6.
- **Guide, Learn and the check-in reminder:** help 131, desktop 1, Android 6, iOS 9.
- **InfoPlist:** iOS 1 (`CFBundleName`, "UrBudget", a name that is never translated). **AppShortcuts:** no change.

### 2.3 Search UrBudget: platform exclusions

The registry (`crates/urbudget-core/src/search/registry.rs`, `Spec::offered`) lists, for each destination, the platforms that have it and the capabilities it needs; the engine offers a destination only where both hold, and with no budget open only the destinations marked `withoutBudget` (the library, Learn, and the app's own theme, language, hide-amounts and feedback settings, plus the account pages on desktop and Android). Every client has a handler and its own localized title for every destination on its platform (Android's `SearchTitles.kt` covers all of its destinations). Some destinations aren't on all three:

| Destination | Platforms | Why |
| --- | --- | --- |
| `budget.hiddenGroup`, `settings.shortcuts`, `settings.resetLayout` | Desktop | Hidden categories, Keyboard shortcuts, Reset layout |
| `settings.updates`, `settings.aiConnectors` | Desktop, with the `updates` and `aiConnectors` capabilities | In-app updates exist only in direct downloads; AI connectors only on desktop |
| `payees.bankNames`, `export.ynab`, `export.ynabPlan` | Desktop and iPhone | Bank names and the YNAB exports aren't on Android |
| `settings.widgets`, `settings.dueWithin`, `learn.checkinReminder` | iPhone and Android | Widgets (with their Due within) and the weekly check-in reminder are phone features |
| `imports.bankMessages`, `bankMessages.pending` | Android, with `bankMessages` | Reading bank text messages is Android only |
| `accounts.reconciledConfirm`, `settings.flagNames`, `investments.pending`, `learn.milestones` | iPhone and Android | Not on the desktop |

A client string for one of these exists only on its platforms: don't add it elsewhere. The phrase catalog's aliases for them are written once per language, like every other destination's (§4.7). The Learn lesson and the release notes are worded per platform; the iPhone's text never names another platform.

## 3. Language documents

Read these first:

- [docs/LOCALIZATION.md](../../LOCALIZATION.md): the languages, what is never translated, Arabic style, and the Arabic glossary with the terms the apps settled on.
- [docs/LOCALIZATION-GLOSSARY.md](../../LOCALIZATION-GLOSSARY.md): the general rules, style for each language, the Tier 1 glossary (es, de, fr, pt-BR, ja) and the Tier 2 glossary (ko, it, tr, pl, ru, zh-Hant).
- [gemini-localization.md, the catalogs table](gemini-localization.md#catalogs-and-verification): what to update and check on each surface.

Both glossaries have gaps (§7.8):

- **zh-Hans has no column or style section.** Take its terms from the existing zh-Hans catalogs, and record each new choice.
- **Missing terms.** Where a term is missing, choose one, use it everywhere, and add it to the glossary in the same change.

## 4. Rules for each catalog

### 4.1 iOS (`.xcstrings`)

- **Not Xcode's layout.** The repository's `Localizable.xcstrings` (268,857 lines), `InfoPlist.xcstrings` and `AppShortcuts.xcstrings` use `": "` between key and value (Xcode writes `" : "`), and keep keys in insertion order (Xcode sorts them).
- **Edit only with a script.** Load the file as JSON, change it, and write it back with exactly:

  ```python
  json.dumps(data, indent=2, ensure_ascii=False, separators=(',', ': ')) + '\n'
  ```

  All three catalogs round-trip byte for byte this way at `c6ac37ec` (checked by the lead): check that before your first edit.
- **Never open a catalog in Xcode, and never run `xcstringstool`** (sync, export or import). Either rewrites the whole file.
- **Every translated unit is `"state": "translated"`.** Leave no `new` or `needs_review` on a shipped key.
- **Plurals.** Where the English has plural forms, give each locale its CLDR categories:
  - Arabic: zero, one, two, few, many, other;
  - pl and ru: one, few, many, other;
  - ja, ko, zh-Hant and zh-Hans: other;
  - the rest: one, other.

  A plural substitution (`%1$#@name@`) keeps `%arg` in every form, except where a form may drop the count (the check knows which). A translation must vary by count wherever its English does.
- **Arabic arguments.** Wrap every `%@` (and `%1$@` and so on) in U+2068 … U+2069 yourself. `check-translations.mjs` fails a translation that doesn't. Integers (`%lld`) need no wrapping. Use Western digits only.
- **Keys are mostly the English source text.** A few are named keys with an English value and a comment: `payoff.time`, `reminder.day`, `reports.shareOfGroup`, `reports.age.change` and similar. Translate the value, never the key.

### 4.2 Android (`values*/strings.xml`)

- **Resource names stay stable.** Translate under the same name in each `values-*` folder.
  - If the English must change, change it in `values/strings.xml` and in all 13 translations in the same edit. No test detects stale words under an unchanged name.
  - A rename or split is a key mapping: report it (§8).
- **Arguments.** Keep every `%1$s` and its position number; reorder freely. Escape apostrophes (`\'`) and quotes.
- **Plurals.** `<plurals>` must cover each locale's quantities, as `StringResourcesTest.pluralsCoverEveryQuantity` checks.
- **Arabic.** `arabicReadsRightToLeft` requires three things:
  - a string starts with an Arabic word (arguments and isolated runs don't count);
  - there is no "→";
  - no bare figure appears outside an isolate.

  The code isolates the names and amounts it passes in.
- **Never copy English as a translation.**

### 4.3 Desktop (`desktop/src/i18n/*.ts`)

- **`t(key, values)`:** the catalog key is the English itself, with `{placeholders}` kept by name.
- **`tn(count, one, other, values)`:** the catalog key is the English **other** form, and the value is an object of the locale's CLDR forms (`{ one: "…", other: "…" }`; Arabic `zero` through `other`). `{count}` is the count unless `values` gives it.
- **`tc(context, key)`:** for the same English with another meaning. Its catalog key is `"key (context)"`, for example `"Set aside (amount)"`. `tnc` is `tn` with a context.
- **`msg` and `msgc`:** mark strings that `t` translates later, so their keys are ordinary catalog keys.
- **Arabic:** `t` isolates every placeholder value itself. Add no isolation marks.
- **`list()`:** joins items with "، " in Arabic and "、" in ja, zh-Hant and zh-Hans.
- **The catalog's keys must equal the source keys.** `catalog.test.ts` fails on a missing key, an unused key, or the wrong kind: a string where the code counts, or forms where it doesn't.

### 4.4 Rust (`crates/urbudget-core/src/i18n/*.rs`)

- **Keys are the exact English text.** Messages come from `t!("…", name = value)` and `tr("…")`. Each language file has two arrays of `(English, translation)` pairs: `SERVER` and `MESSAGES`.
- **Placeholders** (`{name}`) must match the English.
- **Arabic:** `fill` isolates placeholder values itself. Add no marks.
- **Error-code prefixes stay exactly as they are.** A prefix matching `^[A-Z_]{3,}: ` (for example `STALE_PREVIEW: `, `CONFIRM_REDUCED_DETAIL: `) is part of the message. The clients strip it before display.
- **Developer-facing messages** (marked in the inventory's meaning column) are still keyed. Translate them plainly.
- **"Reimbursed", "{amount} reimbursed" and "Reimbursement" are matched, never shown** (Search, `search/matcher.rs`). The register's search finds money paid back by these words in the app's language. Translate each **exactly as that language's apps already translate the row label it names**, character for character, so the word a person reads on a row is the word that finds it: desktop `"Reimbursed"`, `"{amount} reimbursed"`, `"Reimbursement"`; iPhone `Reimbursed`, `%@ reimbursed`, `Reimbursement`; Android `reimburse_chip_full`, `reimburse_chip_partial`, `reimburse_chip_deposit`. Copy, don't write new translations. zh-Hans first needs a decision (§6.10.1).

### 4.5 Arabic formatting is done in code now: add no marks of your own

The visual review fixed these in code. Translations must not add their own right-to-left marks, list separators, no-break spaces or word joiners. Doubled marks show up as stray spacing or reversed text.

| Fix | What the code does | Your translation |
| --- | --- | --- |
| A6-F1 subcategory paths | Desktop `subcategoryPath` (`desktop/src/categories.ts`) and iOS `subcategoryPath` (`ios/UrBudget/Core/SubcategoryPath.swift`) start a path with U+200F when the language is right to left. Each name is isolated. Android was already correct | Translate the path templates (`{category} › {subcategory}`, `%@ › %@`, `subcategory_path`) with no mark before or between the names |
| A6-F14 lists | Desktop `list()`, iOS `AppLanguage.list` (`ListFormatStyle`, with each name isolated in Arabic) and Android `Words.list` (ICU `ListFormatter` on Android 13 and later, `list_separator` before that) join the names | A string that receives a list (`{what}`, `%@`, `%1$s`) takes it whole. Add no separator or "and" around it. `list_separator` is itself a translation (Arabic "، ") |
| A6-F15 amounts | A no-break space (U+00A0) joins an amount to its code or symbol: everywhere on iOS (`CurrencyText`) and Android (`Money`), and in Quick assign's column on desktop | Amounts arrive whole. Don't join or split them |
| A6-F59 minus signs | iOS puts a word joiner (U+2060) after a minus that comes before a symbol | Nothing to do |

### 4.6 Changing English

- On desktop, Rust and iOS the key **is** the English. A changed English string is a new key:
  - change it at every call site, in tests that read it, and in all 14 catalogs (English and 13 locales);
  - record the mapping, old to new.
- On Android, change the value under the same name and update all 13 translations in the same edit.
- Keep the same wording for the same thing on all three apps unless a platform term differs ("this computer", "this device", "this phone").
- One catalog editor works at a time. Don't run two scripts on the same `.xcstrings` concurrently.

### 4.7 Search's phrase catalogs (`crates/urbudget-core/src/search/catalog/<lang>.json`)

These hold the words people **type** to reach a destination or ask a question, one file per language. `en.json` is complete (status `complete`); the 13 others have the same structure, empty, with status `pending`, and until one is filled, requests in that language use the English phrases. The [Search engine inventory](../2026-12-17-search-review/inventory/engine.md) explains each part.

- **Write each language's own phrases.** Don't translate word for word, and don't copy English into another language's file. Phrases are matched, never shown.
- **Folding.** Everything is folded before matching: lowercase, accents and Arabic marks removed, punctuation dropped, Chinese, Japanese and Korean split into characters, Arabic-Indic digits mapped to Western ones. Write ordinary spelling, with Western digits.
- **Slots.** Keep `{subject}`, `{period}`, `{any}`, `{month}` and `{year}` exactly, in the order the language needs. `{subject}` is a category, payee, account, loan, holding or Learn term; `{period}` a phrase from `periods` or a month; `{any}` ignored text.
- **Parts.** `destinations.<key>` (aliases for a page, setting, action or attention group; the person sees the client's own title, not these); `intents.<intent>.patterns` (the questions); `intents.<intent>.examples.positive` and `.ambiguous` (test sentences); `periods.<rule>` (fixed rule names), `periodPrefixes`, `months` and `monthsShort` (exactly 12 each, January first; a language without short names repeats the long ones), `monthTemplates` (`{month} {year}`; Chinese, Japanese and Korean use their own order, `{year}年{month}`); `fillers`, `slots.loan`, `slots.card`, `cues.learn`, `cues.open`.
- **Don't collide.** An alias that matches two destinations makes them tie; a pattern must not also fit another intent's question; a filler must not be a meaningful word in names.
- **Test sentences keep the fixture's names in English** in every language (the budget in `search/tests.rs`): Groceries, Fuel, Maple Market, Visa, Rent, Insurance, Mortgage, Checking, Brokerage, AAPL, VTI. They are the person's data, not app text; only the words around them change. English also has deliberately unanswerable sentences ("How do I xyzzy?") among its ambiguous examples: write the language's own.
- **Keep the product's terms.** Each language's words for Available, Unassigned and Assigned as the glossaries give them. UrBudget, SimpleFIN, YNAB and IBKR stay as they are.
- **Set `status` to `complete`** when every intent has patterns and both kinds of example, `periods` is filled and `months` has 12. From then on `search::tests::every_english_positive_example_is_recognized_and_every_ambiguous_one_gives_no_single_answer` asks that language's examples on the test fixture, and `search::intents::tests::every_locale_has_phrases_for_every_intent` checks the language. Leave `version` as it is, and replace `about`'s "Pending…" note with `en.json`'s `about`.
- These are plain JSON files: two-space indentation, UTF-8, no escaping of non-ASCII.

### 4.8 Search's registry titles: no translation

`registry.rs` gives each destination an English title (the last argument of `spec(…)`). It is a fallback for tests and for a client that sends no title of its own. Desktop, iPhone and Android send their own localized title for every destination they open, so leave `registry.rs` alone.

## 5. The material

### 5.1 The consolidated inventory

- [inventory/consolidated.md](inventory/consolidated.md) is the full list. Its machine-readable form is [consolidated.json](inventory/consolidated.json).
- The generator is [consolidate.mjs](inventory/consolidate.mjs). It reads git at the baseline and the head and extracts English from the five surfaces (rust, help, desktop, android, ios). It matches each string to the implementation owners' inventories (the other `inventory/*.md` files) and the lead's notes ([consolidate-notes.json](inventory/consolidate-notes.json)).
- To regenerate at the candidate, from the repository root:

  ```sh
  node docs/plans/2026-12-17-implementation/inventory/consolidate.mjs --base 6353eee2 --head c6ac37ec \
    --inventories docs/plans/2026-12-17-implementation/inventory,docs/plans/2026-12-17-search-review/inventory
  ```

- At `c6ac37ec` it lists 2,248 rows: rust 85, help 133, desktop 669, android 649, ios 712. These include the removed and unused rows. The Search inventories in `docs/plans/2026-12-17-search-review/inventory/` are read with December's, so one list covers the whole release.

Each platform's table has one row per string. The columns are:

- **Brief and surface;**
- **source path and key**, with every call site;
- **action and English:** add, change or reword, with the old English for a change;
- **meaning and interaction**, with its source in brackets;
- **substitutions and variants:** placeholders and plural forms;
- **constraints:** length, tone, where it sits.

**lead-added** marks a string no owner inventory listed; the lead wrote its meaning. **TODO-meaning** would mark a string with no meaning yet. There are none.

### 5.2 The buckets

The reconciliation at the top of `consolidated.md` sorts what needs a second look. Every item in (b) to (f) carries a lead verdict.

| Bucket | At `c6ac37ec` | What it holds and what to do |
| --- | --- | --- |
| (a) In the diff, in no owner inventory | 133 | Strings the lead documented: desktop 48, Android 38, iOS 47. Translate them like any other row; 124 of them arrived translated |
| (b) Inventory rows with no diff entry | 138 | Inventory rows naming text that is no longer there, unchanged, or reused. Nothing to translate; read the verdict when a row seems missing |
| (c) English changed under an unchanged key, or reworded | 21 | Existing translations that no longer match their English. See §7.4 |
| (d) Removed, or no longer used | 65 | Keys to remove, or already removed. See §7.1 |
| (e) The same English with different meanings | 86, plus a reuse check of 602 keys | Where one English string means two things, or an old translation now shows somewhere new. See §7.5 |
| (f) Placeholder or plural differences between platforms | 22 | The same phrase with different arguments on two platforms, or the same words with different meanings. All are intended. See §7.6 |

"English decisions needing context", at the end of `consolidated.md`, lists every open English question with its call site. §6 below explains the ones that need the most background.

### 5.3 The checks

Run from the repository root, except Gradle. All four must pass at the end, and none may be weakened.

| Check | Command | At `c6ac37ec` |
| --- | --- | --- |
| Rust | `cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core i18n::tests search::intents` | i18n: 6 passed, 1 failed: `every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`. Its message lists 280 lines for Arabic, one for each call site; they are 216 distinct keys. No unused entries. Search: `search::intents::tests::every_locale_has_phrases_for_every_intent` fails, listing 19 intents for each of the 13 languages (247 lines, §4.7) |
| Desktop | `npm --prefix desktop run test:ui -- src/i18n` | 3 files, 53 tests: 26 failed, 27 passed. All 26 are in `src/i18n/catalog.test.ts`, two for each language (details below the table) |
| Android | From `android/`: `./gradlew --no-daemon :app:testDebugUnitTest --tests app.urbudget.nativeapp.StringResourcesTest` (Windows: `.\gradlew.bat …`) | 6 tests, 1 failed: `everyStringIsTranslated`, 589 names missing in `values-ar` (the test stops at the first locale; the inventory finds the same 589 in each). The other five pass: `noTranslationIsEmpty`, `arabicReadsRightToLeft`, `argumentsAreNumberedTextSoTranslationsCanReorderThem`, `argumentsAreKept`, `pluralsCoverEveryQuantity` |
| iOS | `node ios/scripts/check-translations.mjs` | Exit 1: "3 catalogs, 3557 strings (126 with plural forms) across 13 languages: 8398 problems". That is 8,216 "missing" (632 keys × 13) and 182 "English varies by count … needs plural forms" (12 keys; one of them counts three arguments). It prints the first 60 problems and at most 20 for each key |

The 26 desktop failures are, for each of the 13 languages:

- **"translates every string the code uses and has nothing unused":** 617 keys missing (736 lines, one for each call site). The 3 unused entries are reported once the missing ones are fixed.
- **"has plural forms exactly where the code counts":** 2 keys.

Every key each check reports is a row in the inventory ("Against the test suites' missing-translation lists" in `consolidated.md`: not covered, none).

The same counts also came from narrower commands:

- Rust: `cd crates && CARGO_INCREMENTAL=0 cargo test --locked -p urbudget-core i18n::tests`.
- Desktop: `cd desktop && npx vitest run src/i18n/catalog.test.ts` (41 tests: 26 failed, 15 passed).

The Android counts above came from the lead's Mac with:

```sh
JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=$HOME/Library/Android/sdk \
  NDK_HOME=$HOME/Library/Android/sdk/ndk/30.0.16248370 CARGO_INCREMENTAL=0 \
  ./gradlew :app:testDebugUnitTest --tests app.urbudget.nativeapp.StringResourcesTest \
  --offline -PandroidAbis=arm64-v8a
```

Also run Android lint (`:app:lintDebug`). At the candidate its only errors are the 589 `MissingTranslation`; afterwards there must be none, and no new `MissingTranslation`, `StringFormatInvalid` or `PluralsCandidate` errors. The lead reruns builds, `ios/scripts/check-catalog-coverage.mjs` after an iOS build, and the behavior tests (see the [post-localization checklist](post-localization-checklist.md)).

## 6. English decisions needing context

Answer each one in your report: keep, or change (with old and new English and the key mapping). The full list, with call sites, is the last section of [consolidated.md](inventory/consolidated.md#english-decisions-needing-context).

### 6.1 Unassigned, never Ready to Assign (A6-F11)

"Unassigned" is the app's name for money not yet given a job. It is the budget card's figure, and the target of "Move its history into: Unassigned". YNAB calls that figure "Ready to Assign". UrBudget uses YNAB's name only where it means YNAB's own figure: the YNAB import's comparisons (`YnabScreenAudit.tsx`; iPhone `YnabImportView.swift:28-29`) and the guide's "Ready to Assign is Unassigned here".

A6-F11 changed the first row of Delete category's before-and-after table from "Ready to Assign" to "Unassigned" on every client. That row now reuses the existing `Unassigned` keys (Android `category_unassigned`).

- Translate "Unassigned" with the glossary's term:
  - [Tier 1 and Tier 2 rows](../../LOCALIZATION-GLOSSARY.md#core-financial-glossary);
  - Arabic غير المخصَّص.
- Never use the "Ready to Assign" term for it.
- Strings from before the baseline still say "Ready to Assign" in the sync conflict views:
  - desktop `SyncConflicts.tsx:130`, `:184`;
  - Android `conflict_ready_to_assign`, `conflict_ready_change`;
  - iPhone `AccountSyncView.swift:950`, `:974`;
  - the engine's labels in `sync_merge.rs` and `import_sync.rs`.

  They are outside this range: leave them, and say in your report whether they should follow A6-F11.

### 6.2 A loan's "Owed" and its note (A6-F8)

A loan's Owed figure is shown in several places:

- the header;
- the details;
- Compare debts;
- Pay;
- the category sheet's "Still owed";
- "Owed on the loan".

Owed is the register balance plus the interest and fees the app estimated for installments already paid that have no saved charge yet. One figure now shows everywhere. Under it, when it applies, the app shows the note "Includes {amount} of estimated interest and fees." (desktop `owedIncludesText`, Android `loan_owed_includes`, iOS `Includes %@ of estimated interest and fees.`).

- **"Includes" means already part of Owed.** The wording must not suggest the amount is owed on top.
- **"Estimated"** means the app calculated it and the lender hasn't confirmed it, and it isn't saved in the register. It does not mean a rough guess. Example: "Includes $39.53 of estimated interest and fees."
- **"Interest and fees added: {amount}"** (Android `payoff_charges_added`) is a line in Pay's "Where this payment goes", just above "Owed after". It is what is saved with this payment. Owed after = Owed on the loan − the payment + this amount.
- **"Paid this month"** (Android `target_loan_paid`) is the part of this month's loan plan already paid. It names a part of the plan, not a transaction.
- **"On top of this month's plan"** (Android `target_loan_unpaid_earlier_detail`) sits under "Unpaid from earlier months". Earlier months' unpaid installments are needed in addition. It must not suggest the plan's own amount went up.

The source is [visual-fixes-loans.md](inventory/visual-fixes-loans.md). The glossaries have no "owed" or "estimated" outside Arabic (owed: المتبقي).

### 6.3 Reimbursed and Reimbursement, against Refund

- **A reimbursement** is money that came back for an expense the person paid: a friend's share of a dinner, a work trip paid back. It is recorded as a deposit that the app puts in the expense's categories.
  - The deposit's chip says "Reimbursement".
  - The expense's chip says "Reimbursed" or "{amount} reimbursed".
  - The sheet uses "Reimburse", "Reimbursed in full", "{amount} left to reimburse after this" and "Reimbursement for %@".
  - The chips sit side by side with category chips in a register row and must stay short (A6-F19).
- **A refund** is a merchant returning money for a purchase. The bank import pairs it with purchases: "Possible refund · {count} purchases from {payee} match", "Refund of {payee} · {amount} on {date}".

Both can appear in the same register and import review. The glossaries give one noun for both in:

- French: remboursement;
- Italian: rimborso;
- Japanese: 返金 for the reimbursement noun and the refund;
- Arabic: استرداد and عملية استرداد.

Decide whether those languages need two words. If they do, choose them, apply them everywhere, and update the glossary.

### 6.4 The shopping run and the widgets' privacy wording (P-shopping-run)

The owner decided on 17 December 2026 that the shopping run follows the widgets' privacy settings, not the in-app Hide amounts. The shopping run is the iPhone's Live Activity (Lock Screen, Dynamic Island and StandBy) and Android's ongoing notification. This range added no strings for it ([shopping-run-privacy.md](inventory/shopping-run-privacy.md)).

The Settings › Widgets descriptions name only widgets:

- **iPhone** (`Widgets/WidgetSettingsView.swift:53-54`):
  - "Hide amounts while locked": "On the Lock Screen and in StandBy, until you unlock your device";
  - "Show colours without amounts": "Widgets show how each category is doing, with no figures".
- **Android** (`widget_set_no_amounts_detail`, `ui/WidgetSettings.kt`): "Widgets say how categories are doing without showing any figures". Android has only the second switch. Its lock screen follows the phone's own setting for sensitive notifications.

Decide whether the descriptions should also name the shopping run. These keys are translated. If the English changes, update all 13 locales in the same edit and record the mapping.

### 6.5 "this device" on iPad, "this phone" on iPhone (A6-F56)

On an iPad, the iPhone app now says "this device" with two new keys:

- "Weekly on %@ at %@, on this device." (the Learn check-in reminder);
- "What stays on this device and what sync, bank links and the assistant share" (Settings, Privacy).

On an iPhone it keeps "this phone":

- "Weekly on %@ at %@, on this phone.", reworded in this range and untranslated;
- the translated privacy line.

Translate each in its own sense. "Device" is the generic word, the one already used in "until you unlock your device".

Android has one string for phones, tablets and folds. It says "this phone" in December's `guide_reminder_when` ("Weekly on %1$s at %2$s, on this phone.") and in older strings such as `settings_privacy_detail`. Say in your report whether Android should say "this device". Any change there is new English with its mapping. The desktop says "this computer".

### 6.6 Whole sentences that replaced fragments

[l10n-fixes.md](inventory/l10n-fixes.md) §1: the loan's messages used to place a lower-case part name into nine sentences: `interest`, `fees`, `escrow`, `other charges`, `installment`. Each is now a whole sentence per part. For example:

- "Waived: {amount} of fees for the installment due {date}.";
- "Restored the escrow for {date}.";
- "Waive the other charges ({amount})".

Translate each sentence whole, with the agreement your language needs. Never rebuild a fragment. The fragment keys were removed (bucket (d)).

Fragment patterns that remain, for you to judge:

- Desktop `statementChargeText` (`BankImport.tsx:189-190`) joins two keys with " · ": "{of} · replaces the estimate of {amount}". iPhone has one key: "The lender's charge for the installment due %@ · replaces the estimate of %@".
- "It has {what}." (desktop `CategoryReplacement.tsx:141`, and the iPhone) is filled with a list of counted noun phrases plus "its assigned money". Translate the phrases so they work as list items after "It has".
- The phones' target lines put the amount before a phrase in code: "more needed, overdue since %@" (iPhone), `target_more_needed_past_due` "more needed, past due since %1$s" (Android). Translate the phrase so it reads after an amount, in lower case.

Also in [l10n-fixes.md](inventory/l10n-fixes.md):

- **§2:** counts that now vary on every platform.
- **§3:** keys split by meaning:
  - desktop `tc("amount", "Set aside")`, catalog key "Set aside (amount)": money already set aside, not the target kind's action;
  - iOS `payoff.time`: a duration. `Time` is now only the reminder's time of day;
  - iOS `reminder.day`: the reminder's weekday. `Day` is a chart's calendar day;
  - iOS "From Net worth".
- **The whole-installment toasts:** "Waived: {amount} of the installment due {date}." and "Restored the installment due {date}." Gemini may make the toasts name the installment the same way.

### 6.7 The YNAB line

"Subcategories aren't kept: YNAB has none." is new on all three platforms, under "Replace this budget" in the YNAB import:

- desktop `YnabImport.tsx:539`;
- iPhone `YnabImportView.swift:205`, `:342`;
- Android `ynab_replace_subcategories`.

YNAB has no subcategories, so replacing a budget from a YNAB export drops them. The backup made before the replacement keeps them.

The lesson says it another way: "YNAB has no subcategories. Merging with YNAB keeps yours where the category is unchanged; replacing the budget starts from YNAB's version, without them, and keeps the budget before in a backup" (`crates/urbudget-core/src/guide/content.rs:919`). Make the screens and the lesson agree in meaning. "YNAB" is never translated.

### 6.8 Other English decisions from the visual fixes

- **A late installment is worded four ways:**
  - the budget row's "{amount} more needed, past due since {date}" (desktop) and `target_more_needed_past_due` (Android);
  - the iPhone's "more needed, overdue since %@" (A6-F12);
  - the planner's "Late since {date}: …" (A6-F44);
  - the next installment's "Late: {amount} was due {date}.";
  - the widgets' "Overdue · %@".

  Choose one word for the state, or confirm each fits its place.
- **Compare debts' opening line (A6-F36)** has two wordings:
  - desktop: "The minimums together, {amount} a month. When a debt is paid off, its payment moves to the next; enter more to pay them off sooner.";
  - iPhone and Android: "Compared at the minimums together, %@ a month. Enter more to see what paying extra does.".
- **The account-change question's new line (A6-F13):** "{count} loan payoff plans use this account." on desktop and iPhone, but "%1$s payoff plans use this account." on Android.
- **The loan header's "Next:" line (A6-F41):**
  - desktop: "{amount} planned this month: {funded} set aside · {remaining} still needed";
  - Android `payoff_funding_of`: "%1$s of %2$s set aside · %3$s still needed";
  - iPhone: still "%@ set aside · %@ still needed".
- **The hide-amounts help.** No platform promises an eye beside every hidden amount any more. The desktop's was reworded in A6-F27; the lead reworded the phones' to match at `05376cf9` (iPhone's "Shows ••• in place of amounts on this device… An amount you can edit shows once you tap it, and a review before a change, such as Quick assign's, has an eye that shows its amounts until it closes. …", Android `settings_hide_amounts_help`). That is what the apps do: ordinary masked amounts (budget rows, the register) have no eye; amount fields show on a tap; reviews and sheets (Quick assign, the edit review, the category sheet, the assistant, the YNAB import) have an eye whose reveal ends when they close. Keep that meaning; the old sentence is unused (§7.1).
- **`{day}` in "Your plan: {amount} a month, due on the {day} from {date}." (A6-F42)** is an English ordinal ("5th") only in English. In every other language it is the bare number ("5"): write the day of the month around a plain number.

### 6.8a Subcategory rows on the budget (D-subcategory-rows, owner's choice of 18 Dec)

A category's subcategories now show as rows under it on Budget, on all three apps. Each row shows only what it spent this month ("Spent $157.00"), muted, with no pill, meter or status. A closed category shows its count after its name ("Groceries · 4"). The strings are in the inventory under subcategory-rows-desktop, subcategory-rows-ios and Android's `subcategory_row_*` and `subcategory_add*`.

- **"Spent {amount}"** is a figure label, not a sentence: keep it as short as the amount column allows. It can be negative when refunds were more than spending.
- **The words for adding one differ between apps,** and the screenshots show both. On Android the category's long-press item is "Add subcategory" (`subcategory_add`, no ellipsis) and its sheet is titled "New subcategory" (`subcategory_new`). On iPhone and iPad the menu item is "Add subcategory…" and the sheet is titled "Add subcategory". Decide whether they should match, and say which. Each platform's convention for an ellipsis on a menu item that opens a sheet applies (iOS uses one, Material doesn't). The assistant's guide (`crates/urbudget-services/src/assistant/guide.md`) quotes each app's label in bold and a test keeps them in step, so change the guide with the label.

### 6.9 Arabic list and amount formatting

Arabic lists, paths and amounts are now formatted in code (A6-F1's RLM, A6-F14's list formatters, A6-F15's no-break space; §4.5). Translations must not add their own marks.

### 6.10 Search UrBudget (Request 57)

#### 6.10.1 Money back in zh-Hans: 已报销 or 已归还

The owner brought "Reimbursed" and "Reimbursement" back to the register search on every platform. The engine matches the words the rows show, in the app's language (§4.4). In Simplified Chinese the apps disagree today:

- desktop writes "Reimbursed" and "{amount} reimbursed" with **已报销**;
- iPhone and Android write them with **已归还**.

"Reimbursement" (money received for an expense) is 报销 on all three already.

The engine can hold only one. Choose one wording, apply it to all three apps' row labels (desktop `zh-Hans.ts`; iPhone `Localizable.xcstrings`; Android `values-b+zh+Hans`'s `reimburse_chip_full` and `reimburse_chip_partial`), and then give the engine's three keys in `chinese_hans.rs` exactly those words. 已报销 suggests an expense claim paid by an employer; 已归还 money handed back. UrBudget's Reimburse covers both (a friend's share of a dinner, a work trip), so pick the one that reads right for both, and say which in your report. Every other language already agrees across the apps: copy the existing words.

#### 6.10.2 The phrase catalog is matched, not shown

Its English is lowercase, without punctuation, and full of near-synonyms on purpose ("move money", "move funds", "transfer between categories"). Review it for what people would type, not for style. Questions are casual: no politeness formulas. A month name with no year means the latest such month up to now; "next week" means today through 7 days from today, as the bill warnings count, not the next calendar week.

#### 6.10.3 iPhone "Search": the noun has its own key

Search's temporary list in the register's title ("Search · 12 transactions", `ios/UrBudget/Screens/Transactions/TransactionsList.swift`) uses its own key, `search.register.view`, English "Search", with a comment saying it's a noun. Translate it as a noun. The old `Search` key, translated for a search button (a verb in some languages, de "Suchen"), is no longer used by the code: remove it (§7.1).

#### 6.10.4 "Search UrBudget" is the feature's name

It names the launcher on every app, the lesson, and the assistant's guide. Translate it once per language as an imperative or a noun phrase, whichever the platform's own search fields use, and keep it identical on all three apps and in the lesson. "Search all of UrBudget" and "Search Learn" are its two scoped forms.

#### 6.10.5 Words the help quotes

The Learn lesson and the assistant's guide name controls by their visible words: Search UrBudget, Hide amounts, the scope tabs. After translating a label, check the lesson's sentence that names it (`content.rs`, `search_lesson`) uses the same words.

#### 6.10.6 Scope tabs and group headings share words with pages

All, Transactions, Budget, Go to and Learn are search's scope tabs; Payees, Categories, Accounts, Loans, Holdings, Saved views and Needs attention are its group headings. Most reuse the page's own word (bucket (e)). Where a language needs a different form for a tab that narrows a search, give the tab its own key rather than changing the page's.

### 6.11 Target changes from a later month (Request 59)

A category's target can now change from a later month without touching earlier months: rent is 1,500.00 a month until December and 1,650.00 from January. The design is [target-changes.md](target-changes.md); the strings are in the inventories `target-changes-{engine,desktop,ios,android}.md`.

- **"From {month}" here means "starting in".** The editor shows "From January 2027" above the fields when the target being edited is a change, and each line of Changes ahead starts the same way. It is not the "From {month}" of money carried from a month, nor the "From" of a transfer's account or a date range's start. Each platform keeps it under its own key for that reason: desktop `tc("target change", "From {month}")` and `tc("target change", "From")`; Android `target_change_from` and `target_change_from_label`; iOS `target.change.from` ("From %@") and `target.change.fromLabel` ("From"). The iOS pair replaced the shared "From %@" (a date filter's start) and "From" (a payment's source account) on 19 Dec, whose translations didn't fit. Translate it as the month a change takes effect.
- **Changes ahead lines differ by platform on purpose.** Desktop writes one line, "From {month}: {target}", where `{target}` is a short summary from the family "{amount} each month", "{amount} every {count} months", "{amount} by {date}", "A balance of {amount}", "Refill up to {target}" and so on. iPhone and Android show the month, the amount and the target's kind in separate places. Bucket (f) lists the argument differences; all are intended.
- **"Change from a later month…" and "Change from a later month".** The first is the button (it opens a form, hence the ellipsis); the second is that form's title on iPhone. "Remove this change" removes one change; "Remove target" removes the whole target with its changes, and its confirmation says how many changes go with it.
- **The engine's refusals** are shown as they are: "A change can only start after this month.", "A change can only start after the month its target starts.", "This category has no target to change from a later month." and "A loan's plan sets this target, so it can't change from a later month."
- **An older UrBudget** keeps the changes but shows the earlier target in later months. The target form's help tour says so in its new last stop (`changes`, engine guide): keep that sentence plain; it's the only place people learn it.

## 7. Known gaps

### 7.1 R-unused-keys: keys no longer used, by platform

Before removing any key, check it with `git grep` at the candidate, and list each removal in your key mappings.

**Desktop.** These 3 catalog entries are no longer used, in all 13 locales. `catalog.test.ts` fails on them once the missing keys are translated, so remove them from every locale:

- "Budget accounts". Only the engine's own `tr("Budget accounts")` remains, in the Rust catalogs.
- "Only a sandbox: nothing here changes your budget or the loan's details. …", reworded to "A what-if: nothing here changes your budget until you save it as your plan. …".
- "To pay it off by {month}, pay {amount} a month: {more} more than now, tried below as the extra.", reworded to "… more than now.".

**Android, translated and unused.** Remove these from every `values*/strings.xml`. The test doesn't fail on them.

- `account_exists`;
- `category_delete_confirm_required`;
- `guide_reminder_detail`;
- `loan_pay_by_needed`;
- `loan_planner_note`;
- `widget_all_clear_detail`;
- `inspect_details`, added translated in this range and never used;
- `schedules_active_paused`, `guide_tasks_done`, `bank_requests_used` and `bank_downloaded_detail`, each replaced by its `_count` plurals.

**Android, English only and unused:** none left. The lead removed `target_open_planner_for` (A6-F39), `category_delete_ready_to_assign` (A6-F11), `payoff_loan_details_payoff` (A6-F72) and `payoff_funding` at `05376cf9`; `PrivacySweepTest` reads `payoff_funding_of`, the string the app uses.

**Android, translated and unused since `05376cf9`:** `settings_hide_amounts_detail`, replaced by `settings_hide_amounts_help` (§6.8). Remove it from every `values*/strings.xml`.

**iOS, translated and unused.** `check-translations.mjs` passes these. Remove each from `Localizable.xcstrings`:

- "%@ months of spending";
- "No assets.";
- "Nothing owed.";
- "Payoff planner";
- "Search", replaced by `search.register.view` (§6.10.3);
- "What to do";
- "Unsaved changes. The planner below already tries them; Save keeps them.";
- "What you owe";
- "What you own";
- "reports.section.statement";
- "Sundays at 6 pm, on this phone.";
- "Enter what you owe, with or without a minus sign.";
- "Nothing overspent, and this week's bills have what they need.";
- "A scheduled bill due this week whose category doesn't have enough yet";
- "Account balance", "Cost unavailable" and "View rows", added translated in this range and never used;
- "Shows ••• in place of amounts on this device, for sharing your screen or using the app in public. Use the eye beside a hidden amount to see it for a moment. …", replaced at `05376cf9` (§6.8).

**iOS, English only and unused:** none left. The lead removed "Add as the scheduled %@ due %@", "Add as the scheduled transaction due %@" (A6-F26) and "The %@ transfer on the %@" (A6-F43) at `05376cf9`.

**Rust:** none.

### 7.2 R-plural-many

Android's new `report_cash_covers` has `one` and `other` but no `many` in es, fr, it and pt-BR. CLDR gives those languages `many`, used for large round numbers. `pluralsCoverEveryQuantity` doesn't require it, but lint warns. Add `many` there. 175 older plurals lack it too: list them as a gap rather than fixing them in this release, unless it is quick.

### 7.3 The iPhone's "Pay"

The iOS key "Pay" is translated as salary in 12 of 13 languages: de "Gehalt", es "Sueldo", fr "Paie", it "Stipendio", ja "給料", ko "급여", pl "Wypłata", pt-BR "Salário", ru "Зарплата", tr "Maaş", zh-Hans "薪资", zh-Hant "薪資". Only Arabic says paying (سداد).

Every use is the verb:

- the card payment button (`CardPaymentSheet.swift:174`);
- the loan planner's Pay button (`LoanPlannerView.swift:1217`);
- the picker for how much to pay (`LoanPayoffViews.swift:683`).

Correct the 12 translations to the verb, in each language's style for a button. The key stays.

### 7.4 Stale translations under changed English (bucket (c))

- **iOS, 12 keys whose English gained plural forms while their 13 translations kept one form.** `check-translations.mjs` reports each (the 182 problems). Give them their forms:
  - "%lld already imported";
  - "%lld budget, %lld credit, %lld tracking" (three counted arguments);
  - "%lld of %lld requests used today";
  - "%lld renamed by your payee rules";
  - "%lld selected";
  - "%lld · %lld paused";
  - "Checked %lld category months against YNAB's plan: every amount matches.";
  - "Enter all %lld due";
  - "Entered the %lld schedules that were due.";
  - "Through %@ · %lld of %lld requests today";
  - "Only the first 200 of %lld selected transactions are attached.";
  - "%lld of %lld tasks done".
- **"Categorize these 200 of the %lld new transactions in %@."** is the 13th (c) row on iOS. Its translations already had plural forms at the baseline; only the English gained its own entry. It passes the check. Confirm the words.
- **Desktop, 2 keys whose 13 catalogs hold a string where the code now counts.** Convert each to a plural object under the same key:
  - "{done} of {total} tasks done" (`GuideLearn.tsx:232`);
  - "Only the first 200 of {n} selected transactions are attached." (`Assistant.tsx:1728`).
- **Reworded keys, missing in all 13.** Translate them new:
  - desktop: "To pay it off by {month}, pay {amount} a month: {more} more than now." and "A what-if: …";
  - iOS: "A scheduled bill due in the next %lld days whose category doesn't have enough yet", "Nothing overspent, and bills due in the next %lld days have what they need.", "Unsaved changes. The plan and the planner below use the saved details until you save." and "Weekly on %@ at %@, on this phone.".
- **Android `report_surplus_help`:** changed, and all 13 updated in this range. Check the words.
- **Android `payoff_review_next_installment`, `payoff_review_late_extra`, `payoff_keep_next` and `payoff_kept_next`:** their English changed in place, but they were added after the baseline and are untranslated, not stale.

### 7.5 Bucket (e) verdicts

All 86 have a lead verdict in `consolidated.md`. These ask for different translations under the same English:

- **Android `target_kind_set_aside`, `widget_funded` and `payoff_set_aside`:** a kind of target (an action), a status, and the label of an amount already set aside.
- **Android `filter_none`, `widget_key_none` and `review_none`:** different subjects, so languages with gender may need different forms.
- **Android `assistant_share` and `privacy_share`:** the verb. `holdings_share_label`: the noun, a holding's portion.
- **Android `widget_automatic` and `forecast_treatment_automatic_plain`:** the same word qualifying different nouns.
- **Android `widget_shopping_end` and `report_end`:** the verb on a notification button, and the noun (the value at the end).
- **Android `guide_reminder_time` and `payoff_time`; iOS `Time` and `payoff.time`:** a time of day, and a duration.
- **Desktop "Set aside" and "Set aside (amount)":** see §6.6.
- **Android "From" and "From %1$s":** `target_change_from_label` and `target_change_from` are the month a target change starts in (§6.11); `date_from` and `date_range_from` a range's start; `reimburse_from`, `sms_from` and `widget_from_account` a source.
- **Android `bank_needs_attention` and `search_group_attention`:** a bank connection that needs a look, and Search's group of things in the budget that need attention.
- **The reuse check:** 602 old keys now also show in a new place. Two didn't fit and were given their own keys: iOS "From Net worth" (a report a page was opened from) and the target change's "From" and "From %@" (§6.11). One still doesn't fit: iOS "Pay" (§7.3).

Every other (e) item has one meaning: keep one translation. The visual fixes added these:

- **"Subcategory unavailable":** now also a disabled option's text, so it must work as a short label.
- **"Rule subcategory":** now only a screen-reader name.
- **"Subcategory":** now also the rule editor's visible label.

### 7.6 Bucket (f) mismatches

All 22 are intended. Keep the arguments as they are on each platform:

- **"more needed past due since" and "needed past due since":** the phones put the amount before the phrase; the desktop's line carries `{amount}` itself.
- **"each month for all of them", "of which interest and fees" and "charge amount":** Android adds the currency code in brackets ("(USD)").
- **"confirm and record":** the desktop button carries the amount; the phones show it above.
- **"due date":** Android's `conflict_due_date` is a "label: value" line.
- **"planned loan payment":** Android puts the amount before it.
- **"enter all due":** the Android button has no count; the iPhone's does (§7.4).
- **"overspent":** desktop's `{amount}` is money ("40.00 overspent"); iOS's `%lld` counts categories ("2 overspent", plural). Translate each for its own.
- **Search's attention groups** ("Overdue bills", "Bills to fund", "Forecast gaps", "Imports to review", "Saved views to repair", "Underfunded categories"): a group's title has no count where the count sits beside it (desktop, and iOS for some); the phones' counted forms put the count in the sentence, plural.
- **"did you mean":** desktop shows "Did you mean" before the choices; Android puts the suggestion in the sentence ("Did you mean "maple"?").
- **"some bills couldn't be checked":** iOS names the period inside ("Some bills in the next 7 days couldn't be checked"); desktop's sentence has none.
- **"every … weeks", "each week", "every … years", "each year":** desktop's target summary carries the amount ("{amount} every {count} weeks"); the phones' cadence labels don't.

### 7.7 TODO-meaning

None. Every row in the inventory has a meaning: from an owner's inventory, or the lead's for the 133 in bucket (a).

### 7.8 Glossary gaps

- **Search's terms** are in neither glossary: Search UrBudget; the scope tabs (All, Go to); Related; Did you mean; Matched memo; Show amounts in this answer; the attention groups (Overdue bills, Underfunded categories, Bills to fund, Forecast gaps, Imports to review, Saved views to repair); "needs attention" (Arabic has it). **Target changes:** "change from a later month", "changes ahead".
- **zh-Hans** has no column in either glossary and no style section.
- **December terms missing from the Tier 1 and Tier 2 glossaries:**
  - subcategory;
  - installment;
  - waive;
  - owed;
  - estimated (interest and fees);
  - hide amounts, amount hidden;
  - saved view;
  - check-in;
  - extra principal, minimum payment;
  - shopping run;
  - past due, overdue;
  - unpaid;
  - import rule.

  Arabic has "owed" and "import rule".
- **Reimbursement and refund share a word** in fr, it, ja and ar (§6.3).

Add every term you settle on, in the same change as the translations.

### 7.9 Search: the phrase catalogs start empty

- **All 13 phrase catalogs are `pending`** (§4.7). Until each is filled, a person typing in that language gets English phrase matching only: names of their own categories and payees still match, but questions and page aliases work only in English. Filling them is part of this pass.
- **iOS keys no longer used by Search:** `Category: %@` and `Filters and actions` (the register's old filter menu). Remove them after checking with `git grep`.

## 8. What Gemini returns

1. **The exact model identifier,** as the API or CLI reports it. Name the model itself, not its family. If you can't run as Gemini, stop and say so. No other model may stand in.
2. **Commits.** The `lead/merge` tip you started from (it must contain `c6ac37ec`, with nothing after it outside `docs/` and `scripts/screenshots/`), and your commits on top of it.
3. **English changes:** a table of platform, key or name, old English, new English, call sites changed, and why. Include the phrase catalog's English (`en.json`) if you changed it.
4. **Key mappings,** per platform: every key renamed, split, merged or removed, old to new. Include the removals from §7.1 and any English change on desktop, Rust or iOS, where the key is the English.
5. **English decisions:** an answer to every item in §6 and in "English decisions needing context", with the zh-Hans wording chosen in §6.10.1.
6. **Completion per locale:** for each platform, the phrase catalogs included, and each of the 13 locales, keys translated out of keys required. Use 100% only when the check for that platform passes.
7. **Test output:** the summary lines of the four checks in §5.3, as printed, and Android lint's result.
8. **Glossary additions,** with the terms for each language.
9. **Remaining gaps, listed by key.** A gap is open work, not a pass. Never copy English as a translation to close one.

## 9. Prompt for Gemini

> You are doing the final English review and localization of UrBudget's December 2026 release for desktop, iPhone and iPad, and Android: December's work (Requests 35 and 36), Search UrBudget (Request 57), the Mac's Start month field (Request 58) and target changes from a later month (Request 59), all in one pass. Work in the repository at the tip of `lead/merge` (candidate `c6ac37ec`), and compare it with the baseline `6353eee2`.
>
> Read `docs/plans/2026-12-17-implementation/gemini-handoff.md` first, then `gemini-localization.md` in the same folder, `docs/LOCALIZATION.md` and `docs/LOCALIZATION-GLOSSARY.md`. Your list of strings is `docs/plans/2026-12-17-implementation/inventory/consolidated.md`. Each row gives the key, every call site, the meaning, the placeholders and the length constraints. Check it against the full diff, and regenerate it with the command in the handoff if the candidate is newer than `c6ac37ec`.
>
> First, English. Read every new or changed English string in context at its call sites, including accessibility labels, widgets, the assistant's screens and the help guide. Make it clear, consistent across the three apps and true to the financial meaning. Answer every English decision in section 6 of the handoff. On desktop, Rust and iOS the key is the English, so a change is a new key: change it at every call site, in tests that read it and in every catalog, and record the mapping. Android resource names stay the same.
>
> Then translate the final English into all 13 locales: ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hant and zh-Hans. Cover every affected catalog: the Rust engine files, the desktop `i18n/*.ts` files, Android's `values-*/strings.xml` and the iOS `.xcstrings`. Write each language's own Search phrase catalog (`crates/urbudget-core/src/search/catalog/<lang>.json`) as section 4.7 describes: the words people type, not a translation of the English file. Follow the glossary, and add any term you settle on. Give each locale its plural forms. Fix the stale and wrong translations in section 7, and remove the unused keys listed there after checking them with `git grep`.
>
> Rules you must keep:
>
> - Edit `.xcstrings` files only with a script that writes `json.dumps(data, indent=2, ensure_ascii=False, separators=(',', ': ')) + '\n'`. Never use Xcode or `xcstringstool`.
> - In Arabic iOS translations, wrap every `%@` in U+2068 … U+2069.
> - Elsewhere, add no direction marks, list separators, no-break spaces or word joiners: the code adds them.
> - Keep every placeholder, argument number and error-code prefix.
> - Use Western digits.
> - Never copy English as a translation.
>
> Verify with the four checks in section 5.3 of the handoff until they pass, without weakening any test. Then run Android lint.
>
> Don't change program behavior, product decisions or anything outside text and catalogs. Don't push to `main` and don't publish.
>
> Report back:
>
> - your exact model identifier;
> - the candidate commit and your commits;
> - the English changes and key mappings, by platform;
> - your answers to the English decisions;
> - completion per platform and locale;
> - the checks' output;
> - your glossary additions;
> - every remaining gap, by key.
