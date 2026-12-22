//! The offline phrase catalog and intent recognition (plan section 4, "Follow UrBudget's
//! localization guide"; "Only recognized phrases produce a structured answer").
//!
//! One versioned JSON file per language (`catalog/<code>.json`) holds destination aliases, the
//! question patterns of each intent with their slots, period phrases, month names, fillers and
//! cue words. It is data, not interface text: the i18n catalogs never hold it, and its own tests
//! (`every_locale_has_phrases_for_every_intent`) check each language separately. English is
//! written by engineering; the other 13 languages come from Gemini's localization pass and are
//! empty until then (status "pending"): those languages fall back to the English phrases.
use super::contract::{IntentKey, Period};
use super::{normalize, text};
use crate::calendar::{self, CalculationContext};
use crate::i18n::Language;
use chrono::{Datelike, Duration, NaiveDate};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

/// Every catalog file, by language code.
const FILES: &[(&str, &str)] = &[
    ("en", include_str!("catalog/en.json")),
    ("ar", include_str!("catalog/ar.json")),
    ("es", include_str!("catalog/es.json")),
    ("de", include_str!("catalog/de.json")),
    ("fr", include_str!("catalog/fr.json")),
    ("pt-BR", include_str!("catalog/pt-BR.json")),
    ("ja", include_str!("catalog/ja.json")),
    ("ko", include_str!("catalog/ko.json")),
    ("it", include_str!("catalog/it.json")),
    ("tr", include_str!("catalog/tr.json")),
    ("pl", include_str!("catalog/pl.json")),
    ("ru", include_str!("catalog/ru.json")),
    ("zh-Hant", include_str!("catalog/zh-Hant.json")),
    ("zh-Hans", include_str!("catalog/zh-Hans.json")),
];

/// The catalog file as written.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Raw {
    pub version: u32,
    pub language: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub destinations: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub intents: BTreeMap<String, IntentPhrases>,
    #[serde(default)]
    pub periods: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub period_prefixes: Vec<String>,
    #[serde(default)]
    pub months: Vec<String>,
    #[serde(default)]
    pub months_short: Vec<String>,
    #[serde(default)]
    pub month_templates: Vec<String>,
    #[serde(default)]
    pub fillers: Vec<String>,
    #[serde(default)]
    pub slots: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub cues: Cues,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Cues {
    #[serde(default)]
    pub learn: Vec<String>,
    #[serde(default)]
    pub open: Vec<String>,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct IntentPhrases {
    pub patterns: Vec<String>,
    #[serde(default)]
    pub examples: Examples,
}
/// Test phrases: a positive one must be recognized as the intent (and answer, or ask the one
/// choice the intent asks for); an ambiguous one must never give a single answer.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Examples {
    #[serde(default)]
    pub positive: Vec<String>,
    #[serde(default)]
    pub ambiguous: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Unit {
    Lit(String),
    Subject,
    Period,
    Any,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum MonthUnit {
    Lit(String),
    Month,
    MonthNumber,
    Year,
}

/// A language's catalog, folded and ready to match.
#[derive(Debug)]
pub struct Catalog {
    pub version: u32,
    pub language: Language,
    pub complete: bool,
    /// English aliases as written (the registry export reads them).
    pub destinations: BTreeMap<String, Vec<String>>,
    /// Folded aliases: (destination key, folded alias).
    pub aliases: Vec<(String, String)>,
    patterns: Vec<(IntentKey, Vec<Unit>)>,
    periods: Vec<(String, Vec<String>)>,
    prefixes: Vec<Vec<String>>,
    months: Vec<Vec<String>>,
    months_short: Vec<Vec<String>>,
    month_templates: Vec<Vec<MonthUnit>>,
    pub fillers: HashSet<String>,
    pub slots: BTreeMap<String, Vec<Vec<String>>>,
    pub learn_cues: Vec<Vec<String>>,
    pub open_cues: Vec<Vec<String>>,
    pub raw: Raw,
}

fn units_of(phrase: &str) -> Vec<String> {
    text::units(&normalize::discovery(phrase))
}

fn compile(raw: Raw) -> Catalog {
    let language = Language::from_code(&raw.language);
    let mut patterns = vec![];
    for (name, phrases) in &raw.intents {
        let Ok(intent) = serde_json::from_value::<IntentKey>(serde_json::Value::String(name.clone())) else { continue };
        for p in &phrases.patterns {
            let mut units = vec![];
            for piece in split_slots(p) {
                match piece.as_str() {
                    "{subject}" => units.push(Unit::Subject),
                    "{period}" => units.push(Unit::Period),
                    "{any}" => units.push(Unit::Any),
                    text => units.extend(units_of(text).into_iter().map(Unit::Lit)),
                }
            }
            patterns.push((intent, units));
        }
    }
    let month_templates = raw
        .month_templates
        .iter()
        .map(|t| {
            split_slots(t)
                .into_iter()
                .flat_map(|piece| match piece.as_str() {
                    "{month}" => vec![MonthUnit::Month],
                    "{monthNumber}" => vec![MonthUnit::MonthNumber],
                    "{year}" => vec![MonthUnit::Year],
                    text => units_of(text).into_iter().map(MonthUnit::Lit).collect(),
                })
                .collect()
        })
        .collect();
    let many = |list: &[String]| list.iter().map(|p| units_of(p)).filter(|u| !u.is_empty()).collect::<Vec<_>>();
    Catalog {
        version: raw.version,
        language,
        complete: raw.status == "complete",
        destinations: raw.destinations.clone(),
        aliases: raw.destinations.iter().flat_map(|(k, list)| list.iter().map(move |a| (k.clone(), normalize::discovery(a)))).collect(),
        patterns,
        periods: raw.periods.iter().flat_map(|(rule, list)| list.iter().map(move |p| (rule.clone(), units_of(p)))).collect(),
        prefixes: many(&raw.period_prefixes),
        months: many(&raw.months),
        months_short: many(&raw.months_short),
        month_templates,
        fillers: raw.fillers.iter().map(|f| normalize::discovery(f)).collect(),
        slots: raw.slots.iter().map(|(k, v)| (k.clone(), many(v))).collect(),
        learn_cues: many(&raw.cues.learn),
        open_cues: many(&raw.cues.open),
        raw,
    }
}

/// "how much on {subject} {period}" → ["how much on ", "{subject}", " ", "{period}"].
fn split_slots(pattern: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = pattern;
    while let Some(start) = rest.find('{') {
        if start > 0 {
            out.push(rest[..start].to_owned());
        }
        let Some(end) = rest[start..].find('}') else { break };
        out.push(rest[start..start + end + 1].to_owned());
        rest = &rest[start + end + 1..];
    }
    if !rest.is_empty() {
        out.push(rest.to_owned());
    }
    out
}

/// The catalog of `language`, compiled once.
pub fn catalog(language: Language) -> &'static Catalog {
    static CATALOGS: OnceLock<Vec<Catalog>> = OnceLock::new();
    let all = CATALOGS.get_or_init(|| {
        FILES
            .iter()
            .map(|(code, json)| {
                let raw: Raw = serde_json::from_str(json).unwrap_or_else(|e| panic!("catalog/{code}.json: {e}"));
                compile(raw)
            })
            .collect()
    });
    all.iter().find(|c| c.language == language).unwrap_or(&all[0])
}

/// The catalogs a request in `language` reads: its own, then English (people often type English
/// terms whatever the app's language, and a pending language has no phrases of its own yet).
pub fn catalogs(language: Language) -> Vec<&'static Catalog> {
    let own = catalog(language);
    if own.language == Language::English {
        vec![own]
    } else {
        vec![own, catalog(Language::English)]
    }
}

/// A recognized question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recognized {
    pub intent: IntentKey,
    /// The subject's folded units, fillers removed.
    pub subject: Option<Vec<String>>,
    pub period: Option<Period>,
    /// The words of the period as typed (folded), for the chip label.
    pub period_phrase: Option<String>,
    /// How many literal units the pattern matched: more is more specific.
    pub specificity: usize,
    pub catalog_version: u32,
}

#[derive(Default, Clone)]
struct Captures {
    subject: Option<(usize, usize)>,
    period: Option<(Period, usize, usize)>,
}

/// The most specific pattern of any catalog that the whole query matches.
pub fn recognize(query: &[String], context: &CalculationContext, language: Language) -> Option<Recognized> {
    let mut best: Option<Recognized> = None;
    for c in catalogs(language) {
        for (intent, pattern) in &c.patterns {
            let mut caps = Captures::default();
            if !matches(pattern, query, 0, c, context, &mut caps) {
                continue;
            }
            let subject = match caps.subject {
                Some((from, to)) => {
                    let words = strip_fillers(&query[from..to], c);
                    if words.is_empty() {
                        continue;
                    }
                    Some(words)
                }
                None => None,
            };
            let specificity = pattern.iter().filter(|u| matches!(u, Unit::Lit(_))).count();
            let found = Recognized {
                intent: *intent,
                subject,
                period_phrase: caps.period.as_ref().map(|(_, from, to)| text::join(&query[*from..*to])),
                period: caps.period.map(|(p, _, _)| p),
                specificity,
                catalog_version: c.version,
            };
            if best.as_ref().is_none_or(|b| found.specificity > b.specificity) {
                best = Some(found);
            }
        }
        if best.is_some() {
            break;
        }
    }
    best
}

fn matches(pattern: &[Unit], q: &[String], at: usize, c: &Catalog, ctx: &CalculationContext, caps: &mut Captures) -> bool {
    let Some(unit) = pattern.first() else { return at == q.len() };
    let rest = &pattern[1..];
    match unit {
        Unit::Lit(l) => q.get(at) == Some(l) && matches(rest, q, at + 1, c, ctx, caps),
        Unit::Any | Unit::Subject => {
            for end in at + 1..=q.len() {
                let mut tried = caps.clone();
                if *unit == Unit::Subject {
                    tried.subject = Some((at, end));
                }
                if matches(rest, q, end, c, ctx, &mut tried) {
                    *caps = tried;
                    return true;
                }
            }
            false
        }
        Unit::Period => {
            for end in at + 1..=q.len() {
                let Some(period) = parse_period(&q[at..end], c, ctx) else { continue };
                let mut tried = caps.clone();
                tried.period = Some((period, at, end));
                if matches(rest, q, end, c, ctx, &mut tried) {
                    *caps = tried;
                    return true;
                }
            }
            false
        }
    }
}

/// Removes filler words from both ends of a slot ("my mortgage" → "mortgage").
pub fn strip_fillers(words: &[String], c: &Catalog) -> Vec<String> {
    let english = catalog(Language::English);
    let filler = |w: &String| c.fillers.contains(w) || english.fillers.contains(w);
    let start = words.iter().position(|w| !filler(w)).unwrap_or(words.len());
    let end = words.iter().rposition(|w| !filler(w)).map_or(start, |e| e + 1);
    words[start..end.max(start)].to_vec()
}

/// A period phrase anywhere in `query`, for the chip offered beside the literal results
/// ("Maple last month" offers November). Returns the period and the query without its words.
pub fn find_period(query: &[String], context: &CalculationContext, language: Language) -> Option<(Period, String, Vec<String>)> {
    for c in catalogs(language) {
        for from in 0..query.len() {
            for to in (from + 1..=query.len()).rev() {
                if let Some(p) = parse_period(&query[from..to], c, context) {
                    let mut rest = query[..from].to_vec();
                    rest.extend_from_slice(&query[to..]);
                    return Some((p, text::join(&query[from..to]), rest));
                }
            }
        }
    }
    None
}

/// A period phrase: a catalog phrase, or a month with or without its year, optionally after a
/// prefix word ("in December 2026").
pub fn parse_period(words: &[String], c: &Catalog, ctx: &CalculationContext) -> Option<Period> {
    if words.is_empty() {
        return None;
    }
    if let Some(p) = period_words(words, c, ctx) {
        return Some(p);
    }
    for prefix in &c.prefixes {
        if words.len() > prefix.len() && words.starts_with(prefix) {
            if let Some(p) = period_words(&words[prefix.len()..], c, ctx) {
                return Some(p);
            }
        }
    }
    None
}

fn period_words(words: &[String], c: &Catalog, ctx: &CalculationContext) -> Option<Period> {
    for (rule, phrase) in &c.periods {
        if phrase.as_slice() == words {
            return period_for(rule, ctx);
        }
    }
    for template in &c.month_templates {
        if let Some((month, year)) = month_template(template, words, c) {
            return month_period(month, year, ctx);
        }
    }
    None
}

fn month_template(template: &[MonthUnit], words: &[String], c: &Catalog) -> Option<(u32, Option<i32>)> {
    let mut at = 0;
    let (mut month, mut year) = (None, None);
    for unit in template {
        match unit {
            MonthUnit::Lit(l) => {
                if words.get(at) != Some(l) {
                    return None;
                }
                at += 1;
            }
            MonthUnit::Year => {
                let y: i32 = words.get(at)?.parse().ok().filter(|y| (1900..=2200).contains(y))?;
                year = Some(y);
                at += 1;
            }
            MonthUnit::MonthNumber => {
                let m: u32 = words.get(at)?.parse().ok().filter(|m| (1..=12).contains(m))?;
                month = Some(m);
                at += 1;
            }
            MonthUnit::Month => {
                let (m, len) = c
                    .months
                    .iter()
                    .chain(c.months_short.iter())
                    .enumerate()
                    .find(|(_, name)| words[at..].starts_with(name))
                    .map(|(i, name)| ((i % 12) as u32 + 1, name.len()))?;
                month = Some(m);
                at += len;
            }
        }
    }
    (at == words.len()).then_some((month?, year))
}

fn day(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}
fn whole_months(first: NaiveDate, last_month_first: NaiveDate, rule: &str) -> Period {
    Period { from: day(first), to: day(calendar::month_end(last_month_first)), rule: rule.into(), whole_months: true }
}
fn days(from: NaiveDate, to: NaiveDate, rule: &str) -> Period {
    Period { from: day(from), to: day(to), rule: rule.into(), whole_months: false }
}

/// A month by number, in `year` or else the latest such month up to the as-of month.
fn month_period(month: u32, year: Option<i32>, ctx: &CalculationContext) -> Option<Period> {
    let today = anchor(ctx)?;
    let year = year.unwrap_or(if month <= today.month() { today.year() } else { today.year() - 1 });
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    Some(whole_months(first, first, "month"))
}

/// The as-of day, or the first of the as-of month in a month-only context.
fn anchor(ctx: &CalculationContext) -> Option<NaiveDate> {
    if ctx.has_day() {
        ctx.today().ok()
    } else {
        calendar::parse_month(&ctx.as_of_month).ok()
    }
}

/// A period rule resolved against the context's local day. `viewedMonth` is the month on screen.
pub fn period_for(rule: &str, ctx: &CalculationContext) -> Option<Period> {
    let today = anchor(ctx)?;
    let first = today.with_day(1)?;
    let previous = (first - Duration::days(1)).with_day(1)?;
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    Some(match rule {
        "today" => days(today, today, rule),
        "yesterday" => days(today - Duration::days(1), today - Duration::days(1), rule),
        "thisWeek" => days(monday, monday + Duration::days(6), rule),
        "lastWeek" => days(monday - Duration::days(7), monday - Duration::days(1), rule),
        "thisMonth" => whole_months(first, first, rule),
        "lastMonth" => whole_months(previous, previous, rule),
        "viewedMonth" => {
            let viewed = calendar::parse_month(&ctx.view_month).ok()?;
            whole_months(viewed, viewed, rule)
        }
        // The widget window: today through today + N, both included.
        "next3Days" => days(today, today + Duration::days(3), rule),
        "next7Days" => days(today, today + Duration::days(7), rule),
        "next14Days" => days(today, today + Duration::days(14), rule),
        "last30Days" => days(today - Duration::days(29), today, rule),
        "thisYear" => whole_months(NaiveDate::from_ymd_opt(today.year(), 1, 1)?, NaiveDate::from_ymd_opt(today.year(), 12, 1)?, rule),
        "lastYear" => whole_months(NaiveDate::from_ymd_opt(today.year() - 1, 1, 1)?, NaiveDate::from_ymd_opt(today.year() - 1, 12, 1)?, rule),
        _ => return None,
    })
}

/// Whether the query starts with a cue ("how do i", "open").
pub fn starts_with_cue(query: &[String], cues: impl Fn(&Catalog) -> &Vec<Vec<String>>, language: Language) -> bool {
    catalogs(language).into_iter().any(|c| cues(c).iter().any(|cue| query.starts_with(cue)))
}

/// Whether the query is, after fillers, one of a slot's generic words ("loan", "card").
pub fn generic(words: &[String], slot: &str, language: Language) -> bool {
    catalogs(language).into_iter().any(|c| c.slots.get(slot).is_some_and(|list| list.iter().any(|w| w.as_slice() == words)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> CalculationContext {
        CalculationContext::new("2026-12", "2026-12-17").unwrap()
    }
    fn q(text: &str) -> Vec<String> {
        text::units(&normalize::discovery(text))
    }

    #[test]
    fn every_catalog_parses_and_names_known_destinations_and_intents() {
        for (code, json) in FILES {
            let raw: Raw = serde_json::from_str(json).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert_eq!(raw.version, 1, "{code}");
            assert_eq!(Language::from_code(&raw.language).code(), *code, "{code}");
            for key in raw.destinations.keys() {
                assert!(super::super::registry::get(key).is_some(), "{code}: unknown destination {key}");
            }
            for name in raw.intents.keys() {
                assert!(serde_json::from_value::<IntentKey>(serde_json::Value::String(name.clone())).is_ok(), "{code}: unknown intent {name}");
            }
            for rule in raw.periods.keys() {
                assert!(period_for(rule, &ctx()).is_some(), "{code}: unknown period rule {rule}");
            }
        }
    }

    #[test]
    fn english_recognizes_its_patterns_with_subject_and_period() {
        let r = recognize(&q("How much did I spend on groceries in December 2026?"), &ctx(), Language::English).unwrap();
        assert_eq!(r.intent, IntentKey::Spending);
        assert_eq!(r.subject.unwrap(), vec!["groceries"]);
        let p = r.period.unwrap();
        assert_eq!((p.from.as_str(), p.to.as_str(), p.whole_months), ("2026-12-01", "2026-12-31", true));

        let r = recognize(&q("How much on groceries last month?"), &ctx(), Language::English).unwrap();
        assert_eq!(r.period.unwrap().from, "2026-11-01");

        // A more specific pattern wins: "what is X worth" over "what is X".
        let r = recognize(&q("What is AAPL worth?"), &ctx(), Language::English).unwrap();
        assert_eq!((r.intent, r.subject.unwrap()), (IntentKey::Holding, vec!["aapl".to_owned()]));

        // Fillers leave the slot: "my mortgage" is "mortgage".
        let r = recognize(&q("When will I finish my mortgage?"), &ctx(), Language::English).unwrap();
        assert_eq!((r.intent, r.subject.unwrap()), (IntentKey::LoanPayoff, vec!["mortgage".to_owned()]));

        // The widget's window: 17 December includes the 24th and not the 25th.
        let r = recognize(&q("due next 7 days"), &ctx(), Language::English).unwrap();
        let p = r.period.unwrap();
        assert_eq!((r.intent, p.from.as_str(), p.to.as_str()), (IntentKey::BillsDue, "2026-12-17", "2026-12-24"));

        // A month without its year is the latest one up to today.
        let r = recognize(&q("how much did i spend in march"), &ctx(), Language::English).unwrap();
        assert_eq!(r.period.unwrap().from, "2026-03-01");

        // Unrecognized words produce nothing.
        assert!(recognize(&q("Maple"), &ctx(), Language::English).is_none());
        assert!(recognize(&q("groceries"), &ctx(), Language::English).is_none());
    }

    #[test]
    fn a_period_inside_literal_text_is_found_for_a_chip() {
        let (p, phrase, rest) = find_period(&q("Maple last month"), &ctx(), Language::English).unwrap();
        assert_eq!((p.from.as_str(), p.to.as_str(), phrase.as_str()), ("2026-11-01", "2026-11-30", "last month"));
        assert_eq!(rest, vec!["maple"]);
        assert!(find_period(&q("03/04"), &ctx(), Language::English).is_none());
    }

    #[test]
    fn a_pending_language_falls_back_to_english_phrases() {
        let r = recognize(&q("What needs attention?"), &ctx(), Language::Arabic).unwrap();
        assert_eq!(r.intent, IntentKey::Attention);
    }

    /// Gemini supplies the 13 other languages. Until then this fails for each pending language,
    /// like `i18n::tests::every_message…` does for interface text.
    #[test]
    fn every_locale_has_phrases_for_every_intent() {
        let english = catalog(Language::English);
        let intents: Vec<&String> = english.raw.intents.keys().collect();
        let mut missing = vec![];
        for lang in std::iter::once(Language::English).chain(Language::ALL_TRANSLATED) {
            let c = catalog(lang);
            let raw = &c.raw;
            let filled = |v: &[String]| !v.is_empty() && v.iter().all(|s| !s.trim().is_empty());
            if raw.status != "complete" { missing.push(format!("{}: status", lang.code())); }
            for (part, required, given) in [
                ("destinations", &english.raw.destinations, &raw.destinations),
                ("periods", &english.raw.periods, &raw.periods),
                ("slots", &english.raw.slots, &raw.slots),
            ] {
                if required.keys().any(|key| !given.get(key).is_some_and(|v| filled(v))) {
                    missing.push(format!("{}: {part}", lang.code()));
                }
            }
            if raw.months_short.len() != 12 || [&raw.months, &raw.months_short, &raw.month_templates, &raw.fillers,
                &raw.period_prefixes, &raw.cues.learn, &raw.cues.open].iter().any(|v| !filled(v)) {
                missing.push(format!("{}: month names or search vocabulary", lang.code()));
            }
            for name in &intents {
                let phrases = c.raw.intents.get(*name);
                if phrases.is_none_or(|p| p.patterns.is_empty() || p.examples.positive.is_empty() || p.examples.ambiguous.is_empty()) {
                    missing.push(format!("{}: {name}", lang.code()));
                }
            }
            if c.raw.periods.is_empty() || c.raw.months.len() != 12 {
                missing.push(format!("{}: periods and months", lang.code()));
            }
        }
        assert!(missing.is_empty(), "phrases missing (Gemini's localization pass):\n{}", missing.join("\n"));
    }
}
