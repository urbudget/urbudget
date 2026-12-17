# Inventory · Lead integration fixes

[Format](../gemini-localization.md#inventory)

Text the lead added while integrating. Rust messages are English-as-key in `crates/urbudget-core/src/i18n/`; translations are missing in all 13 languages.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 01/03a · YNAB refresh conflict review, split lines (all clients, text from the engine) | `crates/urbudget-core/src/import_sync.rs` `value_text`; new Rust key `{category} › {subcategory}` | Add "{category} › {subcategory}" | A split line's category and its subcategory, in the list of lines a YNAB refresh conflict shows for each side | `{category}`: a category name; `{subcategory}`: a subcategory name, or "Subcategory unavailable" when the line's subcategory no longer holds | Same path form as the clients' subcategory path helpers (desktop `subcategoryPath`, Android `subcategory_path`, iOS `%@ › %@`): keep the separator the same in each language. `t!` isolates both names in right-to-left languages. |
