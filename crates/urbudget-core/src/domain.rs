use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use crate::t;

pub(crate) const MAX_AMOUNT: i64 = 1_000_000_000_000;
pub(crate) const MAX_SAFE_TOTAL: i64 = 9_000_000_000_000_000;
pub(crate) const MAX_LEDGER_ENTRIES: usize = 500_000;
pub(crate) const MAX_TRANSACTION_SPLITS: usize = 1_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
    pub schema_version: u32,
    pub name: String,
    pub currency: String,
    pub accounts: Vec<Account>,
    pub categories: Vec<Category>,
    pub transactions: Vec<Transaction>,
    pub assignments: Vec<Assignment>,
}
/// The schema of a budget the app makes from nothing: a blank or template budget, setup's, an
/// import from YNAB, or a fresh start.
pub const NEW_BUDGET_SCHEMA: u32 = crate::format::NEW_BUDGET_SCHEMA;
/// The schema of a budget whose file or copy doesn't say one: what every budget had before.
pub const ABSENT_BUDGET_SCHEMA: u32 = crate::format::DEFAULT_BUDGET_SCHEMA;

impl Budget {
    /// A blank budget starts at the compatible floor. Copies keep their original schema.
    pub fn brand_new() -> Self {
        Self { schema_version: NEW_BUDGET_SCHEMA, ..Self::default() }
    }
}
/// An empty budget value at [`ABSENT_BUDGET_SCHEMA`], as one that doesn't say its schema is read.
/// A budget the app makes from nothing starts from [`Budget::brand_new`] instead.
impl Default for Budget {
    fn default() -> Self {
        Self {
            schema_version: ABSENT_BUDGET_SCHEMA,
            extra: Map::new(),
            name: "My budget".into(),
            currency: "SAR".into(),
            accounts: vec![],
            categories: vec![],
            transactions: vec![],
            assignments: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    pub opening_balance: i64,
    pub archived: bool,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    Cash,
    Credit,
    Tracking,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
    pub id: String,
    pub name: String,
    pub group: String,
    pub target: i64,
}
/// A record's fields beyond the ones the app models (an import's source data, links), kept as
/// they arrived. Copies of a budget share them until one copy changes them: on an imported
/// budget they are most of each transaction, and every edit copies the budget at least once.
#[derive(Clone, Debug, Default)]
pub struct Extra(Arc<Map<String, Value>>);
impl Deref for Extra {
    type Target = Map<String, Value>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl DerefMut for Extra {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}
impl PartialEq for Extra {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}
impl From<Map<String, Value>> for Extra {
    fn from(map: Map<String, Value>) -> Self {
        Self(Arc::new(map))
    }
}
impl Serialize for Extra {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for Extra {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Map::deserialize(deserializer).map(Self::from)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    #[serde(default, flatten)]
    pub extra: Extra,
    pub id: String,
    pub date: String,
    pub account_id: String,
    pub payee: String,
    pub memo: String,
    pub amount: i64,
    pub status: Cleared,
    pub splits: Vec<Split>,
    pub transfer_account_id: Option<String>,
    pub transfer_status: Option<Cleared>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Cleared {
    Uncleared,
    Cleared,
    Reconciled,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    #[serde(default, flatten)]
    pub extra: Extra,
    pub category_id: Option<String>,
    pub amount: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
    pub month: String,
    pub category_id: String,
    pub amount: i64,
}

/// Whether `value` is a day as budgets write one ("2026-10-05"). Every check of a budget asks this
/// of every row, so it reads the digits where they stand.
pub(crate) fn valid_date(value: &str) -> bool {
    let b = value.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' { return false; }
    let (Some(year), Some(month), Some(day)) = (digits(&b[..4]), digits(&b[5..7]), digits(&b[8..])) else { return false };
    NaiveDate::from_ymd_opt(year as i32, month, day).is_some()
}
/// Whether `value` is a month as budgets write one ("2026-10").
pub fn valid_month(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 7 && b[4] == b'-' && digits(&b[..4]).is_some() && digits(&b[5..]).is_some_and(|m| (1..=12).contains(&m))
}
fn digits(text: &[u8]) -> Option<u32> {
    text.iter().try_fold(0, |n, c| c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0')))
}
/// Currencies written without decimals (the desktop's `usesWholeUnits` has the same). Amounts in
/// them are still kept in hundredths.
pub const WHOLE_UNIT_CURRENCIES: [&str; 16] =
    ["BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF"];
/// Whether `currency` is written without decimals (`WHOLE_UNIT_CURRENCIES`).
pub fn whole_units(currency: &str) -> bool {
    WHOLE_UNIT_CURRENCIES.contains(&currency)
}
/// A currency code as budgets keep one: three capital letters ("USD").
pub fn currency_code(value: &str) -> bool {
    value.len() == 3 && value.bytes().all(|b| b.is_ascii_uppercase())
}
pub(crate) fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 100
}
pub(crate) fn valid_text(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 200
}
pub(crate) fn valid_money(value: i64) -> bool {
    (-MAX_AMOUNT..=MAX_AMOUNT).contains(&value)
}

/// Bound derived allocations and monthly replay work as well as saved record counts.
/// Multiplication saturates so even a malformed request cannot wrap the size check.
pub(crate) fn validate_history_workload(months: usize, categories: usize, accounts: usize, credit: usize) -> Result<(), String> {
    let rows = months.saturating_mul(categories.saturating_add(accounts).max(1));
    let matrix = categories.saturating_mul(credit);
    if rows > 2_000_000 || matrix > 2_000_000 || months.saturating_mul(matrix) > 50_000_000 {
        return Err(t!("This calculation exceeds the supported history size. Choose a shorter history or reduce the number of accounts and categories."));
    }
    Ok(())
}

pub(crate) fn valid_posting_text(row:&Transaction) -> bool {
    row.payee.len() <= 200 && row.memo.len() <= 5000
}

pub fn validate(b: &Budget) -> Result<(), String> {
    if KNOWN_VALID.with_borrow(|known| known.iter().any(|k| std::ptr::eq(*k, b))) {
        return Ok(());
    }
    validate_part(b, Usage::default())?;
    crate::savings::validate(b)?;
    crate::deposits::validate(b)
}

thread_local! {
    /// The budgets `known_valid` is running with, on this thread.
    static KNOWN_VALID: std::cell::RefCell<Vec<*const Budget>> = const { std::cell::RefCell::new(vec![]) };
}
/// Runs `f`, in which `validate(b)` answers at once: its caller has just checked `b`, or it's what
/// the budget's file holds, which is checked before it's written. An edit's totals and a page's
/// facts then don't each go over every transaction again. Only for this very value, which stays
/// borrowed and so can't change until `f` is done. A copy is checked as usual.
/// Debug assertions also check the caller's precondition on entry.
pub fn known_valid<T>(b: &Budget, f: impl FnOnce() -> T) -> T {
    #[cfg(debug_assertions)]
    if let Err(e) = validate(b) { panic!("known_valid: {e}"); }
    struct Leave;
    impl Drop for Leave {
        fn drop(&mut self) { KNOWN_VALID.with_borrow_mut(|known| known.pop()); }
    }
    KNOWN_VALID.with_borrow_mut(|known| known.push(b));
    let _leave = Leave;
    f()
}

/// Contributions from records outside a transaction-only projection. The same
/// validator checks a complete budget and a subset with unmodified totals.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(crate) struct Usage {
    rows: usize,
    splits: usize,
    entries: usize,
    amount: i128,
}

impl Usage {
    pub(crate) fn excluding(self, part: Self) -> Option<Self> {
        Some(Self {
            rows: self.rows.checked_sub(part.rows)?,
            splits: self.splits.checked_sub(part.splits)?,
            entries: self.entries.checked_sub(part.entries)?,
            amount: self.amount.checked_sub(part.amount).filter(|n| *n >= 0)?,
        })
    }
}

#[test]
fn dates_are_read_as_the_calendar_library_reads_them() {
    let library = |v: &str| v.len() == 10 && NaiveDate::parse_from_str(v, "%Y-%m-%d").is_ok_and(|d| d.to_string() == v);
    for year in ["0000", "0001", "1900", "2000", "2023", "2024", "2100", "9999", "+202", " 202", "-001", "20a4"] {
        for month in 0..=14 {
            for dash in ["-", "/"] {
                let m = format!("{year}{dash}{month:02}");
                assert_eq!(valid_month(&m), library(&format!("{m}-01")), "{m}");
                for day in 0..=33 {
                    let d = format!("{m}{dash}{day:02}");
                    assert_eq!(valid_date(&d), library(&d), "{d}");
                }
            }
        }
    }
    for odd in ["", "2024-1-01 ", "2024-01-1 ", "2024-01-+1", "2024-+1-01", "2024-01", "\u{662}\u{660}\u{662}\u{664}-\u{660}\u{661}", "2024-01-\u{e9}", "2024-01-010"] {
        assert_eq!(valid_date(odd), library(odd), "{odd}");
        assert_eq!(valid_month(odd), odd.len() == 7 && library(&format!("{odd}-01")), "{odd}");
    }
}
#[test]
fn a_known_valid_budget_is_that_value_only_and_only_meanwhile() {
    let good = crate::test_support::sample();
    let mut bad = good.clone();
    bad.name.clear();
    known_valid(&good, || {
        assert!(validate(&good).is_ok());
        assert!(validate(&bad).is_err(), "another budget is still checked");
        assert!(known_valid(&good.clone(), || validate(&good)).is_ok());
    });
    assert!(KNOWN_VALID.with_borrow(Vec::is_empty));
    #[cfg(debug_assertions)]
    assert!(std::panic::catch_unwind(|| known_valid(&bad, || ())).is_err());
    let _ = std::panic::catch_unwind(|| known_valid(&good, || panic!("inside")));
    assert!(KNOWN_VALID.with_borrow(Vec::is_empty), "a panic leaves nothing behind");
    assert!(validate(&bad).is_err(), "ordinary validation still runs outside the scope");
}

#[test]
fn register_projection_includes_untouched_capacity_and_money() {
    let mut subset = crate::test_support::sample();
    subset.transactions.push(crate::test_support::purchase());
    let used = validate_part(&subset, Usage::default()).unwrap();
    for outside in [
        Usage { rows: 200_000, ..Default::default() },
        Usage { entries: MAX_LEDGER_ENTRIES, ..Default::default() },
        Usage { splits: MAX_TRANSACTION_SPLITS, ..Default::default() },
        Usage { amount: i128::from(MAX_SAFE_TOTAL) - used.amount + 1, ..Default::default() },
    ] {
        assert!(validate_part(&subset, outside).is_err());
    }
    let rest = Usage { rows: 199_999, entries: MAX_LEDGER_ENTRIES - 1,
        splits: MAX_TRANSACTION_SPLITS - 1, amount: i128::from(MAX_SAFE_TOTAL) - used.amount };
    assert_eq!(validate_part(&subset, rest).unwrap().excluding(used), Some(rest));
}

pub(crate) fn validate_part(b: &Budget, rest: Usage) -> Result<Usage, String> {
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("validation_rows", b.transactions.len());
    // A newer app's budget is refused as such, never read as an old one.
    crate::format::check_schema(b.schema_version)?;
    if b.schema_version == 0 {
        return Err(t!("Unsupported backup format."));
    }
    if !valid_text(&b.name) || !currency_code(&b.currency) {
        return Err(t!("Invalid budget name or currency."));
    }
    if b.accounts.len() > 1000
        || b.categories.len() > 5000
        || b.transactions.len().saturating_add(rest.rows) > 200_000
        || b.assignments.len() > 200_000
    {
        return Err(t!("This budget exceeds the supported size."));
    }
    if b.extra.get("calculationAsOfMonth").filter(|v| !v.is_null())
        .is_some_and(|v| !v.as_str().is_some_and(valid_month))
    {
        return Err(t!("Invalid calculation reference month."));
    }
    // The monthly income someone expects, set beside the month's targets in the budget page.
    if b.extra.get("expectedIncome").filter(|v| !v.is_null())
        .is_some_and(|v| !v.as_i64().is_some_and(|n| (0..=MAX_AMOUNT).contains(&n)))
    {
        return Err(t!("Invalid expected income."));
    }
    // The income expected from a later month on (ahead.rs): `[{from, amount}]`.
    if let Some(changes) = b.extra.get(crate::ahead::INCOME_CHANGES).filter(|v| !v.is_null()) {
        let fine = changes.as_array().is_some_and(|list| list.iter().all(|e|
            e.get("from").and_then(Value::as_str).is_some_and(valid_month)
                && e.get("amount").and_then(Value::as_i64).is_some_and(|n| (0..=MAX_AMOUNT).contains(&n))));
        if !fine { return Err(t!("Invalid expected income.")); }
    }
    // What the Forecast assumes, when someone types it there (ahead.rs).
    if b.extra.get("forecastEveryday").filter(|v| !v.is_null())
        .is_some_and(|v| !v.as_i64().is_some_and(|n| (0..=MAX_AMOUNT).contains(&n)))
    {
        return Err(t!("Invalid everyday spending."));
    }
    if b.extra.get("payday").filter(|v| !v.is_null())
        .is_some_and(|v| !v.as_u64().is_some_and(|n| n <= 31))
    {
        // 1 to 31, or 0 for income spread over the month.
        return Err(t!("Invalid payday."));
    }
    let mut accounts = HashMap::new();
    let mut categories = HashSet::new();
    let mut payment_accounts = HashSet::new();
    let mut payment_categories = HashSet::new();
    let mut ids = HashSet::new();
    let mut assignment_ids = HashSet::new();
    let mut absolute_total = rest.amount;
    let mut ledger_entries = rest.entries;
    let mut split_count = rest.splits;
    for a in &b.accounts {
        if !valid_id(&a.id)
            || !valid_text(&a.name)
            || accounts.insert(a.id.as_str(), a).is_some()
            || !valid_money(a.opening_balance)
        {
            return Err(t!("Account data is invalid or duplicated."));
        }
        absolute_total += i128::from(a.opening_balance).abs();
    }
    let mut target_deltas = std::collections::BTreeMap::<String, i128>::new();
    for c in &b.categories {
        if !valid_id(&c.id)
            || !valid_text(&c.name)
            || !valid_text(&c.group)
            || !categories.insert(&c.id)
            || !(0..=MAX_AMOUNT).contains(&c.target)
        {
            return Err(t!("Category data is invalid or duplicated."));
        }
        crate::targets::validate_goal(c)?;
        // A weekly target can request its amount five times in one month. Include
        // obligations in the same numeric allowance as the recorded budget money.
        let bound = |target, goal: Option<&Value>| {
            let weekly = goal.is_some_and(|g| g["goal_type"] == "NEED" && g["goal_cadence"].as_i64() == Some(2));
            i128::from(target) * if weekly { 5 } else { 1 }
        };
        let mut previous = bound(c.target, c.extra.get("goal"));
        absolute_total += previous;
        for change in crate::target_changes::changes(c) {
            let next = bound(change.target, change.goal.as_ref());
            *target_deltas.entry(change.from).or_default() += next - previous;
            previous = next;
        }
        if let Some(link) = c.extra.get("paymentAccountId").filter(|v| !v.is_null()) {
            let id = link.as_str().ok_or_else(|| t!("Invalid credit card payment category link."))?;
            if !accounts.get(id).is_some_and(|a| a.on_budget() && a.kind == AccountKind::Credit)
                || !payment_accounts.insert(id)
            {
                return Err(t!("Payment category '{name}' ({category}) must link to a unique on-budget credit account; invalid or duplicate account '{account}'.", name = c.name, category = c.id, account = id));
            }
            payment_categories.insert(&c.id);
        }
    }
    if let Some(a) = b.accounts.iter().find(|a| a.on_budget() && a.kind == AccountKind::Credit
        && !payment_accounts.contains(a.id.as_str()))
    {
        return Err(t!("Credit account '{name}' ({account}) needs one linked payment category. Its payment category is missing from this budget.", name = a.name, account = a.id));
    }
    for t in &b.transactions {
        crate::posting_facts::validate(t)?;
        split_count = split_count.saturating_add(t.splits.len());
        ledger_entries = ledger_entries.saturating_add(if t.splits.iter().any(|s| crate::ledger::transfer(s).is_some()) { t.splits.len() } else { 1 });
        if ledger_entries > MAX_LEDGER_ENTRIES || split_count > MAX_TRANSACTION_SPLITS {
            return Err(t!("This budget exceeds the supported number of transaction parts or expanded transfer entries."));
        }
        if !valid_id(&t.id)
            || !ids.insert(&t.id)
            || !accounts.contains_key(t.account_id.as_str())
            || !valid_date(&t.date)
            || !valid_posting_text(t)
            || !valid_money(t.amount)
        {
            return Err(t!("A transaction has an invalid date, amount, account, or duplicate ID."));
        }
        absolute_total += i128::from(t.amount).abs();
        if let Some(other) = &t.transfer_account_id {
            if other == &t.account_id || !accounts.contains_key(other.as_str()) || t.transfer_status.is_none() {
                return Err(t!("A transfer must connect two different accounts."));
            }
            if t.splits.is_empty() && accounts[t.account_id.as_str()].on_budget() != accounts[other.as_str()].on_budget() {
                return Err(t!("A transfer crossing the budget boundary needs a category or Unassigned split."));
            }
        }
        if t.transfer_account_id.is_none() || !t.splits.is_empty() {
            if t.splits.is_empty() || t.splits.len() > 100 {
                return Err(t!("A transaction needs at least one category, or Unassigned."));
            }
            let mut total = 0i64;
            for s in &t.splits {
                if s.extra.get("transferAccountId").filter(|v| !v.is_null()).is_some_and(|v| !v.is_string()) {
                    return Err(t!("A split transfer has an invalid account reference."));
                }
                if !valid_money(s.amount)
                    || s.category_id
                        .as_ref()
                        .is_some_and(|id| !categories.contains(id))
                {
                    return Err(t!("A transaction split has an invalid amount or category."));
                }
                if s.category_id.as_ref().is_some_and(|id| payment_categories.contains(id)) {
                    return Err(t!("Card payments must be recorded as transfers, not expense categories."));
                }
                crate::subcategories::check_line(s)?;
                if let Some(other) = crate::ledger::transfer(s) {
                    if t.transfer_account_id.is_some()
                        || other == t.account_id
                        || !accounts.contains_key(other)
                    {
                        return Err(t!("A split transfer must connect two different accounts."));
                    }
                    if let Some(status) = s.extra.get("transferStatus") {
                        serde_json::from_value::<Cleared>(status.clone())
                            .map_err(|_| t!("Invalid split transfer status."))?;
                    }
                }
                total += s.amount;
                absolute_total += i128::from(s.amount).abs();
            }
            if total != t.amount {
                return Err(t!("Split amounts must add up to the transaction total."));
            }
        }
    }
    for a in &b.assignments {
        if !valid_month(&a.month)
            || !categories.contains(&a.category_id)
            || !valid_money(a.amount)
            || !assignment_ids.insert((&a.month, &a.category_id))
        {
            return Err(t!("A monthly assignment is invalid or duplicated."));
        }
        absolute_total += i128::from(a.amount).abs();
    }
    // Apply changes starting in the same month together. Targets that never
    // coexist must not count against each other's allowance.
    let mut running = absolute_total;
    for delta in target_deltas.values() {
        running += delta;
        absolute_total = absolute_total.max(running);
    }
    if absolute_total > i128::from(MAX_SAFE_TOTAL) {
        return Err(t!("Budget totals exceed the safe numeric range."));
    }
    crate::subcategories::validate_lists(b)?;
    crate::schedules::validate_schedules(b)?;
    Ok(Usage {
        rows: b.transactions.len() + rest.rows,
        splits: split_count,
        entries: ledger_entries,
        amount: absolute_total,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummary {
    pub id: String,
    pub balance: i64,
    pub cleared: i64,
    /// Initial statement balance when later cleared entries are present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleared_through_today: Option<i64>,
    pub uncleared: i64,
    /// A credit account's credit left: its limit plus its balance (`creditLimit + balance`, below
    /// zero when over the limit); null without a limit.
    #[serde(default)]
    pub credit_left: Option<i64>,
}

/// The Accounts page's section totals: each section's balances, counting only accounts in net
/// worth (`Account::in_net_worth`). Open accounts by kind; closed (archived) ones on their own.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountTotals {
    pub cash: i64,
    pub credit: i64,
    pub tracking: i64,
    pub closed: i64,
}

impl AccountTotals {
    pub(crate) fn of(b: &Budget, accounts: &[AccountSummary]) -> Self {
        let mut totals = Self::default();
        for (account, summary) in b.accounts.iter().zip(accounts).filter(|(a, _)| a.in_net_worth()) {
            let section = if account.archived { &mut totals.closed } else {
                match account.kind {
                    AccountKind::Cash => &mut totals.cash,
                    AccountKind::Credit => &mut totals.credit,
                    AccountKind::Tracking => &mut totals.tracking,
                }
            };
            *section += summary.balance;
        }
        totals
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    pub id: String,
    pub assigned: i64,
    pub activity: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub deposit_activity: i64,
    /// What a card payment category paid toward its card this month: payments from budget
    /// accounts, each up to what the card owed then (engine.rs). Part of `activity`; the rest is
    /// card spending moved in and refunds moved out. For the explanation only.
    #[serde(skip)]
    pub paid: i64,
    pub available: i64,
    pub carried: i64,
    #[serde(default)]
    pub credit_overspending: i64,
    #[serde(default)]
    pub needed: i64,
    #[serde(default)]
    pub upcoming: i64,
    /// In a later month than the calculation's: what of its carried-in money earlier months'
    /// bills (scheduled from the calculation month on, not entered yet) will still take. It's
    /// part of Available but not this month's to spend, so Needed and Quick Assign count it with
    /// `upcoming`. 0 otherwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub earlier_scheduled: i64,
    /// Exact reduction offered by Reduce Overfunding, including snoozed goals.
    #[serde(default)]
    pub removable_surplus: i64,
    /// Like-for-like amounts for monthly funding and quick assign (or TB balance).
    #[serde(default)]
    pub target_funding_required: i64,
    #[serde(default)]
    pub target_funding_funded: i64,
    /// Percentage of the whole target period. Absent for inactive or snoozed targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_progress: Option<u8>,
    /// Exact amounts behind the meter. Monthly funding can be complete well before this period ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_period: Option<TargetPeriod>,
    #[serde(default)]
    pub available_indicator: AvailableIndicator,
    /// What the target asks for in this month before carryover and this month's assignments:
    /// a refill's whole amount, a weekly target's weeks, a dated target's monthly share. The
    /// month's targets total these, for comparing with expected income.
    #[serde(default)]
    pub month_target: i64,
    /// When this month's target funding is due, for the target text ("needed by the 31st").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_due: Option<TargetDue>,
    /// The target when the stored amount can't say it: a linked loan goal (funding.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_target: Option<crate::funding::EffectiveTarget>,
    /// The change from a later month this month's target comes from, when it does (Request 59,
    /// `target_changes.rs`): its month, amount and goal, so the apps show this month's target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_change: Option<crate::targets::TargetChange>,
    /// The category's changes as the engine counts them (target_changes::changes): in month order,
    /// each goal counted from its month. The apps' target editors list these and never read the
    /// stored list. Only on the month asked for, and only when the category stores a list; empty
    /// when none of its entries counts. Never written back into a category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_versions: Option<Vec<crate::targets::TargetChange>>,
    /// The Available pill's state: what the row's colour says (also the widgets' status).
    #[serde(default)]
    pub status: CategoryStatus,
    /// An undated balance target's amount still to save, beyond this month ("needed eventually"):
    /// what it asks less what Available holds of it. 0 for other targets, or while snoozed.
    #[serde(default)]
    pub eventually: i64,
    /// What the row still needs this month, overspending included: `max(0, needed, −available)`,
    /// as the month's Needed adds rows up (`MonthFunding::include`).
    #[serde(default)]
    pub still_needed: i64,
    /// What the scheduled payments still to come (`upcoming + earlier_scheduled`) take beyond
    /// Available, when they do: the "scheduled, not covered" amount. 0 otherwise.
    #[serde(default)]
    pub scheduled_gap: i64,
    /// The month's target is snoozed: a linked loan goal's while nothing it protects is left
    /// uncovered, another target's when it asks for an amount and its snooze is in this month.
    /// Left out when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub snoozed: bool,
    /// Whether this month's target can be snoozed, or its snooze ended: the button a row offers
    /// (snooze.rs). Left out for neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snooze: Option<crate::snooze::Snooze>,
    /// While the month is snoozed (a target, or a loan plan's optional extra), the month it asks
    /// again: the first one after it that isn't snoozed too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<String>,
    /// The month's target asks for something: an amount, or a linked loan goal.
    #[serde(default)]
    pub has_target: bool,
    /// On the month asked for: how many of the month's money moves changed this category's
    /// Assigned, and whether one moved money between it and another category (a move between
    /// two, or a merge), which the row marks. 0 and false on earlier months.
    #[serde(default)]
    pub move_count: u32,
    #[serde(default)]
    pub moved: bool,
    /// On the month asked for: the target in words, for the row and the category's details
    /// (funding/row_words.rs). None for overspending, which the apps word from `status`, and for
    /// a row whose target has nothing to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_line: Option<TargetLine>,
}

/// A row's target in words (`CategorySummary::target_line`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetLine {
    pub kind: TargetLineKind,
    /// In the engine's language, with `{amount}` for `amount` and `{date}` for `date` left for the
    /// app to fill in its own money and deadline formats, as `guide::Phrase`'s. A monthly due day
    /// ("by the 31st") is filled in already.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// What a target line says: money still needed this month (by a day, a date, or past due), an
/// undated balance's rest, money beyond what the target needs, or how a funded target stands.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TargetLineKind {
    Needed,
    Eventually,
    MoreThanNeeded,
    OnTrack,
    Funded,
    FullySpent,
}

/// The Available pill's state, in this order: card overspending, cash overspending, money still
/// needed this month (Needed, or what overspending leaves to cover), then positive or zero.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CategoryStatus {
    Credit,
    Negative,
    Underfunded,
    Positive,
    #[default]
    Zero,
}

impl CategoryStatus {
    /// `available`, what card spending overspent of it, and the row's Needed.
    pub fn of(available: i64, credit_overspending: i64, needed: i64) -> Self {
        if available < 0 {
            if credit_overspending >= -available { Self::Credit } else { Self::Negative }
        } else if needed > 0 {
            Self::Underfunded
        } else if available > 0 {
            Self::Positive
        } else {
            Self::Zero
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Credit => "credit",
            Self::Negative => "negative",
            Self::Underfunded => "underfunded",
            Self::Positive => "positive",
            Self::Zero => "zero",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetPeriod {
    pub funded: i64,
    pub total: i64,
}
impl TargetPeriod {
    pub fn percent(self) -> u8 {
        // Floor the ratio so the last cent still matters.
        if self.total <= 0 { return 0; }
        (i128::from(self.funded.clamp(0, self.total)) * 100 / i128::from(self.total)) as u8
    }
}

/// The primary reason for the Available pill. A warning can take the place of the
/// target icon without erasing the target's progress or changing funding amounts.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AvailableIndicator {
    #[default]
    None,
    Cash,
    Credit,
    Scheduled,
    Snoozed,
    Payment,
    Progress,
    Met,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetDue {
    pub date: String,
    /// The deadline recurs on this day of every month ("by the 31st"), rather than being a
    /// date of its own ("by October 1st").
    pub monthly: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FutureShortfall {
    pub month: String,
    pub amount: i64,
}

/// Month overview across visible rows, using the same progress and safe
/// reduction as the category detail and Quick Assign.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MonthFunding {
    pub required: i64,
    pub funded: i64,
    pub targets: usize,
    pub met: usize,
    pub needed: i64,
    pub overspent: i64,
    pub overspent_count: usize,
    pub extra: i64,
    pub extra_count: usize,
    pub month_targets: i64,
    /// How much of what the targets ask is funded, rounded down: `funded × 100 ÷ required`, and
    /// 100 when they ask nothing.
    #[serde(default)]
    pub percent: u8,
    /// The income expected in this month (`ahead::expected_income_in`: the month's change, else
    /// the budget's `expectedIncome`); null when none is set.
    #[serde(default)]
    pub expected_income: Option<i64>,
    /// What expected income leaves after the month's targets: `expected_income − month_targets`
    /// (below zero when the targets ask for more); null without expected income.
    #[serde(default)]
    pub left_after_targets: Option<i64>,
}

impl MonthFunding {
    /// Sets the figures from the totals once every row is included.
    pub(crate) fn finish(&mut self, expected_income: Option<i64>) {
        self.expected_income = expected_income;
        self.left_after_targets = expected_income.map(|income| income - self.month_targets);
        self.percent = if self.required > 0 {
            (i128::from(self.funded.clamp(0, self.required)) * 100 / i128::from(self.required)) as u8
        } else { 100 };
    }
    pub(crate) fn include(&mut self, row: &CategorySummary) {
        self.month_targets += row.month_target;
        self.needed += row.still_needed;
        if row.available < 0 {
            self.overspent -= row.available;
            self.overspent_count += 1;
        }
        if let Some(progress) = row.target_progress.filter(|_| row.target_funding_required > 0) {
            self.targets += 1;
            self.met += usize::from(progress >= 100);
            self.required += row.target_funding_required;
            self.funded += row.target_funding_funded.clamp(0, row.target_funding_required);
        }
        if row.removable_surplus > 0 {
            self.extra += row.removable_surplus;
            self.extra_count += 1;
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Local evidence for How Unassigned adds up. Only valid in the viewed month.
    #[serde(skip)]
    pub(crate) card_category_credit: bool,
    #[serde(skip)]
    pub(crate) card_cash: bool,
    #[serde(default)]
    pub month_funding: MonthFunding,
    pub ready_to_assign: i64,
    #[serde(default)]
    pub future_assigned: i64,
    #[serde(default)]
    pub future_ready_to_assign: i64,
    /// Assignment shortfalls by future month, using only money held in this month.
    #[serde(default)]
    pub future_shortfalls: Vec<FutureShortfall>,
    pub assigned: i64,
    pub activity: i64,
    pub available: i64,
    pub income: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub deposit_transfers: i64,
    #[serde(skip)]
    pub deposit_income: i64,
    /// Spending this month with no category (negative). It's overspending, YNAB's Uncategorized
    /// row: its cash comes out of Ready to Assign the month after.
    #[serde(default)]
    pub uncategorized: i64,
    /// Of that, what cards spent beyond their own cash (positive): debt, like credit overspending.
    #[serde(default)]
    pub uncategorized_credit: i64,
    pub net_worth: i64,
    #[serde(default)]
    pub imported_snapshot: bool,
    pub accounts: Vec<AccountSummary>,
    pub categories: Vec<CategorySummary>,
    /// What every category carried in from the month before, hidden ones too, so Carried over,
    /// Income-less-assignments and Activity add up to `available` as the month's sums show it.
    #[serde(default)]
    pub carried: i64,
    /// Available with the spending that still needs a category (`available + uncategorized`):
    /// the month's whole Available, as "How Available adds up" ends.
    #[serde(default)]
    pub available_with_uncategorized: i64,
    /// Activity with the spending that still needs a category (`activity + uncategorized`).
    #[serde(default)]
    pub activity_with_uncategorized: i64,
    /// Each category group's totals over its categories that aren't hidden, in Budget's group
    /// order (`groupOrder`, then any other group in category order); a last entry marked
    /// `hidden` totals the hidden categories, when there are any.
    #[serde(default)]
    pub groups: Vec<GroupSummary>,
    /// The Accounts page's section totals (`AccountTotals`).
    #[serde(default)]
    pub account_totals: AccountTotals,
}

/// A category group's Assigned, Activity and Available: the sum of its rows'.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GroupSummary {
    /// The group's name; empty for the hidden categories' entry.
    pub name: String,
    /// The entry for hidden categories, whatever their groups.
    #[serde(default)]
    pub hidden: bool,
    pub assigned: i64,
    pub activity: i64,
    pub available: i64,
}

impl GroupSummary {
    /// `rows`' totals by group, as `Summary.groups` lists them.
    pub(crate) fn of(b: &Budget, rows: &[CategorySummary]) -> Vec<Self> {
        let mut groups: Vec<Self> = vec![];
        let mut hidden = Self { hidden: true, ..Self::default() };
        let order = b.extra.get("groupOrder").and_then(serde_json::Value::as_array).into_iter().flatten()
            .filter_map(serde_json::Value::as_str).filter(|g| !g.trim().is_empty());
        for name in order {
            if !groups.iter().any(|g| g.name == name) {
                groups.push(Self { name: name.to_owned(), ..Self::default() });
            }
        }
        let mut any_hidden = false;
        for (cat, row) in b.categories.iter().zip(rows) {
            let total = if cat.hidden() {
                any_hidden = true;
                &mut hidden
            } else {
                match groups.iter().position(|g| g.name == cat.group) {
                    Some(i) => &mut groups[i],
                    None => {
                        groups.push(Self { name: cat.group.clone(), ..Self::default() });
                        groups.last_mut().expect("just pushed")
                    }
                }
            };
            total.assigned += row.assigned;
            total.activity += row.activity;
            total.available += row.available;
        }
        if any_hidden { groups.push(hidden); }
        groups
    }
}

impl Summary {
    /// Derived requirements include schedules, so validating the stored transactions
    /// alone cannot guarantee that every value sent to JavaScript is a safe integer.
    pub(crate) fn validate_numeric_range(&self) -> Result<(), String> {
        let safe = |n: i64| i128::from(n).abs() <= i128::from(MAX_SAFE_TOTAL);
        let totals_safe = [self.month_funding.needed, self.month_funding.overspent, self.ready_to_assign, self.future_assigned, self.future_ready_to_assign,
            self.assigned, self.activity, self.available, self.income, self.uncategorized, self.uncategorized_credit, self.net_worth,
            self.carried, self.available_with_uncategorized, self.activity_with_uncategorized].into_iter().all(safe)
            && self.groups.iter().all(|g| [g.assigned, g.activity, g.available].into_iter().all(safe))
            && [self.account_totals.cash, self.account_totals.credit, self.account_totals.tracking, self.account_totals.closed].into_iter().all(safe);
        let accounts_safe = self.accounts.iter().all(|a| [a.balance, a.cleared, a.uncleared, a.credit_left.unwrap_or(0)].into_iter().all(safe));
        let categories_safe = self.categories.iter().all(|c| [c.assigned, c.activity, c.available, c.carried,
            c.credit_overspending, c.needed, c.upcoming, c.earlier_scheduled, c.removable_surplus, c.target_funding_required, c.target_funding_funded,
            c.month_target, c.eventually, c.still_needed, c.scheduled_gap].into_iter().all(safe)
            && c.target_period.is_none_or(|p| safe(p.funded) && safe(p.total)));
        // These columns are also summed in the inspector. Individually safe rows are
        // insufficient when several large obligations share a month.
        let columns_safe = [
            self.categories.iter().map(|c| i128::from(c.removable_surplus)).sum::<i128>(),
            self.categories.iter().map(|c| i128::from(c.needed).abs()).sum::<i128>(),
            self.categories.iter().map(|c| i128::from(c.upcoming).abs()).sum::<i128>(),
            self.categories.iter().map(|c| i128::from(c.target_funding_required).abs()).sum::<i128>(),
            self.categories.iter().map(|c| i128::from(c.month_target).abs()).sum::<i128>(),
        ].into_iter().all(|n| n <= i128::from(MAX_SAFE_TOTAL));
        if !totals_safe || !accounts_safe || !categories_safe || !columns_safe
            || !self.future_shortfalls.iter().all(|s| safe(s.amount)) {
            return Err(t!("Calculated budget totals exceed the safe numeric range."));
        }
        Ok(())
    }
}

pub fn calculate(b: &Budget, month: &str) -> Result<Summary, String> {
    crate::engine::calculate(b, month)
}
impl Account {
    /// A credit account's limit in cents (`creditLimit`), when it has one: what's owed is the limit
    /// less the credit left the bank reports, and the credit left is the limit plus the balance.
    pub fn credit_limit(&self) -> Option<i64> {
        if self.kind != AccountKind::Credit { return None; }
        self.extra.get("creditLimit").and_then(Value::as_i64).filter(|limit| *limit > 0)
    }
    /// Whether the balance counts toward net worth. A tracking account can opt out (e.g. a
    /// receivable you don't want to count yet) with `"netWorth": false`.
    pub fn in_net_worth(&self) -> bool {
        self.extra
            .get("netWorth")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }
    pub fn on_budget(&self) -> bool {
        if self.kind == AccountKind::Tracking {
            return crate::deposits::is_account(self) && self.extra.get("onBudget") == Some(&Value::Bool(true));
        }
        self.extra.get("onBudget").and_then(Value::as_bool).unwrap_or(true)
    }
    /// A CD can back envelopes, but only its cash receipts enter the spending forecast.
    pub fn in_cash_forecast(&self) -> bool {
        self.kind != AccountKind::Tracking && self.on_budget()
    }
}
/// The id of the placeholder category bank imports make, and the names a budget's own placeholder
/// goes by: where spending waits until it's given a category.
pub const PLACEHOLDER_ID: &str = "local-uncategorized";
pub const PLACEHOLDER_NAMES: [&str; 2] = ["Uncategorized", "Uncategorized Transactions"];

impl Category {
    pub fn payment_account(&self) -> Option<&str> {
        self.extra.get("paymentAccountId").and_then(Value::as_str)
    }
    /// Kept out of sight (`hidden`): it keeps its money and its history.
    pub fn hidden(&self) -> bool {
        self.extra.get("hidden").and_then(Value::as_bool).unwrap_or(false)
    }
    /// Rows eligible for overspending and funding reminders. A placeholder
    /// has a separate needs-category reminder and still counts in balances.
    pub fn eligible_for_attention(&self) -> bool {
        !self.hidden() && !self.placeholder()
    }
    /// A placeholder, not a category: spending in it still needs one (`PLACEHOLDER_ID`, or one of
    /// `PLACEHOLDER_NAMES`).
    pub fn placeholder(&self) -> bool {
        self.id == PLACEHOLDER_ID || PLACEHOLDER_NAMES.contains(&self.name.as_str())
    }
}
impl Transaction {
    pub fn awaiting_approval_by(&self, day: &str) -> bool {
        self.date.as_str() <= day && self.extra.get("approved") == Some(&Value::Bool(false))
    }
    /// When the transaction was added (`"createdAt"`, ISO-8601 UTC with milliseconds), which
    /// orders transactions on the same date. Ones from before the app kept it, and YNAB's, have
    /// none.
    pub fn created_at(&self) -> Option<&str> {
        self.extra
            .get("createdAt")
            .and_then(Value::as_str)
            .filter(|at| !at.is_empty())
    }
    /// Records when the transaction was added. Whatever adds it sets it once; edits keep it.
    pub fn set_created_at(&mut self, at: &str) {
        self.extra.insert("createdAt".into(), Value::String(at.into()));
    }
}
/// `at` written the way `createdAt` keeps it: ISO-8601 UTC with milliseconds, the same length
/// every time, so the text sorts in time order.
pub fn stamp(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}
/// An amount in hundredths as a plain decimal, whatever the currency: two decimals, minus first
/// (-1240 is "-12.40"), as files, previews and the engine's own words write money.
pub fn decimal(cents: i64) -> String {
    format!("{}{}.{:02}", if cents < 0 { "-" } else { "" }, cents.unsigned_abs() / 100, cents.unsigned_abs() % 100)
}
/// Now, as a `createdAt`.
pub fn stamp_now() -> String {
    stamp(Utc::now())
}
/// The order transactions were added in, oldest first: by date, then by when each was added (one
/// without a `createdAt` counts as older). Use it with a stable sort over transactions in the
/// budget's order, so ones added at the same moment stay in the order they're saved in. The
/// register shows this order newest first; byAdded in order.ts is the window's copy.
pub fn added_order(a: &Transaction, b: &Transaction) -> Ordering {
    a.date.cmp(&b.date).then_with(|| match (a.created_at(), b.created_at()) {
        // Neither has a time: by id, the order the register always gave them, so upgrading
        // doesn't reshuffle a day.
        (None, None) => a.id.cmp(&b.id),
        (x, y) => x.cmp(&y),
    })
}
/// `list` (in the budget's order) newest first, as the register shows it: the order they were
/// added in, reversed.
pub fn sort_newest_first<T: Borrow<Transaction>>(list: &mut [T]) {
    list.sort_by(|a, b| added_order(a.borrow(), b.borrow()));
    list.reverse();
}

pub fn reconcile(
    mut budget: Budget,
    account_id: &str,
    balance: i64,
    date: &str,
    adjustment_id: &str,
) -> Result<Budget, String> {
    if !valid_money(balance)
        || !valid_date(date)
    {
        return Err(t!("Invalid reconciliation balance or date."));
    }
    validate(&budget)?;
    let cleared = crate::ledger::cleared_through(&budget, &HashMap::from([(account_id, date)]))
        .get(account_id).copied().ok_or_else(|| t!("Account not found."))?;
    let difference = balance - cleared;
    if difference != 0 {
        budget.transactions.push(Transaction {
            extra: Map::from_iter([
                ("createdAt".to_string(), Value::String(stamp_now())),
                ("reconciliation".to_string(), serde_json::json!({
                    "accountId": account_id, "date": date, "before": cleared, "balance": balance,
                })),
            ]).into(),
            id: adjustment_id.into(),
            date: date.into(),
            account_id: account_id.into(),
            payee: "Reconciliation adjustment".into(),
            memo: format!(
                "Explicit balance adjustment: cleared balance {} → {} (minor units).",
                cleared, balance
            ),
            amount: difference,
            status: Cleared::Cleared,
            splits: vec![Split {
                extra: Map::from_iter([("unassigned".into(), Value::Bool(true))]).into(),
                category_id: None,
                amount: difference,
            }],
            transfer_account_id: None,
            transfer_status: None,
        });
    }
    for t in budget.transactions.iter_mut().filter(|t| t.date.as_str() <= date) {
        if crate::posting_facts::enabled(budget.schema_version) {
            crate::posting_facts::reconcile(t, account_id, date)?;
        }
        for s in &mut t.splits {
            if crate::ledger::transfer(s) == Some(account_id)
                && crate::ledger::status(s) == Cleared::Cleared
            {
                s.extra
                    .insert("transferStatus".into(), serde_json::json!("reconciled"));
            }
        }
        if t.account_id == account_id && t.status == Cleared::Cleared {
            t.status = Cleared::Reconciled;
        }
        if t.transfer_account_id.as_deref() == Some(account_id)
            && t.transfer_status == Some(Cleared::Cleared)
        {
            t.transfer_status = Some(Cleared::Reconciled);
        }
    }
    validate(&budget)?;
    Ok(budget)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn canonical_dates_and_reference_months_are_validated_before_slicing() {
        for date in ["2026-1-01", "2026-01-1", "+262142-12-31", "2026-02-30", "2026-1- 1", "ééééé"] {
            assert!(!valid_date(date), "{date}");
        }
        assert!(valid_date("0000-01-01"));
        assert!(valid_date("9999-12-31"));
        let mut b = sample();
        for month in ["2026-1", "2026-13", "2026-10-01", "+262142-12"] {
            b.extra.insert("calculationAsOfMonth".into(), serde_json::json!(month));
            assert!(validate(&b).is_err(), "{month}");
            assert!(crate::engine::calculate_at(&sample(), "2026-10", month).is_err(), "{month}");
        }
    }

    #[test]
    fn expected_income_is_an_optional_non_negative_amount() {
        let mut b = sample();
        for value in [serde_json::json!(null), serde_json::json!(0), serde_json::json!(7_291_710), serde_json::json!(MAX_AMOUNT)] {
            b.extra.insert("expectedIncome".into(), value.clone());
            validate(&b).unwrap_or_else(|e| panic!("{value}: {e}"));
        }
        for value in [serde_json::json!(-1), serde_json::json!(MAX_AMOUNT + 1), serde_json::json!(12.5), serde_json::json!("72917.10")] {
            b.extra.insert("expectedIncome".into(), value.clone());
            assert_eq!(validate(&b).unwrap_err(), "Invalid expected income.", "{value}");
        }
    }

    #[test]
    fn aggregate_weekly_targets_stay_within_javascript_integer_precision() {
        let mut b = Budget::default();
        b.categories = (0..2000).map(|i| Category {
            id: format!("goal-{i}"), name: format!("Goal {i}"), group: "Goals".into(), target: MAX_AMOUNT,
            extra: Map::from_iter([("goal".into(), serde_json::json!({"goal_type":"NEED", "goal_cadence":2}))]),
        }).collect();
        assert!(validate(&b).unwrap_err().contains("safe numeric range"));
        b.categories.truncate(1000);
        validate(&b).unwrap();
    }

    #[test]
    fn expanded_split_transfers_are_bounded_before_allocating_the_ledger() {
        let mut b = sample();
        let mut t = purchase();
        t.amount = 0;
        t.splits = (0..100).map(|_| Split { category_id: None, amount: 0,
            extra: Map::from_iter([("transferAccountId".into(), serde_json::json!("cash"))]).into(),
        }).collect();
        b.transactions = (0..=MAX_LEDGER_ENTRIES / 100).map(|i| {
            let mut t = t.clone(); t.id = format!("large-{i}"); t
        }).collect();
        assert!(validate(&b).unwrap_err().contains("expanded transfer entries"));
    }

    #[test]
    fn history_limits_bound_derived_work_without_overflowing_the_check() {
        validate_history_workload(120, 100, 10, 2).unwrap();
        assert!(validate_history_workload(2400, 1000, 10, 2).is_err());
        assert!(validate_history_workload(120, 1000, 500, 500).is_err());
        assert!(validate_history_workload(usize::MAX, usize::MAX, usize::MAX, usize::MAX).is_err());
        let mut b = sample();
        b.categories = (0..1000).map(|i| Category { id: format!("c{i}"),
            name: format!("Category {i}"), group: "Categories".into(), target: 0, extra: Default::default() }).collect();
        let mut payment = sample().categories[1].clone(); payment.id = "payment".into(); b.categories.push(payment);
        b.assignments = vec![Assignment { extra: Default::default(), month: "1826-01".into(), category_id: "c0".into(), amount: 0 }];
        assert!(calculate(&b, "2026-10").unwrap_err().contains("history size"));
    }

    #[test]
    fn derived_money_limits_cover_future_adjustments_and_summed_inspector_columns() {
        let mut summary = calculate(&sample(), "2026-10").unwrap();
        summary.categories[0].needed = MAX_SAFE_TOTAL;
        summary.categories[1].needed = 1;
        assert!(summary.validate_numeric_range().is_err());
        summary.categories[0].needed = 0;
        summary.future_ready_to_assign = -MAX_SAFE_TOTAL - 1;
        assert!(summary.validate_numeric_range().is_err());
        summary.future_ready_to_assign = -MAX_SAFE_TOTAL;
        summary.validate_numeric_range().unwrap();
    }

    pub use crate::test_support::{sample, purchase};
    #[test]
    fn transactions_on_a_date_go_in_the_order_they_were_added() {
        let at = |id: &str, date: &str, created: Option<&str>| {
            let mut t = purchase();
            t.id = id.into();
            t.date = date.into();
            if let Some(c) = created {
                t.set_created_at(c);
            }
            t
        };
        // In the budget's order: the later-added one saved first, then two from before the app
        // kept the time, which count as older and keep the order they always had, by id.
        let list = [
            at("second", "2026-10-15", Some("2026-10-15T09:00:00.500Z")),
            at("first", "2026-10-15", Some("2026-10-15T09:00:00.100Z")),
            at("legacy-b", "2026-10-15", None),
            at("legacy-a", "2026-10-15", None),
            at("earlier-day", "2026-10-14", Some("2026-10-20T00:00:00.000Z")),
        ];
        let mut sorted: Vec<&Transaction> = list.iter().collect();
        sort_newest_first(&mut sorted);
        let ids: Vec<&str> = sorted.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["second", "first", "legacy-b", "legacy-a", "earlier-day"]);
        assert_eq!(stamp(DateTime::from_timestamp(1_760_901_068, 123_000_000).unwrap()), "2025-10-19T19:11:08.123Z");
    }
    #[test]
    fn copies_share_extra_fields_until_one_changes_them() {
        let mut t = purchase();
        t.extra.insert("source".into(), serde_json::json!({"id": "ynab-1"}));
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(json["source"]["id"], "ynab-1", "stored beside the modelled fields");
        let mut copy = t.clone();
        assert_eq!(copy, t);
        copy.extra.insert("flag".into(), "red".into());
        copy.splits[0].extra.insert("transferStatus".into(), "cleared".into());
        assert_ne!(copy, t);
        assert!(t.extra.get("flag").is_none() && t.splits[0].extra.is_empty());
        assert_eq!(serde_json::from_value::<Transaction>(json).unwrap(), t);
    }
    #[test]
    fn any_iso_style_currency_code_is_accepted() {
        let mut b = sample();
        for code in ["JPY", "KWD", "CHF"] {
            b.currency = code.into();
            assert!(validate(&b).is_ok(), "{code}");
        }
        for code in ["usd", "US", "EURO", "€"] {
            b.currency = code.into();
            assert!(validate(&b).is_err(), "{code}");
        }
    }
    #[test]
    fn credit_spending_reduces_envelope_without_double_counting() {
        let mut b = sample();
        b.transactions.push(purchase());
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.ready_to_assign, 80_000);
        assert_eq!(s.available, 20_000);
        assert_eq!(s.net_worth, 85_000);
        assert_eq!(s.categories[1].available, 5000);
        assert_eq!(s.ready_to_assign + s.available, s.accounts[0].balance);
    }
    #[test]
    fn transfers_are_conserved_and_clear_independently() {
        let mut b = sample();
        let mut t = purchase();
        t.account_id = "cash".into();
        t.transfer_account_id = Some("card".into());
        t.transfer_status = Some(Cleared::Uncleared);
        t.splits.clear();
        b.transactions.push(t);
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.net_worth, 90_000);
        assert_eq!(s.activity, -5000);
        assert_eq!(s.accounts[0].cleared, 95_000);
        assert_eq!(s.accounts[1].cleared, -10_000);
        assert_eq!(s.accounts[1].uncleared, 5_000);
    }
    #[test]
    fn credit_overspending_resets_and_becomes_unfunded_debt() {
        let mut b = sample();
        let mut t = purchase();
        t.amount = -25_000;
        t.splits[0].amount = t.amount;
        b.transactions.push(t);
        let s = calculate(&b, "2026-11").unwrap();
        assert_eq!(s.categories[0].carried, 0);
        assert_eq!(s.categories[0].assigned, 0);
        assert_eq!(s.categories[0].available, 0);
        assert_eq!(s.categories[1].available, 20_000);
        assert_eq!(s.ready_to_assign, 80_000);
    }
    #[test]
    fn payment_categories_require_unique_on_budget_credit_accounts() {
        for link in [serde_json::json!("missing"), serde_json::json!("cash"), serde_json::json!(17)] {
            let mut b = sample();
            b.categories[1].extra.insert("paymentAccountId".into(), link);
            assert!(validate(&b).is_err());
        }
        let mut b = sample();
        b.categories[0].extra.insert("paymentAccountId".into(), serde_json::json!("card"));
        assert!(validate(&b).is_err(), "duplicate links must not depend on category order");
        b.categories.remove(0);
        assert!(validate(&b).is_err(), "assignments still require an existing category");
        b.assignments.clear();
        assert!(validate(&b).is_ok());
        b.accounts[1].extra.insert("onBudget".into(), serde_json::json!(false));
        assert!(validate(&b).is_err(), "off-budget cards have no payment envelope");
        b.categories.clear();
        assert!(validate(&b).is_ok());
    }
    #[test]
    fn unfunded_card_links_and_payment_expenses_are_rejected_before_calculation() {
        let mut b = sample();
        b.transactions.push(purchase());
        b.categories.pop();
        assert!(calculate(&b, "2026-10").is_err(), "missing reserve must never become free RTA");
        b.categories = sample().categories;
        b.transactions[0].splits[0].category_id = Some("payment".into());
        for account in ["cash", "card"] {
            b.transactions[0].account_id = account.into();
            assert!(validate(&b).is_err(), "payment-category expenses cannot disappear from activity");
        }
    }
    #[test]
    fn boundary_transfers_require_explicit_category_semantics_in_both_directions() {
        let mut b = sample();
        let mut tracking = b.accounts[0].clone();
        tracking.id = "tracking".into();
        tracking.kind = AccountKind::Tracking;
        b.accounts.push(tracking);
        for reverse in [false, true] {
            let mut t = purchase();
            t.account_id = if reverse { "tracking" } else { "cash" }.into();
            t.transfer_account_id = Some(if reverse { "cash" } else { "tracking" }.into());
            t.transfer_status = Some(Cleared::Cleared);
            if reverse { t.amount = -t.amount; t.splits[0].amount = t.amount; }
            b.transactions = vec![t];
            assert!(validate(&b).is_ok());
            b.transactions[0].splits.clear();
            assert!(validate(&b).is_err());
            let amount = b.transactions[0].amount;
            b.transactions[0].splits.push(Split { category_id: None, amount, extra: Default::default() });
            assert!(validate(&b).is_ok(), "an explicit uncategorized split is supported");
        }
    }
    #[test]
    fn rejects_unbalanced_splits_and_bad_references() {
        let mut b = sample();
        let mut t = purchase();
        t.splits[0].amount = -4999;
        b.transactions.push(t);
        assert!(validate(&b).is_err());
        b.transactions[0].splits[0].amount = -5000;
        b.transactions[0].splits[0].category_id = Some("missing".into());
        assert!(validate(&b).is_err());
    }
    #[test]
    fn future_assignments_reserve_cash_without_spending_future_income() {
        let mut b = sample();
        let mut t = purchase();
        t.date = "2026-11-01".into();
        t.amount = 10_000;
        t.splits = vec![Split {
            extra: Default::default(),
            category_id: None,
            amount: 10_000,
        }];
        b.transactions.push(t);
        b.assignments.push(Assignment { extra: Default::default(),
            month: "2026-11".into(),
            category_id: "food".into(),
            amount: 5000,
        });
        assert_eq!(
            crate::engine::calculate_at(&b, "2026-10", "2026-10")
                .unwrap()
                .ready_to_assign,
            75_000
        );
        assert_eq!(calculate(&b, "2026-11").unwrap().ready_to_assign, 75_000);
    }
    #[test]
    fn refunds_restore_their_envelope() {
        let mut b = sample();
        let mut t = purchase();
        t.amount = 5000;
        t.splits[0].amount = 5000;
        b.transactions.push(t);
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.categories[0].available, 25_000);
        assert_eq!(s.income, 0);
    }
    #[test]
    fn reconciliation_adjusts_only_posted_balance() {
        let mut b = sample();
        let mut t = purchase();
        t.status = Cleared::Uncleared;
        b.transactions.push(t);
        let result = reconcile(b, "card", -10_003, "2026-10-15", "adjustment").unwrap();
        let s = calculate(&result, "2026-10").unwrap();
        assert_eq!(s.accounts[1].cleared, -10_003);
        assert_eq!(s.accounts[1].balance, -15_003);
        assert_eq!(result.transactions[0].status, Cleared::Uncleared);
        assert_eq!(result.transactions[1].status, Cleared::Reconciled);
        assert_eq!(result.transactions[1].splits[0].extra.get("unassigned"), Some(&Value::Bool(true)));
        assert_eq!(s.income, -3, "a negative reconciliation is an intentional RTA adjustment");
    }
    #[test]
    fn cash_overspending_reduces_next_month_ready_to_assign() {
        let mut b = sample();
        let mut t = purchase();
        t.account_id = "cash".into();
        t.amount = -25_000;
        t.splits[0].amount = t.amount;
        b.transactions.push(t);
        let current = calculate(&b, "2026-10").unwrap();
        assert_eq!(current.ready_to_assign, 80_000);
        assert_eq!(current.categories[0].available, -5000);
        let next = calculate(&b, "2026-11").unwrap();
        assert_eq!(next.ready_to_assign, 75_000);
        assert_eq!(next.categories[0].available, 0);
    }
    #[test]
    fn budgeted_tracking_transfer_spends_only_once() {
        let mut b = sample();
        let mut asset = b.accounts[0].clone();
        asset.id = "asset".into();
        asset.kind = AccountKind::Tracking;
        asset.opening_balance = 900_000;
        b.accounts.push(asset);
        let mut t = purchase();
        t.account_id = "cash".into();
        t.transfer_account_id = Some("asset".into());
        t.transfer_status = Some(Cleared::Uncleared);
        b.transactions.push(t);
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.ready_to_assign, 80_000);
        assert_eq!(s.categories[0].available, 15_000);
        assert_eq!(s.accounts[2].balance, 905_000);
        assert_eq!(s.net_worth, 990_000);
    }
    #[test]
    fn cash_advance_creates_debt_without_reserving_payment_money() {
        let mut b = sample();
        let mut t = purchase();
        t.transfer_account_id = Some("cash".into());
        t.transfer_status = Some(Cleared::Cleared);
        t.splits.clear();
        b.transactions.push(t);
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.ready_to_assign, 85_000);
        assert_eq!(s.categories[1].available, 0);
    }
    #[test]
    fn positive_credit_balance_spends_as_cash() {
        let mut b = sample();
        b.accounts[1].opening_balance = 10_000;
        b.transactions.push(purchase());
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.ready_to_assign, 90_000);
        assert_eq!(s.categories[1].available, 0);
        assert_eq!(s.categories[0].available, 15_000);
    }
    #[test]
    fn covering_credit_overspending_restores_payment_reserve() {
        let mut b = sample();
        let mut t = purchase();
        t.amount = -25_000;
        t.splits[0].amount = t.amount;
        b.transactions.push(t);
        assert_eq!(
            calculate(&b, "2026-10").unwrap().categories[0].credit_overspending,
            5000
        );
        b.assignments[0].amount = 25_000;
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.categories[0].credit_overspending, 0);
        assert_eq!(s.categories[1].available, 25_000);
    }
    #[test]
    fn cash_spending_gets_priority_when_category_is_underfunded() {
        let mut b = sample();
        b.assignments[0].amount = 5000;
        let card = purchase();
        let mut cash = card.clone();
        cash.id = "cash-tx".into();
        cash.account_id = "cash".into();
        b.transactions = vec![card, cash];
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.categories[0].available, -5000);
        assert_eq!(s.categories[0].credit_overspending, 5000);
        assert_eq!(s.categories[1].available, 0);
    }
    #[test]
    fn positive_card_balance_created_mid_month_is_spent_as_cash() {
        let mut b = sample();
        let mut pay = purchase();
        pay.id = "payment".into();
        pay.date = "2026-10-01".into();
        pay.account_id = "cash".into();
        pay.amount = -20000;
        pay.splits.clear();
        pay.transfer_account_id = Some("card".into());
        pay.transfer_status = Some(Cleared::Cleared);
        b.transactions.push(pay);
        b.transactions.push(purchase());
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.accounts[1].balance, 5000);
        // Only the 100.00 the card owed comes out of its payment category; the rest is cash.
        assert_eq!(s.categories[1].activity, -10000);
        assert_eq!(s.categories[0].activity, -5000);
    }
    #[test]
    fn same_day_offsetting_card_entries_do_not_create_cash_spending() {
        let mut b = sample();
        b.accounts[1].opening_balance = 0;
        let mut charge = purchase();
        charge.amount = -230000;
        charge.splits[0].amount = charge.amount;
        let mut refund = charge.clone();
        refund.id = "refund".into();
        refund.amount = 230000;
        refund.splits[0].amount = refund.amount;
        let mut small = purchase();
        small.id = "small".into();
        b.transactions = vec![charge, small, refund];
        let s = calculate(&b, "2026-10").unwrap();
        assert_eq!(s.accounts[1].balance, -5000);
        assert_eq!(s.categories[1].activity, 5000);
        assert_eq!(s.categories[0].activity, -5000);
    }
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}
