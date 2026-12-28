//! Deleting a category into a replacement, and keeping it as a subcategory of that replacement
//! (Request 35, brief 03b; plan 3.5).
//!
//! One action does both, `deleteCategory`, so desktop, the phones and setup go through the same
//! checks and the same single undo step:
//!
//! - `id`: the category to delete. `replacement`: the category its history moves to, or
//!   `"__rta"`/null for Unassigned (its money goes back to Ready to Assign). Without
//!   `replacement`, it deletes only a category nothing uses: not a transaction, schedule,
//!   assignment, payee default, rule, loan or subcategory (check A14).
//! - `keepAsSubcategory` (`{mode: "create", id, name?}`, `{mode: "reuse", id}` or
//!   `{mode: "restore", id}`): the moved spending, refunds, money back, schedules, payee
//!   defaults and rules get that child of the replacement where a line can carry one; the rest
//!   stay the replacement's own. Lines and rules the replacement had already are never
//!   relabelled. Offered only between two distinct ordinary spending categories when the one
//!   deleted has no subcategories of its own, archived or not. It needs `confirmedPreviewKey`,
//!   the key of `categoryReplacementPreview` for the same request: a key the budget has moved
//!   past is `STALE_PREVIEW:`.
//! - Loans funded from the category by a payoff plan (05) need `loans`: `"move"` to fund them
//!   from the replacement, or `"unlink"`. Moving onto a replacement with a target of its own
//!   needs `relinkTarget: true`, and onto one funding other loans `confirmSharedLoans: true`
//!   (the separate consent for an added shared funding member). Unassigned unlinks them.
//!
//! A deleted category's own subcategories go with it, and the moved lines, schedules and
//! records drop them. Relabelling never changes money: availability, Ready to Assign,
//! overspending and card payment reserves are the same as the plain replacement's, which the
//! preview shows month by month.
use crate::domain::{Budget, Category, Split, Summary};
use crate::subcategories::{child_of, name_key, set_child, Index, Lines, KEY, REFERENCE};
use crate::stored::Kept;
use crate::{engine, t};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};

pub const UNASSIGNED: &str = "__rta";

/// The request, as `deleteCategory` and `categoryReplacementPreview` take it.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Request {
    at: String,
    id: String,
    /// `None`: Unassigned. Absent from the action: only if unused.
    replacement: Option<String>,
    explicit: bool,
    keep: Option<Keep>,
    loans: Option<String>,
    relink_target: bool,
    confirm_shared: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Keep {
    mode: String,
    id: String,
    name: Option<String>,
}

fn read(action: &Value) -> Result<Request, String> {
    let id = action["id"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| t!("Category not found."))?.to_owned();
    let explicit = action.get("replacement").is_some();
    let replacement = action.get("replacement").and_then(Value::as_str).filter(|r| !r.is_empty() && *r != UNASSIGNED).map(str::to_owned);
    let keep = match action.get("keepAsSubcategory").filter(|k| !k.is_null()) {
        None => None,
        Some(k) => {
            let mode = k["mode"].as_str().filter(|m| matches!(*m, "create" | "reuse" | "restore")).ok_or_else(|| t!("Invalid subcategory data."))?;
            let id = k["id"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| t!("Invalid subcategory data."))?;
            Some(Keep { mode: mode.into(), id: id.into(), name: k["name"].as_str().map(str::to_owned) })
        }
    };
    Ok(Request {
        at: crate::domain::stamp_now(),
        id,
        replacement,
        explicit,
        keep,
        loans: action["loans"].as_str().map(str::to_owned),
        relink_target: action["relinkTarget"] == json!(true),
        confirm_shared: action["confirmSharedLoans"] == json!(true),
    })
}

/// What a replacement moves or relabels.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    /// Transactions with a line in the category.
    pub transactions: usize,
    /// Their lines.
    pub lines: usize,
    /// Moved lines that get the kept subcategory.
    pub labeled: usize,
    /// Moved lines that stay the replacement's own although a subcategory is kept: they can't
    /// carry one (a tracking account's, or a transfer's).
    pub kept_plain: usize,
    pub schedules: usize,
    pub payees: usize,
    pub rules: usize,
    /// Months with money assigned to the category (not counting empty assignments).
    pub assignments: usize,
    pub loans: usize,
    /// Active certificates with a principal category or earmarked amount.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term_deposits: Option<usize>,
    /// The savings goals set on it, which `move_plans` takes to the replacement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub savings_goals: Option<usize>,
    /// The category's own subcategories, which go with it.
    pub subcategories: usize,
}
impl Counts {
    fn used(&self) -> bool {
        self.term_deposits.is_some() || self.savings_goals.is_some() || self.lines + self.schedules + self.payees + self.rules + self.assignments + self.loans + self.subcategories > 0
    }
}

/// Everything that uses the category, for whoever is about to delete it.
fn uses(b: &Budget, id: &str) -> Counts {
    let goals = crate::savings::category_usage(b, id);
    Counts { savings_goals: (goals > 0).then_some(goals), ..usage(b, id) }
}
/// The certificates and savings goals of a category about to be replaced, moved to `replacement`.
///
/// Every device carries a replacement out for itself (`execute`), by a rule that can't change while
/// an earlier version may be one of them, and that rule knows no savings goals and no rate finer
/// than a basis point. So these are written first, as an ordinary change of the same edit
/// (`commands::execute_save`), and every version ends up with the same budget. Whether anything moved.
pub(crate) fn move_plans(b: &mut Budget, action: &Value) -> Result<bool, String> {
    let r = read(action)?;
    if !r.explicit || !b.categories.iter().any(|c| c.id == r.id) {
        return Ok(false);
    }
    let goals = crate::savings::category_usage(b, &r.id) > 0;
    if goals {
        crate::savings::replace_category(b, &r.id, r.replacement.as_deref())?;
    }
    let rates = crate::deposits::move_finer_rates(b, &r.id, r.replacement.as_deref())?;
    Ok(goals || rates)
}

/// What the replacement rule finds using the category, without changing anything. Other versions
/// decide by the same list (`execute`): what it leaves out is in `uses`.
fn usage(b: &Budget, id: &str) -> Counts {
    let mut c = Counts::default();
    for t in &b.transactions {
        let n = t.splits.iter().filter(|s| s.category_id.as_deref() == Some(id)).count();
        c.lines += n;
        c.transactions += usize::from(n > 0);
    }
    c.schedules = list(b, "schedules").filter(|s| splits_json(s).any(|p| p["categoryId"] == id)).count();
    c.payees = list(b, "payees").filter(|p| p["categoryId"] == id).count();
    c.rules = list(b, "payeeRules").filter(|r| r["categoryId"] == id).count();
    let deposits = crate::deposits::category_usage(b, id);
    c.term_deposits = (deposits > 0).then_some(deposits);
    c.loans = list(b, "loans").filter(|l| l["categoryId"] == id).count();
    // An empty assignment holds no money: it goes with the category.
    c.assignments = b.assignments.iter().filter(|a| a.category_id == id && a.amount != 0).count();
    c.subcategories = Index::new(b).children(id).count();
    c
}
/// Nothing uses the category yet, so it can be deleted without a replacement.
pub fn unused(b: &Budget, id: &str) -> bool {
    !uses(b, id).used()
}
fn list<'a>(b: &'a Budget, key: &str) -> impl Iterator<Item = &'a Value> {
    b.extra.get(key).and_then(Value::as_array).into_iter().flatten()
}
fn splits_json(schedule: &Value) -> impl Iterator<Item = &Value> {
    schedule["transaction"]["splits"].as_array().into_iter().flatten()
}

/// Why keeping the category as a subcategory isn't offered, if it isn't.
fn keep_refusal(b: &Budget, source: &str, replacement: Option<&str>) -> Option<String> {
    let lines = Lines::new(b);
    let Some(replacement) = replacement else { return Some(t!("Only another spending category can keep it as a subcategory.")) };
    if replacement == source || !lines.ordinary(replacement) || !lines.ordinary(source) {
        return Some(t!("Only another spending category can keep it as a subcategory."));
    }
    if Index::new(b).children(source).next().is_some() {
        return Some(t!("A category with subcategories of its own can't become one."));
    }
    None
}

/// The loans funded from a category by a payoff plan.
fn planned(b: &Budget, id: &str) -> Vec<String> {
    let mut out: Vec<String> = list(b, "loans")
        .filter(|l| l["categoryId"] == id && l["payoffPlan"]["fundFromCategory"] == json!(true))
        .filter_map(|l| l["accountId"].as_str().map(str::to_owned))
        .collect();
    out.sort();
    out
}

/// A replacement category's target, as moving funded loans onto it meets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    None,
    /// It funds loans already: moving more onto it shares that target.
    Loan,
    /// A target of its own, which the loans' would replace.
    Other,
}
fn target_of(c: &Category) -> Target {
    match c.extra.get("goal").filter(|g| !g.is_null()) {
        Some(goal) if goal["goal_type"] == "LOAN" => Target::Loan,
        Some(_) => Target::Other,
        None if c.target != 0 => Target::Other,
        None => Target::None,
    }
}

fn child_ids(b: &Budget, category: &str) -> HashSet<String> {
    Index::new(b).children(category).map(|d| d.id.clone()).collect()
}

/// Makes the kept subcategory: a new one under the replacement, an active one of it reused, or
/// an archived one of it restored. Returns its ID.
fn make_child(b: &mut Budget, source_name: &str, replacement: &str, keep: &Keep) -> Result<String, String> {
    let index = Index::new(b);
    match keep.mode.as_str() {
        "create" => {
            let name = keep.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(source_name);
            crate::subcategories::create(b, &json!({"id": keep.id, "categoryId": replacement, "name": name}))?;
        }
        mode => {
            let d = index.get(&keep.id).filter(|d| d.category_id == replacement).ok_or_else(|| t!("Subcategory not found."))?;
            match (mode, d.archived) {
                ("reuse", false) => {}
                ("restore", true) => crate::subcategories::set_archived(b, &json!({"id": keep.id, "archived": false}))?,
                ("reuse", true) => return Err(t!("This subcategory is archived. Restore it or choose another.")),
                _ => return Err(t!("This subcategory isn't archived. Use it as it is.")),
            }
        }
    }
    Ok(keep.id.clone())
}

/// Whether a line may take the kept child: one that can carry detail, and not a payment to a
/// loan, whose evidence stays as it was paid.
fn carries(lines: &Lines, loans: &HashSet<String>, t: &crate::domain::Transaction, s: &Split) -> bool {
    let peer = crate::ledger::transfer(s).or(t.transfer_account_id.as_deref());
    lines.eligible(t, s) && !peer.is_some_and(|p| loans.contains(p))
}

/// The replacement itself: the same for the preview and the action. Leaves the result to
/// `workflows::apply`'s settle and validation (and the preview's own).
fn perform(b: &mut Budget, r: &Request) -> Result<Counts, String> {
    perform_checked(b,r).map_err(|e| match e {
        ReplacementFailure::Unavailable(message) | ReplacementFailure::Execution(message) => message,
    })
}

// Only a changed precondition can supersede an edit. Decoding and arithmetic
// failures must abort the candidate before its cursor or writers advance.
enum ReplacementFailure {
    Unavailable(String),
    Execution(String),
}

fn perform_checked(b: &mut Budget, r: &Request) -> Result<Counts, ReplacementFailure> {
    use ReplacementFailure::Unavailable;
    let id = r.id.as_str();
    let category = b.categories.iter().find(|c| c.id == id).ok_or_else(|| Unavailable(t!("Category not found.")))?.clone();
    if category.payment_account().is_some() {
        return Err(Unavailable(t!("Credit payment categories belong to their accounts and cannot be deleted.")));
    }
    let replacement = r.replacement.as_deref();
    if replacement == Some(id) || replacement.is_some_and(|r| !b.categories.iter().any(|c| c.id == r && c.payment_account().is_none())) {
        return Err(Unavailable(t!("Choose another ordinary category or Ready to assign.")));
    }
    let mut counts = usage(b, id);
    if !r.explicit && counts.used() {
        return Err(Unavailable(t!("{name} is still used. Choose where its history goes before deleting it.", name = category.name)));
    }
    if r.keep.is_some() {
        if let Some(reason) = keep_refusal(b, id, replacement) {
            return Err(Unavailable(reason));
        }
    }
    // Loans funded from it.
    let funded = planned(b, id);
    let destination = replacement.and_then(|r| b.categories.iter().find(|c| c.id == r)).cloned();
    let unlink = match (&destination, funded.is_empty()) {
        (_, true) => false,
        (None, false) => true,
        (Some(d), false) => match r.loans.as_deref() {
            Some("unlink") => true,
            Some("move") => {
                match target_of(d) {
                    Target::Other if !r.relink_target => {
                        return Err(Unavailable(t!("{name} has a target of its own. Confirm replacing it with the loan's payoff plan, or unlink the loan.", name = d.name)))
                    }
                    Target::Loan if !r.confirm_shared => {
                        return Err(Unavailable(t!("{name} already funds another loan. Confirm sharing its payoff target, or unlink the loan.", name = d.name)))
                    }
                    _ => {}
                }
                false
            }
            _ => return Err(Unavailable(t!("Choose whether the loan's payoff plan moves to {name} or is unlinked.", name = d.name))),
        },
    };
    let removed = child_ids(b, id);
    let child = match (&r.keep, replacement) {
        (Some(keep), Some(dest)) => Some(make_child(b, &category.name, dest, keep).map_err(Unavailable)?),
        _ => None,
    };
    let index = Index::new(b);
    let loan_accounts: HashSet<String> = list(b, "loans").filter_map(|l| l["accountId"].as_str().map(str::to_owned)).collect();
    let lines = Lines::new(b);
    // Which moved lines take the child, decided on the lines as they will be.
    let mut label: Vec<(usize, usize, bool)> = vec![];
    for (ti, t) in b.transactions.iter().enumerate() {
        for (si, s) in t.splits.iter().enumerate() {
            if s.category_id.as_deref() == Some(id) {
                let mut moved = s.clone();
                moved.category_id = replacement.map(str::to_owned);
                label.push((ti, si, child.is_some() && carries(&lines, &loan_accounts, t, &moved)));
            }
        }
    }
    let template_carries: Vec<Vec<bool>> = list(b, "schedules")
        .map(|s| {
            splits_json(s)
                .map(|p| {
                    let peer = p["transferAccountId"].as_str().or(s["transaction"]["transferAccountId"].as_str());
                    let account = s["transaction"]["accountId"].as_str().unwrap_or_default();
                    child.is_some() && lines.eligible_at(account, peer, replacement) && !peer.is_some_and(|p| loan_accounts.contains(p))
                })
                .collect()
        })
        .collect();
    drop(lines);
    drop(index);
    for (ti, si, carry) in label {
        let s = &mut b.transactions[ti].splits[si];
        s.category_id = replacement.map(str::to_owned);
        s.extra.insert("unassigned".into(), json!(replacement.is_none()));
        set_child(s, if carry { child.clone() } else { None });
        if carry {
            counts.labeled += 1;
        } else if child.is_some() {
            counts.kept_plain += 1;
        }
    }
    // The deleted category's own subcategories go with it, wherever a stale copy was left.
    let clear = |s: &mut Split| {
        if child_of(s).is_some_and(|c| removed.contains(c)) {
            set_child(s, None);
        }
    };
    for t in &mut b.transactions {
        t.splits.iter_mut().for_each(clear);
    }
    if let Some(mut schedules) = crate::stored::schedules(b).map_err(ReplacementFailure::Execution)? {
        for (schedule, carries) in schedules.iter_mut().zip(template_carries) {
            for (line, carry) in schedule.transaction.splits.iter_mut().zip(carries) {
                if line.category() == Some(id) {
                    line.set_category(replacement);
                    line.set_child(if carry { child.as_deref() } else { None });
                } else if line.child().is_some_and(|c| removed.contains(c)) {
                    line.set_child(None);
                }
            }
        }
        crate::stored::put_schedules(b, &schedules);
    }
    for key in ["payees", "payeeRules"] {
        for record in b.extra.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
            if record["categoryId"] == id {
                record["categoryId"] = json!(replacement);
                set_reference(record, child.as_deref());
            } else if record[REFERENCE].as_str().is_some_and(|c| removed.contains(c)) {
                set_reference(record, None);
            }
        }
    }
    let members: BTreeSet<String> = funded.iter().cloned().collect();
    crate::stored::each_loan(b, |loan| {
        if loan.category_id != id {
            return;
        }
        if members.contains(&loan.account_id) && unlink {
            loan.category_id = String::new();
            // A funding loan's plan reads (`funded`): the one key changes, the rest as written.
            if let Kept::Set(Value::Object(plan)) = &mut loan.payoff_plan {
                plan.insert("fundFromCategory".into(), json!(false));
            }
        } else {
            loan.category_id = replacement.unwrap_or("").to_owned();
        }
    });
    if !members.is_empty() && !unlink {
        if let Some(dest) = b.categories.iter_mut().find(|c| Some(c.id.as_str()) == replacement) {
            let mut all: BTreeSet<String> = match target_of(dest) {
                Target::Loan => crate::funding::linked_loans(dest).unwrap_or_default().into_iter().collect(),
                _ => BTreeSet::new(),
            };
            all.extend(members.iter().cloned());
            if target_of(dest) == Target::Loan {
                dest.extra["goal"]["loanAccountIds"] = json!(all);
            } else {
                dest.extra.insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": all}));
                dest.target = 0;
                // The loans' goal replaces the whole target, its changes from later months too.
                dest.extra.remove(crate::target_changes::KEY);
            }
        }
    }
    if let Some(definitions) = b.extra.get_mut(KEY).and_then(Value::as_array_mut) {
        definitions.retain(|d| d["categoryId"] != id);
    }
    if counts.term_deposits.is_some() {
        crate::deposits::replace_category(b, id, replacement).map_err(ReplacementFailure::Execution)?;
    }
    crate::workflows::merge_assignments(b, id, replacement, &category.name, &r.at).map_err(ReplacementFailure::Execution)?;
    b.categories.retain(|c| c.id != id);
    if let Some(order) = b.extra.get_mut("categoryOrder").and_then(Value::as_array_mut) {
        order.retain(|v| v != id);
    }
    Ok(counts)
}

fn set_reference(record: &mut Value, child: Option<&str>) {
    let Some(map) = record.as_object_mut() else { return };
    match child {
        Some(child) => map.insert(REFERENCE.into(), json!(child)),
        None => map.remove(REFERENCE),
    };
}

/// One month's figures before and after.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figures {
    /// The deleted category's Available (before only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<i64>,
    /// The replacement's Available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replacement: Option<i64>,
    pub ready_to_assign: i64,
    /// Every category's overspending (negative or zero).
    pub overspending: i64,
    /// What card payment categories hold.
    pub reserved: i64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub month: String,
    pub before: Figures,
    pub after: Figures,
}

fn figures(b: &Budget, s: &Summary, source: &str, replacement: Option<&str>) -> Figures {
    let available = |id: &str| s.categories.iter().find(|c| c.id == id).map(|c| c.available);
    let payment: HashSet<&str> = b.categories.iter().filter(|c| c.payment_account().is_some()).map(|c| c.id.as_str()).collect();
    Figures {
        source: available(source),
        replacement: replacement.and_then(available),
        ready_to_assign: s.ready_to_assign,
        overspending: s.categories.iter().filter(|c| !payment.contains(c.id.as_str())).map(|c| c.available.min(0)).sum(),
        reserved: s.categories.iter().filter(|c| payment.contains(c.id.as_str())).map(|c| c.available).sum(),
    }
}

/// The months the category's assignments and postings fall in.
fn touched(b: &Budget, source: &str) -> BTreeSet<String> {
    let mut touched: BTreeSet<String> = b.assignments.iter().filter(|a| a.category_id == source).map(|a| a.month.clone()).collect();
    touched.extend(b.transactions.iter().filter(|t| t.splits.iter().any(|s| s.category_id.as_deref() == Some(source))).filter_map(|t| t.date.get(..7)).map(str::to_owned));
    touched
}

/// The month a client's before-and-after summary shows (`summaryMonth`): the later of the
/// calculation month and the last month the change moves. Not the last of `months`: that one is
/// the rollover after it, which holds none of the category's own money or lines, so on 17
/// December it would name January and miss December's overspending.
fn summary_month(b: &Budget, source: &str) -> Option<String> {
    let last = touched(b, source).last().cloned()?;
    let now = engine::calculation_month(b);
    Some(if last > now { last } else { now })
}

/// The affected months, before and after: from the earliest assignment or posting the change
/// moves through the later of the calculation month and the last one it moves (the summary
/// month), and the month after (where a rollover lands).
fn months(before: &Budget, after: &Budget, source: &str, replacement: Option<&str>) -> Result<Vec<Month>, String> {
    let (Some(first), Some(summary)) = (touched(before, source).first().cloned(), summary_month(before, source)) else { return Ok(vec![]) };
    let end = crate::calendar::shift_month(&summary, 1).unwrap_or_default();
    let old = engine::calculate_history(before, &end)?;
    let new = engine::calculate_history(after, &end)?;
    Ok(old
        .iter()
        .filter(|(m, _)| **m >= first)
        .filter_map(|(m, s)| {
            let n = new.get(m)?;
            Some(Month { month: m.clone(), before: figures(before, s, source, replacement), after: figures(after, n, source, replacement) })
        })
        .collect())
}

impl Request {
    pub(crate) fn source(&self) -> &str { &self.id }

    /// Broker accounts take their lines from this edit's own time on every device.
    pub(crate) fn settle(&self, b: &mut Budget) { crate::investments::settle_at(b, &self.at) }

    pub(crate) fn execute(&self, b: &Budget) -> Result<Option<Budget>, String> {
        if self.id.is_empty() || self.replacement.as_ref() == Some(&self.id) {
            return Err("Invalid category replacement".into());
        }
        // The source is consumed once. A removed destination or an invalidated
        // child/loan choice cannot authorize any part of the old replacement.
        if !b.categories.iter().any(|c| c.id == self.id)
            || self.replacement.as_ref().is_some_and(|id| !b.categories.iter().any(|c| c.id == *id))
            || (!self.explicit && usage(b, &self.id).used()) {
            return Ok(None);
        }
        let touched = crate::subcategories::Touched::all();
        let before = crate::subcategories::Before::capture(b, &touched);
        let mut after = b.clone();
        match perform_checked(&mut after, self) {
            Ok(_) => {}
            Err(ReplacementFailure::Unavailable(_)) => return Ok(None),
            Err(ReplacementFailure::Execution(error)) => return Err(error),
        }
        crate::subcategories::settle(&before, &mut after, &touched)?;
        self.settle(&mut after);
        crate::store::finalize_local(b, &mut after, false)?;
        Ok(Some(after))
    }
}

/// The budget after the request, as `deleteCategory` leaves it.
fn result(b: &Budget, r: &Request) -> Result<(Budget, Counts), String> {
    let touched = crate::subcategories::Touched::all();
    let before = crate::subcategories::Before::capture(b, &touched);
    let mut after = b.clone();
    let counts = perform(&mut after, r)?;
    crate::subcategories::settle(&before, &mut after, &touched)?;
    crate::loan_records::validate_write(Some(b), &after)?;
    crate::domain::validate(&after)?;
    Ok((after, counts))
}

/// `categoryReplacementPreview`: what `deleteCategory` with the same request would do, with
/// `months` before and after and `summaryMonth`, the one of them a summary shows.
pub fn preview(b: &Budget, p: &Value) -> Result<Value, String> {
    let r = read(p)?;
    let category = b.categories.iter().find(|c| c.id == r.id).ok_or_else(|| t!("Category not found."))?;
    let replacement = r.replacement.as_deref();
    let refusal = keep_refusal(b, &r.id, replacement);
    let index = Index::new(b);
    // The replacement's children a kept subcategory could be: one with the same name, active
    // (reuse) or archived (restore).
    let same_name: Vec<Value> = replacement
        .map(|dest| {
            index
                .children(dest)
                .filter(|d| name_key(&d.name) == name_key(&category.name))
                .map(|d| json!({"id": d.id, "name": d.name, "archived": d.archived}))
                .collect()
        })
        .unwrap_or_default();
    let usage = uses(b, &r.id);
    let funded = planned(b, &r.id);
    let destination = replacement.and_then(|id| b.categories.iter().find(|c| c.id == id));
    let mut out = json!({
        "id": r.id,
        "name": category.name,
        "replacement": replacement,
        "usage": usage,
        "used": usage.used(),
        "keepOffered": refusal.is_none(),
        "keepRefusal": refusal,
        "sameName": same_name,
        "fundedLoans": funded,
        "replacementTarget": destination.map(target_of),
    });
    // Its certificates and savings goals go first (`move_plans`): the rest is told apart from them.
    let mut base = std::borrow::Cow::Borrowed(b);
    if usage.savings_goals.is_some() || usage.term_deposits.is_some() {
        move_plans(base.to_mut(), p)?;
    }
    match result(&base, &r) {
        Ok((after, counts)) => {
            let counts = Counts { term_deposits: usage.term_deposits, savings_goals: usage.savings_goals, ..counts };
            let months = months(b, &after, &r.id, replacement)?;
            // Keeping a subcategory never changes money: the same replacement without it gives
            // the same figures.
            let same_as_plain = match r.keep {
                Some(_) => {
                    let plain = Request { keep: None, ..r.clone() };
                    let (other, _) = result(&base, &plain)?;
                    months == self::months(b, &other, &r.id, replacement)?
                }
                None => true,
            };
            let mut patch = serde_json::to_value(crate::patch::Patch::diff(&base, &after)).unwrap_or(Value::Null);
            strip_times(&mut patch);
            let body = json!({"request": normalized(p), "patch": patch, "months": months});
            let key = {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(crate::edit_review::canonical(&body).as_bytes()))
            };
            out["counts"] = json!(counts);
            out["summaryMonth"] = json!(summary_month(b, &r.id).filter(|_| !months.is_empty()));
            out["months"] = json!(months);
            out["sameAsPlain"] = json!(same_as_plain);
            out["previewKey"] = json!(key);
        }
        Err(e) => out["error"] = json!(e),
    }
    Ok(out)
}

fn normalized(p: &Value) -> Value {
    let mut p = p.clone();
    if let Some(map) = p.as_object_mut() {
        map.remove("confirmedPreviewKey");
        map.remove("type");
        map.retain(|_, v| !v.is_null());
    }
    p
}
fn strip_times(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("createdAt");
            map.remove("at");
            map.values_mut().for_each(strip_times);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_times),
        _ => {}
    }
}

/// `deleteCategory` (see the module's notes).
pub fn delete(b: &mut Budget, action: &Value) -> Result<(), String> {
    delete_recorded(b, action).map(|_| ())
}

pub(crate) fn delete_recorded(b: &mut Budget, action: &Value) -> Result<Request, String> {
    let r = read(action)?;
    let confirmed = action["confirmedPreviewKey"].as_str();
    if r.keep.is_some() || confirmed.is_some() {
        let shown = preview(b, action)?;
        if let Some(error) = shown["error"].as_str() {
            return Err(error.to_owned());
        }
        if confirmed != shown["previewKey"].as_str() {
            return Err(format!(
                "{} {}",
                crate::edit_review::STALE_PREVIEW,
                t!("The category or its history has changed since you checked. Check the new figures and confirm again.")
            ));
        }
    }
    if !r.explicit && uses(b, &r.id).used() {
        // Refused as `perform` refuses the rest, savings goals included.
        let name = b.categories.iter().find(|c| c.id == r.id).map(|c| c.name.clone()).unwrap_or_default();
        return Err(t!("{name} is still used. Choose where its history goes before deleting it.", name));
    }
    move_plans(b, action)?;
    let funded = !planned(b, &r.id).is_empty();
    let before = funded.then(|| b.clone());
    perform(b, &r)?;
    if let Some(before) = before {
        crate::loan_records::validate_write(Some(&before), b)?;
    }
    Ok(r)
}

#[cfg(test)]
mod tests;
