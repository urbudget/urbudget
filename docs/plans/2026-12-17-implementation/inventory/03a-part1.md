# Text inventory · 03a part 1 (subcategory core), wave 1

New Rust engine messages only (`t!`, English is the key). Desktop, iOS and Android gained read models with no
visible text. All are errors returned by a write, shown wherever the platform already shows an engine error
(a dialog or inline message). None has a plural. No existing message changed or was removed.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 03a · any write, error | `crates/urbudget-core/src/subcategories.rs` (`validate_lists`, `check_line`, `create`/`rename`/`set_archived` input) | Add “Invalid subcategory data.” | The saved list, a line's choice or an action's input has the wrong shape (not a string, missing field). Rare; mostly a damaged file or an older/newer client | None | Short error line |
| 03a · create / sync, error | `subcategories.rs` (`validate_lists`, `create`, `check_definitions`) | Add “A budget can have up to 5,000 subcategories.” | Limit reached when adding one | None; keep the figure as written (no locale formatting) or localize the number with the locale's grouping | Error line |
| 03a · create / rename, error | `subcategories.rs` (`checked_name`) | Add “Enter a subcategory name (up to 200 characters).” | Name empty after trimming or over 200 bytes | None | Inline under the name field |
| 03a · create / rename, error | `subcategories.rs` (`check_unique_name`) | Add “This category already has a subcategory named {name}.” | Another active child of the same parent has this name (ignoring case and spacing) | `{name}`: the person's own subcategory name, as typed | Keep `{name}`; may be long |
| 03a · create / rename, error | `subcategories.rs` (`check_unique_name`) | Add “An archived subcategory named {name} is already in this category. Restore it instead.” | The matching name belongs to an archived child; the person should restore that one | `{name}`: the person's own subcategory name | Keep `{name}`; “Restore” matches the restore action's verb |
| 03a · create / sync, error | `subcategories.rs` (`check_new_id`, `check_definitions`) | Add “Invalid or duplicate subcategory ID.” | An ID clashes with a category, another subcategory or a reserved value, or is malformed. Mostly sync/import | None | Error line |
| 03a · create, error | `subcategories.rs` (`check_parent`) | Add “Choose an ordinary spending category for this subcategory.” | Parent is a card payment category, a placeholder (“Uncategorized”) or missing | None | “ordinary spending category” as elsewhere in the app |
| 03a · rename / archive, error | `subcategories.rs` (`rename`, `set_archived`, `entry_mut`) | Add “Subcategory not found.” | The subcategory was removed or never existed (stale screen) | None | Short |
| 03a · sync / patch, error | `subcategories.rs` (`check_definitions`) | Add “A subcategory stays in the category it was created in.” | An edit tried to move a subcategory to another parent; moving is not supported | None | Error line |
| 03a · sync / patch, error | `subcategories.rs` (`check_definitions`) | Add “A subcategory in use can't be deleted. Archive it instead.” | A write removed a definition still used by a line, schedule, payee or rule | None | “Archive” matches the archive action's verb |
| 03a · transaction save / bulk, error | `subcategories.rs` (`decide`), `workflows.rs` (`bulk_category`) | Add “This subcategory is archived. Restore it or choose another.” | A newly chosen subcategory is archived | None | Error line |
| 03a · transaction save / bulk, error | `subcategories.rs` (`decide`), `workflows.rs` (`bulk_category`) | Add “Only spending from a budget account can have a subcategory.” | The line can't carry detail: tracking-only, a transfer within one side, or to an investment account | None | “budget account” as in account lists |
| 03a · transaction save / bulk, error | `subcategories.rs` (`decide`), `workflows.rs` (`bulk_category`) | Add “This subcategory isn't available here. Choose another or clear it.” | Unknown, duplicated or another category's subcategory | None | Error line |

Existing message reused with the same meaning: “Category data is invalid or duplicated.” (a new category ID equal to a
subcategory ID).

Expected test failure until translated: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`
reports exactly the 13 keys above as missing (first language listed: Arabic).

## Wave 2

Subcategories on every screen that edits a line (Request 35): the picker's children, the category's own list to manage
them, the path in the register, and one engine refusal. English is the key everywhere; no translated catalog changed
(`*.xcstrings` untouched, no `values-*` file edited). A path's names arrive already isolated (U+2068 … U+2069), so a
translation only places the separator and the two arguments.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 03a · transaction save, error (Rust) | `crates/urbudget-core/src/split_identity.rs` `check_loan_lines` (`t!`) | Add “This entry records a loan payment, so its lines can't be split or combined.” | An editor tried to split a loan payment's whole transfer or combine its cost lines; that needs the loan's own review | None | Error line under the form |
| 03a · every client, a line's category | desktop `categories.ts` `t("{category} › {subcategory}")`; Android `subcategory_path` `%1$s › %2$s`; iOS `subcategoryPath` `"\(parent) › \(child)"` (key `%@ › %@`) | Add “{category} › {subcategory}” | A line's category with its subcategory, in register rows, split chips, the editors' category field, reports' lines and filter chips (08's displays route through it) | `{category}`, `{subcategory}`: names, each isolated | Keep both arguments; the separator may be mirrored or replaced as the language prefers |
| 03a · every client, duplicate names | desktop `t("{name} ({number})")`; Android `subcategory_numbered` `%1$s (%2$s)`; iOS `"\(s.name) (\(ordinal))"` (key `%@ (%@)`) | Add “{name} ({number})” | Two children of one category with the same name (added offline on two devices): its place among them | `{number}`: 1, 2…, localized digits | Short |
| 03a · picker, category row | desktop `tn("{count} subcategory", "{count} subcategories")`; Android plurals `subcategory_count`; iOS `"\(count) subcategories"` (key `%lld subcategories`) | Add “{count} subcategory / {count} subcategories” | Spoken with a category that has children (screen readers) | Plural by count; iOS needs plural variations in the catalog | Spoken only |
| 03a · picker, expand button | desktop “Show subcategories of {category}”, “Hide subcategories of {category}”, tooltips “Show subcategories”, “Hide subcategories”; Android `subcategory_show`, `subcategory_hide`; iOS “Show subcategories of \(name)”, “Hide subcategories of \(name)” | Add | The button beside a category that lists its subcategories under it; accessibility label | `{category}`: its name | Spoken; tooltip short |
| 03a · picker, child found by search | desktop “Available in {category}”; Android `subcategory_available_in`; iOS “Available in \(entry.name)” | Add | The Available pill beside a found subcategory is its category's money | `{category}` | Spoken with the amount |
| 03a · picker and editors, archived child | desktop “Archived” (Pickers); Android `subcategory_archived`; iOS “Archived” | Add (iOS and desktop may reuse an existing “Archived”) | The line's own child is archived: kept on the saved line, never offered to another | None | One word |
| 03a · editors, stale child | desktop “Subcategory unavailable” + “Clear”; Android `subcategory_unavailable`, `subcategory_clear`; iOS “Subcategory unavailable”, “Clear” | Add | Under the category field: the saved subcategory no longer holds here (removed, another category's, or the line can't have one); Clear makes the line the category's own | None | Short note and button |
| 03a · review picker (Android, brief 04) | `subcategory_label`, `subcategory_none` | Add “Subcategory”, “No subcategory” | The review-only row in a bank text's review and its first choice | None | Field label |
| 03a · category's subcategories (manager) | desktop “Subcategories”, “Subcategories of {category}”, “New subcategory of {category}”, “New subcategory”, “Archived subcategories of {category}”, “{count} archived”, “Archive”, “Archive {name}”, “Restore {name}”; Android `subcategories_title`, `subcategory_new`, `subcategory_name`, `subcategory_rename_title`, `subcategory_rename`, `subcategory_archive`, `subcategory_restore`, plurals `subcategories_archived`; iOS “Subcategories”, “New subcategory”, “Rename subcategory”, “Name”, “Rename \(shown)”, “Archive \(shown)”, “Restore \(shown)”, “\(archived.count) archived” | Add | The section in a category's inspector or sheet: active children in order, an add field, rename, archive, and archived ones behind a disclosure | `{category}`, `{name}`: names; `{count}` plural (Android plurals; desktop and iOS single form “{count} archived”) | Buttons are icon-only with these as labels |
| 03a · manager, explanation | desktop and iOS “Every subcategory spends from {category}: its money, target and Available stay the category’s.”; Android `subcategories_explain` | Add | Why there's no money, target or move per subcategory | `{category}` | One sentence |
| 03a · manager, done messages | desktop and iOS “Added {name} to {category}.”, “Renamed to {name}.”, “Archived {name}.”, “Restored {name}.”; Android `subcategory_added`, `subcategory_renamed`, `subcategory_archived_done`, `subcategory_restored_done` | Add | Toast after each change (with Undo where the platform offers it) | `{name}`, `{category}` | Toast length |
| 03a · iPhone bulk categorize | `TransactionsList.swift` “Categorized \(count) as \(label).” | Reuses the existing “Categorized %@ as %@.” | With a child, `{label}` is the path | — | — |

Expected failures until translated: Rust `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`
(the one Rust key above, beside keys other briefs added); desktop `src/i18n/catalog.test.ts` × 13 languages; Android
`StringResourcesTest` (the 03a names above). Removed: Android `reports_subcategory_path` (brief 08's, English only,
replaced by `subcategory_path`); iOS `ReportMath.subcategoryPath` (brief 08's `%@ › %@` with another comment, now the
shared one).
