//! The payees as the Payees page and the payee pickers list them (`payees`): every name in use,
//! how often and when it was last used, the category its latest one-line transaction used and its
//! saved default; and, for one payee, its total, its latest transactions as the register orders
//! them and what renaming it would change. Worked out once, so every app lists the same.
use crate::domain::{self, Budget, Split, Transaction};
use crate::payee_choice::{latest_first, listed, ordinary, saved_default, UNASSIGNED};
use crate::subcategories::{Index, Lines};
use crate::ledger;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// How many of a payee's transactions its detail lists when the read doesn't say.
pub const RECENT: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Payees {
    /// Names with transactions or a saved record, most used first (then by name, ignoring case);
    /// then the names found only in split lines, schedules or payee rules, by name.
    pub payees: Vec<PayeeRow>,
    /// The payee asked for, if any.
    pub detail: Option<PayeeDetail>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayeeRow {
    pub name: String,
    /// Its transactions, transfers left out, and the latest one's date (none without any).
    pub count: usize,
    pub last: Option<String>,
    /// What its latest one-line transaction outside a transfer chose (latest as the editors read
    /// it, `payee_choice::latest_first`): a category's id, `UNASSIGNED` for money in or taken from
    /// Unassigned on purpose, or "" for spending still waiting for a category. None when no such
    /// transaction says.
    pub last_used: Option<String>,
    /// Its saved default: the first saved record with a default the editors would fill in
    /// (`payee_choice::saved_default`: `UNASSIGNED`, or a category that still exists and is
    /// neither a placeholder nor a payment category).
    pub default_category: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayeeDetail {
    pub name: String,
    /// The transactions with exactly this payee, transfers included, and what they add up to.
    pub count: usize,
    pub total: i64,
    /// The latest of them, newest first as the register lists them.
    pub recent: Vec<RecentLine>,
    pub usage: Usage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentLine {
    pub transaction_id: String,
    pub date: String,
    pub account_id: String,
    /// How many lines it has.
    pub lines: usize,
    /// Its first line's category, and for a one-line transaction the subcategory that holds.
    pub category_id: Option<String>,
    pub subcategory_id: Option<String>,
    /// Its first line is Unassigned's, or spending that needs a category (`ledger::needs_category`).
    pub unassigned: bool,
    pub needs_category: bool,
    pub amount: i64,
}

/// What renaming the payee would change: transactions and schedules with it as their payee or a
/// line's, and payee rules that give it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub transactions: usize,
    pub schedules: usize,
    pub rules: usize,
}

/// A line with no category is Unassigned's when it brings money into the budget, or takes it
/// out on purpose (`ledger::explicitly_unassigned`); one that moves nothing across the budget's
/// edge only when marked so. A line with a category or a transfer of its own isn't.
fn unassigned(on_budget: &HashSet<&str>, t: &Transaction, s: &Split) -> bool {
    if s.category_id.as_deref().is_some_and(|c| !c.is_empty()) || ledger::transfer(s).is_some() {
        return false;
    }
    let here = on_budget.contains(t.account_id.as_str());
    let amount = match t.transfer_account_id.as_deref() {
        None if here => Some(s.amount),
        None => None,
        Some(other) if on_budget.contains(other) == here => None,
        Some(_) if here => Some(s.amount),
        Some(_) => Some(-s.amount),
    };
    match amount {
        Some(amount) => amount >= 0 || ledger::explicitly_unassigned(t, s),
        None => s.extra.get("unassigned").and_then(Value::as_bool) == Some(true),
    }
}

/// A line's own payee, when it has one.
fn line_payee(s: &Value) -> Option<&str> {
    s.get("payee").and_then(Value::as_str)
}
fn records<'a>(b: &'a Budget, key: &str) -> impl Iterator<Item = &'a Value> {
    b.extra.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn on_budget(b: &Budget) -> HashSet<&str> {
    b.accounts.iter().filter(|a| a.on_budget()).map(|a| a.id.as_str()).collect()
}
/// The scheduled transactions.
fn schedules(b: &Budget) -> Vec<&Value> {
    records(b, "schedules").map(|s| &s["transaction"]).collect()
}

#[derive(Default)]
struct Used<'a> {
    count: usize,
    last: Option<&'a str>,
    /// The latest one-line transaction and where it is in the list.
    chose: Option<(usize, &'a Transaction)>,
}

/// Every payee, and `payee`'s detail with its latest `recent` transactions.
pub fn read(b: &Budget, payee: Option<&str>, recent: usize) -> Payees {
    let on_budget = on_budget(b);
    let mut order: Vec<&str> = vec![];
    let mut used: HashMap<&str, Used> = HashMap::new();
    for (i, t) in b.transactions.iter().enumerate() {
        let name = t.payee.trim();
        if name.is_empty() || t.transfer_account_id.is_some() {
            continue;
        }
        let u = used.entry(name).or_insert_with(|| {
            order.push(name);
            Used::default()
        });
        u.count += 1;
        if u.last.is_none_or(|last| t.date.as_str() >= last) {
            u.last = Some(&t.date);
        }
        // Whatever order they come in, a later split doesn't hide the latest one-line choice.
        let [only] = t.splits.as_slice() else { continue };
        if ledger::transfer(only).is_some() || u.chose.is_some_and(|latest| latest_first(&latest, &(i, t)).is_lt()) {
            continue;
        }
        u.chose = Some((i, t));
    }
    let chose = |t: &Transaction| match t.splits[0].category_id.as_deref().filter(|c| !c.is_empty()) {
        Some(id) => id.to_owned(),
        None if unassigned(&on_budget, t, &t.splits[0]) => UNASSIGNED.to_owned(),
        None => String::new(),
    };
    let ordinary = ordinary(b);
    let mut defaults: HashMap<&str, &str> = HashMap::new();
    for p in records(b, "payees") {
        let Some(name) = listed(p) else { continue };
        used.entry(name).or_insert_with(|| {
            order.push(name);
            Used::default()
        });
        if let Some(category) = saved_default(p, &ordinary) {
            defaults.entry(name).or_insert(category);
        }
    }
    let mut payees: Vec<PayeeRow> = order
        .iter()
        .map(|name| {
            let u = &used[name];
            PayeeRow {
                name: (*name).to_owned(),
                count: u.count,
                last: u.last.map(str::to_owned),
                last_used: u.chose.map(|(_, t)| chose(t)),
                default_category: defaults.get(name).map(|c| (*c).to_owned()),
            }
        })
        .collect();
    payees.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then_with(|| a.name.cmp(&b.name)));

    // Names nothing above lists: in split lines, schedules and payee rules only.
    let schedules = schedules(b);
    let lines = b.transactions.iter().flat_map(|t| &t.splits).filter_map(|s| s.extra.get("payee").and_then(Value::as_str));
    let named = schedules.iter().filter_map(|t| t["payee"].as_str()).chain(records(b, "payeeRules").filter_map(|r| r["payee"].as_str()));
    let mut others: Vec<&str> = lines.chain(named).map(str::trim).filter(|n| !n.is_empty() && !used.contains_key(n)).collect();
    others.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    others.dedup();
    payees.extend(others.into_iter().map(|name| PayeeRow { name: name.to_owned(), count: 0, last: None, last_used: None, default_category: None }));

    Payees { payees, detail: payee.map(|name| detail(b, name, recent)) }
}

/// One payee: its total, its latest `recent` transactions and what renaming it would change.
pub fn detail(b: &Budget, name: &str, recent: usize) -> PayeeDetail {
    let on_budget = on_budget(b);
    let schedules = schedules(b);
    let mut matching: Vec<&Transaction> = b.transactions.iter().filter(|t| t.payee == name).collect();
    let (count, total) = (matching.len(), matching.iter().map(|t| t.amount).sum());
    domain::sort_newest_first(&mut matching);
    let (index, lines) = (Index::new(b), Lines::new(b));
    let recent = matching
        .iter()
        .take(recent)
        .map(|t| {
            let first = t.splits.first();
            RecentLine {
                transaction_id: t.id.clone(),
                date: t.date.clone(),
                account_id: t.account_id.clone(),
                lines: t.splits.len(),
                category_id: first.and_then(|s| s.category_id.clone()).filter(|c| !c.is_empty()),
                subcategory_id: match t.splits.as_slice() {
                    [only] => index.line_child(&lines, t, only).map(|d| d.id.clone()),
                    _ => None,
                },
                unassigned: first.is_some_and(|s| unassigned(&on_budget, t, s)),
                needs_category: first.is_some_and(|s| ledger::needs_category(b, t, s)),
                amount: t.amount,
            }
        })
        .collect();
    let has_line = |splits: Option<&Vec<Value>>| splits.into_iter().flatten().any(|s| line_payee(s) == Some(name));
    let usage = Usage {
        transactions: b.transactions.iter().filter(|t| t.payee == name || t.splits.iter().any(|s| s.extra.get("payee").and_then(Value::as_str) == Some(name))).count(),
        schedules: schedules.iter().filter(|t| t["payee"].as_str() == Some(name) || has_line(t["splits"].as_array())).count(),
        rules: records(b, "payeeRules").filter(|r| r["payee"].as_str() == Some(name)).count(),
    };
    PayeeDetail { name: name.to_owned(), count, total, recent, usage }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{purchase, sample};
    use serde_json::json;

    fn bought(id: &str, date: &str, payee: &str, category: Option<&str>, amount: i64) -> Transaction {
        let mut t = purchase();
        (t.id, t.date, t.account_id, t.payee, t.amount) = (id.into(), date.into(), "cash".into(), payee.into(), amount);
        (t.splits[0].category_id, t.splits[0].amount) = (category.map(Into::into), amount);
        t
    }
    fn lines(t: &mut Transaction, lines: Value) {
        t.splits = serde_json::from_value(lines).unwrap();
    }
    fn names(p: &Payees) -> Vec<(&str, usize)> {
        p.payees.iter().map(|r| (r.name.as_str(), r.count)).collect()
    }

    #[test]
    fn payees_are_the_most_used_first_by_name_whatever_the_case_and_names_used_only_elsewhere_last() {
        let mut b = sample();
        b.transactions = vec![
            bought("1", "2026-10-01", "shop", Some("food"), -100),
            bought("2", "2026-10-02", "Bakery", Some("food"), -100),
            bought("3", "2026-10-03", "Zebra", Some("food"), -100),
            bought("4", "2026-10-04", " Bakery ", Some("food"), -100),
            bought("5", "2026-10-05", "apple", Some("food"), -100),
        ];
        // A transfer isn't a payee's; a line's own payee is listed after the rest, as are a
        // schedule's and a rule's (not a schedule's lines').
        let mut moved = bought("6", "2026-10-06", "Savings move", None, -100);
        moved.transfer_account_id = Some("card".into());
        let mut split = bought("7", "2026-10-07", "Bakery", Some("food"), -300);
        lines(&mut split, json!([{"categoryId": "food", "amount": -100, "payee": "Line payee"}, {"categoryId": "food", "amount": -200}]));
        b.transactions.extend([moved, split]);
        b.extra.insert("payees".into(), json!([{"name": "Zed", "categoryId": "food"}, {"name": "saved"}, {"name": "Gone", "deleted": true}, {"name": "apple"}]));
        b.extra.insert("schedules".into(), json!([{"id": "s", "transaction": {"payee": "Rent co", "splits": [{"categoryId": "food", "amount": -1, "payee": "Landlord"}]}}]));
        b.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "AMZN", "payee": "amazon"}, {"id": "r2", "match": "ZED", "payee": "Zed"}]));
        let p = read(&b, None, RECENT);
        assert_eq!(names(&p), [("Bakery", 3), ("apple", 1), ("shop", 1), ("Zebra", 1), ("saved", 0), ("Zed", 0),
            ("amazon", 0), ("Line payee", 0), ("Rent co", 0)]);
        assert_eq!((p.payees[0].last.as_deref(), p.payees[4].last.as_deref(), &p.detail), (Some("2026-10-07"), None, &None));
    }

    #[test]
    fn a_payees_last_choice_is_its_latest_one_line_transactions_and_its_default_the_first_saved_that_still_exists() {
        let mut b = sample();
        let mut later = bought("c2", "2026-10-05", "Corner", Some("food"), -300);
        lines(&mut later, json!([{"categoryId": "payment", "amount": -100}, {"categoryId": "food", "amount": -200}]));
        b.transactions = vec![
            bought("c1", "2026-10-01", "Corner", Some("food"), -100),
            later,
            bought("u", "2026-10-02", "Unknown", None, -100),
            bought("p", "2026-10-03", "Pay", None, 5_000),
            bought("m2", "2026-10-04", "Mixed", None, -100),
            bought("m1", "2026-10-02", "Mixed", Some("food"), -100),
        ];
        b.extra.insert("payees".into(), json!([
            {"name": "Corner", "categoryId": "deleted-long-ago"}, {"name": "Corner", "categoryId": "food"}, {"name": "Corner", "categoryId": "payment"},
            {"name": "Pay", "categoryId": UNASSIGNED}
        ]));
        let p = read(&b, None, RECENT);
        let row = |name: &str| p.payees.iter().find(|r| r.name == name).unwrap();
        // A later split doesn't hide the one-line choice before it.
        assert_eq!((row("Corner").last_used.as_deref(), row("Corner").last.as_deref()), (Some("food"), Some("2026-10-05")));
        // Spending still waiting for a category, money into Unassigned, whatever order they're saved in.
        assert_eq!((row("Unknown").last_used.as_deref(), row("Pay").last_used.as_deref(), row("Mixed").last_used.as_deref()), (Some(""), Some(UNASSIGNED), Some("")));
        assert_eq!((row("Corner").default_category.as_deref(), row("Pay").default_category.as_deref(), row("Mixed").default_category.as_deref()),
            (Some("food"), Some(UNASSIGNED), None));
    }

    #[test]
    fn a_default_the_editor_wouldnt_fill_in_isnt_listed_as_the_payees_default() {
        let mut b = sample();
        b.categories.push(crate::domain::Category { id: "unc".into(), name: "Uncategorized".into(), group: "Imported".into(),
            target: 0, extra: Default::default() });
        // A payment category, then a placeholder: neither is a default an editor fills in, so the
        // ordinary one after them is the payee's, as `payeeChoices` has it.
        b.extra.insert("payees".into(), json!([
            {"name": "Card bill", "categoryId": "payment"}, {"name": "Imported", "categoryId": "unc"},
            {"name": "Both", "categoryId": "payment"}, {"name": "Both", "categoryId": "food"}
        ]));
        let p = read(&b, None, RECENT);
        let default = |name: &str| p.payees.iter().find(|r| r.name == name).unwrap().default_category.as_deref();
        assert_eq!((default("Card bill"), default("Imported"), default("Both")), (None, None, Some("food")));
        let editor = crate::payee_choice::projection(&b);
        let suggested = |name: &str| crate::payee_choice::lookup(&editor, crate::payee_choice::BUDGET_CONTEXT, crate::payee_choice::Direction::Outflow, name)
            .map(|c| c.category_id.as_str());
        assert_eq!((suggested("Card bill"), suggested("Imported"), suggested("Both")), (None, None, Some("food")));
    }

    #[test]
    fn of_two_on_the_same_day_the_last_choice_is_the_one_added_later_as_the_editor_reads_it() {
        let mut b = sample();
        let mut added_later = bought("later", "2026-10-03", "Corner", Some("food"), -100);
        added_later.set_created_at("2026-10-03T12:00:00.000Z");
        let mut added_first = bought("first", "2026-10-03", "Corner", None, 5_000);
        added_first.set_created_at("2026-10-03T09:00:00.000Z");
        // Saved later in the list, but added first: the one added later is the latest.
        b.transactions = vec![added_later, added_first];
        let last_used = |b: &Budget| read(b, None, RECENT).payees[0].last_used.clone();
        assert_eq!(last_used(&b).as_deref(), Some("food"));
        let editor = crate::payee_choice::projection(&b);
        let suggested = crate::payee_choice::lookup(&editor, crate::payee_choice::BUDGET_CONTEXT, crate::payee_choice::Direction::Inflow, "Corner");
        assert_eq!(suggested.map(|c| c.category_id.as_str()), Some("food"));
        // Without the times, later in the list is later.
        for t in &mut b.transactions {
            t.extra.remove("createdAt");
        }
        assert_eq!(last_used(&b).as_deref(), Some(UNASSIGNED));
    }

    #[test]
    fn a_payees_detail_has_its_total_its_latest_as_the_register_lists_them_and_what_a_rename_changes() {
        let mut b = sample();
        let mut split = bought("split", "2026-10-05", "Corner", Some("food"), -300);
        lines(&mut split, json!([{"categoryId": "food", "amount": -100}, {"categoryId": null, "amount": -200, "payee": "Corner"}]));
        let mut other = bought("other", "2026-10-06", "Elsewhere", Some("food"), -50);
        lines(&mut other, json!([{"categoryId": "food", "amount": -50, "payee": "Corner"}]));
        b.transactions = vec![bought("b", "2026-10-03", "Corner", Some("food"), -100), split, other, bought("a", "2026-10-03", "Corner", None, -100)];
        for (i, at) in [(0, "2026-10-03T10:00:00Z"), (3, "2026-10-03T09:00:00Z")] {
            b.transactions[i].extra.insert("createdAt".into(), json!(at));
        }
        b.transactions.push(bought("old", "2026-09-01", "Corner", Some("food"), -1_000));
        b.extra.insert("schedules".into(), json!([
            {"id": "s1", "transaction": {"payee": "Corner", "splits": [{"categoryId": "food", "amount": -1}]}},
            {"id": "s2", "transaction": {"payee": "Rent", "splits": [{"categoryId": "food", "amount": -1, "payee": "Corner"}]}},
            {"id": "s3", "transaction": {"payee": "Rent", "splits": [{"categoryId": "food", "amount": -1}]}}
        ]));
        b.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "CORNER", "payee": "Corner"}, {"id": "r2", "match": "X", "payee": "Elsewhere"}]));
        let d = read(&b, Some("Corner"), 3).detail.unwrap();
        assert_eq!((d.count, d.total), (4, -1_500));
        let mut corner: Vec<&Transaction> = b.transactions.iter().filter(|t| t.payee == "Corner").collect();
        domain::sort_newest_first(&mut corner);
        let ids: Vec<&str> = d.recent.iter().map(|r| r.transaction_id.as_str()).collect();
        assert_eq!(ids, corner.iter().take(3).map(|t| t.id.as_str()).collect::<Vec<_>>());
        assert_eq!(ids, ["split", "b", "a"]);
        let (split, plain, unknown) = (&d.recent[0], &d.recent[1], &d.recent[2]);
        assert_eq!((split.lines, split.category_id.as_deref(), split.subcategory_id.as_deref(), split.amount), (2, Some("food"), None, -300));
        assert_eq!((plain.category_id.as_deref(), plain.unassigned, plain.needs_category), (Some("food"), false, false));
        assert_eq!((unknown.category_id.as_deref(), unknown.unassigned, unknown.needs_category), (None, false, true));
        // Its transactions and their lines, schedules and their lines, and its rules.
        assert_eq!(d.usage, Usage { transactions: 5, schedules: 2, rules: 1 });
        // A name nothing uses has an empty detail.
        let none = read(&b, Some("Nobody"), RECENT).detail.unwrap();
        assert_eq!((none.count, none.total, none.recent.len(), none.usage), (0, 0, 0, Usage::default()));
    }

    #[test]
    fn the_read_takes_a_payee_and_how_many_recent() {
        let mut b = sample();
        b.transactions = vec![bought("1", "2026-10-01", "Shop", Some("food"), -100), bought("2", "2026-10-02", "Shop", Some("food"), -100)];
        let all = crate::commands::read(&b, "payees", &json!({})).unwrap();
        assert_eq!(all["payees"][0], json!({"name": "Shop", "count": 2, "last": "2026-10-02", "lastUsed": "food", "defaultCategory": null}));
        assert_eq!(all["detail"], Value::Null);
        let one = crate::commands::read(&b, "payees", &json!({"payee": "Shop", "recent": 1})).unwrap();
        assert_eq!(one["detail"]["recent"], json!([{"transactionId": "2", "date": "2026-10-02", "accountId": "cash", "lines": 1, "categoryId": "food",
            "subcategoryId": null, "unassigned": false, "needsCategory": false, "amount": -100}]));
        assert_eq!(one["detail"]["usage"], json!({"transactions": 2, "schedules": 0, "rules": 0}));
        // Without the list, for a page that has it: the same detail.
        let alone = crate::commands::read(&b, "payees", &json!({"payee": "Shop", "recent": 1, "list": false})).unwrap();
        assert_eq!(alone, json!({"payees": [], "detail": one["detail"]}));
    }
}
