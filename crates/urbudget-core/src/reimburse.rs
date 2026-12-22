//! Reimbursements: money that comes back for something you paid, such as friends' shares of a
//! dinner or a work trip your employer pays back.
//!
//! A reimbursement is money in whose lines name the expense they pay back (`"reimburses"` on the
//! line) and carry that expense's categories, so the spending nets out in the categories it was
//! spent from, the way the envelope method records money coming back.
//!
//! - One expense can be paid back in parts, by several deposits, and one deposit can pay back
//!   several expenses, a line for each (an expense claim paid in one transfer).
//! - Nothing is written on the expense. What it has had back is the sum of the lines that name it,
//!   so the two can't disagree: a sync merges a reimbursement like any other edit, and deleting
//!   one takes it off the expense.
//! - The money comes in as a new deposit, or out of money in already that isn't a reimbursement
//!   yet (a bank file's deposit, say), which is split when only part of it is.
//! - On a split expense, each category gets back its share: all of it once the expense is paid
//!   back in full. What's left is what was spent less everything that came back, wherever it went,
//!   so changing an expense's categories afterwards doesn't let it be paid back twice.
//! - A link counts only while the expense it names exists and can be paid back. One to a deleted
//!   expense (or one since made a transfer) is inert: its line is free money in again, and the
//!   link comes back to life if the expense does (an undo).
//! - Money back has come in already: it's dated today or earlier, as a transaction dated later
//!   would wait in Scheduled, where it pays nothing back.
use crate::domain::{self, Budget, Cleared, Split, Transaction};
use crate::{ledger, t};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Reverse;

/// The line field naming the expense a line pays back.
pub const LINK: &str = "reimburses";
/// On the same line as LINK: true for a new reimbursement deposit, false for money
/// already recorded. Older budgets have neither, so a whole deposit needs a choice.
pub const NEW_DEPOSIT: &str = "reimbursementDeposit";
/// How many deposits `details` offers to pay back an expense.
const CANDIDATES: usize = 40;
/// How long before the expense a deposit can be for it (someone paying their share up front).
const DAYS_BEFORE: i64 = 14;

/// The expense a line pays back, when it's a reimbursement.
pub fn link(s: &Split) -> Option<&str> {
    if s.amount <= 0 || ledger::transfer(s).is_some() {
        return None;
    }
    s.extra.get(LINK).and_then(Value::as_str).filter(|id| !id.is_empty())
}

pub(crate) fn can_return(b: &Budget, t: &Transaction) -> bool {
    t.transfer_account_id.is_none() && !written_by_app(t) && on_budget(b, &t.account_id)
}

/// Edits can reuse a split's metadata even after it becomes spending or a
/// transfer. Never leave a deletion marker on that line.
pub(crate) fn clean_links(b: &Budget, t: &mut Transaction) {
    let eligible = can_return(b, t);
    for s in &mut t.splits {
        if !eligible || link(s).is_none_or(|id| id == t.id) {
            s.extra.remove(LINK);
            s.extra.remove(NEW_DEPOSIT);
        }
    }
}

/// Today on this device, as transactions date it.
fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// What an expense spent that can come back, by category in the order its lines name them: its
/// money-out lines that aren't transfers, as positive amounts.
fn spent_by_category(t: &Transaction) -> Vec<(Option<String>, i64)> {
    let mut out: Vec<(Option<String>, i64)> = vec![];
    for s in t.splits.iter().filter(|s| s.amount < 0 && ledger::transfer(s).is_none()) {
        match out.iter_mut().find(|(c, _)| *c == s.category_id) {
            Some((_, n)) => *n -= s.amount,
            None => out.push((s.category_id.clone(), -s.amount)),
        }
    }
    out
}

/// Find combined repayments exceeding an expense without scanning the
/// register separately for every expense. Inert links do not participate.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn overpaid(b: &Budget) -> std::collections::BTreeSet<String> {
    let mut paid = std::collections::HashMap::<&str, i64>::new();
    for t in &b.transactions {
        for s in &t.splits {
            if let Some(id) = link(s).filter(|id| *id != t.id && can_return(b, t)) {
                *paid.entry(id).or_default() += s.amount;
            }
        }
    }
    b.transactions.iter().filter_map(|t| {
        let total = paid.get(t.id.as_str())?;
        (check(b, t).is_ok() && *total > spent_by_category(t).iter().map(|(_, n)| n).sum::<i64>())
            .then(|| t.id.clone())
    }).collect()
}

/// The transactions every register marks for money back (desktop `reimbursedOf` and `paysBack`,
/// iOS and Android `Reimbursements`): spending that has had money back, in full or in part (its
/// "Reimbursed" label), and money in that pays something back ("Reimbursement"). Only links that
/// count make a mark: a line of money in a budget account naming other spending that is here and
/// can be paid back (see the module's notes). One transaction can carry both.
#[derive(Default)]
pub(crate) struct Marks<'b> {
    pub reimbursed: std::collections::HashSet<&'b str>,
    pub reimbursement: std::collections::HashSet<&'b str>,
}

/// [`Marks`] for the whole budget: one pass over its lines, and a second only when some line
/// names an expense.
pub(crate) fn marks(b: &Budget) -> Marks<'_> {
    let mut links: Vec<(&str, &str)> = vec![];
    for t in &b.transactions {
        let start = links.len();
        links.extend(t.splits.iter().filter_map(link).filter(|id| *id != t.id).map(|id| (t.id.as_str(), id)));
        if links.len() > start && !can_return(b, t) {
            links.truncate(start);
        }
    }
    if links.is_empty() {
        return Marks::default();
    }
    let named: std::collections::HashSet<&str> = links.iter().map(|(_, expense)| *expense).collect();
    let alive: std::collections::HashSet<&str> = b.transactions.iter()
        .filter(|t| named.contains(t.id.as_str()) && check(b, t).is_ok())
        .map(|t| t.id.as_str())
        .collect();
    let mut marks = Marks::default();
    for (deposit, expense) in links.into_iter().filter(|(_, expense)| alive.contains(expense)) {
        marks.reimbursement.insert(deposit);
        marks.reimbursed.insert(expense);
    }
    marks
}

/// What has come back for `expense` so far, by category, including categories the expense no
/// longer has (which `left` counts toward the whole).
fn returned_by_category(b: &Budget, expense: &str) -> Vec<(Option<String>, i64)> {
    let mut out: Vec<(Option<String>, i64)> = vec![];
    for (t, s) in b.transactions.iter().filter(|t| t.id != expense)
        .flat_map(|t| t.splits.iter().map(move |s| (t, s))) {
        if link(s) != Some(expense) || !can_return(b, t) {
            continue;
        }
        match out.iter_mut().find(|(c, _)| *c == s.category_id) {
            Some((_, n)) => *n += s.amount,
            None => out.push((s.category_id.clone(), s.amount)),
        }
    }
    out
}

fn on_budget(b: &Budget, account: &str) -> bool {
    b.accounts.iter().any(|a| a.id == account && a.on_budget())
}

/// Money the app wrote rather than the person: a broker's values and starting balances.
fn written_by_app(t: &Transaction) -> bool {
    t.extra.get("investment").is_some_and(|v| !v.is_null()) || ledger::starting_balance(t)
}

/// Why `t` can't be paid back, if it can't: it must be money out of a budget account to a
/// category (or Unassigned), not a transfer, and not money the app wrote.
fn check(b: &Budget, t: &Transaction) -> Result<(), String> {
    if t.transfer_account_id.is_some() {
        return Err(t!("A transfer can't be reimbursed. Reimburse spending instead."));
    }
    let spends = t.splits.iter().any(|s| s.amount < 0 && ledger::transfer(s).is_none());
    if !on_budget(b, &t.account_id) || written_by_app(t) || t.amount >= 0 || !spends {
        return Err(t!("Only spending from a budget account can be reimbursed."));
    }
    Ok(())
}

/// The expense `id`, if it's one that can be paid back.
fn expense<'b>(b: &'b Budget, id: &str) -> Result<&'b Transaction, String> {
    let t = b
        .transactions
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| t!("That transaction no longer exists."))?;
    check(b, t)?;
    Ok(t)
}

/// The expenses links can name now: the ones that exist and can be paid back. A link to any other
/// id is inert (see the module's notes).
struct Live<'b>(std::collections::HashMap<&'b str, &'b Transaction>, &'b Budget);
impl<'b> Live<'b> {
    fn new(b: &'b Budget) -> Self {
        Self(b.transactions.iter().map(|t| (t.id.as_str(), t)).collect(), b)
    }
    fn alive(&self, id: &str) -> bool {
        self.0.get(id).is_some_and(|t| check(self.1, t).is_ok())
    }
    /// A line that's money in and pays nothing back that still counts: free to pay something back.
    fn free_line(&self, s: &Split) -> bool {
        s.amount > 0 && ledger::transfer(s).is_none() && link(s).is_none_or(|id| !self.alive(id))
    }
    /// How much of a deposit is free. None for a transaction that can't take a reimbursement.
    fn free(&self, t: &Transaction) -> Option<i64> {
        if t.transfer_account_id.is_some() || !on_budget(self.1, &t.account_id) || written_by_app(t) {
            return None;
        }
        let free: i64 = t.splits.iter().filter(|s| self.free_line(s)).map(|s| s.amount).sum();
        (free > 0).then_some(free)
    }
}

/// Divides `amount` between the categories still owed something, in proportion to what each is
/// owed, so paying back the whole remainder returns each category exactly what it spent. Cents
/// that don't divide go to the largest remainders, then to the categories named first.
fn shares(owed: &[(Option<String>, i64)], amount: i64) -> Vec<(Option<String>, i64)> {
    let weights: Vec<i64> = owed.iter().map(|(_, n)| *n).collect();
    owed.iter().zip(divide(&weights, amount)).filter(|(_, n)| *n > 0).map(|((c, _), n)| (c.clone(), n)).collect()
}

/// What's left to come back for an expense, and what each of its categories is still owed. The
/// whole is what was spent less everything that came back, whichever categories it went to: an
/// expense re-categorised after it was paid back isn't open again. The categories' shares never
/// add up to less than that, so an amount up to it can always be divided between them.
fn left(b: &Budget, t: &Transaction) -> (i64, Vec<(Option<String>, i64)>) {
    let returned = returned_by_category(b, &t.id);
    let spent = spent_by_category(t);
    let whole = spent.iter().map(|(_, n)| n).sum::<i64>() - returned.iter().map(|(_, n)| n).sum::<i64>();
    let owed: Vec<_> = spent
        .into_iter()
        .map(|(c, n)| {
            let back = returned.iter().find(|(r, _)| *r == c).map_or(0, |(_, n)| *n);
            (c, (n - back).max(0))
        })
        .collect();
    (whole.max(0).min(owed.iter().map(|(_, n)| n).sum()), owed)
}

/// A share of money back: a category, a child of it or none, and cents.
type Share = (Option<String>, Option<String>, i64);

/// The most lines a transaction can have (`domain::validate`).
pub const MAX_LINES: usize = 100;
/// The error prefix for money back that fits only with less detail: the person confirms the
/// preview, then the write is sent again with its `confirmedPreviewKey` (plan 3.4).
pub const CONFIRM_REDUCED_DETAIL: &str = "CONFIRM_REDUCED_DETAIL:";

/// Divides `amount` in proportion to `weights` by integer largest remainder: cents that don't
/// divide go to the largest remainders, then to the ones named first.
fn divide(weights: &[i64], amount: i64) -> Vec<i64> {
    let total: i64 = weights.iter().sum();
    if total <= 0 {
        return vec![0; weights.len()];
    }
    let mut out: Vec<(i64, i128)> = weights
        .iter()
        .map(|n| {
            let exact = i128::from(amount) * i128::from(*n);
            let share = exact / i128::from(total);
            (share as i64, exact - share * i128::from(total))
        })
        .collect();
    let mut left = amount - out.iter().map(|(n, _)| n).sum::<i64>();
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by_key(|&i| Reverse(out[i].1));
    for i in order {
        if left == 0 {
            break;
        }
        out[i].0 += 1;
        left -= 1;
    }
    out.into_iter().map(|(n, _)| n).collect()
}

/// Splits each category's share between the children the expense spent it under (plan 3.4):
/// the expense's lines in that category grouped by the child they count under, the parent's
/// own spending one more group, in the order they first appear; less what earlier money back
/// for the expense already returned to each group (never below nothing). A category's share
/// up to what the groups still have is divided between them in proportion; anything beyond
/// goes to the parent's own. A category with no detail keeps one plain share.
fn detail(b: &Budget, expense: &Transaction, by_category: &[(Option<String>, i64)]) -> Vec<Share> {
    use crate::subcategories::{Index, Lines};
    let (index, lines) = (Index::new(b), Lines::new(b));
    let child = |t: &Transaction, s: &Split| index.line_child(&lines, t, s).map(|d| d.id.clone());
    let mut out = vec![];
    for (category, amount) in by_category {
        let Some(category) = category else {
            out.push((None, None, *amount));
            continue;
        };
        let mut groups: Vec<(Option<String>, i64)> = vec![];
        for s in expense.splits.iter().filter(|s| s.amount < 0 && ledger::transfer(s).is_none() && s.category_id.as_ref() == Some(category)) {
            let key = child(expense, s);
            match groups.iter_mut().find(|(c, _)| *c == key) {
                Some((_, n)) => *n -= s.amount,
                None => groups.push((key, -s.amount)),
            }
        }
        for (t, s) in b.transactions.iter().filter(|t| t.id != expense.id).flat_map(|t| t.splits.iter().map(move |s| (t, s))) {
            if link(s) != Some(expense.id.as_str()) || s.category_id.as_ref() != Some(category) || !can_return(b, t) {
                continue;
            }
            let key = child(t, s);
            if let Some((_, n)) = groups.iter_mut().find(|(c, _)| *c == key) {
                *n = (*n - s.amount).max(0);
            }
        }
        let weights: Vec<i64> = groups.iter().map(|(_, n)| *n).collect();
        let covered = (*amount).min(weights.iter().sum());
        let mut parts: Vec<(Option<String>, i64)> = groups.into_iter().map(|(c, _)| c).zip(divide(&weights, covered)).collect();
        let rest = amount - covered;
        if rest > 0 {
            match parts.iter_mut().find(|(c, _)| c.is_none()) {
                Some((_, n)) => *n += rest,
                None => parts.push((None, rest)),
            }
        }
        out.extend(parts.into_iter().filter(|(_, n)| *n > 0).map(|(c, n)| (Some(category.clone()), c, n)));
    }
    out
}

/// A line paying back `expense` from `category` (and `child`).
fn line(expense: &str, category: Option<String>, child: Option<String>, amount: i64, new_deposit: bool) -> Split {
    let mut s = Split { extra: Default::default(), category_id: None, amount };
    mark(&mut s, expense, category, child, new_deposit);
    s
}
/// Makes `s` money back for `expense`: its category and child (or none) set explicitly, and
/// both reimbursement fields.
fn mark(s: &mut Split, expense: &str, category: Option<String>, child: Option<String>, new_deposit: bool) {
    ledger::set_category(s, category);
    crate::subcategories::set_child(s, child);
    s.extra.insert(LINK.into(), json!(expense));
    s.extra.insert(NEW_DEPOSIT.into(), json!(new_deposit));
}

/// A new deposit that pays an expense back.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Deposit {
    pub id: String,
    pub account_id: String,
    pub date: String,
    #[serde(default)]
    pub payee: Option<String>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub status: Option<Cleared>,
}

/// Records `amount` (positive cents) coming back for an expense: as a new deposit, or out of a
/// deposit already recorded. Exactly one of the two. `confirmedPreviewKey` is the
/// `reimbursementPreview` key the person confirmed, when they confirmed one.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub expense_id: String,
    pub amount: i64,
    #[serde(default)]
    pub deposit: Option<Deposit>,
    #[serde(default)]
    pub existing_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_preview_key: Option<String>,
}

/// Where the money goes: a checked new deposit, or the index of a deposit with the inert links
/// its lines may reuse.
enum Target {
    New(Deposit),
    Existing(usize, std::collections::HashSet<String>),
}

/// What a reimbursement would write (`reimbursementPreview`): its shares, the lines the deposit
/// ends with, whether the detail was reduced to fit and the key a confirmation sends back.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub allocations: Vec<Allocation>,
    /// Lines the deposit has after this.
    pub line_count: usize,
    /// Lines it would have with every share's detail (more than [`MAX_LINES`] when reduced).
    pub full_line_count: usize,
    /// The subcategory detail had to go to fit: each category's share is one line of its own.
    pub reduced_detail: bool,
    pub preview_key: String,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Allocation {
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    pub amount: i64,
}

/// Checks a request and finds its target, as `reimburse` refuses: see there.
fn target(b: &Budget, request: &Request, expense: &Transaction) -> Result<Target, String> {
    match (&request.deposit, &request.existing_id) {
        (Some(deposit), None) => {
            let account = b.accounts.iter().find(|a| a.id == deposit.account_id);
            if !account.is_some_and(|a| a.on_budget() && !a.archived) {
                return Err(t!("Choose a budget account for the money that came back."));
            }
            if !domain::valid_date(&deposit.date) {
                return Err(t!("Choose the date the money came back."));
            }
            if deposit.date > today() {
                return Err(t!("Choose today or an earlier date for money that came back."));
            }
            if b.transactions.iter().any(|t| t.id == deposit.id) {
                return Err(t!("That reimbursement has been recorded already."));
            }
            Ok(Target::New(deposit.clone()))
        }
        (None, Some(existing)) => {
            if *existing == expense.id {
                return Err(t!("Choose money that came in, not the expense itself."));
            }
            let index = b.transactions.iter().position(|t| t.id == *existing).ok_or_else(|| t!("That transaction no longer exists."))?;
            let live = Live::new(b);
            let deposit = &b.transactions[index];
            let available = live.free(deposit).unwrap_or(0);
            if available <= 0 {
                return Err(t!("That isn't money in, or it's all a reimbursement already."));
            }
            if request.amount > available {
                return Err(t!("That deposit doesn't have that much left to use."));
            }
            // Its lines' inert links, which the money may now go to instead.
            let dead = deposit.splits.iter().filter_map(link).filter(|l| !live.alive(l)).map(str::to_owned).collect();
            Ok(Target::Existing(index, dead))
        }
        _ => Err(t!("Choose where the money came back to.")),
    }
}

/// How many lines the target ends with for these shares.
fn lines_after(b: &Budget, expense: &str, target: &Target, shares: &[Share]) -> usize {
    match target {
        Target::New(_) => shares.len(),
        Target::Existing(index, dead) => {
            let mut copy = b.transactions[*index].clone();
            carve(&mut copy, expense, shares.to_vec(), dead);
            copy.splits.len()
        }
    }
}

/// A transaction as a key reads it: without the times a preview and its write can't share.
fn keyed(t: &Transaction) -> Value {
    let mut v = serde_json::to_value(t).unwrap_or(Value::Null);
    if let Some(map) = v.as_object_mut() {
        map.remove("createdAt");
        map.remove("updatedAt");
    }
    v
}

/// The plan both `reimbursementPreview` and `reimburse` follow, so what the person confirms is
/// what is written. A deposit that would pass [`MAX_LINES`] tries again from the request with
/// one plain share per category; one that still doesn't fit is refused.
fn plan(b: &Budget, request: &Request) -> Result<(Target, Vec<Share>, Preview), String> {
    let expense = expense(b, &request.expense_id)?;
    let (remaining, owed) = left(b, expense);
    if remaining <= 0 {
        return Err(t!("This has been reimbursed in full already."));
    }
    if request.amount <= 0 || !domain::valid_money(request.amount) {
        return Err(t!("Enter how much came back."));
    }
    if request.amount > remaining {
        return Err(t!("That's more than what's left to reimburse."));
    }
    let target = target(b, request, expense)?;
    let by_category = shares(&owed, request.amount);
    let full = detail(b, expense, &by_category);
    let full_count = lines_after(b, &expense.id, &target, &full);
    let (chosen, count, reduced) = if full_count <= MAX_LINES {
        (full, full_count, false)
    } else {
        let plain: Vec<Share> = by_category.iter().map(|(c, n)| (c.clone(), None, *n)).collect();
        let count = lines_after(b, &expense.id, &target, &plain);
        if count > MAX_LINES {
            return Err(t!(
                "A transaction can have up to 100 lines, and this deposit would need {count}. Record the money as a new deposit, or use one with fewer lines.",
                count = count
            ));
        }
        (plain, count, true)
    };
    // What the preview depends on: the request, the expense, the money back it has had, the
    // deposit, the expense's categories' subcategories, and the plan itself.
    let mut normalized = request.clone();
    normalized.confirmed_preview_key = None;
    let repaid: Vec<Value> = b
        .transactions
        .iter()
        .filter(|t| t.id != expense.id && t.splits.iter().any(|s| link(s) == Some(expense.id.as_str())))
        .map(keyed)
        .collect();
    let deposit = match &target {
        Target::Existing(index, _) => keyed(&b.transactions[*index]),
        Target::New(_) => Value::Null,
    };
    let categories: std::collections::HashSet<&str> = expense.splits.iter().filter_map(|s| s.category_id.as_deref()).collect();
    let index = crate::subcategories::Index::new(b);
    let definitions: Vec<&crate::subcategories::Definition> = index.list().iter().filter(|d| categories.contains(d.category_id.as_str())).collect();
    let definitions = serde_json::to_value(definitions).unwrap_or(Value::Null);
    let body = json!({"request": normalized, "expense": keyed(expense), "repaid": repaid, "deposit": deposit,
        "definitions": definitions, "shares": chosen, "count": count, "reduced": reduced});
    let key = {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(crate::edit_review::canonical(&body).as_bytes()))
    };
    let preview = Preview {
        allocations: chosen.iter().map(|(c, s, n)| Allocation { category_id: c.clone(), subcategory_id: s.clone(), amount: *n }).collect(),
        line_count: count,
        full_line_count: full_count,
        reduced_detail: reduced,
        preview_key: key,
    };
    Ok((target, chosen, preview))
}

/// `reimbursementPreview`: what `reimburse` would write for the same request.
pub fn preview(b: &Budget, request: &Request) -> Result<Preview, String> {
    plan(b, request).map(|(_, _, preview)| preview)
}

/// Writes money back for an expense (see [`Request`]). With every share's detail it writes
/// without a confirmation. Detail reduced to fit needs the person's confirmation of the current
/// preview (`CONFIRM_REDUCED_DETAIL:` without one); a confirmation of a preview that no longer
/// holds (even one whose full detail now fits) is refused with `STALE_PREVIEW:`. Neither
/// changes anything: preview again and ask again.
pub fn reimburse(mut b: Budget, request: Request) -> Result<Budget, String> {
    let (target, shares, preview) = plan(&b, &request)?;
    match request.confirmed_preview_key.as_deref() {
        Some(key) if key != preview.preview_key => {
            return Err(format!(
                "{} {}",
                crate::edit_review::STALE_PREVIEW,
                t!("The expense, the deposit or what came back has changed since you checked. Check the new split and confirm again.")
            ));
        }
        None if preview.reduced_detail => {
            return Err(format!(
                "{CONFIRM_REDUCED_DETAIL} {}",
                t!(
                    "This deposit can only take {count} lines, so each category's share goes on one line without its subcategories. Confirm to save it that way.",
                    count = MAX_LINES
                )
            ));
        }
        _ => {}
    }
    let id = request.expense_id.clone();
    match target {
        Target::New(deposit) => {
            let payee = deposit.payee.as_deref().map(str::to_owned).unwrap_or_else(|| b.transactions.iter().find(|t| t.id == id).map(|t| t.payee.clone()).unwrap_or_default());
            let mut extra = serde_json::Map::new();
            extra.insert("approved".into(), json!(true));
            extra.insert("createdAt".into(), json!(domain::stamp_now()));
            b.transactions.push(Transaction {
                extra: extra.into(),
                id: deposit.id,
                date: deposit.date,
                account_id: deposit.account_id,
                payee: payee.trim().to_owned(),
                memo: deposit.memo.trim().to_owned(),
                amount: request.amount,
                status: deposit.status.unwrap_or(Cleared::Uncleared),
                splits: shares.into_iter().map(|(c, s, n)| line(&id, c, s, n, true)).collect(),
                transfer_account_id: None,
                transfer_status: None,
            });
        }
        Target::Existing(index, dead) => carve(&mut b.transactions[index], &id, shares, &dead),
    }
    // The desktop runs this outside `commands::apply`, so it checks what it leaves itself.
    domain::validate(&b)?;
    Ok(b)
}

/// Takes the shares out of the deposit's free lines (`dead` names the inert links that may be
/// among them), in order. A line a share uses up whole becomes the reimbursement line itself,
/// keeping what it carries (a bank's id for it, its memo); otherwise the line is made smaller and
/// the share added as a line of its own. Every line it writes gets its category and child set
/// explicitly, and both reimbursement fields.
fn carve(t: &mut Transaction, expense: &str, shares: Vec<Share>, dead: &std::collections::HashSet<String>) {
    let is_free = |s: &Split| s.amount > 0 && ledger::transfer(s).is_none() && link(s).is_none_or(|l| dead.contains(l));
    let mut emptied = vec![];
    let mut added = vec![];
    let mut cursor = 0;
    for (category, child, mut amount) in shares {
        while amount > 0 {
            while cursor < t.splits.len() && !is_free(&t.splits[cursor]) {
                cursor += 1;
            }
            let Some(s) = t.splits.get_mut(cursor) else { break };
            if s.amount == amount {
                mark(s, expense, category.clone(), child.clone(), false);
                amount = 0;
                cursor += 1;
            } else if s.amount > amount {
                s.amount -= amount;
                added.push(line(expense, category.clone(), child.clone(), amount, false));
                amount = 0;
            } else {
                // The share needs more than this line: all of it, and the rest from the next.
                let take = s.amount;
                s.amount = 0;
                emptied.push(cursor);
                added.push(line(expense, category.clone(), child.clone(), take, false));
                amount -= take;
                cursor += 1;
            }
        }
    }
    // Only the lines used up here go; a zero line it had already (a memo of the bank's) stays.
    let mut index = 0;
    t.splits.retain(|_| {
        index += 1;
        !emptied.contains(&(index - 1))
    });
    t.splits.extend(added);
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Reversal {
    Delete,
    Unlink,
    Choose,
}

/// Check the current lines even when the deposit was originally created here. A later
/// edit may have added another expense or a bank import may have matched the deposit.
pub(crate) fn reversal(t: &Transaction, expense: &str) -> Reversal {
    let imported = |extra: &domain::Extra| {
        ["source", "bankImportIds", "bankImportMatches", "scheduleId"].iter()
            .any(|key| extra.get(*key).is_some_and(|v| !v.is_null()))
            || extra.get("hasImportSource") == Some(&Value::Bool(true))
    };
    if t.id == expense || t.amount <= 0 || t.transfer_account_id.is_some() || written_by_app(t)
        || imported(&t.extra) || t.splits.is_empty() || t.splits.iter().any(|s| {
            s.amount <= 0 || link(s) != Some(expense) || ledger::transfer(s).is_some()
                || imported(&s.extra) || s.extra.get(NEW_DEPOSIT) == Some(&Value::Bool(false))
        })
    {
        Reversal::Unlink
    } else if t.splits.iter().all(|s| s.extra.get(NEW_DEPOSIT) == Some(&Value::Bool(true))) {
        Reversal::Delete
    } else {
        Reversal::Choose
    }
}

/// Reverse a reimbursement as one undoable edit. Only a dedicated deposit can be
/// deleted. Unmarked legacy deposits require explicit confirmation for deletion.
pub fn reverse(mut b: Budget, transaction: &str, expense: &str, delete_transaction: Option<bool>) -> Result<Budget, String> {
    let index = b
        .transactions
        .iter()
        .position(|t| t.id == transaction)
        .ok_or_else(|| t!("That transaction no longer exists."))?;
    let eligible = can_return(&b, &b.transactions[index]);
    let t = &mut b.transactions[index];
    if !eligible || transaction == expense || !t.splits.iter().any(|s| link(s) == Some(expense)) {
        return Err(t!("That isn't a reimbursement for this transaction."));
    }
    let action = reversal(t, expense);
    if delete_transaction.unwrap_or(action == Reversal::Delete) {
        if action == Reversal::Unlink {
            return Err(t!("Matching transaction changed or was already matched. Preview again."));
        }
        b.transactions.remove(index);
    } else {
        for s in t.splits.iter_mut().filter(|s| link(s) == Some(expense)) {
            s.extra.remove(LINK);
            s.extra.remove(NEW_DEPOSIT);
        }
    }
    domain::validate(&b)?;
    Ok(b)
}

/// A reimbursement an expense has had.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Returned {
    pub transaction_id: String,
    pub reversal: Reversal,
    pub date: String,
    pub account_id: String,
    pub payee: String,
    pub memo: String,
    /// What of this transaction pays the expense back.
    pub amount: i64,
}

/// Money in that could pay an expense back.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub transaction_id: String,
    pub date: String,
    pub account_id: String,
    pub payee: String,
    pub memo: String,
    /// The whole deposit.
    pub amount: i64,
    /// What of it isn't a reimbursement yet.
    pub free: i64,
    /// Whether what's free is exactly what's left to reimburse.
    pub exact: bool,
}

/// An expense's reimbursements, what's left, and what could pay it back.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub expense_id: String,
    /// What it spent that can come back.
    pub spent: i64,
    pub reimbursed: i64,
    pub remaining: i64,
    /// Oldest first.
    pub reimbursements: Vec<Returned>,
    /// Money in already that could be it: what matches what's left first, then the deposits
    /// nearest after the expense.
    pub candidates: Vec<Candidate>,
    /// The original account, or no selection if it has since been closed.
    pub account_id: Option<String>,
}

pub fn details(b: &Budget, expense_id: &str) -> Result<Details, String> {
    let e = expense(b, expense_id)?;
    let spent: i64 = spent_by_category(e).iter().map(|(_, n)| n).sum();
    let (remaining, _) = left(b, e);
    let live = Live::new(b);
    let today = today();
    let mut reimbursements: Vec<(&Transaction, Returned)> = b
        .transactions
        .iter()
        .filter(|t| t.id != e.id)
        .filter_map(|t| {
            let amount: i64 = t.splits.iter().filter(|s| link(s) == Some(&e.id)).map(|s| s.amount).sum();
            (amount > 0 && can_return(b, t)).then(|| {
                (t, Returned {
                    transaction_id: t.id.clone(),
                    reversal: reversal(t, &e.id),
                    date: t.date.clone(),
                    account_id: t.account_id.clone(),
                    payee: t.payee.clone(),
                    memo: t.memo.clone(),
                    amount,
                })
            })
        })
        .collect();
    reimbursements.sort_by(|(a, _), (b, _)| domain::added_order(a, b));
    let reimbursed = reimbursements.iter().map(|(_, r)| r.amount).sum();
    let day = |d: &str| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok();
    let start = day(&e.date);
    let mut candidates: Vec<(bool, bool, i64, Candidate)> = b
        .transactions
        .iter()
        .filter(|t| t.id != e.id)
        // Money that has come in: one dated ahead waits in Scheduled, paying nothing back.
        .filter(|t| t.date <= today)
        .filter_map(|t| {
            let free = live.free(t)?;
            let gap = match (start, day(&t.date)) {
                (Some(s), Some(d)) => (d - s).num_days(),
                _ => return None,
            };
            if gap < -DAYS_BEFORE {
                return None;
            }
            let exact = free == remaining;
            Some((exact, gap >= 0, gap.abs(), Candidate {
                transaction_id: t.id.clone(),
                date: t.date.clone(),
                account_id: t.account_id.clone(),
                payee: t.payee.clone(),
                memo: t.memo.clone(),
                amount: t.amount,
                free,
                exact,
            }))
        })
        .collect();
    candidates.sort_by_key(|(exact, after, gap, _)| (Reverse(*exact), Reverse(*after), *gap));
    candidates.truncate(CANDIDATES);
    let account_id = b.accounts.iter().find(|a| a.id == e.account_id && !a.archived && a.on_budget())
        .map(|a| a.id.clone());
    Ok(Details {
        expense_id: e.id.clone(),
        spent,
        reimbursed,
        remaining,
        reimbursements: reimbursements.into_iter().map(|(_, r)| r).collect(),
        candidates: candidates.into_iter().map(|(_, _, _, c)| c).collect(),
        account_id,
    })
}

/// How much of an expense has come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BackState {
    None,
    Partial,
    Full,
}

/// One expense in `reimbursements`: what it spent that can come back (its money-out lines that
/// aren't transfers, positive), what has come back (the counting links' lines), and so its state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseBack {
    pub spent: i64,
    pub reimbursed: i64,
    /// none while nothing has come back, full once it's at least `spent`, else partial.
    pub state: BackState,
}

/// `reimbursements`: every register's money-back marks at once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Each expense with money back, by its ID; with `ids`, those expenses too when they can be
    /// paid back, though nothing has come back yet. An expense left out can't be paid back or has
    /// had nothing back.
    pub expenses: std::collections::BTreeMap<String, ExpenseBack>,
    /// Money in that pays something back (a "Reimbursement"), in register order.
    pub deposits: Vec<String>,
}

/// `reimbursements {ids?}`: only links that count, as `marks` reads them.
pub fn overview(b: &Budget, ids: Option<&std::collections::HashSet<String>>) -> Overview {
    let by_id: std::collections::HashMap<&str, &Transaction> = b.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut alive = std::collections::HashMap::<&str, bool>::new();
    let mut back = std::collections::HashMap::<&str, i64>::new();
    let mut out = Overview::default();
    for t in b.transactions.iter().filter(|t| can_return(b, t)) {
        let mut pays = false;
        for s in &t.splits {
            let Some(id) = link(s).filter(|id| *id != t.id) else { continue };
            let counts = *alive.entry(id).or_insert_with(|| by_id.get(id).is_some_and(|e| check(b, e).is_ok()));
            if counts {
                *back.entry(id).or_default() += s.amount;
                pays = true;
            }
        }
        if pays { out.deposits.push(t.id.clone()); }
    }
    let figures = |t: &Transaction, reimbursed: i64| {
        let spent = spent_by_category(t).iter().map(|(_, n)| n).sum::<i64>();
        let state = if reimbursed <= 0 { BackState::None } else if reimbursed >= spent { BackState::Full } else { BackState::Partial };
        ExpenseBack { spent, reimbursed, state }
    };
    for (id, reimbursed) in back {
        if let Some(t) = by_id.get(id) { out.expenses.insert(t.id.clone(), figures(t, reimbursed)); }
    }
    for id in ids.into_iter().flatten() {
        if let Some(t) = by_id.get(id.as_str()).filter(|t| check(b, t).is_ok()) {
            out.expenses.entry(id.clone()).or_insert_with(|| figures(t, 0));
        }
    }
    out
}

#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Account, AccountKind, Category};
    use crate::test_support::{purchase, sample};

    /// A budget with a checking account, two spending categories, and a dinner of 120.00 paid on
    /// the card.
    fn budget() -> Budget {
        let mut b = sample();
        b.accounts.push(Account {
            extra: Default::default(),
            id: "checking".into(),
            name: "Checking".into(),
            kind: AccountKind::Cash,
            opening_balance: 50_000,
            archived: false,
        });
        b.categories.push(Category {
            extra: Default::default(),
            id: "home".into(),
            name: "Home".into(),
            group: "Living".into(),
            target: 0,
        });
        let mut dinner = purchase();
        dinner.id = "dinner".into();
        dinner.amount = -12_000;
        dinner.splits[0].amount = -12_000;
        b.transactions.push(dinner);
        b
    }
    fn deposit(id: &str, account: &str, date: &str) -> Deposit {
        Deposit {
            id: id.into(),
            account_id: account.into(),
            date: date.into(),
            payee: Some(" Sam ".into()),
            memo: String::new(),
            status: None,
        }
    }
    fn new_deposit(expense: &str, amount: i64, id: &str) -> Request {
        Request {
            expense_id: expense.into(),
            amount,
            deposit: Some(deposit(id, "checking", "2026-10-20")),
            existing_id: None,
            confirmed_preview_key: None,
        }
    }
    fn from_existing(expense: &str, amount: i64, existing: &str) -> Request {
        Request { expense_id: expense.into(), amount, deposit: None, existing_id: Some(existing.into()), confirmed_preview_key: None }
    }
    fn find<'b>(b: &'b Budget, id: &str) -> &'b Transaction {
        b.transactions.iter().find(|t| t.id == id).unwrap()
    }
    fn food_activity(b: &Budget) -> i64 {
        domain::calculate(b, "2026-10").unwrap().categories.iter().find(|c| c.id == "food").unwrap().activity
    }

    /// A transaction on `account` with these lines (category, amount, the account a transfer line
    /// moves money to), its amount their sum.
    fn spending(id: &str, account: &str, lines: &[(Option<&str>, i64, Option<&str>)]) -> Transaction {
        let mut t = purchase();
        (t.id, t.account_id) = (id.into(), account.into());
        t.splits = lines.iter().map(|&(category, amount, to)| {
            let mut s = purchase().splits.remove(0);
            (s.category_id, s.amount) = (category.map(Into::into), amount);
            if let Some(to) = to { s.extra.insert("transferAccountId".into(), json!(to)); }
            s
        }).collect();
        t.amount = t.splits.iter().map(|s| s.amount).sum();
        t
    }

    /// What can come back is the person's own spending from a budget account: not a tracking or
    /// off-budget account's, not a broker's entry or a starting balance the app wrote, not a
    /// transfer or money out that's only transfer lines, and not money in.
    #[test]
    fn only_spending_from_a_budget_account_by_the_person_can_come_back() {
        let mut b = budget();
        for (id, kind, on_budget) in [("house", AccountKind::Tracking, true), ("aside", AccountKind::Cash, false)] {
            let mut account = Account { extra: Default::default(), id: id.into(), name: id.into(), kind, opening_balance: 0, archived: false };
            if !on_budget { account.extra.insert("onBudget".into(), json!(false)); }
            b.accounts.push(account);
        }
        let mut moved = spending("move", "checking", &[(None, -2_000, None)]);
        (moved.transfer_account_id, moved.transfer_status) = (Some("card".into()), Some(Cleared::Cleared));
        let mut broker = spending("broker", "checking", &[(Some("food"), -300, None)]);
        broker.extra.insert("investment".into(), json!({"kind": "fee"}));
        let mut opening = spending("opening", "card", &[(None, -45_000, None)]);
        opening.payee = "Starting Balance".into();
        opening.extra.insert("startingBalance".into(), json!(true));
        b.transactions.extend([
            spending("lunch", "checking", &[(Some("food"), -1_500, None)]),
            moved,
            spending("valuation", "house", &[(Some("home"), -5_000, None)]),
            spending("outside", "aside", &[(Some("food"), -900, None)]),
            broker,
            opening,
            spending("pay", "checking", &[(None, 9_000, None)]),
            spending("split-move", "checking", &[(None, -500, Some("card"))]),
        ]);
        domain::validate(&b).unwrap();
        let ids: std::collections::HashSet<String> = b.transactions.iter().map(|t| t.id.clone()).collect();
        let can: Vec<String> = overview(&b, Some(&ids)).expenses.into_keys().collect();
        assert_eq!(can, ["dinner", "lunch"]);
        for id in ["move", "valuation", "outside", "broker", "opening", "pay", "split-move"] {
            assert!(check(&b, find(&b, id)).is_err(), "{id}");
            assert!(preview(&b, &new_deposit(id, 100, "back")).is_err(), "{id}");
        }
        // A starting balance is the app's only when it's marked and named so.
        b.transactions.iter_mut().find(|t| t.id == "opening").unwrap().extra.insert("startingBalance".into(), json!(false));
        assert!(overview(&b, Some(&ids)).expenses.contains_key("opening"));
    }

    /// What an expense spent is its money-out lines that aren't transfers, by category in the order
    /// its lines name them; money in on its own lines, even one paying itself back, isn't spent.
    #[test]
    fn what_an_expense_spent_leaves_transfer_lines_out() {
        let mut b = budget();
        let mixed = spending("mixed", "checking", &[(Some("food"), -5_000, None), (None, -3_000, Some("card")), (Some("home"), 1_000, None)]);
        let mut itself = spending("itself", "checking", &[(Some("food"), -1_000, None), (Some("food"), 300, None)]);
        itself.splits[1].extra.insert(LINK.into(), json!("itself"));
        let split = spending("split", "checking", &[(Some("food"), -1_000, None), (Some("home"), -1_000, None), (Some("food"), -500, None), (None, -500, None)]);
        assert_eq!(spent_by_category(&mixed), [(Some("food".into()), 5_000)]);
        assert_eq!(spent_by_category(&split), [(Some("food".into()), 1_500), (Some("home".into()), 1_000), (None, 500)]);
        b.transactions.extend([mixed, itself, split]);
        domain::validate(&b).unwrap();
        let ids = ["mixed", "itself", "split"].map(String::from).into_iter().collect();
        let spent: Vec<i64> = ["itself", "mixed", "split"].iter().map(|id| overview(&b, Some(&ids)).expenses[*id].spent).collect();
        assert_eq!(spent, [1_000, 5_000, 3_000]);
        assert_eq!(details(&b, "mixed").unwrap().spent, 5_000);
    }

    #[test]
    fn an_outflow_or_transfer_is_never_a_repayment_even_with_legacy_metadata() {
        let original = reimburse(budget(), new_deposit("dinner", 12_000, "back")).unwrap();
        for transfer in [false, true] {
            let mut b = original.clone();
            let row = b.transactions.last_mut().unwrap();
            if transfer {
                row.transfer_account_id = Some("cash".into());
                row.transfer_status = Some(Cleared::Cleared);
                row.splits[0].category_id = None;
            } else {
                row.amount = -12_000;
                row.splits[0].amount = row.amount;
            }
            let changed = row.clone();
            for snapshot in [&b, &crate::workflows::upsert_transaction(original.clone(), changed.clone()).unwrap()] {
                let d = details(snapshot, "dinner").unwrap();
                assert_eq!((d.reimbursed, d.remaining), (0, 12_000));
                assert!(d.reimbursements.is_empty());
                assert!(reverse(snapshot.clone(), "back", "dinner", Some(true)).is_err());
                assert!(reimburse(snapshot.clone(), new_deposit("dinner", 24_000, "twice")).is_err());
            }
            let saved = crate::workflows::upsert_transaction(original.clone(), changed).unwrap();
            let extras = &find(&saved, "back").splits[0].extra;
            assert!(!extras.contains_key(LINK) && !extras.contains_key(NEW_DEPOSIT));
        }
    }

    #[test]
    fn concurrent_repayments_need_a_choice_only_when_the_combination_overpays() {
        use crate::sync_merge::{merge_reviewed, ReviewedChoice, ReviewedChoices};
        let base = budget();
        let mut local = reimburse(base.clone(), new_deposit("dinner", 12_000, "one")).unwrap();
        let mut cloud = reimburse(base.clone(), new_deposit("dinner", 12_000, "two")).unwrap();
        local.name = "Edited locally".into();
        cloud.transactions[0].memo = "Other edit".into();
        for (later, earlier) in [(&local, &cloud), (&cloud, &local)] {
            let automatic = crate::sync_merge::merge_automatic(Some(&base), later, earlier).unwrap();
            assert!(automatic.conflicts.is_empty());
            let result = &automatic.budget;
            assert_eq!(result.name, "Edited locally");
            assert_eq!(result.transactions[0].memo, "Other edit");
            assert_eq!(find(result, "one").amount, 12_000);
            assert_eq!(find(result, "two").amount, 12_000);
            assert_eq!(details(result, "dinner").unwrap().reimbursed, 24_000);
        }
        let pending = merge_reviewed(Some(&base), &local, &cloud, &Default::default()).unwrap();
        assert_eq!(pending.conflicts.len(), 1);
        let c = &pending.conflicts[0];
        assert_eq!(c.kind, "transaction");
        for (side, kept) in [("local", "one"), ("cloud", "two")] {
            let answer = ReviewedChoice { side: side.into(), fingerprint: c.fingerprint.clone() };
            let merged = merge_reviewed(Some(&base), &local, &cloud, &ReviewedChoices::from([(c.key.clone(), answer)])).unwrap();
            assert!(merged.conflicts.is_empty());
            assert_eq!(merged.budget.name, "Edited locally");
            assert_eq!(merged.budget.transactions[0].memo, "Other edit");
            let d = details(&merged.budget, "dinner").unwrap();
            assert_eq!(d.reimbursed, 12_000);
            assert_eq!(d.reimbursements[0].transaction_id, kept);
        }
        let first = reimburse(base.clone(), new_deposit("dinner", 4_000, "first")).unwrap();
        let second = reimburse(base.clone(), new_deposit("dinner", 8_000, "second")).unwrap();
        let combined = merge_reviewed(Some(&base), &first, &second, &Default::default()).unwrap();
        assert!(combined.conflicts.is_empty());
        assert_eq!(details(&combined.budget, "dinner").unwrap().reimbursed, 12_000);
    }

    #[test]
    fn a_partial_then_the_rest_nets_the_category_to_nothing() {
        let b = budget();
        assert_eq!(food_activity(&b), -12_000);
        let b = reimburse(b, new_deposit("dinner", 4_000, "back-1")).unwrap();
        domain::validate(&b).unwrap();
        let back = find(&b, "back-1");
        assert_eq!((back.amount, back.payee.as_str(), back.status), (4_000, "Sam", Cleared::Uncleared));
        assert_eq!(back.splits.len(), 1);
        assert_eq!(back.splits[0].category_id.as_deref(), Some("food"));
        assert_eq!(link(&back.splits[0]), Some("dinner"));
        assert!(back.created_at().is_some());
        assert_eq!(food_activity(&b), -8_000, "the money back is taken off the spending");

        let d = details(&b, "dinner").unwrap();
        assert_eq!((d.spent, d.reimbursed, d.remaining), (12_000, 4_000, 8_000));
        assert_eq!(d.reimbursements[0].transaction_id, "back-1");
        assert_eq!(d.account_id.as_deref(), Some("card"), "the purchase account even after a different partial deposit");

        let err = reimburse(b.clone(), new_deposit("dinner", 8_001, "back-2")).unwrap_err();
        assert!(err.contains("more than"), "{err}");
        let b = reimburse(b, new_deposit("dinner", 8_000, "back-2")).unwrap();
        assert_eq!(food_activity(&b), 0);
        assert_eq!(details(&b, "dinner").unwrap().remaining, 0);
        let err = reimburse(b, new_deposit("dinner", 1, "back-3")).unwrap_err();
        assert!(err.contains("in full"), "{err}");
    }

    #[test]
    fn a_split_expense_gets_each_category_its_share_and_all_of_it_at_the_end() {
        let mut b = budget();
        let t = b.transactions.iter_mut().find(|t| t.id == "dinner").unwrap();
        t.amount = -10_000;
        t.splits = vec![
            Split { extra: Default::default(), category_id: Some("food".into()), amount: -7_001 },
            Split { extra: Default::default(), category_id: Some("home".into()), amount: -2_999 },
        ];
        let b = reimburse(b, new_deposit("dinner", 5_000, "half")).unwrap();
        let lines: Vec<_> = find(&b, "half").splits.iter().map(|s| (s.category_id.clone().unwrap(), s.amount)).collect();
        assert_eq!(lines, [("food".to_string(), 3_501), ("home".to_string(), 1_499)]);
        // The rest returns exactly what each category has still to get back.
        let b = reimburse(b, new_deposit("dinner", 5_000, "rest")).unwrap();
        let lines: Vec<_> = find(&b, "rest").splits.iter().map(|s| (s.category_id.clone().unwrap(), s.amount)).collect();
        assert_eq!(lines, [("food".to_string(), 3_500), ("home".to_string(), 1_500)]);
        domain::validate(&b).unwrap();
        let b = reverse(b, "half", "dinner", Some(true)).unwrap();
        assert_eq!(details(&b, "dinner").unwrap().remaining, 5_000);
        assert_eq!(food_activity(&b), -3_501);
        assert_eq!(find(&b, "rest").amount, 5_000);
    }

    #[test]
    fn a_deposit_already_in_pays_back_whole_or_in_part_and_keeps_what_it_carries() {
        let mut b = budget();
        let mut pay = purchase();
        pay.id = "transfer-in".into();
        pay.account_id = "checking".into();
        pay.date = "2026-10-22".into();
        pay.payee = "ACME".into();
        pay.amount = 20_000;
        pay.splits[0].amount = 20_000;
        pay.splits[0].category_id = None;
        pay.splits[0].extra.insert("id".into(), json!("bank-line-7"));
        b.transactions.push(pay);
        let mut taxi = purchase();
        taxi.id = "taxi".into();
        taxi.amount = -8_000;
        taxi.splits[0].amount = -8_000;
        b.transactions.push(taxi);

        let d = details(&b, "dinner").unwrap();
        assert_eq!(d.candidates.len(), 1);
        assert_eq!((d.candidates[0].free, d.candidates[0].exact), (20_000, false));

        // 120.00 of the 200.00 pays back dinner; the rest stays as it was.
        let b = reimburse(b, from_existing("dinner", 12_000, "transfer-in")).unwrap();
        let t = find(&b, "transfer-in");
        assert_eq!(t.amount, 20_000);
        assert_eq!(t.splits.len(), 2);
        assert_eq!((t.splits[0].category_id.as_deref(), t.splits[0].amount, link(&t.splits[0])), (None, 8_000, None));
        assert_eq!((t.splits[1].category_id.as_deref(), t.splits[1].amount, link(&t.splits[1])), (Some("food"), 12_000, Some("dinner")));
        domain::validate(&b).unwrap();

        // The 80.00 left matches the taxi exactly, and becomes its line, keeping the bank's id.
        let d = details(&b, "taxi").unwrap();
        assert_eq!((d.candidates[0].free, d.candidates[0].exact), (8_000, true));
        let b = reimburse(b, from_existing("taxi", 8_000, "transfer-in")).unwrap();
        let t = find(&b, "transfer-in");
        assert_eq!(t.splits.len(), 2);
        assert_eq!(link(&t.splits[0]), Some("taxi"));
        assert_eq!(t.splits[0].extra.get("id"), Some(&json!("bank-line-7")));
        assert_eq!(t.splits[0].category_id.as_deref(), Some("food"));
        assert!(details(&b, "taxi").unwrap().candidates.is_empty(), "nothing of it is free now");
        assert_eq!(food_activity(&b), 0);

        let undone = reverse(b.clone(), "transfer-in", "dinner", None).unwrap();
        assert_eq!(find(&undone, "transfer-in").amount, 20_000);
        assert_eq!(details(&undone, "taxi").unwrap().reimbursed, 8_000);
        assert_eq!(details(&undone, "dinner").unwrap().remaining, 12_000);

        let err = reimburse(b.clone(), from_existing("dinner", 1, "transfer-in")).unwrap_err();
        assert!(err.contains("in full"), "{err}");
        let err = reimburse(b, from_existing("taxi", 1, "taxi")).unwrap_err();
        assert!(err.contains("in full"), "{err}");
    }

    #[test]
    fn a_share_can_take_several_free_lines() {
        let mut b = budget();
        let mut pay = purchase();
        pay.id = "two-lines".into();
        pay.account_id = "checking".into();
        pay.amount = 10_000;
        pay.splits = vec![
            Split { extra: Default::default(), category_id: None, amount: 3_000 },
            Split { extra: Default::default(), category_id: Some("home".into()), amount: 7_000 },
        ];
        b.transactions.push(pay);
        let b = reimburse(b, from_existing("dinner", 9_000, "two-lines")).unwrap();
        let t = find(&b, "two-lines");
        let lines: Vec<_> = t.splits.iter().map(|s| (s.category_id.as_deref(), s.amount, link(s))).collect();
        assert_eq!(lines, [(Some("home"), 1_000, None), (Some("food"), 3_000, Some("dinner")), (Some("food"), 6_000, Some("dinner"))]);
        domain::validate(&b).unwrap();
        assert_eq!(details(&b, "dinner").unwrap().reimbursed, 9_000);
    }

    #[test]
    fn what_cant_be_reimbursed_or_used_says_why() {
        let mut b = budget();
        let mut transfer = purchase();
        transfer.id = "move".into();
        transfer.transfer_account_id = Some("checking".into());
        transfer.transfer_status = Some(Cleared::Uncleared);
        transfer.splits.clear();
        b.transactions.push(transfer);
        let mut income = purchase();
        income.id = "pay".into();
        income.amount = 5_000;
        income.splits[0].amount = 5_000;
        b.transactions.push(income);
        for (id, says) in [("move", "transfer"), ("pay", "Only spending"), ("gone", "no longer")] {
            let err = details(&b, id).unwrap_err();
            assert!(err.contains(says), "{id}: {err}");
        }
        let err = reimburse(b.clone(), new_deposit("dinner", 0, "x")).unwrap_err();
        assert!(err.contains("how much"), "{err}");
        let mut req = new_deposit("dinner", 100, "x");
        req.existing_id = Some("pay".into());
        assert!(reimburse(b.clone(), req).unwrap_err().contains("where"));
        let req = Request { deposit: None, ..new_deposit("dinner", 100, "x") };
        assert!(reimburse(b.clone(), req).unwrap_err().contains("where"));
        let mut req = new_deposit("dinner", 100, "pay");
        assert!(reimburse(b.clone(), req.clone()).unwrap_err().contains("already"));
        req.deposit.as_mut().unwrap().id = "x".into();
        req.deposit.as_mut().unwrap().date = "2026-02-30".into();
        assert!(reimburse(b.clone(), req.clone()).unwrap_err().contains("date"));
        req.deposit.as_mut().unwrap().date = "2026-10-20".into();
        req.deposit.as_mut().unwrap().account_id = "nowhere".into();
        assert!(reimburse(b.clone(), req).unwrap_err().contains("budget account"));
        let err = reimburse(b.clone(), from_existing("dinner", 6_000, "pay")).unwrap_err();
        assert!(err.contains("doesn't have that much"), "{err}");
        let err = reimburse(b, from_existing("dinner", 100, "dinner")).unwrap_err();
        assert!(err.contains("not the expense"), "{err}");
    }

    #[test]
    fn reversing_a_dedicated_deposit_deletes_it_and_reopens_the_expense() {
        let original = budget();
        let b = reimburse(original.clone(), new_deposit("dinner", 4_000, "back")).unwrap();
        assert_eq!(details(&b, "dinner").unwrap().reimbursements[0].reversal, Reversal::Delete);
        assert_eq!(reverse(b, "back", "dinner", None).unwrap(), original);
    }

    #[test]
    fn legacy_deposits_need_an_explicit_choice_to_delete() {
        let mut b = reimburse(budget(), new_deposit("dinner", 4_000, "back")).unwrap();
        b.transactions.last_mut().unwrap().splits[0].extra.remove(NEW_DEPOSIT);
        assert_eq!(details(&b, "dinner").unwrap().reimbursements[0].reversal, Reversal::Choose);
        assert_eq!(reverse(b.clone(), "back", "dinner", Some(true)).unwrap(), budget());
        let b = reverse(b, "back", "dinner", None).unwrap();
        let t = find(&b, "back");
        assert_eq!((t.amount, t.splits[0].category_id.as_deref(), link(&t.splits[0])), (4_000, Some("food"), None));
        assert_eq!(details(&b, "dinner").unwrap().reimbursed, 0);
        assert!(reverse(b, "back", "dinner", None).unwrap_err().contains("isn't a reimbursement"));
    }

    #[test]
    fn a_linked_deposit_cannot_be_deleted_even_when_it_matches_exactly() {
        let b = reimburse(budget(), new_deposit("dinner", 4_000, "back")).unwrap();
        let b = reverse(b, "back", "dinner", Some(false)).unwrap();
        let b = reimburse(b, from_existing("dinner", 4_000, "back")).unwrap();
        assert_eq!(details(&b, "dinner").unwrap().reimbursements[0].reversal, Reversal::Unlink);
        assert!(reverse(b.clone(), "back", "dinner", Some(true)).is_err());
        let b = reverse(b, "back", "dinner", None).unwrap();
        let t = find(&b, "back");
        assert_eq!((t.amount, link(&t.splits[0])), (4_000, None));
        assert!(!t.splits[0].extra.contains_key(NEW_DEPOSIT));
    }

    #[test]
    fn reversing_rechecks_for_new_bank_matches_and_other_lines() {
        let mut b = reimburse(budget(), new_deposit("dinner", 4_000, "back")).unwrap();
        b.transactions.last_mut().unwrap().extra.insert("bankImportIds".into(), json!(["import"]));
        assert!(reverse(b.clone(), "back", "dinner", Some(true)).is_err());
        let t = b.transactions.last_mut().unwrap();
        t.extra.remove("bankImportIds");
        t.extra.remove("bankImportRows");
        t.amount += 500;
        t.splits.push(Split { extra: Default::default(), category_id: Some("home".into()), amount: 500 });
        assert!(reverse(b.clone(), "back", "dinner", Some(true)).is_err());
        let kept = reverse(b, "back", "dinner", None).unwrap();
        assert_eq!(find(&kept, "back").amount, 4_500);
        assert_eq!(details(&kept, "dinner").unwrap().reimbursed, 0);
    }

    #[test]
    fn re_categorising_a_paid_back_expense_doesnt_open_it_again() {
        let b = reimburse(budget(), new_deposit("dinner", 12_000, "back")).unwrap();
        let mut b = b;
        b.transactions.iter_mut().find(|t| t.id == "dinner").unwrap().splits[0].category_id = Some("home".into());
        let d = details(&b, "dinner").unwrap();
        assert_eq!((d.spent, d.reimbursed, d.remaining), (12_000, 12_000, 0));
        assert!(reimburse(b, new_deposit("dinner", 1, "again")).unwrap_err().contains("in full"));

        // Split, half back, then its lines moved between the categories: half is still left.
        let mut b = budget();
        let t = b.transactions.iter_mut().find(|t| t.id == "dinner").unwrap();
        t.amount = -10_000;
        t.splits = vec![
            Split { extra: Default::default(), category_id: Some("food".into()), amount: -7_001 },
            Split { extra: Default::default(), category_id: Some("home".into()), amount: -2_999 },
        ];
        let mut b = reimburse(b, new_deposit("dinner", 5_000, "half")).unwrap();
        let t = b.transactions.iter_mut().find(|t| t.id == "dinner").unwrap();
        t.splits[0].amount = -2_000;
        t.splits[1].amount = -8_000;
        assert_eq!(details(&b, "dinner").unwrap().remaining, 5_000);
        let b = reimburse(b, new_deposit("dinner", 5_000, "rest")).unwrap();
        assert_eq!(find(&b, "rest").splits.iter().map(|s| s.amount).sum::<i64>(), 5_000);
        assert_eq!(details(&b, "dinner").unwrap().remaining, 0);
    }

    #[test]
    fn money_back_is_dated_today_or_earlier() {
        let mut req = new_deposit("dinner", 1_000, "later");
        req.deposit.as_mut().unwrap().date = "2999-01-01".into();
        assert!(reimburse(budget(), req).unwrap_err().contains("earlier"));
        let mut b = budget();
        let mut ahead = purchase();
        ahead.id = "ahead".into();
        ahead.account_id = "checking".into();
        ahead.date = "2999-01-01".into();
        ahead.amount = 12_000;
        ahead.splits[0].amount = 12_000;
        ahead.splits[0].category_id = None;
        b.transactions.push(ahead);
        assert!(details(&b, "dinner").unwrap().candidates.is_empty(), "one dated ahead waits in Scheduled");
    }

    #[test]
    fn a_link_to_an_expense_that_is_gone_is_inert_until_it_comes_back() {
        let b = reimburse(budget(), new_deposit("dinner", 4_000, "back")).unwrap();
        let mut gone = b.clone();
        gone.transactions.retain(|t| t.id != "dinner");
        let mut taxi = purchase();
        taxi.id = "taxi".into();
        taxi.amount = -4_000;
        taxi.splits[0].amount = -4_000;
        gone.transactions.push(taxi.clone());
        // Its money is free again: it can pay back something else, and the link moves there.
        let d = details(&gone, "taxi").unwrap();
        assert_eq!((d.candidates.len(), d.candidates[0].free), (1, 4_000));
        let used = reimburse(gone.clone(), from_existing("taxi", 4_000, "back")).unwrap();
        assert_eq!(link(&find(&used, "back").splits[0]), Some("taxi"));
        // Undone, the expense is back and so is its reimbursement.
        let mut undone = gone;
        undone.transactions.push(b.transactions.iter().find(|t| t.id == "dinner").unwrap().clone());
        assert_eq!(details(&undone, "dinner").unwrap().reimbursed, 4_000);
        assert!(details(&undone, "taxi").unwrap().candidates.is_empty());
    }

    #[test]
    fn carving_keeps_a_zero_line_the_deposit_had() {
        let mut b = budget();
        let mut pay = purchase();
        pay.id = "pay".into();
        pay.account_id = "checking".into();
        pay.amount = 12_000;
        let mut note = Split { extra: Default::default(), category_id: None, amount: 0 };
        note.extra.insert("memo".into(), json!("Bank note"));
        pay.splits = vec![note, Split { extra: Default::default(), category_id: None, amount: 5_000 }, Split { extra: Default::default(), category_id: None, amount: 7_000 }];
        b.transactions.push(pay);
        let b = reimburse(b, from_existing("dinner", 12_000, "pay")).unwrap();
        let t = find(&b, "pay");
        assert_eq!(t.splits[0].extra.get("memo"), Some(&json!("Bank note")));
        assert_eq!(t.splits.iter().map(|s| s.amount).sum::<i64>(), 12_000);
        domain::validate(&b).unwrap();
    }

    #[test]
    fn a_copy_of_a_reimbursement_pays_nothing_back() {
        let b = reimburse(budget(), new_deposit("dinner", 4_000, "back")).unwrap();
        let b = crate::workflows::apply(b, &json!({"type":"bulk","ids":["back"],"operation":"duplicate"})).unwrap();
        assert_eq!(b.transactions.iter().filter(|t| t.amount == 4_000).count(), 2);
        assert_eq!(details(&b, "dinner").unwrap().reimbursed, 4_000);
    }

    #[test]
    fn the_engine_commands_reach_it() {
        let params = json!({"expenseId":"dinner","amount":4_000,"deposit":{"id":"back","accountId":"checking","date":"2026-10-20","payee":"Sam"}});
        let b = crate::commands::apply(budget(), "reimburse", &params).unwrap().budget;
        let read = crate::commands::read(&b, "reimbursement", &json!({"expenseId":"dinner"})).unwrap();
        assert_eq!((read["spent"].as_i64(), read["reimbursed"].as_i64(), read["remaining"].as_i64()), (Some(12_000), Some(4_000), Some(8_000)));
        assert_eq!(read["reimbursements"][0]["payee"], "Sam");
        let bad = json!({"expenseId":"dinner","amount":1,"deposit":{"id":"x","accountId":"checking","date":"2026-10-20"},"extra":true});
        assert!(crate::commands::apply(budget(), "reimburse", &bad).err().unwrap().contains("Invalid reimbursement"));
        let b = crate::commands::apply(b, "unreimburse", &json!({"transactionId":"back","expenseId":"dinner"})).unwrap().budget;
        assert_eq!(details(&b, "dinner").unwrap().reimbursed, 0);
    }

    #[test]
    fn candidates_put_an_exact_match_first_then_the_nearest_after() {
        let mut b = budget();
        for (id, date, amount) in [
            ("way-before", "2026-09-01", 12_000),
            ("just-before", "2026-10-10", 3_000),
            ("after-far", "2026-11-30", 2_000),
            ("after-near", "2026-10-16", 1_000),
            ("exact-late", "2026-12-01", 12_000),
        ] {
            let mut t = purchase();
            t.id = id.into();
            t.account_id = "checking".into();
            t.date = date.into();
            t.amount = amount;
            t.splits[0].amount = amount;
            t.splits[0].category_id = None;
            b.transactions.push(t);
        }
        let order: Vec<_> = details(&b, "dinner").unwrap().candidates.into_iter().map(|c| c.transaction_id).collect();
        assert_eq!(order, ["exact-late", "after-near", "after-far", "just-before"]);
    }

    #[test]
    fn a_new_deposit_defaults_to_the_original_account_unless_closed() {
        let mut b = budget();
        assert_eq!(details(&b, "dinner").unwrap().account_id.as_deref(), Some("card"));
        b.accounts.iter_mut().find(|a| a.id == "card").unwrap().archived = true;
        assert_eq!(details(&b, "dinner").unwrap().account_id, None);
        b.transactions.last_mut().unwrap().account_id = "checking".into();
        assert_eq!(details(&b, "dinner").unwrap().account_id.as_deref(), Some("checking"));
    }

    #[test]
    fn reimbursing_from_unassigned_spending_returns_it_to_unassigned() {
        let mut b = budget();
        let t = b.transactions.iter_mut().find(|t| t.id == "dinner").unwrap();
        ledger::set_category(&mut t.splits[0], None);
        let b = reimburse(b, new_deposit("dinner", 1_000, "back")).unwrap();
        let s = &find(&b, "back").splits[0];
        assert_eq!((s.category_id.as_deref(), s.extra.get("unassigned")), (None, Some(&json!(true))));
    }

    #[test]
    fn shares_round_to_the_cent_and_add_up() {
        let owed = vec![(Some("a".to_string()), 1), (Some("b".to_string()), 1), (Some("c".to_string()), 1)];
        assert_eq!(shares(&owed, 2).iter().map(|(_, n)| *n).collect::<Vec<_>>(), [1, 1]);
        assert_eq!(shares(&owed, 3).iter().map(|(_, n)| *n).sum::<i64>(), 3);
        let big = vec![(Some("a".to_string()), 999_999_999_999), (Some("b".to_string()), 1)];
        assert_eq!(shares(&big, 1_000_000_000_000).iter().map(|(_, n)| *n).collect::<Vec<_>>(), [999_999_999_999, 1]);
    }
}
