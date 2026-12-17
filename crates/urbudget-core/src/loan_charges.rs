//! Which ledger rows are loan charges, and which period each one covers.
//!
//! One classifier for every caller (Fresh Start, automatic interest, future scheduling, YNAB
//! repair, imports): a legacy `loan-interest:{accountId}:{YYYY-MM}` ID, a YNAB interest source
//! marker, the new `loanCharge` metadata and the `loanInterest` flag. The ID's month is the period,
//! whatever day the row was later moved to. A flag alone is recognized as a charge, so it is never
//! scheduled as a payment, but it cannot say which period it covers.
//!
//! A planned loan's own account says more: a debit there that is no transfer (the lender's
//! interest or fee row from its statement, imported or typed in) is a charge too ([`lender_row`],
//! read by [`ChargeIndex`], which knows which accounts are planned loans). Its period is unknown
//! until someone says which installment it is for (`loanRepairCharge` **Use statement**), so it
//! holds back estimates for that loan meanwhile rather than being charged again.
//!
//! Charges generated for a planned installment get one row per missing component, with the ID
//! from [`charge_id`]. A loan without a plan keeps its legacy ID, metadata and calendar-month rule.
use crate::domain::{valid_month, Budget, Transaction};
use crate::loan_records::{self, Charge, ChargeComponent, Parsed};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const CHARGE_PREFIX: &str = "loan-charge:";
pub const LEGACY_PREFIX: &str = "loan-interest:";

/// The ID of the generated debit for one component of a planned installment:
/// `loan-charge:` and the lowercase hex SHA-256 of the compact JSON
/// `[1,loanAccountId,dueDate,component]`.
pub fn charge_id(loan_account_id: &str, due_date: &str, component: ChargeComponent) -> String {
    let bytes = serde_json::to_vec(&json!([1, loan_account_id, due_date, component.as_str()]))
        .expect("strings always serialize");
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(CHARGE_PREFIX.len() + 64);
    out.push_str(CHARGE_PREFIX);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The legacy calendar-month charge ID that planless loans keep using.
pub fn legacy_id(loan_account_id: &str, month: &str) -> String {
    format!("{LEGACY_PREFIX}{loan_account_id}:{month}")
}

/// The month a legacy ID names: the full `loan-interest:{accountId}:` prefix for the row's own
/// account, then a valid `YYYY-MM`, independent of the posting date.
pub fn legacy_month(t: &Transaction) -> Option<&str> {
    let rest = t.id.strip_prefix(LEGACY_PREFIX)?.strip_prefix(t.account_id.as_str())?.strip_prefix(':')?;
    valid_month(rest).then_some(rest)
}

/// Whether a row carries YNAB's interest marker.
pub fn ynab_interest(t: &Transaction) -> bool {
    t.extra.get("source").is_some_and(|s| s["debt_transaction_type"] == "interest")
}

/// What a charge row says about its period.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
pub enum ChargePeriod {
    /// A calendar month (legacy loans, YNAB markers).
    Month(String),
    /// An installment's original due date (planned loans).
    Due(String),
    /// Recognized as a charge, period unknown: needs review before anything relies on it.
    Unknown,
}

impl ChargePeriod {
    /// The calendar month this period counts in for a loan without a plan.
    pub fn month(&self) -> Option<&str> {
        match self {
            Self::Month(m) => Some(m),
            Self::Due(d) => d.get(..7),
            Self::Unknown => None,
        }
    }
}

/// How a row was recognized as a charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    /// `loanCharge` metadata.
    Metadata,
    /// A legacy `loan-interest:` ID.
    LegacyId,
    /// YNAB's interest marker in the row's source data.
    YnabMarker,
    /// `loanInterest: true`, a `loan-charge:` ID or unreadable metadata, without a period.
    FlagOnly,
    /// A debit on a planned loan's own account that is no transfer and has no other mark: the
    /// lender's row ([`lender_row`]). Its period is unknown.
    LenderRow,
}

/// One recognized charge on a header or an itemized split.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChargeFact {
    pub transaction_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_index: Option<usize>,
    pub loan_account_id: String,
    pub period: ChargePeriod,
    pub evidence: Evidence,
    /// The debit's magnitude.
    pub amount: i64,
    pub posted: String,
    /// The component breakdown when the row has metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge: Option<Charge>,
}

/// The charges a saved transaction carries: its header, or each itemized split.
pub fn classify(t: &Transaction) -> Vec<ChargeFact> {
    let fact = |period, evidence, charge: Option<Charge>, split: Option<usize>, loan: &str, amount: i64| ChargeFact {
        transaction_id: t.id.clone(),
        split_index: split,
        loan_account_id: loan.to_owned(),
        period,
        evidence,
        amount: amount.saturating_abs(),
        posted: t.date.clone(),
        charge,
    };
    let mut out = vec![];
    match t.extra.get(loan_records::keys::LOAN_CHARGE).map(loan_records::parse_versioned::<Charge>) {
        Some(Parsed::Valid(ch)) => {
            let loan = ch.loan_account_id.clone();
            out.push(fact(ChargePeriod::Due(ch.due_date.clone()), Evidence::Metadata, Some(ch), None, &loan, t.amount));
        }
        Some(_) => out.push(fact(ChargePeriod::Unknown, Evidence::FlagOnly, None, None, &t.account_id, t.amount)),
        None => {
            if let Some(month) = legacy_month(t) {
                out.push(fact(ChargePeriod::Month(month.into()), Evidence::LegacyId, None, None, &t.account_id, t.amount));
            } else if ynab_interest(t) {
                let month = t.date.get(..7).unwrap_or_default().to_owned();
                out.push(fact(ChargePeriod::Month(month), Evidence::YnabMarker, None, None, &t.account_id, t.amount));
            } else if t.extra.get("loanInterest").and_then(Value::as_bool) == Some(true) || t.id.starts_with(CHARGE_PREFIX) {
                out.push(fact(ChargePeriod::Unknown, Evidence::FlagOnly, None, None, &t.account_id, t.amount));
            }
        }
    }
    for (i, s) in t.splits.iter().enumerate() {
        match s.extra.get(loan_records::keys::LOAN_CHARGE).map(loan_records::parse_versioned::<Charge>) {
            Some(Parsed::Valid(ch)) => {
                let loan = ch.loan_account_id.clone();
                out.push(fact(ChargePeriod::Due(ch.due_date.clone()), Evidence::Metadata, Some(ch), Some(i), &loan, s.amount));
            }
            Some(_) => out.push(fact(ChargePeriod::Unknown, Evidence::FlagOnly, None, Some(i), &t.account_id, s.amount)),
            None => {}
        }
    }
    out
}

/// Whether `t`, on a loan's own account, reads as the lender's charge: money owed going up with no
/// transfer on any line (a payment, a disbursement moved from another account), no opening
/// balance and no charge mark of its own. Only a planned loan's account counts such rows
/// ([`ChargeIndex`]): a legacy loan keeps its calendar-month rule.
pub fn lender_row(t: &Transaction) -> bool {
    t.amount < 0
        && t.transfer_account_id.is_none()
        && t.splits.iter().all(|s| crate::ledger::transfer(s).is_none())
        && !crate::ledger::starting_balance(t)
        && !is_charge(t)
}

/// The planned loans' accounts and the first day their plans count from: where a lender's row
/// ([`lender_row`]) is a charge of its own.
fn planned_accounts(b: &Budget) -> HashMap<&str, String> {
    let Some(loans) = b.extra.get(loan_records::keys::LOANS).and_then(Value::as_array) else { return HashMap::new() };
    loans.iter().filter_map(|l| {
        let account = l.get("accountId")?.as_str()?;
        let month = l.get(loan_records::keys::PAYOFF_PLAN)?.get("effectiveMonth")?.as_str().filter(|m| valid_month(m))?;
        Some((account, format!("{month}-01")))
    }).collect()
}

/// Whether a row is (or carries) a loan charge. Such a row is never scheduled as a payment.
pub fn is_charge(t: &Transaction) -> bool {
    t.extra.contains_key(loan_records::keys::LOAN_CHARGE)
        || legacy_month(t).is_some()
        || ynab_interest(t)
        || t.extra.get("loanInterest").and_then(Value::as_bool) == Some(true)
        || t.id.starts_with(CHARGE_PREFIX)
        || t.splits.iter().any(|s| s.extra.contains_key(loan_records::keys::LOAN_CHARGE))
}

/// Every loan charge in a budget and in its Fresh Start history, indexed once.
#[derive(Default)]
pub struct ChargeIndex {
    facts: Vec<ChargeFact>,
    /// loan → months whose legacy charge a Fresh Start removed.
    history_months: HashMap<String, BTreeSet<String>>,
    /// (loan, due date) → components a Fresh Start removed.
    history_periods: BTreeMap<(String, String), [i64; 4]>,
}

impl ChargeIndex {
    pub fn new(b: &Budget) -> Self {
        let mut index = Self { facts: b.transactions.iter().flat_map(classify).collect(), ..Self::default() };
        // The lender's own rows on a planned loan's account, from the plan's first month: charges
        // whose period someone still has to say.
        let planned = planned_accounts(b);
        if !planned.is_empty() {
            index.facts.extend(b.transactions.iter()
                .filter(|t| planned.get(t.account_id.as_str()).is_some_and(|from| t.date.as_str() >= from.as_str()) && lender_row(t))
                .map(|t| ChargeFact {
                    transaction_id: t.id.clone(),
                    split_index: None,
                    loan_account_id: t.account_id.clone(),
                    period: ChargePeriod::Unknown,
                    evidence: Evidence::LenderRow,
                    amount: t.amount.saturating_abs(),
                    posted: t.date.clone(),
                    charge: None,
                }));
        }
        let history = b.extra.get("freshStartHistory");
        if let Some(months) = history.and_then(|h| h.get("loanInterestMonths")).and_then(Value::as_object) {
            for (loan, list) in months {
                index.history_months.insert(loan.clone(),
                    list.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect());
            }
        }
        let periods = loan_records::parse_list::<loan_records::Period>(history.and_then(|h| h.get(loan_records::keys::LOAN_PERIODS)));
        for p in periods.unwrap_or_default().into_iter().filter_map(Parsed::valid) {
            let entry = index.history_periods.entry((p.loan_account_id.clone(), p.due_date.clone())).or_default();
            for (slot, value) in entry.iter_mut().zip([p.interest, p.fees, p.escrow, p.unclassified]) {
                *slot = slot.saturating_add(value);
            }
        }
        index
    }

    pub fn facts(&self) -> &[ChargeFact] {
        &self.facts
    }

    /// The charges recorded for one loan.
    pub fn for_loan<'a>(&'a self, loan: &'a str) -> impl Iterator<Item = &'a ChargeFact> + 'a {
        self.facts.iter().filter(move |f| f.loan_account_id == loan)
    }

    /// Whether a loan without a plan already has its calendar month's charge: a legacy ID or
    /// YNAB marker for that month, a planned charge due in it, or a Fresh Start record of it.
    pub fn month_covered(&self, loan: &str, month: &str) -> bool {
        self.history_months.get(loan).is_some_and(|m| m.contains(month))
            || self.history_periods.keys().any(|(l, due)| l == loan && due.starts_with(month))
            || self.for_loan(loan).any(|f| f.period.month() == Some(month))
    }

    /// How much of one component of a planned installment is already charged: generated,
    /// statement and sibling rows, and Fresh Start history.
    pub fn component_charged(&self, loan: &str, due: &str, component: ChargeComponent) -> i64 {
        let slot = ChargeComponent::ALL.iter().position(|c| *c == component).unwrap_or(0);
        let history = self.history_periods.get(&(loan.to_owned(), due.to_owned())).map_or(0, |p| p[slot]);
        self.for_loan(loan)
            .filter(|f| f.period == ChargePeriod::Due(due.to_owned()))
            .filter_map(|f| f.charge.as_ref())
            .fold(history, |sum, ch| sum.saturating_add(ch.component(component)))
    }

    /// The total already charged for a planned installment, all components.
    pub fn due_charged(&self, loan: &str, due: &str) -> i64 {
        ChargeComponent::ALL.iter().fold(0i64, |s, c| s.saturating_add(self.component_charged(loan, due, *c)))
    }

    /// A legacy or YNAB charge for the month an installment is due in, before a plan's
    /// effective month: compatible evidence for that installment.
    pub fn legacy_month_charged(&self, loan: &str, month: &str) -> i64 {
        let posted: i64 = self.for_loan(loan)
            .filter(|f| matches!(f.evidence, Evidence::LegacyId | Evidence::YnabMarker) && f.period.month() == Some(month))
            .map(|f| f.amount).sum();
        posted
    }

    /// Charges whose period is unknown, for the repair review.
    pub fn unknown<'a>(&'a self, loan: &'a str) -> Vec<&'a ChargeFact> {
        self.for_loan(loan).filter(|f| f.period == ChargePeriod::Unknown).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Cleared, Split};

    #[test]
    fn component_ids_match_the_contract_vectors() {
        let due = "2027-01-20";
        for (component, digest) in [
            (ChargeComponent::Interest, "e215511a324c5a4bdc4f3854a6af483c7db29b33f6e418f0e5552977a46d882b"),
            (ChargeComponent::Fees, "f374a6258567691b80f36a9e5145d9d4653c17b76e0337ed163350ddcde81465"),
            (ChargeComponent::Escrow, "b8383d3984e9546f9361d487642d1e74a7d1795288cceccba6bee3dd2d292bf2"),
            (ChargeComponent::Unclassified, "c52522eaca0cae400be017ccb452b0f4c56faf6c7b89a02dd6c0595981645759"),
        ] {
            assert_eq!(charge_id("car", due, component), format!("loan-charge:{digest}"), "{component:?}");
        }
        // The bytes hashed are the compact JSON array with no trailing newline.
        assert_eq!(serde_json::to_vec(&json!([1, "car", due, "interest"])).unwrap(), br#"[1,"car","2027-01-20","interest"]"#);
        assert_ne!(charge_id("car", "2027-02-20", ChargeComponent::Interest), charge_id("car", due, ChargeComponent::Interest));
    }

    fn row(id: &str, account: &str, date: &str) -> Transaction {
        Transaction {
            extra: Default::default(), id: id.into(), date: date.into(), account_id: account.into(),
            payee: "Loan interest & fees".into(), memo: "".into(), amount: -6000, status: Cleared::Uncleared,
            splits: vec![Split { extra: Default::default(), category_id: None, amount: -6000 }],
            transfer_account_id: None, transfer_status: None,
        }
    }

    #[test]
    fn a_legacy_charge_keeps_its_month_after_it_is_moved() {
        let moved = row("loan-interest:car:2027-01", "car", "2027-02-02");
        assert_eq!(legacy_month(&moved), Some("2027-01"));
        assert_eq!(classify(&moved)[0].period, ChargePeriod::Month("2027-01".into()));
        // The whole account prefix must match: an ID made for another account is not this one's.
        assert_eq!(legacy_month(&row("loan-interest:car:2027-01", "cart", "2027-01-20")), None);
        assert_eq!(legacy_month(&row("loan-interest:car:x:2027-01", "car:x", "2027-01-20")), Some("2027-01"));
        assert_eq!(legacy_month(&row("loan-interest:car:x:2027-01", "car", "2027-01-20")), None);
        for bad in ["loan-interest:car:2027-13", "loan-interest:car:2027-1", "loan-interest:car2027-01", "loan-interest:car:2027-01-20"] {
            assert_eq!(legacy_month(&row(bad, "car", "2027-01-20")), None, "{bad}");
        }
        let mut index_budget = Budget::default();
        index_budget.transactions.push(moved);
        let index = ChargeIndex::new(&index_budget);
        assert!(index.month_covered("car", "2027-01"));
        assert!(!index.month_covered("car", "2027-02"), "moving January's charge never covers February");
    }

    #[test]
    fn ynab_markers_metadata_and_flags_are_charges_but_a_flag_has_no_period() {
        let mut ynab = row("imported", "car", "2027-03-01");
        ynab.extra.insert("source".into(), json!({"debt_transaction_type": "interest"}));
        assert_eq!((classify(&ynab)[0].evidence, classify(&ynab)[0].period.clone()), (Evidence::YnabMarker, ChargePeriod::Month("2027-03".into())));
        let mut flag = row("copy-of-interest", "car", "2027-03-05");
        flag.extra.insert("loanInterest".into(), json!(true));
        assert_eq!(classify(&flag)[0].period, ChargePeriod::Unknown);
        assert!(is_charge(&flag));
        let mut planned = row(&charge_id("car", "2027-01-20", ChargeComponent::Interest), "car", "2027-02-02");
        planned.extra.insert("loanInterest".into(), json!(true));
        planned.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"generated","interest":6000}));
        let fact = &classify(&planned)[0];
        assert_eq!((fact.evidence, fact.period.clone()), (Evidence::Metadata, ChargePeriod::Due("2027-01-20".into())));
        // A planned charge is never also a legacy interest month of its posting date.
        let mut b = Budget::default();
        b.transactions = vec![planned, ynab, flag];
        let index = ChargeIndex::new(&b);
        assert_eq!(index.component_charged("car", "2027-01-20", ChargeComponent::Interest), 6000);
        assert_eq!(index.component_charged("car", "2027-01-20", ChargeComponent::Fees), 0);
        assert!(index.month_covered("car", "2027-01") && !index.month_covered("car", "2027-02"));
        assert!(index.month_covered("car", "2027-03"));
        assert_eq!(index.unknown("car").len(), 1);
        assert!(!is_charge(&row("payment", "cash", "2027-01-20")));
    }

    #[test]
    fn a_lenders_own_row_on_a_planned_loan_is_a_charge_whose_period_is_unknown() {
        use crate::loan_records::tests::{car_budget, plan, planned, transfer};
        // The lender's statement row, imported into the loan account: a plain payee, no mark.
        let mut lender = row("bank:car:interest-jan", "car", "2027-01-20");
        lender.payee = "INTEREST CHARGED".into();
        lender.amount = -6010;
        lender.splits[0].amount = -6010;
        let mut b = planned(plan());
        b.transactions = vec![lender.clone(), transfer("pay", "2027-01-18", 45000)];
        assert!(lender_row(&lender));
        assert!(!lender_row(&b.transactions[1]), "a payment into the loan is no charge");
        let index = ChargeIndex::new(&b);
        let unknown = index.unknown("car");
        assert_eq!(unknown.len(), 1);
        assert_eq!((unknown[0].transaction_id.as_str(), unknown[0].evidence, unknown[0].amount), ("bank:car:interest-jan", Evidence::LenderRow, 6010));
        // It never covers a calendar month, and it is no planned component until someone says which.
        assert!(!index.month_covered("car", "2027-01"));
        assert_eq!(index.due_charged("car", "2027-01-20"), 0);
        // Before the plan counts, and on a loan with no plan, the calendar-month rule stays as it was.
        let mut early = b.clone();
        early.transactions[0].date = "2026-12-20".into();
        assert!(ChargeIndex::new(&early).unknown("car").is_empty());
        let mut legacy = car_budget();
        legacy.transactions = vec![lender.clone()];
        assert!(ChargeIndex::new(&legacy).unknown("car").is_empty());
        // Said which installment it covers (Use statement), it is that period's statement charge.
        let mut stated = b.clone();
        stated.transactions[0].extra.insert("loanInterest".into(), json!(true));
        stated.transactions[0].extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"statement","interest":6010}));
        let index = ChargeIndex::new(&stated);
        assert!(index.unknown("car").is_empty());
        assert_eq!(index.component_charged("car", "2027-01-20", ChargeComponent::Interest), 6010);
        // An opening balance, money in and a transfer out of the loan account are no lender's charge.
        let mut opening = lender.clone();
        opening.payee = "Starting Balance".into();
        opening.splits[0].category_id = None;
        opening.extra.insert("startingBalance".into(), json!(true));
        let mut credit = lender.clone();
        credit.amount = 6010;
        credit.splits[0].amount = 6010;
        let mut moved = lender.clone();
        moved.transfer_account_id = Some("cash".into());
        for t in [opening, credit, moved] {
            assert!(!lender_row(&t), "{t:?}");
        }
    }

    #[test]
    fn fresh_start_history_counts_as_charged() {
        let mut b = Budget::default();
        b.extra.insert("freshStartHistory".into(), json!({
            "loanInterestMonths": {"car": ["2026-12"]},
            "loanPeriods": [{"version":1,"loanAccountId":"car","dueDate":"2027-01-20","paid":45000,"interest":6000,"escrow":500}]
        }));
        let index = ChargeIndex::new(&b);
        assert!(index.month_covered("car", "2026-12") && index.month_covered("car", "2027-01"));
        assert_eq!(index.due_charged("car", "2027-01-20"), 6500);
        assert_eq!(index.component_charged("car", "2027-01-20", ChargeComponent::Escrow), 500);
    }
}
