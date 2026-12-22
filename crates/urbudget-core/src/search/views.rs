//! What stops a saved view opening as saved in a budget (saved views schema 2,
//! docs/plans/2026-12-17-search-review/register-contract.md section 4), for every app: the
//! desktop's `problemsOf` (savedViews.ts), now the engine's. The views stay on the device; the app
//! sends them, the engine reads their queries as the matcher would and answers each one's problems.
//!
//! A view keeps the rule, never what it matched, so a missing account, category or child, or a
//! chip this version can't read, asks for repair before the view lists more than it did. Hidden
//! categories, archived subcategories and closed accounts are all still there: no problem. A view
//! a newer UrBudget wrote (a newer schema, or a query with keys this version doesn't know) is only
//! listed, never opened or repaired here. Each app keeps its own repair.
use super::query::{AmountOp, AmountScope, Dates, SubcategorySelector, Term, PRESETS};
use crate::domain::Budget;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

/// The view format this version reads.
pub const SCHEMA: i64 = 2;
/// The account chip for lines with no account, and Unassigned's category id: never missing.
const NO_ACCOUNT: &str = "__no_account";
const UNASSIGNED: &str = "__rta";

/// Why a view can't open as saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    Account,
    Category,
    Subcategory,
    Unreadable,
    Newer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewProblems {
    pub id: String,
    /// In this order: account, category, subcategory, unreadable; `newer` or `unreadable` alone
    /// when the view as a whole can't be read. Empty: it opens as saved.
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub views: Vec<ViewProblems>,
}

/// `saved_view_problems`: `{views: [<stored view>…], slots?: [[<chip name>…]…]}`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub views: Vec<Value>,
    #[serde(default)]
    pub slots: Option<Vec<Vec<String>>>,
}

/// Each view's problems in `budget`, in the order sent.
pub fn problems_request(budget: &Budget, p: &Value) -> Result<Reply, String> {
    let request = Request::deserialize(p).map_err(|e| format!("Invalid saved views: {e}"))?;
    let known = Known::of(budget);
    Ok(Reply {
        views: request
            .views
            .iter()
            .map(|view| ViewProblems {
                id: view.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                problems: problems(view, &known, request.slots.as_deref()),
            })
            .collect(),
    })
}

/// The budget's ids a view can name.
struct Known {
    accounts: HashSet<String>,
    categories: HashSet<String>,
    /// (subcategory id, its category's id), archived ones included.
    children: HashSet<(String, String)>,
}
impl Known {
    fn of(b: &Budget) -> Self {
        Known {
            accounts: b.accounts.iter().map(|a| a.id.clone()).collect(),
            categories: b.categories.iter().map(|c| c.id.clone()).collect(),
            children: crate::subcategories::definitions(b).into_iter().map(|d| (d.id, d.category_id)).collect(),
        }
    }
}

const QUERY_KEYS: [&str; 3] = ["text", "terms", "dates"];
const DATES_KEYS: [&str; 3] = ["preset", "from", "to"];
const SELECTOR_KEYS: [&str; 2] = ["mode", "id"];
/// Each chip's fields, as the shared query has them (`query::Term`): a view has no others.
fn term_keys(field: &str) -> Option<&'static [&'static str]> {
    Some(match field {
        "text" | "memo" | "flag" | "status" | "approval" | "categorization" => &["value"],
        "payee" => &["value", "exact"],
        "category" => &["value", "id", "subcategory", "detail"],
        "account" => &["value", "id"],
        "amount" => &["op", "value", "scope"],
        "kind" => &["value", "scope"],
        _ => return None,
    })
}
fn unknown_keys(value: Option<&Value>, known: &[&str]) -> bool {
    value.and_then(Value::as_object).is_some_and(|o| o.keys().any(|k| !known.contains(&k.as_str())))
}

/// A schema 2 query with a key, or a chip of a kind, this version doesn't know: a later build
/// wrote it, and the shared matcher would refuse it.
fn newer_query(query: &Value) -> bool {
    if !query.is_object() {
        return false;
    }
    if unknown_keys(Some(query), &QUERY_KEYS) || unknown_keys(query.get("dates"), &DATES_KEYS) {
        return true;
    }
    query.get("terms").and_then(Value::as_array).into_iter().flatten().any(|term| {
        let Some(field) = term.get("field").and_then(Value::as_str) else { return false };
        match term_keys(field) {
            None => true,
            Some(keys) => {
                unknown_keys(Some(term), &[&["field"][..], keys].concat())
                    || (field == "category" && unknown_keys(term.get("subcategory"), &SELECTOR_KEYS))
            }
        }
    })
}

/// The view as a whole reads: its schema, query, dates, order and account.
fn readable_envelope(view: &Value) -> bool {
    let query = &view["query"];
    let dates_ok = match query.get("dates") {
        None => true,
        Some(dates) => {
            dates.is_object()
                && dates.get("preset").and_then(Value::as_str).is_some_and(|p| PRESETS.contains(&p))
                && ["from", "to"].iter().all(|end| dates.get(*end).is_none_or(Value::is_string))
                && serde_json::from_value::<Dates>(dates.clone()).is_ok()
        }
    };
    view.get("schema").and_then(Value::as_i64) == Some(SCHEMA)
        && query.is_object()
        && query.get("text").is_some_and(Value::is_string)
        && query.get("terms").is_some_and(Value::is_array)
        && dates_ok
        && view["order"].get("key").is_some_and(Value::is_string)
        && view["order"].get("desc").is_some_and(Value::is_boolean)
        && view.get("account").is_none_or(Value::is_string)
}

/// A chip's name for `slots`.
fn slot_name(term: &Term) -> String {
    let op = |op: &AmountOp| match op {
        AmountOp::Eq => "=",
        AmountOp::Gt => ">",
        AmountOp::Lt => "<",
        AmountOp::Gte => ">=",
        AmountOp::Lte => "<=",
    };
    match term {
        Term::Text { .. } => "text".into(),
        Term::Payee { .. } => "payee".into(),
        Term::Memo { .. } => "memo".into(),
        Term::Category { id: Some(_), .. } => "category".into(),
        Term::Category { id: None, .. } => "categoryText".into(),
        Term::Account { id: Some(_), .. } => "account".into(),
        Term::Account { id: None, .. } => "accountText".into(),
        Term::Amount { op: o, scope, .. } => format!("amount{}{}", op(o), if *scope == AmountScope::Split { ":split" } else { "" }),
        Term::Flag { .. } => "flag".into(),
        Term::Status { .. } => "status".into(),
        Term::Approval { .. } => "approval".into(),
        Term::Categorization { .. } => "categorization".into(),
        Term::Kind { .. } => "kind".into(),
    }
}

/// What stops `view` opening as saved.
fn problems(view: &Value, known: &Known, slots: Option<&[Vec<String>]>) -> Vec<Problem> {
    let schema = view.get("schema").and_then(Value::as_i64);
    if schema.is_some_and(|s| s > SCHEMA) || (schema == Some(SCHEMA) && newer_query(&view["query"])) {
        return vec![Problem::Newer];
    }
    if !readable_envelope(view) {
        return vec![Problem::Unreadable];
    }
    let mut found: Vec<Problem> = vec![];
    let account = view.get("account").and_then(Value::as_str).unwrap_or_default();
    if !account.is_empty() && !known.accounts.contains(account) {
        found.push(Problem::Account);
    }
    let mut taken = slots.map(|s| vec![false; s.len()]);
    for raw in view["query"].get("terms").and_then(Value::as_array).into_iter().flatten() {
        let Ok(mut term) = serde_json::from_value::<Term>(raw.clone()) else {
            found.push(Problem::Unreadable);
            continue;
        };
        // An empty id is no id, as every app reads it.
        if let Term::Category { id, .. } | Term::Account { id, .. } = &mut term {
            if id.as_deref() == Some("") {
                *id = None;
            }
        }
        // A register that shows only some chips: each must take a place of its own.
        if let (Some(slots), Some(taken)) = (slots, taken.as_mut()) {
            let name = slot_name(&term);
            match slots.iter().enumerate().position(|(i, slot)| !taken[i] && slot.iter().any(|n| *n == name)) {
                Some(i) => taken[i] = true,
                None => found.push(Problem::Unreadable),
            }
        }
        match &term {
            Term::Account { id: Some(id), .. } if id != NO_ACCOUNT && !known.accounts.contains(id) => found.push(Problem::Account),
            Term::Category { id, subcategory, .. } => match (id.as_deref(), subcategory) {
                (Some(id), _) if id != UNASSIGNED && !known.categories.contains(id) => found.push(Problem::Category),
                (_, None) => {}
                // A choice of lines needs its category, and Unassigned has no subcategories.
                (None | Some(UNASSIGNED), Some(_)) => found.push(Problem::Unreadable),
                (Some(_), Some(SubcategorySelector::Id { id: child })) if child.trim().is_empty() => found.push(Problem::Unreadable),
                (Some(id), Some(SubcategorySelector::Id { id: child })) => {
                    if !known.children.contains(&(child.clone(), id.to_owned())) {
                        found.push(Problem::Subcategory);
                    }
                }
                (Some(_), Some(SubcategorySelector::None)) => {}
            },
            _ => {}
        }
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn budget() -> Budget {
        serde_json::from_value(json!({
            "schemaVersion": 3, "name": "Views", "currency": "USD",
            "accounts": [{"id": "checking", "name": "Checking", "kind": "cash", "archived": false, "openingBalance": 0},
                         {"id": "old", "name": "Old", "kind": "cash", "archived": true, "openingBalance": 0}],
            "categories": [{"id": "food", "name": "Food", "group": "Living", "target": 0},
                           {"id": "fun", "name": "Fun", "group": "Living", "target": 0, "hidden": true}],
            "transactions": [], "assignments": [],
            "subcategories": [{"id": "sc-coffee", "categoryId": "food", "name": "Coffee"},
                              {"id": "sc-old", "categoryId": "food", "name": "Old", "archived": true}]
        }))
        .unwrap()
    }
    fn view(account: &str, terms: Value) -> Value {
        json!({"id": "v", "name": "View", "schema": 2, "budget": "b", "account": account,
               "query": {"text": "", "terms": terms}, "order": {"key": "date", "desc": true}})
    }
    fn check(view: Value, slots: Option<Value>) -> Vec<Problem> {
        let mut p = json!({"views": [view]});
        if let Some(slots) = slots {
            p["slots"] = slots;
        }
        problems_request(&budget(), &p).unwrap().views.remove(0).problems
    }
    use Problem::*;

    #[test]
    fn a_view_of_what_is_still_there_opens_as_saved() {
        // A hidden category, an archived child and a closed account are all still there.
        let terms = json!([{"field": "category", "value": "Fun", "id": "fun"},
                           {"field": "category", "value": "Food", "id": "food", "subcategory": {"mode": "id", "id": "sc-old"}},
                           {"field": "category", "value": "Food", "id": "food", "subcategory": {"mode": "none"}},
                           {"field": "category", "value": "Unassigned", "id": "__rta"},
                           {"field": "account", "value": "No account", "id": "__no_account"},
                           {"field": "amount", "op": ">=", "value": 500, "scope": "split"},
                           {"field": "status", "value": "unreconciled"}, {"field": "kind", "value": "inflow"},
                           {"field": "payee", "value": "Shop", "exact": true}, {"field": "categorization", "value": "needed"}]);
        assert_eq!(check(view("old", terms), None), []);
        let mut dated = view("", json!([]));
        dated["query"]["dates"] = json!({"preset": "custom", "from": "2026-11-01"});
        assert_eq!(check(dated, None), []);
    }

    #[test]
    fn what_is_gone_is_named_once_each_in_order() {
        let terms = json!([{"field": "category", "value": "Gone", "id": "gone"},
                           {"field": "account", "value": "Gone", "id": "gone-account"},
                           {"field": "category", "value": "Food", "id": "food", "subcategory": {"mode": "id", "id": "sc-elsewhere"}},
                           {"field": "category", "value": "Other", "id": "gone-too"}]);
        assert_eq!(check(view("gone-account", terms), None), [Account, Category, Subcategory]);
        // An empty id is no id: nothing to look for, and a choice of lines can't go with it.
        let empty = json!([{"field": "account", "value": "Cash", "id": ""}, {"field": "category", "value": "Food", "id": ""}]);
        assert_eq!(check(view("", empty), None), []);
        let empty_with_lines = json!([{"field": "category", "value": "Food", "id": "", "subcategory": {"mode": "none"}}]);
        assert_eq!(check(view("", empty_with_lines), None), [Unreadable]);
        // A child of another category doesn't fit either.
        let mut b = budget();
        b.categories.push(serde_json::from_value(json!({"id": "drinks", "name": "Drinks", "group": "Living", "target": 0})).unwrap());
        let moved = view("", json!([{"field": "category", "value": "Drinks", "id": "drinks", "subcategory": {"mode": "id", "id": "sc-coffee"}}]));
        assert_eq!(problems_request(&b, &json!({"views": [moved]})).unwrap().views[0].problems, [Subcategory]);
    }

    #[test]
    fn a_chip_this_version_cant_read_is_unreadable_beside_the_rest() {
        for bad in [
            json!({"field": "amount", "op": "~", "value": 1}),
            json!({"field": "amount", "op": ">", "value": 1.5}),
            json!({"field": "status", "value": "pending"}),
            json!({"field": "approval", "value": "yes"}),
            json!({"field": "kind", "value": "refund"}),
            json!({"field": "category", "value": "Food", "subcategory": {"mode": "none"}}),
            json!({"field": "category", "value": "Unassigned", "id": "__rta", "subcategory": {"mode": "none"}}),
            json!({"field": "category", "value": "Food", "id": "food", "subcategory": {"mode": "id", "id": " "}}),
            json!({"field": "payee", "value": 3}),
        ] {
            assert_eq!(check(view("gone", json!([bad.clone()])), None), [Account, Unreadable], "{bad}");
        }
    }

    #[test]
    fn a_view_that_doesnt_read_as_a_whole_is_unreadable_alone() {
        let mut views = vec![];
        for (path, value) in [("schema", json!(1)), ("query", json!("text")), ("order", json!({"key": "date"})), ("account", json!(3))] {
            let mut v = view("gone", json!([]));
            v[path] = value;
            views.push(v);
        }
        for key in ["text", "terms"] {
            let mut v = view("gone", json!([]));
            v["query"].as_object_mut().unwrap().remove(key);
            views.push(v);
        }
        for (key, value) in [("text", json!(3)), ("terms", json!({})), ("dates", json!({"preset": "fortnight"})), ("dates", json!(null)),
                             ("dates", json!({"preset": "custom", "to": 5}))] {
            let mut v = view("gone", json!([]));
            v["query"][key] = value;
            views.push(v);
        }
        for v in views {
            assert_eq!(check(v.clone(), None), [Unreadable], "{v}");
        }
    }

    #[test]
    fn a_newer_versions_view_is_newer_alone() {
        let mut newer_schema = view("gone", json!([]));
        newer_schema["schema"] = json!(3);
        let mut views = vec![newer_schema];
        for terms in [
            json!([{"field": "mood", "value": "x"}]),
            json!([{"field": "payee", "value": "x", "fuzzy": true}]),
            json!([{"field": "category", "value": "Food", "id": "food", "subcategory": {"mode": "id", "id": "sc-coffee", "depth": 2}}]),
        ] {
            views.push(view("gone", terms));
        }
        let mut keyed = view("gone", json!([]));
        keyed["query"]["sort"] = json!("amount");
        views.push(keyed);
        let mut dated = view("gone", json!([]));
        dated["query"]["dates"] = json!({"preset": "thisMonth", "week": 2});
        views.push(dated);
        for v in views {
            assert_eq!(check(v.clone(), None), [Newer], "{v}");
        }
    }

    #[test]
    fn a_register_with_fewer_chips_takes_each_in_a_place_of_its_own() {
        let phone = json!([["status", "approval"], ["flag"], ["category", "categorization"], ["amount>="], ["amount<="]]);
        let fits = json!([{"field": "approval", "value": "needed"}, {"field": "flag", "value": "red"},
                          {"field": "category", "value": "Food", "id": "food"}, {"field": "amount", "op": ">=", "value": 100},
                          {"field": "amount", "op": "<=", "value": 900}]);
        assert_eq!(check(view("", fits.clone()), Some(phone.clone())), []);
        // Every chip fits without slots.
        assert_eq!(check(view("", fits), None), []);
        for extra in [
            json!({"field": "status", "value": "cleared"}),
            json!({"field": "payee", "value": "Shop"}),
            json!({"field": "categorization", "value": "needed"}),
            json!({"field": "category", "value": "Food"}),
            json!({"field": "amount", "op": ">=", "value": 5, "scope": "split"}),
            json!({"field": "amount", "op": "=", "value": 5}),
        ] {
            let terms = json!([{"field": "approval", "value": "needed"}, {"field": "category", "value": "Food", "id": "food"}, extra.clone()]);
            assert_eq!(check(view("", terms), Some(phone.clone())), [Unreadable], "{extra}");
        }
    }

    #[test]
    fn each_view_answers_in_the_order_sent() {
        let reply = problems_request(&budget(), &json!({"views": [view("", json!([])), json!({"id": "w", "schema": 3})]})).unwrap();
        assert_eq!(serde_json::to_value(reply).unwrap(), json!({"views": [{"id": "v", "problems": []}, {"id": "w", "problems": ["newer"]}]}));
    }
}
