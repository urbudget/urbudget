//! The category an editor fills in for a payee: one answer for every editor on every platform
//! (B01, B04). The desktop's inline and full editors, the iPhone's transaction and schedule
//! editors and Android's transaction dialog all read this projection, worked out once for a
//! budget revision, and look a payee up in it. None of them works a suggestion out on its own.
//!
//! For each eligible account context (`budget`: an account on the budget, outside a transfer),
//! each direction and each payee as `workflows::normalize_payee` reads it, the projection holds
//! one choice, or nothing. Nothing is an explicit answer: an editor clears an untouched earlier
//! suggestion when the new payee has none.
//!
//! 1. An eligible explicit saved default (Payees page) comes first, as a whole pair. Its child
//!    is offered only when it is an active subcategory of that same parent.
//! 2. Otherwise the payee's most recent compatible posting: a single ordinary line in an account
//!    on the budget, its parent category only, never a child. Purposeful Unassigned counts as a
//!    choice. Tracking and off-budget accounts, transfers, multi-line transactions, starting
//!    balances, placeholders, payment categories and spending still waiting for a category do not.
//!
//! Memo, amount and income habits are separate and stay with each editor.
use crate::domain::{Budget, Transaction};
use crate::subcategories::{Index, Lines};
use crate::{ledger, workflows};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Unassigned, as editors and saved defaults write it in place of a category.
pub const UNASSIGNED: &str = "__rta";
/// The account context editors on a budget account use. Any other context (a tracking account,
/// a transfer) has no suggestion.
pub const BUDGET_CONTEXT: &str = "budget";
/// The wire version of [`Projection`].
pub const VERSION: u32 = 1;
/// How many of a payee's latest compatible postings decide whether its category is settled.
const RECENT: usize = 10;

/// Where a suggestion came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The payee's explicit saved default.
    Default,
    /// The payee's most recent compatible posting.
    History,
}

/// Which way the money in the editor goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Outflow,
    Inflow,
}

/// One suggestion: a parent category (or [`UNASSIGNED`]) with an optional active child.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub source: Source,
    /// The parent category's ID, or [`UNASSIGNED`].
    pub category_id: String,
    /// Only from an explicit saved default whose child is active under `category_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    /// The choice can be taken as read: a saved default, or the payee's latest compatible
    /// postings (up to ten) all agree. The inline editor's Tab goes past a settled category.
    pub settled: bool,
    /// The saved default names a child that is no longer active under its parent. The parent
    /// still applies; the setting needs updating.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub child_unavailable: bool,
}

/// Suggestions by normalized payee for each direction.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directions {
    pub outflow: BTreeMap<String, Choice>,
    pub inflow: BTreeMap<String, Choice>,
}

impl Directions {
    fn get(&self, direction: Direction) -> &BTreeMap<String, Choice> {
        match direction {
            Direction::Outflow => &self.outflow,
            Direction::Inflow => &self.inflow,
        }
    }
    fn get_mut(&mut self, direction: Direction) -> &mut BTreeMap<String, Choice> {
        match direction {
            Direction::Outflow => &mut self.outflow,
            Direction::Inflow => &mut self.inflow,
        }
    }
}

/// Every suggestion in one budget revision (`payeeChoices`), keyed by account context, then
/// direction, then normalized payee. A key that is absent means no suggestion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projection {
    pub version: u32,
    pub contexts: BTreeMap<String, Directions>,
}

/// What one compatible posting chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick<'a> {
    Category(&'a str),
    /// No category on purpose; `income` is money in, which only an inflow can repeat.
    Unassigned { income: bool },
}

impl<'a> Pick<'a> {
    fn fits(self, direction: Direction) -> bool {
        match self {
            Pick::Category(_) => true,
            Pick::Unassigned { income } => direction == Direction::Inflow || !income,
        }
    }
    fn id(self) -> &'a str {
        match self {
            Pick::Category(id) => id,
            Pick::Unassigned { .. } => UNASSIGNED,
        }
    }
}

/// The child a saved default may fill in: an active, unambiguous child of exactly this parent, on
/// a line that can carry one, through the shared resolver (`payee_rules::active_child`). An
/// archived, unknown, ambiguous or other parent's child gives none, and the default then offers
/// its parent alone.
fn active_child(index: &Index, lines: &Lines, parent: &str, child: &str) -> Option<String> {
    crate::payee_rules::active_child(index, parent, Some(child), || lines.ordinary(parent)).0.map(str::to_owned)
}

/// A saved payee the budget lists as its own: named, not deleted, and not one of YNAB's transfer
/// payees ("Transfer : Savings"), which editors offer as real transfers instead.
pub(crate) fn listed(p: &Value) -> Option<&str> {
    let name = p.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty())?;
    let transfer = p.get("transfer_account_id").is_some_and(|v| !v.is_null() && v.as_str() != Some(""));
    let deleted = p.get("deleted").and_then(Value::as_bool).unwrap_or(false);
    (!transfer && !deleted && !name.starts_with("Transfer : ")).then_some(name)
}

/// The categories a payee's choice can be: neither a placeholder nor a card's payment category.
pub(crate) fn ordinary(b: &Budget) -> HashSet<&str> {
    b.categories
        .iter()
        .filter(|c| c.payment_account().is_none() && !c.placeholder())
        .map(|c| c.id.as_str())
        .collect()
}

/// A saved payee's default category, when it is one an editor would fill in: Unassigned, or one of
/// `ordinary`. A placeholder, a payment category or one since deleted is no default.
pub(crate) fn saved_default<'a>(p: &'a Value, ordinary: &HashSet<&str>) -> Option<&'a str> {
    p.get("categoryId").and_then(Value::as_str).filter(|c| *c == UNASSIGNED || ordinary.contains(c))
}

/// Latest first: by date, then by when it was added, then later in the list first.
pub(crate) fn latest_first(a: &(usize, &Transaction), b: &(usize, &Transaction)) -> std::cmp::Ordering {
    b.1.date
        .cmp(&a.1.date)
        .then_with(|| b.1.created_at().unwrap_or("").cmp(a.1.created_at().unwrap_or("")))
        .then_with(|| b.0.cmp(&a.0))
}

/// What a compatible posting chose, if anything.
fn pick<'t>(t: &'t Transaction, ordinary: &HashSet<&str>) -> Option<Pick<'t>> {
    let only = t.splits.first()?;
    match only.category_id.as_deref() {
        Some(id) if ordinary.contains(id) => Some(Pick::Category(id)),
        // A placeholder, a payment category or one since deleted says nothing.
        Some(_) => None,
        None if t.amount > 0 => Some(Pick::Unassigned { income: true }),
        None if ledger::explicitly_unassigned(t, only) => Some(Pick::Unassigned { income: false }),
        // Spending still waiting for a category.
        None => None,
    }
}

/// Every editor's suggestions for this budget revision.
pub fn projection(b: &Budget) -> Projection {
    let ordinary = ordinary(b);
    let on_budget: HashSet<&str> = b.accounts.iter().filter(|a| a.on_budget()).map(|a| a.id.as_str()).collect();

    // Each payee's compatible postings, latest first.
    let mut postings: HashMap<String, Vec<(usize, &Transaction)>> = HashMap::new();
    for (i, t) in b.transactions.iter().enumerate() {
        if t.transfer_account_id.is_some() || t.amount == 0 || !on_budget.contains(t.account_id.as_str()) || ledger::starting_balance(t) {
            continue;
        }
        let [only] = t.splits.as_slice() else { continue };
        if ledger::transfer(only).is_some() {
            continue;
        }
        let key = workflows::normalize_payee(&t.payee);
        if !key.is_empty() {
            postings.entry(key).or_default().push((i, t));
        }
    }

    let mut budget = Directions::default();
    for (key, list) in &mut postings {
        list.sort_by(latest_first);
        for direction in [Direction::Outflow, Direction::Inflow] {
            let mut picks = list.iter().filter_map(|(_, t)| pick(t, &ordinary)).filter(|p| p.fits(direction));
            let Some(first) = picks.next() else { continue };
            let settled = picks.take(RECENT - 1).all(|p| p.id() == first.id());
            budget.get_mut(direction).insert(
                key.clone(),
                Choice { source: Source::History, category_id: first.id().to_owned(), subcategory_id: None, settled, child_unavailable: false },
            );
        }
    }

    // An eligible saved default replaces history, as a whole pair. The first saved payee with
    // one wins when two spellings read the same.
    let mut defaulted: HashSet<(String, Direction)> = HashSet::new();
    let index = Index::new(b);
    let lines = Lines::new(b);
    for p in b.extra.get("payees").and_then(Value::as_array).into_iter().flatten() {
        let Some(name) = listed(p) else { continue };
        let key = workflows::normalize_payee(name);
        let Some(category) = saved_default(p, &ordinary) else { continue };
        if key.is_empty() {
            continue;
        }
        let (directions, child, unavailable): (&[Direction], Option<String>, bool) = if category == UNASSIGNED {
            // Unassigned as a default is for money in; spending left to it isn't filled in, as
            // `payee_rules::fill` never fills it either.
            (&[Direction::Inflow], None, false)
        } else {
            let wanted = p.get("subcategoryId").and_then(Value::as_str).filter(|c| !c.is_empty());
            let child = wanted.and_then(|c| active_child(&index, &lines, category, c));
            let unavailable = wanted.is_some() && child.is_none();
            (&[Direction::Outflow, Direction::Inflow], child, unavailable)
        };
        for &direction in directions {
            if !defaulted.insert((key.clone(), direction)) {
                continue;
            }
            budget.get_mut(direction).insert(
                key.clone(),
                Choice {
                    source: Source::Default,
                    category_id: category.to_owned(),
                    subcategory_id: child.clone(),
                    settled: true,
                    child_unavailable: unavailable,
                },
            );
        }
    }
    Projection { version: VERSION, contexts: BTreeMap::from([(BUDGET_CONTEXT.to_owned(), budget)]) }
}

/// The suggestion for `payee` in an editor with this account context and direction; `None` is
/// the explicit "no suggestion".
pub fn lookup<'a>(p: &'a Projection, context: &str, direction: Direction, payee: &str) -> Option<&'a Choice> {
    p.contexts.get(context)?.get(direction).get(&workflows::normalize_payee(payee))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The shared B01/B04 budget (`shared/fixtures/payee-choices.json`). Synthetic only.
    fn fixture_budget() -> Value {
        let t = |id: &str, date: &str, account: &str, payee: &str, amount: i64, splits: Value| {
            json!({"id": id, "date": date, "accountId": account, "payee": payee, "memo": "", "amount": amount,
                   "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null})
        };
        let one = |category: Value, amount: i64| json!([{"categoryId": category, "amount": amount}]);
        json!({
            "schemaVersion": 2, "name": "Payee choices", "currency": "SAR",
            "accounts": [
                {"id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 300000, "archived": false},
                {"id": "card", "name": "Card", "kind": "credit", "openingBalance": 0, "archived": false},
                {"id": "house", "name": "House", "kind": "tracking", "openingBalance": 0, "archived": false},
                {"id": "broker", "name": "Broker cash", "kind": "cash", "openingBalance": 0, "archived": false, "onBudget": false}
            ],
            "categories": [
                {"id": "bills", "name": "Bills & utilities", "group": "Bills", "target": 0},
                {"id": "groceries", "name": "Groceries", "group": "Living", "target": 0},
                {"id": "food", "name": "Food & Drinks", "group": "Living", "target": 0},
                {"id": "gifts", "name": "Gifts", "group": "Living", "target": 0},
                {"id": "unc", "name": "Uncategorized", "group": "Imported", "target": 0},
                {"id": "card-payment", "name": "Card", "group": "Credit card payments", "target": 0, "paymentAccountId": "card"}
            ],
            "assignments": [],
            "subcategories": [
                {"id": "sc-coffee", "categoryId": "food", "name": "Coffee"},
                {"id": "sc-old", "categoryId": "food", "name": "Old label", "archived": true}
            ],
            "payees": [
                {"id": "p-cafe", "name": "Corner Café", "categoryId": "food", "subcategoryId": "sc-coffee"},
                {"id": "p-old", "name": "Old Cafe", "categoryId": "food", "subcategoryId": "sc-old"},
                {"id": "p-wrong", "name": "Wrong Parent", "categoryId": "bills", "subcategoryId": "sc-coffee"},
                {"id": "p-employer", "name": "Employer", "categoryId": "__rta"},
                {"id": "p-gone", "name": "Gone Shop", "categoryId": "deleted-category"},
                {"id": "p-deleted", "name": "Lidl", "categoryId": "gifts", "deleted": true},
                {"id": "p-transfer", "name": "Transfer : Savings", "categoryId": "gifts"},
                {"id": "p-plain", "name": "No Default"}
            ],
            "transactions": [
                t("e1", "2026-11-02", "checking", "Electricity", -9000, one(json!("bills"), -9000)),
                t("m1", "2026-10-20", "checking", "Corner Market", -4500, one(json!("food"), -4500)),
                t("m2", "2026-11-11", "card", "Corner Market", -9000, one(json!("groceries"), -9000)),
                t("p1", "2026-10-25", "checking", "Employer", 250000, one(Value::Null, 250000)),
                t("p2", "2026-11-25", "checking", "Employer", 250000, one(Value::Null, 250000)),
                t("a1", "2026-09-01", "card", "Amazon", -2000, one(json!("gifts"), -2000)),
                t("a2", "2026-10-01", "card", "Amazon", -3000, one(json!("gifts"), -3000)),
                t("a3", "2026-11-01", "checking", "Amazon", 1500, one(Value::Null, 1500)),
                t("s1", "2026-11-03", "checking", "Side Gig", -1200,
                  json!([{"categoryId": null, "amount": -1200, "unassigned": true}])),
                t("h1", "2026-11-04", "house", "House Fund", -5000, one(Value::Null, -5000)),
                t("b1", "2026-11-05", "broker", "Brokerage Fee", -700, one(json!("bills"), -700)),
                t("c1", "2026-11-06", "checking", "Costco", -8000,
                  json!([{"categoryId": "groceries", "amount": -6000}, {"categoryId": "gifts", "amount": -2000}])),
                t("u1", "2026-11-07", "checking", "Mystery", -300, one(json!("unc"), -300)),
                t("w1", "2026-11-08", "checking", "Pending Shop", -400, one(Value::Null, -400)),
                t("g1", "2026-10-09", "checking", "Gone Shop", -100, one(json!("gifts"), -100)),
                t("r1", "2026-10-10", "checking", "Refund Place", 500, one(json!("groceries"), 500)),
                {"id": "t1", "date": "2026-11-10", "accountId": "checking", "payee": "Savings move", "memo": "", "amount": -1000,
                 "status": "cleared", "splits": [], "transferAccountId": "card", "transferStatus": "cleared"}
            ]
        })
    }

    fn fixture() -> Budget {
        serde_json::from_value(fixture_budget()).unwrap()
    }

    fn find<'a>(p: &'a Projection, direction: Direction, payee: &str) -> Option<&'a Choice> {
        lookup(p, BUDGET_CONTEXT, direction, payee)
    }

    #[test]
    fn a_saved_default_comes_first_as_a_whole_pair_and_history_gives_the_parent_only() {
        let p = projection(&fixture());
        let electricity = find(&p, Direction::Outflow, "Electricity").unwrap();
        assert_eq!((electricity.source, electricity.category_id.as_str(), electricity.settled), (Source::History, "bills", true));
        // The latest single ordinary posting, whatever the account on the budget.
        assert_eq!(find(&p, Direction::Outflow, "corner  MARKET!").unwrap().category_id, "groceries");
        assert!(!find(&p, Direction::Outflow, "Corner Market").unwrap().settled);
        let cafe = find(&p, Direction::Outflow, "Corner Café").unwrap();
        assert_eq!((cafe.source, cafe.category_id.as_str(), cafe.subcategory_id.as_deref()), (Source::Default, "food", Some("sc-coffee")));
        // An archived child, or one under another parent, never comes with the parent.
        for name in ["Old Cafe", "Wrong Parent"] {
            let c = find(&p, Direction::Outflow, name).unwrap();
            assert_eq!((c.subcategory_id.as_deref(), c.child_unavailable), (None, true), "{name}");
        }
        assert_eq!(find(&p, Direction::Outflow, "Wrong Parent").unwrap().category_id, "bills");
    }

    #[test]
    fn no_suggestion_is_an_explicit_answer_for_what_history_cannot_say() {
        let p = projection(&fixture());
        for name in ["House Fund", "Brokerage Fee", "Costco", "Mystery", "Pending Shop", "Savings move", "No Default", "Brand new", ""] {
            assert_eq!(find(&p, Direction::Outflow, name), None, "{name}");
        }
        // A payment category on spending is refused when saved; one from older or imported data still suggests nothing.
        let mut b = fixture();
        let mut legacy = b.transactions[0].clone();
        legacy.id = "x1".into();
        legacy.payee = "Card Thing".into();
        legacy.splits[0].category_id = Some("card-payment".into());
        b.transactions.push(legacy);
        assert_eq!(find(&projection(&b), Direction::Outflow, "Card Thing"), None);
        // A deleted default category falls back to the payee's history; a deleted payee's default never applies.
        assert_eq!(find(&p, Direction::Outflow, "Gone Shop").unwrap().source, Source::History);
        assert_eq!(find(&p, Direction::Outflow, "Lidl"), None);
        assert_eq!(lookup(&p, "tracking", Direction::Outflow, "Electricity"), None);
    }

    #[test]
    fn unassigned_is_respected_by_direction() {
        let p = projection(&fixture());
        // Pay is Unassigned's when it comes in; an outflow to the same payee gets nothing.
        let pay = find(&p, Direction::Inflow, "Employer").unwrap();
        assert_eq!((pay.source, pay.category_id.as_str()), (Source::Default, UNASSIGNED));
        assert_eq!(find(&p, Direction::Outflow, "Employer"), None);
        // A payout coming in after purchases: money in is Unassigned's, money out keeps its category.
        assert_eq!(find(&p, Direction::Inflow, "Amazon").unwrap().category_id, UNASSIGNED);
        let out = find(&p, Direction::Outflow, "Amazon").unwrap();
        assert_eq!((out.category_id.as_str(), out.settled), ("gifts", true));
        // Spending taken from Unassigned on purpose is repeated both ways.
        assert_eq!(find(&p, Direction::Outflow, "Side Gig").unwrap().category_id, UNASSIGNED);
        assert_eq!(find(&p, Direction::Inflow, "Side Gig").unwrap().category_id, UNASSIGNED);
        // A refund's category is a category either way.
        assert_eq!(find(&p, Direction::Outflow, "Refund Place").unwrap().category_id, "groceries");
    }

    #[test]
    fn settled_needs_the_latest_ten_compatible_postings_to_agree() {
        let mut b = fixture();
        let base = b.transactions.iter().find(|t| t.id == "a1").unwrap().clone();
        let add = |b: &mut Budget, n: usize, category: &str| {
            let mut t = base.clone();
            t.id = format!("z{n}");
            t.date = format!("2026-12-{n:02}");
            t.splits[0].category_id = Some(category.into());
            b.transactions.push(t);
        };
        add(&mut b, 1, "groceries");
        assert!(!find(&projection(&b), Direction::Outflow, "Amazon").unwrap().settled);
        for n in 2..=10 {
            add(&mut b, n, "groceries");
        }
        let p = projection(&b);
        let latest = find(&p, Direction::Outflow, "Amazon").unwrap();
        assert_eq!((latest.category_id.as_str(), latest.settled), ("groceries", true));
    }

    /// What the desktop's editors suggested before the engine did (desktop/src/payees.test.ts as it
    /// was), so moving the suggestion here changes none of it.
    #[test]
    fn keeps_what_the_editors_suggested_before() {
        let at = |n: u32, payee: &str, amount: i64, category: Value, extra: Value| -> Value {
            let mut t = json!({"id": format!("{payee}-{n}"), "date": format!("2026-09-{n:02}"), "accountId": "checking",
                "payee": payee, "memo": "", "amount": amount, "status": "cleared",
                "splits": [{"categoryId": category, "amount": amount}], "transferAccountId": null, "transferStatus": null});
            for (k, v) in extra.as_object().unwrap() {
                t[k] = v.clone();
            }
            t
        };
        let with = |transactions: Vec<Value>, payees: Value| -> Projection {
            let mut b = fixture_budget();
            b["transactions"] = json!(transactions);
            b["payees"] = payees;
            b["categories"].as_array_mut().unwrap().extend([
                json!({"id": "dining", "name": "Dining", "group": "Living", "target": 0}),
                json!({"id": "rent", "name": "Rent", "group": "Bills", "target": 0}),
            ]);
            projection(&serde_json::from_value(b).unwrap())
        };
        let none = json!({});
        let shown = |p: &Projection, d: Direction, name: &str| find(p, d, name).map(|c| (c.category_id.clone(), c.settled));
        let some = |c: &str, settled: bool| Some((c.to_owned(), settled));

        // Taken as read only when its latest 10 with a category all had it; uncategorized,
        // split and placeholder ones don't count.
        let mut list: Vec<Value> = vec![at(1, "Amazon", -100, json!("gifts"), none.clone())];
        list.extend((2..=11).map(|n| at(n, "Amazon", -100, json!("groceries"), none.clone())));
        list.push(at(20, "Amazon", -100, Value::Null, json!({"hasImportSource": true})));
        list.push(at(21, "Amazon", -100, json!("dining"), json!({"splits": [{"categoryId": "dining", "amount": -60}, {"categoryId": "gifts", "amount": -40}]})));
        list.push(at(22, "Amazon", -100, json!("local-uncategorized"), none.clone()));
        list.push(at(1, "Corner shop", -100, json!("groceries"), none.clone()));
        list.push(at(2, "Corner shop", -100, json!("dining"), none.clone()));
        let p = with(list.clone(), json!([]));
        assert_eq!(shown(&p, Direction::Outflow, "Amazon"), some("groceries", true));
        assert_eq!(shown(&p, Direction::Outflow, "Corner shop"), some("dining", false));
        list.push(at(12, "Amazon", -100, json!("gifts"), none.clone()));
        assert_eq!(shown(&with(list, json!([])), Direction::Outflow, "Amazon"), some("gifts", false));

        // A default is taken as read, whatever the transactions had, even with none at all.
        let p = with(
            vec![at(1, "Corner shop", -100, json!("groceries"), none.clone()), at(2, "Corner shop", -100, json!("dining"), none.clone())],
            json!([{"id": "a", "name": "Corner shop", "categoryId": "groceries"}, {"id": "b", "name": "Landlord", "categoryId": "rent"},
                   {"id": "c", "name": "Gone", "categoryId": "deleted-category"}]),
        );
        assert_eq!(shown(&p, Direction::Outflow, "Corner shop"), some("groceries", true));
        assert_eq!(shown(&p, Direction::Outflow, "Landlord"), some("rent", true));
        assert_eq!(shown(&p, Direction::Outflow, "Gone"), None);

        // Income left to Unassigned on purpose, or with no category at all, is its category; an
        // older expense doesn't stand for the pay that came since (Codex review R4).
        let pay = |n: u32| at(n, "Employer", 250000, Value::Null, json!({"splits": [{"categoryId": null, "amount": 250000, "unassigned": true}]}));
        let p = with(vec![pay(1), at(5, "Employer", 4000, json!("gifts"), none.clone()), pay(10)], json!([]));
        assert_eq!(shown(&p, Direction::Inflow, "Employer"), some(UNASSIGNED, false));
        assert_eq!(shown(&with(vec![pay(1), pay(10)], json!([])), Direction::Inflow, "Employer"), some(UNASSIGNED, true));
        let p = with(
            vec![at(1, "Employer", -5000, json!("gifts"), none.clone()), at(5, "Employer", 250000, Value::Null, none.clone()), at(10, "Employer", 250000, Value::Null, none.clone())],
            json!([]),
        );
        assert_eq!(shown(&p, Direction::Inflow, "Employer"), some(UNASSIGNED, false));
        // Spending still waiting for a category isn't one.
        let p = with(vec![at(1, "Shop", -100, json!("groceries"), none.clone()), at(5, "Shop", -100, Value::Null, none.clone())], json!([]));
        assert_eq!(shown(&p, Direction::Outflow, "Shop"), some("groceries", true));

        // Accounts off the budget have no categories to give.
        let p = with(vec![at(1, "Fund", -100, json!("bills"), none.clone()), at(5, "Fund", 900, Value::Null, json!({"accountId": "house"}))], json!([]));
        assert_eq!(shown(&p, Direction::Outflow, "Fund"), some("bills", true));
        assert_eq!(shown(&p, Direction::Inflow, "Fund"), some("bills", true));

        // A deleted payee's default is ignored.
        let p = with(vec![at(1, "Netflix", -100, json!("bills"), none.clone())], json!([{"id": "a", "name": "Netflix", "categoryId": "gifts", "deleted": true}]));
        assert_eq!(shown(&p, Direction::Outflow, "Netflix"), some("bills", true));
    }

    #[test]
    fn the_read_command_answers_with_the_projection() {
        let b = fixture();
        let read = crate::commands::read(&b, "payeeChoices", &json!({})).unwrap();
        assert_eq!(read, serde_json::to_value(projection(&b)).unwrap());
        assert_eq!(read["version"], 1);
        // A missing list, or a budget with no payees at all, still answers.
        let empty = projection(&Budget::default());
        assert!(empty.contexts[BUDGET_CONTEXT].outflow.is_empty());
    }

    /// The fixture the desktop's, Android's and iPhone's editor tests run: the budget, the
    /// engine's projection for it, normalization examples and the provenance scenarios every
    /// editor must agree on. Run with UPDATE_PAYEE_CHOICES_FIXTURE=1 to write it again after a
    /// change that is meant; the scenarios are kept as they are.
    #[test]
    fn the_shared_fixture_is_this_budget_and_the_engines_projection_for_it() {
        let path = format!("{}/../../shared/fixtures/payee-choices.json", env!("CARGO_MANIFEST_DIR"));
        let budget = fixture();
        // The phones hand it to the engine, which takes only a budget it could have saved.
        crate::domain::validate(&budget).unwrap();
        let projection = serde_json::to_value(projection(&budget)).unwrap();
        let normalize: Vec<Value> = ["Corner  Market!", "  ELECTRICITY ", "Café-Bar #12", "SQ *BLUE-BOTTLE  #12", "مطعم البيك", "***", "", "Ünïcödé Straße 9"]
            .iter()
            .map(|text| json!([text, workflows::normalize_payee(text)]))
            .collect();
        let kept: Option<Value> = std::fs::read_to_string(&path).ok().map(|text| serde_json::from_str(&text).unwrap());
        if std::env::var("UPDATE_PAYEE_CHOICES_FIXTURE").is_ok() {
            let scenarios = kept.as_ref().map(|k| k["scenarios"].clone()).unwrap_or(json!([]));
            let whole = json!({
                "fixtureNotice": "Synthetic data only; no real account or person. `projection` is the engine's payeeChoices for `budget` (crates/urbudget-core/src/payee_choice.rs). Every editor runs `scenarios` against it.",
                "budget": fixture_budget(), "projection": projection, "normalize": normalize, "scenarios": scenarios,
            });
            std::fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&whole).unwrap())).unwrap();
            return;
        }
        let kept = kept.unwrap_or_else(|| panic!("{path} is missing (run with UPDATE_PAYEE_CHOICES_FIXTURE=1)"));
        assert_eq!(kept["budget"], fixture_budget(), "the fixture's budget changed: run with UPDATE_PAYEE_CHOICES_FIXTURE=1");
        assert_eq!(kept["normalize"], json!(normalize), "normalization changed: run with UPDATE_PAYEE_CHOICES_FIXTURE=1");
        // What the apps do with it: the budget as saved, through the read command.
        let saved: Budget = serde_json::from_value(kept["budget"].clone()).unwrap();
        assert_eq!(crate::commands::read(&saved, "payeeChoices", &json!({})).unwrap(), kept["projection"]);
        assert_eq!(kept["projection"], projection, "the projection changed: run with UPDATE_PAYEE_CHOICES_FIXTURE=1");
        // Every scenario's lookups are ones this projection can answer.
        let decoded: Projection = serde_json::from_value(kept["projection"].clone()).unwrap();
        assert!(kept["scenarios"].as_array().is_some_and(|s| !s.is_empty()));
        for scenario in kept["scenarios"].as_array().unwrap() {
            for step in scenario["steps"].as_array().unwrap() {
                if step["do"] != "commit" || step["loaded"] == false || step["context"] != BUDGET_CONTEXT {
                    continue;
                }
                let direction: Direction = serde_json::from_value(step["direction"].clone()).unwrap();
                let found = lookup(&decoded, BUDGET_CONTEXT, direction, step["payee"].as_str().unwrap());
                let opening = step["expect"]["provenance"] == "suggested";
                if opening {
                    assert_eq!(found.map(|c| c.category_id.as_str()), step["expect"]["categoryId"].as_str(), "{}: {step}", scenario["name"]);
                }
            }
        }
    }
}
