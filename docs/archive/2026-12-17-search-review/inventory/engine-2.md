# Search engine, second pass: English inventory

Search review (Request 57), the engine's second pass ([report](../../../plans/2026-12-17-search-review/reports/engine-2.md)): global search on the matcher's modules and the S08–S10 engine checks. The format is the [Gemini handoff inventory](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory).

**Nothing new for Gemini.** This pass adds no Rust `t!` message and removes none, and it adds no desktop, Swift or Android string. The phrase catalogs (`crates/urbudget-core/src/search/catalog/*.json`) are unchanged; the 13 non-English files are still Gemini's, as the [first inventory](engine.md) describes.

**One change Gemini may notice.** Names, intent phrases and Learn text are now folded by the matcher's `search::normalize` (`normalize::discovery`), the same folding the register uses, instead of the engine's own stand-in. Phrases are still written in ordinary spelling. Two letters fold differently: `ø`, `đ`, `ħ` and `ŧ` no longer become `o`, `d`, `h` and `t` (the register never folded them), and half-width katakana now matches full-width. A phrase that relied on either should be written as people type it.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| — | — | No new or changed text | — | — | — |
