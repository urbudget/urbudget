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
