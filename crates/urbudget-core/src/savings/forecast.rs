use super::*;
use crate::reports::ForecastEvent;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimate {
    pub account_id: String,
    pub destination: String,
    pub date: String,
    pub amount: i64,
    pub covered: bool,
    #[serde(skip)]
    pub(crate) offsets_income: bool,
}
impl Estimate {
    pub(crate) fn event(&self, b: &Budget) -> ForecastEvent {
        let a = b
            .accounts
            .iter()
            .find(|a| a.id == self.account_id)
            .expect("validated savings account");
        ForecastEvent {
            date: self.date.clone(),
            amount: self.amount,
            payee: format!(
                "{} · {}",
                tr("Estimated savings interest"),
                a.name
            ),
            account_id: self.destination.clone(),
            peer_id: None,
            category_id: None,
            schedule_id: None,
            invested: false,
            spending: 0,
            needs_category: false,
            income: self.amount,
            by_category: vec![],
            due_date: None,
            count: None,
            expected: true,
        }
    }
}
// Common denominator for ACT/365 and ACT/360 at 1 ppm. Keep the exact
// numerator as digits across a fresh start (including JSON/JS round trips).
const SCALE: i128 = 26_280_000_000;
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Accrual {
    as_of: String,
    numerator: String,
    minimum: i64,
    days: u32,
    rate: i64,
}
impl Accrual {
    pub(super) fn validate(&self) -> Result<(), String> {
        day(&self.as_of)?;
        if self.days > 31
            || self.minimum < 0
            || self.minimum > MAX_SAFE_TOTAL
            || !(0..=1000000).contains(&self.rate)
            || !self
                .numerator
                .parse::<i128>()
                .is_ok_and(|n| (0..=i128::from(MAX_SAFE_TOTAL) * SCALE).contains(&n))
        {
            return Err(t!("Invalid accrued interest."));
        }
        Ok(())
    }
    fn step(&mut self, date: NaiveDate, t: &Terms, balance: i64) -> Result<Option<i64>, String> {
        let balance = balance.max(0);
        let mut n = self.numerator.parse::<i128>().unwrap_or(0);
        let last_day = calendar::month_end(date).day();
        let pay = date.month() % t.frequency == 0
            && date.day()
                == if t.pay_day == 0 {
                    last_day
                } else {
                    t.pay_day.min(last_day)
                };
        let iso = date.to_string();
        if self.days > 0 && (date.day() == 1 || iso == t.id) {
            n += self.minimum_value();
            self.days = 0;
        }
        self.as_of = iso;
        if t.method == "minimum365" {
            self.minimum = if self.days == 0 {
                balance
            } else {
                self.minimum.min(balance)
            };
            self.days += 1;
            self.rate = t.rate_ppm;
        } else {
            n += i128::from(balance)
                * i128::from(t.rate_ppm)
                * if t.method == "daily360" { 73 } else { 72 };
        }
        if pay {
            n += self.minimum_value();
            self.days = 0;
        }
        if n > i128::from(MAX_SAFE_TOTAL) * SCALE {
            return Err(t!("Savings estimates exceed the safe numeric range."));
        }
        self.numerator = if pay { "0".into() } else { n.to_string() };
        Ok(pay.then_some(((n + SCALE / 2) / SCALE) as i64))
    }
    fn minimum_value(&self) -> i128 {
        i128::from(self.minimum) * i128::from(self.days) * i128::from(self.rate) * 72
    }
}

pub(super) fn historical(
    b: &Budget,
    plans: &[Plan],
    on: NaiveDate,
) -> Result<HashMap<String, Accrual>, String> {
    let mut changes: HashMap<_, BTreeMap<NaiveDate, i64>> = plans
        .iter()
        .filter(|p| !p.terms.is_empty())
        .map(|p| (p.id.as_str(), BTreeMap::new()))
        .collect();
    let until = on.to_string();
    for x in ledger::transactions(b) {
        if x.date > until {
            continue;
        }
        for (id, n, _) in ledger::postings(&x) {
            if let Some(map) = changes.get_mut(id) {
                *map.entry(day(&x.date)?).or_default() += n
            }
        }
    }
    let mut result = HashMap::new();
    for p in plans {
        let Some(map) = changes.get(p.id.as_str()) else {
            continue;
        };
        let Some(first) = p.terms.iter().map(|t| &t.id).min() else {
            continue;
        };
        // Every supported cycle pays at least once each December.
        let mut date = day(first)?.max(NaiveDate::from_ymd_opt(on.year() - 1, 1, 1).ok_or_else(stale)?);
        let mut acc = Accrual::default();
        if let Some(c) = p.carry.as_ref().filter(|c| c.as_of <= until) {
            date = date.max(calendar::next_day(day(&c.as_of)?)?);
            acc = c.clone();
        }
        if let Some(paid) = p
            .credits
            .iter()
            .filter(|c| c.date <= until)
            .map(|c| &c.id)
            .max()
        {
            let start = calendar::next_day(day(paid)?)?;
            if start >= date {
                date = start;
                acc = Accrual::default()
            }
        }
        let mut balance = b
            .accounts
            .iter()
            .find(|a| a.id == p.id)
            .ok_or_else(stale)?
            .opening_balance
            + map.range(..date).map(|(_, n)| *n).sum::<i64>();
        while date <= on {
            balance += map.get(&date).copied().unwrap_or(0);
            if let Some(t) = p.terms_on(&date.to_string()) {
                // Past estimates never stand in for a missing bank credit.
                acc.step(date, t, balance)?;
            }
            date = calendar::next_day(date)?;
        }
        if !acc.as_of.is_empty() {
            result.insert(p.id.clone(), acc);
        }
    }
    Ok(result)
}

pub(crate) fn project(
    b: &Budget,
    today: &str,
    through: &str,
    balances: &BTreeMap<String, i64>,
    events: &[ForecastEvent],
) -> Result<Vec<Estimate>, String> {
    let mut plans = read(b)?;
    let open: HashSet<_> = b
        .accounts
        .iter()
        .filter(|a| a.kind == AccountKind::Cash && a.on_budget() && !a.archived)
        .map(|a| a.id.as_str())
        .collect();
    plans.retain(|p| open.contains(p.id.as_str()) && !p.terms.is_empty());
    if plans.is_empty() || through <= today {
        return Ok(vec![]);
    }
    let mut date = day(today)?;
    let end = day(through)?;
    let mut state = historical(b, &plans, date)?;
    let mut cash = balances.clone();
    let mut days: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for e in events {
        days.entry(e.date.as_str()).or_default().push(e)
    }
    let paid: HashMap<_, _> = plans
        .iter()
        .filter_map(|p| {
            p.credits
                .iter()
                .filter(|c| c.date.as_str() > today)
                .map(|c| c.id.as_str())
                .max()
                .map(|d| (p.id.as_str(), d))
        })
        .collect();
    let mut out = vec![];
    while date < end {
        date = calendar::next_day(date)?;
        let iso = date.to_string();
        let mut known = days.remove(iso.as_str()).unwrap_or_default();
        let mut after = vec![];
        for e in &known {
            if let Some(n) = cash.get_mut(&e.account_id) {
                *n += e.amount
            }
        }
        for p in &plans {
            let Some(t) = p.terms_on(&iso) else { continue };
            if paid.get(p.id.as_str()).is_some_and(|d| *d >= iso.as_str()) {
                state.remove(&p.id);
                continue;
            }
            let acc = state.entry(p.id.clone()).or_default();
            let before = acc.clone();
            let Some(mut amount) = acc.step(date, t, cash[&p.id])? else {
                continue;
            };
            if amount == 0 || !open.contains(t.destination.as_str()) {
                continue;
            }
            let name = interest_name(b.accounts.iter().find(|a| a.id == p.id).ok_or_else(stale)?);
            // Each explicit occurrence covers at most one estimate. A credit to
            // its own source starts earning tomorrow, not on its payment day.
            let mut matched = None;
            for (index, e) in known.iter().enumerate() {
                if e.account_id != t.destination
                    || e.invested
                    || e.amount <= 0
                    || e.income != e.amount
                {
                    continue;
                }
                let named = e.payee == name;
                if !named && !is_interest_payee(&e.payee) {
                    continue;
                }
                let expected = if p.id == t.destination {
                    before
                        .clone()
                        .step(date, t, cash[&p.id] - e.amount)?
                        .unwrap_or_default()
                } else {
                    amount
                };
                if named || expected == e.amount {
                    matched = Some(index);
                    amount = e.amount;
                    break;
                }
            }
            let entry = matched.map(|i| known.remove(i));
            let covered = entry.is_some();
            let offsets_income =
                entry.is_some_and(|e| e.schedule_id.is_some() || e.date[..7] != today[..7]);
            if !covered {
                after.push((&t.destination, amount))
            }
            out.push(Estimate {
                date: iso.clone(),
                account_id: p.id.clone(),
                destination: t.destination.clone(),
                amount,
                covered,
                offsets_income,
            });
        }
        for (dest, amount) in after {
            let n = cash.get_mut(dest).ok_or_else(stale)?;
            *n = n
                .checked_add(amount)
                .filter(|n| *n <= MAX_SAFE_TOTAL)
                .ok_or_else(|| t!("Savings estimates exceed the safe numeric range."))?;
        }
    }
    Ok(out)
}

/// The savings accounts whose interest goes to an account that has been closed since.
pub(crate) fn closed_payouts(b: &Budget, today: &str, through: &str) -> Result<Vec<crate::deposits::ClosedPayout>, String> {
    let mut out = vec![];
    for p in read(b)?.iter().filter(|_| through > today) {
        let Some(a) = b.accounts.iter().find(|a| a.id == p.id && !a.archived) else { continue };
        let Some(t) = p.terms_on(through).filter(|t| t.rate_ppm > 0) else { continue };
        if let Some(to) = crate::deposits::closed(b, &t.destination) {
            out.push(crate::deposits::ClosedPayout { account_id: a.id.clone(), name: a.name.clone(), destination: to.name.clone() });
        }
    }
    Ok(out)
}
/// The interest already in the register that nobody has matched to a savings account, where that
/// account's own interest is forecast from its rate: counted as usual income too, it would be
/// expected twice. In another account it's paid into, only what is named for it or as plain
/// interest: a bond's or a friend's loan's is income of its own.
pub(crate) fn unmatched_interest(b: &Budget) -> Result<HashSet<String>, String> {
    let plans = read(b)?;
    let open = |id: &str| b.accounts.iter().find(|a| a.id == id && a.kind == AccountKind::Cash && a.on_budget() && !a.archived);
    let mut earning: HashMap<&str, Vec<&Account>> = HashMap::new();
    for p in &plans {
        let (Some(a), Some(t)) = (open(&p.id), p.terms.last()) else { continue };
        if t.rate_ppm > 0 && open(&t.destination).is_some() {
            for to in p.terms.iter().map(|t| t.destination.as_str()).chain([p.id.as_str()]) {
                earning.entry(to).or_default().push(a);
            }
        }
    }
    if earning.is_empty() {
        return Ok(HashSet::new());
    }
    Ok(b.transactions
        .iter()
        .filter(|x| eligible(x) && earning.get(x.account_id.as_str()).is_some_and(|from| from.iter().any(|a| {
            x.payee == interest_name(a)
                || is_interest_payee(&x.payee) && (a.id == x.account_id || plain_interest(&x.payee) || x.payee.to_lowercase().contains(&a.name.to_lowercase()))
        })))
        .map(|x| x.id.clone())
        .collect())
}

/// Interest and nothing that says whose, as a bank writes a savings account's.
fn plain_interest(payee: &str) -> bool {
    const WITH: &[&str] = &["savings", "payment", "paid", "credit", "earned", "bank"];
    ["利息", "利子", "이자"].contains(&payee.trim())
        || payee.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).all(|w| WITH.contains(&w.to_lowercase().as_str()) || is_interest_payee(w))
}
/// Recognizes bank-interest payees across all 14 app languages.
fn is_interest_payee(payee: &str) -> bool {
    const CJK: &[&str] = &["利息", "利子", "이자"];
    if CJK.iter().any(|word| payee.contains(word)) {
        return true;
    }
    const WORDS: &[&str] = &[
        "interest",
        "أرباح", "فائدة", "فوائد",
        "interés", "intereses", "interes",
        "zinsen", "zins",
        "intérêt", "intérêts", "interet", "interets",
        "juros", "rendimento", "rendimentos",
        "interessi", "interesse",
        "faiz", "faizi", "faizler", "getiri",
        "odsetki", "odsetek",
        "проценты", "процентов", "процент",
    ];
    payee
        .split(|c: char| !c.is_alphanumeric())
        .any(|token| !token.is_empty() && WORDS.contains(&token.to_lowercase().as_str()))
}
