# Money back in the register search: English inventory

Search review (Request 57), the owner's decision of 17 December: on desktop, iPhone and Android the register search finds "Reimbursed" (spending with money back, in full or in part) and "Reimbursement" (money in that pays something back) again, in the app's language. The shared matcher (`crates/urbudget-core/src/search/matcher.rs`, `Labels`) reads these engine strings when a query runs and matches what is typed against them. The format is the [Gemini handoff inventory](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Contract: [register-contract.md](../../../plans/2026-12-17-search-review/register-contract.md), section 2, "Money back".

**These are matched, never shown.** Each must be translated **exactly as the platforms already translate the row label it names**, character for character, so that the word a person reads on a row is the word that finds it. Don't write a new translation: copy the existing one. The platforms' keys:

| Engine key (Rust `t!`) | Desktop (`desktop/src/i18n/<lang>.ts`) | iPhone (`ios/UrBudget/Localizable.xcstrings`) | Android (`values-<lang>/strings.xml`) |
| --- | --- | --- | --- |
| `Reimbursed` | `"Reimbursed"` | `Reimbursed` | `reimburse_chip_full` |
| `{amount} reimbursed` | `"{amount} reimbursed"` | `%@ reimbursed` | `reimburse_chip_partial` |
| `Reimbursement` | `"Reimbursement"` | `Reimbursement` | `reimburse_chip_deposit` |

**Where the platforms disagree today.** Simplified Chinese (`zh-Hans`) writes `Reimbursed` as 已报销 on the desktop but 已归还 on iPhone and Android, and the desktop's `{amount} reimbursed` uses 已报销 too where the phones use 已归还. The engine can hold only one: the platforms must agree first (an owner or Gemini choice), and the engine then copies that one. Every other language and key reads the same on all three platforms.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Search review · Register search on every platform, money back (matched, not shown) | `crates/urbudget-core/src/search/matcher.rs`, `Labels::now`, `t!("Reimbursed")` | Add "Reimbursed" | The label a register row shows on spending paid back in full. Typing this word (or part of it) in the register's search finds spending with money back, in full or in part. | None | Exactly the platforms' existing translation of the row label "Reimbursed" (keys above). Never shown by the engine. |
| Search review · Register search on every platform, money back (matched, not shown) | `crates/urbudget-core/src/search/matcher.rs`, `Labels::now`, `t!("{amount} reimbursed")` | Add "{amount} reimbursed" | The label a register row shows on spending paid back in part, e.g. "40.00 reimbursed". The engine drops the amount and matches the remaining words, so typing the word a part-paid row shows finds spending with money back too (some languages write it differently from "Reimbursed": Arabic, French, Italian). | `{amount}`: formatted money; the engine fills it with nothing. | Exactly the platforms' existing translation of "{amount} reimbursed" (keys above), with `{amount}` where the platforms put their placeholder. Never shown by the engine. |
| Search review · Register search on every platform, money back (matched, not shown) | `crates/urbudget-core/src/search/matcher.rs`, `Labels::now`, `t!("Reimbursement")` | Add "Reimbursement" | The label a register row shows on money in that pays something back. Typing this word (or part of it) finds those deposits. | None | Exactly the platforms' existing translation of the row label "Reimbursement" (keys above). Never shown by the engine. |
