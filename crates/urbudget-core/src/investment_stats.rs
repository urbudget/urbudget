//! Figures for an investment account's page, worked out from what its broker reported
//! (`investments`): how it did over a period, its ups and downs, each month's gain, what it
//! holds and what it earned and was charged. Nothing here uses prices of its own.
//!
//! All three apps read them through the engine's `investmentPage` (the desktop's own copy of
//! these figures, `investmentStats.ts`, was retired on 18 November 2026; the tests here began
//! as that file's cases).
//!
//! `portfolio` is the accounts together, for Reports: their value, money put in and gain over
//! a range of months, taken from the ledger so they agree with Net worth; what they hold
//! today; and what they earned and were charged. Every app reads it (`investmentsReport`).

use crate::domain::{decimal as plain, AccountKind, Budget};
use crate::investments::{self, Commissions, Holding, Holdings};
use crate::{ledger, reports};
use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// How far back a figure looks: a month, three, since January, a year, or since tracking began.
pub const PERIODS: [&str; 5] = ["1m", "3m", "ytd", "1y", "all"];

fn date(iso: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}
fn days(iso: &str) -> i64 {
    date(iso).map_or(0, |d| i64::from(d.num_days_from_ce()))
}
/// The same day `months` earlier, or the month's last day when it has no such day.
fn months_before(iso: &str, months: u32) -> String {
    date(iso).and_then(|d| d.checked_sub_months(Months::new(months))).map_or_else(|| iso.to_string(), |d| d.to_string())
}

/// Money put into the account (positive) or taken out, by day, oldest first. The broker's own
/// record when the holdings carry it; for holdings brought in before they did, what the budget
/// has in the account apart from the lines `investments` writes.
pub fn flows_of(b: &Budget, held: &Holdings) -> Vec<(String, i64)> {
    if let Some(flows) = &held.flows {
        return flows.clone();
    }
    let mut by_day = std::collections::BTreeMap::<&str, i64>::new();
    for t in &b.transactions {
        if investments::generated(t) || t.extra.get("investment").is_some_and(|v| !v.is_null()) {
            continue;
        }
        if t.account_id == held.account_id {
            *by_day.entry(&t.date).or_default() += t.amount;
        } else if t.transfer_account_id.as_deref() == Some(&held.account_id) {
            *by_day.entry(&t.date).or_default() -= t.amount;
        } else {
            for s in &t.splits {
                if s.extra.get("transferAccountId").and_then(|v| v.as_str()) == Some(&held.account_id) {
                    *by_day.entry(&t.date).or_default() -= s.amount;
                }
            }
        }
    }
    by_day.into_iter().filter(|(_, amount)| *amount != 0).map(|(day, amount)| (day.to_string(), amount)).collect()
}

/// How the account did over a period, ending on the last day the broker valued it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Performance {
    /// Where the period starts among the account's valued days.
    pub first: usize,
    /// The day the period is measured from, and its last day.
    pub from: String,
    pub to: String,
    /// The account's value on those two days.
    pub start: i64,
    pub end: i64,
    /// Money put in, less money taken out, after `from`.
    pub put: i64,
    /// What the value changed by beyond the money put in.
    pub gain: i64,
    /// The gain as a share of the money at work (the Modified Dietz return): the starting value
    /// plus each deposit weighted by how much of the period it was there for. None when there
    /// was no money at work to measure against.
    pub rate: Option<f64>,
    /// The values from `from` on, and the gain so far on each of those days: it ends at `gain`.
    /// The gains are sent, the page's `gains` rebased to the period's first day (0 there).
    #[serde(skip)]
    pub values: Vec<(String, i64)>,
    pub gains: Vec<i64>,
}
/// The day the return is measured from: the period's first, unless the money at work then was
/// under a twentieth of the most there was in the period, and then the day it first reached
/// that. An account that held next to nothing until money arrived late in the period would
/// otherwise have its gain set against that money spread over the whole period: an account
/// empty until two deposits in its last weeks read a loss of under 5% as about -40% over a year.
fn at_work_from<'a>(start: i64, flows: &[(&'a str, i64)], from: &'a str) -> &'a str {
    let mut sorted = flows.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut capital = start;
    let mut peak = start.max(0);
    for (_, amount) in &sorted {
        capital += amount;
        peak = peak.max(capital);
    }
    if start.saturating_mul(20) >= peak {
        return from;
    }
    let mut capital = start;
    for (day, amount) in &sorted {
        capital += amount;
        if capital.saturating_mul(20) >= peak {
            return (*day).max(from);
        }
    }
    from
}
/// The gain as a share of the money at work between two days (the Modified Dietz return): the
/// value at the start, plus each of `flows` for the share of the days it was there, from the
/// day `at_work_from` says. None when there were no days, or no money at work, to measure against.
fn dietz<'a>(start: i64, gain: i64, flows: impl Iterator<Item = (&'a str, i64)>, from: &'a str, to: &str) -> Option<f64> {
    let flows: Vec<(&str, i64)> = flows.collect();
    let from = at_work_from(start, &flows, from);
    let span = days(to) - days(from);
    if span <= 0 {
        return None;
    }
    let mut weighted = 0.0;
    for (day, amount) in &flows {
        weighted += (*amount as f64) * ((days(to) - days(day)).clamp(0, span) as f64) / (span as f64);
    }
    let at_work = start as f64 + weighted;
    (at_work > 0.0).then(|| gain as f64 / at_work)
}
/// From an account's values day by day, oldest first, and the money put in or taken out.
pub fn performance(values: &[(String, i64)], flows: &[(String, i64)], period: &str) -> Option<Performance> {
    let (to, end) = values.last()?.clone();
    let wanted = match period {
        "all" => values[0].0.clone(),
        "ytd" => format!("{}-12-31", date(&to).map_or(0, |d| d.year()) - 1),
        "1m" => months_before(&to, 1),
        "3m" => months_before(&to, 3),
        _ => months_before(&to, 12),
    };
    // The last valued day on or before the period's start; tracking that began later starts there.
    let first = values.iter().take_while(|(day, _)| *day <= wanted).count().saturating_sub(1);
    let (from, start) = values[first].clone();
    let within = || flows.iter().filter(|(day, _)| *day > from && *day <= to).map(|(day, amount)| (day.as_str(), *amount));
    let put: i64 = within().map(|(_, amount)| amount).sum();
    let gain = end - start - put;
    let rate = dietz(start, gain, within(), &from, &to);
    // Day by day: what the value has moved by, less what had been put in by then.
    let within = values[first..].to_vec();
    let mut at = 0;
    let mut so_far = 0;
    let gains = within
        .iter()
        .map(|(day, value)| {
            while at < flows.len() && flows[at].0 <= *day {
                if flows[at].0 > from {
                    so_far += flows[at].1;
                }
                at += 1;
            }
            value - start - so_far
        })
        .collect();
    Some(Performance { first, from, to, start, end, put, gain, rate, values: within, gains })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Day {
    pub date: String,
    pub amount: i64,
}
/// The furthest the gain fell back from a high: by how much, between which days, and as a
/// share of what the account was worth at that high.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Drop {
    pub amount: i64,
    pub from: String,
    pub to: String,
    pub rate: Option<f64>,
}
/// A period's ups and downs, day by day.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Swings {
    /// The day the account gained most and the day it lost most, beyond money moved.
    pub best: Option<Day>,
    pub worst: Option<Day>,
    /// The days it ended up, among the days it moved at all.
    pub up: usize,
    pub moved: usize,
    pub drop: Option<Drop>,
}
/// From a period's running gain: money moved is already out of it.
pub fn swings(did: &Performance) -> Swings {
    let mut out = Swings::default();
    let mut peak = 0;
    for i in 1..did.gains.len() {
        let day = &did.values[i].0;
        let amount = did.gains[i] - did.gains[i - 1];
        if amount != 0 {
            out.moved += 1;
        }
        if amount > 0 {
            out.up += 1;
        }
        if amount > 0 && amount > out.best.as_ref().map_or(0, |d| d.amount) {
            out.best = Some(Day { date: day.clone(), amount });
        }
        if amount < 0 && amount < out.worst.as_ref().map_or(0, |d| d.amount) {
            out.worst = Some(Day { date: day.clone(), amount });
        }
        if did.gains[i] >= did.gains[peak] {
            peak = i;
        }
        let fall = did.gains[i] - did.gains[peak];
        if fall < out.drop.as_ref().map_or(0, |d| d.amount) {
            let high = did.values[peak].1;
            out.drop = Some(Drop { amount: fall, from: did.values[peak].0.clone(), to: day.clone(), rate: (high > 0).then(|| fall as f64 / high as f64) });
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Month {
    pub month: String,
    pub gain: i64,
}
/// The gain in each month the broker valued the account: what its value moved by from the last
/// valued day before the month to the last one in it, less the money put in between them. The
/// first month runs from the first valued day.
pub fn monthly(held: &Holdings, flows: &[(String, i64)]) -> Vec<Month> {
    let mut out = vec![];
    let Some((mut since, mut before)) = held.values.first().cloned() else { return out };
    for (i, (day, value)) in held.values.iter().enumerate() {
        let month = day.get(..7).unwrap_or(day);
        // Only a month's last valued day; and a month whose only valued day is the very first
        // has nothing to be measured from.
        if held.values.get(i + 1).is_some_and(|next| next.0.get(..7) == Some(month)) || i == 0 {
            continue;
        }
        let put: i64 = flows.iter().filter(|(d, _)| *d > since && d <= day).map(|(_, amount)| amount).sum();
        out.push(Month { month: month.to_string(), gain: value - before - put });
        (since, before) = (day.clone(), *value);
    }
    out
}

/// The last valued day's change beyond money put in that day, and the day it's measured from.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DayChange {
    pub amount: i64,
    pub since: String,
}
pub fn day_change(held: &Holdings, flows: &[(String, i64)]) -> Option<DayChange> {
    let [.., (since, before), (day, value)] = held.values.as_slice() else { return None };
    let put: i64 = flows.iter().filter(|(d, _)| d == day).map(|(_, amount)| amount).sum();
    Some(DayChange { amount: value - before - put, since: since.clone() })
}

/// What a broker's asset category is called, for a group of holdings and for one: English
/// keys the apps translate.
pub fn kind(code: &str) -> (&'static str, &'static str) {
    match code {
        "STK" => ("Stocks", "Stock"),
        "FUND" => ("Funds", "Fund"),
        "BOND" | "BILL" => ("Bonds", "Bond"),
        "OPT" | "FOP" | "IOPT" | "WAR" => ("Options", "Option"),
        "FUT" => ("Futures", "Future"),
        "CASH" => ("Currencies", "Currency"),
        "CRYPTO" => ("Crypto", "Crypto"),
        "CMDTY" => ("Commodities", "Commodity"),
        "CFD" => ("CFDs", "CFD"),
        // A source that doesn't say what a holding is: it is a holding, and nothing more is claimed.
        "" => ("Holdings", ""),
        _ => ("Other holdings", "Other"),
    }
}

/// What one holding is, more finely than its kind, from the broker's category, finer category
/// and an option's side: an English key the apps translate ("ETF", "Call option"). A finer
/// category is matched whatever its case and spaces; without one, it is the kind's singular.
/// Currencies written with three decimals; those without any are `domain::WHOLE_UNIT_CURRENCIES`,
/// and every other has two.
const THREE_DECIMALS: [&str; 7] = ["KWD", "BHD", "OMR", "JOD", "TND", "LYD", "IQD"];
/// An amount in `currency` with that currency's usual decimals ("17098.9999" USD is "17099.00",
/// "4000" is "4000.00", "1.25" KWD is "1.250"), rounded half away from zero; as it came when it
/// doesn't read. The apps show these amounts as they get them.
pub fn in_minor_units(amount: &str, currency: &str) -> String {
    let places = if crate::domain::whole_units(currency) { 0 } else if THREE_DECIMALS.contains(&currency) { 3 } else { 2 };
    crate::flex::Dec::parse(amount).map_or_else(|| amount.to_string(), |value| value.fixed(places))
}
/// Only unambiguous subtypes. A combined "ETFs & closed end funds" heading gives no subtype.
pub(crate) fn fund_subtype(text: &str) -> Option<&'static str> {
    let key: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(*c, '-' | '_')).collect();
    match key.to_ascii_uppercase().as_str() {
        "ETF" | "ETFS" | "EXCHANGETRADEDFUND" | "EXCHANGETRADEDFUNDS" => Some("ETF"),
        "CEF" | "CEFS" | "CLOSEDENDFUND" | "CLOSEDENDFUNDS" => Some("CLOSED-END FUND"),
        _ => None,
    }
}

pub fn instrument(code: &str, sub_kind: &str, put_call: &str) -> &'static str {
    let sub = sub_kind.trim().to_ascii_uppercase();
    let side = put_call.trim().to_ascii_uppercase();
    if matches!(code, "STK" | "FUND") {
        if let Some(fund) = fund_subtype(&sub) {
            return if fund == "ETF" { "ETF" } else { "Closed-end fund" };
        }
    }
    match code {
        "STK" => match sub.as_str() {
            "ETN" => "Exchange-traded note",
            "REIT" => "REIT",
            "ADR" | "GDR" => "Depositary receipt",
            "PREFERRED" => "Preferred share",
            "RIGHT" => "Right",
            _ => "Stock",
        },
        "BILL" => "Treasury bill",
        "BOND" if sub.contains("GOVT") => "Government bond",
        "BOND" if sub.contains("CORP") => "Corporate bond",
        "OPT" | "FOP" | "IOPT" | "WAR" if side == "C" || side == "CALL" => "Call option",
        "OPT" | "FOP" | "IOPT" | "WAR" if side == "P" || side == "PUT" => "Put option",
        _ => kind(code).1,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub key: String,
    /// Signed net, with its positive and negative pieces kept apart for weights.
    pub value: i64,
    pub positive: i64,
    pub negative: i64,
    pub share: f64,
    /// By currency only: what the part is in that currency, as a plain decimal, or null when
    /// some of it isn't known in that currency. Left out of the other lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<Option<String>>,
    /// The portfolio's types only (`Allocation::by_instrument`): its share as a share of its
    /// kind's (`parent` among `by_kind`), where it has a kind of its own and both are above zero.
    #[serde(rename = "parentShare", skip_serializing_if = "Option::is_none")]
    pub parent_share: Option<f64>,
}
/// The order every list of parts is in: largest `positive` (the parts above zero) first, then
/// largest net `value`, then by name (and a type's kind), so the apps show them as they come.
fn largest_first(a: &Part, b: &Part) -> std::cmp::Ordering {
    b.positive.cmp(&a.positive).then(b.value.cmp(&a.value)).then_with(|| a.key.cmp(&b.key)).then_with(|| a.parent.cmp(&b.parent))
}
/// Group only after separating signs. A fully offset group still owns a slice. In
/// [`largest_first`] order.
fn parts(pieces: &[Component], key: fn(&Component) -> &str, typed: bool) -> Vec<Part> {
    let mut groups = BTreeMap::new();
    let mut total = 0;
    for c in pieces.iter().filter(|c| c.value != 0) {
        let group = (key(c), typed.then_some(c.kind.as_str()));
        let (positive, negative) = groups.entry(group).or_insert((0, 0));
        *positive += c.value.max(0);
        *negative += c.value.min(0);
        total += c.value.max(0);
    }
    let mut out: Vec<_> = groups.into_iter().map(|((key, parent), (positive, negative))| Part {
        parent: parent.map(str::to_owned),
        key: key.to_owned(),
        value: positive + negative,
        positive,
        negative,
        share: if total > 0 { positive as f64 / total as f64 } else { 0.0 },
        amount: None,
        parent_share: None,
    }).collect();
    out.sort_by(largest_first);
    out
}
/// What no source gave a kind for, as the reports name it.
pub const OTHER_INVESTMENTS: &str = "Other investments";
/// The kinds as the reports show them (`Allocation::kinds`).
fn shown_kinds(pieces: &[Component], positive_total: i64) -> Vec<Part> {
    let mut groups: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for c in pieces.iter().filter(|c| c.value != 0) {
        let key = if matches!(c.kind.as_str(), "Holdings" | "Other holdings") { OTHER_INVESTMENTS } else { c.kind.as_str() };
        let (positive, negative) = groups.entry(key).or_default();
        *positive += c.value.max(0);
        *negative += c.value.min(0);
    }
    let mut out: Vec<Part> = groups.into_iter().map(|(key, (positive, negative))| Part {
        parent: None,
        key: key.to_owned(),
        value: positive + negative,
        positive,
        negative,
        share: if positive_total > 0 { positive as f64 / positive_total as f64 } else { 0.0 },
        amount: None,
        parent_share: None,
    }).collect();
    out.sort_by(largest_first);
    out
}
fn add(sums: &mut Vec<(String, i64)>, key: &str, value: i64) {
    match sums.iter_mut().find(|(k, _)| k == key) {
        Some((_, sum)) => *sum += value,
        None => sums.push((key.to_string(), value)),
    }
}
fn class(p: &Holding) -> (&'static str, &'static str) {
    match instrument(&p.kind, &p.sub_kind, &p.put_call) {
        "ETF" | "Closed-end fund" => kind("FUND"),
        _ => kind(&p.kind),
    }
}
/// Holdings' values added up by kind, under the group names of `kind`, in the order first met.
pub fn kinds(positions: &[Holding]) -> Vec<(String, i64)> {
    let mut sums = vec![];
    for p in positions {
        add(&mut sums, class(p).0, p.value);
    }
    sums
}
/// What tells one holding from another across accounts: its ISIN, else the broker's id for
/// it, else its symbol (or name) with its currency, so one ticker in two currencies is two.
pub fn holding_key(isin: &str, conid: &str, symbol: &str, name: &str, currency: &str) -> String {
    if !isin.is_empty() {
        isin.to_string()
    } else if !conid.is_empty() {
        conid.to_string()
    } else {
        format!("{} {currency}", if symbol.is_empty() { name } else { symbol })
    }
}

/// What the account holds, added up.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub by_instrument: Vec<Part>,
    /// What the positions cost and have gained, over the ones the broker gives a cost for,
    /// and that gain as a share of the cost.
    pub cost: Option<i64>,
    pub unrealised: Option<i64>,
    pub unrealised_rate: Option<f64>,
    pub cash: i64,
    /// The account by kind of holding (the group keys of `kind`, "Cash", "Accrued") and by currency.
    /// Each list (`byInstrument` too) in `largest_first` order: largest `positive`, then `value`,
    /// then name.
    pub by_kind: Vec<Part>,
    pub by_currency: Vec<Part>,
}
/// Use the same signed components for the account page and all four portfolio breakdowns.
fn components_of(h: &Holdings, key: impl Fn(&Holding) -> String) -> Vec<Component> {
    let mut pieces = Vec::new();
    let mut rest = h.total;
    let mut add = |holding_key, kind: &str, instrument: &str, currency: &str, source, value| {
        pieces.push(Component {
            account_id: h.account_id.clone(), holding_key, kind: kind.into(),
            instrument: if instrument.is_empty() { kind } else { instrument }.into(),
            currency: currency.into(), source, value,
        });
    };
    for p in &h.positions {
        add(Some(key(p)), class(p).0, instrument(&p.kind, &p.sub_kind, &p.put_call), &p.currency, "position", p.value);
        rest -= p.value;
    }
    for c in &h.cash {
        add(None, "Cash", "Cash", &c.currency, "cash", c.value);
        rest -= c.value;
    }
    if h.other != 0 {
        add(None, "Accrued", "Accrued", &h.currency, "accrued", h.other);
        rest -= h.other;
    }
    if rest != 0 {
        let (kind, source) = if h.positions.is_empty() && h.cash.is_empty() && h.other == 0 {
            ("Balance only", "balanceOnly")
        } else {
            ("Difference", "difference")
        };
        add(None, kind, kind, &h.currency, source, rest);
    }
    pieces
}

fn priced_totals(held: &Holdings) -> Option<(i64, i64)> {
    held.positions.iter().filter_map(|p| Some((p.cost?, p.gain?))).reduce(|(a, b), (c, d)| (a + c, b + d))
}

pub fn totals(held: &Holdings) -> Totals {
    let pieces = components_of(held, |p| holding_key(&p.isin, &p.conid, &p.symbol, &p.name, &p.currency));
    let priced = priced_totals(held);
    Totals {
        by_instrument: parts(&pieces, |c| &c.instrument, true),
        cost: priced.map(|(cost, _)| cost),
        unrealised: priced.map(|(_, gain)| gain),
        unrealised_rate: priced.filter(|(cost, _)| *cost > 0).map(|(cost, gain)| gain as f64 / cost as f64),
        cash: held.cash.iter().map(|c| c.value).sum(),
        by_kind: parts(&pieces, |c| &c.kind, false),
        by_currency: parts(&pieces, |c| &c.currency, false),
    }
}

/// What the account earned and was charged over the twelve months ending with the month its
/// prices are from: dividends and interest (positive when received), tax withheld and fees
/// (negative when paid).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Earned {
    /// The months added up, first and last.
    pub from: String,
    pub to: String,
    pub dividends: i64,
    pub interest: i64,
    pub tax: i64,
    pub fees: i64,
    pub other: i64,
    /// Commissions on trades, over the period the broker's statement gave them for.
    pub commissions: Option<Commissions>,
    /// Dividends and interest; and fees, tax and the statement's commissions (over their own
    /// period, which the statement sets), negative when paid.
    pub income: i64,
    pub costs: i64,
    /// Each as a share of the account's value; none when the value isn't above 0 or the amount is 0.
    pub income_share: Option<f64>,
    pub costs_share: Option<f64>,
}
/// None when the broker's statement didn't say.
pub fn earned(held: &Holdings) -> Option<Earned> {
    if held.income.is_empty() && held.commissions.is_none() {
        return None;
    }
    let to = held.as_of.get(..7).unwrap_or(&held.as_of).to_string();
    let from = months_before(&format!("{to}-01"), 11).get(..7).unwrap_or(&to).to_string();
    let mut sum = Earned { from, to, dividends: 0, interest: 0, tax: 0, fees: 0, other: 0, commissions: held.commissions.clone(),
        income: 0, costs: 0, income_share: None, costs_share: None };
    for m in held.income.iter().filter(|m| m.month >= sum.from && m.month <= sum.to) {
        sum.dividends += m.dividends;
        sum.interest += m.interest;
        sum.tax += m.tax;
        sum.fees += m.fees;
        sum.other += m.other;
    }
    sum.income = sum.dividends + sum.interest;
    sum.costs = sum.fees + sum.tax + sum.commissions.as_ref().map_or(0, |c| c.amount);
    let of_account = |amount: i64| (held.total > 0 && amount != 0).then(|| amount as f64 / held.total as f64);
    (sum.income_share, sum.costs_share) = (of_account(sum.income), of_account(sum.costs));
    Some(sum)
}

/// One period of the page: how the account did, and its ups and downs when there are days enough.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Period {
    pub period: &'static str,
    #[serde(flatten)]
    pub did: Performance,
    pub swings: Option<Swings>,
}
/// A holding as the page lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub key: String,
    pub cost: Option<i64>,
    pub symbol: String,
    pub name: String,
    /// What a group of its kind is called, and one of them ("Stocks", "Stock").
    pub group: &'static str,
    pub one: &'static str,
    /// What it is, more finely (`instrument`): "ETF", "Call option", else as `one`.
    pub instrument: &'static str,
    pub currency: String,
    pub quantity: String,
    pub price: String,
    pub value: i64,
    /// What it is worth in its own currency, as a plain decimal; None when the source didn't say.
    pub amount: Option<String>,
    pub gain: Option<i64>,
    /// Its gain as a share of what it cost, and its value as a share of the account.
    pub rate: Option<f64>,
    pub share: Option<f64>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CashRow {
    pub currency: String,
    pub amount: String,
    pub value: i64,
    pub share: Option<f64>,
}
/// A holding named for a fact about it, with the share or return that makes it one.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Named {
    pub name: String,
    pub rate: f64,
}
/// Everything an investment account's page shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub account_id: String,
    /// Where the figures come from: "ibkr", or one of `investments::SOURCES`.
    pub source: String,
    pub source_account: String,
    pub as_of: String,
    pub currency: String,
    pub total: i64,
    /// Every valued day, the value on it, and the gain since the first of them: a period's
    /// running gain is this from its `first` day on, less the figure on that day.
    pub days: Vec<String>,
    pub values: Vec<i64>,
    pub gains: Vec<i64>,
    /// In the order of `PERIODS`; empty before the account was ever valued.
    pub periods: Vec<Period>,
    pub day_change: Option<DayChange>,
    /// The last twelve months the account was valued in, each with its gain.
    pub monthly: Vec<Month>,
    pub totals: Totals,
    pub holdings: Vec<Row>,
    pub cash: Vec<CashRow>,
    /// Dividends and interest earned but not yet paid, when enough to show; else 0.
    pub accrued: i64,
    /// The largest single line among holdings, cash and accrued: what the share bars are drawn against.
    pub largest: i64,
    /// What the shares are of: the account's parts above zero added up (`totals.byKind`'s positives).
    pub positive: i64,
    /// Cash (its parts above zero) and accrued income as shares of `positive`; none when there's
    /// nothing above zero, and accrued's none unless it is above zero too.
    pub cash_share: Option<f64>,
    pub accrued_share: Option<f64>,
    /// What it gained beyond the money put in since it was first valued (the "all" period's
    /// `gain`), for the account's card; none until it has been valued on two days.
    pub gain: Option<i64>,
    pub biggest: Option<Named>,
    /// The holdings that gained most and least against their cost, when two or more have one.
    pub best: Option<Named>,
    pub worst: Option<Named>,
    pub earned: Option<Earned>,
    /// The days counted as money moved on an estimate, with what was counted.
    pub estimated: Vec<Day>,
    /// Sections the broker's statement left out, by the name the broker shows.
    pub missing: Vec<String>,
}
/// The page for `account`, or None when no broker fills it.
pub fn page(b: &Budget, account: &str) -> Option<Page> {
    let held = investments::find(b, account)?;
    let flows = flows_of(b, &held);
    let periods: Vec<Period> = PERIODS
        .iter()
        .filter_map(|period| {
            let did = performance(&held.values, &flows, period)?;
            let swings = (did.values.len() > 2).then(|| swings(&did));
            Some(Period { period, did, swings })
        })
        .collect();
    let gains = periods.last().map(|all| all.did.gains.clone()).unwrap_or_default();
    let gain = periods.iter().find(|p| p.period == "all").filter(|_| held.values.len() > 1).map(|all| all.did.gain);
    let totals = totals(&held);
    let positive: i64 = totals.by_kind.iter().map(|part| part.positive).sum();
    let share = |value: i64| (positive > 0 && value > 0).then(|| value as f64 / positive as f64);
    let rate = |gain: Option<i64>, cost: Option<i64>| Some(gain? as f64 / cost.filter(|c| *c != 0)?.abs() as f64);
    let name = |p: &investments::Holding| if p.name.is_empty() { p.symbol.clone() } else { p.name.clone() };
    let holdings: Vec<Row> = held
        .positions
        .iter()
        .map(|p| Row {
            key: holding_key(&p.isin, &p.conid, &p.symbol, &p.name, &p.currency),
            cost: p.cost,
            symbol: p.symbol.clone(),
            name: name(p),
            group: class(p).0,
            one: class(p).1,
            instrument: instrument(&p.kind, &p.sub_kind, &p.put_call),
            currency: p.currency.clone(),
            quantity: p.quantity.clone(),
            price: p.price.clone(),
            value: p.value,
            amount: (!p.amount.is_empty()).then(|| in_minor_units(&p.amount, &p.currency)),
            gain: p.gain,
            rate: rate(p.gain, p.cost),
            share: share(p.value),
        })
        .collect();
    let biggest = held.positions.iter().rev().max_by_key(|p| p.value).and_then(|p| Some(Named { name: name(p), rate: share(p.value)? }));
    let mut ranked: Vec<Named> = held.positions.iter().filter_map(|p| Some(Named { name: name(p), rate: rate(p.gain, p.cost)? })).collect();
    ranked.sort_by(|a, b| b.rate.total_cmp(&a.rate));
    let (best, worst) = if ranked.len() > 1 { (ranked.first().cloned(), ranked.last().cloned()) } else { (None, None) };
    let largest = held.positions.iter().map(|p| p.value).chain(held.cash.iter().map(|c| c.value)).chain([held.other, 1]).max().unwrap_or(1);
    let mut monthly = monthly(&held, &flows);
    monthly.drain(..monthly.len().saturating_sub(12));
    let cash = totals.by_kind.iter().find(|part| part.key == "Cash").map_or(0, |part| part.positive);
    let cash_share = (positive > 0).then(|| cash as f64 / positive as f64);
    Some(Page {
        days: held.values.iter().map(|(day, _)| day.clone()).collect(),
        values: held.values.iter().map(|(_, value)| *value).collect(),
        gains,
        periods,
        day_change: day_change(&held, &flows),
        monthly,
        totals,
        holdings,
        cash: held.cash.iter().map(|c| CashRow { currency: c.currency.clone(), amount: in_minor_units(&c.amount, &c.currency), value: c.value, share: share(c.value) }).collect(),
        accrued: held.other,
        largest,
        positive,
        cash_share,
        accrued_share: (positive > 0 && held.other > 0).then(|| held.other as f64 / positive as f64),
        gain,
        biggest,
        best,
        worst,
        earned: earned(&held),
        estimated: held.estimated.iter().map(|day| Day { date: day.clone(), amount: flows.iter().find(|(d, _)| d == day).map_or(0, |(_, amount)| *amount) }).collect(),
        missing: held.missing.clone(),
        account_id: held.account_id,
        source: held.source,
        source_account: held.source_account,
        as_of: held.as_of,
        currency: held.currency,
        total: held.total,
    })
}

/// How the investments did over a range of months: all of them together, or one account.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Span {
    /// The value at the end of the month before the range, and at the range's end.
    pub start: i64,
    pub end: i64,
    /// Money put in, less money taken out; and what the value changed by beyond it.
    pub put: i64,
    pub gain: i64,
    /// The gain as a share of the money at work (see `dietz`), and the same as a yearly rate
    /// when it is measured over more than a year.
    pub rate: Option<f64>,
    pub yearly: Option<f64>,
    /// The days the return is measured over.
    pub days: i64,
    /// What trades realised in the range: a part of the gain, not beside it. None where no
    /// statement listed the trades of any of its months.
    pub realised: Option<i64>,
}
/// One month of the range: the accounts' balances at its end, as Net worth has them.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlySplit {
    pub start: i64,
    pub put: i64,
    pub gain: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthValue {
    pub rate: Option<f64>,
    pub split: BTreeMap<String, MonthlySplit>,
    pub month: String,
    pub value: i64,
    /// The accounts' market changes in the month, and the rest of what the value moved by.
    pub gain: i64,
    pub put: i64,
    /// What trades realised in the month, where a statement listed them.
    pub realised: Option<i64>,
    /// Each account's balance, from the month it joins.
    pub by_account: BTreeMap<String, i64>,
    /// The value at the end of the month before (`value − gain − put`).
    pub start: i64,
    /// The money put in by the month's end: the value before the range (`total.start`) and every
    /// month's `put` so far, the line the value columns stand on; and the gain so far, the room
    /// between them.
    pub put_in: i64,
    pub cumulative_gain: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Slice {
    pub key: String,
    pub value: i64,
}
/// What an account's balance at a month's end was made of.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    pub funds: bool,
    pub coverage: &'static str,
    pub month: String,
    /// The day the split is from.
    pub as_of: String,
    /// Its holdings by kind (the group names of `kind`), largest first.
    pub by_kind: Vec<Slice>,
    pub cash: i64,
    pub accrued: i64,
    /// The balance beyond those: what it has moved by since the split's day, or all of an
    /// account nothing breaks down.
    pub rest: i64,
    /// Signed transfers after this split's price date through the ledger close, already in rest.
    pub moved: i64,
}
/// One account over the range.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSpan {
    pub account_id: String,
    pub source: String,
    pub source_account: String,
    pub as_of: String,
    /// The first day it was valued: it counts from then, and its value that day as money put in.
    pub joined: String,
    /// As `Span`; the start is 0 for an account that joins inside the range.
    pub start: i64,
    pub end: i64,
    pub put: i64,
    pub gain: i64,
    pub rate: Option<f64>,
    /// What its trades realised in the range, where its statements listed them.
    pub realised: Option<i64>,
    /// How many days of the range were counted as money moved on an estimate.
    pub estimated_days: usize,
    pub missing: Vec<String>,
    /// Valued only when brought in, so a gain shows in the month of the next value.
    pub sparse: bool,
    /// The balance at the end of the month before the range, and at the range's end, split by
    /// what it was in; None where what it held then isn't known.
    pub start_parts: Option<Parts>,
    pub end_parts: Option<Parts>,
    /// Today's cash, currency by currency: the amount in that currency, and its value.
    pub cash: Vec<investments::CashHolding>,
}
/// What the accounts hold today, added up.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub account_id: String,
    pub holding_key: Option<String>,
    pub kind: String,
    pub instrument: String,
    pub currency: String,
    pub source: &'static str,
    pub value: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconciled {
    pub account_id: String,
    pub as_of: String,
    pub statement: i64,
    pub ledger: i64,
    /// Only actual transfers after the statement and through balance_on, signed for this account.
    pub moved: i64,
    /// What the ledger has beyond the statement and those transfers (`ledger − statement − moved`).
    pub difference: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Allocation {
    pub net: i64,
    pub balance: i64,
    /// The accounts' balance less their net at the statements' dates (`balance − net`).
    pub difference: i64,
    pub balance_on: String,
    pub reconcile: Vec<Reconciled>,
    pub latest: String,
    pub positive_total: i64,
    pub margin: i64,
    pub short_value: i64,
    pub value_only: i64,
    pub by_instrument: Vec<Part>,
    pub components: Vec<Component>,
    /// The oldest day any account's prices are from.
    pub as_of: String,
    /// Legacy name for positive_total, before grouping or netting.
    pub total: i64,
    /// How many holdings, once the same one in two accounts is one.
    pub count: usize,
    pub cash: i64,
    pub accrued: i64,
    pub cost: Option<i64>,
    pub unrealised: Option<i64>,
    pub unrealised_rate: Option<f64>,
    pub largest_share: Option<f64>,
    pub top_five_share: Option<f64>,
    /// By kind of holding (the group names of `kind`, "Cash", "Accrued"), by account id and
    /// by currency: each with its share of all positive components, largest `positive` first,
    /// then largest `value`, then by name (`byInstrument` too), as `kinds`.
    pub by_kind: Vec<Part>,
    pub by_account: Vec<Part>,
    pub by_currency: Vec<Part>,
    /// `byKind` as the reports show it: holdings no source said the kind of ("Holdings",
    /// "Other holdings") together as "Other investments", like the Balance sheet; each with its
    /// net (`value`), its parts above zero (`positive`) and their share of `positiveTotal`,
    /// largest `positive` first, then largest `value`, then by name.
    pub kinds: Vec<Part>,
    /// Cash's parts above zero as a share of `positiveTotal`; none when nothing is above zero.
    pub cash_share: Option<f64>,
}
/// A holding across the accounts that have it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionValue {
    pub account_id: String,
    pub value: i64,
    pub amount: Option<String>,
    pub currency: String,
    pub cost: Option<i64>,
    pub gain: Option<i64>,
    pub as_of: String,
    /// What this account holds of it, as `Merged` has them for all: its gain as a share of what
    /// it cost (none without a cost or a gain, or at a cost of 0), and its value as a share of
    /// `Allocation::total` (0 at or below zero).
    pub rate: Option<f64>,
    pub share: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Merged {
    pub by_account: Vec<PositionValue>,
    /// Its ISIN, else the broker's id for it, else its symbol and currency.
    pub key: String,
    pub symbol: String,
    pub name: String,
    pub group: &'static str,
    pub one: &'static str,
    /// What it is, more finely (`instrument`).
    pub instrument: &'static str,
    pub currency: String,
    pub value: i64,
    /// What it is worth in `currency`, added up across the accounts as decimals; None unless
    /// every account holding it gave one in that currency.
    pub amount: Option<String>,
    pub cost: Option<i64>,
    pub gain: Option<i64>,
    /// Its gain as a share of what it cost, and its value as a share of `Allocation::total`.
    pub rate: Option<f64>,
    pub share: f64,
    pub accounts: Vec<String>,
}
/// Commissions on an account's trades, over the period its statement gave them for.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paid {
    pub account_id: String,
    pub from: String,
    pub to: String,
    pub amount: i64,
}
/// What one account earned and was charged over the range.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountIncome {
    pub income_reported: bool,
    pub untied: i64,
    pub months: Vec<EarnedMonth>,
    pub account_id: String,
    pub dividends: i64,
    pub interest: i64,
    pub tax: i64,
    pub fees: i64,
    pub other: i64,
    /// Commissions on its trades in the range (negative): the months' own where its
    /// statements listed the trades, else its statement's one figure when that statement's
    /// period meets the range, else None.
    pub commissions: Option<i64>,
    /// Dividends and interest; tax, fees and the commissions its months list (a statement's
    /// one figure, over its own period, is left out, as in `Income::costs`); and all of it with
    /// `other`.
    pub earned: i64,
    pub costs: i64,
    pub net: i64,
}
/// What the accounts earned and were charged in a month.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EarnedMonth {
    pub month: String,
    pub dividends: i64,
    pub interest: i64,
    pub tax: i64,
    pub fees: i64,
    pub other: i64,
    /// Commissions on the month's trades (negative), where a statement listed them.
    pub commissions: Option<i64>,
    /// Dividends and interest; tax, fees and the month's commissions; and all of it with `other`.
    pub earned: i64,
    pub costs: i64,
    pub net: i64,
}
impl EarnedMonth {
    fn finish(&mut self) {
        self.earned = self.dividends + self.interest;
        self.costs = self.tax + self.fees + self.commissions.unwrap_or(0);
        self.net = self.earned + self.costs + self.other;
    }
}
/// A holding's dividends in one month of the range, across the accounts that had it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingMonth {
    pub month: String,
    pub dividends: i64,
    pub tax: i64,
    /// The month's dividends over what the holding is worth today; none where it isn't held now.
    #[serde(rename = "yield")]
    pub yielded: Option<f64>,
}
/// What one holding paid over the range, across the accounts that had it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Payout {
    pub account_id: String,
    pub month: String,
    pub dividends: i64,
    pub tax: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HoldingEarned {
    pub payments: Vec<Payout>,
    /// As `holding_key` names it, so it is the holding's key among `Portfolio::holdings`.
    pub key: String,
    pub symbol: String,
    pub name: String,
    pub dividends: i64,
    pub tax: i64,
    /// What it is worth today where it is still held, and the dividends as a share of that.
    pub value: Option<i64>,
    #[serde(rename = "yield")]
    pub yielded: Option<f64>,
    /// Its payments added up month by month, in month order, each with its yield.
    #[serde(rename = "byMonth")]
    pub by_month: Vec<HoldingMonth>,
}
/// What the accounts earned and were charged over the range.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Income {
    pub untied: i64,
    /// Every month of the range.
    pub months: Vec<EarnedMonth>,
    /// Dividends by holding, largest first, from the accounts whose statements name them.
    pub by_holding: Vec<HoldingEarned>,
    /// The same by account: one row for each of `reporting`, in its order.
    pub by_account: Vec<AccountIncome>,
    pub dividends: i64,
    pub interest: i64,
    pub tax: i64,
    pub fees: i64,
    pub other: i64,
    /// Dividends and interest over the average month-end value of the accounts that report them.
    #[serde(rename = "yield")]
    pub yielded: Option<f64>,
    /// Each statement's commissions as one figure, for the accounts whose trades aren't
    /// known by month.
    pub commissions: Vec<Paid>,
    /// The accounts whose source reports income and costs, and the ones it doesn't.
    pub reporting: Vec<String>,
    pub silent: Vec<String>,
    /// Dividends and interest.
    pub earned: i64,
    /// The commissions the months list (a statement's trades known month by month); none where
    /// no month lists any.
    pub commissions_by_month: Option<i64>,
    /// Tax, fees and `commissionsByMonth`. A statement's one figure (`commissions`) is left out:
    /// its period is the statement's, which can start or end outside the range, so it is shown
    /// beside the totals with its own dates rather than added to them.
    pub costs: i64,
    /// `earned + costs + other`; the months' and accounts' `net` add up to it.
    pub net: i64,
}
/// The investment accounts together, for Reports.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Portfolio {
    pub from: String,
    pub to: String,
    pub total: Span,
    pub months: Vec<MonthValue>,
    /// The accounts with holdings, in the budget's order.
    pub accounts: Vec<AccountSpan>,
    pub allocation: Allocation,
    /// Today's holdings, largest first.
    pub holdings: Vec<Merged>,
    pub income: Income,
    /// Open investment and retirement accounts that nothing fills.
    pub unfilled: Vec<String>,
    /// Ledger-backed term accounts are independent of broker pricing, performance and yield.
    #[serde(rename = "termDeposits", skip_serializing_if = "Option::is_none")]
    pub term_deposits: Option<serde_json::Value>,
}

/// An account's balance at a month's end by what it was in: the snapshot kept for that month,
/// or what it holds now for a month from its prices' on with no snapshot after it. None for a
/// month whose holdings weren't kept.
fn made_of(held: &Holdings, month: &str, balance: i64) -> Option<Parts> {
    let split = |funds: bool, as_of: &str, kinds: Vec<(String, i64)>, cash: i64, accrued: i64| {
        let known = kinds.iter().map(|(_, value)| value).sum::<i64>() + cash + accrued;
        let mut by_kind: Vec<Slice> = kinds.into_iter().filter(|(_, value)| *value != 0).map(|(key, value)| Slice { key, value }).collect();
        by_kind.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.key.cmp(&b.key)));
        let coverage = if by_kind.is_empty() && cash == 0 && accrued == 0 { "balanceOnly" }
            else if known != balance { "difference" } else { "priced" };
        Parts { funds, coverage, month: month.to_string(), as_of: as_of.to_string(), by_kind, cash, accrued, rest: balance - known, moved: 0 }
    };
    if let Some(kept) = held.snapshots.iter().find(|s| s.month == month && (s.as_of != held.as_of || s.total != held.total || s.funds)) {
        return Some(split(kept.funds, &kept.as_of, kept.by_kind.iter().map(|(key, value)| (key.clone(), *value)).collect(), kept.cash, kept.other));
    }
    let newest = held.snapshots.iter().map(|s| s.month.as_str()).max().unwrap_or("");
    let priced = held.as_of.get(..7).unwrap_or(&held.as_of);
    (month >= newest && month >= priced).then(|| split(true, &held.as_of, kinds(&held.positions), held.cash.iter().map(|c| c.value).sum(), held.other))
}

/// What an account owed its broker at a month's end: its cash there when that is below zero, a
/// margin loan. It is a debt beside what the account holds, not less of an asset. From the same
/// record as `made_of`, so 0 for a month whose holdings weren't kept.
pub fn margin(held: &Holdings, month: &str) -> i64 {
    made_of(held, month, 0).map_or(0, |parts| (-parts.cash).max(0))
}

/// Whether an account held a kind of holding below zero at a month's end (a short position),
/// from the same record as `made_of`. Such an account stays among what is owned even when its
/// balance is below zero: what it is short is part of its holdings, not a debt.
pub fn short(held: &Holdings, month: &str) -> bool {
    made_of(held, month, 0).is_some_and(|parts| parts.by_kind.iter().any(|kind| kind.value < 0))
}

/// An amount in the budget's currency (`value`, in hundredths) in the account's own currency,
/// at the rate the account's figures were turned into the budget's with, to that currency's
/// minor units. None when the account has no rate that reads.
fn accrued_in(held: &Holdings, value: i64) -> Option<String> {
    use crate::flex::Dec;
    let rate = Dec::parse(&held.rate).filter(|rate| !rate.is_zero() && !rate.is_negative())?;
    let own = Dec::parse(&plain(value))?.over(rate)?;
    Some(in_minor_units(&own.text(), &held.currency))
}

/// The investment accounts a report's filter includes, over its months.
/// - Each month's value is the accounts' balances at its end and its gain their market
///   changes, so the figures are the ones Net worth has.
/// - An account counts from the first day it was valued, with its value that day as money
///   put in: starting to track an account that already existed is never a gain.
/// - What they hold, and the holdings themselves, are today's whatever the range.
pub fn portfolio(b: &Budget, f: &reports::Filter) -> Result<Portfolio, String> {
    portfolio_on(b, f, None)
}

/// Allocation follows the reader's day independently of the Performance range.
pub fn portfolio_on(b: &Budget, f: &reports::Filter, today: Option<&str>) -> Result<Portfolio, String> {
    let on = match today {
        Some(day) => date(day).ok_or("Invalid allocation date")?,
        None => chrono::Local::now().date_naive(),
    }.to_string();
    crate::domain::validate(b)?;
    let months = reports::months_in(f)?;
    let (first, last) = (months[0].as_str(), months[months.len() - 1].as_str());
    let all = investments::read(b);
    let wanted = |id: &str| f.account_ids.is_empty() || f.account_ids.iter().any(|a| a == id);
    let held: Vec<&Holdings> =
        b.accounts.iter().filter(|a| wanted(&a.id)).filter_map(|a| all.iter().find(|h| h.account_id == a.id && !h.values.is_empty())).collect();
    // The range runs from the last day of the month before it to its own last day.
    let before = date(&format!("{first}-01")).and_then(|d| d.pred_opt()).map(|d| d.to_string()).unwrap_or_default();
    let through = date(&format!("{last}-01")).and_then(|d| d.checked_add_months(Months::new(1))).and_then(|d| d.pred_opt()).map(|d| d.to_string()).unwrap_or_default();
    let (before, through) = (before.as_str(), through.as_str());

    // From the ledger: each account's balance going into the range, then what each month
    // moved it by and how much of that was the market's.
    let place: HashMap<&str, usize> = held.iter().enumerate().map(|(i, h)| (h.account_id.as_str(), i)).collect();
    let slot: HashMap<&str, usize> = months.iter().enumerate().map(|(i, m)| (m.as_str(), i)).collect();
    let mut balance: Vec<i64> = held.iter().map(|h| b.accounts.iter().find(|a| a.id == h.account_id).map_or(0, |a| a.opening_balance)).collect();
    let mut reconcile: Vec<_> = held.iter().zip(&balance).map(|(h, &ledger)| Reconciled {
        account_id: h.account_id.clone(), as_of: h.as_of.clone(), statement: h.total, ledger, moved: 0, difference: 0,
    }).collect();
    let mut moved = vec![vec![0_i64; held.len()]; months.len()];
    let mut market = moved.clone();
    let mut transfers = vec![Vec::new(); held.len()];
    for t in ledger::transactions(b) {
        let month = t.date.get(..7).unwrap_or("");

        let at = slot.get(month).copied();
        for (account, amount) in [(Some(t.account_id.as_str()), t.amount), (t.transfer_account_id.as_deref(), -t.amount)] {
            let Some(i) = account.and_then(|id| place.get(id)).copied() else { continue };
            let transferred = t.transfer_account_id.is_some() && !investments::generated(&t);
            if transferred && t.date.as_str() <= through {
                transfers[i].push((t.date.clone(), amount));
            }
            if t.date <= on {
                let row = &mut reconcile[i];
                row.ledger += amount;
                if t.date > row.as_of && transferred {
                    row.moved += amount;
                }
            }
            if month > last { continue; }
            match at {
                Some(m) => moved[m][i] += amount,
                None => balance[i] += amount,
            }
        }
        if let (Some(m), Some(i)) = (at, place.get(t.account_id.as_str()).copied()) {
            if investments::market_change(&t) {
                market[m][i] += t.amount;
            }
        }
    }

    // Reconcile the two historical closes independently of today's allocation.
    let split_at = |i: usize, close: &str, balance| {
        let mut parts = made_of(held[i], close.get(..7)?, balance)?;
        parts.moved = transfers[i].iter()
            .filter(|(day, _)| day > &parts.as_of && day.as_str() <= close)
            .map(|(_, amount)| *amount).sum();
        Some(parts)
    };

    // What trades realised and cost, in the months a statement listed them for.
    let mut realised_in: Vec<Option<i64>> = vec![None; months.len()];
    let mut commissions_in = realised_in.clone();
    let mut realised_by: Vec<Option<i64>> = vec![None; held.len()];
    for (i, h) in held.iter().enumerate() {
        for row in &h.trades {
            let Some(m) = slot.get(row.month.as_str()).copied() else { continue };
            realised_in[m] = Some(realised_in[m].unwrap_or(0) + row.realised);
            commissions_in[m] = Some(commissions_in[m].unwrap_or(0) + row.commissions);
            realised_by[i] = Some(realised_by[i].unwrap_or(0) + row.realised);
        }
    }
    let joined: Vec<&str> = held.iter().map(|h| h.values[0].0.as_str()).collect();
    let mut running = balance.clone();
    let mut gains = vec![0_i64; held.len()];
    let start: i64 = (0..held.len()).filter(|i| joined[*i] <= before).map(|i| balance[i]).sum();
    let mut last_value = start;
    let mut by_month = vec![];
    for (m, month) in months.iter().enumerate() {
        let mut row = MonthValue { rate: None, split: BTreeMap::new(), month: month.clone(), value: 0, gain: 0, put: 0, realised: realised_in[m], by_account: BTreeMap::new(),
            start: last_value, put_in: 0, cumulative_gain: 0 };
        for (i, h) in held.iter().enumerate() {
            let opening = if joined[i].get(..7).is_some_and(|d| d < month.as_str()) { running[i] } else { 0 };
            running[i] += moved[m][i];
            if joined[i].get(..7).is_none_or(|began| began > month.as_str()) {
                continue;
            }
            row.value += running[i];
            row.gain += market[m][i];
            gains[i] += market[m][i];
            row.split.insert(h.account_id.clone(), MonthlySplit { start: opening, put: running[i] - opening - market[m][i], gain: market[m][i] });
            row.by_account.insert(h.account_id.clone(), running[i]);
        }
        row.put = row.value - last_value - row.gain;
        last_value = row.value;
        by_month.push(row);
    }

    // Each account, and the money that went into all of them, for the return.
    let mut accounts = vec![];
    let mut put_in: Vec<(String, i64)> = vec![];
    let (mut began, mut ended): (Option<&str>, Option<&str>) = (None, None);
    for (i, h) in held.iter().enumerate() {
        // Tracked before the range, and by its end.
        let (earlier, tracked) = (joined[i] <= before, joined[i] <= through);
        let on_or_before = |day: &str| h.values.iter().rev().find(|(d, _)| d.as_str() <= day).map(|(d, _)| d.as_str());
        // Measured from its last valued day before the range, or the day it joined, to its last in the range.
        let since = if earlier { on_or_before(before).unwrap_or(joined[i]) } else { joined[i] };
        let until = on_or_before(through);
        let flows: Vec<(String, i64)> = if tracked { flows_of(b, h).into_iter().filter(|(day, _)| day.as_str() > since && day.as_str() <= through).collect() } else { vec![] };
        let (start, end, gain) = (if earlier { balance[i] } else { 0 }, if tracked { running[i] } else { 0 }, gains[i]);
        let opened = if earlier { start } else { h.values[0].1 };
        let rate = until.and_then(|until| dietz(opened, gain, flows.iter().map(|(day, amount)| (day.as_str(), *amount)), since, until));
        if tracked {
            if !earlier {
                put_in.push((joined[i].to_string(), h.values[0].1));
            }
            let from = if earlier { before } else { joined[i] };
            began = Some(began.map_or(from, |day| day.min(from)));
            ended = ended.max(until);
        }
        accounts.push(AccountSpan {
            account_id: h.account_id.clone(),
            source: h.source.clone(),
            source_account: h.source_account.clone(),
            as_of: h.as_of.clone(),
            joined: joined[i].to_string(),
            start,
            end,
            put: end - start - gain,
            gain,
            rate,
            realised: realised_by[i],
            estimated_days: h.estimated.iter().filter(|day| day.as_str() > since && day.as_str() <= through).count(),
            missing: h.missing.clone(),
            sparse: h.source != "ibkr",
            start_parts: if earlier { split_at(i, before, balance[i]) } else { None },
            end_parts: if tracked { split_at(i, through, running[i]) } else { None },
            cash: h.cash.iter().map(|c| investments::CashHolding { amount: in_minor_units(&c.amount, &c.currency), ..c.clone() }).collect(),
        });
        put_in.extend(flows);
    }
    let (end, gain): (i64, i64) = (accounts.iter().map(|a| a.end).sum(), gains.iter().sum());
    let rate = began.zip(ended).and_then(|(from, to)| dietz(start, gain, put_in.iter().map(|(day, amount)| (day.as_str(), *amount)), from, to));
    // Reuse the dated flows and the last actual valuation available at each
    // cutoff. A month with no prices must not silently lengthen the period.
    let (mut cumulative, mut put_so_far) = (0, start);
    for row in &mut by_month {
        cumulative += row.gain;
        put_so_far += row.put;
        (row.put_in, row.cumulative_gain) = (put_so_far, cumulative);
        let through_month = |d: &str| d.get(..7).is_some_and(|m| m <= row.month.as_str());
        let last_price = held.iter().filter_map(|h| {
            let count = h.values.partition_point(|(day, _)| through_month(day));
            Some(h.values.get(count.checked_sub(1)?)?.0.as_str())
        }).max();
        row.rate = began.zip(last_price).and_then(|(from, to)| dietz(start, cumulative,
            put_in.iter().filter(|(day, _)| through_month(day)).map(|(day, a)| (day.as_str(), *a)), from, to));
    }
    // A yearly rate is over the days the return is measured on.
    let measured: Vec<(&str, i64)> = put_in.iter().map(|(day, amount)| (day.as_str(), *amount)).collect();
    let length = began.zip(ended).map_or(0, |(from, to)| (days(to) - days(at_work_from(start, &measured, from))).max(0));
    let total = Span {
        start,
        end,
        put: end - start - gain,
        gain,
        rate,
        yearly: rate.filter(|rate| length > 366 && *rate > -1.0).map(|rate| (1.0 + rate).powf(365.0 / length as f64) - 1.0),
        days: length,
        realised: realised_by.iter().flatten().copied().reduce(|sum, realised| sum + realised),
    };

    // Current statement components, independent of the Performance range.
    let (mut cash, mut accrued) = (0, 0);
    let (mut cost, mut unrealised): (Option<i64>, Option<i64>) = (None, None);
    let mut merged: Vec<Merged> = vec![];
    let mut components = vec![];
    let mut margin = 0;
    // Keep persisted payer keys compatible, but never join an ISIN, a contract
    // and a currency-qualified ticker that happen to have identical text.
    let identity = |p: &Holding| if !p.isin.is_empty() { "isin" } else if !p.conid.is_empty() { "contract" } else { "symbol" };
    let mut sources = HashMap::new();
    for p in held.iter().flat_map(|h| &h.positions) {
        let key = holding_key(&p.isin, &p.conid, &p.symbol, &p.name, &p.currency);
        let source = sources.entry(key).or_insert(identity(p));
        if *source != identity(p) { *source = "mixed"; }
    }
    // What each currency's part is in that currency, while every piece of it is known: a
    // holding's or cash's own amount, or, in the budget's currency, its value.
    let mut in_currency: Vec<(String, Option<String>)> = vec![];
    let mut add_in = |currency: &str, written: &str, value: i64| {
        let own = if !written.is_empty() { Some(written.to_string()) } else { (currency == b.currency).then(|| plain(value)) };
        match in_currency.iter_mut().find(|(key, _)| key == currency) {
            Some((_, sum)) => *sum = sum.as_deref().zip(own.as_deref()).and_then(|(a, b)| crate::flex::add_plain(a, b)),
            None => in_currency.push((currency.to_string(), own)),
        }
    };
    let position_key = |p: &Holding| {
        let key = holding_key(&p.isin, &p.conid, &p.symbol, &p.name, &p.currency);
        if sources[&key] == "mixed" { format!("{}:{key}", identity(p)) } else { key }
    };
    for h in &held {
        let account_cash: i64 = h.cash.iter().map(|c| c.value).sum();
        margin += (-account_cash).max(0);
        cash += account_cash;
        accrued += h.other;
        let pieces = components_of(h, position_key);
        for c in &pieces {
            match c.source {
                "accrued" => add_in(&c.currency, &accrued_in(h, c.value).unwrap_or_default(), c.value),
                "difference" | "balanceOnly" => add_in(&c.currency, "", c.value),
                _ => {}
            }
        }
        components.extend(pieces);
        for c in &h.cash {
            add_in(&c.currency, &c.amount, c.value);
        }
        if let Some((paid, gained)) = priced_totals(h) {
            cost = Some(cost.unwrap_or(0) + paid);
            unrealised = Some(unrealised.unwrap_or(0) + gained);
        }
        for p in &h.positions {
            add_in(&p.currency, &p.amount, p.value);
            let key = position_key(p);
            let position = PositionValue {
                account_id: h.account_id.clone(), value: p.value, currency: p.currency.clone(),
                amount: (!p.amount.is_empty()).then(|| p.amount.clone()), cost: p.cost, gain: p.gain, as_of: h.as_of.clone(),
                rate: None, share: 0.0,
            };
            let both = |a: Option<i64>, b: Option<i64>| Some(a? + b?);
            let amount = position.amount.clone();
            match merged.iter_mut().find(|row| row.key == key) {
                Some(row) => {
                    // Added up only while every account's is known and in the same currency.
                    row.amount = row.amount.as_deref().zip(amount.as_deref()).filter(|_| row.currency == p.currency).and_then(|(a, b)| crate::flex::add_plain(a, b));
                    if let Some(own) = row.by_account.iter_mut().find(|a| a.account_id == h.account_id) {
                        own.value += p.value;
                        own.cost = both(own.cost, p.cost);
                        own.gain = both(own.gain, p.gain);
                        own.amount = own.amount.as_deref().zip(amount.as_deref()).filter(|_| own.currency == p.currency)
                            .and_then(|(a, b)| crate::flex::add_plain(a, b));
                    } else {
                        row.accounts.push(h.account_id.clone());
                        row.by_account.push(position);
                    }
                    row.value += p.value;
                    row.cost = both(row.cost, p.cost);
                    row.gain = both(row.gain, p.gain);
                }
                None => merged.push(Merged {
                    by_account: vec![position],
                    key,
                    symbol: p.symbol.clone(),
                    name: if p.name.is_empty() { p.symbol.clone() } else { p.name.clone() },
                    group: class(p).0,
                    one: class(p).1,
                    instrument: instrument(&p.kind, &p.sub_kind, &p.put_call),
                    currency: p.currency.clone(),
                    value: p.value,
                    amount,
                    cost: p.cost,
                    gain: p.gain,
                    rate: None,
                    share: 0.0,
                    accounts: vec![h.account_id.clone()],
                }),
            }
        }
    }
    let whole: i64 = components.iter().map(|c| c.value.max(0)).sum();
    let share = |value: i64| if whole > 0 && value > 0 { value as f64 / whole as f64 } else { 0.0 };
    let mut weights = HashMap::new();
    for c in &components {
        if let Some(key) = c.holding_key.as_deref() {
            *weights.entry(key).or_insert(0) += c.value.max(0);
        }
    }
    for row in &mut merged {
        if row.cost.is_none() { row.gain = None; }
        row.rate = row.gain.zip(row.cost.filter(|cost| *cost != 0)).map(|(gain, cost)| gain as f64 / cost.abs() as f64);
        row.share = share(weights[row.key.as_str()]);
        for own in &mut row.by_account {
            if own.cost.is_none() { own.gain = None; }
            own.amount = own.amount.as_deref().map(|amount| in_minor_units(amount, &own.currency));
            own.rate = own.gain.zip(own.cost.filter(|cost| *cost != 0)).map(|(gain, cost)| gain as f64 / cost.abs() as f64);
            own.share = share(own.value);
        }
        row.amount = row.amount.as_deref().map(|amount| in_minor_units(amount, &row.currency));
    }
    merged.sort_by(|a, b| b.share.total_cmp(&a.share).then_with(|| b.value.cmp(&a.value)).then_with(|| a.key.cmp(&b.key)));
    for r in &mut reconcile {
        r.difference = r.ledger - r.statement - r.moved;
    }
    let net: i64 = components.iter().map(|c| c.value).sum();
    let by_kind = parts(&components, |c| &c.kind, false);
    // Each type with its share of its own kind, as "60% of Funds" reads it.
    let by_instrument = parts(&components, |c| &c.instrument, true)
        .into_iter()
        .map(|part| {
            let parent = part.parent.as_deref().filter(|parent| *parent != part.key).and_then(|parent| by_kind.iter().find(|kind| kind.key == parent));
            let parent_share = parent.filter(|kind| kind.share > 0.0 && part.share > 0.0).map(|kind| part.share / kind.share);
            Part { parent_share, ..part }
        })
        .collect();
    let allocation = Allocation {
        as_of: held.iter().map(|h| h.as_of.as_str()).min().unwrap_or("").to_string(),
        latest: held.iter().map(|h| h.as_of.as_str()).max().unwrap_or("").to_owned(),
        total: whole,
        net,
        balance: reconcile.iter().map(|a| a.ledger).sum(),
        difference: reconcile.iter().map(|a| a.ledger).sum::<i64>() - net,
        balance_on: on,
        reconcile,
        positive_total: whole,
        margin,
        short_value: components.iter().filter(|c| c.source == "position").map(|c| (-c.value).max(0)).sum(),
        value_only: components.iter().filter(|c| c.source == "balanceOnly").map(|c| c.value).sum(),
        by_instrument,
        count: merged.len(),
        cash,
        accrued,
        cost,
        unrealised,
        unrealised_rate: unrealised.zip(cost.filter(|cost| *cost > 0)).map(|(gained, paid)| gained as f64 / paid as f64),
        largest_share: merged.first().filter(|_| whole > 0).map(|row| row.share),
        top_five_share: (!merged.is_empty() && whole > 0).then(|| merged.iter().take(5).map(|row| row.share).sum()),
        by_kind,
        kinds: shown_kinds(&components, whole),
        cash_share: (whole > 0).then(|| components.iter().filter(|c| c.kind == "Cash").map(|c| c.value.max(0)).sum::<i64>() as f64 / whole as f64),
        by_account: parts(&components, |c| &c.account_id, false),
        by_currency: parts(&components, |c| &c.currency, false)
            .into_iter()
            .map(|part| Part { amount: Some(in_currency.iter().find(|(key, _)| *key == part.key).and_then(|(_, sum)| sum.as_deref().map(|sum| in_minor_units(sum, &part.key)))), ..part })
            .collect(),
        components,
    };

    // What they earned and were charged in the range's months.
    let mut earned: Vec<EarnedMonth> = months.iter().zip(&commissions_in).map(|(month, commissions)| EarnedMonth { month: month.clone(), commissions: *commissions, ..EarnedMonth::default() }).collect();
    // A statement's commissions as one figure, for an account whose trades aren't known by
    // month, when the statement's period meets the range.
    let one_figure = |h: &Holdings| h.commissions.clone().filter(|paid| h.trades.is_empty() && paid.from.as_str() <= through && paid.to.as_str() > before);
    let mut by_account: Vec<AccountIncome> = vec![];
    for h in &held {
        let by_month = h.trades.iter().filter(|row| slot.contains_key(row.month.as_str())).map(|row| row.commissions).reduce(|sum, paid| sum + paid);
        let commissions = by_month.or_else(|| one_figure(h).map(|paid| paid.amount));
        if h.income.is_empty() && commissions.is_none() { continue; }
        let mut own = AccountIncome { income_reported: !h.income.is_empty(), account_id: h.account_id.clone(), commissions, ..AccountIncome::default() };
        for row in &h.income {
            let Some(sum) = slot.get(row.month.as_str()).map(|m| &mut earned[*m]) else { continue };
            sum.dividends += row.dividends;
            sum.interest += row.interest;
            sum.tax += row.tax;
            sum.fees += row.fees;
            sum.other += row.other;
            own.dividends += row.dividends;
            own.interest += row.interest;
            own.tax += row.tax;
            own.fees += row.fees;
            own.other += row.other;
        }
        for month in &months {
            let income = h.income.iter().find(|r| r.month == *month);
            let commissions = h.trades.iter().find(|r| r.month == *month).map(|r| r.commissions);
            if income.is_none() && commissions.is_none() { continue; }
            let r = income.cloned().unwrap_or_default();
            own.months.push(EarnedMonth { month: month.clone(), commissions, dividends: r.dividends, tax: r.tax, interest: r.interest, fees: r.fees, other: r.other, ..EarnedMonth::default() });
        }
        if own.income_reported {
            own.untied = own.dividends - h.income_by.iter().filter(|r| slot.contains_key(r.month.as_str())).map(|r| r.dividends).sum::<i64>();
        }
        by_account.push(own);
    }
    // By holding, with what each is worth today where it is still among the holdings.
    let mut by_holding: Vec<HoldingEarned> = vec![];
    for (h, row) in held.iter().filter(|h| !h.income.is_empty()).flat_map(|h| h.income_by.iter().map(move |r| (h,r))).filter(|(_, row)| slot.contains_key(row.month.as_str())) {
        let payment = Payout { account_id: h.account_id.clone(), month: row.month.clone(), dividends: row.dividends, tax: row.tax };
        match by_holding.iter_mut().find(|sum| sum.key == row.key) {
            Some(sum) => {
                sum.payments.push(payment);
                sum.dividends += row.dividends;
                sum.tax += row.tax;
            }
            None => {
                let value = merged.iter().find(|h| h.key == row.key).map(|h| h.value);
                by_holding.push(HoldingEarned { payments: vec![payment], key: row.key.clone(), symbol: row.symbol.clone(), name: row.name.clone(), dividends: row.dividends, tax: row.tax, value, yielded: None, by_month: vec![] });
            }
        }
    }
    for sum in &mut by_holding {
        let of_value = |dividends: i64| sum.value.filter(|value| *value > 0).map(|value| dividends as f64 / value as f64);
        sum.yielded = of_value(sum.dividends);
        let mut by_month: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
        for p in &sum.payments {
            let month = by_month.entry(p.month.as_str()).or_default();
            month.0 += p.dividends;
            month.1 += p.tax;
        }
        sum.by_month = by_month.into_iter().map(|(month, (dividends, tax))| HoldingMonth { month: month.to_string(), dividends, tax, yielded: of_value(dividends) }).collect();
    }
    by_holding.sort_by(|a, b| b.dividends.cmp(&a.dividends).then_with(|| a.key.cmp(&b.key)));
    for month in earned.iter_mut().chain(by_account.iter_mut().flat_map(|a| a.months.iter_mut())) {
        month.finish();
    }
    for a in &mut by_account {
        // The commissions its months list; a statement's one figure isn't the range's.
        let listed = a.months.iter().filter_map(|m| m.commissions).sum::<i64>();
        a.earned = a.dividends + a.interest;
        a.costs = a.tax + a.fees + listed;
        a.net = a.earned + a.costs + a.other;
    }
    let sum = |of: fn(&EarnedMonth) -> i64| earned.iter().map(of).sum::<i64>();
    let (dividends, interest) = (sum(|m| m.dividends), sum(|m| m.interest));
    let reports_income = |h: &Holdings| !h.income.is_empty();
    // The average over the months any of the accounts that report income was in.
    let valued: Vec<i64> = by_month
        .iter()
        .filter_map(|row| {
            let values: Vec<i64> = held.iter().filter(|h| reports_income(h)).filter_map(|h| row.by_account.get(&h.account_id).copied()).collect();
            (!values.is_empty()).then(|| values.iter().sum())
        })
        .collect();
    let average = if valued.is_empty() { 0.0 } else { valued.iter().sum::<i64>() as f64 / valued.len() as f64 };
    let ids = |keep: bool| held.iter().filter(|h| reports_income(h) == keep && (keep || !by_account.iter().any(|a| a.account_id == h.account_id))).map(|h| h.account_id.clone()).collect::<Vec<_>>();
    let commissions_by_month = earned.iter().filter_map(|m| m.commissions).reduce(|sum, paid| sum + paid);
    let income = Income {
        untied: by_account.iter().map(|a| a.untied).sum(),
        dividends,
        interest,
        tax: sum(|m| m.tax),
        fees: sum(|m| m.fees),
        other: sum(|m| m.other),
        earned: dividends + interest,
        commissions_by_month,
        costs: sum(|m| m.tax) + sum(|m| m.fees) + commissions_by_month.unwrap_or(0),
        net: sum(|m| m.net),
        yielded: (average > 0.0).then(|| (dividends + interest) as f64 / average),
        commissions: held.iter().filter_map(|h| one_figure(h).map(|paid| Paid { account_id: h.account_id.clone(), from: paid.from, to: paid.to, amount: paid.amount })).collect(),
        reporting: ids(true),
        silent: ids(false),
        months: earned,
        by_account,
        by_holding,
    };
    let unfilled = b
        .accounts
        .iter()
        .filter(|a| !a.archived && a.kind == AccountKind::Tracking && !all.iter().any(|h| h.account_id == a.id))
        .filter(|a| a.extra.get("accountType").and_then(|v| v.as_str()).is_some_and(|kind| kind == "investment" || kind == "retirement"))
        .map(|a| a.id.clone())
        .collect();
    let term_deposits = if b.accounts.iter().any(|a| crate::deposits::is_account(a) && wanted(&a.id)) {
        let mut data = crate::deposits::report(b, &serde_json::json!({"from":f.from,"to":f.to,"accountIds":f.account_ids,"today":allocation.balance_on}))?;
        data["combined"] = serde_json::json!({
            "brokerBalance": allocation.balance, "balance": allocation.balance + data["totals"]["balance"].as_i64().unwrap_or(0),
            "brokerNetIncome": income.net, "netIncome": income.net + data["totals"]["gain"].as_i64().unwrap_or(0),
            "unreportedBrokerIncome":income.silent.len(), "brokerAccounts":accounts.len(),
        });
        Some(data)
    } else { None };
    Ok(Portfolio { term_deposits, from: f.from.clone(), to: f.to.clone(), total, months: by_month, accounts, allocation, holdings: merged, income, unfilled })
}

/// The investments report as a CSV file: its months with each account's value, then today's
/// holdings, then what the accounts earned and were charged by month, by account and by holding.
pub fn csv(b: &Budget, report: &Portfolio) -> Result<String, String> {
    // Blocks with different columns in one file, as the reports' own.
    let mut w = csv::WriterBuilder::new().flexible(true).from_writer(vec![]);
    let name = |id: &String| b.accounts.iter().find(|a| a.id == *id).map_or(id.clone(), |a| a.name.clone());
    // Columns for what trades realised and cost only where some statement listed its trades.
    let (realised, commissions) = (report.total.realised.is_some(), report.income.months.iter().any(|m| m.commissions.is_some()));
    let known = |amount: Option<i64>| amount.map(plain).unwrap_or_default();
    let mut header: Vec<String> = ["Month", "Value", "Net contributions", "Gain"].map(String::from).to_vec();
    header.extend(realised.then(|| "Realized gain".to_string()));
    header.extend(report.accounts.iter().map(|a| name(&a.account_id)));
    w.write_record(&header).map_err(|e| e.to_string())?;
    for m in &report.months {
        let mut row = vec![m.month.clone(), plain(m.value), plain(m.put), plain(m.gain)];
        row.extend(realised.then(|| known(m.realised)));
        // Empty until the account joins.
        row.extend(report.accounts.iter().map(|a| m.by_account.get(&a.account_id).map(|value| plain(*value)).unwrap_or_default()));
        w.write_record(&row).map_err(|e| e.to_string())?;
    }
    if !report.holdings.is_empty() {
        w.write_record([""; 4]).map_err(|e| e.to_string())?;
        w.write_record(["Holding", "Symbol", "Asset class", "Currency", "Value", "Cost", "Unrealized gain", "Weight", "Accounts"]).map_err(|e| e.to_string())?;
        for h in &report.holdings {
            w.write_record([
                h.name.clone(),
                h.symbol.clone(),
                h.group.to_string(),
                h.currency.clone(),
                plain(h.value),
                h.cost.map(plain).unwrap_or_default(),
                h.gain.map(plain).unwrap_or_default(),
                format!("{:.1}%", h.share * 100.0),
                h.accounts.iter().map(name).collect::<Vec<_>>().join(", "),
            ])
            .map_err(|e| e.to_string())?;
        }
    }
    if !report.income.by_account.is_empty() {
        w.write_record([""; 4]).map_err(|e| e.to_string())?;
        let mut header = vec!["Month", "Dividends", "Interest", "Tax", "Fees", "Other"];
        header.extend(commissions.then_some("Commissions"));
        w.write_record(&header).map_err(|e| e.to_string())?;
        for m in &report.income.months {
            let mut row = vec![m.month.clone(), plain(m.dividends), plain(m.interest), plain(m.tax), plain(m.fees), plain(m.other)];
            row.extend(commissions.then(|| known(m.commissions)));
            w.write_record(&row).map_err(|e| e.to_string())?;
        }
        w.write_record([""; 4]).map_err(|e| e.to_string())?;
        // Each account's commissions where any is known, by month or as its statement's one figure.
        let paid = report.income.by_account.iter().any(|a| a.commissions.is_some());
        let mut header = vec!["Account", "Dividends", "Interest", "Tax", "Fees", "Other"];
        header.extend(paid.then_some("Commissions"));
        w.write_record(&header).map_err(|e| e.to_string())?;
        for a in &report.income.by_account {
            let mut row = vec![name(&a.account_id), plain(a.dividends), plain(a.interest), plain(a.tax), plain(a.fees), plain(a.other)];
            row.extend(paid.then(|| known(a.commissions)));
            w.write_record(&row).map_err(|e| e.to_string())?;
        }
    }
    if !report.income.by_holding.is_empty() {
        w.write_record([""; 4]).map_err(|e| e.to_string())?;
        w.write_record(["Holding", "Symbol", "Dividends", "Tax", "Value", "Yield"]).map_err(|e| e.to_string())?;
        for h in &report.income.by_holding {
            let earned = h.yielded.map(|rate| format!("{:.2}%", rate * 100.0)).unwrap_or_default();
            w.write_record([h.name.clone(), h.symbol.clone(), plain(h.dividends), plain(h.tax), known(h.value), earned]).map_err(|e| e.to_string())?;
        }
    }
    if let Some(cd) = &report.term_deposits {
        crate::deposits::write_csv(&mut w, cd)?;
    }
    String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::investments::{CashHolding, Holding, MonthIncome};
    use crate::test_support::sample;
    use serde_json::json;

    fn position(symbol: &str, name: &str, kind: &str, currency: &str, value: i64, cost: Option<i64>, gain: Option<i64>) -> Holding {
        Holding { symbol: symbol.into(), name: name.into(), kind: kind.into(), currency: currency.into(), quantity: "1".into(), price: "1".into(), value, cost, gain, ..Default::default() }
    }
    fn series(rows: &[(&str, i64)]) -> Vec<(String, i64)> {
        rows.iter().map(|(day, amount)| (day.to_string(), *amount)).collect()
    }
    /// The fixture the desktop's retired investmentStats.test.ts used.
    fn held() -> Holdings {
        Holdings {
            account_id: "broker".into(),
            source: "ibkr".into(),
            source_account: "U1".into(),
            as_of: "2026-11-13".into(),
            currency: "USD".into(),
            rate: "1".into(),
            total: 2_701_250,
            positions: vec![
                position("VWRA", "Fund", "STK", "USD", 1_710_000, Some(1_500_000), Some(210_000)),
                position("2222", "Oil", "STK", "SAR", 288_000, Some(320_000), Some(-32_000)),
                position("T", "Note", "BOND", "USD", 492_500, None, None),
            ],
            cash: vec![
                CashHolding { extra: Default::default(), currency: "USD".into(), amount: "820".into(), value: 82_000 },
                CashHolding { extra: Default::default(), currency: "SAR".into(), amount: "1500".into(), value: 40_000 },
            ],
            other: 1_250,
            values: series(&[("2025-12-31", 2_000_000), ("2026-09-30", 2_422_000), ("2026-10-30", 2_550_000), ("2026-11-12", 2_690_000), ("2026-11-13", 2_701_250)]),
            flows: Some(series(&[("2026-10-05", 100_000), ("2026-11-02", 40_000), ("2026-11-13", 5_000)])),
            income: vec![
                MonthIncome { month: "2025-10".into(), dividends: 99_999, ..Default::default() },
                MonthIncome { month: "2025-12".into(), dividends: 300, ..Default::default() },
                MonthIncome { month: "2026-10".into(), interest: 120, fees: -1_000, ..Default::default() },
                MonthIncome { month: "2026-11".into(), dividends: 650, tax: -98, ..Default::default() },
            ],
            commissions: Some(Commissions { extra: Default::default(), from: "2025-11-14".into(), to: "2026-11-13".into(), amount: -350 }),
            ..Default::default()
        }
    }
    fn flows() -> Vec<(String, i64)> {
        held().flows.unwrap()
    }
    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-10)
    }

    #[test]
    fn a_periods_gain_is_measured_against_the_money_put_in_and_its_return_against_the_money_at_work() {
        // One month back lands on 13 October, so the period starts from the last valued day before it.
        let month = performance(&held().values,&flows(), "1m").unwrap();
        assert_eq!((month.from.as_str(), month.to.as_str(), month.start, month.end, month.first), ("2026-09-30", "2026-11-13", 2_422_000, 2_701_250, 1));
        // Three deposits since: 1,450.00 in all, so the gain is what's left of the 2,792.50 rise.
        assert_eq!((month.put, month.gain), (145_000, 134_250));
        // 44 days: the deposits count for the 39, 11 and 0 days they were there.
        assert!(close(month.rate, 134_250.0 / (2_422_000.0 + 100_000.0 * 39.0 / 44.0 + 40_000.0 * 11.0 / 44.0)));
        assert_eq!(month.gains, vec![0, 2_550_000 - 2_422_000 - 100_000, 2_690_000 - 2_422_000 - 140_000, 134_250]);
        // This year starts from the last value of last year; a year and all start from the first one.
        let year = performance(&held().values,&flows(), "ytd").unwrap();
        assert_eq!((year.from.as_str(), year.start, year.put, year.gain), ("2025-12-31", 2_000_000, 145_000, 556_250));
        assert_eq!(performance(&held().values,&flows(), "1y").unwrap().from, "2025-12-31");
        assert_eq!(performance(&held().values,&flows(), "all").unwrap().values.len(), 5);
        // An account that opened empty: all of its value was put in, and the return is on that
        // money from the day it arrived, not spread over the day it sat empty.
        let fresh = series(&[("2026-11-01", 0), ("2026-11-13", 101_000)]);
        let opened = performance(&fresh, &series(&[("2026-11-02", 100_000)]), "all").unwrap();
        assert_eq!((opened.gain, opened.put), (1_000, 100_000));
        assert!(close(opened.rate, 1_000.0 / 100_000.0));
        // Next to nothing for most of a year, then two deposits in its last weeks: a loss of 9.00
        // on the 200.00 put in reads as about -4.9%, not about -40%.
        let late = series(&[("2025-11-17", 19), ("2026-02-03", 263), ("2026-10-05", 10_263), ("2026-10-12", 20_000), ("2026-11-17", 19_219)]);
        let deposits = series(&[("2026-02-03", 244), ("2026-10-05", 10_000), ("2026-10-12", 10_000)]);
        let year = performance(&late, &deposits, "1y").unwrap();
        assert_eq!((year.put, year.gain), (20_244, 19_219 - 19 - 20_244));
        // From 5 October, when a twentieth of the money had arrived: the first deposit and what was
        // there before it for all 43 days, the second for its 36.
        assert!(close(year.rate, -1_044.0 / (19.0 + 244.0 + 10_000.0 + 10_000.0 * 36.0 / 43.0)));
        assert!(year.rate.unwrap() > -0.06);
        // An account that held money all along is measured from the period's start, as before.
        assert_eq!(at_work_from(2_000_000, &[("2026-10-05", 100_000)], "2025-12-31"), "2025-12-31");
        // Nothing at work to measure against, or nothing valued yet.
        assert_eq!(performance(&series(&[("2026-11-13", 0)]), &[], "all").unwrap().rate, None);
        assert_eq!(performance(&[], &[], "all"), None);
        // A month back from a 31st that the month before doesn't have is its last day.
        assert_eq!(months_before("2026-03-31", 1), "2026-02-28");
    }

    #[test]
    fn the_days_deposit_is_taken_out_of_the_days_change() {
        assert_eq!(day_change(&held(), &flows()), Some(DayChange { amount: 2_701_250 - 2_690_000 - 5_000, since: "2026-11-12".into() }));
        assert_eq!(day_change(&Holdings { values: series(&[("2026-11-13", 1)]), ..held() }, &[]), None);
    }

    #[test]
    fn the_brokers_record_of_deposits_is_used_or_the_budgets_for_holdings_from_before_it_was_kept() {
        let mut b = sample();
        let tx = |over: serde_json::Value| -> crate::domain::Transaction {
            let mut row = json!({"id": "x", "date": "2026-10-05", "accountId": "broker", "payee": "", "memo": "", "amount": 0, "status": "cleared",
                "splits": [], "transferAccountId": null, "transferStatus": null});
            row.as_object_mut().unwrap().extend(over.as_object().unwrap().clone());
            serde_json::from_value(row).unwrap()
        };
        b.transactions = vec![
            tx(json!({"amount": 100_000})),
            tx(json!({"accountId": "bank", "transferAccountId": "broker", "amount": -40_000, "date": "2026-11-02"})),
            tx(json!({"accountId": "bank", "amount": -7_000, "date": "2026-11-03", "splits": [{"categoryId": null, "amount": -7_000, "transferAccountId": "broker"}]})),
            // The lines written for the account's value aren't money put in, and other accounts' transactions aren't this one's.
            tx(json!({"amount": 999_999, "investment": "change"})),
            tx(json!({"accountId": "bank", "amount": -5})),
        ];
        assert_eq!(flows_of(&b, &held()), flows());
        assert_eq!(flows_of(&b, &Holdings { flows: None, ..held() }), series(&[("2026-10-05", 100_000), ("2026-11-02", 40_000), ("2026-11-03", 7_000)]));
    }

    /// Every list of parts is in the order `kinds` is: what's above zero, largest first, then the
    /// net, then the name. A part whose net is small can still lead: a margin loan in one account
    /// doesn't hide the cash in another.
    #[test]
    fn every_list_of_parts_is_largest_above_zero_first_then_net_then_name() {
        let piece = |kind: &str, instrument: &str, account: &str, currency: &str, value: i64| Component {
            account_id: account.into(), holding_key: None, kind: kind.into(), instrument: instrument.into(),
            currency: currency.into(), source: "position", value,
        };
        let pieces = [
            piece("Stocks", "Stock", "a", "USD", 10_000),
            piece("Cash", "Cash", "a", "USD", 15_000),
            piece("Cash", "Cash", "b", "EUR", -10_000),
            piece("Bonds", "Bond", "b", "EUR", 4_000),
            piece("Funds", "Fund", "b", "EUR", 4_000),
            piece("Options", "Option", "a", "USD", -2_000),
        ];
        let keys = |list: Vec<Part>| list.into_iter().map(|p| p.key).collect::<Vec<_>>();
        // Cash has 150.00 above zero, more than Stocks' 100.00, though its net is 50.00. Bonds and
        // Funds tie, so by name; Options has nothing above zero.
        let order = ["Cash", "Stocks", "Bonds", "Funds", "Options"];
        assert_eq!(keys(parts(&pieces, |c| &c.kind, false)), order);
        assert_eq!(keys(parts(&pieces, |c| &c.instrument, true)), ["Cash", "Stock", "Bond", "Fund", "Option"]);
        assert_eq!(keys(shown_kinds(&pieces, 33_000)), order);
        // Account a has 250.00 above zero; b 80.00 above zero (net -20.00). The same by currency.
        assert_eq!(keys(parts(&pieces, |c| &c.account_id, false)), ["a", "b"]);
        assert_eq!(keys(parts(&pieces, |c| &c.currency, false)), ["USD", "EUR"]);
        // A net that ties is by name, before a type's kind.
        let tied = [piece("Stocks", "Fund", "a", "USD", 1_000), piece("Funds", "Fund", "a", "USD", 1_000), piece("Bonds", "Bond", "a", "USD", 1_000)];
        let typed: Vec<(String, Option<String>)> = parts(&tied, |c| &c.instrument, true).into_iter().map(|p| (p.key, p.parent)).collect();
        assert_eq!(typed, [("Bond".into(), Some("Bonds".into())), ("Fund".into(), Some("Funds".into())), ("Fund".into(), Some("Stocks".into()))]);
    }

    #[test]
    fn what_it_holds_is_added_up_by_kind_and_by_currency() {
        let sums = totals(&held());
        // Cost and gain only over the holdings the broker gives a cost for.
        assert_eq!((sums.cost, sums.unrealised, sums.cash), (Some(1_820_000), Some(178_000), 122_000));
        assert!(close(sums.unrealised_rate, 178_000.0 / 1_820_000.0));
        let pairs = |parts: &[Part]| parts.iter().map(|p| (p.key.clone(), p.value)).collect::<Vec<_>>();
        assert_eq!(pairs(&sums.by_kind), vec![("Stocks".to_string(), 1_998_000), ("Bonds".into(), 492_500), ("Cash".into(), 122_000), ("Difference".into(), 87_500), ("Accrued".into(), 1_250)]);
        assert_eq!(pairs(&sums.by_currency), vec![("USD".to_string(), 2_373_250), ("SAR".into(), 328_000)]);
        assert!(close(Some(sums.by_kind.iter().map(|p| p.share).sum()), 1.0));
        assert_eq!(totals(&Holdings { positions: vec![held().positions[2].clone()], ..held() }).cost, None);
        assert_eq!((kind("OPT"), kind("???"), kind("FUND").1), (("Options", "Option"), ("Other holdings", "Other"), "Fund"));
    }

    #[test]
    fn twelve_months_of_income_and_costs_end_with_the_month_the_prices_are_from() {
        let paid = earned(&held()).unwrap();
        // December 2025 to November 2026: October 2025's dividend is too old to count.
        assert_eq!((paid.from.as_str(), paid.to.as_str()), ("2025-12", "2026-11"));
        assert_eq!((paid.dividends, paid.interest, paid.tax, paid.fees, paid.other), (950, 120, -98, -1_000, 0));
        assert_eq!(paid.commissions.map(|c| c.amount), Some(-350));
        assert_eq!(earned(&Holdings { income: vec![], commissions: None, ..held() }), None);
    }

    #[test]
    fn a_periods_best_and_worst_days_how_often_it_rose_and_its_furthest_fall_from_a_high() {
        // The fixture only ever rises: 4,220.00 by the end of September is its best stretch.
        let all = swings(&performance(&held().values,&flows(), "all").unwrap());
        assert_eq!(all.best, Some(Day { date: "2026-09-30".into(), amount: 422_000 }));
        assert_eq!((all.worst, all.drop, all.up, all.moved), (None, None, 4, 4));
        // One that rises and falls: the fall counted is the deepest from a high, not the first.
        let gains = vec![0, 500, 200, 800, 300, 300];
        let days = ["2026-11-02", "2026-11-03", "2026-11-04", "2026-11-05", "2026-11-06", "2026-11-09"];
        let did = Performance {
            values: days.iter().zip(&gains).map(|(day, gain)| (day.to_string(), 10_000 + gain)).collect(),
            gains,
            ..performance(&held().values,&flows(), "all").unwrap()
        };
        assert_eq!(swings(&did), Swings {
            best: Some(Day { date: "2026-11-05".into(), amount: 600 }),
            worst: Some(Day { date: "2026-11-06".into(), amount: -500 }),
            up: 2,
            moved: 4,
            drop: Some(Drop { amount: -500, from: "2026-11-05".into(), to: "2026-11-06".into(), rate: Some(-500.0 / 10_800.0) }),
        });
    }

    #[test]
    fn the_gain_is_split_by_month_leaving_the_money_put_in_out_of_each() {
        let months = monthly(&held(), &flows());
        assert_eq!(months.iter().map(|m| (m.month.as_str(), m.gain)).collect::<Vec<_>>(), vec![("2026-09", 422_000), ("2026-10", 28_000), ("2026-11", 106_250)]);
        // Together they are the gain since the first valued day.
        assert_eq!(months.iter().map(|m| m.gain).sum::<i64>(), performance(&held().values,&flows(), "all").unwrap().gain);
        assert!(monthly(&Holdings { values: vec![], ..held() }, &[]).is_empty());
    }

    #[test]
    fn the_page_and_breakdown_include_small_signed_accruals() {
        for other in [1, -99] {
            let mut h = held();
            h.total += other - h.other;
            h.other = other;
            let mut b = sample();
            b.extra.insert("investments".into(), json!([h]));
            let page = page(&b, "broker").unwrap();
            assert_eq!(page.accrued, other);
            assert_eq!(page.totals.by_kind.iter().find(|part| part.key == "Accrued").unwrap().value, other);
        }
    }

    #[test]
    fn the_page_has_every_period_from_one_run_of_gains_and_each_holdings_share_and_return() {
        let mut b = sample();
        b.extra.insert("investments".into(), json!([held()]));
        let page = page(&b, "broker").unwrap();
        assert_eq!(page.periods.iter().map(|p| p.period).collect::<Vec<_>>(), PERIODS);
        assert_eq!((page.days.len(), page.values.len(), page.gains.len()), (5, 5, 5));
        // A period's running gain is the whole run from its first day, less the figure there.
        for p in &page.periods {
            let from_all: Vec<i64> = page.gains[p.did.first..].iter().map(|gain| gain - page.gains[p.did.first]).collect();
            assert_eq!(from_all, p.did.gains, "{}", p.period);
            assert_eq!(p.swings.is_some(), p.did.values.len() > 2);
        }
        let fund = &page.holdings[0];
        assert_eq!((fund.name.as_str(), fund.group, fund.one, fund.value, fund.gain), ("Fund", "Stocks", "Stock", 1_710_000, Some(210_000)));
        assert!(close(fund.rate, 0.14) && close(fund.share, 1_710_000.0 / 2_701_250.0));
        // No cost from the broker, no return.
        assert_eq!(page.holdings[2].rate, None);
        assert_eq!((page.accrued, page.largest, page.cash.len()), (1_250, 1_710_000, 2));
        assert_eq!(page.biggest.as_ref().map(|n| n.name.as_str()), Some("Fund"));
        assert_eq!((page.best.as_ref().map(|n| n.name.as_str()), page.worst.as_ref().map(|n| n.name.as_str())), (Some("Fund"), Some("Oil")));
        assert_eq!(page.monthly.len(), 3);
        // As the phones read it.
        let read = crate::commands::read(&b, "investmentPage", &json!({"accountId": "broker"})).unwrap();
        assert_eq!(read["periods"][0]["period"], "1m");
        assert_eq!((read["periods"][0]["from"].as_str(), read["periods"][0]["gain"].as_i64()), (Some("2026-09-30"), Some(134_250)));
        assert_eq!(read["totals"]["byKind"][0]["key"], "Stocks");
        assert!(read["periods"][0].get("values").is_none());
        // An account no broker fills has no page.
        assert!(crate::commands::read(&b, "investmentPage", &json!({"accountId": "cash"})).unwrap().is_null());
    }

    /// The budget of `shared/fixtures/investments-report.json`, in dollars:
    /// - Long term: filled the way Interactive Brokers fills one, since November 2025, with the
    ///   broker's own record of money moved (one deposit the budget doesn't have yet).
    /// - Pension: a value typed in three times.
    /// - Trading: filled like Long term, from August 2026, so it joins inside the range. It
    ///   holds the same world fund as Long term.
    /// - Euro funds: a positions file in euros, brought in twice.
    /// - Old workplace plan: a retirement account nothing fills.
    /// Long term sends Pension 2,000.00 in April.
    fn fixture() -> Budget {
        let transfer = |id: &str, date: &str, from: &str, to: &str, amount: i64| {
            json!({"id": id, "date": date, "accountId": from, "payee": "", "memo": "", "amount": -amount, "status": "cleared",
                "splits": [{"categoryId": null, "amount": -amount, "unassigned": true}], "transferAccountId": to, "transferStatus": "cleared"})
        };
        let tracking = |id: &str, name: &str, kind: &str, opening: i64| json!({"id": id, "name": name, "kind": "tracking", "openingBalance": opening, "archived": false, "accountType": kind});
        let mut b: Budget = serde_json::from_value(json!({
            "schemaVersion": 2, "name": "Investments fixture", "currency": "USD",
            "fixtureNotice": "Synthetic data only; no real account or person.",
            "accounts": [
                {"id": "checking", "name": "Everyday", "kind": "cash", "openingBalance": 6_000_000, "archived": false},
                tracking("broker", "Long term", "investment", 0),
                tracking("pension", "Pension", "retirement", 0),
                tracking("trading", "Trading", "investment", 0),
                tracking("euro", "Euro funds", "investment", 0),
                tracking("old", "Old workplace plan", "retirement", 800_000),
            ],
            "categories": [{"id": "food", "name": "Food", "group": "Living", "target": 0}],
            "transactions": [
                transfer("to-broker", "2026-02-10", "checking", "broker", 500_000),
                transfer("broker-to-pension", "2026-04-15", "broker", "pension", 200_000),
                transfer("to-euro", "2026-05-05", "checking", "euro", 110_000),
                transfer("to-trading", "2026-08-03", "checking", "trading", 1_000_000),
                {"id": "groceries", "date": "2026-10-12", "accountId": "checking", "payee": "Grocer", "memo": "", "amount": -30_000, "status": "cleared",
                    "splits": [{"categoryId": "food", "amount": -30_000}], "transferAccountId": null, "transferStatus": null},
                transfer("more-to-trading", "2026-11-03", "checking", "trading", 150_000),
                transfer("more-to-euro", "2026-11-05", "checking", "euro", 20_000),
            ],
            "assignments": [],
        }))
        .unwrap();
        for (day, value) in [("2025-12-31", "20000"), ("2026-06-30", "21500"), ("2026-11-10", "23000")] {
            b = investments::record(b, "pension", investments::Snapshot { source: "manual".into(), as_of: day.into(), total: value.into(), ..Default::default() }).unwrap();
        }
        let listed = |symbol: &str, name: &str, kind: &str, value: &str, cost: &str| investments::Position {
            symbol: symbol.into(),
            name: name.into(),
            kind: kind.into(),
            quantity: "100".into(),
            price: "1".into(),
            value: value.into(),
            cost: cost.into(),
            ..Default::default()
        };
        let file = |day: &str, fund: (&str, &str), bond: &str, cash: &str| investments::Snapshot {
            source: "file".into(),
            source_account: "positions.csv".into(),
            as_of: day.into(),
            currency: "EUR".into(),
            rate: "1.1".into(),
            positions: vec![listed("EUNL", "Core world fund", "FUND", fund.0, fund.1), listed("BUND", "Federal bond 2034", "BOND", bond, "")],
            cash: cash.into(),
            ..Default::default()
        };
        b = investments::record(b, "euro", file("2026-02-27", ("9000", "8000"), "3000", "500")).unwrap();
        b = investments::record(b, "euro", file("2026-10-30", ("10400", "9000"), "3050", "250")).unwrap();
        let identified = |isin: &str, p: Holding| Holding { isin: isin.into(), ..p };
        let finer = |sub_kind: &str, put_call: &str, amount: &str, p: Holding| Holding { sub_kind: sub_kind.into(), put_call: put_call.into(), amount: amount.into(), ..p };
        let world = "IE00BK5BQT80";
        let long_term = Holdings {
            account_id: "broker".into(),
            source: "ibkr".into(),
            source_account: "U1111111".into(),
            as_of: "2026-11-17".into(),
            currency: "USD".into(),
            rate: "1".into(),
            total: 5_300_000,
            positions: vec![
                // The broker's finer category and what each is worth in its own currency, as a
                // statement read since they were kept gives them.
                finer("ETF", "", "32000.00", identified(world, position("VWRA", "World fund", "STK", "USD", 3_200_000, Some(2_700_000), Some(500_000)))),
                finer("COMMON", "", "9000.00", identified("US0378331005", position("AAPL", "Apple", "STK", "USD", 900_000, Some(600_000), Some(300_000)))),
                finer("US-T GOVT", "", "8000.00", identified("US91282CJZ59", position("T 4 02/15/34", "Treasury note", "BOND", "USD", 800_000, None, None))),
                // Sold, not bought: it takes from the account's value.
                finer("", "P", "-500.00", Holding { conid: "700123456".into(), ..position("SPY 260116P00500000", "SPY put", "OPT", "USD", -50_000, Some(-40_000), Some(-10_000)) }),
            ],
            cash: vec![
                CashHolding { extra: Default::default(), currency: "USD".into(), amount: "4000".into(), value: 400_000 },
                CashHolding { extra: Default::default(), currency: "SAR".into(), amount: "1406.25".into(), value: 37_500 },
            ],
            other: 12_500,
            values: series(&[
                ("2025-11-28", 4_000_000), ("2025-12-31", 4_100_000), ("2026-01-30", 4_180_000), ("2026-02-27", 4_750_000), ("2026-03-31", 4_700_000),
                ("2026-04-30", 4_560_000), ("2026-05-29", 4_640_000), ("2026-06-30", 4_700_000), ("2026-07-31", 4_820_000), ("2026-08-31", 4_790_000),
                ("2026-09-30", 4_950_000), ("2026-10-30", 5_120_000), ("2026-11-16", 5_280_000), ("2026-11-17", 5_300_000),
            ]),
            flows: Some(series(&[("2026-02-10", 500_000), ("2026-04-15", -200_000), ("2026-09-08", 100_000)])),
            estimated: vec!["2026-09-08".into()],
            income: vec![
                MonthIncome { month: "2025-12".into(), dividends: 3_000, ..Default::default() },
                MonthIncome { month: "2026-03".into(), dividends: 4_000, tax: -600, ..Default::default() },
                MonthIncome { month: "2026-06".into(), dividends: 4_500, tax: -675, ..Default::default() },
                MonthIncome { month: "2026-09".into(), interest: 800, fees: -1_000, ..Default::default() },
            ],
            commissions: Some(Commissions { extra: Default::default(), from: "2025-11-18".into(), to: "2026-11-17".into(), amount: -2_350 }),
            synced_at: String::new(),
            missing: vec!["Transfers".into()],
            // What it held at the end of 2025 was kept; nothing in between was.
            snapshots: vec![
                investments::MonthEnd {
                    extra: Default::default(),
                    funds: false,
                    month: "2025-12".into(),
                    as_of: "2025-12-31".into(),
                    total: 4_100_000,
                    by_kind: [("Stocks".to_string(), 3_250_000), ("Bonds".to_string(), 500_000)].into(),
                    cash: 340_000,
                    other: 10_000,
                    cost: Some(2_900_000),
                    unrealised: Some(350_000),
                },
                investments::MonthEnd {
                    extra: Default::default(),
                    funds: false,
                    month: "2026-11".into(),
                    as_of: "2026-11-17".into(),
                    total: 5_300_000,
                    by_kind: [("Stocks".to_string(), 4_100_000), ("Bonds".to_string(), 800_000), ("Options".to_string(), -50_000)].into(),
                    cash: 437_500,
                    other: 12_500,
                    cost: Some(3_260_000),
                    unrealised: Some(790_000),
                },
            ],
            ..Default::default()
        };
        // Brought in by a build from before snapshots were kept: it has none.
        let trading = Holdings {
            account_id: "trading".into(),
            source: "ibkr".into(),
            source_account: "U2222222".into(),
            as_of: "2026-11-17".into(),
            currency: "USD".into(),
            rate: "1".into(),
            total: 1_250_000,
            positions: vec![
                finer("ETF", "", "7000.00", identified(world, position("VWRA", "World fund", "STK", "USD", 700_000, Some(650_000), Some(50_000)))),
                // Its statement gave no value in its own currency for this one.
                identified("US5949181045", position("MSFT", "Microsoft", "STK", "USD", 430_000, Some(400_000), Some(30_000))),
            ],
            cash: vec![CashHolding { extra: Default::default(), currency: "USD".into(), amount: "1200".into(), value: 120_000 }],
            values: series(&[("2026-08-03", 1_000_000), ("2026-08-31", 1_030_000), ("2026-09-30", 1_010_000), ("2026-10-30", 1_060_000), ("2026-11-17", 1_250_000)]),
            flows: Some(series(&[("2026-08-03", 1_000_000), ("2026-11-03", 150_000)])),
            income: vec![MonthIncome { month: "2026-10".into(), dividends: 700, tax: -105, ..Default::default() }],
            commissions: Some(Commissions { extra: Default::default(), from: "2026-08-03".into(), to: "2026-11-17".into(), amount: -420 }),
            // Its statements list its trades and name the holding each dividend was paid on;
            // Long term's do neither. One of the three has been sold since.
            trades: [("2026-08", 0, -120, 2), ("2026-09", -8_000, -60, 1), ("2026-10", 25_000, -150, 3), ("2026-11", 0, -90, 1)]
                .map(|(month, realised, commissions, count)| investments::MonthTrades { extra: Default::default(), month: month.into(), realised, commissions, count })
                .to_vec(),
            income_by: [("IE00BK5BQT80", "VWRA", "World fund", 400, -60), ("US5949181045", "MSFT", "Microsoft", 200, -30), ("US67066G1040", "NVDA", "Nvidia", 100, -15)]
                .map(|(key, symbol, name, dividends, tax)| investments::HoldingIncome { extra: Default::default(), month: "2026-10".into(), key: key.into(), symbol: symbol.into(), name: name.into(), dividends, tax })
                .to_vec(),
            ..Default::default()
        };
        let entries = b.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap();
        entries.extend([json!(long_term), json!(trading)]);
        for account in ["broker", "trading"] {
            investments::revalue(&mut b, account).unwrap();
        }
        // The moment each was brought in is the only thing that differs from one run to the next.
        let then = "2026-11-18T05:00:00.000Z";
        for entry in b.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap() {
            entry["syncedAt"] = json!(then);
        }
        for t in b.transactions.iter_mut().filter(|t| investments::generated(t)) {
            t.extra.insert("createdAt".into(), json!(then));
        }
        crate::domain::validate(&b).unwrap();
        b
    }
    fn range(from: &str, to: &str, accounts: &[&str]) -> reports::Filter {
        reports::Filter { from: from.into(), to: to.into(), account_ids: accounts.iter().map(|id| id.to_string()).collect(), category_ids: vec![] }
    }
    /// The filter the shared fixture's expected report is for: January to November 2026, every account.
    fn fixture_range() -> reports::Filter {
        range("2026-01", "2026-11", &[])
    }
    const INVESTED: [&str; 4] = ["broker", "pension", "trading", "euro"];
    /// The market changes written for `account` in `month`.
    fn changes(b: &Budget, account: &str, month: &str) -> i64 {
        b.transactions.iter().filter(|t| t.account_id == account && t.date.starts_with(month) && investments::market_change(t)).map(|t| t.amount).sum()
    }

    #[test]
    fn the_portfolios_months_are_the_accounts_balances_and_market_changes_as_net_worth_has_them() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        let ledger = reports::calculate(&b, &fixture_range()).unwrap();
        assert_eq!(report.months.len(), 11);
        let mut before = report.total.start;
        for (row, month) in report.months.iter().zip(&ledger.months) {
            assert_eq!(row.month, month.month);
            // Each account's figure is its balance, and the month's value their sum.
            for (account, value) in &row.by_account {
                assert_eq!(*value, month.accounts[account], "{account} in {}", row.month);
            }
            assert_eq!(row.value, row.by_account.values().sum::<i64>(), "{}", row.month);
            // The gain is the market changes of the accounts in it; the rest of the move is money put in.
            assert_eq!(row.gain, row.by_account.keys().map(|account| changes(&b, account, &row.month)).sum::<i64>(), "{}", row.month);
            assert_eq!(row.put, row.value - before - row.gain, "{}", row.month);
            before = row.value;
        }
        let rows: Vec<(&str, i64, i64, i64)> = report.months.iter().map(|m| (m.month.as_str(), m.value, m.gain, m.put)).collect();
        assert_eq!(rows, vec![
            ("2026-01", 6_180_000, 80_000, 0),
            // The euro account joins with 13,750.00, beside the 5,000.00 sent to Long term.
            ("2026-02", 8_125_000, 70_000, 1_875_000),
            ("2026-03", 8_075_000, -50_000, 0),
            // 2,000.00 went from Long term to Pension: nothing was put into the two together.
            ("2026-04", 8_135_000, 60_000, 0),
            ("2026-05", 8_325_000, 80_000, 110_000),
            ("2026-06", 8_335_000, 10_000, 0),
            ("2026-07", 8_455_000, 120_000, 0),
            // Trading joins with the 10,000.00 it opened with: money put in, and only what it made since is a gain.
            ("2026-08", 9_455_000, 0, 1_000_000),
            ("2026-09", 9_595_000, 40_000, 100_000),
            ("2026-10", 9_837_000, 242_000, 0),
            ("2026-11", 10_377_000, 370_000, 170_000),
        ]);
        assert_eq!(report.months[3].by_account["broker"] - report.months[2].by_account["broker"], -140_000);
        assert_eq!(report.months[3].by_account["pension"] - report.months[2].by_account["pension"], 200_000);
        // An account is listed from the month it joins.
        assert_eq!(report.months[0].by_account.keys().collect::<Vec<_>>(), ["broker", "pension"]);
        assert!(report.months[6].by_account.get("trading").is_none() && report.months[7].by_account["trading"] == 1_030_000);
        // The range as a whole, from the end of December.
        let total = &report.total;
        assert_eq!((total.start, total.end, total.gain, total.put), (6_100_000, 10_377_000, 1_022_000, 3_255_000));
        assert_eq!(total.end, ledger.months[10].accounts.iter().filter(|(id, _)| INVESTED.contains(&id.as_str())).map(|(_, n)| *n).sum::<i64>());
        assert_eq!(total.put, report.months.iter().map(|m| m.put).sum::<i64>());
        assert_eq!(total.gain, report.months.iter().map(|m| m.gain).sum::<i64>());
    }

    #[test]
    fn each_account_counts_from_the_day_it_joined_and_its_value_then_is_money_put_in() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        // In the budget's order, with what fills each.
        let rows: Vec<(&str, &str, &str, bool, i64, i64, i64, i64)> =
            report.accounts.iter().map(|a| (a.account_id.as_str(), a.source.as_str(), a.joined.as_str(), a.sparse, a.start, a.end, a.put, a.gain)).collect();
        assert_eq!(rows, vec![
            ("broker", "ibkr", "2025-11-28", false, 4_100_000, 5_300_000, 400_000, 800_000),
            ("pension", "manual", "2025-12-31", true, 2_000_000, 2_300_000, 200_000, 100_000),
            // Joined inside the range: they start from nothing, and what they were worth that day was put in.
            ("trading", "ibkr", "2026-08-03", false, 0, 1_250_000, 1_150_000, 100_000),
            ("euro", "file", "2026-02-27", true, 0, 1_527_000, 1_505_000, 22_000),
        ]);
        let (broker, pension, trading, euro) = (&report.accounts[0], &report.accounts[1], &report.accounts[2], &report.accounts[3]);
        assert_eq!((broker.estimated_days, broker.missing.as_slice(), broker.as_of.as_str(), broker.source_account.as_str()), (1, &["Transfers".to_string()][..], "2026-11-17", "U1111111"));
        // An account's own return is its page's over the same days.
        let page = page(&b, "trading").unwrap();
        let all = &page.periods.last().unwrap().did;
        assert_eq!((all.gain, all.put + all.start), (trading.gain, trading.put));
        assert!(close(trading.rate, all.rate.unwrap()));
        // 321 days from the end of December to Long term's last prices; 314 to Pension's last value.
        assert!(close(broker.rate, 800_000.0 / (4_100_000.0 + 500_000.0 * 280.0 / 321.0 - 200_000.0 * 216.0 / 321.0 + 100_000.0 * 70.0 / 321.0)));
        assert!(close(pension.rate, 100_000.0 / (2_000_000.0 + 200_000.0 * 209.0 / 314.0)));
        // From the day it joined to its last prices; the money sent after those is there for none of them.
        assert!(close(euro.rate, 22_000.0 / (1_375_000.0 + 110_000.0 * 178.0 / 245.0)));
        // Together: the two that join bring their first value in on the day they join, and the
        // 2,000.00 between Long term and Pension leaves one as it enters the other.
        let at_work = 6_100_000.0 + 500_000.0 * 280.0 / 321.0 + 100_000.0 * 70.0 / 321.0
            + 1_375_000.0 * 263.0 / 321.0 + 110_000.0 * 196.0 / 321.0 + 20_000.0 * 12.0 / 321.0
            + 1_000_000.0 * 106.0 / 321.0 + 150_000.0 * 14.0 / 321.0;
        assert!(close(report.total.rate, 1_022_000.0 / at_work), "{:?}", report.total.rate);
        // Under a year: no yearly rate.
        assert_eq!((report.total.days, report.total.yearly), (321, None));
        // One account alone: the transfer is money that left it.
        let alone = portfolio(&b, &range("2026-01", "2026-11", &["broker"])).unwrap();
        assert_eq!((alone.accounts.len(), alone.total.put, alone.months[3].put, alone.total.rate), (1, 400_000, -200_000, broker.rate));
        // A range that ends before an account joins has it at nothing, and one after its prices at what the ledger says.
        let early = portfolio(&b, &range("2026-01", "2026-03", &[])).unwrap();
        assert_eq!(early.accounts.iter().map(|a| (a.end, a.rate.is_some(), a.end_parts.is_some())).collect::<Vec<_>>()[2], (0, false, false));
        assert_eq!(early.total.end, 8_075_000);
        // Over more than a year, the return is also given as a yearly rate.
        let mut slow = crate::test_support::sample();
        slow.accounts.push(serde_json::from_value(json!({"id": "fund", "name": "Fund", "kind": "tracking", "openingBalance": 0, "archived": false})).unwrap());
        for (day, value) in [("2024-12-31", "10000"), ("2026-12-31", "12100")] {
            slow = investments::record(slow, "fund", investments::Snapshot { source: "manual".into(), as_of: day.into(), total: value.into(), ..Default::default() }).unwrap();
        }
        let two_years = portfolio(&slow, &range("2025-01", "2026-12", &[])).unwrap().total;
        assert_eq!((two_years.start, two_years.gain, two_years.put, two_years.days), (1_000_000, 210_000, 0, 730));
        assert!(close(two_years.rate, 0.21) && close(two_years.yearly, 0.1));
    }

    #[test]
    fn what_a_holding_is_is_named_from_its_kind_finer_category_and_side() {
        for (code, sub, side, named) in [
            ("STK", "ETF", "", "ETF"),
            ("STK", " etf ", "", "ETF"),
            ("STK", "ETN", "", "Exchange-traded note"),
            ("STK", "Reit", "", "REIT"),
            ("STK", "ADR", "", "Depositary receipt"),
            ("STK", "gdr", "", "Depositary receipt"),
            ("STK", "PREFERRED", "", "Preferred share"),
            ("STK", "RIGHT", "", "Right"),
            ("STK", "Closed-End Fund", "", "Closed-end fund"),
            ("STK", "Closed End Fund", "", "Closed-end fund"),
            ("FUND", "CLOSED_END_FUND", "", "Closed-end fund"),
            ("FUND", "Closed-end funds", "", "Closed-end fund"),
            ("STK", "CEFs", "", "Closed-end fund"),
            ("STK", "ETFs", "", "ETF"),
            ("FUND", "Exchange Traded Fund", "", "ETF"),
            ("STK", "Exchange-traded funds", "", "ETF"),
            ("STK", "COMMON", "", "Stock"),
            ("STK", "", "", "Stock"),
            ("BILL", "", "", "Treasury bill"),
            ("BOND", "US-T GOVT", "", "Government bond"),
            ("BOND", "corp", "", "Corporate bond"),
            ("BOND", "MUNI", "", "Bond"),
            ("BOND", "", "", "Bond"),
            ("OPT", "", "C", "Call option"),
            ("OPT", "", " p ", "Put option"),
            ("FOP", "", "P", "Put option"),
            ("WAR", "", "c", "Call option"),
            ("OPT", "", "", "Option"),
            ("FUND", "ETF", "", "ETF"),
            ("FUT", "", "", "Future"),
            ("CASH", "", "", "Currency"),
            ("CRYPTO", "", "", "Crypto"),
            ("CMDTY", "", "", "Commodity"),
            ("CFD", "", "", "CFD"),
            ("WHAT", "", "", "Other"),
            ("", "ETF", "", ""),
        ] {
            assert_eq!(instrument(code, sub, side), named, "{code} {sub:?} {side:?}");
        }
    }

    #[test]
    fn own_currency_amounts_have_their_currencys_usual_decimals() {
        assert_eq!(in_minor_units("17098.9999", "USD"), "17099.00");
        assert_eq!(in_minor_units("4000", "EUR"), "4000.00");
        assert_eq!(in_minor_units("-500.005", "USD"), "-500.01");
        assert_eq!(in_minor_units("1.25", "KWD"), "1.250");
        assert_eq!(in_minor_units("150000.4", "JPY"), "150000");
        assert_eq!(in_minor_units("n/a", "USD"), "n/a");
    }
    #[test]
    fn accrued_income_counts_in_the_accounts_own_currency() {
        // A dollar account at the broker in a riyal budget, with income accrued in dollars.
        let mut b = crate::test_support::sample();
        b.currency = "SAR".into();
        b.accounts.push(serde_json::from_value(json!({"id": "broker", "name": "Broker", "kind": "tracking", "openingBalance": 0, "archived": false})).unwrap());
        let statement = crate::flex::parse(crate::test_support::FLEX_SAMPLE).unwrap().accounts.remove(0);
        let b = investments::apply(b, "broker", &statement, None).unwrap();
        let held = investments::find(&b, "broker").unwrap();
        assert_eq!((held.currency.as_str(), held.rate.as_str(), held.other), ("USD", "3.74999995", 4_687));
        let report = portfolio(&b, &range("2026-11", "2026-11", &[])).unwrap();
        let amounts: Vec<(&str, Option<Option<String>>)> = report.allocation.by_currency.iter().map(|p| (p.key.as_str(), p.amount.clone())).collect();
        // Dollars: the holdings' 5,800 and 17,100, the 820 in cash and the 12.50 accrued.
        // Riyals: the Saudi stock's 10,800 and 1,500 in cash.
        assert_eq!(amounts, vec![("USD", Some(Some("23732.50".to_string()))), ("SAR", Some(Some("12300.00".to_string())))]);
        let read = serde_json::to_value(&report).unwrap();
        assert_eq!(read["allocation"]["byCurrency"][0]["amount"], "23732.50");
        // Without a rate that reads, what is accrued can't be put in dollars.
        let mut unrated = b.clone();
        unrated.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap()[0]["rate"] = json!("");
        let report = portfolio(&unrated, &range("2026-11", "2026-11", &[])).unwrap();
        assert_eq!(report.allocation.by_currency.iter().find(|p| p.key == "USD").map(|p| p.amount.clone()), Some(Some(None)));
        assert_eq!(accrued_in(&held, 4_687).as_deref(), Some("12.50"));
        assert_eq!(accrued_in(&Holdings { rate: "0".into(), ..held.clone() }, 4_687), None);
    }

    #[test]
    fn each_holding_says_what_it_is_and_what_it_is_worth_in_its_own_currency() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        let read = serde_json::to_value(&report).unwrap();
        // Merged: the world fund's amounts in its two accounts, added up as decimals.
        let rows: Vec<(&str, &str, Option<&str>)> = report.holdings.iter().map(|h| (h.symbol.as_str(), h.instrument, h.amount.as_deref())).collect();
        assert_eq!(rows, vec![
            ("VWRA", "ETF", Some("39000.00")),
            ("EUNL", "Fund", Some("10400.00")),
            ("AAPL", "Stock", Some("9000.00")),
            ("T 4 02/15/34", "Government bond", Some("8000.00")),
            // No amount from its statement.
            ("MSFT", "Stock", None),
            ("BUND", "Bond", Some("3050.00")),
            ("SPY 260116P00500000", "Put option", Some("-500.00")),
        ]);
        assert_eq!(read["holdings"][0]["amount"], "39000.00");
        assert!(read["holdings"][4]["amount"].is_null());
        // By currency: holdings and cash in that currency, in it. In the budget's own currency a
        // value nothing else gives an amount for (a typed value, accrued income) is its amount.
        let by_currency: Vec<(&str, i64, Option<&str>)> = report.allocation.by_currency.iter().map(|p| (p.key.as_str(), p.value, p.amount.clone().flatten().as_deref().map(|_| ""))).collect();
        assert_eq!(by_currency.iter().map(|(key, value, _)| (*key, *value)).collect::<Vec<_>>(), vec![("USD", 8_812_500), ("EUR", 1_507_000), ("SAR", 37_500)]);
        assert_eq!(report.allocation.by_currency.iter().map(|p| p.amount.clone()).collect::<Vec<_>>(), vec![Some(Some("88125.00".to_string())), Some(Some("13700.00".to_string())), Some(Some("1406.25".to_string()))]);
        // Only on by currency.
        assert!(read["allocation"]["byKind"][0].get("amount").is_none() && read["allocation"]["byAccount"][0].get("amount").is_none());
        assert_eq!(read["allocation"]["byCurrency"][2], json!({"key": "SAR", "value": 37_500, "positive": 37_500, "negative": 0, "share": 37_500.0 / 10_407_000.0, "amount": "1406.25"}));
        // Each account's cash by currency.
        assert_eq!(report.accounts[0].cash.iter().map(|c| (c.currency.as_str(), c.amount.as_str(), c.value)).collect::<Vec<_>>(), vec![("USD", "4000.00", 400_000), ("SAR", "1406.25", 37_500)]);
        assert_eq!((report.accounts[1].cash.len(), report.accounts[3].cash[0].amount.as_str(), report.accounts[3].cash[0].currency.as_str()), (0, "250.00", "EUR"));
        assert_eq!(read["accounts"][0]["cash"][1], json!({"currency": "SAR", "amount": "1406.25", "value": 37_500}));

        // One account's amount unknown, or in another currency: the merged amount isn't known.
        let mut b2 = b.clone();
        let entries = b2.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap();
        let trading = entries.iter_mut().find(|e| e["accountId"] == "trading").unwrap();
        trading["positions"][0].as_object_mut().unwrap().remove("amount");
        let unknown = portfolio(&b2, &fixture_range()).unwrap();
        assert_eq!((unknown.holdings[0].symbol.as_str(), unknown.holdings[0].amount.as_deref(), unknown.holdings[0].value), ("VWRA", None, 3_900_000));
        let mut b3 = b.clone();
        let entries = b3.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap();
        let trading = entries.iter_mut().find(|e| e["accountId"] == "trading").unwrap();
        trading["positions"][0]["currency"] = json!("GBP");
        trading["positions"][0]["amount"] = json!("5500.00");
        let mixed = portfolio(&b3, &fixture_range()).unwrap();
        assert_eq!((mixed.holdings[0].currency.as_str(), mixed.holdings[0].amount.as_deref()), ("USD", None));
        // A currency with something of unknown amount in it has none: here pounds with a holding
        // that gave none, and accrued income at a broker whose currency isn't the budget's and
        // whose rate doesn't read.
        let entries = b3.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap();
        entries.iter_mut().find(|e| e["accountId"] == "trading").unwrap()["positions"][0].as_object_mut().unwrap().remove("amount");
        let gbp = portfolio(&b3, &fixture_range()).unwrap();
        let part = gbp.allocation.by_currency.iter().find(|p| p.key == "GBP").unwrap();
        assert_eq!((part.value, part.amount.clone()), (700_000, Some(None)));
        let mut b4 = b.clone();
        let entries = b4.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap();
        let broker = entries.iter_mut().find(|e| e["accountId"] == "broker").unwrap();
        broker["currency"] = json!("SAR");
        // With its rate, the 125.00 accrued is in riyals beside the 1,406.25 in cash.
        let sar = portfolio(&b4, &fixture_range()).unwrap();
        assert_eq!(sar.allocation.by_currency.iter().find(|p| p.key == "SAR").map(|p| p.amount.clone()), Some(Some(Some("1531.25".to_string()))));
        let entries = b4.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap();
        entries.iter_mut().find(|e| e["accountId"] == "broker").unwrap()["rate"] = json!("n/a");
        let sar = portfolio(&b4, &fixture_range()).unwrap();
        assert_eq!(sar.allocation.by_currency.iter().find(|p| p.key == "SAR").map(|p| p.amount.clone()), Some(Some(None)));

        // One account's page: each row says what it is and what it is worth in its currency.
        let page = page(&b, "broker").unwrap();
        assert_eq!(page.holdings.iter().map(|r| (r.instrument, r.amount.as_deref())).collect::<Vec<_>>(), vec![
            ("ETF", Some("32000.00")), ("Stock", Some("9000.00")), ("Government bond", Some("8000.00")), ("Put option", Some("-500.00")),
        ]);
        let row = serde_json::to_value(&page.holdings[0]).unwrap();
        assert_eq!((row["instrument"].as_str(), row["amount"].as_str(), row["one"].as_str()), (Some("ETF"), Some("32000.00"), Some("Fund")));
        // An entry stored before these were kept reads, and says what it is from its kind alone.
        let mut old = crate::test_support::sample();
        let mut entry = serde_json::to_value(held()).unwrap();
        for p in entry["positions"].as_array_mut().unwrap() {
            assert!(p.get("subKind").is_none() && p.get("putCall").is_none() && p.get("amount").is_none());
        }
        entry["positions"][2]["kind"] = json!("BOND");
        old.extra.insert("investments".into(), json!([entry.clone()]));
        let stored: Holdings = serde_json::from_value(entry.clone()).unwrap();
        assert_eq!(serde_json::to_value(&stored).unwrap(), entry);
        let old_page = crate::commands::read(&old, "investmentPage", &json!({"accountId": "broker"})).unwrap();
        assert_eq!((old_page["holdings"][0]["instrument"].as_str(), old_page["holdings"][2]["instrument"].as_str()), (Some("Stock"), Some("Bond")));
        assert!(old_page["holdings"].as_array().unwrap().iter().all(|r| r["amount"].is_null()));
    }

    #[test]
    fn what_the_accounts_hold_is_added_up_and_the_same_holding_in_two_is_one() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        let held = &report.allocation;
        let pairs = |parts: &[Part]| parts.iter().map(|p| (p.key.as_str().to_owned(), p.value)).collect::<Vec<_>>();
        let named = |rows: &[(&str, i64)]| rows.iter().map(|(key, value)| (key.to_string(), *value)).collect::<Vec<_>>();
        // Pension is a balance only, distinct from securities of unknown kind.
        assert_eq!(pairs(&held.by_kind), named(&[("Funds", 5_044_000), ("Balance only", 2_300_000), ("Stocks", 1_330_000), ("Bonds", 1_135_500), ("Cash", 585_000), ("Accrued", 12_500), ("Options", -50_000)]));
        assert_eq!(pairs(&held.by_account), named(&[("broker", 5_300_000), ("pension", 2_300_000), ("euro", 1_507_000), ("trading", 1_250_000)]));
        assert_eq!(pairs(&held.by_currency), named(&[("USD", 8_812_500), ("EUR", 1_507_000), ("SAR", 37_500)]));
        // Every list adds up to the accounts' values, and its shares to the whole of its positive parts.
        for parts in [&held.by_kind, &held.by_instrument, &held.by_account, &held.by_currency] {
            assert_eq!(parts.iter().map(|p| p.value).sum::<i64>(), 10_357_000);
            assert!(close(Some(parts.iter().map(|p| p.share).sum()), 1.0));
        }
        // The sold option isn't a share of anything.
        assert_eq!((held.total, held.by_kind.last().unwrap().share), (10_407_000, 0.0));
        assert_eq!((held.count, held.cash, held.accrued, held.cost, held.unrealised), (7, 585_000, 12_500, Some(5_300_000), Some(1_024_000)));
        assert!(close(held.unrealised_rate, 1_024_000.0 / 5_300_000.0));
        // Dated by the oldest prices among them.
        assert_eq!(held.as_of, "2026-10-30");
        let rows: Vec<(&str, &str, i64, Vec<&str>)> = report.holdings.iter().map(|h| (h.key.as_str(), h.symbol.as_str(), h.value, h.accounts.iter().map(String::as_str).collect())).collect();
        assert_eq!(rows, vec![
            // The world fund is in both broker accounts, and one row by its ISIN.
            ("IE00BK5BQT80", "VWRA", 3_900_000, vec!["broker", "trading"]),
            // A file gives no ISIN: its symbol and currency stand in.
            ("EUNL EUR", "EUNL", 1_144_000, vec!["euro"]),
            ("US0378331005", "AAPL", 900_000, vec!["broker"]),
            ("US91282CJZ59", "T 4 02/15/34", 800_000, vec!["broker"]),
            ("US5949181045", "MSFT", 430_000, vec!["trading"]),
            ("BUND EUR", "BUND", 335_500, vec!["euro"]),
            ("700123456", "SPY 260116P00500000", -50_000, vec!["broker"]),
        ]);
        let fund = &report.holdings[0];
        assert_eq!((fund.name.as_str(), fund.group, fund.one, fund.currency.as_str(), fund.cost, fund.gain), ("World fund", "Funds", "Fund", "USD", Some(3_350_000), Some(550_000)));
        assert!(close(fund.rate, 550_000.0 / 3_350_000.0) && close(Some(fund.share), 3_900_000.0 / 10_407_000.0));
        assert_eq!((report.holdings[3].cost, report.holdings[3].rate, report.holdings[6].share), (None, None, 0.0));
        assert!(close(held.largest_share, 3_900_000.0 / 10_407_000.0) && close(held.top_five_share, 7_174_000.0 / 10_407_000.0));
        // Today's, whatever the range.
        let earlier = portfolio(&b, &range("2026-01", "2026-03", &[])).unwrap();
        assert_eq!((&earlier.allocation, &earlier.holdings), (held, &report.holdings));
        // Only the accounts asked for.
        let one = portfolio(&b, &range("2026-01", "2026-11", &["trading"])).unwrap();
        assert_eq!((one.allocation.total, one.holdings.len(), one.holdings[0].accounts.len()), (1_250_000, 2, 1));
    }

    #[test]
    fn cash_below_zero_at_a_broker_is_a_debt_beside_what_the_account_holds() {
        let plain = reports::calculate(&fixture(), &fixture_range()).unwrap();
        // Trading has borrowed 3,000.00 against its holdings today, and Long term had borrowed
        // 2,000.00 at the end of 2025; neither account's balance is any different.
        let mut b = fixture();
        for entry in b.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap() {
            match entry["accountId"].as_str() {
                Some("trading") => entry["cash"] = json!([{"currency": "USD", "amount": "-3000", "value": -300_000}]),
                Some("broker") => entry["snapshots"][0]["cash"] = json!(-200_000),
                _ => {}
            }
        }
        let held = investments::read(&b);
        let of = |account: &str| held.iter().find(|h| h.account_id == account).unwrap();
        // Known from the month's snapshot, or from today's holdings for a month from their prices' on.
        assert_eq!((margin(of("broker"), "2025-12"), margin(of("broker"), "2026-06"), margin(of("broker"), "2026-11")), (200_000, 0, 0));
        assert_eq!((margin(of("trading"), "2026-10"), margin(of("trading"), "2026-11")), (0, 300_000));
        let report = reports::calculate(&b, &fixture_range()).unwrap();
        let owed = |account: &str, amount: i64| BTreeMap::from([(account.to_string(), amount)]);
        assert_eq!((&report.opening_margin, &report.months[9].margin, &report.months[10].margin), (&owed("broker", 200_000), &BTreeMap::new(), &owed("trading", 300_000)));
        // The loan is owed and what it bought is owned: both sides are larger and net worth is the same.
        let (was, now) = (&plain.months[10], &report.months[10]);
        assert_eq!((now.assets, now.debt, now.net_worth, &now.accounts), (was.assets + 300_000, was.debt + 300_000, was.net_worth, &was.accounts));
        for (was, now) in plain.months.iter().zip(&report.months).take(10) {
            assert_eq!((now.assets, now.debt, now.net_worth), (was.assets, was.debt, was.net_worth), "{}", now.month);
        }
        // An account left out of net worth, or out of the report, adds to neither side.
        let chosen = reports::calculate(&b, &range("2026-01", "2026-11", &["broker"])).unwrap();
        assert!(chosen.months[10].margin.is_empty());
        b.accounts[3].extra.insert("netWorth".into(), json!(false));
        let left_out = reports::calculate(&b, &fixture_range()).unwrap();
        assert_eq!((left_out.months[10].margin.len(), left_out.months[10].debt), (0, plain.months[10].debt));
    }

    #[test]
    fn a_balance_is_split_by_what_it_was_in_only_where_that_was_kept() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        let ledger = reports::calculate(&b, &fixture_range()).unwrap();
        let sum = |parts: &Parts| parts.by_kind.iter().map(|k| k.value).sum::<i64>() + parts.cash + parts.accrued + parts.rest;
        // Whatever a split is from, it adds up to the account's balance at that month's end.
        for account in &report.accounts {
            if let Some(parts) = &account.start_parts {
                assert_eq!((parts.month.as_str(), sum(parts)), ("2025-12", ledger.opening_accounts[&account.account_id]), "{}", account.account_id);
            }
            let parts = account.end_parts.as_ref().unwrap();
            assert_eq!((parts.month.as_str(), sum(parts)), ("2026-11", ledger.months[10].accounts[&account.account_id]), "{}", account.account_id);
        }
        let kinds = |parts: &Parts| parts.by_kind.iter().map(|k| (k.key.as_str().to_owned(), k.value)).collect::<Vec<_>>();
        let (broker, pension, trading, euro) = (&report.accounts[0], &report.accounts[1], &report.accounts[2], &report.accounts[3]);
        // Long term has the snapshot kept at the end of December, and November's.
        let start = broker.start_parts.as_ref().unwrap();
        assert_eq!((start.as_of.as_str(), kinds(start), start.cash, start.accrued, start.rest), ("2025-12-31", vec![("Stocks".to_string(), 3_250_000), ("Bonds".into(), 500_000)], 340_000, 10_000, 0));
        let end = broker.end_parts.as_ref().unwrap();
        assert_eq!((end.as_of.as_str(), kinds(end), end.cash, end.accrued, end.rest), ("2026-11-17", vec![("Funds".to_string(), 3_200_000), ("Stocks".to_string(), 900_000), ("Bonds".into(), 800_000), ("Options".into(), -50_000)], 437_500, 12_500, 0));
        // A typed value breaks nothing down: all of it is the rest.
        let typed = pension.start_parts.as_ref().unwrap();
        assert_eq!((kinds(typed), typed.cash, typed.rest), (vec![], 0, 2_000_000));
        // An account that wasn't there at the start has no start to split.
        assert_eq!((&trading.start_parts, &euro.start_parts), (&None, &None));
        // No snapshot for November: what Trading holds now, from the prices in hand.
        let now = trading.end_parts.as_ref().unwrap();
        assert_eq!((now.as_of.as_str(), kinds(now), now.cash, now.rest), ("2026-11-17", vec![("Funds".to_string(), 700_000), ("Stocks".to_string(), 430_000)], 120_000, 0));
        // The euro account's prices are October's: what the balance moved by since is the rest.
        let since = euro.end_parts.as_ref().unwrap();
        assert_eq!(since.moved, 20_000);
        let dec = portfolio_on(&b, &range("2026-12", "2026-12", &["euro"]), Some("2026-11-04")).unwrap();
        assert_eq!(dec.accounts[0].start_parts.as_ref().unwrap().moved, 20_000);
        assert_eq!(dec.allocation.reconcile[0].moved, 0);
        assert_eq!((since.as_of.as_str(), kinds(since), since.cash, since.rest), ("2026-10-30", vec![("Funds".to_string(), 1_144_000), ("Bonds".into(), 335_500)], 27_500, 20_000));
        // Without the snapshot, what Long term held in December isn't known, and a range ending
        // in a month before the prices with none can't be split either.
        let mut bare = b.clone();
        let entry = bare.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap().iter_mut().find(|e| e["accountId"] == "broker").unwrap();
        entry.as_object_mut().unwrap().remove("snapshots");
        let unknown = portfolio(&bare, &fixture_range()).unwrap();
        assert_eq!((&unknown.accounts[0].start_parts, unknown.accounts[0].end_parts.is_some(), unknown.accounts[0].start), (&None, true, 4_100_000));
        let past = portfolio(&b, &range("2026-01", "2026-07", &[])).unwrap();
        assert_eq!((past.accounts[0].start_parts.is_some(), &past.accounts[0].end_parts, &past.accounts[3].end_parts), (true, &None, &None));
        // A month a snapshot was kept for is split from it, though the prices have moved on.
        let june = portfolio(&b, &range("2026-01", "2026-06", &[])).unwrap();
        assert_eq!(june.accounts[1].end_parts.as_ref().map(|p| (p.as_of.as_str(), p.rest)), Some(("2026-06-30", 2_150_000)));
        let february = portfolio(&b, &range("2026-02", "2026-02", &[])).unwrap();
        assert_eq!(february.accounts[3].end_parts.as_ref().map(|p| (p.as_of.as_str(), kinds(p), p.cash, p.rest)), Some(("2026-02-27", vec![("Funds".to_string(), 990_000), ("Bonds".into(), 330_000)], 55_000, 0)));
    }

    #[test]
    fn income_is_the_months_of_the_range_from_the_accounts_that_report_it() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        let income = &report.income;
        // December 2025's dividend is before the range.
        assert_eq!((income.dividends, income.interest, income.tax, income.fees, income.other), (9_200, 800, -1_380, -1_000, 0));
        assert_eq!(income.months.len(), 11);
        assert_eq!(income.months.iter().filter(|m| m.dividends != 0 || m.interest != 0).map(|m| (m.month.as_str(), m.dividends, m.interest, m.tax, m.fees)).collect::<Vec<_>>(), vec![
            ("2026-03", 4_000, 0, -600, 0), ("2026-06", 4_500, 0, -675, 0), ("2026-09", 0, 800, 0, -1_000), ("2026-10", 700, 0, -105, 0),
        ]);
        assert_eq!((income.reporting.as_slice(), income.silent.as_slice()), (&["broker".to_string(), "trading".into()][..], &["pension".to_string(), "euro".into()][..]));
        // A statement's commissions as one figure, for the account whose trades aren't known by month.
        assert_eq!(income.commissions.iter().map(|c| (c.account_id.as_str(), c.amount)).collect::<Vec<_>>(), vec![("broker", -2_350)]);
        // The same by account: a row for each that reports, in that order, adding up to the totals.
        assert_eq!(income.by_account.iter().map(|a| (a.account_id.as_str(), a.dividends, a.interest, a.tax, a.fees, a.other)).collect::<Vec<_>>(), vec![
            ("broker", 8_500, 800, -1_275, -1_000, 0), ("trading", 700, 0, -105, 0, 0),
        ]);
        // With each one's commissions: Long term's statement gives one figure, Trading's are its months'.
        assert_eq!(income.by_account.iter().map(|a| a.commissions).collect::<Vec<_>>(), [Some(-2_350), Some(-420)]);
        assert_eq!(income.by_account.iter().map(|a| a.account_id.clone()).collect::<Vec<_>>(), income.reporting);
        for narrowed in [fixture_range(), range("2026-04", "2026-09", &[]), range("2025-06", "2026-12", &["broker"]), range("2026-01", "2026-02", &[])] {
            let income = portfolio(&b, &narrowed).unwrap().income;
            let sum = |of: fn(&AccountIncome) -> i64| income.by_account.iter().map(of).sum::<i64>();
            assert_eq!((sum(|a| a.dividends), sum(|a| a.interest), sum(|a| a.tax), sum(|a| a.fees), sum(|a| a.other)), (income.dividends, income.interest, income.tax, income.fees, income.other));
            assert_eq!(income.by_account.len(), income.reporting.len());
            // Their commissions are the months' own and the statements' single figures together.
            let by_month: i64 = income.months.iter().filter_map(|m| m.commissions).sum();
            let listed: i64 = income.commissions.iter().map(|c| c.amount).sum();
            assert_eq!(income.by_account.iter().filter_map(|a| a.commissions).sum::<i64>(), by_month + listed);
        }
        // Against the two broker accounts' average value at the months' ends.
        let average = (4_180_000 + 4_750_000 + 4_700_000 + 4_560_000 + 4_640_000 + 4_700_000 + 4_820_000 + 5_820_000 + 5_960_000 + 6_180_000 + 6_550_000) as f64 / 11.0;
        assert!(close(income.yielded, 10_000.0 / average));
        // An account typed as an investment that nothing fills is named, and no part of the sums.
        assert_eq!(report.unfilled, vec!["old".to_string()]);
        // Accounts that report none have no yield to give.
        assert_eq!(portfolio(&b, &range("2026-01", "2026-11", &["pension", "euro"])).unwrap().income.yielded, None);
        // A budget without holdings has an empty report.
        let none = portfolio(&crate::test_support::sample(), &fixture_range()).unwrap();
        assert_eq!((none.accounts.len(), none.months.len(), none.total.end, none.total.rate, none.allocation.total, none.holdings.len()), (0, 11, 0, None, 0, 0));
        assert!(portfolio(&b, &range("2026-13", "2026-11", &[])).is_err() && portfolio(&b, &range("2026-11", "2026-01", &[])).is_err());
    }

    #[test]
    fn what_trades_realised_and_cost_and_dividends_by_holding_are_given_where_statements_list_them() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        // Only Trading's statements list its trades: the others have no figure, and the whole has Trading's.
        assert_eq!(report.accounts.iter().map(|a| a.realised).collect::<Vec<_>>(), vec![None, None, Some(17_000), None]);
        assert_eq!(report.total.realised, Some(17_000));
        // By month from the first month a statement listed them for; a month with trades that closed nothing is 0.
        let known = [None, None, None, None, None, None, None, Some(0), Some(-8_000), Some(25_000), Some(0)];
        assert_eq!(report.months.iter().map(|m| m.realised).collect::<Vec<_>>(), known);
        assert_eq!(report.income.months.iter().map(|m| m.commissions).collect::<Vec<_>>(), [None, None, None, None, None, None, None, Some(-120), Some(-60), Some(-150), Some(-90)]);
        // Realised gains are a part of the gain, which is as it was.
        assert_eq!((report.total.gain, report.months[9].gain), (1_022_000, 242_000));
        // Dividends by holding, largest first, with today's value across the accounts where
        // it is still held and the dividends as a share of it.
        let rows: Vec<(&str, &str, i64, i64, Option<i64>)> = report.income.by_holding.iter().map(|h| (h.key.as_str(), h.name.as_str(), h.dividends, h.tax, h.value)).collect();
        assert_eq!(rows, vec![
            ("IE00BK5BQT80", "World fund", 400, -60, Some(3_900_000)),
            ("US5949181045", "Microsoft", 200, -30, Some(430_000)),
            ("US67066G1040", "Nvidia", 100, -15, None),
        ]);
        assert!(close(report.income.by_holding[0].yielded, 400.0 / 3_900_000.0) && report.income.by_holding[2].yielded.is_none());
        // A holding's key is the one it has among the holdings.
        assert_eq!(report.holdings[0].key, report.income.by_holding[0].key);
        // A range outside the months listed knows nothing of trades, and has no dividends to list.
        let spring = portfolio(&b, &range("2026-01", "2026-06", &[])).unwrap();
        assert_eq!((spring.total.realised, spring.months.iter().all(|m| m.realised.is_none()), spring.income.months.iter().all(|m| m.commissions.is_none()), spring.income.by_holding.len()), (None, true, true, 0));
        // Trading's trades are still known by month, so its statement's one figure stays out
        // and it has no commissions for months before the first one listed.
        assert_eq!(spring.income.commissions.iter().map(|c| c.account_id.as_str()).collect::<Vec<_>>(), ["broker"]);
        assert_eq!(spring.income.by_account.iter().map(|a| a.commissions).collect::<Vec<_>>(), [Some(-2_350), None]);
        // A statement whose period is outside the range gives no figure for it.
        assert_eq!(portfolio(&b, &range("2025-01", "2025-10", &[])).unwrap().income.by_account.iter().map(|a| a.commissions).collect::<Vec<_>>(), [None, None]);
        // Accounts whose statements list no trades: nothing is known, and each statement's commissions are listed.
        let others = portfolio(&b, &range("2026-01", "2026-11", &["broker", "pension", "euro"])).unwrap();
        assert_eq!((others.total.realised, others.accounts.iter().all(|a| a.realised.is_none()), others.months.iter().all(|m| m.realised.is_none())), (None, true, true));
        assert!(others.income.months.iter().all(|m| m.commissions.is_none()) && others.income.by_holding.is_empty() && others.income.commissions.len() == 1);
        // On the wire: null where unknown.
        let read = serde_json::to_value(&report).unwrap();
        assert_eq!((read["accounts"][0]["realised"].is_null(), read["months"][0]["realised"].is_null(), read["months"][9]["realised"].as_i64(), read["total"]["realised"].as_i64()), (true, true, Some(25_000), Some(17_000)));
        assert_eq!((read["income"]["months"][0]["commissions"].is_null(), read["income"]["months"][9]["commissions"].as_i64()), (true, Some(-150)));
        assert_eq!((read["income"]["byHolding"][2]["value"].is_null(), read["income"]["byHolding"][2]["yield"].is_null(), read["income"]["byHolding"][0]["yield"].is_f64()), (true, true, true));
        // From a statement itself: the sample with trades, read and brought in.
        let mut own = crate::test_support::sample();
        own.currency = "USD".into();
        own.accounts.push(serde_json::from_value(json!({"id": "broker", "name": "Broker", "kind": "tracking", "openingBalance": 0, "archived": false})).unwrap());
        let traded = crate::flex::parse(&crate::flex::tests::with_trades()).unwrap().accounts.remove(0);
        let own = investments::apply(own, "broker", &traded, None).unwrap();
        let autumn = portfolio(&own, &range("2026-08", "2026-11", &[])).unwrap();
        assert_eq!(autumn.months.iter().map(|m| m.realised).collect::<Vec<_>>(), [None, Some(0), Some(49_875), Some(0)]);
        assert_eq!((autumn.total.realised, autumn.income.months[2].commissions, autumn.income.months[3].commissions, autumn.income.commissions.len()), (Some(49_875), Some(-250), Some(-200), 0));
        assert_eq!(autumn.income.by_holding.iter().map(|h| (h.symbol.as_str(), h.dividends, h.tax, h.value)).collect::<Vec<_>>(), vec![
            ("2222", 2_667, -133, Some(288_000)), ("AAPL", 650, -98, Some(580_000)), ("MSFT", 300, 0, None),
        ]);
        // The sample as it is lists no trades: nothing is known of them, and its commissions are the statement's.
        let mut plain = crate::test_support::sample();
        plain.currency = "USD".into();
        plain.accounts.push(serde_json::from_value(json!({"id": "broker", "name": "Broker", "kind": "tracking", "openingBalance": 0, "archived": false})).unwrap());
        let statement = crate::flex::parse(crate::test_support::FLEX_SAMPLE).unwrap().accounts.remove(0);
        let quiet = portfolio(&investments::apply(plain, "broker", &statement, None).unwrap(), &range("2026-08", "2026-11", &[])).unwrap();
        assert_eq!((quiet.total.realised, quiet.accounts[0].realised, quiet.income.commissions.len()), (None, None, 1));
        assert!(quiet.months.iter().all(|m| m.realised.is_none()) && quiet.income.months.iter().all(|m| m.commissions.is_none()));
    }

    #[test]
    fn net_worths_change_is_what_markets_did_and_everything_else() {
        let b = fixture();
        let report = reports::calculate(&b, &fixture_range()).unwrap();
        let mut before: i64 = report.opening_accounts.values().sum();
        for month in &report.months {
            // The market's part is the accounts' market changes; the rest is every other line
            // that isn't money moving between two accounts.
            assert_eq!(month.market, INVESTED.iter().map(|account| changes(&b, account, &month.month)).sum::<i64>(), "{}", month.month);
            let rest: i64 = b.transactions.iter().filter(|t| t.date.starts_with(&month.month) && t.transfer_account_id.is_none() && !investments::market_change(t)).map(|t| t.amount).sum();
            assert_eq!(month.net_worth - before, month.market + rest, "{}", month.month);
            before = month.net_worth;
        }
        let of = |report: &reports::Report, month: &str| report.months.iter().find(|m| m.month == month).map(|m| m.market);
        // October: the three accounts valued that month gained 2,420.00 and 300.00 went on groceries.
        assert_eq!((of(&report, "2026-10"), report.months[9].net_worth - report.months[8].net_worth), (Some(242_000), 212_000));
        // The euro account joining in February is not the market's doing.
        assert_eq!((of(&report, "2026-02"), report.months[1].net_worth - report.months[0].net_worth), (Some(70_000), 1_445_000));
        // It matches the investments report's gain month by month.
        let invested = portfolio(&b, &fixture_range()).unwrap();
        assert_eq!(report.months.iter().map(|m| m.market).collect::<Vec<_>>(), invested.months.iter().map(|m| m.gain).collect::<Vec<_>>());
        // Only the accounts the filter includes, and only ones that count in net worth.
        assert_eq!(of(&reports::calculate(&b, &range("2026-01", "2026-11", &["checking", "trading"])).unwrap(), "2026-10"), Some(50_000));
        let mut left_out = b.clone();
        left_out.accounts[1].extra.insert("netWorth".into(), json!(false));
        assert_eq!(of(&reports::calculate(&left_out, &fixture_range()).unwrap(), "2026-10"), Some(72_000));
        // A budget without investments has no market figure in any month.
        let mut plain = crate::test_support::sample();
        plain.transactions.push(crate::test_support::purchase());
        assert!(reports::calculate(&plain, &range("2026-10", "2026-10", &[])).unwrap().months.iter().all(|m| m.market == 0));
    }

    #[test]
    fn the_report_is_read_as_a_command_and_exported_with_its_holdings_and_income() {
        let b = fixture();
        let params = json!({"from": "2026-01", "to": "2026-11", "accountIds": []});
        let read = crate::commands::read(&b, "investmentsReport", &params).unwrap();
        assert_eq!(read, serde_json::to_value(portfolio(&b, &fixture_range()).unwrap()).unwrap());
        assert_eq!((read["total"]["put"].as_i64(), read["months"][1]["byAccount"]["euro"].as_i64(), read["accounts"][2]["startParts"].is_null()), (Some(3_255_000), Some(1_375_000), true));
        assert_eq!((read["accounts"][0]["endParts"]["byKind"][0]["key"].as_str(), read["accounts"][0]["estimatedDays"].as_i64(), read["income"]["yield"].is_f64()), (Some("Funds"), Some(1), true));
        assert_eq!((read["allocation"]["topFiveShare"].is_f64(), read["holdings"][0]["one"].as_str(), read["total"]["yearly"].is_null()), (true, Some("Fund"), true));
        assert!(crate::commands::read(&b, "investmentsReport", &json!({"from": "2026-01"})).is_err());
        let file = crate::commands::read(&b, "investmentsCsv", &params).unwrap();
        let lines: Vec<&str> = file.as_str().unwrap().lines().collect();
        assert_eq!(lines[0], "Month,Value,Net contributions,Gain,Realized gain,Long term,Pension,Trading,Euro funds");
        // An account's column is empty until it joins, and what trades realised where no statement listed them.
        assert_eq!((lines[1], lines[11]), ("2026-01,61800.00,0.00,800.00,,41800.00,20000.00,,", "2026-11,103770.00,1700.00,3700.00,0.00,53000.00,23000.00,12500.00,15270.00"));
        assert_eq!(&lines[12..15], [",,,", "Holding,Symbol,Asset class,Currency,Value,Cost,Unrealized gain,Weight,Accounts", "World fund,VWRA,Funds,USD,39000.00,33500.00,5500.00,37.5%,\"Long term, Trading\""]);
        assert_eq!(&lines[21..24], [",,,", "Month,Dividends,Interest,Tax,Fees,Other,Commissions", "2026-01,0.00,0.00,0.00,0.00,0.00,"]);
        assert_eq!((lines[25], lines[32]), ("2026-03,40.00,0.00,-6.00,0.00,0.00,", "2026-10,7.00,0.00,-1.05,0.00,0.00,-1.50"));
        assert_eq!(&lines[34..38], [",,,", "Account,Dividends,Interest,Tax,Fees,Other,Commissions", "Long term,85.00,8.00,-12.75,-10.00,0.00,-23.50", "Trading,7.00,0.00,-1.05,0.00,0.00,-4.20"]);
        assert_eq!(&lines[38..], [",,,", "Holding,Symbol,Dividends,Tax,Value,Yield", "World fund,VWRA,4.00,-0.60,39000.00,0.01%", "Microsoft,MSFT,2.00,-0.30,4300.00,0.05%", "Nvidia,NVDA,1.00,-0.15,,"]);
        // A budget whose statements list no trades has neither column.
        let mut quiet = b.clone();
        for entry in quiet.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap() {
            entry.as_object_mut().unwrap().retain(|key, _| key != "trades" && key != "incomeBy");
        }
        let file = crate::commands::read(&quiet, "investmentsCsv", &params).unwrap();
        let lines: Vec<&str> = file.as_str().unwrap().lines().collect();
        assert_eq!((lines[0], lines[22], lines.len()), ("Month,Value,Net contributions,Gain,Long term,Pension,Trading,Euro funds", "Month,Dividends,Interest,Tax,Fees,Other", 38));
    }

    /// The fixture the desktop's, Android's and iPhone's report tests build their view models
    /// from: the budget with the filter, and the report the engine gives for them. Run with
    /// UPDATE_INVESTMENTS_FIXTURE=1 to write both again after a change that is meant.
    #[test]
    fn the_shared_fixture_is_this_budget_and_the_engines_report_for_it() {
        let dir = format!("{}/../../shared/fixtures", env!("CARGO_MANIFEST_DIR"));
        let (given, expected) = (format!("{dir}/investments-report.json"), format!("{dir}/investments-report-expected.json"));
        let filter = json!({"from": "2026-01", "to": "2026-11", "accountIds": [], "today": "2026-11-17"});
        let report = serde_json::to_value(portfolio_on(&fixture(), &fixture_range(), filter["today"].as_str()).unwrap()).unwrap();
        if std::env::var("UPDATE_INVESTMENTS_FIXTURE").is_ok() {
            let whole = json!({"fixtureNotice": "Synthetic data only; no real account or person. The engine's investmentsReport for this budget and filter is investments-report-expected.json.", "filter": filter, "budget": fixture()});
            std::fs::write(&given, format!("{}\n", serde_json::to_string_pretty(&whole).unwrap())).unwrap();
            std::fs::write(&expected, format!("{}\n", serde_json::to_string_pretty(&report).unwrap())).unwrap();
            return;
        }
        let read = |path: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e} (run with UPDATE_INVESTMENTS_FIXTURE=1)"))).unwrap()
        };
        let kept = read(&given);
        assert_eq!(kept["filter"], filter);
        assert_eq!(kept["budget"], serde_json::to_value(fixture()).unwrap(), "the fixture's budget changed: run with UPDATE_INVESTMENTS_FIXTURE=1");
        // What the apps do with it: the budget as saved, through the read command.
        let budget: Budget = serde_json::from_value(kept["budget"].clone()).unwrap();
        let answered = crate::commands::read(&budget, "investmentsReport", &kept["filter"]).unwrap();
        assert_eq!(answered, report);
        assert!(same(&answered, &read(&expected)), "the report changed: run with UPDATE_INVESTMENTS_FIXTURE=1\n{answered:#}");
    }
    /// Whether two JSON values say the same, a fraction to twelve places: one read back from a
    /// file can differ from the one written in its last digit.
    fn same(a: &serde_json::Value, b: &serde_json::Value) -> bool {
        use serde_json::Value::{Array, Number, Object};
        match (a, b) {
            (Number(x), Number(y)) if x.is_f64() || y.is_f64() => x.as_f64().zip(y.as_f64()).is_some_and(|(x, y)| (x - y).abs() < 1e-12),
            (Array(x), Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
            (Object(x), Object(y)) => x.len() == y.len() && x.iter().all(|(key, x)| y.get(key).is_some_and(|y| same(x, y))),
            _ => a == b,
        }
    }

    #[test]
    fn weights_keep_offsets_and_margin_separate_in_every_breakdown() {
        let mut b = fixture();
        let broker = b
            .extra
            .get_mut(investments::KEY)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|h| h["accountId"] == "broker")
            .unwrap();
        // Offset SAR exactly and borrow more USD than the remaining broker cash.
        broker["cash"].as_array_mut().unwrap().extend([
            json!({"currency":"SAR","value":-37_500,"amount":"-1406.25"}),
            json!({"currency":"USD","value":-500_000,"amount":"-5000"}),
        ]);
        broker["total"] = json!(4_762_500);
        let a = portfolio(&b, &fixture_range()).unwrap().allocation;
        assert_eq!(
            (a.net, a.margin, a.short_value),
            (9_819_500, 100_000, 50_000)
        );
        assert_eq!((a.total, a.positive_total), (10_407_000, 10_407_000));
        for parts in [&a.by_account, &a.by_kind, &a.by_currency, &a.by_instrument] {
            assert_eq!(parts.iter().map(|p| p.positive).sum::<i64>(), a.total);
            assert_eq!(parts.iter().map(|p| p.value).sum::<i64>(), a.net);
            for p in parts {
                assert_eq!(p.value, p.positive + p.negative);
                assert_eq!(p.share, p.positive as f64 / a.total as f64);
            }
        }
        let sar = a.by_currency.iter().find(|p| p.key == "SAR").unwrap();
        assert_eq!(
            (sar.value, sar.positive, sar.negative),
            (0, 37_500, -37_500)
        );
        assert_eq!(sar.amount, Some(Some("0.00".into())));
        assert_eq!(a.by_account[0].positive, 5_350_000);
        assert_eq!(
            a.by_instrument
                .iter()
                .find(|p| p.key == "Cash")
                .unwrap()
                .positive,
            585_000
        );
    }

    #[test]
    fn a_short_only_account_has_no_ring_and_a_long_with_a_short_uses_the_gross_basis() {
        let mut b = fixture();
        let broker = b
            .extra
            .get_mut(investments::KEY)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|h| h["accountId"] == "broker")
            .unwrap();
        broker["positions"]
            .as_array_mut()
            .unwrap()
            .retain(|p| p["value"].as_i64().unwrap() < 0);
        broker["cash"] = json!([]);
        broker["other"] = json!(0);
        broker["total"] = json!(-50_000);
        let a = portfolio(&b, &range("2026-01", "2026-11", &["broker"]))
            .unwrap()
            .allocation;
        assert_eq!(
            (
                a.total,
                a.positive_total,
                a.net,
                a.largest_share,
                a.top_five_share
            ),
            (0, 0, -50_000, None, None)
        );
        for parts in [&a.by_kind, &a.by_account, &a.by_currency, &a.by_instrument] {
            assert_eq!(
                (parts.len(), parts[0].value, parts[0].share),
                (1, -50_000, 0.0)
            );
        }
        let full = fixture();
        let account = page(&full, "broker").unwrap();
        assert!(close(
            Some(account.biggest.unwrap().rate),
            3_200_000.0 / 5_350_000.0
        ));
        assert_eq!(
            account
                .totals
                .by_instrument
                .iter()
                .map(|p| p.value)
                .sum::<i64>(),
            5_300_000
        );
    }

    #[test]
    fn lots_merge_once_per_account_before_rounding_and_keep_unknown_costs_unknown() {
        let mut b = fixture();
        let broker = b
            .extra
            .get_mut(investments::KEY)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|h| h["accountId"] == "broker")
            .unwrap();
        let positions = broker["positions"].as_array_mut().unwrap();
        let first = positions
            .iter_mut()
            .find(|p| p["symbol"] == "VWRA")
            .unwrap();
        first["amount"] = json!("32000.004");
        let mut second = first.clone();
        second["value"] = json!(100);
        second["amount"] = json!("1.004");
        second["cost"] = json!(60);
        second["gain"] = json!(40);
        positions.push(second);
        let report = portfolio(&b, &fixture_range()).unwrap();
        let h = &report.holdings[0];
        assert_eq!(h.by_account.len(), 2);
        let own = &h.by_account[0];
        assert_eq!(
            (own.value, own.cost, own.gain),
            (3_200_100, Some(2_700_060), Some(500_040))
        );
        assert_eq!(own.amount.as_deref(), Some("32001.01"));
        assert_eq!(h.amount.as_deref(), Some("39001.01"));
        assert_eq!(
            report
                .allocation
                .by_instrument
                .iter()
                .find(|p| p.key == "Difference")
                .unwrap()
                .value,
            -100
        );
        let broker = b
            .extra
            .get_mut(investments::KEY)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|h| h["accountId"] == "broker")
            .unwrap();
        broker["positions"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["cost"] = json!(null);
        let h = &portfolio(&b, &fixture_range()).unwrap().holdings[0];
        assert_eq!(h.by_account[0].gain, None);
        assert!(h.by_account[1].gain.is_some());
        assert_eq!(
            (h.by_account[0].cost, h.cost, h.gain, h.rate),
            (None, None, None, None)
        );
    }

    #[test]
    fn current_ledger_and_transfer_evidence_stop_on_the_readers_day() {
        let mut b = fixture();
        let f = range("2026-01", "2026-03", &["euro"]);
        let on = |b: &Budget, day| portfolio_on(b, &f, Some(day)).unwrap().allocation;
        let before = on(&b, "2026-11-04");
        assert_eq!((before.balance, before.reconcile[0].moved), (1_507_000, 0));
        let after = on(&b, "2026-11-05");
        assert_eq!(after.balance_on, "2026-11-05");
        assert_eq!(
            after.reconcile,
            vec![Reconciled {
                account_id: "euro".into(),
                as_of: "2026-10-30".into(),
                statement: 1_507_000,
                ledger: 1_527_000,
                moved: 20_000,
                difference: 0,
            }]
        );
        let mut transfer = b
            .transactions
            .iter()
            .find(|t| t.date == "2026-11-05")
            .unwrap()
            .clone();
        transfer.id = "later-transfer".into();
        transfer.date = "2026-11-18".into();
        b.transactions.push(transfer);
        let mut change = b
            .transactions
            .iter()
            .find(|t| t.account_id == "euro" && investments::market_change(t))
            .unwrap()
            .clone();
        change.id = "unexplained".into();
        change.amount = 500;
        change.splits[0].amount = 500;
        change.date = "2026-11-06".into();
        b.transactions.push(change);
        let now = on(&b, "2026-11-17");
        assert_eq!((now.balance, now.reconcile[0].moved), (1_527_500, 20_000));
        assert_eq!(on(&b, "2026-11-18").reconcile[0].moved, 40_000);
        assert!(portfolio_on(&b, &f, Some("2026-02-30")).is_err());
    }

    #[test]
    fn each_pin_ties_to_the_same_report_cut_off_at_that_month() {
        let b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        for m in &report.months {
            let partial = portfolio_on(&b, &range("2026-01", &m.month, &[]), Some("2026-11-17")).unwrap();
            assert_eq!(partial.total.rate, m.rate);
            assert_eq!(partial.allocation.balance, 10_377_000);
            assert_eq!(m.split.len(), m.by_account.len());
            for (id, s) in &m.split { assert_eq!(s.start + s.put + s.gain, m.by_account[id]); }
            assert_eq!(m.split.values().map(|s| s.put).sum::<i64>(), m.put);
            assert_eq!(m.split.values().map(|s| s.gain).sum::<i64>(), m.gain);
        }
        assert_eq!(report.months[7].split["broker"].gain, -30_000);
        assert_eq!(report.months[7].split["trading"].gain, 30_000);
        let a = report.allocation;
        // Margin and short_value are magnitudes. Both are already in net.
        assert_eq!((a.net, a.positive_total, a.short_value, a.margin), (10_357_000, 10_407_000, 50_000, 0));
        assert_eq!(report.income.untied, 8500);
        assert_eq!(report.holdings[0].by_account[1].value, 700_000);
    }

    #[test]
    fn older_snapshots_are_not_reclassified_and_costs_require_full_coverage() {
        let file: serde_json::Value = serde_json::from_str(include_str!("../../../shared/fixtures/investments-report-legacy.json")).unwrap();
        let mut b: Budget = serde_json::from_value(file["budget"].clone()).unwrap();
        let trading = b.extra.get_mut(investments::KEY).unwrap().as_array_mut().unwrap().iter_mut().find(|h| h["accountId"]=="trading").unwrap();
        trading["positions"][0]["cost"] = json!(null);
        trading["income"] = json!([]);
        let r = portfolio(&b, &fixture_range()).unwrap();
        let h = &r.holdings[0];
        assert_eq!((h.value, h.cost, h.gain, h.rate), (3_900_000, None, None, None));
        assert_eq!(h.by_account[0].cost, Some(2_700_000));
        assert_eq!(r.income.by_account[1].commissions, Some(-420));
        assert!(!r.income.by_account[1].income_reported);
        assert_eq!(r.income.by_account[1].untied, 0);
        assert!(!r.income.silent.contains(&"trading".into()));
        assert!(!r.accounts[0].start_parts.as_ref().unwrap().funds);
        assert!(r.accounts[0].end_parts.as_ref().unwrap().funds);
    }

    #[test]
    fn the_account_page_gives_its_shares_card_gain_rebased_periods_and_what_it_earned_and_paid() {
        let b = fixture();
        for account in ["broker", "pension", "trading", "euro"] {
            let p = page(&b, account).unwrap();
            // The card's gain is the "all" period's, and it is what the market changes written for the account add up to.
            let changes: i64 = b.transactions.iter().filter(|t| t.account_id == account && investments::market_change(t)).map(|t| t.amount).sum();
            assert_eq!(p.gain, Some(changes), "{account}");
            // Each period's gains start at nothing on its first day and end at its gain.
            for period in &p.periods {
                assert_eq!((period.did.gains.first().copied(), period.did.gains.last().copied()), (Some(0), Some(period.did.gain)), "{account} {}", period.period);
            }
            assert_eq!(p.positive, p.totals.by_kind.iter().map(|part| part.positive).sum::<i64>());
        }
        let p = page(&b, "broker").unwrap();
        let cash = p.totals.by_kind.iter().find(|part| part.key == "Cash").unwrap().positive;
        assert!(close(p.cash_share, cash as f64 / p.positive as f64));
        assert!(close(p.accrued_share, p.accrued as f64 / p.positive as f64) && p.accrued > 0);
        let read = crate::commands::read(&b, "investmentPage", &json!({"accountId": "broker"})).unwrap();
        assert_eq!(read["periods"][4]["gains"].as_array().unwrap().len(), read["days"].as_array().unwrap().len());
        // Dividends and interest against fees, tax and the statement's commissions.
        let paid = p.earned.unwrap();
        assert_eq!(paid.income, paid.dividends + paid.interest);
        assert_eq!(paid.costs, paid.fees + paid.tax - 2_350);
        assert!(close(paid.costs_share, paid.costs as f64 / p.total as f64));
        assert_eq!(read["earned"]["incomeShare"].as_f64(), paid.income_share);
    }

    #[test]
    fn the_report_adds_up_income_and_costs_by_month_and_account_and_its_put_in_line() {
        let r = portfolio_on(&fixture(), &fixture_range(), Some("2026-11-17")).unwrap();
        let i = &r.income;
        // Commissions known by the month count; Long term's statement figure, over its own dates, is beside them.
        assert_eq!((i.earned, i.commissions_by_month, i.costs), (i.dividends + i.interest, Some(-420), i.tax + i.fees - 420));
        assert_eq!(i.commissions.iter().map(|c| c.amount).collect::<Vec<_>>(), [-2_350]);
        assert_eq!(i.net, i.earned + i.costs + i.other);
        assert_eq!(i.months.iter().map(|m| m.net).sum::<i64>(), i.net);
        assert_eq!(i.by_account.iter().map(|a| a.net).sum::<i64>(), i.net);
        let long_term = &i.by_account[0];
        assert_eq!((long_term.commissions, long_term.costs), (Some(-2_350), long_term.tax + long_term.fees));
        for m in &i.months {
            assert_eq!((m.earned, m.costs), (m.dividends + m.interest, m.tax + m.fees + m.commissions.unwrap_or(0)));
        }
        // Each holding's dividends month by month, with the month's yield on today's value.
        let world = i.by_holding.iter().find(|h| h.symbol == "VWRA").unwrap();
        assert_eq!(world.by_month.iter().map(|m| (m.month.as_str(), m.dividends, m.tax)).collect::<Vec<_>>(), [("2026-10", 400, -60)]);
        assert!(close(world.by_month[0].yielded, 400.0 / world.value.unwrap() as f64));
        // Money put in by each month's end, from the start: the value less the gain so far.
        let mut put = r.total.start;
        let mut gained = 0;
        for m in &r.months {
            put += m.put;
            gained += m.gain;
            assert_eq!((m.put_in, m.cumulative_gain), (put, gained));
            assert_eq!(m.put_in, m.value - m.cumulative_gain, "{}", m.month);
            assert_eq!(m.start, m.value - m.gain - m.put);
        }
        // The kinds as the reports show them, and cash's share.
        let a = &r.allocation;
        assert_eq!(a.kinds.iter().map(|k| (k.key.as_str(), k.value, k.positive)).collect::<Vec<_>>(),
            a.by_kind.iter().map(|k| (k.key.as_str(), k.value, k.positive)).collect::<Vec<_>>());
        assert!(close(a.cash_share, a.by_kind.iter().find(|k| k.key == "Cash").unwrap().positive as f64 / a.positive_total as f64));
        let piece = |kind: &str, value: i64| Component { account_id: "a".into(), holding_key: None, kind: kind.into(), instrument: kind.into(),
            currency: "USD".into(), source: "position", value };
        let kinds = shown_kinds(&[piece("Holdings", 300), piece("Other holdings", -100), piece("Stocks", 300), piece("Other holdings", 200)], 800);
        assert_eq!(kinds.iter().map(|k| (k.key.as_str(), k.value, k.positive, k.negative)).collect::<Vec<_>>(),
            [(OTHER_INVESTMENTS, 400, 500, -100), ("Stocks", 300, 300, 0)]);
        assert!(close(Some(kinds[0].share), 500.0 / 800.0));
    }

    #[test]
    fn each_accounts_part_of_a_holding_has_its_return_and_share_and_each_instrument_its_share_of_its_kind() {
        let mut b = fixture();
        let report = portfolio(&b, &fixture_range()).unwrap();
        let of = |r: &Portfolio, key: &str, account: &str| r.holdings.iter().find(|h| h.key == key).unwrap().by_account.iter().find(|p| p.account_id == account).unwrap().clone();
        // The world fund: 500.00 on 2,700.00 at Long term, of 10,407.00 held above zero.
        let fund = of(&report, "IE00BK5BQT80", "broker");
        assert!(close(fund.rate, 500_000.0 / 2_700_000.0) && close(Some(fund.share), 3_200_000.0 / 10_407_000.0));
        // A sold option's return is against what it brought in; it is no share of anything.
        let option = of(&report, "700123456", "broker");
        assert!(close(option.rate, -0.25));
        assert_eq!(option.share, 0.0);
        // No return without a cost: one not known, or nothing.
        assert_eq!(of(&report, "US91282CJZ59", "broker").rate, None);
        let trading = b.extra.get_mut(investments::KEY).and_then(|v| v.as_array_mut()).unwrap().iter_mut().find(|e| e["accountId"] == "trading").unwrap();
        trading["positions"][1]["cost"] = json!(0);
        let free = portfolio(&b, &fixture_range()).unwrap();
        assert_eq!(of(&free, "US5949181045", "trading").rate, None);
        // Each instrument's share of its kind; a part that is its own kind has none.
        let parts = &report.allocation.by_instrument;
        let share = |key: &str| parts.iter().find(|p| p.key == key).unwrap().parent_share;
        assert!(close(share("ETF"), 3_900_000.0 / 5_044_000.0) && close(share("Stock"), 1.0));
        assert_eq!((share("Cash"), share("Balance only"), share("Accrued"), share("Put option")), (None, None, None, None));
        assert!(report.allocation.by_kind.iter().all(|p| p.parent_share.is_none()));
    }
}
