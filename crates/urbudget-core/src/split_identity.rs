//! A transaction line's identity: the fields that name a line or link it to something else, so a
//! copy, a materialized occurrence or a new line of a split never claims them a second time
//! (Request 35, plan section 3.3).
//!
//! - A split starts from the original object on its first line and a clean object on every new
//!   line. Collapsing keeps the line that actually survives, wherever it was ([`rebuild`]).
//! - A copy keeps what the line says (category, amount, memo, payee, transfer) and none of what
//!   makes it this line ([`forget`]).
//! - `legId` (`lg-` plus an opaque ID) is allocated once when a split is created or
//!   extended, or a durable reference needs it. Loading a legacy file never backfills IDs.
use crate::domain::{Split, Transaction};
use crate::subcategories;
use serde_json::{json, Value};
use std::collections::HashSet;

/// The split field holding a line's durable identity for new references (loan-records.md).
pub const LEG: &str = "legId";
/// What every `legId` starts with.
pub const LEG_PREFIX: &str = "lg-";
/// A line's own identity and links: the provider's split ID, its `legId`, bank evidence, the
/// expense a repayment line names and loan evidence. A copy or a new line never inherits them.
pub const LINE_LINKS: &[&str] = &[
    crate::posting_facts::DESTINATION_GENERATION,
    "id",
    LEG,
    "bankImportIds",
    crate::reimburse::LINK,
    crate::reimburse::NEW_DEPOSIT,
    "loanAllocations",
    "loanCharge",
];
/// Of those, the ones no two lines of one transaction may share. Repayment markers are left out:
/// every line a reimbursement allocates names the same expense.
const UNIQUE_PER_TRANSACTION: &[&str] = &["id", LEG, "bankImportIds", "loanAllocations", "loanCharge"];

/// A transaction's own match and occurrence metadata: the installments it pays, the charge it
/// is and the schedule occurrence it entered. A copy has none of them (plan 9.6, "Strip match
/// and occurrence metadata from duplicates"): it pays nothing until someone matches it, and a
/// copied charge row is a charge whose period nobody has said.
pub const MATCH_LINKS: &[&str] = &[
    crate::posting_facts::SOURCE_GENERATION,
    crate::posting_facts::DESTINATION_GENERATION,
    "scheduleId",
    "scheduledDate",
    crate::posting_facts::KEY,
    crate::loan_records::keys::LOAN_ALLOCATIONS,
    crate::loan_records::keys::LOAN_CHARGE,
    "loanInterest",
];

/// Takes a transaction's match and occurrence metadata off it ([`MATCH_LINKS`]), for a copy.
/// Its lines keep theirs until [`forget`] takes them.
pub fn forget_match(t: &mut Transaction) {
    for key in MATCH_LINKS {
        t.extra.remove(*key);
    }
}

/// Takes a line's identity and links off it, leaving what it says.
pub fn forget(s: &mut Split) {
    for key in LINE_LINKS {
        if s.extra.contains_key(*key) {
            s.extra.remove(*key);
        }
    }
}

/// A new line with what `s` says and none of its identity or links.
pub fn copy_line(s: &Split) -> Split {
    let mut copy = s.clone();
    forget(&mut copy);
    copy
}

/// One line of a rebuilt transaction: the original line it continues (`None` for a new one), and
/// its category and amount.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub from: Option<usize>,
    pub category_id: Option<String>,
    pub amount: i64,
}

/// Rebuilds a transaction's lines from `plan`. The first line continuing an original keeps that
/// original's object, so its identity, bank evidence and links stay with it; a new line, and a
/// second line continuing the same original, start clean. A line whose category changes loses a
/// subcategory of the old one; one that keeps its category keeps its choice.
pub fn rebuild(original: &[Split], plan: impl IntoIterator<Item = Line>) -> Vec<Split> {
    let mut used = HashSet::new();
    plan.into_iter()
        .map(|line| {
            let mut split = match line.from.filter(|i| used.insert(*i)).and_then(|i| original.get(i)) {
                Some(kept) => kept.clone(),
                None => {
                    // A second continuation of one line copies what it says, not what it is.
                    let mut fresh = line.from.and_then(|i| original.get(i)).map(copy_line)
                        .unwrap_or(Split { extra: Default::default(), category_id: None, amount: 0 });
                    fresh.extra.remove(subcategories::REFERENCE);
                    fresh
                }
            };
            if split.category_id != line.category_id {
                subcategories::set_child(&mut split, None);
            }
            split.category_id = line.category_id;
            split.amount = line.amount;
            split
        })
        .collect()
}

/// Keeps each identity or link value on the first line of `t` that has it. A client that copied a
/// line's object to its new lines would otherwise have two lines claim one bank row, provider
/// split or loan fact.
pub fn keep_unique(t: &mut Transaction) {
    for key in UNIQUE_PER_TRANSACTION {
        let mut seen: Vec<Value> = vec![];
        for s in &mut t.splits {
            let Some(value) = s.extra.get(*key).filter(|v| !v.is_null()) else { continue };
            if seen.contains(value) {
                s.extra.remove(*key);
            } else {
                seen.push(value.clone());
            }
        }
    }
}

/// The loan evidence a line or a header can own (loan-records.md, "One owner for each payment
/// and cost").
const LOAN_EVIDENCE: &[&str] = &[crate::loan_records::keys::LOAN_ALLOCATIONS, crate::loan_records::keys::LOAN_CHARGE];

/// Refuses an edit that would move or drop a transaction's loan evidence by reshaping its lines:
/// a header allocation whose whole transfer becomes split legs, or a line owning an allocation or
/// a cost that a collapse or a removal takes away. Moving that evidence needs 05's remap preview,
/// so until an editor offers it the edit is refused instead of silently moving or losing it.
/// Other edits (amount, payee, memo, category, a new category line beside a whole transfer) pass,
/// and so does adding evidence.
pub fn check_loan_lines(before: &Transaction, after: &Transaction) -> Result<(), String> {
    let present = |v: Option<&Value>| v.is_some_and(|v| !v.is_null());
    let refused = || Err(crate::t!("This entry records a loan payment, so its lines can't be split or combined here. Use Review payment lines on the payment in the loan's register."));
    for key in LOAN_EVIDENCE {
        if present(before.extra.get(*key)) {
            if !present(after.extra.get(*key)) {
                return refused();
            }
            if *key == crate::loan_records::keys::LOAN_ALLOCATIONS
                && before.transfer_account_id.is_some() && after.transfer_account_id.is_none()
            {
                return refused();
            }
        }
        for line in &before.splits {
            let Some(evidence) = line.extra.get(*key).filter(|v| !v.is_null()) else { continue };
            let leg = line.extra.get(LEG).filter(|v| !v.is_null());
            let kept = after.splits.iter().any(|s| {
                s.extra.get(*key) == Some(evidence) && leg.is_none_or(|leg| s.extra.get(LEG) == Some(leg))
            });
            if !kept {
                return refused();
            }
        }
    }
    Ok(())
}

/// A `legId` no line of `t` has: `lg-` and an opaque ID.
pub fn new_leg_id(t: &Transaction) -> String {
    loop {
        let candidate = format!("{LEG_PREFIX}{}", crate::budgets::new_id());
        if !t.splits.iter().any(|s| s.extra.get(LEG).and_then(Value::as_str) == Some(candidate.as_str())) {
            return candidate;
        }
    }
}

/// Name one legacy snapshot, once. Position is scoped to the immutable
/// source line inside that snapshot. Never compare offsets across versions.
pub(crate) fn legacy_id(post: &str, position: usize, line: &serde_json::Value) -> String {
    format!(
        "lg-origin-{}",
        crate::financial::operation_id(&serde_json::json!([post, position, line]))
    )
}

pub(crate) fn inherit_legacy(row: &mut Transaction, previous: &[Split]) {
    let unidentified = |l: &Split| {
        ![LEG, "id"].iter().any(|k| {
            l.extra
                .get(*k)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
        })
    };
    if previous.is_empty() || !previous.iter().any(unidentified) {
        return;
    }
    let mut used = HashSet::new();
    // Use a unique key on both sides of every pass. An ambiguous pair
    // cannot borrow a sibling's identity simply by appearing first.
    for pass in 0..3 {
        let signature = |line: &Split| match pass {
            0 => json!(line),
            1 => json!([line.amount, crate::ledger::transfer(line)]),
            _ => json!([
                line.category_id,
                line.extra.get("memo"),
                crate::ledger::transfer(line)
            ]),
        };
        let index = |lines: &[Split], old: bool| {
            let mut map = std::collections::HashMap::new();
            for (i, line) in lines.iter().enumerate() {
                if unidentified(line) && !(old && used.contains(&i)) {
                    map.entry(signature(line))
                        .and_modify(|index| *index = None)
                        .or_insert(Some(i));
                }
            }
            map
        };
        let original = index(previous, true);
        if original.is_empty() {
            break;
        }
        for (key, index) in index(&row.splits, false) {
            if let (Some(index), Some(Some(i))) = (index, original.get(&key)) {
                let id = legacy_id(&row.id, *i, &json!(previous[*i]));
                row.splits[index]
                    .extra
                    .insert(LEG.into(), Value::String(id));
                used.insert(*i);
            }
        }
    }
    // Equal historical occurrences have no content-based correspondence.
    // Allocate their names once from the common, immutable source snapshot.
    // Editors receive these names on the first write and keep them thereafter.
    for (index,line) in row.splits.iter_mut().enumerate() {
        if unidentified(line) && !used.contains(&index) {
            if let Some(old) = previous.get(index).filter(|s| unidentified(s)) {
                line.extra.insert(LEG.into(),json!(legacy_id(&row.id,index,&json!(old))));
            }
        }
    }
}

pub(crate) fn identify_saved_splits(before: &[Transaction], after: &mut [Transaction]) {
    let previous: std::collections::HashMap<_, _> = before.iter().map(|t| (&t.id, &t.splits)).collect();
    for t in after {
        if t.splits.is_empty() || t.extra.contains_key("scheduleId") {continue;}
        if let Some(old) = previous.get(&t.id) {
            if **old == t.splits {continue;}
            inherit_legacy(t, old);
        }
        for n in 0..t.splits.len() {
            if crate::sync_changes::split_key(&json!(t.splits[n])).is_none() { ensure_leg_id(t, n); }
        }
    }
}

/// A new or extended split needs durable line identities. Allocate only
/// at commit, once for the patch and its saved copy. Undo, redo, previews
/// and unrelated edits to legacy purchases leave the identities alone.
pub(crate) fn identify_new_splits(
    before: &[Transaction],
    after: &mut [Transaction],
    saved: &mut [Transaction],
    linked: bool,
) {
    use std::collections::HashMap;
    // Two peers can post one scheduled occurrence independently. It must
    // keep the identities supplied by its shared template.
    let eligible =
        |row: &Transaction| (row.splits.len()>1 || (linked&&!row.splits.is_empty())) && !row.extra.contains_key("scheduleId");
    if !saved.iter().any(eligible) {
        return;
    }
    let old: HashMap<_, _> = before
        .iter()
        .map(|t| (t.id.as_str(), &t.splits))
        .collect();
    let mut expanded: HashMap<_, _> = saved
        .iter_mut()
        .filter(|t| eligible(t) && old.get(t.id.as_str()).is_none_or(|lines| {
            let keyed = |s: &Split| [LEG, "id"].iter().any(|key| s.extra.get(*key)
                .and_then(Value::as_str).is_some_and(|key| !key.is_empty()));
            t.splits.len() > lines.len() || (t.splits != **lines && !lines.iter().all(keyed)) ||
                (lines.iter().all(keyed) && !t.splits.iter().all(keyed))
        }))
        .map(|t| (t.id.clone(), t))
        .collect();
    if expanded.is_empty() {
        return;
    }
    for row in after {
        let Some(saved) = expanded.remove(&row.id) else {
            continue;
        };
        if let Some(previous)=old.get(row.id.as_str()) { inherit_legacy(row,previous); }
        for index in 0..row.splits.len() {
            if !row.splits[index]
                .extra
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
            {
                // Two imports of the same source create one posting. Its original
                // line must also have one identity, independent of device-local
                // categorization. Lines added later still get fresh identities.
                if linked && !old.contains_key(row.id.as_str())
                    && (row.id.starts_with("bank:") || row.extra.contains_key("bankImportIds"))
                    && !row.splits[index].extra.contains_key(LEG) {
                    let id = crate::financial::operation_id(&json!(["bank-line", row.id, index]));
                    row.splits[index].extra.insert(LEG.into(), json!(format!("{LEG_PREFIX}{id}")));
                } else {
                    ensure_leg_id(row, index);
                }
            }
        }
        saved.splits.clone_from(&row.splits);
    }
}

/// The `legId` of `t`'s line at `index`, allocated now if it has none, for an edit whose new
/// durable reference needs it (05's loan evidence). None when there's no such line. Existing lines keep
/// their IDs. Never call this on load or while previewing an edit.
pub fn ensure_leg_id(t: &mut Transaction, index: usize) -> Option<String> {
    if let Some(id) = t.splits.get(index)?.extra.get(LEG).and_then(Value::as_str).filter(|id| !id.is_empty()) {
        return Some(id.to_owned());
    }
    let id = new_leg_id(t);
    t.splits[index].extra.insert(LEG.into(), json!(id));
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::purchase;

    fn line(extra: Value, category: &str, amount: i64) -> Split {
        Split { extra: serde_json::from_value(extra).unwrap(), category_id: Some(category.into()), amount }
    }

    fn receipt() -> Vec<Split> {
        vec![
            line(json!({"id":"ynab-sub-1","bankImportIds":["bank:1"],"memo":"first","subcategoryId":"sc-groceries","legId":"lg-a"}), "food", -4500),
            line(json!({"id":"ynab-sub-2","memo":"second","subcategoryId":"sc-coffee","reimburses":"e1","reimbursementDeposit":false}), "food", -500),
        ]
    }

    #[test]
    fn splitting_keeps_the_original_on_the_first_line_and_starts_new_lines_clean() {
        let original = vec![receipt().remove(0)];
        let split = rebuild(&original, [
            Line { from: Some(0), category_id: Some("food".into()), amount: -3000 },
            Line { from: None, category_id: Some("food".into()), amount: -1000 },
            Line { from: Some(0), category_id: Some("dining".into()), amount: -500 },
        ]);
        assert_eq!(split[0].extra.get("id"), Some(&json!("ynab-sub-1")));
        assert_eq!(split[0].extra.get("bankImportIds"), Some(&json!(["bank:1"])));
        assert_eq!(split[0].extra.get(subcategories::REFERENCE), Some(&json!("sc-groceries")), "same parent keeps its choice");
        assert!(split[1].extra.is_empty(), "a new line starts clean");
        // A second continuation of the same original copies what it says, not what it is.
        assert_eq!(split[2].extra.get("memo"), Some(&json!("first")));
        for key in LINE_LINKS.iter().chain([&subcategories::REFERENCE]) {
            assert!(split[2].extra.get(*key).is_none(), "{key} cloned to another line");
        }
    }

    #[test]
    fn collapsing_keeps_the_line_that_survives_even_when_the_first_was_removed() {
        let collapsed = rebuild(&receipt(), [Line { from: Some(1), category_id: Some("food".into()), amount: -5000 }]);
        assert_eq!(collapsed.len(), 1);
        assert_eq!(collapsed[0].extra.get("id"), Some(&json!("ynab-sub-2")));
        assert_eq!(collapsed[0].extra.get("reimburses"), Some(&json!("e1")));
        assert_eq!(collapsed[0].extra.get(subcategories::REFERENCE), Some(&json!("sc-coffee")));
        assert!(collapsed[0].extra.get("bankImportIds").is_none(), "the removed line's evidence isn't moved onto it");
        // Changing the surviving line's category drops the old parent's child.
        let moved = rebuild(&receipt(), [Line { from: Some(1), category_id: Some("dining".into()), amount: -5000 }]);
        assert!(moved[0].extra.get(subcategories::REFERENCE).is_none());
        assert_eq!(moved[0].extra.get("id"), Some(&json!("ynab-sub-2")));
    }

    #[test]
    fn reshaping_a_loan_payments_lines_is_refused_until_a_remap_is_reviewed() {
        let allocation = json!([{"version":1,"loanAccountId":"loan","kind":"installment","amount":45000,"dueDate":"2026-10-01"}]);
        // A whole transfer owning its allocation on the header.
        let mut whole = purchase();
        whole.transfer_account_id = Some("loan".into());
        whole.extra.insert("loanAllocations".into(), allocation.clone());
        whole.splits = vec![line(json!({}), "food", -45000)];
        // Editing the amount, memo or category, or adding a category line, keeps the owner.
        let mut edited = whole.clone();
        edited.splits = vec![line(json!({"memo":"car"}), "food", -40000), line(json!({}), "food", -5000)];
        assert!(check_loan_lines(&whole, &edited).is_ok());
        // Turning the whole transfer into split legs moves the header's allocation: refused.
        let mut legs = whole.clone();
        legs.transfer_account_id = None;
        legs.splits = vec![
            line(json!({"transferAccountId":"loan"}), "food", -39000),
            line(json!({}), "food", -6000),
        ];
        let message = check_loan_lines(&whole, &legs).unwrap_err();
        assert!(message.contains("loan payment"), "{message}");
        // Dropping the header allocation is refused too.
        let mut dropped = whole.clone();
        dropped.extra.remove("loanAllocations");
        assert!(check_loan_lines(&whole, &dropped).is_err());

        // A split transfer leg and its sibling cost: collapsing takes the cost away.
        let mut split = purchase();
        split.splits = vec![
            line(json!({"legId":"lg-p","transferAccountId":"loan","loanAllocations":allocation}), "food", -39000),
            line(json!({"legId":"lg-i","loanCharge":{"version":1,"loanAccountId":"loan","dueDate":"2026-10-01","source":"sibling","interest":6000,"fees":0,"escrow":0,"unclassified":0}}), "food", -6000),
        ];
        let mut collapsed = split.clone();
        collapsed.splits.truncate(1);
        collapsed.splits[0].amount = -45000;
        assert!(check_loan_lines(&split, &collapsed).is_err());
        // Reordering the lines keeps every owner.
        let mut reordered = split.clone();
        reordered.splits.reverse();
        assert!(check_loan_lines(&split, &reordered).is_ok());
        // A transaction without loan evidence is never refused, and adding evidence is fine.
        let plain = purchase();
        assert!(check_loan_lines(&plain, &whole).is_ok());
    }

    #[test]
    fn identity_cloned_to_every_line_stays_on_the_first_and_leg_ids_are_allocated_once() {
        let mut t = purchase();
        let first = receipt().remove(0);
        t.splits = vec![first.clone(), first.clone(), first];
        keep_unique(&mut t);
        assert_eq!(t.splits[0].extra.get("id"), Some(&json!("ynab-sub-1")));
        for s in &t.splits[1..] {
            assert!(["id", LEG, "bankImportIds"].iter().all(|k| s.extra.get(*k).is_none()));
            assert_eq!(s.extra.get("memo"), Some(&json!("first")), "what the line says stays");
        }
        // Repayment lines of one deposit all name their expense.
        let mut deposit = purchase();
        deposit.splits = vec![receipt().remove(1), receipt().remove(1)];
        keep_unique(&mut deposit);
        assert!(deposit.splits.iter().all(|s| s.extra.get("reimburses") == Some(&json!("e1"))));

        assert_eq!(ensure_leg_id(&mut t, 0).as_deref(), Some("lg-a"), "an existing legId is kept");
        let new = ensure_leg_id(&mut t, 1).unwrap();
        assert!(new.starts_with(LEG_PREFIX) && new.len() > LEG_PREFIX.len());
        assert_eq!(ensure_leg_id(&mut t, 1).unwrap(), new, "allocated once");
        assert!(t.splits[2].extra.get(LEG).is_none(), "nothing else is backfilled");
        assert!(ensure_leg_id(&mut t, 9).is_none());
    }
}
