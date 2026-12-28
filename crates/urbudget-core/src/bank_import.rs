use crate::bank_csv;
use crate::t;
use crate::{domain::*, ledger, workflows};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{hash_map::DefaultHasher, BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub transaction_id: String,
    /// The leg's place in the transaction when the review was made: good only for that revision.
    pub split_index: usize,
    /// The leg's saved identity (`split_identity::LEG`), when it has one: its candidate ID stays the
    /// same when the transaction's lines are reordered, and a choice of it follows the leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leg_id: Option<String>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// Only offered on ordinary new spending. A preview alone never authorizes a write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filing: Option<crate::filing::Review>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_filing: Option<crate::filing::Selection>,
    pub id: String,
    /// Account-scoped evidence for distinguishing reused bank IDs across files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_key: Option<String>,
    pub date: String,
    pub payee: String,
    pub memo: String,
    pub amount: i64,
    /// An explicitly chosen local account on the other side of this transaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_account_id: Option<String>,
    #[serde(default)]
    pub duplicate: bool,
    #[serde(default)]
    pub candidates: Vec<String>,
    /// These account sides already have a bank identity. They may match another source,
    /// but only after an explicit choice, since a different receipt can have the same amount.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previously_matched_candidates: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidate_details: Vec<Candidate>,
    /// Candidates in another account that matching makes into a transfer with this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transfer_candidates: Vec<String>,
    /// The transfer is clear enough to choose for the row (see `transfer_offers`); otherwise it's
    /// only suggested.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub transfer_sure: bool,
    /// Without a bank ID, identical rows in separate files cannot be distinguished for sure.
    #[serde(default)]
    pub idless: bool,
    /// An older import used an identity without the memo. Ask rather than discard or duplicate it.
    #[serde(default)]
    pub possible_duplicate: bool,
    /// Identity shared by indistinguishable ID-less rows, independent of their file position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    /// Explicitly import another identical ID-less row. The window keeps this ID across retries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_id: Option<String>,
    /// The payee a rule gives the row, when it differs from the bank's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename: Option<String>,
    /// The category the payee rules give it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// When the bank says it happened (RFC 3339), for bank sync: imported, it's when the
    /// transaction was added. A file gives no time; its rows are added when they're imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// More IDs it's known by: a line that read only once fixed is known by the line as the file
    /// wrote it too, so the same file again finds it imported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// The batch it belongs to, by the ID of its entry as one transaction (which is this row's
    /// own ID when it's that): a batch's payments and the whole entry are never both imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
    /// The purchase it may be a refund of (see `refund_offers`); imported, it takes that
    /// purchase's category when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refund_of: Option<RefundOf>,
    /// On a planned loan's own account, the lender's charge this row is for one installment (see
    /// `statement_charges`). Sent back as reviewed, adding the row uses it as the statement's
    /// figure (`loanRepairCharge` `useStatement`); without it, the row stays a charge to review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement_charge: Option<StatementCharge>,
    /// The unentered occurrence of a saved schedule this row may be (see `schedule_links`). Never
    /// suggested: the person confirms it apart from any match, by choosing the `schedule` action,
    /// which adds the row as that occurrence and moves the schedule on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule_link: Option<ScheduleLink>,
    /// How far from `amount`, in cents, the same money may be recorded elsewhere (see
    /// `review_near`); 0 when only the exact amount is the same money.
    #[serde(default, skip_serializing_if = "exact")]
    pub near: i64,
    /// What the review suggests until the user chooses: `skip`, `new`, `review` (the user has to
    /// choose) or `match` (with `suggested_match_id`). Sent back with a choice, it's only a hint:
    /// a choice that takes it is worked out again when it's applied.
    #[serde(default)]
    pub suggested_action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_match_id: Option<String>,
    /// Why (see `reason`), for the apps to say in their own words.
    #[serde(default)]
    pub match_reason: String,
}
/// Why the review suggests what it does for a row (`Row::match_reason`).
pub mod reason {
    /// Already imported: skip.
    pub const KNOWN: &str = "known";
    /// An older import may have been this row: review.
    pub const POSSIBLE_DUPLICATE: &str = "possibleDuplicate";
    /// Nothing in the budget could be it: add.
    pub const NO_CANDIDATES: &str = "noCandidates";
    /// Match: the bank's wording is the payee's, or the wording the transaction came with.
    pub const SAME_MERCHANT: &str = "sameMerchant";
    /// Match: a payee rule renames the bank's wording to the transaction's payee.
    pub const PAYEE_RULE: &str = "payeeRule";
    /// Match: an entered occurrence of a schedule whose payee, or a confirmed earlier occurrence's
    /// bank wording, is this one's.
    pub const SCHEDULED: &str = "scheduled";
    /// Match: a transfer with this account, named by the row or its wording.
    pub const SAME_TRANSFER: &str = "sameTransfer";
    /// Match: the other side of money moved between two accounts, and the bank's text agrees.
    pub const TRANSFER_SURE: &str = "transferSure";
    /// Review: it may be the other side of a transfer; amount and date alone only suggest it.
    pub const TRANSFER_SUGGESTED: &str = "transferSuggested";
    /// Review: what it could be already has a bank row of its own.
    pub const PREVIOUSLY_MATCHED: &str = "previouslyMatched";
    /// Review: two or more transactions look like it.
    pub const AMBIGUOUS: &str = "ambiguous";
    /// Review: another row of this import looks like the same transaction.
    pub const SHARED: &str = "sharedCandidate";
    /// Review: the amount is only near (money in another currency).
    pub const NEAR_AMOUNT: &str = "nearAmount";
    /// Review: matching would make the transaction a transfer.
    pub const STRUCTURAL: &str = "structural";
    /// Review: same amount within three days, but nothing says it's the same merchant.
    pub const NO_EVIDENCE: &str = "noMerchantEvidence";
    /// Review: same amount, four to ten days apart.
    pub const DATE_GAP: &str = "dateGap";
}
fn exact(near: &i64) -> bool {
    *near == 0
}
/// Whether `amount` could be the row's money: the row's amount, or for a row whose amount is
/// another currency's worth, one within `near` of it going the same way.
fn same(amount: i64, r: &Row) -> bool {
    amount_matches(amount, r.amount, r.near)
}
fn amount_matches(amount: i64, expected: i64, near: i64) -> bool {
    amount == expected || (near > 0 && amount.abs_diff(expected) <= near as u64 && amount.signum() == expected.signum())
}
fn days_apart(date: &str, posted: &str) -> Result<i64, String> {
    let parse = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| t!("Invalid date"));
    Ok((parse(date)? - parse(posted)?).num_days().abs())
}
pub(crate) fn eligible(amount: i64, date: &str, expected: i64, posted: &str, near: i64) -> bool {
    amount_matches(amount, expected, near) && days_apart(date, posted).is_ok_and(|n| n <= MATCH_WINDOW_DAYS)
}
/// A purchase a row of money in may be a refund of.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RefundOf {
    /// The purchase (the latest, of several).
    pub id: String,
    pub date: String,
    pub payee: String,
    /// Cents, negative.
    pub amount: i64,
    /// The purchases' category, when they agree on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// Their active child of that category, when every one of them has the same one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    /// How many purchases it may be a refund of.
    pub purchases: usize,
}
/// A saved schedule's next occurrence, not entered yet, that a bank row may be.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleLink {
    pub schedule_id: String,
    /// The occurrence's due date.
    pub scheduled_date: String,
    /// The schedule's payee, to say which it is.
    #[serde(default)]
    pub payee: String,
}
/// A lender's charge on a planned loan's own account, read as one installment's statement
/// figure: offered only when its period and parts are plain (`statement_charges`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StatementCharge {
    /// The installment it is for, by its due date.
    pub due_date: String,
    #[serde(default)]
    pub interest: i64,
    #[serde(default)]
    pub fees: i64,
    #[serde(default)]
    pub escrow: i64,
    /// The generated estimates of that installment it replaces, and what they came to.
    #[serde(default)]
    pub replaces: Vec<String>,
    #[serde(default)]
    pub estimated: i64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub row: Row,
    pub action: String,
    pub match_id: Option<String>,
}
/// A lossless pool of matching choices for native clients. Large statements commonly have
/// hundreds of rows sharing thousands of candidates; repeating those arrays exhausts a
/// phone's JSON heap before the first review row can render.
#[derive(Clone, Debug, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct CandidateSet {
    pub candidates: Vec<String>,
    pub previously_matched_candidates: Vec<String>,
    pub candidate_details: Vec<Candidate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transfer_candidates: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub transfer_sure: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactRow {
    #[serde(flatten)]
    pub row: Row,
    pub candidate_set: usize,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactReview {
    pub items: Vec<CompactRow>,
    pub candidate_sets: Vec<CandidateSet>,
}
/// Currency signs banks write beside amounts. A sign such as "$" stands for several
/// currencies, so only a written code ("USD") is checked against the budget's.
const SIGNS: [&str; 15] = [
    "$", "€", "£", "¥", "₹", "₩", "₪", "₺", "₽", "₱", "฿", "₫", "₴", "ر.س", "د.إ",
];
/// A three-letter currency code at the start or end of an amount, and the amount without it.
fn code(t: &str) -> Option<(&str, &str)> {
    let letter = |c: char| c.is_ascii_alphabetic();
    if let (Some(c), Some(rest)) = (t.get(..3), t.get(3..)) {
        if crate::domain::currency_code(c) && !rest.starts_with(letter) {
            return Some((c, rest));
        }
    }
    let (rest, c) = t.split_at_checked(t.len().checked_sub(3)?)?;
    (crate::domain::currency_code(c) && !rest.ends_with(letter)).then_some((c, rest))
}
/// An amount in cents: "1,234.56", "1.234,56", "1 234,56", "(12.34)", "12.34-", "$12.34" or
/// "12.34 USD". One that could be read two ways, such as "1.234", is refused, never guessed.
pub fn money(s: &str, currency: &str) -> Result<i64, String> {
    let bad = || t!("Invalid amount: {amount}", amount = s.trim());
    let mut t = s.trim();
    let (mut negative, mut credit) = (false, false);
    if let Some(inner) = t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        negative = true;
        t = inner;
    }
    // Peel minus and plus signs, currency signs and codes off both ends.
    loop {
        let before = t;
        t = t.trim();
        if let Some(rest) = t.strip_prefix(['-', '−']).or(t.strip_suffix(['-', '−'])) {
            negative = true;
            t = rest;
        }
        t = t.strip_prefix('+').unwrap_or(t);
        for sign in SIGNS {
            t = t.strip_prefix(sign).or(t.strip_suffix(sign)).unwrap_or(t);
        }
        // "US$", "C$", "R$": a dollar sign with its country's letters.
        let letters = t.bytes().take_while(u8::is_ascii_uppercase).count();
        if (1..=3).contains(&letters) && t[letters..].starts_with('$') {
            t = &t[letters + 1..];
        }
        if let Some((c, rest)) = code(t) {
            if c != currency {
                return Err(t!("The amount ‘{amount}’ is in {code}, but this budget uses {currency}.", amount = s.trim(), code = c, currency));
            }
            t = rest;
        }
        // "12.34 CR" is money in and "12.34 DR" money out, as some statements write them.
        if let Some(rest) = t.strip_suffix("CR").or(t.strip_suffix("Cr")) {
            credit = true;
            t = rest;
        } else if let Some(rest) = t.strip_suffix("DR").or(t.strip_suffix("Dr")) {
            negative = true;
            t = rest;
        }
        if t == before {
            break;
        }
    }
    // The last dot or comma marks the cents, unless only grouping fits: "1,234" and
    // "1.234.567" have none. A single dot before three digits could be either.
    let (whole, frac, point) = match t.rfind(['.', ',']) {
        None => (t, "", None),
        Some(i) => {
            let mark = &t[i..i + 1];
            let other = if mark == "." { "," } else { "." };
            let (left, right) = (&t[..i], &t[i + 1..]);
            if left.contains(other) || !left.contains(mark) && right.len() != 3 {
                (left, right, Some(mark))
            } else if mark == "," || left.contains(mark) {
                (t, "", None)
            } else {
                return Err(t!("Cannot tell whether the dot in ‘{amount}’ separates thousands or cents.", amount = s.trim()));
            }
        }
    };
    // Thousands may be grouped by the other mark, a space or an apostrophe, in groups of three
    // (or Indian lakhs, "1,23,456"). The mark used for cents can't appear among them.
    let groups: Vec<&str> = whole
        .split(|c: char| matches!(c, '.' | ',' | '\'' | '’') || c.is_whitespace())
        .collect();
    let grouped = groups.len() == 1
        || groups[0].len() <= 3
            && groups[1..].iter().all(|g| (2..=3).contains(&g.len()))
            && groups.last().is_some_and(|g| g.len() == 3);
    if !grouped
        || point.is_some_and(|p| whole.contains(p))
        || groups
            .iter()
            .any(|g| g.is_empty() || !g.bytes().all(|c| c.is_ascii_digit()))
        || frac.len() > 2
        || !frac.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(bad());
    }
    let sign = if negative && !credit { -1 } else { 1 };
    let whole = groups
        .concat()
        .parse::<i64>()
        .map_err(|_| t!("Amount too large"))?;
    let n = whole
        .checked_mul(100)
        .and_then(|n| n.checked_add(format!("{frac:0<2}").parse::<i64>().ok()?))
        .ok_or_else(|| t!("Amount too large"))?;
    if n > 1_000_000_000_000 {
        return Err(t!("Amount exceeds supported range"));
    }
    Ok(n * sign)
}
pub(crate) fn date(s: &str, format: &str) -> Result<String, String> {
    // A time after the date isn't needed: "2026-10-15 14:03:22", "2026-10-15T14:03:22Z",
    // "15 Oct 2026 10:00". It starts at the last space (or T between digits) before its colon.
    // FNB writes its dates in single quotes.
    let s = s.trim().trim_matches('\'').trim();
    let day = s.find(':').and_then(|colon| {
        let head = &s[..colon];
        head.char_indices().rev().find(|&(i, c)| {
            c.is_whitespace()
                || c == 'T' && head[..i].ends_with(|p: char| p.is_ascii_digit()) && head[i + 1..].starts_with(|n: char| n.is_ascii_digit())
        })
    });
    let day = match day {
        Some((i, _)) if i > 0 => &s[..i],
        _ => s,
    };
    let raw = day.trim_end_matches('.').replace('\'', "/").replace(' ', "");
    // Two-digit years first: %Y also reads "26" as the year 26, so "10/17/26" would become 0026.
    // Dots and month names before the month ("15 Oct 2026") are written day first.
    let patterns = match format {
        "dmy" => vec![
            "%d/%m/%y", "%d-%m-%y", "%d.%m.%y", "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y", "%d%b%y", "%d-%b-%y", "%d/%b/%y",
            "%d%b%Y", "%d-%b-%Y", "%d/%b/%Y",
        ],
        "mdy" => vec!["%m/%d/%y", "%m-%d-%y", "%m/%d/%Y", "%m-%d-%Y", "%b%d,%Y", "%b%d%Y"],
        _ => vec!["%Y-%m-%d", "%Y/%m/%d", "%Y.%m.%d", "%Y%m%d"],
    };
    let parsed = std::iter::once("%Y-%m-%d").chain(patterns).filter_map(|p| NaiveDate::parse_from_str(&raw, p).ok())
        // A spreadsheet's serial day number, when a bank's file went through Excel: 46310.
        .chain((raw.len() == 5).then(|| raw.parse::<i64>().ok()).flatten().filter(|n| (20_000..=80_000).contains(n))
            .and_then(|n| NaiveDate::from_ymd_opt(1899, 12, 30)?.checked_add_signed(chrono::Duration::days(n))))
        .chain(worded(day));
    for d in parsed {
        let normalized = d.format("%Y-%m-%d").to_string();
        if d.year() >= 1900 && valid_date(&normalized) {
            return Ok(normalized);
        }
    }
    Err(t!("Cannot read date ‘{date}’. Select the matching date format.", date = s))
}
/// A date with its month as a word, in the languages banks write: "15. Okt. 2026", "15-ene-2026",
/// "2026 oct. 15", "Wed, 15 October 2026". The numbers around the month are the day and the
/// year, year first only when it has four digits. Without a year ("26 Sep", as FNB writes), it's
/// the latest such day that isn't more than a month ahead.
fn worded(s: &str) -> Option<NaiveDate> {
    let mut month = None;
    let mut numbers = vec![];
    for token in s.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()) {
        if token.bytes().all(|b| b.is_ascii_digit()) {
            numbers.push(token);
            continue;
        }
        if !token.chars().all(char::is_alphabetic) {
            return None;
        }
        let word = bank_csv::plain(token);
        // An abbreviation by its first three letters, a longer word only as a month's whole name:
        // "Description 1" isn't a date in December.
        let found = match word.as_str() {
            // French June and July share their first three letters; Afrikaans December is "Des".
            "juin" => Some(6),
            "juil" => Some(7),
            "des" => Some(12),
            short if short.chars().count() <= 5 => {
                short.get(..3).and_then(|start| MONTHS.iter().position(|names| names.contains(&start))).map(|m| m as u32 + 1)
            }
            long => NAMED.iter().position(|names| names.contains(&long)).map(|m| m as u32 + 1),
        };
        match found {
            Some(m) if month.is_none() => month = Some(m),
            None if month.is_none() && WEEKDAYS.contains(&word.as_str()) => {}
            _ => return None,
        }
    }
    let (day, year) = match numbers[..] {
        [a, b] if a.len() == 4 => (b, a),
        [a, b] => (a, b),
        [day] if day.len() <= 2 => {
            let (today, day) = (Utc::now().date_naive(), day.parse().ok()?);
            let this = NaiveDate::from_ymd_opt(today.year(), month?, day)?;
            return if this > today + chrono::Duration::days(31) { NaiveDate::from_ymd_opt(today.year() - 1, month?, day) } else { Some(this) };
        }
        _ => return None,
    };
    let year: i32 = year.parse().ok()?;
    let year = if year < 100 { 2000 + year } else { year };
    NaiveDate::from_ymd_opt(year, month?, day.parse().ok()?)
}
/// The first three letters of each month's name: English, German, Dutch, French, Spanish,
/// Italian, Portuguese, Polish, Afrikaans and the Nordic languages.
const MONTHS: [&[&str]; 12] = [
    &["jan", "ene", "gen", "sty"],
    &["feb", "fev", "lut"],
    &["mar", "mrz", "mrt", "maa"],
    &["apr", "abr", "avr", "kwi"],
    &["may", "mai", "mei", "mag", "maj"],
    &["jun", "giu", "cze"],
    &["jul", "lug", "lip"],
    &["aug", "ago", "aou", "sie"],
    &["sep", "set", "wrz"],
    &["oct", "okt", "ott", "out", "paz"],
    &["nov", "lis"],
    &["dec", "dez", "dic", "gru"],
];
/// Months' whole names, after `plain`, in the same languages.
const NAMED: [&[&str]; 12] = [
    &["january", "januar", "januari", "janvier", "enero", "gennaio", "janeiro", "stycznia", "styczen", "januarie"],
    &["february", "februar", "februari", "fevrier", "febrero", "febbraio", "fevereiro", "lutego", "februarie"],
    &["march", "maart", "marzec"],
    &["aprile", "kwietnia", "kwiecien"],
    &["maggio"],
    &["giugno", "czerwca", "czerwiec"],
    &["juillet", "luglio", "lipiec"],
    &["august", "augustus", "augusti", "sierpnia", "sierpien"],
    &["september", "septembre", "septiembre", "setiembre", "settembre", "setembro", "wrzesnia", "wrzesien"],
    &["october", "oktober", "octobre", "octubre", "ottobre", "outubro", "pazdziernika", "pazdziernik"],
    &["november", "novembre", "noviembre", "novembro", "listopada", "listopad"],
    &["december", "dezember", "decembre", "diciembre", "dicembre", "dezembro", "grudnia", "grudzien", "desember"],
];
const WEEKDAYS: [&str; 14] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun", "mo", "di", "mi", "do", "fr", "sa", "so"];
/// How a statement's dates read when some may not: each date in the order the dates themselves
/// settle, else the chosen one, and whether that order still needs confirming.
#[derive(Debug, Clone, PartialEq)]
pub struct DateReading {
    /// The order the dates are read in.
    pub order: &'static str,
    /// Two orders read these dates differently and the dates don't settle which (none reads more
    /// of them), and the order hasn't been confirmed: an import asks before going on.
    pub unconfirmed: bool,
    /// The first date those orders read differently, to show when asking.
    pub example: Option<String>,
    /// Each date as YYYY-MM-DD, or None where it doesn't read in that order.
    pub dates: Vec<Option<String>>,
}
const ORDERS: [&str; 3] = ["ymd", "dmy", "mdy"];
/// Keep an explicitly confirmed order and flag conflicting cells. Otherwise
/// use the order that parses the most dates, asking when equally successful
/// orders disagree. ISO dates always read the same way.
pub fn read_dates(raw: &[&str], chosen: &str, confirmed: bool) -> DateReading {
    // A statement's dates repeat (a day has several transactions): each is read once an order.
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut distinct = vec![];
    let at: Vec<usize> = raw.iter().map(|s| *seen.entry(s).or_insert_with(|| {
        distinct.push(*s);
        distinct.len() - 1
    })).collect();
    let read: Vec<Vec<Option<String>>> = ORDERS.iter().map(|f| {
        let once: Vec<Option<String>> = distinct.iter().map(|s| date(s, f).ok()).collect();
        at.iter().map(|&k| once[k].clone()).collect()
    }).collect();
    let counts: Vec<usize> = read.iter().map(|dates| dates.iter().filter(|d| d.is_some()).count()).collect();
    let most = counts.iter().copied().max().unwrap_or(0);
    let best: Vec<usize> = (0..ORDERS.len()).filter(|&i| counts[i] == most).collect();
    let chosen_at = ORDERS.iter().position(|f| *f == chosen);
    // A confirmed format is a choice. Keep conflicting cells available for
    // repair instead of changing every ambiguous date because of one outlier.
    let i = chosen_at.filter(|c| confirmed || best.contains(c)).unwrap_or(best[0]);
    // The first date another order reading as many would make a different day.
    let example = best.iter().filter(|&&j| j != i).find_map(|&j| {
        (0..raw.len()).find(|&k| matches!((&read[i][k], &read[j][k]), (Some(a), Some(b)) if a != b)).map(|k| raw[k].trim().to_string())
    });
    let example = example.or_else(|| {
        (confirmed && !best.contains(&i)).then(|| {
            (0..raw.len()).find(|&k| read[i][k].is_none() && read[best[0]][k].is_some())
                .map(|k| raw[k].trim().to_string())
        }).flatten()
    });
    DateReading {
        order: ORDERS[i],
        unconfirmed: example.is_some() && !(confirmed && Some(i) == chosen_at),
        example,
        dates: read[i].clone(),
    }
}
/// The order every one of these dates fits, when only one does (or year first, which any order
/// reads).
pub(crate) fn date_order(raw: &[&str]) -> Option<&'static str> {
    let fits = |f| !raw.is_empty() && raw.iter().all(|s| date(s, f).is_ok());
    if fits("ymd") {
        return Some("ymd");
    }
    match (fits("dmy"), fits("mdy")) {
        (true, false) => Some("dmy"),
        (false, true) => Some("mdy"),
        _ => None,
    }
}
/// One transaction as the bank gave it, before the review.
#[derive(Debug, Clone, PartialEq)]
pub struct BankTransaction {
    /// The bank's own id for it (an OFX FITID, a SimpleFIN transaction id), or "" when it has none.
    pub fit: String,
    /// YYYY-MM-DD.
    pub date: String,
    pub payee: String,
    pub memo: String,
    /// Cents, positive for money in.
    pub amount: i64,
    pub transfer_account_id: Option<String>,
}
/// Validate structured transfer choices at both the editor and save boundaries. Payee text is
/// deliberately never interpreted as an account reference.
pub(crate) fn validate_transfer(b: &Budget, account: &str, target: &str) -> Result<(), String> {
    if target.is_empty() { return Ok(()) }
    if target == account { return Err(t!("Choose a different account for the transfer.")); }
    if !b.accounts.iter().any(|a| a.id == target) { return Err(t!("The transfer account no longer exists.")); }
    Ok(())
}
/// A bank transaction's id in `account`, from its signature: the same transaction coming again,
/// from a file, bank sync or the assistant, gets the same id. Saved ids depend on it.
pub(crate) fn bank_id(account: &str, signature: &str) -> String {
    format!("bank:{:x}", Sha256::digest(format!("{account}|{signature}").as_bytes()))
}

pub(crate) fn import_ids(b: &Budget) -> HashSet<String> {
    b.transactions.iter().flat_map(|t| {
        std::iter::once(t.id.as_str()).chain(t.extra.get("bankImportIds")
            .and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str))
    }).chain(crate::fresh_start::bank_import_ids(b)).map(str::to_owned).collect()
}

/// One account's matches, indexed once by amount and day. Source rows use the saved parent
/// total; receiving split transfers each have their own identity, never the parent's total.
struct Matches {
    days: HashMap<i64, BTreeMap<NaiveDate, Vec<String>>>,
    targets: HashMap<String, (usize, Option<usize>)>,
    /// Each of `targets`' amount, as a row here would have it, and day.
    when: HashMap<String, (i64, NaiveDate)>,
    previously_matched: HashSet<String>,
    /// Transactions in other accounts a row could be the other side of (see `loose`), by the
    /// amount such a row has and their day, and where each is.
    transfers: HashMap<i64, BTreeMap<NaiveDate, Vec<String>>>,
    transfer_targets: HashMap<String, usize>,
    /// Those among `transfers` that have a category (see `filed`): offered only when the bank's
    /// text agrees.
    filed: HashSet<String>,
}
/// How many days apart banks book the two sides of money moved between your own accounts.
const TRANSFER_DAYS: i64 = 5;
/// An explicit transfer can match a posting in the other register within
/// the same window as any other posted transaction.
pub(crate) const MATCH_WINDOW_DAYS: i64 = 10;
/// How many of the nearest a row weighs, so a file of one repeated amount stays quick.
const TRANSFER_CHOICES: usize = 20;
/// Whether a transaction in another account could be the other side of a transfer with
/// `account`: one part with no category yet (none, or the Uncategorized an import gives
/// spending), as a bank file leaves money moved between your own accounts.
fn loose(b: &Budget, t: &Transaction, account: &str) -> bool {
    t.account_id != account
        && t.transfer_account_id.is_none()
        && !ledger::starting_balance(t)
        && match t.splits.as_slice() {
            [s] => ledger::transfer(s).is_none() && match s.category_id.as_deref() {
                Some(id) => workflows::placeholder(b, id),
                None => !ledger::explicitly_unassigned(t, s),
            },
            _ => false,
        }
}
/// Whether a transaction in a budget account, already given a category, could be the other side
/// of money moved into or out of an account a broker fills: a payee rule may have filed the
/// bank's side under "Investments" before the broker's side arrived. Joined, it keeps its category.
fn filed(b: &Budget, t: &Transaction, account: &str) -> bool {
    t.account_id != account
        && t.transfer_account_id.is_none()
        && !ledger::starting_balance(t)
        && b.accounts.iter().any(|a| a.id == t.account_id && a.on_budget())
        && matches!(t.splits.as_slice(), [s] if ledger::transfer(s).is_none()
            && s.category_id.as_deref().is_some_and(|id| !workflows::placeholder(b, id)))
}
impl Matches {
    fn new(b: &Budget, account: &str) -> Self {
        let mut out = Self {
            days: HashMap::new(),
            targets: HashMap::new(),
            when: HashMap::new(),
            previously_matched: HashSet::new(),
            transfers: HashMap::new(),
            transfer_targets: HashMap::new(),
            filed: HashSet::new(),
        };
        let broker = crate::investments::find(b, account).is_some();
        let mut reserved: HashSet<String> = b.transactions.iter().map(|t| t.id.clone()).collect();
        for (i, t) in b.transactions.iter().enumerate() {
            // A broker account's own lines (its market changes, the money not in the budget yet)
            // are rewritten on every sync: no row is ever one of them.
            if crate::investments::generated(t) { continue }
            let Ok(day) = NaiveDate::parse_from_str(&t.date, "%Y-%m-%d") else { continue };
            let side_matched = t.extra.get("bankImportMatches").and_then(|v| v.get(account)).is_some();
            let mut add = |id: String, amount: i64, split: Option<usize>, matched: bool| {
                out.days.entry(amount).or_default().entry(day).or_default().push(id.clone());
                if matched { out.previously_matched.insert(id.clone()); }
                out.when.insert(id.clone(), (amount, day));
                out.targets.insert(id, (i, split));
            };
            if t.account_id == account {
                add(t.id.clone(), t.amount, None, side_matched);
            } else if t.transfer_account_id.as_deref() == Some(account) {
                add(t.id.clone(), -t.amount, None, side_matched);
            } else {
                for (j, part) in t.splits.iter().enumerate().filter(|(_, s)| ledger::transfer(s) == Some(account)) {
                    let matched = part.extra.get("bankImportIds").and_then(Value::as_array).is_some_and(|ids| !ids.is_empty());
                    // Include the part's content so an edited split cannot silently receive a
                    // choice made against an older preview. Clearing it is harmless. A leg with
                    // a saved identity is known by it; one without, by its place, which only
                    // holds within the revision reviewed: reordered, its choice is refused.
                    let mut content = part.clone();
                    content.extra.remove("transferStatus");
                    content.extra.remove("bankImportIds");
                    let key = match part.extra.get(crate::split_identity::LEG).and_then(Value::as_str).filter(|l| !l.is_empty()) {
                        Some(leg) if leg.starts_with("lg-adopt-") => {
                            // An older preview still identifies the same original line.
                            // Retain its content and position checks across first adoption.
                            content.extra.remove(crate::split_identity::LEG);
                            json!([t.id, j, content]).to_string()
                        }
                        Some(leg) => json!([t.id, "leg", leg, content]).to_string(),
                        None => json!([t.id, j, content]).to_string(),
                    };
                    let base = format!("bank-leg:{:x}", Sha256::digest(key.as_bytes()));
                    let mut id = base.clone();
                    let mut attempt = 0;
                    while !reserved.insert(id.clone()) {
                        attempt += 1;
                        id = format!("{base}:{attempt}");
                    }
                    add(id, -part.amount, Some(j), matched);
                }
                let loose = loose(b, t, account);
                if loose || (broker && filed(b, t, account)) {
                    out.transfers.entry(-t.amount).or_default().entry(day).or_default().push(t.id.clone());
                    out.transfer_targets.insert(t.id.clone(), i);
                    if !loose {
                        out.filed.insert(t.id.clone());
                    }
                }
            }
        }
        out
    }
    /// The days of one amount, or of every amount within `near` of it going the same way, each
    /// with how far off it is.
    fn around<'a>(index: &'a HashMap<i64, BTreeMap<NaiveDate, Vec<String>>>, amount: i64, near: i64) -> Vec<(i64, &'a BTreeMap<NaiveDate, Vec<String>>)> {
        if near <= 0 {
            return index.get(&amount).map(|days| (0, days)).into_iter().collect();
        }
        let mut found: Vec<(i64, &BTreeMap<NaiveDate, Vec<String>>)> = index.iter()
            .filter(|(a, _)| (**a - amount).abs() <= near && a.signum() == amount.signum())
            .map(|(a, days)| ((*a - amount).abs(), days))
            .collect();
        found.sort_by_key(|(off, _)| *off);
        found
    }
    /// The transactions elsewhere a row could be the other side of, nearest first, and how many
    /// days apart.
    fn transfers(&self, amount: i64, near: i64, day: NaiveDate) -> Vec<(i64, &String)> {
        let window = day - chrono::Duration::days(TRANSFER_DAYS)..=day + chrono::Duration::days(TRANSFER_DAYS);
        let mut out: Vec<(i64, i64, &String)> = vec![];
        for (off, days) in Self::around(&self.transfers, amount, near) {
            for (d, ids) in days.range(window.clone()) {
                out.extend(ids.iter().map(|id| ((*d - day).num_days().abs(), off, id)));
            }
        }
        // Nearest in days first, the earlier day before the later, then the nearest amount.
        out.sort_by_key(|(apart, off, _)| (*apart, *off));
        out.truncate(TRANSFER_CHOICES);
        out.into_iter().map(|(apart, _, id)| (apart, id)).collect()
    }
    /// Whether a transaction here that no bank row has been yet could be this row.
    fn unmatched(&self, amount: i64, near: i64, day: NaiveDate) -> bool {
        Self::around(&self.days, amount, near).into_iter()
            .flat_map(|(_, days)| days.range(day - chrono::Duration::days(MATCH_WINDOW_DAYS)..=day + chrono::Duration::days(MATCH_WINDOW_DAYS)))
            .any(|(_, ids)| ids.iter().any(|id| !self.previously_matched.contains(id)))
    }
    fn candidates(&self, amount: i64, near: i64, day: NaiveDate) -> Vec<String> {
        let mut ids: Vec<String> = Self::around(&self.days, amount, near).into_iter()
            .flat_map(|(_, days)| days.range(day - chrono::Duration::days(MATCH_WINDOW_DAYS)..=day + chrono::Duration::days(MATCH_WINDOW_DAYS)))
            .flat_map(|(_, ids)| ids.iter().cloned()).collect();
        ids.sort();
        ids
    }
    /// An explicit destination can only match that account's side, or a single ordinary entry
    /// here that can be converted into this transfer without discarding split details.
    fn target_matches(&self, b: &Budget, account: &str, id: &str, target: Option<&str>) -> bool {
        let Some(target) = target else { return true };
        if let Some(&(i, split)) = self.targets.get(id) {
            let t = &b.transactions[i];
            if t.account_id != account { return t.account_id == target }
            return split.is_none() && (t.transfer_account_id.as_deref() == Some(target)
                || t.transfer_account_id.is_none() && matches!(t.splits.as_slice(), [s] if ledger::transfer(s).is_none()));
        }
        self.transfer_targets.get(id).is_some_and(|&i| b.transactions[i].account_id == target)
    }
    /// The row's choices: transactions here it could be, and the one elsewhere it was offered as
    /// the other side of a transfer when none here could be it but an earlier bank row.
    fn candidate_set(&self, b: &Budget, account: &str, row: &Row, day: NaiveDate, transfer: Option<(&String, bool)>) -> CandidateSet {
        let mut candidates = self.candidates(row.amount, row.near, day);
        candidates.retain(|id| self.target_matches(b, account, id, row.transfer_account_id.as_deref()));
        let transfer = transfer.filter(|_| candidates.iter().all(|c| self.previously_matched.contains(c)));
        let transfer_candidates: Vec<String> = transfer.map(|(id, _)| id.clone()).into_iter().collect();
        candidates.extend(transfer_candidates.iter().cloned());
        let previously_matched_candidates = candidates.iter()
            .filter(|id| self.previously_matched.contains(*id)).cloned().collect();
        let candidate_details = candidates.iter().filter_map(|id| {
            let &(i, split) = self.targets.get(id)?;
            let t = &b.transactions[i];
            let leg_id = t.splits.get(split?)?.extra.get(crate::split_identity::LEG).and_then(Value::as_str).map(String::from);
            Some(Candidate { id: id.clone(), transaction_id: t.id.clone(), split_index: split?, leg_id })
        }).collect();
        CandidateSet { candidates, previously_matched_candidates, candidate_details, transfer_candidates, transfer_sure: transfer.is_some_and(|(_, sure)| sure) }
    }
}
/// Words too common in account names and bank text to say which account is meant.
const COMMON: &[&str] = &[
    "account", "accounts", "konto", "girokonto", "bank", "the", "and", "for", "from", "my", "card", "credit", "debit",
    "payment", "transfer", "online", "pay", "current", "checking",
];
/// Bank text's words, without case or accents.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(bank_csv::plain).collect()
}
/// Bank text without its numbers (references, dates, card digits), to compare one with another.
fn wording(s: &str) -> String {
    words(s).into_iter().filter(|w| !w.chars().all(|c| c.is_ascii_digit())).collect::<Vec<_>>().join(" ")
}
/// What bank text says about where money went.
struct Clues {
    /// Each account's name, as the words that pick it out ("REVOLUT**1234" names Revolut, but
    /// "shopping" doesn't name ING).
    names: Vec<(String, Vec<String>)>,
    /// The wording each account's side of a transfer had, and the accounts it went to or came from.
    seen: HashMap<(String, String), HashSet<String>>,
}
/// What a bank calls Interactive Brokers in its text, whatever the account it fills is named here.
const BROKER: [&str; 3] = ["interactive", "brokers", "ibkr"];
impl Clues {
    fn new(b: &Budget) -> Self {
        let brokers: HashSet<String> = crate::investments::read(b).into_iter().filter(|h| h.source == "ibkr").map(|h| h.account_id).collect();
        let names = b.accounts.iter().map(|a| {
            let mut words: Vec<String> = words(&a.name).into_iter()
                .filter(|w| w.chars().count() >= 3 && !COMMON.contains(&w.as_str()) && !w.chars().all(|c| c.is_ascii_digit()))
                .collect();
            if brokers.contains(&a.id) {
                words.extend(BROKER.iter().filter(|w| !words.iter().any(|have| have == *w)).map(|w| (*w).to_owned()).collect::<Vec<_>>());
            }
            (a.id.clone(), words)
        }).collect();
        let mut seen: HashMap<(String, String), HashSet<String>> = HashMap::new();
        for t in &b.transactions {
            let Some(other) = &t.transfer_account_id else { continue };
            let here = t.extra.get("importedPayee").and_then(Value::as_str).unwrap_or(&t.payee);
            let there = t.extra.get("transferImportedPayee").and_then(Value::as_str).unwrap_or("");
            for (account, text, to) in [(&t.account_id, here, other), (other, there, &t.account_id)] {
                let w = wording(text);
                if !w.is_empty() {
                    seen.entry((account.clone(), w)).or_default().insert(to.clone());
                }
            }
        }
        Self { names, seen }
    }
    /// What one side's bank text (payee and memo) says: the accounts it names, and its payee's
    /// wording.
    fn read(&self, payee: &str, memo: &str) -> Said {
        Said { words: words(payee).into_iter().chain(words(memo)).collect(), wording: wording(payee) }
    }
    /// The accounts a text in account `own` names besides its own. A word of its own account's
    /// name says nothing about another: "Chase" in a Chase account's text doesn't name Chase
    /// Savings, nor does "Interactive Brokers" in one broker account's row name the other.
    fn named<'a>(&'a self, said: &Said, own: &str) -> Vec<&'a str> {
        let mine = self.names.iter().find(|(id, _)| id == own).map(|(_, name)| name.as_slice()).unwrap_or_default();
        self.names.iter()
            .filter(|(id, name)| id != own && name.iter().any(|w| said.words.contains(w) && !mine.contains(w)))
            .map(|(id, _)| id.as_str())
            .collect()
    }
    /// How much a row in account `b` and a transaction in account `a` look like the two sides of
    /// one move: None when either text names another of your accounts and not this one, else one
    /// point for each text that names the other's account and each that had this wording in an
    /// earlier transfer between them.
    fn fit(&self, b: &str, row: &Said, a: &str, theirs: &Said) -> Option<u8> {
        let (row_names, their_names) = (self.named(row, b), self.named(theirs, a));
        let elsewhere = |named: &[&str], wanted: &str| !named.contains(&wanted) && !named.is_empty();
        if elsewhere(&row_names, a) || elsewhere(&their_names, b) {
            return None;
        }
        Some([row_names.contains(&a), their_names.contains(&b), self.seen(b, row, a), self.seen(a, theirs, b)].into_iter().filter(|&x| x).count() as u8)
    }
    /// Whether this wording in `account` was a transfer with `to` before.
    fn seen(&self, account: &str, said: &Said, to: &str) -> bool {
        self.seen.get(&(account.to_owned(), said.wording.clone())).is_some_and(|s| s.contains(to))
    }
}
struct Said {
    words: HashSet<String>,
    wording: String,
}
/// How many times the same two wordings, between the same two accounts, have to pair up in one
/// file for the pattern to count as the bank text agreeing: a transfer that recurs (a weekly
/// top-up) is written the same way each time on both sides, a coincidence seldom so.
const RECURRING: usize = 5;
/// Which transaction elsewhere each row is offered as the other side of a transfer, and whether
/// the bank text agrees, which makes it clear enough to choose; amount and date alone only
/// suggest it, since a card payment of a round sum can mirror a transfer. Offers where the text
/// agrees go first, then the nearest in days, then where it agrees more; no two rows are offered
/// the same one, and none where either text names another of your accounts. Rows that could be a
/// transaction already in this account (other than one an earlier bank row already is), or may
/// already be imported, aren't offered one.
fn transfer_offers<'a>(b: &Budget, account: &str, matches: &'a Matches, clues: &Clues, rows: &[(Row, NaiveDate)]) -> Vec<Option<(&'a String, bool)>> {
    let mut said: HashMap<&String, Said> = HashMap::new();
    // Whether the text doesn't agree, days apart, how little it agrees, row, transaction.
    let mut pairs: Vec<(bool, i64, u8, usize, &String)> = vec![];
    // Each pairing's two wordings and the other account, and the rows each such trio pairs.
    let mut wordings: HashMap<(usize, &String), (String, String, &str)> = HashMap::new();
    let mut recurring: HashMap<(String, String, &str), HashSet<usize>> = HashMap::new();
    for (i, (r, day)) in rows.iter().enumerate() {
        let unmatched = if r.transfer_account_id.is_some() {
            matches.candidates(r.amount, r.near, *day).iter().any(|id| !matches.previously_matched.contains(id)
                && matches.target_matches(b, account, id, r.transfer_account_id.as_deref()))
        } else { matches.unmatched(r.amount, r.near, *day) };
        if r.duplicate || r.possible_duplicate || unmatched {
            continue;
        }
        let row = clues.read(&r.payee, &r.memo);
        for (apart, id) in matches.transfers(r.amount, r.near, *day) {
            let t = &b.transactions[matches.transfer_targets[id]];
            if r.transfer_account_id.as_deref().is_some_and(|target| t.account_id != target) { continue }
            let theirs = said.entry(id).or_insert_with(|| {
                clues.read(t.extra.get("importedPayee").and_then(Value::as_str).unwrap_or(&t.payee), &t.memo)
            });
            let Some(agrees) = r.transfer_account_id.as_ref().map(|_| 1).or_else(|| clues.fit(account, &row, &t.account_id, theirs)) else { continue };
            // One already given a category is the other side only when the text says so.
            if agrees == 0 && matches.filed.contains(id) { continue }
            if agrees == 0 && !row.wording.is_empty() && !theirs.wording.is_empty() {
                let trio = (row.wording.clone(), theirs.wording.clone(), t.account_id.as_str());
                recurring.entry(trio.clone()).or_default().insert(i);
                wordings.insert((i, id), trio);
            }
            pairs.push((agrees == 0, apart, 4 - agrees, i, id));
        }
    }
    for p in pairs.iter_mut().filter(|p| p.0) {
        if wordings.get(&(p.3, p.4)).is_some_and(|trio| recurring[trio].len() >= RECURRING) {
            p.0 = false;
        }
    }
    pairs.sort();
    let mut offers = vec![None; rows.len()];
    let mut taken = HashSet::new();
    for (unsure, _, _, i, id) in pairs {
        if offers[i].is_none() && taken.insert(id) {
            offers[i] = Some((id, !unsure));
        }
    }
    offers
}

/// Words that name no merchant: what card networks and banks write around one, and numbers.
const GENERIC: &[&str] = &[
    "pos", "purchase", "purchases", "payment", "payments", "card", "debit", "credit", "transfer", "transfers", "online",
    "pay", "paid", "atm", "withdrawal", "deposit", "transaction", "sale", "visa", "mastercard", "mada", "cash", "bill",
    "direct", "dd", "check", "cheque", "fee", "fees", "charge", "account", "bank", "the", "and", "for", "from", "to",
    "at", "in", "on", "of", "by", "via", "ref", "no", "id", "txn", "trx", "ach", "eft", "sepa", "standing", "order",
];
/// Bank text as merchant evidence: normalized as payee rules read it, without the numbers a bank
/// adds each time (references, card digits), or None when it names no merchant (empty, or only
/// generic words and numbers).
fn merchant(text: &str) -> Option<String> {
    let n = workflows::normalize_payee(text);
    let words: Vec<&str> = n.split(' ').filter(|w| !w.chars().all(char::is_numeric)).collect();
    (!words.iter().all(|w| GENERIC.contains(w))).then(|| words.join(" "))
}
/// What a row's original bank wording says about who was paid.
struct Wording {
    merchant: Option<String>,
    /// The payee the best payee rule renames it to, normalized; Err when equally specific rules
    /// rename it to different payees.
    rename: Result<Option<String>, ()>,
    said: Said,
}
/// What the review suggests for a row (see `Row::suggested_action`).
#[derive(Clone, Debug, PartialEq)]
struct Suggestion {
    action: &'static str,
    match_id: Option<String>,
    reason: &'static str,
}
impl Suggestion {
    fn new(action: &'static str, match_id: Option<String>, reason: &'static str) -> Self {
        Self { action, match_id, reason }
    }
    fn review(reason: &'static str) -> Self {
        Self::new("review", None, reason)
    }
}
/// How many days apart a bank row and a transaction can be for the review to suggest matching
/// them; up to ten, they're only offered.
const MATCH_DAYS: i64 = 3;
/// What the budget says about merchants, read once for a review: payee rules, and the wording
/// that names each saved schedule.
struct Evidence<'a> {
    b: &'a Budget,
    account: &'a str,
    /// Each payee rule's text and the payee it renames to, normalized.
    rules: Vec<(String, Option<String>)>,
    /// The schedules each wording names: the schedule's payee, and the bank wording of its
    /// occurrences confirmed by a bank row on this account's side.
    schedules: HashMap<String, HashSet<String>>,
    saved: HashSet<String>,
}
impl<'a> Evidence<'a> {
    fn new(b: &'a Budget, account: &'a str) -> Self {
        let rules = b.extra.get("payeeRules").and_then(Value::as_array).into_iter().flatten().map(|r| {
            let rename = r["payee"].as_str().map(workflows::normalize_payee).filter(|p| !p.is_empty());
            (workflows::normalize_payee(r["match"].as_str().unwrap_or("")), rename)
        }).collect();
        let mut schedules: HashMap<String, HashSet<String>> = HashMap::new();
        let mut saved = HashSet::new();
        for s in crate::schedules::read(b).unwrap_or_default() {
            if let Some(name) = merchant(&s.transaction.payee) {
                schedules.entry(name).or_default().insert(s.id.clone());
            }
            saved.insert(s.id);
        }
        for t in &b.transactions {
            let Some(s) = t.extra.get("scheduleId").and_then(Value::as_str) else { continue };
            // This account's side of it, confirmed by a bank row there.
            let key = if t.account_id == account { "importedPayee" } else if t.transfer_account_id.as_deref() == Some(account) { "transferImportedPayee" } else { continue };
            let confirmed = t.extra.get("bankImportMatches").and_then(|m| m.get(account)).is_some();
            if let Some(words) = t.extra.get(key).and_then(Value::as_str).and_then(merchant).filter(|_| confirmed) {
                schedules.entry(words).or_default().insert(s.to_owned());
            }
        }
        Self { b, account, rules, schedules, saved }
    }
    fn wording(&self, clues: &Clues, text: &str, memo: &str) -> Wording {
        let normalized = workflows::normalize_payee(text);
        let padded = format!(" {normalized}");
        // The longest rule text it holds from the start of a word, as `workflows::payee_rule`
        // finds it; equally long ones that rename it differently contradict each other.
        let mut best: Option<(usize, &Option<String>)> = None;
        let mut conflict = false;
        for (pattern, rename) in &self.rules {
            if pattern.is_empty() || !padded.contains(&format!(" {pattern}")) {
                continue;
            }
            let length = pattern.chars().count();
            match best {
                Some((n, _)) if length < n => {}
                Some((n, winner)) if length == n => conflict |= rename.is_some() && winner.is_some() && rename != winner,
                _ => {
                    best = Some((length, rename));
                    conflict = false;
                }
            }
        }
        Wording {
            merchant: merchant(text),
            rename: if conflict { Err(()) } else { Ok(best.and_then(|(_, r)| r.clone())) },
            said: clues.read(text, memo),
        }
    }
    /// Why candidate `id` is the row's transaction beyond its amount and date, if anything says so.
    fn evidence(&self, clues: &Clues, matches: &Matches, row: &Row, words: &Wording, id: &str) -> Option<&'static str> {
        let &(i, split) = matches.targets.get(id)?;
        let t = &self.b.transactions[i];
        let text = |key: &str| t.extra.get(key).and_then(Value::as_str).and_then(merchant);
        let same = |other: Option<String>| words.merchant.is_some() && words.merchant == other;
        // A transfer: the row names the other account, or its wording does, or was a transfer
        // with it before.
        let named = |other: &str| row.transfer_account_id.as_deref() == Some(other)
            || clues.named(&words.said, self.account).contains(&other) || clues.seen(self.account, &words.said, other);
        if split.is_some() {
            return named(&t.account_id).then_some(reason::SAME_TRANSFER);
        }
        if t.account_id != self.account {
            // The receiving side of a transfer entered in the other account, and the wording
            // this side had before.
            return (named(&t.account_id) || same(text("transferImportedPayee"))).then_some(reason::SAME_TRANSFER);
        }
        if let Some(other) = &t.transfer_account_id {
            return (named(other) || same(text("importedPayee"))).then_some(reason::SAME_TRANSFER);
        }
        let payee = merchant(&t.payee);
        // The wording the transaction came with (a text message, an earlier source).
        let same_text = same(text("importedPayee"));
        let found = match &words.rename {
            // A rule renames it: it's that payee's, or the same wording again. Another payee is
            // contradicted by the rule.
            Ok(Some(rename)) => if payee.as_ref() == Some(rename) { Some(reason::PAYEE_RULE) } else { same_text.then_some(reason::SAME_MERCHANT) },
            Ok(None) => (same(payee) || same_text).then_some(reason::SAME_MERCHANT),
            Err(()) => same_text.then_some(reason::SAME_MERCHANT),
        };
        found.or_else(|| self.scheduled(t, words))
    }
    /// An entered occurrence of a saved schedule that only this row's wording names.
    fn scheduled(&self, t: &Transaction, words: &Wording) -> Option<&'static str> {
        let s = t.extra.get("scheduleId").and_then(Value::as_str).filter(|s| self.saved.contains(*s))?;
        let rename = words.rename.as_ref().ok().and_then(Option::as_ref);
        [words.merchant.as_ref(), rename].into_iter().flatten()
            .any(|w| self.schedules.get(w).is_some_and(|ids| ids.len() == 1 && ids.contains(s)))
            .then_some(reason::SCHEDULED)
    }
    /// The suggestion for one row on its own, from its choices.
    fn suggest(&self, clues: &Clues, matches: &Matches, row: &Row, day: NaiveDate, set: &CandidateSet, words: &Wording) -> Suggestion {
        if row.duplicate {
            return Suggestion::new("skip", None, reason::KNOWN);
        }
        if row.possible_duplicate {
            return Suggestion::review(reason::POSSIBLE_DUPLICATE);
        }
        if set.candidates.is_empty() {
            return Suggestion::new("new", None, reason::NO_CANDIDATES);
        }
        if let [id] = set.transfer_candidates.as_slice() {
            return if set.transfer_sure { Suggestion::new("match", Some(id.clone()), reason::TRANSFER_SURE) } else { Suggestion::review(reason::TRANSFER_SUGGESTED) };
        }
        let mut unused = set.candidates.iter().filter(|id| !matches.previously_matched.contains(*id)).peekable();
        if unused.peek().is_none() {
            return Suggestion::review(reason::PREVIOUSLY_MATCHED);
        }
        let (mut eligible, mut close, mut near, mut structural) = (None, false, false, false);
        for id in unused {
            let Some(&(amount, when)) = matches.when.get(id) else { continue };
            if (when - day).num_days().abs() > MATCH_DAYS {
                continue;
            }
            if amount != row.amount {
                near = true;
                continue;
            }
            let (i, split) = matches.targets[id];
            let t = &self.b.transactions[i];
            // An ordinary entry here that a row going to another account would make a transfer.
            if split.is_none() && t.account_id == self.account && t.transfer_account_id.is_none() && row.transfer_account_id.is_some() {
                structural = true;
                continue;
            }
            match self.evidence(clues, matches, row, words, id) {
                Some(why) if eligible.is_none() => eligible = Some((id, why)),
                Some(_) => return Suggestion::review(reason::AMBIGUOUS),
                None => close = true,
            }
        }
        match eligible {
            Some((id, why)) => Suggestion::new("match", Some(id.clone()), why),
            None if structural => Suggestion::review(reason::STRUCTURAL),
            None if near => Suggestion::review(reason::NEAR_AMOUNT),
            None if close => Suggestion::review(reason::NO_EVIDENCE),
            None => Suggestion::review(reason::DATE_GAP),
        }
    }
}
/// A review's rows with their choices: the transfer each is offered, its pool of candidates (rows
/// on the same day with the same amount and offer share one) and what the review suggests.
struct Reviewed<'a> {
    offers: Vec<Option<(&'a String, bool)>>,
    sets: Vec<CandidateSet>,
    set_of: Vec<usize>,
    suggestions: Vec<Suggestion>,
}
/// Works out every row's choices and suggestion. `wording` is the original bank wording of rows
/// whose payee isn't it (a text message's), by place. Each row is judged on its own; then two
/// rows suggested the same transaction both wait for the user, as does a row matched to a
/// schedule's occurrence that another row could also be.
fn reviewed<'a>(b: &Budget, account: &str, matches: &'a Matches, clues: &Clues, rows: &[(Row, NaiveDate)], wording: &[Option<String>]) -> Reviewed<'a> {
    let offers = transfer_offers(b, account, matches, clues, rows);
    let mut windows = HashMap::new();
    let mut sets: Vec<CandidateSet> = vec![];
    let set_of: Vec<usize> = rows.iter().zip(&offers).map(|((row, day), transfer)| {
        let key = (row.amount, row.near, *day, row.transfer_account_id.clone(), transfer.map(|(id, sure)| (id.clone(), sure)));
        *windows.entry(key).or_insert_with(|| {
            sets.push(matches.candidate_set(b, account, row, *day, *transfer));
            sets.len() - 1
        })
    }).collect();
    let evidence = Evidence::new(b, account);
    let mut memo: HashMap<(usize, &str, &str, bool, bool), Suggestion> = HashMap::new();
    let mut suggestions: Vec<Suggestion> = rows.iter().enumerate().map(|(i, (row, day))| {
        let text = wording.get(i).and_then(Option::as_deref).filter(|w| !w.trim().is_empty()).unwrap_or(&row.payee);
        memo.entry((set_of[i], text, &row.memo, row.duplicate, row.possible_duplicate)).or_insert_with(|| {
            let words = evidence.wording(clues, text, &row.memo);
            evidence.suggest(clues, matches, row, *day, &sets[set_of[i]], &words)
        }).clone()
    }).collect();
    // Two rows can't both be one transaction: neither is suggested.
    let mut claims: HashMap<String, usize> = HashMap::new();
    for s in suggestions.iter().filter(|s| s.action == "match") {
        *claims.entry(s.match_id.clone().unwrap_or_default()).or_default() += 1;
    }
    for i in 0..suggestions.len() {
        let Some(id) = suggestions[i].match_id.clone() else { continue };
        let shared = claims[&id] > 1 || suggestions[i].reason == reason::SCHEDULED && rows.iter().enumerate().any(|(j, (other, day))| {
            j != i && !other.duplicate && sets[set_of[j]].candidates.contains(&id)
                && matches.when.get(&id).is_some_and(|(_, when)| (*when - *day).num_days().abs() <= MATCH_DAYS)
        });
        if shared {
            suggestions[i] = Suggestion::review(reason::SHARED);
        }
    }
    Reviewed { offers, sets, set_of, suggestions }
}

/// How a row is known: what its ID is made from, and for a row without the bank's ID, what an
/// older import's ID and identical rows' shared one are made from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Identity {
    pub signature: String,
    pub legacy: Option<String>,
    pub group: Option<String>,
    pub idless: bool,
    /// More IDs it's known by (see `Row::aliases`).
    pub aliases: Vec<String>,
    /// Its batch's ID (see `Row::batch`).
    pub batch: Option<String>,
}
/// What a file's rows share, counted in the order they come: a bank ID given twice keeps each
/// row's place (`fit:X`, then `fit-repeat:v2:2:X`), and identical rows without one are told apart by theirs.
#[derive(Default)]
pub(crate) struct Counter {
    fits: HashMap<String, usize>,
    keys: HashMap<String, usize>,
    legacy: HashMap<String, usize>,
}
impl Counter {
    /// The identity a transaction takes here; when not `counted`, the one it would take, leaving
    /// the next for whatever comes after.
    pub(crate) fn identity(&mut self, t: &BankTransaction, counted: bool) -> Identity {
        let next = |seen: &mut HashMap<String, usize>, key: &str| {
            let n = seen.get(key).copied().unwrap_or(0) + 1;
            if counted {
                seen.insert(key.to_string(), n);
            }
            n
        };
        if t.fit.is_empty() {
            let old = format!("{}|{}|{}", t.date, t.payee, t.amount);
            let legacy = format!("{old}|{}", next(&mut self.legacy, &old));
            // Structured encoding avoids delimiter collisions; memo distinguishes independent
            // receipts. Only truly identical rows share the per-file occurrence counter.
            let key = json!([t.date, t.payee, t.memo, t.amount]).to_string();
            let n = next(&mut self.keys, &key);
            Identity {
                signature: format!("idless:v2:{key}:{n}"),
                legacy: Some(legacy),
                group: Some(format!("idless:group:v2:{key}")),
                idless: true,
                aliases: vec![],
                batch: None,
            }
        } else {
            // A bank that gives two transactions in one file the same ID: the second keeps its
            // place in the file too, so neither is taken for the other.
            let n = next(&mut self.fits, &t.fit);
            // The counter cannot share a namespace with a literal bank ID ("X:2").
            let (signature, legacy) = if n == 1 {
                (format!("fit:{}", t.fit), None)
            } else {
                (format!("fit-repeat:v2:{n}:{}", t.fit), Some(format!("fit:{}:{n}", t.fit)))
            };
            Identity { signature, legacy, group: None, idless: false, aliases: vec![], batch: None }
        }
    }
}
/// Rows as a file gives them, each known as its place among them makes it.
fn identified(raw: Vec<BankTransaction>) -> Vec<(BankTransaction, Identity)> {
    let mut counter = Counter::default();
    raw.into_iter().map(|t| {
        let who = counter.identity(&t, true);
        (t, who)
    }).collect()
}
/// The review's rows for transactions bound for `account`, however they arrived (a file, bank
/// sync, the assistant): an id that stays the same when the same transaction comes again, whether
/// it already did, the existing transactions it could match (same amount, within ten days), and
/// what the payee rules make of it.
pub fn review(b: &Budget, account: &str, raw: Vec<BankTransaction>) -> Result<Vec<Row>, String> {
    review_near(b, account, raw.into_iter().map(|t| (t, 0)).collect())
}
/// `review` for rows that each say how far from their amount the same money may be recorded
/// elsewhere, in cents: a broker's deposit made in another currency is worth what the broker's
/// rate says, which is seldom to the cent what the bank took. Such a row's matches are the
/// transactions within that of it, and a match keeps the amount the budget already has.
pub fn review_near(b: &Budget, account: &str, raw: Vec<(BankTransaction, i64)>) -> Result<Vec<Row>, String> {
    let (raw, near): (Vec<BankTransaction>, Vec<i64>) = raw.into_iter().unzip();
    full(b, account, identified(raw), &near, &[])
}
/// `review` for rows whose payee is a reading of the bank's words rather than the words
/// themselves (a text message's): `wording` holds the original, by place, for the merchant
/// evidence the suggestions weigh.
pub fn review_worded(b: &Budget, account: &str, raw: Vec<(BankTransaction, Option<String>)>) -> Result<Vec<Row>, String> {
    let (raw, wording): (Vec<BankTransaction>, Vec<Option<String>>) = raw.into_iter().unzip();
    full(b, account, identified(raw), &[], &wording)
}
fn full(b: &Budget, account: &str, raw: Vec<(BankTransaction, Identity)>, near: &[i64], wording: &[Option<String>]) -> Result<Vec<Row>, String> {
    let mut rows = Vec::with_capacity(raw.len());
    review_each(&ReviewSession::new(b), account, raw, near, wording, |mut row, choices, _| {
        row.candidates = choices.candidates.clone();
        row.previously_matched_candidates = choices.previously_matched_candidates.clone();
        row.candidate_details = choices.candidate_details.clone();
        row.transfer_candidates = choices.transfer_candidates.clone();
        row.transfer_sure = choices.transfer_sure;
        rows.push(row);
    })?;
    Ok(rows)
}

pub fn review_compact(b: &Budget, account: &str, raw: Vec<BankTransaction>) -> Result<CompactReview, String> {
    ReviewSession::new(b).review(account, raw)
}
/// `review_near` as the phones read it.
pub fn review_compact_near(b: &Budget, account: &str, raw: Vec<(BankTransaction, i64)>) -> Result<CompactReview, String> {
    let (raw, near): (Vec<BankTransaction>, Vec<i64>) = raw.into_iter().unzip();
    compact(&ReviewSession::new(b), account, identified(raw), &near)
}
/// A compact review of rows already known (see `Identity`).
pub(crate) fn review_identified(b: &Budget, account: &str, raw: Vec<(BankTransaction, Identity)>) -> Result<CompactReview, String> {
    compact(&ReviewSession::new(b), account, raw, &[])
}
/// One immutable snapshot per bank download. Sharing the index between linked
/// accounts cannot carry a label to another budget or into a subsequent revision.
pub struct ReviewSession<'a> {
    budget: &'a Budget,
    history: std::cell::OnceCell<crate::filing::History<'a>>,
}
impl<'a> ReviewSession<'a> {
    pub fn new(budget: &'a Budget) -> Self { Self { budget, history: Default::default() } }
    pub fn review(&self, account: &str, raw: Vec<BankTransaction>) -> Result<CompactReview, String> {
        compact(self, account, identified(raw), &[])
    }
}
fn compact(session: &ReviewSession, account: &str, raw: Vec<(BankTransaction, Identity)>, near: &[i64]) -> Result<CompactReview, String> {
    let mut review = CompactReview { items: Vec::with_capacity(raw.len()), candidate_sets: vec![] };
    let mut windows = HashMap::new();
    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    review_each(session, account, raw, near, &[], |row, choices, window| {
        let candidate_set = *windows.entry(window).or_insert_with(|| {
            let mut hash = DefaultHasher::new();
            choices.hash(&mut hash);
            let bucket = buckets.entry(hash.finish()).or_default();
            // Hashes only locate a bucket: compare every identifier/detail before sharing,
            // so a collision cannot substitute another row's matching choices.
            if let Some(&index) = bucket.iter().find(|&&index| review.candidate_sets[index] == *choices) {
                index
            } else {
                let index = review.candidate_sets.len();
                review.candidate_sets.push(choices.clone());
                bucket.push(index);
                index
            }
        });
        review.items.push(CompactRow { row, candidate_set });
    })?;
    Ok(review)
}

fn review_each(
    session: &ReviewSession,
    account: &str,
    raw: Vec<(BankTransaction, Identity)>,
    // Each row's `Row::near`, in order; rows past its end have none.
    near: &[i64],
    // Each row's original bank wording when its payee isn't it (see `review_worded`).
    wording: &[Option<String>],
    // Each row, its choices, and which of the review's pools they are.
    mut emit: impl FnMut(Row, &CandidateSet, usize),
) -> Result<(), String> {
    let b = session.budget;
    // File previews and bank-sync snapshots share this boundary. Validate before the
    // match index negates transfer amounts or applies its ten-day date window.
    validate(b)?;
    if !b.accounts.iter().any(|a| a.id == account) {
        return Err(t!("Choose an account."));
    }
    if raw.iter().any(|(t, _)| !valid_date(&t.date)
        || !(-1_000_000_000_000..=1_000_000_000_000).contains(&t.amount)) {
        return Err(t!("A bank transaction has an invalid date or amount."));
    }
    let imported: HashSet<&str> = b
        .transactions
        .iter()
        .flat_map(|t| {
            let ids = t.extra.get("bankImportIds").and_then(Value::as_array);
            std::iter::once(t.id.as_str()).chain(ids.into_iter().flatten().filter_map(Value::as_str))
        })
        .chain(crate::fresh_start::bank_import_ids(b))
        .collect();
    let matches = Matches::new(b, account);
    // Keep a content key as well as the original FIT identity. Overlapping files
    // may contain different subsets of a reused ID, or list them in reverse order.
    let mut copies = HashMap::new();
    let mut saved = HashMap::new();
    let mut row_keys: HashMap<_, _> = crate::fresh_start::bank_import_rows(b)
        .map(|(id, key)| (key, id)).collect();
    let settled_rows: HashSet<_> = row_keys.values().copied().collect();
    for t in &b.transactions {
        for (id, key) in t.extra.get("bankImportRows").and_then(Value::as_object).into_iter().flatten() {
            if let Some(key) = key.as_str() { row_keys.insert(key, id.as_str()); }
        }
        let ids = t.extra.get("bankImportIds").and_then(Value::as_array);
        for id in std::iter::once(t.id.as_str()).chain(ids.into_iter().flatten().filter_map(Value::as_str)) {
            saved.insert(id, t);
        }
    }
    let mut rows = Vec::with_capacity(raw.len());
    for (index, (BankTransaction { date, payee, memo, amount, transfer_account_id, fit }, who)) in raw.into_iter().enumerate() {
        if let Some(target) = &transfer_account_id { validate_transfer(b, account, target)?; }
        let Identity { signature, legacy, group, idless, aliases, batch } = who;
        let legacy = legacy.map(|l| bank_id(account, &l));
        let group_id = group.map(|g| bank_id(account, &g));
        let mut id = bank_id(account, &signature);
        let mut reused = false;
        let mut fit_key = None;
        // SMS source IDs survive corrections to the parsed amount. A broker
        // transfer's two references can have different posting dates and rates.
        let source_id = fit.starts_with("sms:") || fit.starts_with("ibkr:");
        if !idless && !fit.is_empty() && batch.is_none() && !source_id {
            let key = json!([fit, date, amount, payee]).to_string();
            let n = copies.entry(key.clone()).or_insert(0usize);
            *n += 1;
            let detail = bank_id(account, &format!("fit-row:v2:{n}:{key}"));
            // The line as saved: in this account on its date, or the other side of a transfer, which
            // keeps the other account's date, up to TRANSFER_DAYS off (two brokers a day apart).
            let near = |other: &str| NaiveDate::parse_from_str(other, "%Y-%m-%d").ok()
                .zip(NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok())
                .is_some_and(|(a, b)| (a - b).num_days().abs() <= TRANSFER_DAYS);
            // A line an earlier version saved keeps no copy of itself. The bank's own ID, with a
            // date or an amount that still agrees, is that line with the other one corrected.
            let evidence = |t: &Transaction| t.extra.get("bankImportRows").is_some_and(|keys| keys.get(&id).is_some());
            let same = |t: &&Transaction| {
                (t.date == date && t.account_id == account && t.amount == amount)
                    || (!evidence(t) && t.account_id == account && (t.date == date || t.amount == amount))
                    || (near(&t.date) && ((t.transfer_account_id.as_deref() == Some(account) && -t.amount == amount)
                        || t.splits.iter().any(|p| ledger::transfer(p) == Some(account) && -p.amount == amount)))
            };
            let first = bank_id(account, &format!("fit:{fit}"));
            let existing = saved.get(id.as_str());
            if let Some(previous) = row_keys.get(detail.as_str()).filter(|id| imported.contains(**id)) {
                // This exact line may be in a different position, or matched to
                // a local transaction whose date and payee the user edited.
                id = (*previous).to_owned();
            } else if (existing.is_none() && imported.contains(id.as_str())
                // A legacy provider match has only its stable, account-scoped ID.
                // File IDs without row evidence are ambiguous and need review.
                && (!fit.starts_with("simplefin:") || settled_rows.contains(id.as_str())))
                || existing.is_some_and(|t| !same(t) ||
                t.extra.get("bankImportRows").is_some_and(|keys| keys.get(&id).is_some())) {
                id = detail.clone();
                reused = true;
            } else if let Some(old) = legacy.as_ref().filter(|old| saved.get(old.as_str()).is_some_and(|t|
                same(t) && t.extra.get("bankImportRows").is_none_or(|keys| keys.get(old.as_str()).is_none()))) {
                id = old.clone();
            } else if *n == 1 && first != id && saved.get(first.as_str()).is_some_and(|t| same(t)
                && t.extra.get("bankImportRows").is_none_or(|keys| keys.get(&first).is_none())) {
                id = first;
            }
            fit_key = Some(detail);
        }
        // A batch's payments once the whole entry is imported, or the entry once a payment is.
        let batch_taken = batch.as_ref().is_some_and(|whole| {
            if *whole == id { imported.contains(format!("camt-batch:{whole}").as_str()) } else { imported.contains(whole.as_str()) }
        });
        let duplicate = imported.contains(id.as_str()) || aliases.iter().any(|a| imported.contains(a.as_str())) || batch_taken;
        let possible_duplicate = !duplicate && (reused || legacy.is_some_and(|id| imported.contains(id.as_str()))
            || group_id.as_ref().is_some_and(|id| imported.contains(id.as_str())));
        let d = NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| t!("Invalid bank transaction date"))?;
        let mut row = Row {
            filing: None, reviewed_filing: None,
            id,
            fit_key,
            date,
            payee,
            memo,
            amount,
            transfer_account_id,
            duplicate,
            candidates: vec![],
            previously_matched_candidates: vec![],
            candidate_details: vec![],
            transfer_candidates: vec![],
            transfer_sure: false,
            idless,
            possible_duplicate,
            group_id,
            import_id: None,
            rename: None,
            category_id: None,
            at: None,
            aliases,
            batch,
            refund_of: None,
            statement_charge: None,
            schedule_link: None,
            near: near.get(index).copied().unwrap_or(0).clamp(0, amount.abs()),
            suggested_action: String::new(),
            suggested_match_id: None,
            match_reason: String::new(),
        };
        let t = new_transaction(b, account, &row);
        row.rename = Some(t.payee).filter(|p| row.transfer_account_id.is_none() && *p != row.payee);
        row.category_id = t.splits.first().and_then(|s| s.category_id.clone());
        rows.push((row, d));
    }
    let clues = Clues::new(b);
    let Reviewed { offers, sets, set_of, suggestions } = reviewed(b, account, &matches, &clues, &rows, wording);
    let refunds = refund_offers(b, account, &matches, &rows, &offers);
    let statements = statement_charges(b, account, rows.iter().map(|(r, day)| (r, *day)));
    let links = schedule_links(b, account, rows.iter().map(|(r, day)| (r, *day)));
    for ((((((mut row, _), refund), suggestion), set), statement), link) in rows.into_iter().zip(refunds).zip(suggestions).zip(set_of).zip(statements).zip(links) {
        row.refund_of = refund;
        row.statement_charge = statement;
        row.schedule_link = link;
        row.suggested_action = suggestion.action.into();
        row.suggested_match_id = suggestion.match_id;
        row.match_reason = suggestion.reason.into();
        // SMS already classified its own reading. It calls this one row at a
        // time for duplicate detection, so never rescan history on that path.
        if wording.is_empty() && row.amount < 0 && row.suggested_action == "new"
            && sets[set].transfer_candidates.is_empty() && row.transfer_account_id.is_none() && !row.duplicate {
            let index = session.history.get_or_init(|| crate::filing::History::new(b));
            row.filing = index.review(&row, account, row.rename.as_deref().unwrap_or(&row.payee), row.category_id.is_some());
        }
        emit(row, &sets[set], set);
    }
    Ok(())
}
/// The lender's charge each row of a planned loan's own account is for (`Row::statement_charge`):
/// a debit that is no transfer and isn't known already, within seven days of exactly one of the
/// plan's due dates, the only row of the file for that installment, for an installment with
/// nothing charged yet but the plan's own estimates. Its parts are those estimates' when the row
/// is what they came to, or all interest for a loan with no fees or escrow; anything else is
/// left for the person to say (the loan's charge review), never guessed.
fn statement_charges<'a>(b: &Budget, account: &str, rows: impl Iterator<Item = (&'a Row, NaiveDate)>) -> Vec<Option<StatementCharge>> {
    let rows: Vec<(&Row, NaiveDate)> = rows.collect();
    let none = || vec![None; rows.len()];
    let Some(loan) = crate::loan_records::loan_for(b, account).filter(|l| l.automatic()) else { return none() };
    let (Some(plan), Some(record)) = (loan.plan(), loan.record.as_ref()) else { return none() };
    let effective = format!("{}-01", plan.effective_month);
    let periods: Vec<Option<String>> = rows.iter().map(|(r, day)| {
        let lender = !r.duplicate && r.amount < 0 && r.transfer_account_id.is_none() && r.date >= effective;
        lender.then(|| statement_period(plan, *day)).flatten()
    }).collect();
    let index = crate::loan_charges::ChargeIndex::new(b);
    let plain = record.monthly_fees == 0 && plan.monthly_escrow.unwrap_or(0) == 0;
    periods.iter().zip(&rows).map(|(due, (row, _))| {
        let due = due.as_ref()?;
        if periods.iter().filter(|p| p.as_ref() == Some(due)).count() > 1 {
            return None;
        }
        let period = crate::loan_charges::ChargePeriod::Due(due.clone());
        let estimates: Vec<(&str, crate::loan_records::Charge)> = index.for_loan(account)
            .filter(|f| f.period == period)
            .map(|f| f.charge.clone().filter(|c| c.source == crate::loan_records::ChargeSource::Generated && f.split_index.is_none())
                .map(|c| (f.transaction_id.as_str(), c)))
            .collect::<Option<_>>()?;
        let estimated = estimates.iter().map(|(_, c)| c.total().unwrap_or(i64::MAX)).fold(0i64, i64::saturating_add);
        // Nothing but the plan's own estimates may cover it: history, a statement or a cost line
        // already there is evidence the person has to weigh.
        if index.due_charged(account, due) != estimated || estimates.iter().any(|(_, c)| c.unclassified > 0) {
            return None;
        }
        let amount = row.amount.checked_neg()?;
        let mut ch = StatementCharge { due_date: due.clone(), interest: 0, fees: 0, escrow: 0, replaces: vec![], estimated };
        if !estimates.is_empty() && estimated == amount {
            for (_, c) in &estimates {
                (ch.interest, ch.fees, ch.escrow) = (ch.interest + c.interest, ch.fees + c.fees, ch.escrow + c.escrow);
            }
        } else if plain {
            ch.interest = amount;
        } else {
            return None;
        }
        ch.replaces = estimates.iter().map(|(id, _)| id.to_string()).collect();
        ch.replaces.sort();
        Some(ch)
    }).collect()
}
/// The unentered occurrence of a saved schedule each row may be (`Row::schedule_link`): the next
/// occurrence of a schedule of this account that isn't paused or a loan plan's own (a loan's
/// payment answers its plan's occurrence review instead), for the row's exact signed amount and
/// transfer, due within three days of it. Only when exactly one occurrence fits the row and no
/// other row of the file fits that occurrence: the person confirms which it is, never the review.
fn schedule_links<'a>(b: &Budget, account: &str, rows: impl Iterator<Item = (&'a Row, NaiveDate)>) -> Vec<Option<ScheduleLink>> {
    let rows: Vec<(&Row, NaiveDate)> = rows.collect();
    let none = || vec![None; rows.len()];
    let Ok(list) = crate::schedules::read(b) else { return none() };
    if list.is_empty() {
        return none();
    }
    let linked = crate::loan_writes::linked_schedules(b);
    let entered: HashSet<_> = crate::schedules::posted_occurrences(b).collect();
    let open: Vec<(&crate::schedules::Schedule, &str, NaiveDate)> = list.iter()
        .filter(|s| !s.paused && !linked.contains(&s.id) && s.transaction.account_id == account)
        .filter_map(|s| {
            let due = s.next_date.as_deref()?;
            let day = NaiveDate::parse_from_str(due, "%Y-%m-%d").ok()?;
            let posted = entered.contains(&(s.id.as_str(), due));
            (!posted).then_some((s, due, day))
        })
        .collect();
    let fits: Vec<Vec<usize>> = rows.iter().map(|(r, day)| {
        if r.duplicate {
            return vec![];
        }
        open.iter().enumerate()
            .filter(|(_, (s, _, due))| s.transaction.amount == r.amount && s.transaction.transfer_account_id == r.transfer_account_id
                && (*due - *day).num_days().abs() <= 3)
            .map(|(i, _)| i).collect()
    }).collect();
    fits.iter().map(|f| {
        let [one] = f.as_slice() else { return None };
        if fits.iter().filter(|g| g.contains(one)).count() > 1 {
            return None;
        }
        let (s, due, _) = open[*one];
        Some(ScheduleLink { schedule_id: s.id.clone(), scheduled_date: due.to_owned(), payee: s.transaction.payee.clone() })
    }).collect()
}
/// The plan's one due date within seven days of `day` (`loan_timeline::REVIEW_DAYS`), if one.
fn statement_period(plan: &crate::loan_records::PayoffPlan, day: NaiveDate) -> Option<String> {
    let first = crate::calendar::parse_date(&plan.first_due_date).ok()?;
    let months = crate::calendar::months_between(first, day);
    let near: Vec<NaiveDate> = [months - 1, months, months + 1].into_iter()
        .filter_map(|m| u32::try_from(m).ok())
        .filter_map(|m| crate::calendar::monthly_date(first, plan.due_day, m).ok())
        .filter(|due| (*due - day).num_days().abs() <= crate::loan_timeline::REVIEW_DAYS)
        .collect();
    match near.as_slice() {
        [due] => Some(due.to_string()),
        _ => None,
    }
}
/// How long after a purchase its refund may come.
const REFUND_DAYS: i64 = 90;
/// A purchase a refund may be of.
struct Purchase<'a> {
    id: &'a str,
    date: NaiveDate,
    payee: &'a str,
    /// Its payee's name, and its bank text without numbers, to tell the shop by.
    name: String,
    wording: String,
    amount: i64,
    category: Option<&'a str>,
    /// The saved purchase, for its line's detail; `None` for a row of the file, which has none yet.
    saved: Option<&'a Transaction>,
}
/// Which purchase each row may be a refund of: money in that could be nothing already here and
/// isn't offered as a transfer, into an account on the budget, after a purchase from the same
/// payee (by the name the payee rules give it, or its bank text without numbers) in that account
/// in the 90 days before, in the budget or the file. Purchases of the same amount say which, else
/// larger ones (a partial refund). One purchase gives its category; several, theirs when they
/// agree on one, else none (it's only said they may be).
fn refund_offers(b: &Budget, account: &str, matches: &Matches, rows: &[(Row, NaiveDate)], offers: &[Option<(&String, bool)>]) -> Vec<Option<RefundOf>> {
    if !b.accounts.iter().any(|a| a.id == account && a.on_budget()) || rows.iter().all(|(r, _)| r.amount <= 0) {
        return vec![None; rows.len()];
    }
    // A category, not the Uncategorized an import gives spending.
    fn category<'a>(b: &Budget, c: Option<&'a str>) -> Option<&'a str> {
        c.filter(|c| !workflows::placeholder(b, c))
    }
    let mut credits = rows.iter().filter(|(r, _)| r.amount > 0).map(|(_, d)| *d);
    let first = credits.next().expect("at least one credit");
    let (start, end) = credits.fold((first, first), |(lo, hi), d| (lo.min(d), hi.max(d)));
    let in_range = |day: NaiveDate| day <= end && (start - day).num_days() <= REFUND_DAYS;
    let mut purchases: Vec<Purchase> = b.transactions.iter()
        .filter(|t| t.account_id == account && t.amount < 0 && t.transfer_account_id.is_none() && !ledger::starting_balance(t))
        .filter(|t| matches!(t.splits.as_slice(), [s] if ledger::transfer(s).is_none()))
        .filter_map(|t| Some(Purchase {
            id: &t.id,
            date: NaiveDate::parse_from_str(&t.date, "%Y-%m-%d").ok().filter(|day| in_range(*day))?,
            payee: &t.payee,
            name: bank_csv::plain(&t.payee),
            wording: wording(t.extra.get("importedPayee").and_then(Value::as_str).unwrap_or(&t.payee)),
            amount: t.amount,
            category: category(b, t.splits[0].category_id.as_deref()),
            saved: Some(t),
        }))
        .collect();
    purchases.extend(rows.iter().filter(|(r, day)| r.amount < 0 && !r.duplicate && in_range(*day)).map(|(r, day)| {
        let payee = r.rename.as_deref().unwrap_or(&r.payee);
        Purchase { id: &r.id, date: *day, payee, name: bank_csv::plain(payee), wording: wording(&r.payee), amount: r.amount, category: category(b, r.category_id.as_deref()), saved: None }
    }));
    // Search the two merchant keys independently. Keep date order inside
    // each bucket and count a purchase matching both keys only once.
    purchases.sort_unstable_by_key(|p| p.date);
    let mut names: HashMap<&str, Vec<&Purchase>> = HashMap::new();
    let mut descriptions: HashMap<&str, Vec<&Purchase>> = HashMap::new();
    for p in &purchases {
        if !p.name.is_empty() { names.entry(&p.name).or_default().push(p); }
        if !p.wording.is_empty() { descriptions.entry(&p.wording).or_default().push(p); }
    }
    rows.iter().zip(offers).map(|((r, day), offer)| {
        if r.amount <= 0 || r.transfer_account_id.is_some() || r.duplicate || r.possible_duplicate || offer.is_some() || !matches.candidates(r.amount, r.near, *day).is_empty() {
            return None;
        }
        let (name, said) = (bank_csv::plain(r.rename.as_deref().unwrap_or(&r.payee)), wording(&r.payee));
        let mut before = Vec::new();
        for (by_text, list) in [(false, names.get(name.as_str())), (true, descriptions.get(said.as_str()))] {
            let Some(list) = list else { continue };
            let end = list.partition_point(|p| p.date <= *day);
            let start = list[..end].partition_point(|p| (*day - p.date).num_days() > REFUND_DAYS);
            before.extend(list[start..end].iter().copied().filter(|p| !by_text || name.is_empty() || p.name != name));
        }
        let exact: Vec<&Purchase> = before.iter().copied().filter(|p| -p.amount == r.amount).collect();
        let these = if exact.is_empty() { before.into_iter().filter(|p| -p.amount > r.amount).collect() } else { exact };
        let latest = these.iter().max_by_key(|p| (p.date, p.id))?;
        let agreed = these.iter().all(|p| p.category == these[0].category);
        let category = these[0].category.filter(|_| agreed);
        // Detail only from the purchases themselves, all saved, all with the same active child
        // (03b's `refund_child`): a purchase of this file has none yet, so it gives none.
        // (The resolver reads the whole budget: asked only when every purchase has a child at all.)
        let saved: Option<Vec<(&Transaction, &Split)>> = these.iter()
            .map(|p| p.saved.filter(|t| crate::subcategories::child_of(&t.splits[0]).is_some()).map(|t| (t, &t.splits[0])))
            .collect();
        let subcategory = category.zip(saved).and_then(|(parent, saved)| crate::payee_rules::refund_child(b, account, parent, &saved));
        Some(RefundOf {
            id: latest.id.to_string(),
            date: latest.date.format("%Y-%m-%d").to_string(),
            payee: latest.payee.to_string(),
            amount: latest.amount,
            category_id: category.map(String::from),
            subcategory_id: subcategory,
            purchases: these.len(),
        })
    }).collect()
}
/// The IDs a row is kept under besides its own: identical rows' shared one, its aliases, and its
/// batch's mark on a payment.
fn more_ids(r: &Row) -> Vec<String> {
    let batch = r.batch.as_ref().filter(|whole| **whole != r.id).map(|whole| format!("camt-batch:{whole}"));
    r.group_id.iter().chain(&r.aliases).cloned().chain(batch).collect()
}
/// A new transaction for an imported row, keeping the bank's payee text, with the payee rules applied.
pub(crate) fn new_transaction(b: &Budget, account: &str, r: &Row) -> Transaction {
    let mut extra = json!({"approved": false, "bankImportIds": [r.id], "bankImportMatches": {account: r.id}});
    extra["bankImportIds"].as_array_mut().unwrap().extend(more_ids(r).into_iter().map(Value::from));
    if let Some(key) = &r.fit_key { extra["bankImportRows"] = json!({&r.id: key}); }
    if !r.payee.trim().is_empty() {
        extra["importedPayee"] = json!(r.payee);
    }
    let mut t = Transaction {
        id: r.id.clone(),
        date: r.date.clone(),
        account_id: account.into(),
        payee: r.payee.clone(),
        memo: r.memo.clone(),
        amount: r.amount,
        status: Cleared::Cleared,
        splits: vec![Split {
            category_id: None,
            amount: r.amount,
            extra: Default::default(),
        }],
        transfer_account_id: r.transfer_account_id.clone(),
        transfer_status: r.transfer_account_id.as_ref().map(|_| Cleared::Uncleared),
        extra: extra.as_object().unwrap().clone().into(),
    };
    if let Some(target) = &r.transfer_account_id {
        let on_budget = |id: &str| b.accounts.iter().any(|a| a.id == id && a.on_budget());
        t.payee.clear();
        if on_budget(account) == on_budget(target) { t.splits.clear(); }
    } else {
        workflows::apply_payee_rules(b, &mut t);
    }
    t
}
/// The category imported spending waits in until the user files it: the budget's own
/// "Uncategorized", or one made for it.
pub(crate) fn uncategorized(b: &mut Budget) -> String {
    let category = b
        .categories
        .iter()
        .find(|c| crate::domain::PLACEHOLDER_NAMES.contains(&c.name.as_str()))
        .map(|c| c.id.clone())
        .unwrap_or(crate::domain::PLACEHOLDER_ID.into());
    if !b.categories.iter().any(|c| c.id == category) {
        b.categories.push(Category {
            id: category.clone(),
            name: "Uncategorized".into(),
            group: "Needs review".into(),
            target: 0,
            extra: Default::default(),
        });
    }
    category
}
/// Whether a choice is the suggestion the row came with, untouched: a client sends a row's
/// `suggested_action` back only when the user left the choice to the review.
fn took_suggestion(c: &Choice) -> bool {
    let r = &c.row;
    !r.suggested_action.is_empty() && c.action != "skip" && c.action == r.suggested_action
        && (c.action != "match" || c.match_id == r.suggested_match_id)
}
/// What the review would suggest for each chosen row now, from the budget as it is: a choice
/// that took the suggestion is applied only while it's still the suggestion.
fn suggestions_now(b: &Budget, account: &str, matches: &Matches, imported: &HashSet<String>, choices: &[Choice]) -> Vec<Suggestion> {
    let rows: Vec<(Row, NaiveDate)> = choices.iter().map(|c| {
        let mut row = c.row.clone();
        let day = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d").ok();
        let batch_taken = row.batch.as_ref().is_some_and(|whole| {
            if *whole == row.id { imported.contains(&format!("camt-batch:{whole}")) } else { imported.contains(whole) }
        });
        // A row whose date can't be read goes no further (see `apply`); here it's set aside.
        row.duplicate = day.is_none() || imported.contains(&row.id) || row.aliases.iter().any(|a| imported.contains(a)) || batch_taken;
        row.possible_duplicate = !row.duplicate && (row.possible_duplicate || row.group_id.as_ref().is_some_and(|g| imported.contains(g)));
        row.near = row.near.clamp(0, row.amount.abs());
        (row, day.unwrap_or_default())
    }).collect();
    reviewed(b, account, matches, &Clues::new(b), &rows, &[]).suggestions
}
/// The refund offer each chosen row has now: worked out again from the budget, the rules and the
/// other rows being added (a skipped row is no purchase), never taken from the review sent back.
fn refunds_now(b: &Budget, account: &str, matches: &Matches, imported: &HashSet<String>, choices: &[Choice]) -> Vec<Option<RefundOf>> {
    let rows: Vec<(Row, NaiveDate)> = choices.iter().map(|c| {
        let mut row = c.row.clone();
        let day = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d").ok();
        row.duplicate = day.is_none() || c.action == "skip" || imported.contains(&row.id);
        row.near = row.near.clamp(0, row.amount.abs());
        let t = new_transaction(b, account, &row);
        row.rename = Some(t.payee).filter(|p| row.transfer_account_id.is_none() && *p != row.payee);
        row.category_id = t.splits.first().and_then(|s| s.category_id.clone());
        (row, day.unwrap_or_default())
    }).collect();
    let offers = transfer_offers(b, account, matches, &Clues::new(b), &rows);
    refund_offers(b, account, matches, &rows, &offers)
}
/// Applies the person's choices for an account's reviewed rows, then drops any child a changed line
/// can no longer carry (plan 3.6: a purchase joined to a broker transfer loses its subcategory). The
/// phones' `bankApply`, the desktop, SimpleFIN, IBKR and the assistant all come through here.
pub fn apply(b: Budget, account: &str, choices: Vec<Choice>) -> Result<Budget, String> {
    apply_from(b, account, choices, Source::Statement)
}

/// Records a bank connection's account as synced through `through` (its `simplefin.lastSync`),
/// after its rows came in (`bankApply` with `through`). An account no longer linked is refused.
pub fn synced_through(mut b: Budget, account: &str, through: &str) -> Result<Budget, String> {
    NaiveDate::parse_from_str(through, "%Y-%m-%d").map_err(|_| t!("Invalid sync date"))?;
    let link = b
        .accounts
        .iter_mut()
        .find(|a| a.id == account)
        .and_then(|a| a.extra.get_mut("simplefin"))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| t!("This account isn't linked to SimpleFIN anymore."))?;
    link.insert("lastSync".into(), json!(through));
    Ok(b)
}

/// An alert identifies a payment, but only a bank statement can clear it.
/// Decide that at the write, before creating any evidence or projection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source { Statement, Alert }

pub(crate) fn apply_from(b: Budget, account: &str, choices: Vec<Choice>, source: Source) -> Result<Budget, String> {
    let touched = crate::subcategories::Touched::all();
    let before = crate::subcategories::Before::capture(&b, &touched);
    let mut b = apply_choices(b, account, choices, source)?;
    crate::subcategories::settle(&before, &mut b, &touched)?;
    crate::financial::local(&mut b, None)?;
    Ok(b)
}

fn apply_choices(mut b: Budget, account: &str, choices: Vec<Choice>, source: Source) -> Result<Budget, String> {
    let settles = source == Source::Statement;
    validate(&b)?;
    if !b.accounts.iter().any(|a| a.id == account) {
        return Err(t!("Account not found"));
    }
    let mut imported = import_ids(&b);
    crate::filing::validate_choices(&b, account, &choices, &imported)?;
    let saved: HashSet<String> = b.transactions.iter().map(|t| t.id.clone()).collect();
    let matches = Matches::new(&b, account);
    // Hints are only hints: a choice that took one is worked out again. One imported since is
    // passed over below, as it always was.
    if choices.iter().any(took_suggestion) {
        let now = suggestions_now(&b, account, &matches, &imported, &choices);
        for (c, now) in choices.iter().zip(now) {
            if took_suggestion(c) && now.reason != reason::KNOWN && (now.action != c.action || now.match_id != c.match_id) {
                return Err(t!("The budget or this change is different from what you reviewed. Review it again."));
            }
        }
    }
    let mut used = HashSet::new();
    let now = Utc::now();
    // Rows without the bank's time are added now, a millisecond apart, so the register shows a
    // day's rows in the order the statement does: a newest-first file's first row is the newest.
    let count = choices.len();
    let newest_first = {
        let steps = choices.windows(2).map(|w| w[1].row.date.cmp(&w[0].row.date));
        let (back, forward) = steps.fold((0, 0), |(b, f), o| match o {
            std::cmp::Ordering::Less => (b + 1, f),
            std::cmp::Ordering::Greater => (b, f + 1),
            std::cmp::Ordering::Equal => (b, f),
        });
        back > forward
    };
    // Refunds imported, the purchase whose category each takes, and the offer as it is now.
    let mut refunds: Vec<(String, RefundOf, Option<RefundOf>)> = vec![];
    let mut fresh = if choices.iter().any(|c| c.action == "new" && c.row.refund_of.is_some()) {
        refunds_now(&b, account, &matches, &imported, &choices)
    } else {
        vec![]
    };
    // A lender's charge used as reviewed, read again from the budget as it is now.
    let mut statements_now = if choices.iter().any(|c| c.action == "new" && c.row.statement_charge.is_some()) {
        let days = choices.iter().map(|c| NaiveDate::parse_from_str(&c.row.date, "%Y-%m-%d").map_err(|_| t!("Invalid date")))
            .collect::<Result<Vec<_>, _>>()?;
        statement_charges(&b, account, choices.iter().map(|c| &c.row).zip(days))
    } else {
        vec![]
    };
    let mut statements: Vec<(String, StatementCharge, Option<StatementCharge>)> = vec![];
    // A schedule's occurrence the person confirmed a row is, read again from the budget as it is now.
    let links_now = if choices.iter().any(|c| c.action == "schedule") {
        let days = choices.iter().map(|c| NaiveDate::parse_from_str(&c.row.date, "%Y-%m-%d").map_err(|_| t!("Invalid date")))
            .collect::<Result<Vec<_>, _>>()?;
        schedule_links(&b, account, choices.iter().map(|c| &c.row).zip(days))
    } else {
        vec![]
    };
    let mut linked: Vec<ScheduleLink> = vec![];
    let mut accepted = HashSet::new();
    for (i, c) in choices.into_iter().enumerate() {
        let offset = if newest_first { count - 1 - i } else { i };
        if c.action == "skip" {
            continue;
        }
        let r = c.row;
        if let Some(target) = &r.transfer_account_id { validate_transfer(&b, account, target)?; }
        if let Some(id) = &r.import_id {
            if !r.idless || !matches!(c.action.as_str(), "new" | "schedule") || !id.starts_with("bank:manual:") || id.len() > 100 || id.len() < 24 {
                return Err(t!("Preview this file again before importing a separate transaction."));
            }
        }
        let identity = r.import_id.as_deref().unwrap_or(&r.id);
        if !accepted.insert(identity.to_owned()) {
            return Err(t!("The budget or this change is different from what you reviewed. Review it again."));
        }
        if imported.contains(identity) {
            continue;
        }
        // A batch's payments and the whole entry are never both imported.
        if let Some(whole) = &r.batch {
            if if *whole == r.id { imported.contains(&format!("camt-batch:{whole}")) } else { imported.contains(whole) } {
                continue;
            }
        }
        if c.action == "match" {
            let id = c
                .match_id
                .as_ref()
                .ok_or_else(|| t!("Choose the matching transaction"))?;
            if !used.insert(id.clone()) {
                return Err(t!("Two imported rows cannot match the same local transaction. Review the selections."));
            }
            let (index, split) = match (matches.targets.get(id), matches.transfer_targets.get(id)) {
                (Some(&target), _) => target,
                (None, Some(&index)) => (index, None),
                _ => return Err(t!("Matching transaction changed or was already matched. Preview again.")),
            };
            if !matches.target_matches(&b, account, id, r.transfer_account_id.as_deref()) {
                return Err(t!("The matching transaction uses a different transfer account. Preview again."));
            }
            // A default match from an older preview must not silently consume another
            // payment that was imported meanwhile. Refreshed previews allow explicit matches.
            if matches.previously_matched.contains(id) && !r.previously_matched_candidates.contains(id) {
                return Err(t!("Matching transaction was imported since this preview. Preview again."));
            }
            let on_budget = |id: &str| b.accounts.iter().any(|a| a.id == id && a.on_budget());
            let same_side = on_budget(&b.transactions[index].account_id) == on_budget(account);
            let target_same_side = r.transfer_account_id.as_deref().is_some_and(|target| on_budget(target) == on_budget(account));
            let t = &mut b.transactions[index];
            let previous = match split {
                Some(i) => ledger::status(&t.splits[i]),
                None if t.account_id == account => t.status,
                None => t.transfer_status.unwrap_or(Cleared::Uncleared),
            };
            let apart = days_apart(&t.date, &r.date)?;
            if apart > MATCH_WINDOW_DAYS {
                return Err(t!("Matching transaction is more than ten days apart."));
            }
            if let Some(split) = split {
                let part = &mut t.splits[split];
                if ledger::transfer(part) != Some(account) || !same(-part.amount, &r) {
                    return Err(t!("Matching account or amount changed. Preview again."));
                }
                if settles && ledger::status(part) != Cleared::Reconciled {
                    part.extra.insert("transferStatus".into(), json!("cleared"));
                }
                part.extra.entry("bankImportIds").or_insert(json!([]))
                    .as_array_mut().ok_or_else(|| t!("Invalid bank identifiers"))?.push(json!(r.id));
            } else if t.account_id == account && same(t.amount, &r) {
                if settles && t.status != Cleared::Reconciled {
                    t.status = Cleared::Cleared
                }
                if let Some(target) = &r.transfer_account_id {
                    if t.transfer_account_id.is_none() {
                        t.transfer_account_id = Some(target.clone());
                        t.transfer_status = Some(Cleared::Uncleared);
                        t.payee.clear();
                        if target_same_side { t.splits.clear(); }
                    }
                }
            } else if t.transfer_account_id.as_deref() == Some(account) && same(-t.amount, &r) {
                if settles && t.transfer_status != Some(Cleared::Reconciled) {
                    t.transfer_status = Some(Cleared::Cleared)
                }
            } else if matches.transfer_targets.contains_key(id) && same(-t.amount, &r) && apart <= TRANSFER_DAYS {
                // Its other side, from money moved between your own accounts: they become one
                // transfer, so the move isn't counted as spending or income. Between budget
                // accounts it needs no category; across the budget's edge it keeps its own.
                t.transfer_account_id = Some(account.into());
                t.transfer_status = Some(if settles { Cleared::Cleared } else { Cleared::Uncleared });
                t.payee.clear();
                if same_side {
                    t.splits.clear();
                }
                if !r.memo.is_empty() {
                    t.extra.insert("transferSource".into(), json!({"memo": r.memo}));
                }
            } else {
                return Err(t!("Matching account or amount changed. Preview again."));
            }
            if let Some(key) = &r.fit_key {
                t.extra.entry("bankImportRows").or_insert(json!({}))
                    .as_object_mut().ok_or_else(|| t!("Invalid bank identifiers"))?.insert(r.id.clone(), json!(key));
            }
            if split.is_none() {
                t.extra.entry("bankImportMatches").or_insert(json!({}))
                    .as_object_mut().ok_or_else(|| t!("Invalid bank matches"))?.insert(account.into(), json!(r.id));
            }
            t.extra
                .entry("bankImportIds")
                .or_insert(json!([]))
                .as_array_mut()
                .ok_or_else(|| t!("Invalid bank identifiers"))?
                .push(json!(r.id));
            let ids = t.extra.get_mut("bankImportIds").and_then(Value::as_array_mut).expect("checked above");
            for more in more_ids(&r) {
                if !ids.iter().any(|id| id.as_str() == Some(more.as_str())) { ids.push(json!(more)); }
            }
            if settles && crate::posting_facts::enabled(b.schema_version) {
                crate::posting_facts::matched(t, account, split, previous, &r, more_ids(&r))?;
            } else if settles && previous == Cleared::Cleared {
                crate::ordered_edits::actions::legacy::matched(t, &r.id)?;
            }
            if t.account_id == account && !r.payee.trim().is_empty() {
                t.extra.entry("importedPayee").or_insert_with(|| json!(r.payee));
            } else if split.is_none() && t.transfer_account_id.as_deref() == Some(account) && !r.payee.trim().is_empty() {
                // This side's wording, which tells the next transfer between them apart.
                t.extra.entry("transferImportedPayee").or_insert_with(|| json!(r.payee));
            }
            t.extra.insert("approved".into(), json!(false));
        } else if c.action == "new" || c.action == "schedule" {
            // Added as a schedule's occurrence: only the one the review offered, and still the one now.
            let link = if c.action == "schedule" {
                let reviewed = r.schedule_link.clone().ok_or_else(|| t!("Review every imported row before saving."))?;
                if links_now.get(i).and_then(Option::as_ref) != Some(&reviewed) {
                    return Err(t!("The budget or this change is different from what you reviewed. Review it again."));
                }
                Some(reviewed)
            } else {
                None
            };
            let mut t = new_transaction(&b, account, &r);
            if let Some(pick) = &r.reviewed_filing {
                let [line] = t.splits.as_mut_slice() else { return Err(t!("Review every imported row before saving.")) };
                // Leaving it for review must not mark spending as deliberately Unassigned.
                line.category_id.clone_from(&pick.category_id);
                crate::subcategories::set_child(line, pick.subcategory_id.clone());
            }
            t.id = identity.to_owned();
            if !settles { t.status = Cleared::Uncleared; }
            if let Some(link) = &link {
                link_occurrence(&b, &mut t, link);
                linked.push(link.clone());
            }
            // When the bank says it happened, or else now plus the row's offset.
            let at = r.at.as_deref().and_then(|at| DateTime::parse_from_rfc3339(at).ok());
            let at = at.map_or(now + chrono::Duration::milliseconds(offset as i64), |at| at.with_timezone(&Utc));
            t.set_created_at(&stamp(at));
            let on_budget = |id: &str| b.accounts.iter().any(|a| a.id == id && a.on_budget());
            let spending = t.amount < 0 && on_budget(account)
                || t.amount > 0 && !on_budget(account) && t.transfer_account_id.as_deref().is_some_and(on_budget);
            if spending && t.splits.len() == 1 && t.splits[0].category_id.is_none()
                && crate::ledger::transfer(&t.splits[0]).is_none()
            {
                t.splits[0].category_id = Some(uncategorized(&mut b));
            }
            if let Some(refund) = r.refund_of.clone().filter(|_| t.amount > 0) {
                refunds.push((t.id.clone(), refund, fresh.get_mut(i).and_then(Option::take)));
            }
            if let Some(charge) = r.statement_charge.clone() {
                statements.push((t.id.clone(), charge, statements_now.get_mut(i).and_then(Option::take)));
            }
            if settles && crate::posting_facts::enabled(b.schema_version) && c.action == "new" && r.import_id.is_none()
                && r.id.starts_with("bank:") {
                crate::posting_facts::matched(&mut t, account, None, Cleared::Uncleared, &r, more_ids(&r))?;
            }
            b.transactions.push(t);
        } else {
            return Err(t!("Review every imported row before saving."));
        }
        imported.insert(identity.to_owned());
        imported.extend(more_ids(&r));
        imported.insert(r.id);
    }
    // A refund takes its purchase's category, when it has none and the purchase (in the budget,
    // or this file) still has that category.
    // Its child too, when the review showed one and the purchases, read again now, still all
    // have it: never one the person didn't see, and never beside a category it already had.
    for (id, refund, now) in refunds {
        let Some(category) = refund.category_id else { continue };
        let still = b.transactions.iter().any(|t| {
            t.id == refund.id && t.account_id == account && t.amount < 0 && matches!(t.splits.as_slice(), [s] if s.category_id.as_deref() == Some(category.as_str()))
        });
        let child = now.filter(|now| now.category_id.as_deref() == Some(category.as_str()))
            .and_then(|now| now.subcategory_id).filter(|c| refund.subcategory_id.as_deref() == Some(c.as_str()));
        if let (true, Some(t)) = (still, b.transactions.iter_mut().find(|t| t.id == id)) {
            if let [s] = t.splits.as_mut_slice() {
                if s.category_id.is_none() {
                    crate::subcategories::set_pair(s, Some(category), child);
                }
            }
        }
    }
    // The schedules whose occurrences rows were confirmed as move on past them.
    if !linked.is_empty() {
        let mut list = crate::schedules::read(&b)?;
        for link in &linked {
            if let Some(s) = list.iter_mut().find(|s| s.id == link.schedule_id && s.next_date.as_deref() == Some(link.scheduled_date.as_str())) {
                s.next_date = crate::schedules::next(&link.scheduled_date, &s.anchor_date, &s.frequency)?;
            }
        }
        // A one-time schedule is done once its occurrence is in.
        list.retain(|s| s.next_date.is_some());
        crate::stored::save_read(&mut b, &list);
    }
    // The lender's charges first, each the statement's figure for its installment in place of the
    // estimates the review showed it replacing; a different reading now is a new review.
    for (id, reviewed, now) in statements {
        if now.as_ref() != Some(&reviewed) {
            return Err(t!("The budget or this change is different from what you reviewed. Review it again."));
        }
        let StatementCharge { due_date, interest, fees, escrow, replaces, .. } = reviewed;
        b = crate::loan_writes::repair_charge(b, &json!({"loanAccountId": account, "dueDate": due_date, "action": "useStatement",
            "transactionId": id, "interest": interest, "fees": fees, "escrow": escrow, "replaces": replaces}))?;
    }
    // A planned loan's charges for the payments this import adds (`loan_writes::generate_for_new`),
    // once every row of the batch is in: what they cover together, less what is charged already.
    let added = loan_payments_added(&b, account, &saved);
    crate::loan_writes::generate_for_new(&mut b, &added)?;
    validate(&b)?;
    Ok(b)
}

/// A row added as a schedule's occurrence: marked as it (`scheduleId`, `scheduledDate`), as an
/// entered occurrence is, and given the schedule's category (and its child, while it holds) when
/// the payee rules gave it none.
fn link_occurrence(b: &Budget, t: &mut Transaction, link: &ScheduleLink) {
    t.extra.insert("scheduleId".into(), json!(link.schedule_id));
    t.extra.insert("scheduledDate".into(), json!(link.scheduled_date));
    let Some(s) = crate::schedules::read(b).ok().and_then(|l| l.into_iter().find(|s| s.id == link.schedule_id)) else { return };
    // Linking posts the template's distribution, including any internal transfers.
    // Keep the bank's transaction identity and clearing status, but generate fresh
    // line identities and reset peer statuses just as normal schedule posting does.
    if s.transaction.splits.len() > 1 || s.transaction.splits.iter().any(|line| crate::ledger::transfer(line).is_some()) {
        t.splits = crate::schedules::occurrence(&s, &link.scheduled_date, &t.date).splits;
        crate::subcategories::keep_valid(&crate::subcategories::Index::new(b), &crate::subcategories::Lines::new(b), t);
        return;
    }
    let filled = match (t.splits.as_mut_slice(), s.transaction.splits.as_slice()) {
        ([line], [template]) if line.category_id.is_none() && template.category_id.is_some() && crate::ledger::transfer(template).is_none() => {
            crate::subcategories::set_pair(line, template.category_id.clone(), crate::subcategories::child_of(template).map(String::from));
            true
        }
        _ => false,
    };
    if filled {
        crate::subcategories::keep_valid(&crate::subcategories::Index::new(b), &crate::subcategories::Lines::new(b), t);
    }
}
/// The loan payments an import added, for their loans' planned charges: only rows this import
/// added (`saved` is every ID before it), never one matched, skipped or saved before, so a
/// second import of the same rows can't bring back an estimate someone deleted. The lender's
/// own rows carry its charges: a file of a loan account estimates nothing. A lender's row
/// already in the loan's account is a charge whose period is unknown (`loan_charges::lender_row`):
/// generation waits on it until the statement is used (`loanRepairCharge`).
fn loan_payments_added(b: &Budget, account: &str, saved: &HashSet<String>) -> HashSet<String> {
    let loans: HashSet<String> = crate::loan_records::read_loans(b).into_iter().filter_map(|l| l.account_id).collect();
    if loans.is_empty() || loans.contains(account) {
        return HashSet::new();
    }
    b.transactions.iter()
        .filter(|t| !saved.contains(&t.id))
        .filter(|t| t.transfer_account_id.as_deref().is_some_and(|loan| loans.contains(loan)))
        .map(|t| t.id.clone())
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::bank_rows;
    use crate::domain::tests::*;
    /// The review of a CSV as the apps read it, its choices shared between rows.
    fn compact_review(b: &Budget, account: &str, content: &str) -> CompactReview {
        use crate::bank_statement::{preview_statement, Session, Structure};
        let structure = Structure { format: "csv".into(), ..Structure::default() };
        preview_statement(b, account, content, &Session::new("test", "", account, content, structure)).unwrap().review
    }
    fn add_rows(b: Budget, rows: Vec<Row>, account: &str) -> Budget {
        apply(b, account, rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect()).unwrap()
    }
    fn file(memo: &str) -> String {
        format!("Date,Payee,Memo,Amount\n2026-10-15,Shop,{memo},-50.00")
    }
    #[test]
    fn legacy_repeat_is_recognized_but_does_not_hide_a_literal_suffixed_id() {
        let b = sample();
        let original = vec![bank_row("1001", "2026-10-10", "Cafe", -1000),
                            bank_row("1001", "2026-10-22", "Groceries", -9000)];
        let mut old = review(&b, "cash", original.clone()).unwrap();
        old[1].id = bank_id("cash", "fit:1001:2");
        for row in &mut old { row.fit_key = None; }
        let b = add_rows(b, old, "cash");
        let mut all = original;
        all.push(bank_row("1001:2", "2026-10-23", "Fuel", -3000));
        let checked = review(&b, "cash", all.clone()).unwrap();
        assert!(checked[..2].iter().all(|r| r.duplicate));
        assert!(!checked[2].duplicate && checked[2].possible_duplicate);
        let b = add_rows(b, checked, "cash");
        assert_eq!(b.transactions.len(), 3);
        assert!(review(&b, "cash", all).unwrap().iter().all(|r| r.duplicate));
    }

    #[test]
    fn duplicate_accepted_identities_in_a_single_file_require_a_new_review() {
        let b = sample();
        let mut rows = review(&b, "cash", vec![bank_row("1", "2026-10-10", "Cafe", -1000),
                                                bank_row("2", "2026-10-22", "Groceries", -9000)]).unwrap();
        rows[1].id = rows[0].id.clone();
        let choices = rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect();
        assert!(apply(b, "cash", choices).is_err());
    }

    #[test]
    fn bank_reviews_reject_unsupported_dates_and_invalid_ledgers_before_matching() {
        let b = sample();
        for date in ["+262142-12-31", "+10000-01-01", "not-a-date", "2026-02-30"] {
            let csv = format!("Date,Payee,Amount\n{date},Shop,-50.00");
            assert!(bank_rows(&b, "cash", &csv, "csv", "ymd", false).unwrap().is_empty(), "{date}");
            let raw = BankTransaction { fit: "bank-id".into(), date: date.into(),
                payee: "Shop".into(), memo: String::new(), amount: -5000, transfer_account_id: None };
            assert!(review(&b, "cash", vec![raw]).is_err(), "{date}");
        }
        // Bank-sync reviews also receive the current, possibly invalid, UI draft.
        let mut invalid = b.clone();
        let mut transfer = purchase();
        transfer.transfer_account_id = Some("cash".into());
        transfer.transfer_status = Some(Cleared::Uncleared);
        transfer.amount = i64::MIN;
        transfer.splits[0].amount = i64::MIN;
        invalid.transactions.push(transfer);
        assert!(review(&invalid, "cash", vec![]).is_err(), "do not negate an unchecked transfer amount");
        let raw = BankTransaction { fit: "bank-id".into(), date: "2026-10-15".into(),
            payee: "Shop".into(), memo: String::new(), amount: i64::MIN, transfer_account_id: None };
        assert!(review(&b, "cash", vec![raw]).is_err());
        assert!(review(&b, "missing", vec![]).is_err());
        // A supported upper date remains safe when the matching window extends past year 9999.
        let csv = "Date,Payee,Amount\n9999-12-31,Shop,-50.00";
        assert_eq!(bank_rows(&b, "cash", csv, "csv", "ymd", false).unwrap()[0].date, "9999-12-31");
    }
    #[test]
    fn idless_receipts_keep_distinct_memos_and_reimports_remain_idempotent() {
        let mut b = sample();
        for memo in ["Receipt A", "Receipt B"] {
            let rows = bank_rows(&b, "cash", &file(memo), "csv", "ymd", false).unwrap();
            assert!(!rows[0].duplicate && !rows[0].possible_duplicate);
            assert_eq!(rows[0].candidates, rows[0].previously_matched_candidates,
                "an already imported payment must require an explicit choice before absorbing another receipt");
            b = add_rows(b, rows, "cash");
        }
        assert_eq!(b.transactions.len(), 2);
        let combined = "Date,Payee,Memo,Amount\n2026-10-15,Shop,Receipt B,-50.00\n2026-10-15,Shop,Receipt A,-50.00";
        let rows = bank_rows(&b, "cash", combined, "csv", "ymd", false).unwrap();
        assert!(rows.iter().all(|r| r.duplicate));
        assert_eq!(add_rows(b.clone(), rows, "cash"), b);
    }
    #[test]
    fn csv_payments_can_explicitly_match_ofx_and_bank_sync_ids_without_duplicating() {
        let b = sample();
        let csv = file("Original receipt");
        let rows = bank_rows(&b, "cash", &csv, "csv", "ymd", false).unwrap();
        let mut b = add_rows(b, rows, "cash");
        let id = b.transactions[0].id.clone();
        b.transactions[0].status = Cleared::Reconciled;
        b.transactions[0].memo = "Keep my memo".into();
        b.transactions[0].splits[0].category_id = Some("food".into());
        let ofx = "<OFX><CURDEF>SAR<STMTTRN><TRNAMT>-50.00<DTPOSTED>20261015000000<FITID>ofx-id<NAME>Shop</STMTTRN></OFX>";
        let ofx_row = bank_rows(&b, "cash", ofx, "ofx", "ymd", false).unwrap().remove(0);
        let sync_row = review(&b, "cash", vec![incoming("simplefin-id", -5000)]).unwrap().remove(0);
        for row in [ofx_row, sync_row] {
            assert!(!row.duplicate);
            assert_eq!(row.candidates, [id.clone()]);
            assert_eq!(row.previously_matched_candidates, [id.clone()]);
            b = apply(b, "cash", vec![Choice { row: row.clone(), action: "match".into(), match_id: Some(id.clone()) }]).unwrap();
            assert_eq!(apply(b.clone(), "cash", vec![Choice { row, action: "match".into(), match_id: Some(id.clone()) }]).unwrap(), b);
        }
        assert_eq!(b.transactions.len(), 1);
        let t = &b.transactions[0];
        assert_eq!(t.status, Cleared::Reconciled);
        assert_eq!(t.memo, "Keep my memo");
        assert_eq!(t.splits[0].category_id.as_deref(), Some("food"));
        assert!(bank_rows(&b, "cash", &csv, "csv", "ymd", false).unwrap()[0].duplicate);
        assert!(bank_rows(&b, "cash", ofx, "ofx", "ymd", false).unwrap()[0].duplicate);
        assert!(review(&b, "cash", vec![incoming("simplefin-id", -5000)]).unwrap()[0].duplicate);
    }
    #[test]
    fn direct_transfer_sides_can_each_match_more_than_one_import_source() {
        let mut b = sample();
        let mut t = purchase();
        t.account_id = "cash".into();
        t.transfer_account_id = Some("card".into());
        t.status = Cleared::Reconciled;
        t.transfer_status = Some(Cleared::Reconciled);
        t.splits.clear();
        b.transactions.push(t);
        for source in ["file", "sync"] {
            for (account, amount) in [("cash", -5000), ("card", 5000)] {
                let row = review(&b, account, vec![incoming(source, amount)]).unwrap().remove(0);
                assert_eq!(row.candidates, ["tx"]);
                assert_eq!(row.previously_matched_candidates.is_empty(), source == "file");
                b = apply(b, account, vec![Choice { row, action: "match".into(), match_id: Some("tx".into()) }]).unwrap();
            }
        }
        assert_eq!(b.transactions.len(), 1);
        assert_eq!(b.transactions[0].status, Cleared::Reconciled);
        assert_eq!(b.transactions[0].transfer_status, Some(Cleared::Reconciled));
        for (account, amount) in [("cash", -5000), ("card", 5000)] {
            assert!(review(&b, account, vec![incoming("file", amount), incoming("sync", amount)]).unwrap().iter().all(|r| r.duplicate));
        }
    }
    #[test]
    fn matching_rejects_reusing_an_account_side_in_one_batch_and_newly_imported_stale_choices() {
        for split in [false, true] {
            let mut b = if split { split_budget(false) } else { sample() };
            if !split { b.transactions.push(purchase()); }
            let (account, amount) = if split { ("savings", 1000) } else { ("card", -5000) };
            let rows = review(&b, account, vec![incoming("first", amount), incoming("second", amount)]).unwrap();
            let choices = || rows.iter().cloned().map(|row| Choice { match_id: Some(row.candidates[0].clone()), row, action: "match".into() }).collect();
            assert!(apply(b.clone(), account, choices()).unwrap_err().contains("Two imported rows"));
            let id = rows[0].candidates[0].clone();
            b = apply(b, account, vec![Choice { row: rows[0].clone(), action: "match".into(), match_id: Some(id.clone()) }]).unwrap();
            assert!(apply(b.clone(), account, vec![Choice { row: rows[1].clone(), action: "match".into(), match_id: Some(id.clone()) }]).unwrap_err().contains("since this preview"));
            let fresh = review(&b, account, vec![incoming("second", amount)]).unwrap().remove(0);
            assert_eq!(fresh.previously_matched_candidates, [id.clone()]);
            b = apply(b, account, vec![Choice { row: fresh, action: "match".into(), match_id: Some(id) }]).unwrap();
            assert_eq!(b.transactions.len(), 1);
            assert!(review(&b, account, vec![incoming("first", amount), incoming("second", amount)]).unwrap().iter().all(|r| r.duplicate));
        }
    }
    #[test]
    fn legacy_idless_imports_require_a_choice_including_after_a_fresh_start() {
        let legacy_id = bank_id("cash", "2026-10-15|Shop|-5000|1");
        let mut b = sample();
        let mut t = purchase();
        t.account_id = "cash".into();
        t.id = legacy_id.clone();
        t.memo = "Receipt A".into();
        b.transactions.push(t);
        for memo in ["Receipt A", "Receipt B"] {
            let row = bank_rows(&b, "cash", &file(memo), "csv", "ymd", false).unwrap().remove(0);
            assert!(!row.duplicate && row.possible_duplicate);
        }
        // A deliberate add has a new identity, and cannot disappear behind the legacy alias.
        let rows = bank_rows(&b, "cash", &file("Receipt B"), "csv", "ymd", false).unwrap();
        let b = add_rows(b, rows, "cash");
        assert_eq!(b.transactions.len(), 2);
        assert!(bank_rows(&b, "cash", &file("Receipt B"), "csv", "ymd", false).unwrap()[0].duplicate);
        let mut fresh = sample();
        fresh.extra.insert("freshStartHistory".into(), json!({"bankImportIds":[legacy_id]}));
        assert!(bank_rows(&fresh, "cash", &file("Receipt A"), "csv", "ymd", false).unwrap()[0].possible_duplicate);
    }
    #[test]
    fn a_partial_import_of_identical_rows_is_ambiguous_when_exported_alone() {
        let b = sample();
        let csv = "Date,Payee,Memo,Amount\n2026-10-15,Shop,Receipt,-50.00\n2026-10-15,Shop,Receipt,-50.00";
        let rows = bank_rows(&b, "cash", csv, "csv", "ymd", false).unwrap();
        // The first row was skipped. A later export contains only the second identical row,
        // numbered first again. It must not silently become another payment.
        let b = add_rows(b, vec![rows[1].clone()], "cash");
        let row = bank_rows(&b, "cash", &file("Receipt"), "csv", "ymd", false).unwrap().remove(0);
        assert!(!row.duplicate && row.possible_duplicate);
        assert!(bank_rows(&b, "cash", csv, "csv", "ymd", false).unwrap()[1].duplicate);
    }
    #[test]
    fn explicit_idless_duplicate_override_is_stable_on_retry_and_forbidden_for_bank_ids() {
        let b = sample();
        let rows = bank_rows(&b, "cash", &file("same receipt"), "csv", "ymd", false).unwrap();
        let b = add_rows(b, rows, "cash");
        let mut row = bank_rows(&b, "cash", &file("same receipt"), "csv", "ymd", false).unwrap().remove(0);
        assert!(row.duplicate && row.idless);
        row.import_id = Some("bank:manual:explicit-stable-retry-id".into());
        let b = add_rows(b, vec![row.clone()], "cash");
        assert_eq!(b.transactions.len(), 2);
        assert_eq!(add_rows(b.clone(), vec![row.clone()], "cash"), b);
        row.idless = false;
        assert!(apply(b, "cash", vec![Choice { row, action: "new".into(), match_id: None }]).is_err());
    }
    fn split_budget(equal: bool) -> Budget {
        let mut b = sample();
        let mut peer = b.accounts[0].clone();
        peer.id = "savings".into();
        peer.name = "Savings".into();
        b.accounts.push(peer);
        let mut t = purchase();
        t.account_id = "cash".into();
        t.status = Cleared::Uncleared;
        t.amount = if equal { -2000 } else { -3000 };
        t.splits = serde_json::from_value(json!([
            {"amount":-1000,"categoryId":null,"memo":"First leg","transferAccountId":"savings","transferStatus":"uncleared"},
            {"amount":if equal {-1000} else {-2000},"categoryId":null,"memo":"Second leg","transferAccountId":"savings","transferStatus":"uncleared"}
        ])).unwrap();
        b.transactions.push(t);
        validate(&b).unwrap();
        b
    }
    #[test]
    fn a_word_of_a_texts_own_accounts_name_names_no_other_account() {
        let account = |id: &str, name: &str| Account { id: id.into(), name: name.into(), ..sample().accounts[0].clone() };
        let mut b = sample();
        b.accounts = vec![account("everyday", "Chase Everyday"), account("savings", "Chase Savings"), account("amex", "Amex Gold"),
            account("ib1", "Interactive Brokers …4567"), account("ib2", "Interactive Brokers …8901")];
        let clues = Clues::new(&b);
        let none = clues.read("", "");
        // The bank's own name in its text says nothing of the user's other account at that bank,
        // so a card payment can still be paired with the card.
        assert_eq!(clues.fit("everyday", &clues.read("CHASE CARD PAYMENT", ""), "amex", &none), Some(0));
        assert_eq!(clues.fit("everyday", &clues.read("CHASE PAYMENT AMEX", ""), "amex", &none), Some(1));
        // A word that is only the other account's still names it.
        assert_eq!(clues.fit("everyday", &clues.read("CHASE TRANSFER TO SAVINGS", ""), "amex", &none), None);
        assert_eq!(clues.fit("everyday", &clues.read("CHASE TRANSFER TO SAVINGS", ""), "savings", &none), Some(1));
        // Two broker accounts named alike: one's own row doesn't point at the other, and the
        // bank's text names either.
        let row = clues.read("Interactive Brokers", "CASH RECEIPTS / ELECTRONIC FUND TRANSFERS");
        assert_eq!(clues.fit("ib1", &row, "everyday", &none), Some(0));
        assert_eq!(clues.fit("ib1", &row, "everyday", &clues.read("INTERACTIVE BROKERS LLC", "")), Some(1));
        assert_eq!(clues.fit("ib2", &row, "everyday", &clues.read("INTERACTIVE BROKERS LLC", "")), Some(1));
    }

    fn incoming(fit: &str, amount: i64) -> BankTransaction {
        BankTransaction { fit: fit.into(), date: "2026-10-15".into(), payee: "Transfer".into(), memo: String::new(), amount, transfer_account_id: None }
    }
    #[test]
    fn compact_reviews_expand_losslessly_including_split_and_previous_match_evidence() {
        let mut b = split_budget(true);
        let first = review(&b, "savings", vec![incoming("already-imported", 1000)]).unwrap().remove(0);
        let chosen = first.candidates[0].clone();
        b = apply(b, "savings", vec![Choice { row: first, action: "match".into(), match_id: Some(chosen.clone()) }]).unwrap();
        let raw = || {
            let mut next_day = incoming("another-day", 1000);
            next_day.date = "2026-10-16".into();
            vec![incoming("already-imported", 1000), incoming("new-source", 1000), next_day, incoming("other-amount", 2000)]
        };
        let full = review(&b, "savings", raw()).unwrap();
        let compact = review_compact(&b, "savings", raw()).unwrap();
        assert_eq!(compact.candidate_sets.len(), 2, "different date windows with identical choices share their pool");
        for (expected, item) in full.iter().zip(&compact.items) {
            let choices = &compact.candidate_sets[item.candidate_set];
            let mut expanded = item.row.clone();
            expanded.candidates = choices.candidates.clone();
            expanded.candidate_details = choices.candidate_details.clone();
            expanded.previously_matched_candidates = choices.previously_matched_candidates.clone();
            assert_eq!(serde_json::to_value(expected).unwrap(), serde_json::to_value(expanded).unwrap());
        }
        let mut selected = compact.items[1].row.clone();
        assert!(apply(b.clone(), "savings", vec![Choice { row: selected.clone(), action: "match".into(), match_id: Some(chosen.clone()) }]).unwrap_err().contains("since this preview"));
        // The compact submit only needs the explicitly chosen acknowledgement. Matching still
        // revalidates the account, amount, date and split identity against the current budget.
        selected.previously_matched_candidates.push(chosen.clone());
        let saved = apply(b.clone(), "savings", vec![Choice { row: selected.clone(), action: "match".into(), match_id: Some(chosen.clone()) }]).unwrap();
        assert_eq!(saved.transactions.len(), b.transactions.len());
        b.transactions[0].splits.swap(0, 1);
        assert!(apply(b, "savings", vec![Choice { row: selected, action: "match".into(), match_id: Some(chosen) }]).is_err());
    }
    #[test]
    fn compact_statement_keeps_all_ten_thousand_choices_without_repeating_them_per_row() {
        let mut b = sample();
        b.transactions = (0..10_000).map(|i| {
            let mut transaction = purchase();
            transaction.id = format!("candidate-{i:05}");
            transaction
        }).collect();
        let content = format!("Date,Payee,Amount,Id\n{}", (0..1000).map(|i| format!("2026-10-15,Shop,-50.00,receipt-{i}\n")).collect::<String>());
        let compact = compact_review(&b, "card", &content);
        assert_eq!(compact.items.len(), 1000);
        assert_eq!(compact.candidate_sets.len(), 1);
        assert_eq!(compact.candidate_sets[0].candidates.len(), 10_000);
        assert!(compact.items.iter().all(|row| row.candidate_set == 0 && row.row.candidates.is_empty()));
        assert!(serde_json::to_vec(&compact).unwrap().len() < 1_000_000, "transport must scale with unique choices plus rows, not their product");
        let last = compact.candidate_sets[0].candidates.last().unwrap().clone();
        let row = compact.items.into_iter().next().unwrap().row;
        let saved = apply(b, "card", vec![Choice { row, action: "match".into(), match_id: Some(last.clone()) }]).unwrap();
        assert_eq!(saved.transactions.len(), 10_000);
        assert_eq!(saved.transactions.iter().find(|t| t.id == last).unwrap().status, Cleared::Cleared);
    }
    #[test]
    fn split_source_totals_and_each_receiving_leg_match_without_duplicate_transactions() {
        let b = split_budget(false);
        let source = review(&b, "cash", vec![incoming("source", -3000)]).unwrap().remove(0);
        assert_eq!(source.candidates, ["tx"]);
        let rows = review(&b, "savings", vec![incoming("first", 1000), incoming("second", 2000)]).unwrap();
        assert_eq!(rows[0].candidates.len(), 1);
        assert_ne!(rows[0].candidates, rows[1].candidates);
        assert_eq!(rows[1].candidate_details[0].split_index, 1);
        let choices = rows.into_iter().map(|row| Choice { match_id: Some(row.candidates[0].clone()), row, action: "match".into() }).collect();
        let b = apply(b, "savings", choices).unwrap();
        assert!(b.transactions[0].splits.iter().all(|s| ledger::status(s) == Cleared::Cleared));
        let b = apply(b, "cash", vec![Choice { row: source, action: "match".into(), match_id: Some("tx".into()) }]).unwrap();
        assert_eq!(b.transactions.len(), 1);
        assert_eq!(b.transactions[0].status, Cleared::Cleared);
        assert!(review(&b, "savings", vec![incoming("first", 1000), incoming("second", 2000)]).unwrap().iter().all(|r| r.duplicate));
    }
    #[test]
    fn equal_receiving_legs_match_separately_and_stale_leg_choices_are_rejected() {
        let mut b = split_budget(true);
        let row = review(&b, "savings", vec![incoming("first", 1000)]).unwrap().remove(0);
        assert_eq!(row.candidates.len(), 2);
        let first = row.candidate_details.iter().find(|d| d.split_index == 0).unwrap().id.clone();
        let mut reordered = b.clone();
        reordered.transactions[0].splits.swap(0, 1);
        assert!(apply(reordered, "savings", vec![Choice { row: row.clone(), action: "match".into(), match_id: Some(first.clone()) }]).is_err());
        b = apply(b, "savings", vec![Choice { row, action: "match".into(), match_id: Some(first) }]).unwrap();
        let row = review(&b, "savings", vec![incoming("second", 1000)]).unwrap().remove(0);
        assert_eq!(row.candidates.len(), 2);
        let matched = row.candidate_details.iter().find(|d| d.split_index == 1).unwrap().id.clone();
        assert!(!row.previously_matched_candidates.contains(&matched));
        assert_eq!(row.previously_matched_candidates.len(), 1);
        b = apply(b, "savings", vec![Choice { row, action: "match".into(), match_id: Some(matched) }]).unwrap();
        assert!(b.transactions[0].splits.iter().all(|s| ledger::status(s) == Cleared::Cleared));
        // The same two legs from a different bank source remain independently matchable.
        let rows = review(&b, "savings", vec![incoming("sync-first", 1000), incoming("sync-second", 1000)]).unwrap();
        let choices = rows.into_iter().enumerate().map(|(i, row)| {
            assert_eq!(row.candidates, row.previously_matched_candidates);
            let id = row.candidate_details.iter().find(|d| d.split_index == i).unwrap().id.clone();
            Choice { row, action: "match".into(), match_id: Some(id) }
        }).collect();
        b = apply(b, "savings", choices).unwrap();
        assert_eq!(b.transactions.len(), 1);
        assert!(b.transactions[0].splits.iter().all(|s| s.extra["bankImportIds"].as_array().unwrap().len() == 2));
        assert!(review(&b, "savings", vec![incoming("first", 1000), incoming("second", 1000), incoming("sync-first", 1000), incoming("sync-second", 1000)]).unwrap().iter().all(|r| r.duplicate));
    }
    #[test]
    fn a_files_rows_on_one_day_are_added_in_the_files_order() {
        let b = sample();
        let csv = "Date,Payee,Amount\n2026-10-14,Other day,-9.00\n2026-10-15,First,-1.00\n2026-10-15,Second,-2.00\n2026-10-15,Third,-3.00";
        let rows = bank_rows(&b, "cash", csv, "csv", "ymd", false).unwrap();
        let before = stamp_now();
        let choices = rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect();
        let b = apply(b, "cash", choices).unwrap();
        assert!(b.transactions.iter().all(|t| t.created_at().is_some_and(|at| at >= before.as_str())));
        // Newest first, the file's last row on the day is on top.
        let mut list: Vec<&Transaction> = b.transactions.iter().collect();
        sort_newest_first(&mut list);
        let payees: Vec<&str> = list.iter().map(|t| t.payee.as_str()).collect();
        assert_eq!(payees, ["Third", "Second", "First", "Other day"]);
    }
    #[test]
    fn a_newest_first_files_rows_on_one_day_show_in_the_files_order() {
        let b = sample();
        let csv = "Date,Payee,Amount\n2026-10-16,Next day,-9.00\n2026-10-15,First,-1.00\n2026-10-15,Second,-2.00\n2026-10-15,Third,-3.00\n2026-10-14,Day before,-4.00";
        let rows = bank_rows(&b, "cash", csv, "csv", "ymd", false).unwrap();
        let choices = rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect();
        let b = apply(b, "cash", choices).unwrap();
        let mut list: Vec<&Transaction> = b.transactions.iter().collect();
        sort_newest_first(&mut list);
        let payees: Vec<&str> = list.iter().map(|t| t.payee.as_str()).collect();
        assert_eq!(payees, ["Next day", "First", "Second", "Third", "Day before"]);
    }
    #[test]
    fn csv_matches_manual_entries_and_reimport_is_idempotent() {
        let mut b = sample();
        let mut t = purchase();
        t.account_id = "cash".into();
        t.status = Cleared::Uncleared;
        b.transactions.push(t);
        let rows = bank_rows(
            &b,
            "cash",
            "Date,Payee,Amount\n2026-10-15,Shop,-50.00",
            "csv",
            "ymd",
            false,
        )
        .unwrap();
        assert_eq!(rows[0].candidates, vec!["tx"]);
        let b = apply(
            b,
            "cash",
            vec![Choice {
                row: rows[0].clone(),
                action: "match".into(),
                match_id: Some("tx".into()),
            }],
        )
        .unwrap();
        assert_eq!(b.transactions.len(), 1);
        assert_eq!(b.transactions[0].status, Cleared::Cleared);
        assert!(
            bank_rows(
                &b,
                "cash",
                "Date,Payee,Amount\n2026-10-15,Shop,-50.00",
                "csv",
                "ymd",
                false
            )
            .unwrap()[0]
                .duplicate
        );
    }
    #[test]
    fn keeps_the_bank_text_and_previews_what_the_rules_do() {
        let mut b = sample();
        b.extra.insert(
            "payeeRules".into(),
            json!([{"id":"r","match":"sq blue bottle","payee":"Blue Bottle","categoryId":null}]),
        );
        b.extra.insert("payees".into(), json!([{"id":"p","name":"Blue Bottle","categoryId":"food"}]));
        let mut manual = purchase();
        manual.account_id = "cash".into();
        manual.payee = "Corner Shop".into();
        b.transactions.push(manual);
        let file = "Date,Payee,Amount
2026-10-15,SQ *BLUE BOTTLE 0042,-6.50
2026-10-15,SHOP 12,-50.00
2026-10-16,ELSEWHERE,-1.00";
        let rows = bank_rows(&b, "cash", file, "csv", "ymd", false).unwrap();
        assert_eq!(rows[0].rename.as_deref(), Some("Blue Bottle"));
        assert_eq!(rows[0].category_id.as_deref(), Some("food"));
        assert_eq!((rows[2].rename.as_deref(), rows[2].category_id.as_deref()), (None, None));
        let choices = vec![
            Choice { row: rows[0].clone(), action: "new".into(), match_id: None },
            Choice { row: rows[1].clone(), action: "match".into(), match_id: Some("tx".into()) },
        ];
        let b = apply(b, "cash", choices).unwrap();
        let new = b.transactions.iter().find(|t| t.id == rows[0].id).unwrap();
        assert_eq!((new.payee.as_str(), new.splits[0].category_id.as_deref()), ("Blue Bottle", Some("food")));
        assert_eq!(new.extra["importedPayee"], "SQ *BLUE BOTTLE 0042");
        // A transaction matched to a bank row keeps its payee and learns the bank's text.
        let matched = b.transactions.iter().find(|t| t.id == "tx").unwrap();
        assert_eq!((matched.payee.as_str(), &matched.extra["importedPayee"]), ("Corner Shop", &json!("SHOP 12")));
    }
    #[test]
    fn reads_two_digit_years_as_this_century() {
        assert_eq!(date("10/17/26", "mdy").unwrap(), "2026-10-17");
        assert_eq!(date("17/10/26", "dmy").unwrap(), "2026-10-17");
        assert_eq!(date("10-17-26", "mdy").unwrap(), "2026-10-17");
        // QIF writes the year after an apostrophe.
        assert_eq!(date("10/17'26", "mdy").unwrap(), "2026-10-17");
        assert_eq!(date(" 1/ 5/26", "mdy").unwrap(), "2026-01-05");
        assert_eq!(date("10/17/2026", "mdy").unwrap(), "2026-10-17");
        assert_eq!(date("2026-10-17", "dmy").unwrap(), "2026-10-17");
        // A year that can only be read as the year 26 isn't one.
        assert!(date("26-10-17", "ymd").is_err());
        let b = sample();
        let r = bank_rows(&b, "cash", "!Type:Bank\nD10/17'26\nT-1.25\nPShop\n^", "qif", "mdy", false).unwrap();
        assert_eq!(r[0].date, "2026-10-17");
        let r = bank_rows(&b, "cash", "Date,Payee,Amount\n10/17/26,Shop,-1.25", "csv", "mdy", false).unwrap();
        assert_eq!(r[0].date, "2026-10-17");
    }
    #[test]
    fn a_line_an_earlier_version_imported_stays_imported_after_one_correction() {
        let file = "<OFX><CURDEF>SAR<STMTTRN><TRNAMT>-50.00<DTPOSTED>20261015000000<FITID>ofx-id<NAME>Shop</STMTTRN></OFX>";
        let mut b = sample(); b.transactions.clear();
        let id = bank_rows(&b, "cash", file, "ofx", "ymd", false).unwrap()[0].id.clone();
        for (date, amount, same) in [("2026-10-15", -5000, true), ("2026-10-13", -5000, true), ("2026-10-15", -5500, true),
            // Neither agrees: the bank may have given its ID to something else.
            ("2026-09-02", -1200, false)] {
            let mut b = b.clone();
            b.transactions.push(serde_json::from_value(json!({"id":id,"date":date,"accountId":"cash","payee":"Shop","memo":"","amount":amount,
                "status":"cleared","splits":[{"categoryId":null,"amount":amount}],"transferAccountId":null,"transferStatus":null})).unwrap());
            let row = bank_rows(&b, "cash", file, "ofx", "ymd", false).unwrap().remove(0);
            assert_eq!(row.duplicate, same, "{date} {amount}");
        }
    }
    #[test]
    fn reads_sgml_ofx_and_qif_with_explicit_date_order() {
        let b = sample();
        let r=bank_rows(&b,"cash","<OFX><CURDEF>SAR<STMTTRN><TRNAMT>-1.25<DTPOSTED>20261015000000<FITID>abc<NAME>A &amp; B</STMTTRN></OFX>","ofx","ymd",false).unwrap();
        assert_eq!(r[0].amount, -125);
        assert_eq!(r[0].payee, "A & B");
        let r = bank_rows(
            &b,
            "cash",
            "!Type:Bank\nD15/10/2026\nT-1.25\nPShop\n^",
            "qif",
            "dmy",
            false,
        )
        .unwrap();
        assert_eq!(r[0].date, "2026-10-15");
        assert!(money("1.001", "SAR").is_err());
    }
    #[test]
    fn reads_month_names_in_banks_languages_and_spreadsheet_day_numbers() {
        for (s, want) in [
            ("15. Okt. 2026", "2026-10-15"),
            ("15-ene-2026", "2026-01-15"),
            ("2026 oct. 15", "2026-10-15"),
            ("Wed, 15 October 2026", "2026-10-15"),
            ("15 juin 2026", "2026-06-15"),
            ("15 juil. 2026", "2026-07-15"),
            ("15 août 2026", "2026-08-15"),
            ("15 März 2026", "2026-03-15"),
            ("15 października 2026", "2026-10-15"),
            ("15-dic-26", "2026-12-15"),
            ("15 Oct 2026 10:00", "2026-10-15"),
            ("46310", "2026-10-15"),
        ] {
            assert_eq!(date(s, "dmy").as_deref(), Ok(want), "{s}");
        }
        // Words that aren't a month, or a month among other words, aren't a date.
        for s in ["Rewe 12 2026", "Sept 2026 Rent 1", "SEP12345 01 2026", "Oct", "12345", "Description 1", "Desc 2", "Augusta 12 2026"] {
            assert!(date(s, "dmy").is_err(), "{s}");
        }
        // Without a year, as FNB writes them in quotes: a day in the past eleven months is that day,
        // and one over a month ahead was last year's.
        let today = Utc::now().date_naive();
        for ahead in [-330, -200, -1, 0, 40] {
            let day = today + chrono::Duration::days(ahead);
            if (day.month(), day.day()) == (2, 29) {
                continue;
            }
            let want = if ahead > 31 { day.with_year(day.year() - 1).unwrap() } else { day };
            let read = date(&format!("'{} {}'", day.format("%d"), day.format("%b")), "dmy").unwrap();
            assert_eq!(read, want.format("%Y-%m-%d").to_string(), "{ahead}");
        }
    }
    #[test]
    fn reads_dates_in_the_order_they_settle_and_asks_when_they_dont() {
        let read = |raw: &[&str], chosen: &str, confirmed: bool| read_dates(raw, chosen, confirmed);
        // ISO dates read the same in any order: nothing to ask.
        let iso = read(&["2026-10-01", "2026-10-02"], "dmy", false);
        assert_eq!((iso.order, iso.unconfirmed), ("dmy", false));
        assert_eq!(iso.dates, [Some("2026-10-01".into()), Some("2026-10-02".into())]);
        // 31/10/2026 reads only day first, so 01/02/2026 is 1 February, whatever was chosen.
        let settled = read(&["31/10/2026", "01/02/2026"], "mdy", false);
        assert_eq!((settled.order, settled.unconfirmed), ("dmy", false));
        assert_eq!(settled.dates[1].as_deref(), Some("2026-02-01"));
        // Only 01/02/2026: either order fits, so the chosen one is used and needs confirming...
        let open = read(&["01/02/2026", "03/04/2026"], "mdy", false);
        assert_eq!((open.order, open.unconfirmed, open.example.as_deref()), ("mdy", true, Some("01/02/2026")));
        assert_eq!(open.dates[0].as_deref(), Some("2026-01-02"));
        // ...unless it was confirmed.
        assert!(!read(&["01/02/2026"], "dmy", true).unconfirmed);
        // A damaged date reads as nothing; the others still read. When it was the only one that
        // settled the order, the order needs confirming rather than changing silently.
        let damaged = read(&["31/1O/2026", "01/02/2026"], "mdy", false);
        assert_eq!(damaged.dates[0], None);
        assert!(damaged.unconfirmed);
        let kept = read(&["31/10/2026", "n/a", "01/02/2026"], "mdy", false);
        assert_eq!((kept.order, kept.unconfirmed, kept.dates[1].clone()), ("dmy", false, None));
        let confirmed = read(&["10/31/2026", "01/02/2026"], "dmy", true);
        assert_eq!(confirmed.order, "dmy");
        assert_eq!(confirmed.dates, [None, Some("2026-02-01".into())]);
        assert!(confirmed.example.is_some());
        // Nothing to read.
        assert!(!read(&[], "ymd", false).unconfirmed);
    }

    #[test]
    fn reads_ofx_and_qif_the_way_banks_and_quicken_write_them() {
        let b = sample();
        let read = |content: &str, format: &str| -> Vec<(String, String, String, i64)> {
            bank_rows(&b, "cash", content, format, "mdy", false).unwrap().into_iter().map(|r| (r.date, r.payee, r.memo, r.amount)).collect()
        };
        let row = |d: &str, p: &str, m: &str, a: i64| (d.to_string(), p.to_string(), m.to_string(), a);
        // Two accounts in one download: the first one's. A zero line is passed over, a payee
        // only in the memo is the payee, and two lines with one FITID are both kept.
        let ofx = "OFXHEADER:100\nDATA:OFXSGML\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>sar<BANKTRANLIST>\n\
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261014120000.000[-5:EST]<TRNAMT>-4.50<FITID>1<NAME>Cafe</STMTTRN>\n\
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261014<TRNAMT>-4.50<FITID>1<NAME>Cafe</STMTTRN>\n\
<STMTTRN><TRNTYPE>OTHER<DTPOSTED>20261015<TRNAMT>0.00<FITID>2<NAME>Card check</STMTTRN>\n\
<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20261016<TRNAMT>100.00<FITID>3<NAME><MEMO>Refund 12</STMTTRN>\n\
</BANKTRANLIST></STMTRS></STMTTRNRS><STMTTRNRS><STMTRS><CURDEF>SAR<BANKTRANLIST>\n\
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261017<TRNAMT>-9.00<FITID>4<NAME>Savings</STMTTRN>\n</BANKTRANLIST></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>";
        assert_eq!(read(ofx, "ofx"), [
            row("2026-10-14", "Cafe", "", -450), row("2026-10-14", "Cafe", "", -450), row("2026-10-16", "Refund 12", "", 10000),
        ]);
        let ids: HashSet<_> = bank_rows(&b, "cash", ofx, "ofx", "ymd", false).unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), 3);
        // A bank that writes every amount as positive: the type says which way it went.
        let positive = "<OFX><STMTTRN><TRNTYPE>POS<DTPOSTED>20261014<TRNAMT>4.50<FITID>a<NAME>Cafe</STMTTRN>\
<STMTTRN><TRNTYPE>DIRECTDEP<DTPOSTED>20261015<TRNAMT>900.00<FITID>b<NAME>Payroll</STMTTRN></OFX>";
        assert_eq!(read(positive, "qif"), [row("2026-10-14", "Cafe", "", -450), row("2026-10-15", "Payroll", "", 90000)]);
        // Quicken's every-account export: account list, categories, then each account's own.
        let qif = "!Option:AutoSwitch\n!Account\nNChecking\nTBank\n^\nNSavings\nTBank\n^\n!Clear:AutoSwitch\n\
!Type:Cat\nNGroceries\nE\n^\n!Account\nNChecking\nTBank\n^\n!type:bank \nD10/14'26\nU-1,234.50\nT-1,234.50\nPRent\nLHousing\nC*\n^\n\
D10/15'26\nT12.00\nMInterest\n^\n!Account\nNSavings\nTBank\n^\n!Type:Bank\nD10/16'26\nT-5.00\nPOther account\n^\n";
        assert_eq!(read(qif, "qif"), [row("2026-10-14", "Rent", "", -123450), row("2026-10-15", "Interest", "", 1200)]);
        // The last record without its ^, and an amount only as U.
        assert_eq!(read("!Type:CCard\nD10/14/2026\nU-3.00\nPShop", "qif"), [row("2026-10-14", "Shop", "", -300)]);
        // An investment account's records aren't read as a bank's.
        assert!(bank_rows(&b, "cash", "!Type:Invst\nD10/14/2026\nNBuy\nT-3.00\n^", "qif", "mdy", false).unwrap().is_empty());
    }

    fn refunds_budget() -> Budget {
        let mut b = sample();
        b.transactions.clear();
        for (id, name) in [("shopping", "Shopping"), ("gifts", "Gifts")] {
            b.categories.push(Category { extra: Default::default(), id: id.into(), name: name.into(), group: "Living".into(), target: 0 });
        }
        b
    }
    fn bought(id: &str, date: &str, payee: &str, amount: i64, category: Option<&str>) -> Transaction {
        let mut t = purchase();
        (t.id, t.date, t.account_id, t.payee, t.amount) = (id.into(), date.into(), "cash".into(), payee.into(), amount);
        t.splits[0].amount = amount;
        t.splits[0].category_id = category.map(String::from);
        t
    }
    fn money_in(date: &str, payee: &str, amount: i64) -> BankTransaction {
        BankTransaction { fit: String::new(), date: date.into(), payee: payee.into(), memo: String::new(), amount, transfer_account_id: None }
    }
    fn imported(b: Budget, rows: Vec<Row>) -> Budget {
        apply(b, "cash", rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect()).unwrap()
    }
    fn category_of(b: &Budget, payee: &str, amount: i64) -> Option<String> {
        b.transactions.iter().find(|t| t.payee == payee && t.amount == amount).and_then(|t| t.splits[0].category_id.clone())
    }

    #[test]
    fn money_back_from_a_shop_is_offered_as_a_refund_of_what_was_bought_there() {
        let mut b = refunds_budget();
        b.transactions.push(bought("p1", "2026-10-07", "Amazon EU", -2399, Some("shopping")));
        let rows = review(&b, "cash", vec![money_in("2026-10-12", "Amazon EU", 2399)]).unwrap();
        let refund = rows[0].refund_of.clone().unwrap();
        assert_eq!(refund, RefundOf { id: "p1".into(), date: "2026-10-07".into(), payee: "Amazon EU".into(), amount: -2399, category_id: Some("shopping".into()), subcategory_id: None, purchases: 1 });
        let b = imported(b, rows);
        assert_eq!(category_of(&b, "Amazon EU", 2399).as_deref(), Some("shopping"));

        // Two purchases of that amount there in other categories: it's said it may be either, and
        // no category is given.
        let mut b = refunds_budget();
        b.transactions.push(bought("p1", "2026-10-02", "Amazon EU", -2399, Some("shopping")));
        b.transactions.push(bought("p2", "2026-10-07", "Amazon EU", -2399, Some("gifts")));
        let rows = review(&b, "cash", vec![money_in("2026-10-12", "Amazon EU", 2399)]).unwrap();
        let refund = rows[0].refund_of.clone().unwrap();
        assert_eq!((refund.id.as_str(), refund.category_id, refund.purchases), ("p2", None, 2));
        assert_eq!(category_of(&imported(b, rows), "Amazon EU", 2399), None);

        // Part of a larger purchase back: the larger purchases there agree on the category.
        let mut b = refunds_budget();
        b.transactions.push(bought("p1", "2026-09-20", "Zalando", -8000, Some("shopping")));
        b.transactions.push(bought("p2", "2026-10-01", "Zalando", -5000, Some("shopping")));
        b.transactions.push(bought("p3", "2026-10-03", "Zalando", -500, Some("gifts")));
        let rows = review(&b, "cash", vec![money_in("2026-10-12", "ZALANDO", 1000)]).unwrap();
        let refund = rows[0].refund_of.clone().unwrap();
        assert_eq!((refund.id.as_str(), refund.category_id.as_deref(), refund.purchases), ("p2", Some("shopping"), 2));

        // Not a split purchase, a transfer, one too long ago, another shop's, or another account's.
        let mut b = refunds_budget();
        let mut split = bought("p1", "2026-10-07", "Amazon EU", -2399, Some("shopping"));
        split.splits = vec![Split { category_id: Some("shopping".into()), amount: -1399, extra: Default::default() }, Split { category_id: Some("gifts".into()), amount: -1000, extra: Default::default() }];
        b.transactions.push(split);
        let mut moved = bought("p2", "2026-10-07", "Amazon EU", -2399, None);
        (moved.transfer_account_id, moved.transfer_status) = (Some("card".into()), Some(Cleared::Cleared));
        moved.splits.clear();
        b.transactions.push(moved);
        b.transactions.push(bought("p3", "2026-06-01", "Amazon EU", -2399, Some("shopping")));
        b.transactions.push(bought("p4", "2026-10-07", "Other Shop", -2399, Some("shopping")));
        let mut card = bought("p5", "2026-10-07", "Amazon EU", -2399, Some("shopping"));
        card.account_id = "card".into();
        b.transactions.push(card);
        assert_eq!(review(&b, "cash", vec![money_in("2026-10-12", "Amazon EU", 2399)]).unwrap()[0].refund_of, None);

        // Money in that could be a transaction already here is that, not a refund.
        let mut b = refunds_budget();
        b.transactions.push(bought("p1", "2026-10-07", "Amazon EU", -2399, Some("shopping")));
        b.transactions.push(bought("in", "2026-10-11", "Expected refund", 2399, None));
        assert_eq!(review(&b, "cash", vec![money_in("2026-10-12", "Amazon EU", 2399)]).unwrap()[0].refund_of, None);
    }

    #[test]
    fn a_refund_in_the_same_file_as_its_purchase_takes_the_category_the_rules_give_it() {
        let mut b = refunds_budget();
        b.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "amazon", "payee": "Amazon", "categoryId": "shopping"}]));
        // Newest first, as many banks write it: the refund before the purchase.
        let rows = review(&b, "cash", vec![money_in("2026-10-12", "AMAZON MKTPL REFUND 4471", 2399), money_in("2026-10-07", "AMAZON MKTPL 4471", -2399)]).unwrap();
        let refund = rows[0].refund_of.clone().unwrap();
        assert_eq!((refund.payee.as_str(), refund.category_id.as_deref()), ("Amazon", Some("shopping")));
        // The rules give the refund its category already; the purchase checks out at saving.
        let b = imported(b, rows);
        assert_eq!(category_of(&b, "Amazon", 2399).as_deref(), Some("shopping"));

        // Without a rule for the refund's text, the purchase's category is checked at saving: a
        // review made before the purchase changed category gives none.
        let mut b = refunds_budget();
        b.transactions.push(bought("p1", "2026-10-07", "Amazon EU", -2399, Some("shopping")));
        let rows = review(&b, "cash", vec![money_in("2026-10-12", "Amazon EU", 2399)]).unwrap();
        b.transactions[0].splits[0].category_id = Some("gifts".into());
        assert_eq!(category_of(&imported(b, rows), "Amazon EU", 2399), None);
        // An account off the budget has no categories to give.
        let mut b = refunds_budget();
        b.accounts[0].extra.insert("onBudget".into(), json!(false));
        b.transactions.push(bought("p1", "2026-10-07", "Amazon EU", -2399, None));
        assert_eq!(review(&b, "cash", vec![money_in("2026-10-12", "Amazon EU", 2399)]).unwrap()[0].refund_of, None);
    }

    /// The refunds budget with Books and Toys under Shopping, and purchases there filed under each.
    fn with_children(purchases: &[(&str, Option<&str>)]) -> Budget {
        let mut b = refunds_budget();
        b.extra.insert("subcategories".into(), json!([
            {"id": "sc-books", "categoryId": "shopping", "name": "Books"},
            {"id": "sc-toys", "categoryId": "shopping", "name": "Toys"},
        ]));
        for (i, (date, child)) in purchases.iter().enumerate() {
            let mut t = bought(&format!("p{i}"), date, "Amazon EU", -2399, Some("shopping"));
            crate::subcategories::set_child(&mut t.splits[0], child.map(String::from));
            b.transactions.push(t);
        }
        b
    }
    fn child_of_refund(b: &Budget) -> Option<String> {
        b.transactions.iter().find(|t| t.amount == 2399).and_then(|t| crate::subcategories::child_of(&t.splits[0]).map(String::from))
    }
    #[test]
    fn a_refund_takes_its_purchases_child_only_when_they_all_have_the_same_active_one() {
        let refund = || vec![money_in("2026-10-12", "Amazon EU", 2399)];
        // Agreed: shown, and saved with the parent.
        let b = with_children(&[("2026-10-02", Some("sc-books")), ("2026-10-07", Some("sc-books"))]);
        let rows = review(&b, "cash", refund()).unwrap();
        let offer = rows[0].refund_of.clone().unwrap();
        assert_eq!((offer.category_id.as_deref(), offer.subcategory_id.as_deref(), offer.purchases), (Some("shopping"), Some("sc-books"), 2));
        let saved = imported(b.clone(), rows.clone());
        assert_eq!(category_of(&saved, "Amazon EU", 2399).as_deref(), Some("shopping"));
        assert_eq!(child_of_refund(&saved).as_deref(), Some("sc-books"));
        // Mixed, or one of them plain: the parent alone.
        for mixed in [&[("2026-10-02", Some("sc-books")), ("2026-10-07", Some("sc-toys"))][..], &[("2026-10-02", Some("sc-books")), ("2026-10-07", None)]] {
            let b = with_children(mixed);
            let rows = review(&b, "cash", refund()).unwrap();
            assert_eq!(rows[0].refund_of.as_ref().unwrap().subcategory_id, None);
            let saved = imported(b, rows);
            assert_eq!((category_of(&saved, "Amazon EU", 2399).as_deref(), child_of_refund(&saved)), (Some("shopping"), None));
        }
        // Archived: never offered.
        let mut archived = with_children(&[("2026-10-07", Some("sc-books"))]);
        archived.extra["subcategories"][0]["archived"] = json!(true);
        assert_eq!(review(&archived, "cash", refund()).unwrap()[0].refund_of.as_ref().unwrap().subcategory_id, None);
        // Changed since the review: the parent alone, from the purchases as they are now.
        let mut changed = b.clone();
        crate::subcategories::set_child(&mut changed.transactions[1].splits[0], Some("sc-toys".into()));
        let saved = imported(changed, rows.clone());
        assert_eq!((category_of(&saved, "Amazon EU", 2399).as_deref(), child_of_refund(&saved)), (Some("shopping"), None));
        // A child sent back that the review never gave is no proof.
        let mut claimed = rows.clone();
        claimed[0].refund_of.as_mut().unwrap().subcategory_id = Some("sc-toys".into());
        assert_eq!(child_of_refund(&imported(b.clone(), claimed)), None);
        // A category the rules already gave it is kept, with no child from the purchases.
        let mut ruled = b;
        ruled.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "amazon", "categoryId": "gifts"}]));
        let rows = review(&ruled, "cash", refund()).unwrap();
        let saved = imported(ruled, rows);
        assert_eq!((category_of(&saved, "Amazon EU", 2399).as_deref(), child_of_refund(&saved)), (Some("gifts"), None));
    }
    /// A17 through files and bank connections (SimpleFIN applies through `apply` too) and manual
    /// entry: an explicit payee rule's pair fills only the empty line of a transaction being added,
    /// its child too while it holds. A match keeps the label its purchase has, plain or not; a
    /// category already there is never filled again; an archived child leaves the parent alone.
    #[test]
    fn an_explicit_rules_child_fills_only_an_added_rows_empty_line() {
        let mut b = sample();
        b.transactions.clear();
        b.categories.push(Category { extra: Default::default(), id: "treats".into(), name: "Treats".into(), group: "Living".into(), target: 0 });
        b.extra.insert("subcategories".into(), json!([
            {"id": "sc-coffee", "categoryId": "food", "name": "Coffee"},
            {"id": "sc-lunch", "categoryId": "food", "name": "Lunch"},
        ]));
        b.extra.insert("payeeRules".into(), json!([{"id": "r-cafe", "match": "cafe", "payee": "Corner Café", "categoryId": "food", "subcategoryId": "sc-coffee"}]));
        // Bought there by hand, on purpose with the parent alone.
        let mut kept = bill("by-hand", "2026-12-03", "Corner Café", -450);
        kept.splits[0].category_id = Some("food".into());
        b.transactions.push(kept);
        let line = |b: &Budget, id: &str| {
            let s = &b.transactions.iter().find(|t| t.id == id).unwrap().splits[0];
            (s.category_id.clone(), crate::subcategories::child_of(s).map(String::from))
        };
        let rows = review(&b, "cash", vec![bank_row("new", "2026-12-10", "CAFE 123 SEATTLE", -450), bank_row("same", "2026-12-03", "CAFE 123 SEATTLE", -450)]).unwrap();
        assert_eq!((rows[0].rename.as_deref(), rows[0].category_id.as_deref()), (Some("Corner Café"), Some("food")));
        assert_eq!(suggested(&rows[1]), ("match", Some("by-hand"), reason::PAYEE_RULE));
        let choices = vec![
            Choice { row: rows[0].clone(), action: "new".into(), match_id: None },
            Choice { row: rows[1].clone(), action: "match".into(), match_id: Some("by-hand".into()) },
        ];
        let saved = apply(b.clone(), "cash", choices).unwrap();
        let added = saved.transactions.iter().find(|t| t.extra.get("importedPayee") == Some(&json!("CAFE 123 SEATTLE")) && t.id != "by-hand").unwrap().id.clone();
        assert_eq!(line(&saved, &added), (Some("food".into()), Some("sc-coffee".into())));
        assert_eq!(line(&saved, "by-hand"), (Some("food".into()), None), "a match keeps its purchase's parent-only choice");
        // The rule's child archived since: the parent alone, never another child.
        let mut archived = b.clone();
        archived.extra["subcategories"][0]["archived"] = json!(true);
        let rows = review(&archived, "cash", vec![bank_row("new", "2026-12-10", "CAFE 123 SEATTLE", -450)]).unwrap();
        let saved = imported(archived, rows);
        let added = saved.transactions.iter().find(|t| t.id != "by-hand").unwrap().id.clone();
        assert_eq!(line(&saved, &added), (Some("food".into()), None));
        // Manual entry: a new purchase with no category takes the pair; one with a category the
        // person chose, or cleared on purpose (`keepCategory`), keeps it.
        let mut typed = bill("typed", "2026-12-12", "Cafe Roma", -300);
        typed.splits[0].category_id = None;
        let entered = |t: &Transaction| crate::commands::apply(b.clone(), "saveTransaction", &json!({"transaction": t})).unwrap().budget;
        assert_eq!(line(&entered(&typed), "typed"), (Some("food".into()), Some("sc-coffee".into())));
        let mut chosen = typed.clone();
        chosen.splits[0].category_id = Some("treats".into());
        assert_eq!(line(&entered(&chosen), "typed"), (Some("treats".into()), None));
        let mut cleared = typed.clone();
        cleared.extra.insert("keepCategory".into(), json!(true));
        assert_eq!(line(&entered(&cleared), "typed"), (None, None));
    }
    #[test]
    fn a_match_keeps_the_label_the_purchase_already_has() {
        let b = with_children(&[("2026-10-07", Some("sc-books"))]);
        let row = review(&b, "cash", vec![bank_row("a", "2026-10-07", "AMAZON EU", -2399)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("match", Some("p0"), reason::SAME_MERCHANT));
        let saved = apply(b, "cash", vec![Choice { row, action: "match".into(), match_id: Some("p0".into()) }]).unwrap();
        let line = &saved.transactions[0].splits[0];
        assert_eq!((line.category_id.as_deref(), crate::subcategories::child_of(line)), (Some("shopping"), Some("sc-books")));
    }
    #[test]
    fn reads_decimal_commas_and_refuses_amounts_it_cannot_tell_apart() {
        // A comma before the last one or two digits, with no dot, marks the cents.
        assert_eq!(money("12,34", "SAR"), Ok(1234));
        assert_eq!(money("-12,5", "SAR"), Ok(-1250));
        assert_eq!(money("1.234,56", "SAR"), Ok(123456));
        assert_eq!(money("1\u{a0}234,56", "SAR"), Ok(123456));
        assert_eq!(money("1.234.567", "SAR"), Ok(123456700));
        // Commas before groups of three still separate thousands, Indian grouping included.
        assert_eq!(money("1,234", "SAR"), Ok(123400));
        assert_eq!(money("-1,234,567.89", "SAR"), Ok(-123456789));
        assert_eq!(money("1,23,456.78", "SAR"), Ok(12345678));
        assert_eq!(money("(12.34)", "SAR"), Ok(-1234));
        assert_eq!(money("12.34-", "SAR"), Ok(-1234));
        // Anything else is refused rather than guessed.
        for s in [
            "12,3456",
            "1.234",
            "1,234.567",
            "1.234,567",
            "1,23,45",
            "1,2,345",
            "12.34.56",
        ] {
            assert!(money(s, "SAR").is_err(), "{s}");
        }
        // Through a whole file: a European bank's CSV, and an OFX amount with a decimal comma.
        let b = sample();
        let r = bank_rows(
            &b,
            "cash",
            "Date;Payee;Amount\n15/10/2026;Shop;-1.234,56\n16/10/2026;Cafe;-12,34",
            "csv",
            "dmy",
            false,
        )
        .unwrap();
        assert_eq!([r[0].amount, r[1].amount], [-123456, -1234]);
        let r = bank_rows(
            &b,
            "cash",
            "<OFX><STMTTRN><TRNAMT>-1,25<DTPOSTED>20261015<FITID>a</STMTTRN></OFX>",
            "ofx",
            "ymd",
            false,
        )
        .unwrap();
        assert_eq!(r[0].amount, -125);
    }
    #[test]
    fn reads_amounts_written_with_a_currency_sign_or_code() {
        assert_eq!(money("$12.34", "USD"), Ok(1234));
        assert_eq!(money("-$1,234.56", "USD"), Ok(-123456));
        assert_eq!(money("$-5.00", "USD"), Ok(-500));
        assert_eq!(money("($5.00)", "USD"), Ok(-500));
        assert_eq!(money("US$12.34", "USD"), Ok(1234));
        assert_eq!(money("€5", "EUR"), Ok(500));
        assert_eq!(money("-12,34 €", "EUR"), Ok(-1234));
        assert_eq!(money("£1,000.00", "GBP"), Ok(100000));
        assert_eq!(money("12.34 USD", "USD"), Ok(1234));
        assert_eq!(money("SAR -7.50", "SAR"), Ok(-750));
        // A written code has to be the budget's own currency.
        let wrong = money("12.34 EUR", "USD").unwrap_err();
        assert!(wrong.contains("EUR") && wrong.contains("USD"), "{wrong}");
        assert!(money("12.34 XY", "USD").is_err());
        // Debit and credit written after the amount.
        assert_eq!((money("12.34 DR", "USD"), money("$12.34CR", "USD"), money("-1,234.56 Cr", "USD")), (Ok(-1234), Ok(1234), Ok(123456)));
        let mut b = sample();
        b.currency = "USD".into();
        let r = bank_rows(
            &b,
            "cash",
            "Date,Payee,Amount\n2026-10-15,Shop,\"-$1,234.56\"",
            "csv",
            "ymd",
            false,
        )
        .unwrap();
        assert_eq!(r[0].amount, -123456);
    }
    #[test]
    fn finds_the_columns_under_the_names_banks_give_them() {
        let mut b = sample();
        b.currency = "USD".into();
        let read = |csv: &str| {
            let r = bank_rows(&b, "cash", csv, "csv", "mdy", false).unwrap();
            (r[0].date.clone(), r[0].payee.clone(), r[0].amount)
        };
        let shop = || ("2026-10-14".to_string(), "Shop".to_string(), -5000);
        assert_eq!(read("Details,Posting Date,Description,Amount,Type,Balance\nDEBIT,10/14/2026,Shop,-50.00,DEBIT_CARD,100.00"), shop());
        assert_eq!(
            read("Post Date,Transaction Description,Amount\n10/14/2026,Shop,-50.00"),
            shop()
        );
        assert_eq!(
            read("Trans Date,Description,Amount\n10/14/2026,Shop,-50.00"),
            shop()
        );
        // A transaction date wins over a posting date, whichever comes first.
        assert_eq!(
            read("Post Date,Trans. Date,Description,Amount\n10/15/2026,10/14/2026,Shop,-50.00"),
            shop()
        );
        assert_eq!(
            read("Trans. Date,Post Date,Description,Amount\n10/14/2026,10/15/2026,Shop,-50.00"),
            shop()
        );
        // Apple Card's layout: the merchant's name rather than the description with its address,
        // and the amount column named for its currency.
        assert_eq!(
            read("Transaction Date,Clearing Date,Description,Merchant,Category,Type,Amount (USD),Purchased By\n10/14/2026,10/15/2026,SHOP 12 MAIN ST SEATTLE WA,Shop,Other,Purchase,-50.00,Me"),
            shop()
        );
        // The column in the budget's currency is the one read.
        assert_eq!(
            read("Date,Payee,Amount (EUR),Amount (USD)\n10/14/2026,Shop,-46.00,-50.00"),
            shop()
        );
        // A column only in another currency isn't read as the budget's.
        assert!(bank_rows(&b, "cash", "Date,Payee,Amount (EUR)\n10/14/2026,Shop,-46.00", "csv", "mdy", false).unwrap().is_empty());
    }
    #[test]
    fn flips_signs_for_cards_that_write_purchases_as_positive() {
        let b = sample();
        let csv = "Date,Description,Amount\n2026-10-15,Shop,50.00\n2026-10-16,Payment,-20.00";
        let r = bank_rows(&b, "cash", csv, "csv", "ymd", true).unwrap();
        assert_eq!([r[0].amount, r[1].amount], [-5000, 2000]);
        let r = bank_rows(&b, "cash", csv, "csv", "ymd", false).unwrap();
        assert_eq!([r[0].amount, r[1].amount], [5000, -2000]);
        // Outflow and Inflow columns already say which way the money went.
        let r = bank_rows(
            &b,
            "cash",
            "Date,Payee,Outflow,Inflow\n2026-10-15,Shop,50.00,",
            "csv",
            "ymd",
            true,
        )
        .unwrap();
        assert_eq!(r[0].amount, -5000);
    }

    fn accounts() -> Budget {
        let mut b = sample();
        for (id, kind) in [("revolut", AccountKind::Cash), ("pension", AccountKind::Tracking)] {
            b.accounts.push(Account {
                extra: Default::default(),
                id: id.into(),
                name: id.into(),
                kind,
                opening_balance: 0,
                archived: false,
            });
        }
        b
    }
    fn import(b: Budget, account: &str, csv: &str) -> (Budget, Vec<Row>) {
        let rows = bank_rows(&b, account, csv, "csv", "ymd", false).unwrap();
        let choices = rows.iter().map(|r| {
            let only = (r.candidates.len() == 1).then(|| r.candidates[0].clone());
            Choice { row: r.clone(), action: if only.is_some() { "match" } else { "new" }.into(), match_id: only }
        }).collect();
        (apply(b, account, choices).unwrap(), rows)
    }
    #[test]
    fn the_other_side_of_money_moved_between_accounts_becomes_one_transfer() {
        let main = "Date,Payee,Amount\n2026-10-01,REVOLUT**1234,-200.00\n2026-10-02,Grocer,-50.00\n2026-10-03,Salary,3000.00";
        let (b, _) = import(accounts(), "cash", main);
        assert_eq!(b.transactions.len(), 3);
        let topup = b.transactions.iter().find(|t| t.payee == "REVOLUT**1234").unwrap().id.clone();
        // A day later in the other bank, and the same amount on a day too far away.
        let revolut = "Date,Description,Amount\n2026-10-02,Top-Up by *1234,200.00\n2026-10-20,Refund,50.00";
        let rows = bank_rows(&b, "revolut", revolut, "csv", "ymd", false).unwrap();
        assert_eq!((rows[0].candidates.clone(), rows[0].transfer_candidates.clone()), (vec![topup.clone()], vec![topup.clone()]));
        assert!(rows[1].candidates.is_empty() && rows[1].transfer_candidates.is_empty());
        let (b, _) = import(b, "revolut", revolut);
        assert_eq!(b.transactions.len(), 4, "the top-up isn't added twice");
        let t = b.transactions.iter().find(|t| t.id == topup).unwrap();
        assert_eq!((t.account_id.as_str(), t.transfer_account_id.as_deref()), ("cash", Some("revolut")));
        assert_eq!((t.payee.as_str(), t.splits.len(), t.transfer_status), ("", 0, Some(Cleared::Cleared)));
        assert_eq!(t.extra["bankImportMatches"].as_object().unwrap().len(), 2);
        assert_eq!(t.extra["importedPayee"], "REVOLUT**1234");
        let balances = crate::engine::calculate(&b, "2026-10").unwrap();
        let balance = |id: &str| balances.accounts.iter().find(|a| a.id == id).unwrap().balance;
        assert_eq!((balance("cash"), balance("revolut")), (100_000 - 20_000 - 5_000 + 300_000, 20_000 + 5_000));
        // Both files are known now, on both sides.
        assert!(bank_rows(&b, "revolut", revolut, "csv", "ymd", false).unwrap().iter().all(|r| r.duplicate));
        assert!(bank_rows(&b, "cash", main, "csv", "ymd", false).unwrap().iter().all(|r| r.duplicate));
    }
    #[test]
    fn each_side_is_offered_once_to_the_nearest_row_and_never_over_a_match_here_or_a_category() {
        let main = "Date,Payee,Amount\n2026-10-01,To Revolut,-100.00\n2026-10-08,To Revolut,-100.00\n2026-10-05,Shop,-30.00";
        let (mut b, _) = import(accounts(), "cash", main);
        // Spending someone categorized, and income they assigned, aren't loose.
        let shop = b.transactions.iter_mut().find(|t| t.payee == "Shop").unwrap();
        shop.splits[0].category_id = Some("food".into());
        let mut gift = purchase();
        (gift.id, gift.account_id, gift.amount, gift.date) = ("gift".into(), "cash".into(), 4_000, "2026-10-05".into());
        gift.splits = vec![Split { category_id: None, amount: 4_000, extra: json!({"unassigned": true}).as_object().unwrap().clone().into() }];
        b.transactions.push(gift);
        // A transaction already in this account wins over one elsewhere.
        let mut here = purchase();
        (here.id, here.account_id, here.amount, here.date) = ("here".into(), "revolut".into(), 10_000, "2026-10-16".into());
        here.splits[0].amount = 10_000;
        here.splits[0].category_id = None;
        let revolut = "Date,Description,Amount\n2026-10-07,Top-up,100.00\n2026-10-02,Top-up,100.00\n2026-10-05,Card,30.00\n2026-10-05,Back,-40.00";
        let rows = bank_rows(&b, "revolut", revolut, "csv", "ymd", false).unwrap();
        let offered = |r: &Row| b.transactions.iter().find(|t| r.transfer_candidates.first() == Some(&t.id)).map(|t| t.date.clone());
        assert_eq!(rows.iter().map(offered).collect::<Vec<_>>(), [Some("2026-10-08".into()), Some("2026-10-01".into()), None, None]);
        b.transactions.push(here);
        let rows = bank_rows(&b, "revolut", revolut, "csv", "ymd", false).unwrap();
        assert_eq!((rows[0].candidates.clone(), rows[0].transfer_candidates.len()), (vec!["here".to_string()], 0));
        assert_eq!(rows[1].transfer_candidates.len(), 1);
        // The compact review a phone reads carries the same offers.
        let compact = compact_review(&b, "revolut", revolut);
        let sets: Vec<_> = compact.items.iter().map(|i| &compact.candidate_sets[i.candidate_set].transfer_candidates).collect();
        assert_eq!(sets.iter().map(|s| s.len()).collect::<Vec<_>>(), [0, 1, 0, 0]);
        // A stale choice can't make a transfer of something no longer loose, or too far away.
        let mut far = rows[1].clone();
        far.date = "2026-10-09".into();
        let id = rows[1].transfer_candidates[0].clone();
        let error = apply(b.clone(), "revolut", vec![Choice { row: far.clone(), action: "match".into(), match_id: Some(id.clone()) }]).err().unwrap();
        // Taken as suggested, it's no longer the suggestion; chosen, it's checked as it always was.
        assert!(error.contains("Review it again"), "{error}");
        far.suggested_action.clear();
        let error = apply(b.clone(), "revolut", vec![Choice { row: far, action: "match".into(), match_id: Some(id) }]).err().unwrap();
        assert!(error.contains("Preview again"), "{error}");
    }
    #[test]
    fn a_transfer_across_the_budgets_edge_keeps_its_category() {
        let (b, _) = import(accounts(), "cash", "Date,Payee,Amount\n2026-10-01,Pension fund,-500.00");
        let (b, _) = import(b, "pension", "Date,Payee,Amount\n2026-10-03,Contribution,500.00");
        assert_eq!(b.transactions.len(), 1);
        let t = &b.transactions[0];
        assert_eq!((t.transfer_account_id.as_deref(), t.splits.len()), (Some("pension"), 1));
        assert!(t.splits[0].category_id.as_deref().is_some_and(|c| crate::workflows::placeholder(&b, c)), "still needs a category");
    }
    #[test]
    fn bank_text_decides_which_side_is_chosen_and_which_is_only_suggested() {
        let mut b = accounts();
        b.accounts.push(Account { extra: Default::default(), id: "joint".into(), name: "Joint account".into(), kind: AccountKind::Cash, opening_balance: 0, archived: false });
        let main = "Date,Payee,Amount\n2026-10-01,Grocer,-100.00\n2026-10-01,Top-up REVOLUT**1234,-100.00\n2026-10-01,To Joint,-50.00\n2026-10-08,A. Example,-70.00";
        let (b, _) = import(b, "cash", main);
        let id = |b: &Budget, payee: &str| b.transactions.iter().find(|t| t.payee == payee).unwrap().id.clone();
        let revolut = "Date,Description,Amount\n2026-10-02,Top-up,100.00\n2026-10-01,Payment received,50.00\n2026-10-09,Payment from A. Example,70.00";
        let rows = bank_rows(&b, "revolut", revolut, "csv", "ymd", false).unwrap();
        // The side whose text names Revolut wins over the grocer's, and is chosen.
        assert_eq!((rows[0].transfer_candidates.clone(), rows[0].transfer_sure), (vec![id(&b, "Top-up REVOLUT**1234")], true));
        // Money sent "To Joint" isn't the other side of a Revolut payment, whatever the amount.
        assert!(rows[1].transfer_candidates.is_empty());
        // Amount and date alone only suggest it.
        assert_eq!((rows[2].transfer_candidates.clone(), rows[2].transfer_sure), (vec![id(&b, "A. Example")], false));
        let (b, _) = import(b, "revolut", revolut);
        // Once they've been paired, the same wording between the same accounts is chosen next time.
        let (b, _) = import(b, "cash", "Date,Payee,Amount\n2026-11-08,A. Example,-80.00");
        let rows = bank_rows(&b, "revolut", "Date,Description,Amount\n2026-11-09,Payment from A. Example,80.00", "csv", "ymd", false).unwrap();
        assert_eq!((rows[0].transfer_candidates.len(), rows[0].transfer_sure), (1, true));
    }
    #[test]
    fn an_earlier_bank_row_of_the_same_amount_does_not_hide_a_transfer() {
        let (b, _) = import(accounts(), "revolut", "Date,Description,Amount,ID\n2026-10-01,Weekly top-up,100.00,a1");
        let (b, _) = import(b, "cash", "Date,Payee,Amount\n2026-10-07,Revolut,-100.00");
        let rows = bank_rows(&b, "revolut", "Date,Description,Amount,ID\n2026-10-08,Weekly top-up,100.00,a2", "csv", "ymd", false).unwrap();
        // Last week's top-up, already a bank row, is still listed, so the row needs a choice; the transfer is there to choose.
        assert_eq!(rows[0].candidates.len(), 2);
        assert_eq!((rows[0].previously_matched_candidates.len(), rows[0].transfer_candidates.len()), (1, 1));
    }
    #[test]
    fn a_transfer_written_the_same_way_week_after_week_is_chosen() {
        let weeks = |n: usize, payee: &str, sign: &str, from: u32| {
            let mut csv = String::from("Date,Payee,Amount\n");
            for w in 0..n {
                csv.push_str(&format!("2026-09-{:02},{payee},{sign}50.00\n", from + 7 * w as u32));
            }
            csv
        };
        for (n, sure) in [(RECURRING, true), (RECURRING - 1, false)] {
            let (b, _) = import(accounts(), "cash", &weeks(n, "Weekly saving", "-", 1));
            let rows = bank_rows(&b, "revolut", &weeks(n, "From A. Example", "", 2), "csv", "ymd", false).unwrap();
            assert!(rows.iter().all(|r| r.transfer_candidates.len() == 1 && r.transfer_sure == sure), "{n} weeks");
        }
    }

    // B03: what the review suggests for each row, and why (Request 44).
    /// 300 SAR in cash and a 90 SAR electricity bill entered on Dec 1, not yet cleared.
    fn bill_budget() -> Budget {
        let mut b = sample();
        b.currency = "SAR".into();
        b.accounts[0].opening_balance = 30_000;
        b.transactions.push(bill("electricity", "2026-12-01", "Electricity Co", -9_000));
        b
    }
    fn bill(id: &str, date: &str, payee: &str, amount: i64) -> Transaction {
        let mut t = purchase();
        (t.id, t.date, t.account_id, t.payee, t.amount, t.status) = (id.into(), date.into(), "cash".into(), payee.into(), amount, Cleared::Uncleared);
        t.splits[0].amount = amount;
        t
    }
    fn bank_row(fit: &str, date: &str, payee: &str, amount: i64) -> BankTransaction {
        BankTransaction { fit: fit.into(), date: date.into(), payee: payee.into(), memo: String::new(), amount, transfer_account_id: None }
    }
    fn suggested(r: &Row) -> (&str, Option<&str>, &str) {
        (r.suggested_action.as_str(), r.suggested_match_id.as_deref(), r.match_reason.as_str())
    }
    fn day(offset: i64) -> String {
        (NaiveDate::from_ymd_opt(2026, 12, 1).unwrap() + chrono::Duration::days(offset)).to_string()
    }
    /// The account's balance, and its cleared balance.
    fn balances(b: &Budget, account: &str) -> (i64, i64) {
        let opening = b.accounts.iter().find(|a| a.id == account).unwrap().opening_balance;
        let here: Vec<&Transaction> = b.transactions.iter().filter(|t| t.account_id == account).collect();
        let cleared = here.iter().filter(|t| t.status != Cleared::Uncleared).map(|t| t.amount).sum::<i64>();
        (opening + here.iter().map(|t| t.amount).sum::<i64>(), opening + cleared)
    }
    #[test]
    fn an_unrelated_purchase_of_the_same_amount_ten_days_later_waits_for_a_choice() {
        let b = bill_budget();
        let row = review(&b, "cash", vec![bank_row("corner", "2026-12-11", "CORNER MARKET", -9_000)]).unwrap().remove(0);
        assert_eq!(row.candidates, ["electricity"]);
        assert_eq!(suggested(&row), ("review", None, reason::DATE_GAP));
        // Matched: one purchase, 210 left, all of it cleared.
        let matched = apply(b.clone(), "cash", vec![Choice { row: row.clone(), action: "match".into(), match_id: Some("electricity".into()) }]).unwrap();
        assert_eq!(matched.transactions.len(), 1);
        assert_eq!(balances(&matched, "cash"), (21_000, 21_000));
        // Added: two purchases, 120 left, 210 of it cleared.
        let added = apply(b, "cash", vec![Choice { row, action: "new".into(), match_id: None }]).unwrap();
        assert_eq!(added.transactions.len(), 2);
        assert_eq!(balances(&added, "cash"), (12_000, 21_000));
        // The same row again is a duplicate either way.
        for b in [matched, added] {
            let again = review(&b, "cash", vec![bank_row("corner", "2026-12-11", "CORNER MARKET", -9_000)]).unwrap().remove(0);
            assert!(again.duplicate);
            assert_eq!(suggested(&again), ("skip", None, reason::KNOWN));
        }
    }
    #[test]
    fn a_match_is_suggested_only_within_three_days_and_with_the_merchant_said() {
        let mut ruled = bill_budget();
        ruled.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "SEC BILL", "payee": "Electricity Co"}]));
        for (offset, near) in [(0, true), (1, true), (3, true), (4, false), (10, false), (11, false)] {
            let date = day(offset);
            let same = review(&bill_budget(), "cash", vec![bank_row("a", &date, "ELECTRICITY CO 4471", -9_000)]).unwrap().remove(0);
            let other = review(&bill_budget(), "cash", vec![bank_row("b", &date, "CORNER MARKET", -9_000)]).unwrap().remove(0);
            let rule = review(&ruled, "cash", vec![bank_row("c", &date, "SEC BILL 99812", -9_000)]).unwrap().remove(0);
            let cryptic = review(&bill_budget(), "cash", vec![bank_row("d", &date, "POS PURCHASE 4471", -9_000)]).unwrap().remove(0);
            let expected = |why| match offset {
                11 => ("new", None, reason::NO_CANDIDATES),
                _ if !near => ("review", None, reason::DATE_GAP),
                _ => why,
            };
            assert_eq!(suggested(&same), expected(("match", Some("electricity"), reason::SAME_MERCHANT)), "day {offset}");
            assert_eq!(suggested(&other), expected(("review", None, reason::NO_EVIDENCE)), "day {offset}");
            assert_eq!(suggested(&rule), expected(("match", Some("electricity"), reason::PAYEE_RULE)), "day {offset}");
            assert_eq!(suggested(&cryptic), expected(("review", None, reason::NO_EVIDENCE)), "day {offset}");
            // The phones' compact review says the same of each row.
            for (budget, row, wording) in [(bill_budget(), &same, "ELECTRICITY CO 4471"), (bill_budget(), &other, "CORNER MARKET"), (ruled.clone(), &rule, "SEC BILL 99812")] {
                let compact = review_compact(&budget, "cash", vec![bank_row("x", &date, wording, -9_000)]).unwrap().items.remove(0);
                assert_eq!(suggested(&compact.row), suggested(row), "compact, day {offset}");
            }
            // The final action: a suggestion taken matches and keeps one transaction; a row left
            // to review is never imported until the person chooses, and Add then adds it.
            let took = |b: &Budget, row: &Row| {
                let action = if row.suggested_action == "review" { "skip".to_owned() } else { row.suggested_action.clone() };
                apply(b.clone(), "cash", vec![Choice { row: row.clone(), action, match_id: row.suggested_match_id.clone() }]).unwrap().transactions.len()
            };
            // Matched (days 0 to 3) or left waiting (4 and 10), the bill stays the only transaction;
            // on day 11 nothing could be it and the row is added.
            let count = if offset == 11 { 2 } else { 1 };
            assert_eq!(took(&bill_budget(), &same), count, "same merchant, day {offset}");
            assert_eq!(took(&ruled, &rule), count, "rule, day {offset}");
            assert_eq!(took(&bill_budget(), &other), count, "other merchant, day {offset}");
            let added = Choice { row: Row { suggested_action: String::new(), ..other.clone() }, action: "new".into(), match_id: None };
            assert_eq!(apply(bill_budget(), "cash", vec![added]).unwrap().transactions.len(), 2, "added, day {offset}");
        }
    }
    #[test]
    fn rules_that_rename_the_wording_elsewhere_or_disagree_are_no_evidence() {
        let mut b = bill_budget();
        // A rule says this wording is another payee: the payee's own name doesn't outweigh it.
        b.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "electricity", "payee": "Water Board"}]));
        let row = review(&b, "cash", vec![bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("review", None, reason::NO_EVIDENCE));
        // Two rules as specific as each other, renaming it differently.
        b.extra.insert("payeeRules".into(), json!([
            {"id": "r1", "match": "sec bill", "payee": "Electricity Co"},
            {"id": "r2", "match": "SEC-BILL", "payee": "Water Board"},
        ]));
        let row = review(&b, "cash", vec![bank_row("a", "2026-12-01", "SEC BILL", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("review", None, reason::NO_EVIDENCE));
        // A rule that only files the wording under a category leaves the merchant to speak.
        b.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "electricity", "categoryId": "food"}]));
        let row = review(&b, "cash", vec![bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("match", Some("electricity"), reason::SAME_MERCHANT));
    }
    #[test]
    fn two_possible_matches_a_used_one_or_a_near_amount_wait_for_a_choice() {
        let mut b = bill_budget();
        b.transactions.push(bill("electricity-2", "2026-12-02", "Electricity Co", -9_000));
        let row = review(&b, "cash", vec![bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("review", None, reason::AMBIGUOUS));
        // One already matched by another bank source.
        let b = apply(bill_budget(), "cash", vec![Choice { row: review(&bill_budget(), "cash", vec![bank_row("sms", "2026-12-01", "ELECTRICITY CO", -9_000)]).unwrap().remove(0), action: "match".into(), match_id: Some("electricity".into()) }]).unwrap();
        let row = review(&b, "cash", vec![bank_row("file", "2026-12-01", "ELECTRICITY CO", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("review", None, reason::PREVIOUSLY_MATCHED));
        // Money in another currency: a near amount is only offered.
        let row = review_near(&bill_budget(), "cash", vec![(bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_050), 100)]).unwrap().remove(0);
        assert_eq!(row.candidates, ["electricity"]);
        assert_eq!(suggested(&row), ("review", None, reason::NEAR_AMOUNT));
        // A row going to another account would turn the purchase into a transfer.
        let mut moved = bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_000);
        moved.transfer_account_id = Some("card".into());
        let row = review(&bill_budget(), "cash", vec![moved]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("review", None, reason::STRUCTURAL));
    }
    #[test]
    fn rows_sharing_a_pool_are_judged_each_on_its_own_and_never_both_given_one_transaction() {
        let b = bill_budget();
        let raw = || vec![bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_000), bank_row("b", "2026-12-01", "CORNER MARKET", -9_000)];
        let compact = review_compact(&b, "cash", raw()).unwrap();
        assert_eq!(compact.candidate_sets.len(), 1, "one pool for both");
        assert!(compact.items.iter().all(|i| i.candidate_set == 0 && i.row.candidates.is_empty()));
        let full = review(&b, "cash", raw()).unwrap();
        for rows in [full.iter().collect::<Vec<_>>(), compact.items.iter().map(|i| &i.row).collect()] {
            assert_eq!(suggested(rows[0]), ("match", Some("electricity"), reason::SAME_MERCHANT));
            assert_eq!(suggested(rows[1]), ("review", None, reason::NO_EVIDENCE));
        }
        // Two rows that both look like the bill: neither is suggested it.
        let twice = review_compact(&b, "cash", vec![bank_row("a", "2026-12-01", "ELECTRICITY CO", -9_000), bank_row("b", "2026-12-02", "ELECTRICITY CO", -9_000)]).unwrap();
        assert!(twice.items.iter().all(|i| suggested(&i.row) == ("review", None, reason::SHARED)));
        // Taking the suggestion for one row, and choosing for the other, imports both.
        let rows = full;
        let choices = vec![
            Choice { row: rows[0].clone(), action: "match".into(), match_id: Some("electricity".into()) },
            Choice { row: Row { suggested_action: String::new(), ..rows[1].clone() }, action: "new".into(), match_id: None },
        ];
        let saved = apply(b, "cash", choices).unwrap();
        assert_eq!(saved.transactions.len(), 2);
    }
    #[test]
    fn a_suggestion_taken_from_an_older_review_is_refused_once_it_has_changed() {
        let b = sample();
        let row = review(&b, "card", vec![bank_row("a", "2026-10-15", "SHOP", -5_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("new", None, reason::NO_CANDIDATES));
        // The purchase is entered elsewhere before the import is saved.
        let mut later = b.clone();
        later.transactions.push(purchase());
        let took = Choice { row: row.clone(), action: "new".into(), match_id: None };
        assert_eq!(apply(later.clone(), "card", vec![took]).unwrap_err(), "The budget or this change is different from what you reviewed. Review it again.");
        // Chosen by the user, it's theirs to make.
        let chose = Choice { row: Row { suggested_action: String::new(), ..row.clone() }, action: "new".into(), match_id: None };
        assert_eq!(apply(later.clone(), "card", vec![chose]).unwrap().transactions.len(), 2);
        // A match taken from the review is applied while it's still the one suggested.
        let row = review(&later, "card", vec![bank_row("a", "2026-10-15", "SHOP", -5_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("match", Some("tx"), reason::SAME_MERCHANT));
        let took = || Choice { row: row.clone(), action: "match".into(), match_id: Some("tx".into()) };
        assert_eq!(apply(later.clone(), "card", vec![took()]).unwrap().transactions.len(), 1);
        let mut renamed = later;
        renamed.transactions[0].payee = "Bakery".into();
        assert!(apply(renamed, "card", vec![took()]).is_err());
    }
    /// A planned car loan's 450.00 payment, imported from the bank: its interest is estimated
    /// once, for the row the import adds. A second import of the same rows (or a match to the
    /// payment from another source) adds nothing, so an estimate deleted since stays deleted.
    #[test]
    fn a_loan_payment_an_import_adds_is_charged_once_and_never_again_by_a_second_import() {
        use crate::loan_records::tests::{plan, planned};
        let charges = |b: &Budget| b.transactions.iter().filter(|t| t.account_id == "car" && crate::loan_charges::is_charge(t)).count();
        let payment = || BankTransaction { transfer_account_id: Some("car".into()), ..bank_row("pay-jan", "2027-01-20", "CAR LOAN", -45_000) };
        let b = planned(plan());
        let first = review(&b, "cash", vec![payment()]).unwrap();
        let chosen = |rows: Vec<Row>, action: &str| rows.into_iter().map(|row| Choice { row, action: action.into(), match_id: None }).collect::<Vec<_>>();
        let imported = apply(b.clone(), "cash", chosen(first, "new")).unwrap();
        assert_eq!(charges(&imported), 1);
        let owed = crate::loan_timeline::for_loan(&imported, "car", "2027-01-20").unwrap().owed();
        assert_eq!(owed, 1_161_000);
        // The estimate is deleted; the same file comes again and is skipped as known.
        let mut deleted = imported.clone();
        deleted.transactions.retain(|t| !crate::loan_charges::is_charge(t));
        let again = review(&deleted, "cash", vec![payment()]).unwrap();
        assert_eq!(suggested(&again[0]), ("skip", None, reason::KNOWN));
        let after = apply(deleted.clone(), "cash", chosen(again, "skip")).unwrap();
        assert_eq!(charges(&after), 0);
        // Another source's copy of it, matched to the payment saved: no estimate either.
        let other = review(&deleted, "cash", vec![bank_row("sync-jan", "2027-01-20", "CAR LOAN", -45_000)]).unwrap().remove(0);
        let id = deleted.transactions.iter().find(|t| t.transfer_account_id.as_deref() == Some("car")).unwrap().id.clone();
        assert!(other.candidates.contains(&id), "{:?}", other.candidates);
        let matched = apply(deleted.clone(), "cash", vec![Choice { row: Row { suggested_action: String::new(), ..other }, action: "match".into(), match_id: Some(id) }]).unwrap();
        assert_eq!((charges(&matched), matched.transactions.len()), (0, deleted.transactions.len()));
        // The lender's own file carries its charges: nothing is estimated for it, nor for a
        // payment while its loan holds a lender's row nobody has said the period of
        // (`loan_charges::lender_row`), however far from the payment it is.
        let statement = review(&b, "car", vec![bank_row("car-jan", "2027-01-20", "PAYMENT", 45_000)]).unwrap();
        assert_eq!(charges(&apply(b.clone(), "car", chosen(statement, "new")).unwrap()), 0);
        let mut lender = b.clone();
        let mut interest = bill("car-interest", "2027-01-20", "INTEREST", -6_000);
        (interest.account_id, interest.splits[0].category_id) = ("car".into(), None);
        lender.transactions.push(interest);
        let beside = apply(lender.clone(), "cash", chosen(review(&lender, "cash", vec![payment()]).unwrap(), "new")).unwrap();
        assert_eq!(charges(&beside), 0);
        let mut far = lender.clone();
        far.transactions.last_mut().unwrap().date = "2027-03-25".into();
        let later = apply(far.clone(), "cash", chosen(review(&far, "cash", vec![payment()]).unwrap(), "new")).unwrap();
        assert_eq!(charges(&later), 0, "two months away, it still waits for the statement to be used");
    }
    /// The lender's file of a planned loan: its interest row is that installment's statement
    /// figure, in place of the estimate the review showed it replacing (`loanRepairCharge`
    /// `useStatement`), in either order: a payment imported after it estimates nothing more.
    /// Anything unclear is left a charge to review, and a reading changed since is refused.
    #[test]
    fn a_lenders_interest_row_is_used_as_the_statement_for_its_installment_in_either_order() {
        use crate::loan_records::tests::{plan, planned};
        use crate::loan_charges::ChargeIndex;
        const ESTIMATE: &str = "loan-charge:e215511a324c5a4bdc4f3854a6af483c7db29b33f6e418f0e5552977a46d882b";
        let chosen = |rows: Vec<Row>| rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect::<Vec<_>>();
        let payment = || BankTransaction { transfer_account_id: Some("car".into()), ..bank_row("pay-jan", "2027-01-20", "CAR LOAN", -45_000) };
        let lender = |date: &str, amount: i64| bank_row(&format!("int-{date}-{amount}"), date, "INTEREST", -amount);
        // (due date, component amounts, source) of each charge the loan has, and what it owes.
        let charged = |b: &Budget| {
            let mut list: Vec<(String, i64, String)> = ChargeIndex::new(b).for_loan("car").map(|f| {
                let due = match &f.period { crate::loan_charges::ChargePeriod::Due(d) => d.clone(), other => format!("{other:?}") };
                (due, f.amount, f.charge.as_ref().map_or("none".into(), |c| json!(c.source).as_str().unwrap().to_owned()))
            }).collect();
            list.sort();
            (list, crate::loan_timeline::for_loan(b, "car", "2027-01-25").unwrap().owed())
        };
        let b = planned(plan());
        // After the payment's estimate: the same 60.00 replaces it, part for part.
        let paid = apply(b.clone(), "cash", chosen(review(&b, "cash", vec![payment()]).unwrap())).unwrap();
        assert_eq!(charged(&paid), (vec![("2027-01-20".into(), 6000, "generated".into())], 1_161_000));
        let rows = review(&paid, "car", vec![lender("2027-01-21", 6000)]).unwrap();
        assert_eq!(rows[0].statement_charge, Some(StatementCharge { due_date: "2027-01-20".into(), interest: 6000, fees: 0, escrow: 0,
            replaces: vec![ESTIMATE.into()], estimated: 6000 }));
        let used = apply(paid.clone(), "car", chosen(rows.clone())).unwrap();
        assert_eq!(charged(&used), (vec![("2027-01-20".into(), 6000, "statement".into())], 1_161_000));
        assert!(!used.transactions.iter().any(|t| t.id == ESTIMATE));
        let row = used.transactions.iter().find(|t| t.extra.get("importedPayee") == Some(&json!("INTEREST"))).unwrap();
        assert_eq!((row.date.as_str(), row.amount), ("2027-01-21", -6000), "the lender's own row, date and bank identity kept");
        assert!(row.extra.get("bankImportIds").is_some());
        // The lender's 60.10, on a loan with no fees: all interest, still in the estimate's place.
        let rows = review(&paid, "car", vec![lender("2027-01-21", 6010)]).unwrap();
        assert_eq!(rows[0].statement_charge.as_ref().map(|c| (c.interest, c.replaces.len(), c.estimated)), Some((6010, 1, 6000)));
        assert_eq!(charged(&apply(paid.clone(), "car", chosen(rows)).unwrap()), (vec![("2027-01-20".into(), 6010, "statement".into())], 1_161_010));
        // Before any payment: the statement first, then the payment estimates nothing more.
        let rows = review(&b, "car", vec![lender("2027-01-19", 6010)]).unwrap();
        assert_eq!(rows[0].statement_charge.as_ref().map(|c| (c.interest, c.replaces.len())), Some((6010, 0)));
        let first = apply(b.clone(), "car", chosen(rows)).unwrap();
        let then = apply(first.clone(), "cash", chosen(review(&first, "cash", vec![payment()]).unwrap())).unwrap();
        assert_eq!(charged(&then), (vec![("2027-01-20".into(), 6010, "statement".into())], 1_161_010));
        // Unclear: two rows for one installment, a row far from any due date, a loan with fees
        // and no estimate to read the parts from, and an installment with a statement already.
        let offered = |b: &Budget, rows: Vec<BankTransaction>| review(b, "car", rows).unwrap().into_iter().map(|r| r.statement_charge.is_some()).collect::<Vec<_>>();
        assert_eq!(offered(&b, vec![lender("2027-01-19", 6000), lender("2027-01-22", 500)]), [false, false]);
        assert_eq!(offered(&b, vec![lender("2027-02-05", 6000)]), [false]);
        let mut fees = b.clone();
        fees.extra.get_mut("loans").unwrap()[0]["monthlyFees"] = json!(500);
        assert_eq!(offered(&fees, vec![lender("2027-01-19", 6500)]), [false]);
        assert_eq!(offered(&then, vec![lender("2027-01-23", 6010)]), [false]);
        // Without the offer (the person said no), the row stays a charge whose period is unknown.
        let mut declined = review(&paid, "car", vec![lender("2027-01-21", 6000)]).unwrap();
        declined[0].statement_charge = None;
        let kept = apply(paid.clone(), "car", chosen(declined)).unwrap();
        assert!(kept.transactions.iter().any(|t| t.id == ESTIMATE));
        assert!(crate::loan_timeline::for_loan(&kept, "car", "2027-01-25").unwrap().reviews.iter()
            .any(|r| matches!(r, crate::loan_timeline::Review::UnknownCharge { .. })));
        // Reviewed before the payment's estimate came: a different reading, so a new review.
        let early = review(&b, "car", vec![lender("2027-01-21", 6000)]).unwrap();
        assert!(apply(paid.clone(), "car", chosen(early)).unwrap_err().contains("Review it again"));
    }
    /// A row that may be a schedule's next occurrence, not entered yet, is offered as it but never
    /// suggested: the person confirms it apart from matching (the `schedule` action). Confirmed,
    /// the row is added as that occurrence, with the schedule's category, and the schedule moves
    /// on, so it isn't entered a second time. Anything unclear offers nothing.
    #[test]
    fn an_unentered_schedule_occurrence_is_linked_only_when_the_person_confirms_it() {
        let rent = |next: &str, frequency: &str, paused: bool| {
            let mut template = bill("template", next, "Rent", -9_000);
            template.splits[0].category_id = Some("food".into());
            json!([{"id": "rent", "nextDate": next, "anchorDate": "2026-11-05", "frequency": frequency, "paused": paused, "transaction": template}])
        };
        let mut b = bill_budget();
        b.transactions.clear();
        b.extra.insert("schedules".into(), rent("2027-01-05", "monthly", false));
        let row = review(&b, "cash", vec![bank_row("jan", "2027-01-06", "ACME PROPERTIES", -9_000)]).unwrap().remove(0);
        assert_eq!(row.schedule_link, Some(ScheduleLink { schedule_id: "rent".into(), scheduled_date: "2027-01-05".into(), payee: "Rent".into() }));
        assert_eq!(suggested(&row), ("new", None, reason::NO_CANDIDATES), "never suggested");
        // Confirmed: the occurrence, with its category; the schedule moves on and enters nothing more for January.
        let linked = apply(b.clone(), "cash", vec![Choice { row: row.clone(), action: "schedule".into(), match_id: None }]).unwrap();
        let t = &linked.transactions[0];
        assert_eq!((t.extra.get("scheduleId"), t.extra.get("scheduledDate")), (Some(&json!("rent")), Some(&json!("2027-01-05"))));
        assert_eq!(t.splits[0].category_id.as_deref(), Some("food"));
        assert_eq!(crate::schedules::read(&linked).unwrap()[0].next_date.as_deref(), Some("2027-02-05"));
        let posted = crate::commands::apply(linked.clone(), "applySchedules", &json!({"through": "2027-01-31"})).unwrap().budget;
        assert_eq!(posted.transactions.len(), 1);
        // Added as new: no link, and the schedule is as it was.
        let added = apply(b.clone(), "cash", vec![Choice { row: row.clone(), action: "new".into(), match_id: None }]).unwrap();
        assert!(added.transactions[0].extra.get("scheduleId").is_none());
        assert_eq!(crate::schedules::read(&added).unwrap()[0].next_date.as_deref(), Some("2027-01-05"));
        // Entered meanwhile: what was reviewed no longer holds.
        let entered = crate::commands::apply(b.clone(), "applySchedules", &json!({"through": "2027-01-05"})).unwrap().budget;
        assert!(apply(entered, "cash", vec![Choice { row: row.clone(), action: "schedule".into(), match_id: None }]).unwrap_err().contains("Review it again"));
        // A choice of it with no offer is no choice.
        let mut unoffered = row.clone();
        unoffered.schedule_link = None;
        assert!(apply(b.clone(), "cash", vec![Choice { row: unoffered, action: "schedule".into(), match_id: None }]).is_err());
        // A one-time schedule is done once its occurrence is in.
        let mut once = b.clone();
        once.extra.insert("schedules".into(), rent("2027-01-05", "never", false));
        let row = review(&once, "cash", vec![bank_row("jan", "2027-01-06", "ACME PROPERTIES", -9_000)]).unwrap().remove(0);
        assert!(crate::schedules::read(&apply(once, "cash", vec![Choice { row, action: "schedule".into(), match_id: None }]).unwrap()).unwrap().is_empty());
        // Nothing offered: two rows that could be it, four days away, another amount, or paused.
        let offered = |b: &Budget, rows: Vec<BankTransaction>| review(b, "cash", rows).unwrap().iter().map(|r| r.schedule_link.is_some()).collect::<Vec<_>>();
        assert_eq!(offered(&b, vec![bank_row("a", "2027-01-05", "ACME", -9_000), bank_row("b", "2027-01-06", "ACME", -9_000)]), [false, false]);
        assert_eq!(offered(&b, vec![bank_row("a", "2027-01-09", "ACME", -9_000)]), [false]);
        assert_eq!(offered(&b, vec![bank_row("a", "2027-01-05", "ACME", -9_001)]), [false]);
        let mut paused = b.clone();
        paused.extra.insert("schedules".into(), rent("2027-01-05", "monthly", true));
        assert_eq!(offered(&paused, vec![bank_row("a", "2027-01-05", "ACME", -9_000)]), [false]);
    }
    /// X05: a planned $450 installment with a linked $350 schedule. $150 of it is paid against the
    /// schedule's occurrence; the bank file's row is matched to that payment, and the same
    /// movement from a second source (as a bank text's copy comes) waits as matched before.
    /// $300 is still due ($200 required, $100 voluntary), the schedule posts only its $200, and
    /// there is one interest charge, no second transfer and no duplicate warning.
    #[test]
    fn x05_a_part_payment_matched_from_a_file_and_seen_again_leaves_300_due_and_one_charge() {
        use crate::loan_records::tests::{plan, planned, transfer};
        let mut p = plan();
        (p["linkedScheduleId"], p["firstScheduleDate"]) = (json!("car-transfer"), json!("2027-01-18"));
        let mut b = planned(p);
        b.extra.insert("schedules".into(), json!([{"id": "car-transfer", "nextDate": "2027-01-18", "anchorDate": "2027-01-18",
            "frequency": "monthly", "paused": false, "transaction": transfer("template", "2027-01-18", 35000)}]));
        let b = crate::commands::apply(b, "loanRecordPayment", &json!({"id": "part", "loanAccountId": "car", "fromAccountId": "cash",
            "amount": 15000, "date": "2027-01-17", "asOfDate": "2027-01-17", "payee": "Car loan",
            "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-18"}})).unwrap().budget;
        let charges = |b: &Budget| b.transactions.iter().filter(|t| crate::loan_charges::is_charge(t)).count();
        let state = |b: &Budget| {
            let t = crate::loan_timeline::for_loan(b, "car", "2027-01-18").unwrap();
            let jan = &t.installments[0];
            (jan.required_remaining(), jan.extra_remaining(), jan.occurrence.as_ref().map(|o| o.remaining), charges(b), b.transactions.len())
        };
        let before = state(&b);
        assert_eq!(before, (20000, 10000, Some(20000), 1, 2));
        // The plan's own schedule is never offered as a row's occurrence: its payments answer the plan's review.
        let whole = BankTransaction { transfer_account_id: Some("car".into()), ..bank_row("whole", "2027-01-18", "CAR LOAN", -35000) };
        assert_eq!(review(&b, "cash", vec![whole]).unwrap()[0].schedule_link, None);
        // The bank file: its row is the $150 payment.
        let row = review(&b, "cash", vec![bank_row("bank-0117", "2027-01-17", "CAR LOAN", -15000)]).unwrap().remove(0);
        assert_eq!((row.suggested_action.as_str(), row.suggested_match_id.as_deref()), ("match", Some("part")), "{}", row.match_reason);
        let matched = apply(b.clone(), "cash", vec![Choice { row, action: "match".into(), match_id: Some("part".into()) }]).unwrap();
        assert_eq!(state(&matched), before);
        // The same movement again from another source: matched before, so it waits for the
        // person, with no duplicate warning; matched, it adds nothing.
        let again = review(&matched, "cash", vec![bank_row("text-0117", "2027-01-17", "CAR LOAN", -15000)]).unwrap().remove(0);
        assert_eq!((again.suggested_action.as_str(), again.match_reason.as_str()), ("review", reason::PREVIOUSLY_MATCHED));
        assert!(!again.duplicate && !again.possible_duplicate);
        let both = apply(matched.clone(), "cash", vec![Choice { row: again, action: "match".into(), match_id: Some("part".into()) }]).unwrap();
        assert_eq!(state(&both), before);
        let part = both.transactions.iter().find(|t| t.id == "part").unwrap();
        assert_eq!(part.extra["bankImportIds"].as_array().map(Vec::len), Some(2));
        // The schedule's occurrence posts only what it still holds: no extra outflow.
        let posted = crate::commands::apply(both, "applySchedules", &json!({"through": "2027-01-18"})).unwrap().budget;
        assert_eq!(posted.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-01-18").map(|t| t.amount), Some(-20000));
        assert_eq!(charges(&posted), 1);
    }
    /// An unmarked payment a few days before a later month's due date, once imported, is asked
    /// about (`Review::NextInstallment`) and counted as principal until answered: its import
    /// allocates nothing and estimates no charge for that installment. The whole file's payments
    /// are charged together, each installment once; the answer charges the next one once.
    #[test]
    fn an_imported_payment_days_before_next_months_installment_is_asked_about_and_charged_only_when_answered() {
        use crate::loan_records::tests::{plan, planned};
        let mut p = plan();
        (p["firstDueDate"], p["dueDay"]) = (json!("2027-01-02"), json!(2));
        let b = planned(p);
        let pay = |fit: &str, date: &str| BankTransaction { transfer_account_id: Some("car".into()), ..bank_row(fit, date, "CAR LOAN", -45_000) };
        let rows = review(&b, "cash", vec![pay("jan", "2027-01-02"), pay("late", "2027-01-28")]).unwrap();
        let saved = apply(b.clone(), "cash", rows.into_iter().map(|row| Choice { row, action: "new".into(), match_id: None }).collect()).unwrap();
        let dues = |b: &Budget| {
            let mut d: Vec<String> = crate::loan_charges::ChargeIndex::new(b).for_loan("car").filter_map(|f| match &f.period {
                crate::loan_charges::ChargePeriod::Due(d) => Some(d.clone()), _ => None }).collect();
            d.sort();
            d
        };
        assert_eq!(dues(&saved), ["2027-01-02"]);
        let late = saved.transactions.iter().find(|t| t.date == "2027-01-28" && t.transfer_account_id.is_some()).unwrap().id.clone();
        let t = saved.transactions.iter().find(|t| t.id == late).unwrap();
        assert!(!t.extra.contains_key(crate::loan_records::keys::LOAN_ALLOCATIONS), "an import allocates nothing on its own");
        let reviews = crate::loan_timeline::for_loan(&saved, "car", "2027-01-28").unwrap().reviews;
        assert_eq!(reviews, vec![crate::loan_timeline::Review::NextInstallment { transaction_id: late.clone(), due_date: "2027-02-02".into() }]);
        // Answered **Pay next installment**: February is credited and charged, once.
        let answered = crate::commands::apply(saved, "loanRematch", &json!({"transactionId": late, "loanAccountId": "car", "match": "2027-02-02"})).unwrap().budget;
        assert_eq!(dues(&answered), ["2027-01-02", "2027-02-02"]);
        assert!(crate::loan_timeline::for_loan(&answered, "car", "2027-01-28").unwrap().reviews.is_empty());
        let again = crate::commands::apply(answered.clone(), "loanRematch", &json!({"transactionId": late, "loanAccountId": "car", "match": "2027-02-02"})).unwrap().budget;
        assert_eq!(dues(&again), dues(&answered));
    }
    /// A statement replacing an estimate that was reconciled on a protected loan account removes
    /// a reconciled entry: the import's save asks first (F05) and, approved, saves it as reviewed.
    #[test]
    fn a_statement_replacing_a_reconciled_estimate_is_saved_only_with_the_reviews_approval() {
        use crate::commands::Step;
        use crate::edit_review::{Approval, CONFIRM_RECONCILED};
        use crate::loan_records::tests::{plan, planned};
        let b = planned(plan());
        let payment = BankTransaction { transfer_account_id: Some("car".into()), ..bank_row("pay-jan", "2027-01-20", "CAR LOAN", -45_000) };
        let mut paid = apply(b.clone(), "cash", review(&b, "cash", vec![payment]).unwrap().into_iter()
            .map(|row| Choice { row, action: "new".into(), match_id: None }).collect()).unwrap();
        for t in paid.transactions.iter_mut().filter(|t| t.account_id == "car" || t.transfer_account_id.as_deref() == Some("car")) {
            t.status = Cleared::Reconciled;
            if t.transfer_account_id.is_some() { t.transfer_status = Some(Cleared::Reconciled); }
        }
        crate::reconciled::set(paid.accounts.iter_mut().find(|a| a.id == "car").unwrap(), true);
        validate(&paid).unwrap();
        let rows = review(&paid, "car", vec![bank_row("int", "2027-01-21", "INTEREST", -6000)]).unwrap();
        assert_eq!(rows[0].statement_charge.as_ref().map(|c| c.replaces.len()), Some(1));
        let steps = || vec![Step::Command { method: "bankApply".into(), params: json!({"accountId": "car",
            "choices": [{"row": Row { suggested_action: String::new(), ..rows[0].clone() }, "action": "new", "matchId": null}]})}];
        let dir = tempfile::tempdir().unwrap();
        let mut store = crate::store::Store::open_budget(&dir.path().join("budget.sqlite3"), "b").unwrap();
        let token = store.status().unwrap().token;
        let token = store.save(&paid, &token).unwrap().token;
        let refused = store.edit_steps(&token, steps(), "2027-01", None, None).unwrap_err();
        assert!(refused.starts_with(CONFIRM_RECONCILED), "{refused}");
        assert_eq!(store.saved().unwrap().0.transactions.len(), paid.transactions.len(), "nothing saved");
        let reviewed = store.preview_steps(&token, steps(), None).unwrap();
        assert!(reviewed.reconciled.is_some() && !reviewed.approvals.is_empty());
        let approval = Approval { preview_key: reviewed.preview_key };
        store.approved(Some(approval), |s| s.edit_steps(&token, steps(), "2027-01", None, None)).unwrap();
        let saved = store.saved().unwrap().0;
        assert!(!saved.transactions.iter().any(|t| t.id.starts_with(crate::loan_charges::CHARGE_PREFIX)));
        assert_eq!(crate::loan_timeline::for_loan(&saved, "car", "2027-01-25").unwrap().owed(), 1_161_000);
    }
    /// A transfer conversion the person chose in an import goes through the save's reconciled
    /// review (F05) like any edit. Joined as the other side of a card payment, a reconciled entry
    /// of a protected account keeps its amount, date and status (and the account its balance), so
    /// there's nothing to ask; a change to any of them would ask, and refused, save nothing.
    #[test]
    fn a_transfer_conversion_chosen_in_an_import_is_reviewed_for_reconciled_changes_on_save() {
        use crate::commands::Step;
        use crate::edit_review::CONFIRM_RECONCILED;
        let mut b = sample();
        b.accounts[0].name = "Everyday".into();
        crate::reconciled::set(&mut b.accounts[0], true);
        let mut moved = bill("move", "2026-12-01", "TO AMEX", -50_000);
        (moved.status, moved.splits[0].category_id) = (Cleared::Reconciled, None);
        b.transactions.push(moved);
        validate(&b).unwrap();
        let row = review(&b, "card", vec![bank_row("in", "2026-12-01", "PAYMENT FROM EVERYDAY", 50_000)]).unwrap().remove(0);
        assert_eq!(row.transfer_candidates, ["move"]);
        let steps = |choices: Value| vec![Step::Command { method: "bankApply".into(), params: json!({"accountId": "card", "choices": choices}) }];
        let matched = || json!([{"row": Row { suggested_action: String::new(), ..row.clone() }, "action": "match", "matchId": "move"}]);
        let dir = tempfile::tempdir().unwrap();
        let mut store = crate::store::Store::open_budget(&dir.path().join("budget.sqlite3"), "b").unwrap();
        let token = store.status().unwrap().token;
        let token = store.save(&b, &token).unwrap().token;
        let reviewed = store.preview_steps(&token, steps(matched()), None).unwrap();
        assert!(reviewed.approvals.is_empty() && reviewed.reconciled.is_none());
        // The same save asks once the import would change the reconciled entry: here, a step
        // that clears it, as a match to a reconciled side must never do on its own.
        let mut cleared = b.transactions.iter().find(|t| t.id == "move").unwrap().clone();
        cleared.status = Cleared::Cleared;
        let mut changing = steps(matched());
        changing.push(Step::Command { method: "saveTransaction".into(), params: json!({"transaction": cleared}) });
        let refused = store.edit_steps(&token, changing, "2026-12", None, None).unwrap_err();
        assert!(refused.starts_with(CONFIRM_RECONCILED), "{refused}");
        assert!(store.saved().unwrap().0.transactions.iter().all(|t| t.transfer_account_id.is_none()));
        // Saved as reviewed: the payment is a transfer, still reconciled on Everyday's side.
        store.edit_steps(&token, steps(matched()), "2026-12", None, None).unwrap();
        let saved = store.saved().unwrap().0;
        let joined = saved.transactions.iter().find(|t| t.id == "move").unwrap();
        assert_eq!((joined.transfer_account_id.as_deref(), joined.status, joined.amount), (Some("card"), Cleared::Reconciled, -50_000));
    }
    /// Everyday and Amex accounts, with a 500 payment from one to the other entered on Dec 1.
    fn card_payment() -> Budget {
        let mut b = sample();
        b.accounts[0].name = "Everyday".into();
        b.accounts[1].name = "Amex Gold".into();
        let mut t = bill("payment", "2026-12-01", "", -50_000);
        t.transfer_account_id = Some("card".into());
        t.transfer_status = Some(Cleared::Uncleared);
        t.splits.clear();
        b.transactions.push(t);
        validate(&b).unwrap();
        b
    }
    #[test]
    fn a_transfer_already_entered_is_suggested_from_either_side_when_the_text_names_the_other_account() {
        let b = card_payment();
        for (offset, close) in [(0, true), (1, true), (3, true), (4, false), (10, false), (11, false)] {
            let date = day(offset);
            let expected = |why| match offset { 11 => ("new", None, reason::NO_CANDIDATES), _ if !close => ("review", None, reason::DATE_GAP), _ => why };
            let from = review(&b, "cash", vec![bank_row("a", &date, "AMEX GOLD PAYMENT", -50_000)]).unwrap().remove(0);
            let to = review(&b, "card", vec![bank_row("b", &date, "PAYMENT FROM EVERYDAY", 50_000)]).unwrap().remove(0);
            let plain = review(&b, "card", vec![bank_row("c", &date, "PAYMENT THANK YOU", 50_000)]).unwrap().remove(0);
            assert_eq!(suggested(&from), expected(("match", Some("payment"), reason::SAME_TRANSFER)), "day {offset}");
            assert_eq!(suggested(&to), expected(("match", Some("payment"), reason::SAME_TRANSFER)), "day {offset}");
            assert_eq!(suggested(&plain), expected(("review", None, reason::NO_EVIDENCE)), "day {offset}");
        }
        // Matched once with its wording, the card's side is known by it the next time.
        let plain = review(&b, "card", vec![bank_row("c", "2026-12-01", "PAYMENT THANK YOU", 50_000)]).unwrap().remove(0);
        let mut b = apply(b, "card", vec![Choice { row: plain, action: "match".into(), match_id: Some("payment".into()) }]).unwrap();
        assert_eq!(b.transactions[0].extra["transferImportedPayee"], "PAYMENT THANK YOU");
        let mut next = bill("payment-2", "2027-01-01", "", -50_000);
        next.transfer_account_id = Some("card".into());
        next.transfer_status = Some(Cleared::Uncleared);
        next.splits.clear();
        b.transactions.push(next);
        let row = review(&b, "card", vec![bank_row("d", "2027-01-02", "PAYMENT THANK YOU", 50_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("match", Some("payment-2"), reason::SAME_TRANSFER));
    }
    #[test]
    fn an_entered_occurrence_is_suggested_by_its_schedules_confirmed_wording_unless_another_row_could_be_it() {
        let mut b = bill_budget();
        let template = bill("template", "2027-01-05", "Rent", -9_000);
        b.extra.insert("schedules".into(), json!([{"id": "rent", "nextDate": "2027-01-05", "anchorDate": "2026-11-05", "frequency": "monthly", "transaction": template}]));
        let mut november = bill("scheduled:rent:2026-11-05", "2026-11-05", "Rent", -9_000);
        november.extra.insert("scheduleId".into(), json!("rent"));
        november.extra.insert("importedPayee".into(), json!("ACME PROPERTIES REF 1101"));
        november.extra.insert("bankImportMatches".into(), json!({"cash": "bank:earlier"}));
        november.status = Cleared::Cleared;
        let mut december = bill("scheduled:rent:2026-12-05", "2026-12-05", "Rent", -9_000);
        december.extra.insert("scheduleId".into(), json!("rent"));
        b.transactions.retain(|t| t.id != "electricity");
        b.transactions.extend([november, december]);
        validate(&b).unwrap();
        let row = review(&b, "cash", vec![bank_row("a", "2026-12-08", "ACME PROPERTIES REF 1208", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("match", Some("scheduled:rent:2026-12-05"), reason::SCHEDULED));
        // Another row that could be the same occurrence: both wait.
        let rows = review(&b, "cash", vec![bank_row("a", "2026-12-08", "ACME PROPERTIES REF 1208", -9_000), bank_row("b", "2026-12-06", "CORNER MARKET", -9_000)]).unwrap();
        assert_eq!(suggested(&rows[0]), ("review", None, reason::SHARED));
        // Without the schedule saved, an occurrence's mark is no evidence.
        b.extra.remove("schedules");
        let row = review(&b, "cash", vec![bank_row("a", "2026-12-08", "ACME PROPERTIES REF 1208", -9_000)]).unwrap().remove(0);
        assert_eq!(suggested(&row), ("review", None, reason::NO_EVIDENCE));
    }
    #[test]
    fn a_leg_with_a_saved_identity_keeps_its_choice_when_the_lines_are_reordered() {
        let mut b = split_budget(true);
        for (j, leg) in ["lg-first", "lg-second"].into_iter().enumerate() {
            b.transactions[0].splits[j].extra.insert(crate::split_identity::LEG.into(), json!(leg));
        }
        let row = review(&b, "savings", vec![incoming("first", 1000)]).unwrap().remove(0);
        let first = row.candidate_details.iter().find(|d| d.leg_id.as_deref() == Some("lg-first")).unwrap().clone();
        assert_eq!(first.split_index, 0);
        // Reordered on another device: a fresh review knows the leg by the same ID, now second.
        b.transactions[0].splits.swap(0, 1);
        let fresh = review(&b, "savings", vec![incoming("first", 1000)]).unwrap().remove(0);
        let moved = fresh.candidate_details.iter().find(|d| d.leg_id.as_deref() == Some("lg-first")).unwrap();
        assert_eq!((moved.id.as_str(), moved.split_index), (first.id.as_str(), 1));
        // The choice made before applies to that leg, wherever it is now.
        let b = apply(b, "savings", vec![Choice { row, action: "match".into(), match_id: Some(first.id) }]).unwrap();
        let legs = &b.transactions[0].splits;
        assert_eq!(ledger::status(&legs[1]), Cleared::Cleared);
        assert_eq!(ledger::status(&legs[0]), Cleared::Uncleared);
    }
}
