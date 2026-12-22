# Inventory · Engineering localization fixes (Requests 35, 36)

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · Consolidated inventory (kept out of Git: `reports/plans-evidence/2026-12-17-implementation/inventory/consolidated.md`)

Structural fixes made before the English review and translation: whole sentences where a part's
name was placed into a sentence, counts that vary by count on every platform, keys reused with a
different meaning split, and a line the help already says added to the YNAB import screens.
**English only:** no translation was added or changed. Every added key is missing in all 13
languages; every count turned plural keeps its old one-form translations, which the checks now
list. Examples are synthetic.

Code: `3d7d92af`. The removed keys had no translation on any platform, so nothing translated was
dropped.

## 1 · Whole sentences instead of a charge part placed into a sentence

The loan's answers to what needs a look (brief 06 wave 2) put a lower-case part name
(`interest`, `fees`, `escrow`, `other charges`, `installment`) into nine sentences. Each is now one
whole sentence per part, with the same meaning and the same figures. A waiver can cover a charge
part or the whole installment (the engine's `AdjustmentComponent`), so its two sentences have five
forms; a missing charge, a charge recorded twice and an estimate name a charge part only
(`ChargeComponent`), so theirs have four. "Unclassified" is the other charges. English agreement
improves too: "waives the fees: the loan won't count them".

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 06 · desktop loan header, Waived list | `desktop/src/loanQuote.ts:357` `waivedText`, shown by `LoanHeader.tsx:75` | Add “Waived: {amount} of interest for the installment due {date}.”, “Waived: {amount} of fees for the installment due {date}.”, “Waived: {amount} of escrow for the installment due {date}.”, “Waived: {amount} of other charges for the installment due {date}.”, “Waived: {amount} of the installment due {date}.” (replace “Waived: {amount} of {part} for the installment due {date}.”) | One saved waiver in the loan's Waived list, beside its Restore button: how much of which part of an installment the lender let off, or of the whole installment. | `{amount}`: money; `{date}`: the installment's due date | One line in a list; keep the amount and date isolated as the sentence needs. |
| 06 · desktop loan header, Restore | `loanQuote.ts:373` `restoredText`, `LoanHeader.tsx:76` | Add “Restored the interest for {date}.”, “Restored the fees for {date}.”, “Restored the escrow for {date}.”, “Restored the other charges for {date}.”, “Restored the installment due {date}.” (replace “Restored the {part} for {date}.”) | Toast after Restore: the waiver is gone and the loan counts that part again. Undo is offered. | `{date}`: the installment's due date | Toast. |
| 06 · desktop loan header, missing charge | `loanQuote.ts:389` `waivePartText`, `LoanHeader.tsx:99` | Add “Waive the interest ({amount})”, “Waive the fees ({amount})”, “Waive the escrow ({amount})”, “Waive the other charges ({amount})” (replace “Waive the {part} ({amount})”) | Link button under “The {date} payment came without its interest and fees…”: waive this part of that installment's charges; the rest is estimated in the same change. | `{amount}`: the part's estimated amount | Button; keep short. Its accessible name is tested in English (“Waive the interest (60.00 SAR)”). |
| 06 · desktop loan header, missing charge | `loanQuote.ts:403` `waivedPartText`, `LoanHeader.tsx:98` | Add “Waived the interest for {date}.”, “Waived the fees for {date}.”, “Waived the escrow for {date}.”, “Waived the other charges for {date}.” (replace “Waived the {part} for {date}.”) | Toast after that button. | `{date}`: the installment's due date | Toast. |
| 06 · desktop loan header, a charge recorded twice | `loanQuote.ts:417` `overlapText`, `LoanHeader.tsx:114` | Add “Estimated interest of {amount} on {date}”, “Estimated fees of {amount} on {date}”, “Estimated escrow of {amount} on {date}”, “Estimated other charges of {amount} on {date}”, “Lender's interest of {amount} on {date}”, “Lender's fees of {amount} on {date}”, “Lender's escrow of {amount} on {date}”, “Lender's other charges of {amount} on {date}” (replace “Estimated {part} of {amount} on {date}” and “Lender's {part} of {amount} on {date}”) | One of the charges recorded for the same installment: UrBudget's estimate, or the lender's own charge from a statement or import. Remove estimate and Move to its installment… follow it. | `{amount}`: money; `{date}`: the charge's date | A row label, no full stop. |
| 06 · desktop register, Remove the estimate? | `loanQuote.ts:431` `estimateText`, `LoanReshape.tsx:339` | Add “The estimated interest of {amount} for the installment due {date}.”, “The estimated fees of {amount} for the installment due {date}.”, “The estimated escrow of {amount} for the installment due {date}.”, “The estimated other charges of {amount} for the installment due {date}.” (replace “The estimated {part} of {amount} for the installment due {date}.”) | First line of the dialog that removes a planned loan's estimated charge from the register. | `{amount}`: money; `{date}`: the installment's due date | Dialog text. |
| 06 · desktop register, Remove the estimate? | `loanQuote.ts:445` `estimateWaivesText`, `LoanReshape.tsx:342` | Add “That installment is paid, so removing its estimate waives the interest: the loan won't count it. Undo brings it back.”, “That installment is paid, so removing its estimate waives the fees: the loan won't count them. Undo brings them back.”, “That installment is paid, so removing its estimate waives the escrow: the loan won't count it. Undo brings it back.”, “That installment is paid, so removing its estimate waives the other charges: the loan won't count them. Undo brings them back.” (replace “That installment is paid, so removing its estimate waives the {part}: the loan won't count it. Undo brings it back.”) | Why the button says Waive and remove: the paid installment still needs that charge, so removing the estimate waives it. | None | Dialog text. |
| 06 · desktop register, Remove the estimate? | `loanQuote.ts:459` `removedWaivedText`, `LoanReshape.tsx:326` | Add “Removed the estimate and waived the interest for {date}.”, “Removed the estimate and waived the fees for {date}.”, “Removed the estimate and waived the escrow for {date}.”, “Removed the estimate and waived the other charges for {date}.” (replace “Removed the estimate and waived the {part} for {date}.”) | Toast after Waive and remove. | `{date}`: the installment's due date | Toast. |
| 06 · desktop, removed | `loanQuote.ts` (`partName` removed) | Remove “interest”, “fees”, “escrow”, “other charges”, “installment” and the nine sentences above that took `{part}` | Nothing uses them. None was translated (no desktop catalog entry), so no catalog entry is left behind. | — | — |
| 06 · iPhone and iPad loan page, Waived section | `ios/UrBudget/Screens/Planning/LoanPayoffViews.swift:107` `LoanQuote.waived`; Localizable `Waived: %@ of interest for the installment due %@.`, `Waived: %@ of fees for the installment due %@.`, `Waived: %@ of escrow for the installment due %@.`, `Waived: %@ of other charges for the installment due %@.`, `Waived: %@ of the installment due %@.` | Add, as on desktop (replace `Waived: %@ of %@ for the installment due %@.`) | As on desktop: a saved waiver beside Restore. | `%1$@`: money; `%2$@`: the due date | As on desktop. |
| 06 · iPhone and iPad loan page | `LoanPayoffViews.swift:118` `LoanQuote.restored`; Localizable `Restored the interest for %@.`, `Restored the fees for %@.`, `Restored the escrow for %@.`, `Restored the other charges for %@.`, `Restored the installment due %@.` | Add (replace `Restored the %@ for %@.`) | Toast after Restore. | `%@`: the due date | Toast. |
| 06 · iPhone and iPad loan page | `LoanPayoffViews.swift:129` `LoanQuote.waivePart`; Localizable `Waive the interest (%@)`, `Waive the fees (%@)`, `Waive the escrow (%@)`, `Waive the other charges (%@)` | Add (replace `Waive the %@ (%@)`) | Button under a missing charge. | `%@`: money | Button. |
| 06 · iPhone and iPad loan page | `LoanPayoffViews.swift:139` `LoanQuote.waivedPart`; Localizable `Waived the interest for %@.`, `Waived the fees for %@.`, `Waived the escrow for %@.`, `Waived the other charges for %@.` | Add (replace `Waived the %@ for %@.`) | Toast after it. | `%@`: the due date | Toast. |
| 06 · iPhone and iPad loan page | `LoanPayoffViews.swift:149` `LoanQuote.overlap`; Localizable `Estimated interest of %@ on %@`, `Estimated fees of %@ on %@`, `Estimated escrow of %@ on %@`, `Estimated other charges of %@ on %@`, `Lender's interest of %@ on %@`, `Lender's fees of %@ on %@`, `Lender's escrow of %@ on %@`, `Lender's other charges of %@ on %@` | Add (replace `Estimated %@ of %@ on %@` and `Lender's %@ of %@ on %@`) | A charge recorded twice for one installment. | `%1$@`: money; `%2$@`: the charge's date | Footnote. |
| 06 · iPhone and iPad register, Remove the estimate? | `LoanPayoffViews.swift:159` `LoanQuote.estimate`; Localizable `The estimated interest of %@ for the installment due %@.`, `The estimated fees of %@ for the installment due %@.`, `The estimated escrow of %@ for the installment due %@.`, `The estimated other charges of %@ for the installment due %@.` | Add (replace `The estimated %@ of %@ for the installment due %@.`) | The sheet's first line. | `%1$@`: money; `%2$@`: the due date | Sheet text. |
| 06 · iPhone and iPad register, Remove the estimate? | `LoanPayoffViews.swift:169` `LoanQuote.estimateWaives`; Localizable `That installment is paid, so removing its estimate waives the interest: the loan won't count it. Undo brings it back.`, `That installment is paid, so removing its estimate waives the fees: the loan won't count them. Undo brings them back.`, `That installment is paid, so removing its estimate waives the escrow: the loan won't count it. Undo brings it back.`, `That installment is paid, so removing its estimate waives the other charges: the loan won't count them. Undo brings them back.` | Add (replace `That installment is paid, so removing its estimate waives the %@: the loan won't count it. Undo brings it back.`) | Why it's Waive and remove. | None | Sheet text. |
| 06 · iPhone and iPad register, Remove the estimate? | `LoanPayoffViews.swift:179` `LoanQuote.removedWaived`; Localizable `Removed the estimate and waived the interest for %@.`, `Removed the estimate and waived the fees for %@.`, `Removed the estimate and waived the escrow for %@.`, `Removed the estimate and waived the other charges for %@.` | Add (replace `Removed the estimate and waived the %@ for %@.`) | Toast after Waive and remove. | `%@`: the due date | Toast. |
| 06 · iPhone and iPad, removed | Localizable `interest`, `fees`, `escrow`, `installment`, `other charges`, and the nine `%@` sentences above (`LoanQuote.part` removed) | Remove the 14 catalog entries | Nothing uses them; none had a translation (English only, or empty). | — | — |
| 06 · Android loan screens, Waived list | `android/app/src/main/res/values/strings.xml:4173` `payoff_waived_line_interest`, `payoff_waived_line_fees`, `payoff_waived_line_escrow`, `payoff_waived_line_other`, `payoff_waived_line_installment` (`LoanQuote.waivedLine`, `ui/LoanPayoff.kt:112`) | Add, as on desktop (replace `payoff_waived_line`) | As on desktop. | `%1$s`: money; `%2$s`: the due date | As on desktop. |
| 06 · Android loan screens | `payoff_restored_interest`, `payoff_restored_fees`, `payoff_restored_escrow`, `payoff_restored_other`, `payoff_restored_installment` (`LoanQuote.restored`) | Add (replace `payoff_restored`) | Toast after Restore. | `%1$s`: the due date | Toast. |
| 06 · Android loan screens | `payoff_waive_part_interest`, `payoff_waive_part_fees`, `payoff_waive_part_escrow`, `payoff_waive_part_other` (`LoanQuote.waivePart`) | Add (replace `payoff_waive_part`) | Button under a missing charge. | `%1$s`: money | Button. |
| 06 · Android loan screens | `payoff_waived_part_interest`, `payoff_waived_part_fees`, `payoff_waived_part_escrow`, `payoff_waived_part_other` (`LoanQuote.waivedPart`) | Add (replace `payoff_waived_part`) | Toast after it. | `%1$s`: the due date | Toast. |
| 06 · Android loan screens | `payoff_overlap_estimated_interest`, `payoff_overlap_estimated_fees`, `payoff_overlap_estimated_escrow`, `payoff_overlap_estimated_other`, `payoff_overlap_lender_interest`, `payoff_overlap_lender_fees`, `payoff_overlap_lender_escrow`, `payoff_overlap_lender_other` (`LoanQuote.overlap`) | Add (replace `payoff_overlap_estimated` and `payoff_overlap_lender`) | A charge recorded twice for one installment. | `%1$s`: money; `%2$s`: the charge's date | Note line. |
| 06 · Android register, Remove the estimate? | `payoff_estimate_of_interest`, `payoff_estimate_of_fees`, `payoff_estimate_of_escrow`, `payoff_estimate_of_other` (`LoanQuote.estimate`) | Add (replace `payoff_estimate_of`) | The dialog's first line. | `%1$s`: money; `%2$s`: the due date | Dialog text. |
| 06 · Android register, Remove the estimate? | `payoff_estimate_required_interest`, `payoff_estimate_required_fees`, `payoff_estimate_required_escrow`, `payoff_estimate_required_other` (`LoanQuote.estimateWaives`) | Add (replace `payoff_estimate_required`) | Why it's Waive and remove. | None | Dialog text. |
| 06 · Android register, Remove the estimate? | `payoff_removed_waived_interest`, `payoff_removed_waived_fees`, `payoff_removed_waived_escrow`, `payoff_removed_waived_other` (`LoanQuote.removedWaived`) | Add (replace `payoff_removed_waived`) | Toast after Waive and remove. | `%1$s`: the due date | Toast. |
| 06 · Android, removed | `payoff_part_interest`, `payoff_part_fees`, `payoff_part_escrow`, `payoff_part_other`, `payoff_part_installment`, `payoff_waived_line`, `payoff_restored`, `payoff_waive_part`, `payoff_waived_part`, `payoff_overlap_estimated`, `payoff_overlap_lender`, `payoff_estimate_of`, `payoff_estimate_required`, `payoff_removed_waived` | Remove from `values/strings.xml` (`LoanQuote.part` removed) | Nothing uses them; no `values-*` file had them. | — | — |

Old → new, every platform: `{part}`/`%@`/`%2$s` sentence → its five (waiver) or four (charge)
whole sentences above, chosen by the engine's `component`: `interest`, `fees`, `escrow`,
`unclassified` (other charges), and for waivers `installment`.

## 2 · Counts that vary on every platform (bucket (f))

All five rows the inventory marks as real. The iPhone already varies each by count; desktop and
Android now do too. The two other plural-looking rows are fine as they are (the 200 cap and
“Enter all due”, see (f)).

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Help · desktop Learn, Practice card | `desktop/src/GuideLearn.tsx:232` tn(“{done} of {total} task done”, “{done} of {total} tasks done”) | Change `t` to `tn` on the same key “{done} of {total} tasks done”: English one “{done} of {total} task done”, other unchanged | Practice's card on Learn: tasks done of all the practice budget's tasks (“3 of 10 tasks done”). | `{done}`, `{total}`: counts; the form follows `{total}`. Plural family: Arabic zero–other, Polish and Russian one/few/many/other | The 13 existing translations are single strings, which `tn` doesn't use: `catalog.test.ts` lists the key as “needs plural forms” in every language. Same as iPhone `%lld of %lld tasks done` and Android `guide_tasks_done_count`. |
| Assistant · desktop message field | `desktop/src/assistant/Assistant.tsx:1728` tn(“Only the first 200 of {n} selected transactions are attached.”) | Change `t` to `tn` on the same key; English one and other unchanged | Under the message field when more than 200 transactions were selected for the assistant. | `{n}`: the selected count, formatted (always over 200); the form follows it | As above: the 13 single-string translations need plural forms. Same as iPhone and Android `assistant_only_first`. |
| 05 · Android More, Scheduled figure | `android/app/src/main/res/values/strings.xml:170` `schedules_active_paused_count` (`ui/MoreScreen.kt:138`) | Add plurals: one “%2$s · %1$s paused”, other “%2$s · %1$s paused” (replaces `schedules_active_paused`) | The Scheduled figure on More when some schedules are paused: active count, then how many are paused. | `%1$s`: paused count (picks the form); `%2$s`: active count | Count first, as `sms_reading_progress`. Same as iPhone `%lld · %lld paused`. |
| Help · Android Learn, Practice card | `strings.xml:263` `guide_tasks_done_count` (`ui/LearnViews.kt:403`) | Add plurals: one “%2$s of %1$s task done”, other “%2$s of %1$s tasks done” (replaces `guide_tasks_done`) | As desktop. | `%1$s`: all tasks (picks the form); `%2$s`: tasks done | As desktop. |
| 04 · Android bank connection | `strings.xml:1688` `bank_requests_used_count` (`ui/BankConnectionsScreen.kt:160`) | Add plurals: one “%2$s of %1$s request used today”, other “%2$s of %1$s requests used today” (replaces `bank_requests_used`) | Under Connected: SimpleFIN requests used today out of the daily limit. | `%1$s`: the daily limit (picks the form); `%2$s`: requests used | Same as iPhone `%lld of %lld requests used today`. |
| 04 · Android bank connection | `strings.xml:1707` `bank_downloaded_detail_count` (`ui/BankConnectionsScreen.kt:189`) | Add plurals: one “Through %2$s · %3$s of %1$s request today”, other “Through %2$s · %3$s of %1$s requests today” (replaces `bank_downloaded_detail`) | Under Downloaded activity: the last day downloaded, and requests used today out of the limit. | `%1$s`: the daily limit (picks the form); `%2$s`: a date; `%3$s`: requests used | Same as iPhone `Through %@ · %lld of %lld requests today`. |

No longer used, kept with their 13 translations for Gemini to remove after checking:
`schedules_active_paused`, `guide_tasks_done`, `bank_requests_used`, `bank_downloaded_detail`
(Android). The desktop keys kept their names, so nothing is left unused there.

## 3 · Keys reused with another meaning (bucket (e))

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 06 · desktop Payoff planner, loan facts | `desktop/src/LoanPlanner.tsx:205` tc(“amount”, “Set aside”) → catalog key “Set aside (amount)” | Add “Set aside (amount)”; English shown is still “Set aside” (was t(“Set aside”), the target kind) | The label of money already set aside for the loan's next payments: “Set aside: $300 of $1,200”. Not the verb of the target kind (“Set aside” in the inspector, translated as an action: de “Zurücklegen”). | None (the figure is a separate “{funded} of {needed}”) | Label beside a figure. Same meaning as Android `payoff_set_aside`. |
| 06 · iPhone and iPad debt comparison | `ios/UrBudget/Screens/Planning/LoanPayoffViews.swift:967` Localizable `payoff.time` (English “Time”, comment) | Add `payoff.time` = “Time” (was the key `Time`) | How long paying off the debts takes, a duration (“2 years 3 months”), between All paid off and Interest. | None | Not a time of day. Same meaning as desktop “Time” (`LoanCompare.tsx:124`) and Android `payoff_time`. |
| 09 · iPhone and iPad Learn, weekly check-in | `ios/UrBudget/Screens/Budget/GuideLearn.swift:170` Localizable `Time` | Unchanged English; the entry gains the comment “The weekly check-in reminder's time of day, beside the picker that chooses it.” | Now the only use of `Time`: the reminder's time of day. | None | As Android `guide_reminder_time`. |
| 09 · iPhone and iPad Learn, weekly check-in | `GuideLearn.swift:159` Localizable `reminder.day` (English “Day”, comment) | Add `reminder.day` = “Day” (was the key `Day`) | The reminder's day of the week, beside its picker. `Day` keeps its older use, a chart's calendar day (translated ja “日”, zh “天”). | None | As Android `guide_reminder_day`. |
| 08 · iPhone and iPad Net worth, View performance | `ios/UrBudget/Screens/Reports/ReportBodies.swift:756` Localizable `From Net worth` (comment) | Add “From Net worth” (was “From %@” with “Net worth”) | Over the Performance page opened from the Net worth report: where it came from, before its months. `From %@` keeps its date filter and widget uses. | None | Same as iPhone `From Balance sheet`, Android `inspect_from_net_worth` and desktop “From {report}”. |

Old → new: desktop `LoanPlanner.tsx` “Set aside” → “Set aside (amount)”; iOS
`LoanPayoffViews.swift` `Time` → `payoff.time`; iOS `GuideLearn.swift` `Day` → `reminder.day`;
iOS `ReportBodies.swift` `From %@` → `From Net worth`. Every old key is still used, by its
original call sites, so nothing was removed.

The other reuse verdicts: desktop “Restore” and “{done} of {total}” fit; iOS “Pay” is the verb at
every call site, the new `LoanPayoffViews.swift` picker included, so its 12 salary translations
are a translation error for Gemini, not a key to split.

## 4 · Translation checks

`ios/scripts/check-translations.mjs` now requires a translation to vary by count wherever its
English does: a whole-string plural or a plural substitution on the same argument, with the
locale's CLDR forms, each translated and keeping `%arg`. No key changes. Desktop
(`catalog.test.ts`, “has plural forms exactly where the code counts”) and Android
(`StringResourcesTest`, `<plurals>` are their own names) already had this rule.

## 5 · Help and screens

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 04 · desktop YNAB import, “If this budget already has data” | `desktop/src/YnabImport.tsx:539` t(“Subcategories aren't kept: YNAB has none.”) | Add “Subcategories aren't kept: YNAB has none.” | A second small line under Replace this budget (after “Starts over from YNAB's version. The current budget stays in a backup.”): replacing the budget from YNAB loses its subcategories; the backup keeps them. The lesson and the assistant guide say so. | None | Short note in a choice, as the line above it. |
| 04 · iPhone and iPad YNAB import | `ios/UrBudget/Screens/Imports/YnabImportView.swift:342` and `:205` Localizable `Subcategories aren't kept: YNAB has none.` | Add | Under Replace this budget in the account import's choice, and after “Everything in this budget is replaced by the YNAB export. You can undo it.” in the export's Replace this budget? dialog. | None | As desktop. |
| 04 · Android YNAB import | `android/app/src/main/res/values/strings.xml:1972` `ynab_replace_subcategories` (`ui/YnabImportDialog.kt:117`, `:169`) | Add “Subcategories aren't kept: YNAB has none.” | Under “Replace budget instead of merging changes” once it's ticked, and under “Replacing this budget keeps the previous budget for recovery.” before Accept preview and replace. | None | As desktop. |

The iPhone planner's “What if” heading was already there (`LoanPlannerView.swift:811`, added in
`116af0bc` after help-wave3's report), with the existing key `What if`. Nothing to add.

## English to look at

- `Waived: {amount} of the installment due {date}.` and `Restored the installment due {date}.` are
  the whole-installment forms; the part forms keep “for the installment due” and “for {date}” as
  the old sentences did. Gemini may make the toasts name the installment the same way.
- “Subcategories aren't kept: YNAB has none.” is new wording on all three platforms; the lesson
  says “starts from YNAB's version, without them”.
