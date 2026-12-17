# Shared reads and attention: English inventory

Search review (Request 57), the shared reads and attention area. One new Rust message. No desktop, iPhone or Android string was added, changed or removed: the Needs-a-category counts, notices, badges and drill-downs keep their existing strings and now take their numbers from the engine.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Search review · What needs attention, every platform (error) | `crates/urbudget-core/src/attention.rs`, Rust message `t!("Invalid attention summary.")` in `ClientAttentionState::validate` | Add “Invalid attention summary.” | Returned by the `attention` read when an app sends a malformed summary of its own attention groups (sync review, import review, saved-view repairs, pending Bank messages). Shown only if a client surfaces the read's error; the expected handling is a programming fix, not a person's action. | None | Short error sentence. Same register as the existing “Choose valid dates.” Rust `i18n::tests::every_message…` lists it as missing until translated. |
