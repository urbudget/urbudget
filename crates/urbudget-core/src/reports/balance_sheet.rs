//! The balance sheet (`balanceSheet`): what is owned and what is owed at the start and the end of
//! a report's range, worked out once so every app lists the same lines and only names them.
//!
//! What is owned goes by what the money is in: an account with holdings is spread over the kinds
//! it holds, its cash and its accrued income, with whatever its balance has moved since its
//! prices as a last line, so its lines always add up to it. What is owed goes by account type.
//! What an investment account borrowed from its broker is a line of its own among the debts. The
//! balance decides the side, as it does for net worth: an overdrawn bank account is owed and a
//! card in credit is owned, but an account short a holding stays among what is owned. The totals
//! come from the accounts' balances and margin, so spreading an account never moves them.
use super::{calculate_on, Filter};
use crate::accounts::{account_type, is_liability};
use crate::domain::{Account, AccountKind, Budget};
use crate::investment_stats::{self, AccountSpan, Merged, Parts, Portfolio, OTHER_INVESTMENTS};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// The kinds of holding with a section of their own, as the engine names them
/// (`investment_stats::kind`), in the statement's order. Any other kind is Other investments.
pub const KINDS: [&str; 9] = ["Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs"];
/// The sections in the statement's order: the kinds by the engine's names, the rest by keys the
/// apps name. The last of each side holds accounts on the other side of zero from their type.
pub const ASSET_SECTIONS: [&str; 19] = [
    CASH, BROKER_CASH, "termDeposits", "Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs", OTHER_INVESTMENTS,
    ACCRUED, "property", "vehicles", RECEIVABLES, "otherAssets", IN_CREDIT,
];
pub const DEBT_SECTIONS: [&str; 6] = ["creditCards", MARGIN, "mortgages", "loans", "otherDebts", OVERDRAWN];
/// The money that can be spent straight away: bank accounts, and cash at brokers. A bank account's
/// start is always known, and a broker's cash often isn't (`start_unknown`), so they are never
/// added up in one section: what isn't known of one would leave out what is known of the other.
/// Income to come at a broker is apart from money lent for the same reason.
const CASH: &str = "cash";
const BROKER_CASH: &str = "brokerCash";
const ACCRUED: &str = "accruedIncome";
const RECEIVABLES: &str = "receivables";
const IN_CREDIT: &str = "inCredit";
const OVERDRAWN: &str = "overdrawn";
/// Where money borrowed from a broker is owed: drawn and repaid at will, against the holdings.
const MARGIN: &str = "linesOfCredit";
/// The kinds whose starts can't be told apart once a source starts telling funds from stocks.
const EQUITIES: [&str; 2] = ["Stocks", "Funds"];

/// The section an account of this type goes in on its own side of zero.
fn section_of(type_: &str) -> &'static str {
    match type_ {
        "checking" | "savings" | "cash" => CASH,
        "investment" | "retirement" => OTHER_INVESTMENTS,
        "termDeposit" => "termDeposits",
        "property" => "property",
        "vehicle" => "vehicles",
        "receivable" => RECEIVABLES,
        "creditCard" => "creditCards",
        "lineOfCredit" => MARGIN,
        "mortgage" => "mortgages",
        "autoLoan" | "studentLoan" | "personalLoan" => "loans",
        other if is_liability(other) => "otherDebts",
        _ => "otherAssets",
    }
}

/// A line of the statement: a whole account, or one part of an investment account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLine {
    /// The account's id, or "<account id>:<part>" for a part ("kind:Stocks", "cash", "accrued",
    /// "rest", "margin").
    pub key: String,
    pub account_id: String,
    pub section: &'static str,
    /// "whole", "kind", "cash", "accrued", "rest" or "margin".
    pub part: &'static str,
    /// The day the prices the part comes from are, for a part of the holdings.
    pub as_of: Option<String>,
    /// As the side reads it: what's owed positive among the debts. None where what the account
    /// held at the start isn't known.
    pub start: Option<i64>,
    pub end: i64,
}

/// A section's lines added up; its start is unknown when any line's is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionTotal {
    pub section: &'static str,
    pub start: Option<i64>,
    pub end: i64,
}

/// The sections with a line, in the statement's order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sections {
    pub assets: Vec<SectionTotal>,
    pub debts: Vec<SectionTotal>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start: i64,
    pub end: i64,
}

/// An owned account over the range, as By account shows it: its start is its balance just before
/// the range plus what it owed its broker then (`openingAccounts + openingMargin`), its end what its
/// lines add up to (balance plus margin owed), so neither is ever unknown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountTotal {
    pub account_id: String,
    pub start: i64,
    pub end: i64,
    pub change: i64,
}

/// From the accounts' balances and margin; net worth is the report's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub assets: Span,
    pub debts: Span,
    pub net_worth: Span,
}

/// How many months of the budget's spending in the range its own cash covers: in tenths and in
/// whole months, each rounded half up, and whether it is more than ten years.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub tenths: i64,
    pub months: i64,
    pub more_than_ten_years: bool,
}

/// The cash on hand (the two cash sections: accounts of cash, and cash at brokers), by where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetCash {
    pub liquid: i64,
    /// What the budget's own cash accounts hold: on the budget, of kind cash, above zero.
    pub budget: i64,
    /// Cash at brokers, and the rest of the two sections.
    pub broker: i64,
    pub other: i64,
    /// Broker cash is a row of its own: there is some, or an account here has holdings.
    pub show_broker: bool,
    /// None where nothing is to be said: no budget cash, no spending, or it rounds to nothing.
    pub covered: Option<Coverage>,
}

/// An account first valued in the range, and the day: its value then counts as money put in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Joined {
    pub account_id: String,
    pub joined: String,
}

/// How the accounts with holdings changed, from the portfolio's figures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentChange {
    pub start: i64,
    pub put: i64,
    pub gain: i64,
    pub end: i64,
    /// In the portfolio's order.
    pub first_tracked: Vec<Joined>,
    /// Their own balances' change on the statement, less what borrowing moved, and how far that
    /// is from `put + gain`.
    pub balances: i64,
    pub difference: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceSheet {
    pub from: String,
    pub to: String,
    /// Whole accounts and investment accounts' parts, in the budget's order.
    pub assets: Vec<SheetLine>,
    /// Every account with a line in `assets`, in their order, start to end (By account).
    pub by_account: Vec<AccountTotal>,
    /// Owed accounts whole, then what each owed its broker.
    pub debts: Vec<SheetLine>,
    /// Accounts left out of net worth, whole, in neither total.
    pub apart: Vec<SheetLine>,
    pub sections: Sections,
    pub totals: Totals,
    /// Accounts spread over their parts whose start isn't known by part, and accounts with
    /// holdings that couldn't be spread at the end (each one line among Other investments).
    pub start_unknown: Vec<String>,
    pub unsplit: Vec<String>,
    /// Accounts whose source started or stopped telling funds from stocks between the start and
    /// the end: their Stocks and Funds starts are unknown.
    pub mixed: Vec<String>,
    /// What stocks and funds did together over the accounts with holdings, when `mixed` has
    /// accounts and nothing is in `startUnknown` or `unsplit`.
    pub stocks_and_funds: Option<i64>,
    /// An account is on the other side of zero from its type.
    pub crossed: bool,
    pub cash: SheetCash,
    /// None when no account here has holdings.
    pub investments: Option<InvestmentChange>,
    /// For a range that ends in today's month: the holdings (`portfolio.holdings` keys, largest
    /// first) each section lists in place of its accounts' lines of a kind. A section has them only
    /// where every holding in it is in accounts spread here and they add up to those lines, in all
    /// and account by account.
    pub held: BTreeMap<String, Vec<String>>,
    /// The investments report over the accounts here with holdings, which the lines come from.
    pub portfolio: Option<Portfolio>,
}

/// An account on the statement, read with its side.
struct Whole<'a> {
    a: &'a Account,
    section: &'static str,
    debt: bool,
    /// As the side reads them, margin included.
    start: i64,
    end: i64,
    margin_start: i64,
    margin_end: i64,
}
impl Whole<'_> {
    fn line(&self, section: &'static str) -> SheetLine {
        SheetLine {
            key: self.a.id.clone(),
            account_id: self.a.id.clone(),
            section,
            part: "whole",
            as_of: None,
            start: Some(self.start),
            end: self.end,
        }
    }
}

/// One part of a balance.
struct Piece {
    key: String,
    section: &'static str,
    part: &'static str,
    value: i64,
}
fn add(out: &mut Vec<Piece>, key: String, section: &'static str, part: &'static str, value: i64) {
    if value == 0 {
        return;
    }
    match out.iter_mut().find(|p| p.key == key) {
        Some(p) => p.value += value,
        None => out.push(Piece { key, section, part, value }),
    }
}
/// A balance by part: each kind's holdings, cash (cash below zero is borrowed: the margin line,
/// not less cash), accrued income, and whatever is left of `balance`.
fn pieces(parts: &Parts, balance: i64) -> Vec<Piece> {
    let mut out = vec![];
    for kind in &parts.by_kind {
        let section = KINDS.iter().copied().find(|k| *k == kind.key).unwrap_or(OTHER_INVESTMENTS);
        add(&mut out, format!("kind:{section}"), section, "kind", kind.value);
    }
    add(&mut out, "cash".into(), BROKER_CASH, "cash", parts.cash.max(0));
    add(&mut out, "accrued".into(), ACCRUED, "accrued", parts.accrued);
    let listed: i64 = out.iter().map(|p| p.value).sum();
    add(&mut out, "rest".into(), OTHER_INVESTMENTS, "rest", balance - listed);
    out
}
/// Nothing says what is in it: no holdings of a kind, no cash and no income to come.
fn plain(parts: &Parts) -> bool {
    parts.cash == 0 && parts.accrued == 0 && parts.by_kind.iter().all(|k| k.value == 0)
}
/// A source started or stopped telling funds from stocks, with stocks or funds at the start.
fn mixed(span: &AccountSpan) -> bool {
    match (&span.start_parts, &span.end_parts) {
        (Some(start), Some(end)) => start.funds != end.funds && start.by_kind.iter().any(|k| EQUITIES.contains(&k.key.as_str())),
        _ => false,
    }
}
fn equities(parts: Option<&Parts>) -> i64 {
    parts.map_or(0, |p| p.by_kind.iter().filter(|k| EQUITIES.contains(&k.key.as_str())).map(|k| k.value).sum())
}
fn total(lines: &[SheetLine], section: &'static str) -> Option<SectionTotal> {
    let ls: Vec<&SheetLine> = lines.iter().filter(|l| l.section == section).collect();
    (!ls.is_empty()).then(|| SectionTotal {
        section,
        start: ls.iter().map(|l| l.start).sum(),
        end: ls.iter().map(|l| l.end).sum(),
    })
}
/// How long the budget's cash covers its spending: `budget` over a month's spending
/// (`spending` over `months`).
fn coverage(budget: i64, spending: i64, months: i64) -> Option<Coverage> {
    if budget <= 0 || spending <= 0 {
        return None;
    }
    let cover = |scale: i128| {
        let total = i128::from(budget) * i128::from(months) * scale;
        let spent = i128::from(spending);
        i64::try_from((2 * total + spent).div_euclid(2 * spent)).unwrap_or(i64::MAX)
    };
    let (tenths, whole) = (cover(10), cover(1));
    let more_than_ten_years = i128::from(budget) * i128::from(months) > 120 * i128::from(spending);
    (tenths > 0).then_some(Coverage { tenths, months: whole, more_than_ten_years })
}
/// The holdings each section lists in place of its accounts' lines of a kind (`BalanceSheet::held`).
fn held_lines(assets: &[SheetLine], holdings: &[Merged]) -> BTreeMap<String, Vec<String>> {
    let spread: HashSet<&str> = assets.iter().filter(|l| l.part == "kind").map(|l| l.account_id.as_str()).collect();
    let mut by_section: Vec<(&'static str, Vec<&Merged>)> = vec![];
    let mut unsure: HashSet<&str> = HashSet::new();
    for h in holdings {
        let section = KINDS.iter().copied().find(|k| *k == h.group).unwrap_or(OTHER_INVESTMENTS);
        if !h.accounts.iter().all(|id| spread.contains(id.as_str())) {
            unsure.insert(section);
        }
        match by_section.iter_mut().find(|(s, _)| *s == section) {
            Some((_, rows)) => rows.push(h),
            None => by_section.push((section, vec![h])),
        }
    }
    by_section
        .into_iter()
        .filter(|(section, rows)| {
            let lines: Vec<&SheetLine> = assets.iter().filter(|l| l.section == *section && l.part == "kind").collect();
            let of = |account: &str| -> i64 { rows.iter().flat_map(|h| &h.by_account).filter(|p| p.account_id == account).map(|p| p.value).sum() };
            !lines.is_empty()
                && !unsure.contains(section)
                && lines.iter().map(|l| l.end).sum::<i64>() == rows.iter().map(|h| h.value).sum::<i64>()
                && lines.iter().all(|l| of(&l.account_id) == l.end)
        })
        .map(|(section, rows)| (section.to_owned(), rows.iter().map(|h| h.key.clone()).collect()))
        .collect()
}

/// The balance sheet for a report's filter; `today` ("YYYY-MM-DD", else the device's day) says
/// whether the range ends this month, where the holdings themselves are listed. The filter's
/// categories only narrow the spending the budget's cash is measured against.
pub fn read(b: &Budget, f: &Filter, today: Option<&str>) -> Result<BalanceSheet, String> {
    let report = calculate_on(b, f, today)?;
    let last = report.months.last().ok_or_else(|| crate::t!("Choose valid months."))?;
    let all = crate::investments::read(b);
    // Only an account counted in net worth can be short, as the report's net worth reads it.
    let short = |a: &Account| a.in_net_worth() && all.iter().any(|h| h.account_id == a.id && investment_stats::short(h, &f.to));
    let whole: Vec<Whole> = b
        .accounts
        .iter()
        .filter(|a| last.accounts.contains_key(&a.id))
        .map(|a| {
            let margin_start = report.opening_margin.get(&a.id).copied().unwrap_or(0);
            let margin_end = last.margin.get(&a.id).copied().unwrap_or(0);
            let end = last.accounts.get(&a.id).copied().unwrap_or(0) + margin_end;
            let start = report.opening_accounts.get(&a.id).copied().unwrap_or(0) + margin_start;
            let type_ = account_type(a, end);
            let debt = if end == 0 { is_liability(type_) } else { end < 0 && !short(a) };
            let section = if debt == is_liability(type_) { section_of(type_) } else if debt { OVERDRAWN } else { IN_CREDIT };
            let sign = if debt { -1 } else { 1 };
            Whole { a, section, debt, start: start * sign, end: end * sign, margin_start, margin_end }
        })
        .filter(|l| l.start != 0 || l.end != 0 || l.margin_start != 0 || l.margin_end != 0 || !l.a.archived)
        .collect();
    let counted: Vec<&Whole> = whole.iter().filter(|l| l.a.in_net_worth()).collect();

    // What the counted accounts with holdings held, from the investments report over them alone.
    let valued: Vec<String> = counted
        .iter()
        .filter(|l| all.iter().any(|h| h.account_id == l.a.id && !h.values.is_empty()))
        .map(|l| l.a.id.clone())
        .collect();
    let portfolio = if valued.is_empty() {
        None
    } else {
        let only = Filter { from: f.from.clone(), to: f.to.clone(), account_ids: valued, category_ids: vec![] };
        Some(investment_stats::portfolio_on(b, &only, today)?).filter(|p| !p.accounts.is_empty())
    };
    let span = |id: &str| portfolio.as_ref().and_then(|p| p.accounts.iter().find(|s| s.account_id == id));

    let (mut start_unknown, mut unsplit) = (vec![], vec![]);
    let mut assets = vec![];
    for l in counted.iter().filter(|l| !l.debt) {
        let Some(p) = span(&l.a.id) else {
            assets.push(l.line(l.section));
            continue;
        };
        let Some(end_parts) = &p.end_parts else {
            unsplit.push(l.a.id.clone());
            assets.push(l.line(OTHER_INVESTMENTS));
            continue;
        };
        // One whose value alone is known, at both ends, has nothing to be spread over.
        if plain(end_parts) && p.start_parts.as_ref().is_none_or(plain) {
            assets.push(l.line(OTHER_INVESTMENTS));
            continue;
        }
        let ends = pieces(end_parts, l.end);
        // With no record of the start, it is known only for an account that held nothing then.
        let starts = match &p.start_parts {
            Some(parts) => Some(pieces(parts, l.start)),
            None => (l.start == 0).then(Vec::new),
        };
        let unsure = mixed(p);
        let before = assets.len();
        let start_only = starts.iter().flatten().filter(|s| !ends.iter().any(|e| e.key == s.key));
        for piece in ends.iter().chain(start_only) {
            let end = ends.iter().find(|e| e.key == piece.key).map_or(0, |e| e.value);
            let begun = starts.as_ref().map(|s| s.iter().find(|s| s.key == piece.key).map_or(0, |s| s.value));
            let from_end = ends.iter().any(|e| e.key == piece.key);
            let as_of = if from_end { &end_parts.as_of } else { p.start_parts.as_ref().map_or(&end_parts.as_of, |s| &s.as_of) };
            assets.push(SheetLine {
                key: format!("{}:{}", l.a.id, piece.key),
                account_id: l.a.id.clone(),
                section: piece.section,
                part: piece.part,
                as_of: Some(as_of.clone()),
                start: begun.filter(|_| !(unsure && EQUITIES.contains(&piece.section))),
                end,
            });
        }
        if assets.len() == before {
            // Nothing in it at either end: it still has its line.
            assets.push(l.line(OTHER_INVESTMENTS));
        } else if starts.is_none() {
            start_unknown.push(l.a.id.clone());
        }
    }
    // Borrowed from a broker: a line for each account that owed it at either end. Where what the
    // account held at the start isn't known, neither is what it owed then.
    let borrowed: Vec<&&Whole> = counted.iter().filter(|l| l.margin_start != 0 || l.margin_end != 0).collect();
    let margins = borrowed.iter().map(|l| SheetLine {
        key: format!("{}:margin", l.a.id),
        account_id: l.a.id.clone(),
        section: MARGIN,
        part: "margin",
        as_of: None,
        start: (l.margin_start != 0 || !start_unknown.contains(&l.a.id)).then_some(l.margin_start),
        end: l.margin_end,
    });
    let debts: Vec<SheetLine> = counted.iter().filter(|l| l.debt).map(|l| l.line(l.section)).chain(margins).collect();

    let owned = || counted.iter().filter(|l| !l.debt);
    let owed = || counted.iter().filter(|l| l.debt);
    let assets_total = Span { start: owned().map(|l| l.start).sum(), end: owned().map(|l| l.end).sum() };
    let debts_total = Span {
        start: owed().map(|l| l.start).sum::<i64>() + borrowed.iter().map(|l| l.margin_start).sum::<i64>(),
        end: owed().map(|l| l.end).sum::<i64>() + borrowed.iter().map(|l| l.margin_end).sum::<i64>(),
    };
    let totals = Totals {
        assets: assets_total,
        debts: debts_total,
        net_worth: Span { start: assets_total.start - debts_total.start, end: assets_total.end - debts_total.end },
    };
    let sections = Sections {
        assets: ASSET_SECTIONS.iter().filter_map(|s| total(&assets, s)).collect(),
        debts: DEBT_SECTIONS.iter().filter_map(|s| total(&debts, s)).collect(),
    };

    let liquid: i64 = assets.iter().filter(|l| [CASH, BROKER_CASH].contains(&l.section)).map(|l| l.end).sum();
    let budget_cash: i64 = owned().filter(|l| l.a.on_budget() && l.a.kind == AccountKind::Cash && l.end > 0).map(|l| l.end).sum();
    let broker: i64 = assets.iter().filter(|l| l.part == "cash").map(|l| l.end).sum();
    let cash = SheetCash {
        liquid,
        budget: budget_cash,
        broker,
        other: liquid - budget_cash - broker,
        show_broker: broker != 0 || portfolio.is_some(),
        covered: coverage(budget_cash, report.spending, report.figures.average_months.max(1) as i64),
    };

    let tracked: Vec<&AccountSpan> = portfolio.iter().flat_map(|p| &p.accounts).collect();
    let mixed_ids: Vec<String> = tracked.iter().filter(|s| mixed(s)).map(|s| s.account_id.clone()).collect();
    let stocks_and_funds = (!mixed_ids.is_empty() && start_unknown.is_empty() && unsplit.is_empty())
        .then(|| tracked.iter().map(|s| equities(s.end_parts.as_ref()) - equities(s.start_parts.as_ref())).sum());
    let investments = portfolio.as_ref().map(|p| {
        let ids: HashSet<&str> = p.accounts.iter().map(|s| s.account_id.as_str()).collect();
        // Each account's own change, which borrowing to buy doesn't add to.
        let balances: i64 = counted
            .iter()
            .filter(|l| ids.contains(l.a.id.as_str()))
            .map(|l| (if l.debt { l.start - l.end } else { l.end - l.start }) + l.margin_start - l.margin_end)
            .sum();
        let within = |day: &str| day.get(..7).is_some_and(|month| month >= f.from.as_str() && month <= f.to.as_str());
        InvestmentChange {
            start: p.total.start,
            put: p.total.put,
            gain: p.total.gain,
            end: p.total.end,
            first_tracked: p.accounts.iter().filter(|s| within(&s.joined)).map(|s| Joined { account_id: s.account_id.clone(), joined: s.joined.clone() }).collect(),
            balances,
            difference: balances - p.total.put - p.total.gain,
        }
    });
    let mut by_account: Vec<AccountTotal> = vec![];
    for line in &assets {
        if by_account.iter().any(|a| a.account_id == line.account_id) {
            continue;
        }
        let Some(l) = counted.iter().find(|l| l.a.id == line.account_id) else { continue };
        by_account.push(AccountTotal { account_id: l.a.id.clone(), start: l.start, end: l.end, change: l.end - l.start });
    }
    let day = today.map_or_else(crate::calendar::local_today, str::to_owned);
    let held = match &portfolio {
        Some(p) if day.get(..7) == Some(f.to.as_str()) => held_lines(&assets, &p.holdings),
        _ => BTreeMap::new(),
    };
    Ok(BalanceSheet {
        from: f.from.clone(),
        to: f.to.clone(),
        crossed: whole.iter().any(|l| l.section == OVERDRAWN || l.section == IN_CREDIT),
        apart: whole.iter().filter(|l| !l.a.in_net_worth()).map(|l| l.line(l.section)).collect(),
        assets,
        by_account,
        debts,
        sections,
        totals,
        start_unknown,
        unsplit,
        mixed: mixed_ids,
        stocks_and_funds,
        cash,
        investments,
        held,
        portfolio,
    })
}

#[cfg(test)]
mod tests;
