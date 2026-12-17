//! Thin adapters for reads other search agents own, so the engine runs end to end before their
//! branches merge. Each becomes a call into the owner's module at merge; nothing here is a
//! second implementation to keep.
//!
//! - `matching`: transaction membership and matched lines, standing in for the matcher agent's
//!   `ResolvedQuery` (`search::matcher`). Plan section 4, "Receipts": every word must match one
//!   line's own fields together with the receipt's shared fields; amounts match a receipt or a
//!   line by magnitude; chips narrow.
//!
//! The Needs-a-category chip reads the shared set (`attention::needs_category`, through
//! `answers::Caches`), so its transactions and lines are the check-in's, widget's, Budget's and
//! register's.
use super::contract::{FilterChip, MatchedField};
use super::index::{BudgetIndex, TxEntry};
use super::text;
use crate::domain::Transaction;
use serde_json::Value;
use std::collections::HashMap;

/// The shared Needs-a-category set by transaction id: the line ordinals that need one.
pub type NeedsLines<'a> = HashMap<&'a str, Vec<u32>>;

/// `needs` as a lookup for the chip.
pub fn needs_lines(needs: &crate::attention::NeedsCategory) -> NeedsLines<'_> {
    needs.transactions.iter().map(|t| (t.transaction_id.as_str(), t.lines.iter().map(|l| l.ordinal as u32).collect())).collect()
}

/// A query term: folded words, and any that read as an amount in the budget's format.
#[derive(Clone, Debug, Default)]
pub struct Terms {
    pub words: Vec<String>,
    /// Hundredths, by magnitude, of each word that reads as an amount.
    pub amounts: Vec<Option<i64>>,
}

impl Terms {
    pub fn new(units: &[String], decimal: &str) -> Self {
        let amounts = units.iter().map(|u| amount(u, decimal)).collect();
        Terms { words: units.to_vec(), amounts }
    }
    pub fn has_amount(&self) -> bool {
        self.amounts.iter().any(Option::is_some)
    }
}

/// A folded word as an amount in hundredths: "54.20" (or "54,20" in a comma budget), "54", "-54".
/// Group separators are accepted only in groups of three ("1,234.50"; "25.000" in a dot-grouped
/// budget is 25,000).
pub fn amount(word: &str, decimal: &str) -> Option<i64> {
    let w = word.trim_start_matches('-');
    if w.is_empty() || !w.chars().next()?.is_ascii_digit() {
        return None;
    }
    let (sep, group) = if decimal == "," { (',', '.') } else { ('.', ',') };
    let (whole, frac) = match w.rsplit_once(sep) {
        Some((a, b)) if b.len() <= 2 && !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => (a, b),
        Some(_) => return None,
        None => (w, ""),
    };
    let parts: Vec<&str> = whole.split(group).collect();
    if parts.len() > 1 && (parts[0].is_empty() || parts[0].len() > 3 || parts[1..].iter().any(|p| p.len() != 3)) {
        return None;
    }
    let digits: String = parts.concat();
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) || digits.len() > 13 {
        return None;
    }
    let units: i64 = digits.parse().ok()?;
    let cents: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        _ => frac.parse().ok()?,
    };
    Some(units * 100 + cents)
}

/// One matching transaction: which lines matched (all of them when the receipt's shared fields
/// alone matched) and the field the first word matched.
#[derive(Clone, Debug)]
pub struct Matched {
    pub pos: u32,
    pub lines: Vec<u32>,
    pub field: MatchedField,
}

/// Whether the chips admit `t`, and which lines they leave (None: every line).
fn chips(t: &Transaction, filters: &[FilterChip], needs: Option<&NeedsLines>) -> Option<Option<Vec<u32>>> {
    let mut lines: Option<Vec<u32>> = None;
    let mut narrow = |keep: Vec<u32>| {
        lines = Some(match lines.take() {
            Some(old) => old.into_iter().filter(|l| keep.contains(l)).collect(),
            None => keep,
        });
    };
    for f in filters {
        match f {
            FilterChip::DateRange { from, to } => {
                if t.date.as_str() < from.as_str() || t.date.as_str() > to.as_str() {
                    return None;
                }
            }
            FilterChip::Account { account_id } => {
                let peer = t.splits.iter().any(|s| crate::ledger::transfer(s) == Some(account_id.as_str()));
                if t.account_id != *account_id && !peer {
                    return None;
                }
            }
            FilterChip::Category { category_id, subcategory_id, plain } => {
                let keep: Vec<u32> = t
                    .splits
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.category_id.as_deref() == Some(category_id.as_str()))
                    .filter(|(_, s)| {
                        let child = crate::subcategories::child_of(s);
                        match (subcategory_id, plain) {
                            (Some(id), _) => child == Some(id.as_str()),
                            (None, true) => child.is_none(),
                            (None, false) => true,
                        }
                    })
                    .map(|(i, _)| i as u32)
                    .collect();
                if keep.is_empty() {
                    return None;
                }
                narrow(keep);
            }
            FilterChip::PayeeIs { payee } => {
                let keep: Vec<u32> = (0..t.splits.len() as u32).filter(|&i| crate::ledger::split_payee(t, &t.splits[i as usize]) == payee).collect();
                if t.payee != *payee && keep.is_empty() {
                    return None;
                }
                if t.payee != *payee {
                    narrow(keep);
                }
            }
            FilterChip::Inflow => {
                if t.amount <= 0 {
                    return None;
                }
            }
            FilterChip::Outflow => {
                if t.amount >= 0 {
                    return None;
                }
            }
            FilterChip::Split => {
                if t.splits.len() < 2 {
                    return None;
                }
            }
            FilterChip::Transfer => {
                let keep: Vec<u32> = (0..t.splits.len() as u32).filter(|&i| crate::ledger::transfer(&t.splits[i as usize]).is_some()).collect();
                if keep.is_empty() && t.transfer_account_id.is_none() {
                    return None;
                }
                if !keep.is_empty() {
                    narrow(keep);
                }
            }
            FilterChip::NeedsCategory => {
                // Without the shared set (its read failed) the chip matches nothing.
                let keep = needs.and_then(|n| n.get(t.id.as_str()))?;
                narrow(keep.clone());
            }
            FilterChip::Unapproved => {
                if t.extra.get("approved").and_then(Value::as_bool) != Some(false) {
                    return None;
                }
            }
            FilterChip::Flagged => {
                let flagged = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|f| !f.is_empty());
                if !flagged(t.extra.get("flag")) {
                    return None;
                }
            }
        }
    }
    Some(lines)
}

/// Where one word matched in a receipt's shared fields.
fn shared_field(e: &TxEntry, word: &str, amount: Option<i64>, t: &Transaction, imported: bool) -> Option<MatchedField> {
    let q = std::slice::from_ref(&word.to_owned()).to_vec();
    if text::contains_all(&e.payee, &q) {
        return Some(MatchedField::Payee);
    }
    if imported && e.imported.as_ref().is_some_and(|p| text::contains_all(p, &q)) {
        return Some(MatchedField::Payee);
    }
    if text::contains_all(&e.memo, &q) {
        return Some(MatchedField::Memo);
    }
    if text::contains_all(&e.account, &q) {
        return Some(MatchedField::Account);
    }
    if amount.is_some_and(|a| a == t.amount.abs()) {
        return Some(MatchedField::Amount);
    }
    if t.date.contains(word) && word.len() >= 4 {
        return Some(MatchedField::Date);
    }
    None
}

fn line_field(e: &TxEntry, line: usize, word: &str, amount: Option<i64>, t: &Transaction) -> Option<MatchedField> {
    let l = &e.lines[line];
    let q = vec![word.to_owned()];
    let has = |s: Option<&str>| s.is_some_and(|s| text::contains_all(s, &q));
    if has(l.payee.as_deref()) {
        return Some(MatchedField::Payee);
    }
    if has(l.memo.as_deref()) || has(l.leg_memo.as_deref()) {
        return Some(MatchedField::Memo);
    }
    if has(l.category.as_deref()) {
        return Some(MatchedField::Category);
    }
    if has(l.peer.as_deref()) {
        return Some(MatchedField::Account);
    }
    if amount.is_some_and(|a| a == t.splits[line].amount.abs()) {
        return Some(MatchedField::Amount);
    }
    None
}

/// Every saved transaction the words and chips match, in index order. `imported` searches the
/// bank's payee text for clients that show it. With no words, the chips alone decide.
pub fn matching(index: &BudgetIndex, terms: &Terms, filters: &[FilterChip], needs: Option<&NeedsLines>, imported: bool, mut cancelled: impl FnMut() -> bool) -> Option<Vec<Matched>> {
    let mut out = vec![];
    for (n, e) in index.transactions.iter().enumerate() {
        if n % 4096 == 0 && cancelled() {
            return None;
        }
        let t = index.tx(e);
        let Some(allowed) = chips(t, filters, needs) else { continue };
        if terms.words.is_empty() {
            if !filters.is_empty() {
                out.push(Matched { pos: e.pos, lines: allowed.unwrap_or_default(), field: MatchedField::Text });
            }
            continue;
        }
        // A line matches when every word is in its own fields or the receipt's shared ones.
        let candidates: Vec<u32> = allowed.clone().unwrap_or_else(|| (0..e.lines.len() as u32).collect());
        let mut lines = vec![];
        let mut first = None;
        for &l in &candidates {
            let mut field = None;
            let ok = terms.words.iter().zip(&terms.amounts).all(|(w, a)| {
                let f = line_field(e, l as usize, w, *a, t).or_else(|| shared_field(e, w, *a, t, imported));
                field = field.or(f);
                f.is_some()
            });
            if ok {
                lines.push(l);
                first = first.or(field);
            }
        }
        // A receipt with no lines (or none left by chips) matches on its shared fields alone.
        if candidates.is_empty() {
            let mut field = None;
            let ok = terms.words.iter().zip(&terms.amounts).all(|(w, a)| {
                let f = shared_field(e, w, *a, t, imported);
                field = field.or(f);
                f.is_some()
            });
            if ok {
                first = field;
            }
        }
        if let Some(field) = first {
            // Matched by the receipt's own fields on every line: no particular lines to show.
            let all_lines = lines.len() == e.lines.len() && allowed.is_none() && terms.words.iter().zip(&terms.amounts).all(|(w, a)| shared_field(e, w, *a, t, imported).is_some());
            out.push(Matched { pos: e.pos, lines: if all_lines { vec![] } else { lines }, field });
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::contract::BudgetIdentity;
    use std::sync::Arc;

    #[test]
    fn amounts_read_in_the_budget_format_and_never_guess() {
        assert_eq!(amount("54.20", "."), Some(5420));
        assert_eq!(amount("54,20", ","), Some(5420));
        assert_eq!(amount("25.000", ","), Some(2_500_000));
        assert_eq!(amount("1,234.5", "."), Some(123_450));
        assert_eq!(amount("-72.40", "."), Some(7240));
        assert_eq!(amount("12,34", "."), None, "a comma in a dot budget is a group of three or nothing");
        assert_eq!(amount("03/04", "."), None);
        assert_eq!(amount("maple", "."), None);
    }

    #[test]
    fn a_line_matches_with_its_own_fields_and_the_receipts_shared_ones() {
        let index = BudgetIndex::build(Arc::new(crate::search::tests::sample()), BudgetIdentity::default());
        let needs = crate::attention::needs_category(&index.budget, "2026-12-17").unwrap();
        let lines = needs_lines(&needs);
        let find = |q: &str, filters: &[FilterChip]| -> Vec<(String, Vec<u32>)> {
            let units = text::units(&text::fold(q));
            matching(&index, &Terms::new(&units, "."), filters, Some(&lines), true, || false)
                .unwrap()
                .into_iter()
                .map(|m| (index.budget.transactions[m.pos as usize].id.clone(), m.lines))
                .collect()
        };
        // Split amount 54.20 finds the grocery line of the mixed receipt.
        assert_eq!(find("54.20", &[]), vec![("mixed".into(), vec![0])]);
        // Receipt amount 72.40 plus Groceries finds the purchase.
        let groceries = FilterChip::Category { category_id: "food".into(), subcategory_id: None, plain: false };
        assert_eq!(find("72.40", std::slice::from_ref(&groceries)), vec![("mixed".into(), vec![0])]);
        // A split amount of 18.20 plus Groceries finds nothing.
        assert!(find("18.20", &[groceries]).is_empty());
        // Savings · Reserve matches the 30 leg within a movement of 50.
        assert_eq!(find("savings reserve", &[]), vec![("legs".into(), vec![1])]);
        // A memo with Arabic marks matches its bare spelling.
        assert_eq!(find("بقالة", &[]), vec![("small".into(), vec![])]);
        // Every word must match, in any order.
        assert_eq!(find("market maple", &[]).len(), 3);
        assert!(find("maple vault", &[]).is_empty());
        // The Needs-a-category chip keeps the shared read's transactions and lines, no others.
        let chip: Vec<(String, Vec<u32>)> = find("", &[FilterChip::NeedsCategory]);
        let shared: Vec<(String, Vec<u32>)> = needs.transactions.iter().map(|t| (t.transaction_id.clone(), t.lines.iter().map(|l| l.ordinal as u32).collect())).collect();
        let sorted = |mut v: Vec<(String, Vec<u32>)>| { v.sort(); v };
        assert_eq!(sorted(chip), sorted(shared));
    }
}
