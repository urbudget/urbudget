# Gemini handoff · Final English review and localization

[Assignment board](README.md) · [Product specification](2026-12-17-urbudget-implementation-plan.md#quality) · [Language rules](../../LOCALIZATION.md) · [Glossaries](../../LOCALIZATION-GLOSSARY.md)

**Assign this work to a Gemini model.** Run this assignment on the integrated release candidate after feature work and draft English are complete. Gemini reviews the English first and then localizes the approved wording into every supported non-English locale. The implementation lead owns handoff, build verification and release evidence. This is the last content change before final QA, within the same release.

<a id="inventory"></a>

## What each implementation owner provides

Write normal, localizable draft English. Reuse existing strings with the same meaning. Include button labels, errors and recovery text, previews, navigation, empty states, plural variants, accessibility labels, chart descriptions, system prompts visible to the person, widget copy, notifications, help and examples. Include modified English and removals as well as new keys.

- Use existing source mechanisms, including desktop `t` and `tn`, Rust messages, English Swift source and Android default resources. Keep Android resource names stable. Coordinate additions to [default strings](../../../android/app/src/main/res/values/strings.xml) through the lead so branches compile. The lead integrates any English-only resource or extraction entry required for a working build. Keep translated catalogs and shared iOS catalog edits out of parallel feature branches.
- Supply a small inventory in each handoff, one row per changed phrase or plural family. Use the existing key when one exists. If English is itself the lookup key, provide its exact old and new forms. Include call sites and screenshots with synthetic values for ambiguous or constrained text. Do not send real budgets, messages, credentials or customer feedback to the model.
- Run focused functional tests during development. Record expected missing-translation failures by exact key against the baseline. Do not edit tests, weaken CI, mark text untranslatable or add English copies as fake translations. All required checks must pass on the final combined revision.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 09 · bill warning, example only | Android widget, proposed `bill_overdue` | Add “Overdue · %1$s” | Original unpaid due date, displayed after it passes | %1$s is the formatted due date | Small widget. Keep date direction and masking policy. |

## Handoff at the end of implementation

The lead gives Gemini the reviewed baseline commit, exact integrated commit, combined inventories, working app context and relevant catalogs. Check the entire diff and extracted keys against the inventories, including renamed English keys, generated source text, removed strings and unchanged keys reused with a different meaning. Include all eleven engineering briefs, shared Rust, Tauri, desktop, phones, tablets, setup, assistive text, shortcuts, widgets, loan reviews, assistant UI and localized help. Include new English support, release and store copy in the English pass. Translate in each surface's existing supported locales and formats. Do not add new locales or change delivery formats.

1. **Review English.** Correct unclear or unnatural wording, terminology drift, grammar and action labels. Check that a person can distinguish assigned, available, due, overdue, paid and projected amounts. Verify account signs, voluntary extras, agreement consent, recovery, age of data and the irreversible per-budget upgrade. Preserve the distinction between recording and sending money. Preserve clear masks and explicit disclosures. Review the changed flows in context, including adjacent English needed for consistency. Resolve any change of product meaning with the feature owner.
2. **Freeze the English source.** Apply the approved wording at every call site and in tests, including source-keyed catalogs. Record old-to-new key mappings and remove a key only after verifying no remaining consumer. Keep snapshots and help aligned. Reconcile duplicate keys by meaning. Do not merge text merely because two English phrases look alike.
3. **Localize.** The same Gemini assignment owns all 13 target locales, covering Arabic, Spanish, German, French, Brazilian Portuguese, Japanese, Korean, Italian, Turkish, Polish, Russian, Traditional Chinese and Simplified Chinese. Follow the glossary and platform conventions. Preserve argument names, types, order constraints, escape sequences, plural categories, prefixes, accelerator keys, brand names, dates and money formatting. Check Arabic isolation, Western digits, RTL navigation, full plural coverage and both Chinese scripts separately. Keep identifiers, stored values, CSV headers, provider names, user labels, machine codes, tool schemas and protocol text stable.
4. **Review changes after translation.** Compare actual changed keys to translations and any justified removals for every platform. No stale translations after an English edit. A later user-visible patch reopens English review and all affected locales with Gemini. Rerun checks on the final diff. Keep one catalog editor at a time.

## Catalogs and verification

| Surface | Files and checks |
| --- | --- |
| Shared Rust, services and Tauri | Use [the engine catalogs](../../../crates/urbudget-core/src/i18n/mod.rs) and [message and placeholder tests](../../../crates/urbudget-core/src/i18n/tests.rs). Preserve error-code prefixes used by clients. |
| Desktop | Update [desktop catalogs](../../../desktop/src/i18n/index.ts) and every changed source call. Run [catalog coverage](../../../desktop/src/i18n/catalog.test.ts) plus the affected UI tests. |
| Android and Glance | Update default English and the 13 resource directories in the language guide. Keep Android argument positions and quantities. Run [StringResourcesTest](../../../android/app/src/test/java/app/urbudget/nativeapp/StringResourcesTest.kt) and lint. |
| iOS, WidgetKit and shortcuts | Integrate the final strings into [Localizable](../../../ios/UrBudget/Localizable.xcstrings), [InfoPlist](../../../ios/UrBudget/InfoPlist.xcstrings) and [AppShortcuts](../../../ios/UrBudget/AppShortcuts.xcstrings) where affected. Review Xcode extraction, contexts, variants, stale keys and localization states before [catalog verification](../../../ios/scripts/check-translations.mjs). |
| Guidance and distribution | Rebuild affected guide assets from their reviewed sources using [app-guide.mjs](../../../web/scripts/app-guide.mjs). Update the glossary for newly adopted terms. Check copy in the languages supported by each existing publication channel. |

Run from the repository root except for the Gradle task. The full [section 12 matrix](2026-12-17-urbudget-implementation-plan.md#verification) still applies.

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core i18n::tests
npm --prefix desktop run test:ui -- src/i18n
node ios/scripts/check-translations.mjs
```

From `android/` run `.\gradlew.bat --no-daemon :app:testDebugUnitTest --tests app.urbudget.nativeapp.StringResourcesTest` on Windows or `./gradlew --no-daemon :app:testDebugUnitTest --tests app.urbudget.nativeapp.StringResourcesTest` on macOS/Linux.

The lead reruns builds, language checks and impacted behavior tests. Inspect English and all locales for clipping and wrong substitutions, including Arabic RTL, long forms, small widgets, large type, chart readouts and masked values. Owner 10 performs the last privacy audit on this localized build. Return the exact Gemini model identifier, candidate commit, changed key inventory, English decisions, per-locale completion, test output and any remaining gaps. If Gemini is unavailable, leave this assignment open and report it. No silent model substitution or sign-off on incomplete translations.

## Prompt for Gemini

> Review the integrated UrBudget release diff and the implementation owners' text inventories. First edit and verify all new or changed English in context, including accessibility and help. Then apply the finalized wording in all 13 supported non-English locales across affected catalogs. Follow this brief and the glossary, preserve program behavior and financial meaning, compare source keys against the full diff, and report results by platform and language. Leave product decisions and publishing to the implementation lead.
