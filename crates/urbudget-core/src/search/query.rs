//! A transaction query: what a register's search field, its chips and a saved view hold, and what
//! global search's **See all** passes on (plan section 5, "One query from input to destination").
//!
//! [`Query`] is the wire form: the text as typed, the chosen terms and the date rule. Its JSON is
//! the shared contract (saved views schema 2 keep it as `query`; see
//! `docs/plans/2026-12-17-search-review/reports/matcher.md`). [`ResolvedQuery`] is that query
//! interpreted once for a budget, an account and a day: typed field prefixes turned into terms,
//! words folded, amounts read in the budget's format and the dates worked out. The matcher
//! (`search::matcher`) takes only a `ResolvedQuery`.
use super::normalize::{fold, NumberFormat};
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};

/// Text, chips and dates, as the register and saved views keep them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    /// The search field as typed: every word in any order, "quoted text" as one phrase, and the
    /// optional field prefixes (`payee:`, `category:`, `is:`…). Unknown prefixes stay text.
    #[serde(default)]
    pub text: String,
    /// The chips. Chips on one field widen (Payee A or Payee B); different fields, text and
    /// amount bounds narrow.
    #[serde(default)]
    pub terms: Vec<Term>,
    /// The dates: a preset worked out again on each day, or fixed days. None for all dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<Dates>,
}

/// One chip. The field names and shapes are the desktop register's (`search.ts` `Term`), with
/// this release's additions: `exact` payees, strict amount bounds, split amounts and `kind`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", rename_all = "camelCase", deny_unknown_fields)]
pub enum Term {
    /// Text that must match somewhere, read as the search field is (words, phrases, prefixes).
    Text { value: String },
    /// A payee. `exact`: the stored spelling, as the payee report keys it (a split's own payee,
    /// else the receipt's); otherwise its folded text contains `value` (receipt or split payee).
    Payee {
        value: String,
        #[serde(default, skip_serializing_if = "is_false")]
        exact: bool,
    },
    /// Memo text: the receipt's, a split's, or a receiving leg's own.
    Memo { value: String },
    /// A category by id (`__rta` is Unassigned), with an optional choice of its lines; without an
    /// id, a category or subcategory whose name contains `value`. `value` and `detail` otherwise
    /// only name the chip.
    Category {
        #[serde(default)]
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subcategory: Option<SubcategorySelector>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// An account by id (its own, a transfer's other side, or a leg's), or by name without an id.
    Account {
        #[serde(default)]
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    /// An amount bound, by magnitude in hundredths on the register's side. `>` and `<` exclude the
    /// bound; `=`, `>=` and `<=` include it. Two bounds intersect (Between).
    Amount {
        op: AmountOp,
        value: i64,
        #[serde(default, skip_serializing_if = "AmountScope::is_receipt")]
        scope: AmountScope,
    },
    /// A flag color, `any` or `none`, on the register's side (a receiving leg's own).
    Flag { value: String },
    /// Clearing on the register's side (a receiving leg's own).
    Status { value: StatusValue },
    /// Waiting for approval.
    Approval { value: Needed },
    /// Spending that needs a category, dated today or earlier (`ledger::needs_category`).
    Categorization { value: Needed },
    /// Split receipts, transfer lines, or money in or out (on the receipt or on a split line).
    Kind {
        value: Kind,
        #[serde(default, skip_serializing_if = "AmountScope::is_receipt")]
        scope: AmountScope,
    },
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Which of a category's lines: plain (no subcategory) or one child. Left out for all of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase", deny_unknown_fields)]
pub enum SubcategorySelector {
    None,
    Id { id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AmountOp {
    #[serde(rename = "=")]
    Eq,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = ">=")]
    Gte,
    #[serde(rename = "<=")]
    Lte,
}
impl AmountOp {
    pub fn holds(self, amount: i64, bound: i64) -> bool {
        match self {
            AmountOp::Eq => amount == bound,
            AmountOp::Gt => amount > bound,
            AmountOp::Lt => amount < bound,
            AmountOp::Gte => amount >= bound,
            AmountOp::Lte => amount <= bound,
        }
    }
}

/// Whose amount a bound or a direction reads: the whole receipt on the register's side, or one
/// split line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AmountScope {
    #[default]
    Receipt,
    Split,
}
impl AmountScope {
    fn is_receipt(&self) -> bool {
        *self == AmountScope::Receipt
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusValue {
    Uncleared,
    Cleared,
    Reconciled,
    /// Anything not reconciled yet.
    Unreconciled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Needed {
    Needed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Split,
    Transfer,
    Inflow,
    Outflow,
}

/// A date rule, as the desktop's range presets name them: worked out against the local day when
/// the query is resolved, so "last month" moves on; `custom` keeps its days (either end open).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dates {
    pub preset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}
pub const PRESETS: &[&str] = &["thisMonth", "lastMonth", "last3", "last6", "last12", "ytd", "lastYear", "all", "custom"];

impl Dates {
    /// The inclusive days the rule covers on `today` ("YYYY-MM-DD"), each end open when None.
    /// Rolling months include this one and year to date runs to this month's end, as the
    /// registers have them (desktop `rangeFor`, iOS and Android `SavedViews.range`).
    pub fn bounds(&self, today: &str) -> Result<(Option<String>, Option<String>), String> {
        if !crate::domain::valid_date(today) { return Err(format!("Invalid day {today}.")); }
        let day = NaiveDate::parse_from_str(today, "%Y-%m-%d").map_err(|_| format!("Invalid day {today}."))?;
        let first = |back: u32| day.with_day(1).unwrap().checked_sub_months(Months::new(back)).unwrap();
        let last = |back: u32| first(back).checked_add_months(Months::new(1)).unwrap().pred_opt().unwrap();
        let text = |d: NaiveDate| Some(d.format("%Y-%m-%d").to_string());
        Ok(match self.preset.as_str() {
            "thisMonth" => (text(first(0)), text(last(0))),
            "lastMonth" => (text(first(1)), text(last(1))),
            "last3" => (text(first(2)), text(last(0))),
            "last6" => (text(first(5)), text(last(0))),
            "last12" => (text(first(11)), text(last(0))),
            "ytd" => (text(NaiveDate::from_ymd_opt(day.year(), 1, 1).unwrap()), text(last(0))),
            "lastYear" => (
                text(NaiveDate::from_ymd_opt(day.year() - 1, 1, 1).unwrap()),
                text(NaiveDate::from_ymd_opt(day.year() - 1, 12, 31).unwrap()),
            ),
            "all" => (None, None),
            "custom" => (day_of(self.from.as_deref(), false)?, day_of(self.to.as_deref(), true)?),
            other => return Err(format!("Unknown date preset {other}.")),
        })
    }
}
/// A date preset and what it covers on a day, as every app's pickers list them (`presets`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetRange {
    pub preset: &'static str,
    /// Inclusive days, each None when that end is open (all dates; custom, which has none of its own).
    pub from: Option<String>,
    pub to: Option<String>,
    /// The months of those days, for the reports.
    pub from_month: Option<String>,
    pub to_month: Option<String>,
}

/// Every preset in `PRESETS` order, with the days it covers on `today` (`Dates::bounds`).
pub fn presets(today: &str) -> Result<Vec<PresetRange>, String> {
    PRESETS
        .iter()
        .map(|&preset| {
            let (from, to) = if preset == "custom" {
                (None, None)
            } else {
                Dates { preset: preset.into(), from: None, to: None }.bounds(today)?
            };
            let month = |day: &Option<String>| day.as_ref().map(|d| d[..7].to_owned());
            Ok(PresetRange { preset, from_month: month(&from), to_month: month(&to), from, to })
        })
        .collect()
}

/// A custom end as an inclusive day: a month ("2026-11") is its first or last day.
fn day_of(value: Option<&str>, end: bool) -> Result<Option<String>, String> {
    let Some(value) = value.filter(|v| !v.is_empty()) else { return Ok(None) };
    if value.len() == 7 {
        if !crate::domain::valid_month(value) { return Err(format!("Invalid month {value}.")); }
        let first = NaiveDate::parse_from_str(&format!("{value}-01"), "%Y-%m-%d").map_err(|_| format!("Invalid month {value}."))?;
        let day = if end { first.checked_add_months(Months::new(1)).unwrap().pred_opt().unwrap() } else { first };
        return Ok(Some(day.format("%Y-%m-%d").to_string()));
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| format!("Invalid day {value}."))?;
    Ok(Some(value.to_owned()))
}

/// Free text a word or phrase must match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Literal {
    /// Folded (`normalize::fold`).
    pub text: String,
    /// A quoted phrase: matched whole, spaces and punctuation included.
    #[serde(default, skip_serializing_if = "is_false")]
    pub phrase: bool,
    /// The word read as an amount in the budget's format, by magnitude: it also matches a
    /// receipt or a split of exactly that amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
}

/// A query interpreted for one register: the account whose side it reads ("" for all accounts,
/// each receipt from its own account), the inclusive days, every term (chips and typed field
/// prefixes) and the remaining free text. The matcher needs nothing else.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedQuery {
    pub account: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The day "needs a category" counts through, and relative dates were worked out on.
    pub today: String,
    pub terms: Vec<Term>,
    pub literals: Vec<Literal>,
}

impl ResolvedQuery {
    /// Interprets `query` for the register of `account` ("" for all) on `today`, reading typed
    /// amounts in `format`.
    pub fn resolve(query: &Query, account: &str, today: &str, format: &NumberFormat) -> Result<Self, String> {
        let (from, to) = match &query.dates {
            Some(d) => d.bounds(today)?,
            None => (None, None),
        };
        let mut out = ResolvedQuery { account: account.to_owned(), from, to, today: today.to_owned(), ..Default::default() };
        for term in &query.terms {
            match term {
                Term::Text { value } => out.read_text(value, format),
                other => out.terms.push(other.clone()),
            }
        }
        out.read_text(&query.text, format);
        Ok(out)
    }

    /// Whether nothing narrows the register: every receipt on its side matches.
    pub fn is_unrestricted(&self) -> bool {
        self.terms.is_empty() && self.literals.is_empty() && self.from.is_none() && self.to.is_none()
    }

    /// Reads typed text into words, phrases and terms.
    fn read_text(&mut self, text: &str, format: &NumberFormat) {
        for token in tokens(text) {
            match token {
                Token::Phrase(phrase) => {
                    let text = fold(&phrase);
                    if !text.trim().is_empty() {
                        self.literals.push(Literal { text, phrase: true, amount: None });
                    }
                }
                Token::Word(word) => {
                    if let Some(term) = prefixed(&word, format) {
                        if let Some(term) = term {
                            self.terms.push(term);
                        }
                        continue;
                    }
                    if let Some(term) = comparison(&word, format) {
                        self.terms.push(term);
                        continue;
                    }
                    let amount = format.parse(&word).map(i64::abs);
                    self.literals.push(Literal { text: fold(&word), phrase: false, amount });
                }
            }
        }
    }
}

/// One word as typed, where it sits in the text, and whether it is free text: not a field
/// (`account:Savings`), a bound (`>20`), an amount or a quoted phrase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedWord {
    pub range: std::ops::Range<usize>,
    pub free: bool,
}

/// The typed text's words, in order, as the register reads them. Only free words may be
/// corrected or offered as a chip; the rest stays exactly as typed.
pub fn typed_words(text: &str, format: &NumberFormat) -> Vec<TypedWord> {
    spans(text)
        .into_iter()
        .map(|(token, range)| {
            let free = match token {
                Token::Word(word) => prefixed(&word, format).is_none() && comparison(&word, format).is_none() && format.parse(&word).is_none(),
                Token::Phrase(_) => false,
            };
            TypedWord { range, free }
        })
        .collect()
}

enum Token {
    Word(String),
    Phrase(String),
}
fn tokens(text: &str) -> Vec<Token> {
    spans(text).into_iter().map(|(token, _)| token).collect()
}
/// Words between white space, with where each sits in `text`; "double", “curly” or «angle»
/// quotes keep a phrase whole, and a field prefix can take one (`payee:"Bus, Rail"`). An unclosed
/// quote runs to the end.
fn spans(text: &str) -> Vec<(Token, std::ops::Range<usize>)> {
    let mut out = vec![];
    let mut chars = text.char_indices().peekable();
    let mut word = String::new();
    let mut start = 0;
    let closing = |open: char| match open {
        '“' => '”',
        '«' => '»',
        '「' => '」',
        _ => '"',
    };
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() {
            if !word.is_empty() {
                out.push((Token::Word(std::mem::take(&mut word)), start..i));
            }
        } else if matches!(c, '"' | '“' | '«' | '「' | '”') {
            let close = closing(c);
            let mut phrase = String::new();
            let mut end = text.len();
            for (j, d) in chars.by_ref() {
                if d == close || (close == '"' && d == '”') {
                    end = j + d.len_utf8();
                    break;
                }
                phrase.push(d);
            }
            if word.ends_with(':') {
                // A field with a quoted value: `payee:"Maple Market"`.
                word.push('"');
                word.push_str(&phrase);
                out.push((Token::Word(std::mem::take(&mut word)), start..end));
            } else {
                if !word.is_empty() {
                    out.push((Token::Word(std::mem::take(&mut word)), start..i));
                }
                out.push((Token::Phrase(phrase), i..end));
            }
        } else {
            if word.is_empty() {
                start = i;
            }
            word.push(c);
        }
    }
    if !word.is_empty() {
        out.push((Token::Word(word), start..text.len()));
    }
    out
}

/// The register's field prefixes (desktop `search.ts`): `payee:`, `category:` (`cat:`), `account:`
/// (`acct:`), `memo:`, `amount:` (`amt:`) and `is:` (`flag:`, `status:`). Some(None) for a
/// recognized prefix with nothing after it yet; None when the word is no field (it stays text).
fn prefixed(word: &str, format: &NumberFormat) -> Option<Option<Term>> {
    let (name, value) = word.split_once(':')?;
    let field = match name.to_lowercase().as_str() {
        "payee" => "payee",
        "category" | "cat" => "category",
        "account" | "acct" => "account",
        "memo" => "memo",
        "amount" | "amt" => "amount",
        "is" | "flag" | "status" => "is",
        _ => return None,
    };
    let value = value.strip_prefix('"').unwrap_or(value);
    if value.trim().is_empty() {
        return Some(None);
    }
    let value = value.to_owned();
    Some(Some(match field {
        "payee" => Term::Payee { value, exact: false },
        "category" => Term::Category { value, id: None, subcategory: None, detail: None },
        "account" => Term::Account { value, id: None },
        "memo" => Term::Memo { value },
        "amount" => match comparison(&value, format).or_else(|| {
            format.parse(&value).map(|v| Term::Amount { op: AmountOp::Eq, value: v.abs(), scope: AmountScope::Receipt })
        }) {
            Some(term) => term,
            None => return None,
        },
        _ => return state(&value).map(Some),
    }))
}

/// What `is:` reads: a clearing state, approval, needs a category, a flag, or a kind.
fn state(value: &str) -> Option<Term> {
    let v = fold(value);
    let flag = |value: &str| Term::Flag { value: value.into() };
    Some(match v.as_str() {
        "uncleared" => Term::Status { value: StatusValue::Uncleared },
        "cleared" => Term::Status { value: StatusValue::Cleared },
        "reconciled" => Term::Status { value: StatusValue::Reconciled },
        "unreconciled" | "notreconciled" => Term::Status { value: StatusValue::Unreconciled },
        "unapproved" | "approval" | "needsapproval" => Term::Approval { value: Needed::Needed },
        "uncategorized" | "needscategory" | "needsacategory" => Term::Categorization { value: Needed::Needed },
        "flagged" => flag("any"),
        "unflagged" => flag("none"),
        "red" | "orange" | "yellow" | "green" | "blue" | "purple" => flag(&v),
        "split" => Term::Kind { value: Kind::Split, scope: AmountScope::Receipt },
        "transfer" => Term::Kind { value: Kind::Transfer, scope: AmountScope::Receipt },
        "inflow" => Term::Kind { value: Kind::Inflow, scope: AmountScope::Receipt },
        "outflow" => Term::Kind { value: Kind::Outflow, scope: AmountScope::Receipt },
        _ => return None,
    })
}

/// `>72.40`, `<=50`, `≥10`, `=12.5`: a receipt amount bound. `>` and `<` are strict.
fn comparison(word: &str, format: &NumberFormat) -> Option<Term> {
    let (op, rest) = [(">=", AmountOp::Gte), ("<=", AmountOp::Lte), ("≥", AmountOp::Gte), ("≤", AmountOp::Lte),
        (">", AmountOp::Gt), ("<", AmountOp::Lt), ("=", AmountOp::Eq)]
        .into_iter()
        .find_map(|(sign, op)| word.strip_prefix(sign).map(|rest| (op, rest)))?;
    let value = format.parse(rest)?;
    Some(Term::Amount { op, value: value.abs(), scope: AmountScope::Receipt })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(text: &str) -> ResolvedQuery {
        ResolvedQuery::resolve(&Query { text: text.into(), ..Default::default() }, "", "2026-12-17", &NumberFormat::default()).unwrap()
    }

    #[test]
    fn words_phrases_and_prefixes() {
        let q = resolved("Market maple \"Bus, Rail\" payee:\"Maple Market\" is:cleared foo:bar >72.40 ≤ 5");
        let texts: Vec<_> = q.literals.iter().map(|l| (l.text.as_str(), l.phrase)).collect();
        assert_eq!(texts, vec![("market", false), ("maple", false), ("bus, rail", true), ("foo:bar", false), ("≤", false), ("5", false)]);
        assert_eq!(q.terms, vec![
            Term::Payee { value: "Maple Market".into(), exact: false },
            Term::Status { value: StatusValue::Cleared },
            Term::Amount { op: AmountOp::Gt, value: 7240, scope: AmountScope::Receipt },
        ]);
        // An unknown is: stays text; an empty prefix waits for its value.
        let q = resolved("is:sparkly payee:");
        assert_eq!(q.literals.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["is:sparkly"]);
        assert!(q.terms.is_empty());
        assert_eq!(resolved("٧٢٫٤٠").literals[0].amount, Some(7240));
    }

    #[test]
    fn presets_work_out_against_the_day() {
        let d = |preset: &str| Dates { preset: preset.into(), from: None, to: None }.bounds("2026-12-17").unwrap();
        let some = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()));
        assert_eq!(d("lastMonth"), some("2026-11-01", "2026-11-30"));
        assert_eq!(d("thisMonth"), some("2026-12-01", "2026-12-31"));
        assert_eq!(d("last3"), some("2026-10-01", "2026-12-31"));
        assert_eq!(d("ytd"), some("2026-01-01", "2026-12-31"));
        assert_eq!(d("lastYear"), some("2025-01-01", "2025-12-31"));
        assert_eq!(d("all"), (None, None));
        let custom = Dates { preset: "custom".into(), from: Some("2026-11".into()), to: Some("2026-11".into()) };
        assert_eq!(custom.bounds("2026-12-17").unwrap(), some("2026-11-01", "2026-11-30"));
        assert!(Dates { preset: "fortnight".into(), from: None, to: None }.bounds("2026-12-17").is_err());
        // March's "last month" from the 31st is February, whole.
        assert_eq!(Dates { preset: "lastMonth".into(), from: None, to: None }.bounds("2026-03-31").unwrap(), some("2026-02-01", "2026-02-28"));
    }

    #[test]
    fn every_preset_is_listed_with_its_days_and_months() {
        let all = presets("2026-12-21").unwrap();
        assert_eq!(all.iter().map(|p| p.preset).collect::<Vec<_>>(), PRESETS);
        let last6 = &all[3];
        assert_eq!((last6.from.as_deref(), last6.to.as_deref()), (Some("2026-07-01"), Some("2026-12-31")));
        assert_eq!((last6.from_month.as_deref(), last6.to_month.as_deref()), (Some("2026-07"), Some("2026-12")));
        for open in &all[7..] {
            assert_eq!((&open.from, &open.to, &open.from_month, &open.to_month), (&None, &None, &None, &None));
        }
        let wire = serde_json::to_value(&all[1]).unwrap();
        assert_eq!(wire, serde_json::json!({"preset": "lastMonth", "from": "2026-11-01", "to": "2026-11-30", "fromMonth": "2026-11", "toMonth": "2026-11"}));
        assert!(presets("2026-13-01").is_err());
    }

    #[test]
    fn the_wire_form_round_trips_and_refuses_what_it_does_not_know() {
        let text = r#"{"text":"soap","terms":[{"field":"category","value":"Groceries","id":"food","subcategory":{"mode":"id","id":"sc-1"},"detail":"Fruit"},{"field":"payee","value":"Maple Market","exact":true},{"field":"amount","op":">","value":7240,"scope":"split"},{"field":"kind","value":"inflow"},{"field":"categorization","value":"needed"}],"dates":{"preset":"custom","from":"2026-11-01"}}"#;
        let q: Query = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&q).unwrap(), text);
        assert!(serde_json::from_str::<Query>(r#"{"terms":[{"field":"payee","value":"x","fuzzy":true}]}"#).is_err());
        assert!(serde_json::from_str::<Query>(r#"{"terms":[{"field":"mood","value":"x"}]}"#).is_err());
        assert!(serde_json::from_str::<Query>(r#"{"terms":[{"field":"amount","op":"~","value":1}]}"#).is_err());
    }
}
