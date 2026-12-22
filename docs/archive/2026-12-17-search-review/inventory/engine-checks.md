# Search release checks, Rust column: English inventory

Search review (Request 57), the Rust column of the release checks S01–S15 ([report](../../../plans/2026-12-17-search-review/reports/checks-engine.md)). The format is the [Gemini handoff inventory](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory).

**Nothing new for Gemini.** This pass adds tests, two benchmark examples and three engine fixes from the desktop column (S02 and S11). It adds, changes or removes no Rust `t!` message, no phrase in `crates/urbudget-core/src/search/catalog/*.json`, and no desktop, Swift or Android string.

**One change translators may notice.** The registry no longer gives the desktop four destinations it has no control for: `accounts.reconciledConfirm` ("Confirm changes to reconciled entries"), `settings.flagNames` ("Flag names"), `investments.pending` ("Pending investment activity") and `learn.milestones` ("First month"). Their English titles and aliases are unchanged and still used on iPhone, iPad and Android. Once the desktop drops its handlers for them, those four desktop titles in `desktop/src/search/routes.ts` are no longer shown by search; whether the strings stay in the desktop catalogs is the desktop's call.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| — | — | No new or changed text | — | — | — |
