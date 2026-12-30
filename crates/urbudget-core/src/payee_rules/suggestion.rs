//! The bank name a payee could be remembered by (`payeeRuleSuggestion`): the rule text that would
//! give an imported transaction's bank text this payee from now on, matched as the rules match it
//! (`workflows::PayeeRules`), for the bank-name flows to offer before a rule is made.
use crate::domain::Budget;
use crate::workflows::{normalize_payee, PayeeRules};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

/// How many bank texts a payee's suggestions list when the read doesn't say.
pub const SEEN: usize = 5;

/// Words card processors and banks put before the merchant's name.
const PREFIXES: [&str; 17] = [
    "pos", "debit", "credit", "card", "purchase", "checkcard", "visa", "ach", "recurring", "pending", "preauth", "authorized", "sq", "tst",
    "sp", "pp", "paypal",
];

fn digits(word: &str) -> usize {
    word.chars().filter(|c| c.is_numeric()).count()
}

/// The part of some bank text worth matching on: without the processor's prefix ("SQ *",
/// "PURCHASE AUTHORIZED ON 09/14"), and up to the first store number or date, at most three
/// words. Words in `payee` are kept, so "PAYPAL" stays in a rule for PayPal. All of the text
/// when nothing is left.
pub fn suggest_match(raw: &str, payee: &str) -> String {
    let payee = normalize_payee(payee);
    let keep: HashSet<&str> = payee.split(' ').collect();
    let text = normalize_payee(raw);
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    let prefix = |i: usize| {
        !keep.contains(words[i]) && (PREFIXES.contains(&words[i]) || digits(words[i]) >= 2 || (words[i] == "on" && i > 0 && words[i - 1] == "authorized"))
    };
    let mut start = 0;
    while start + 1 < words.len() && prefix(start) {
        start += 1;
    }
    let mut picked = vec![];
    for word in &words[start..] {
        if digits(word) >= 2 || picked.len() == 3 {
            break;
        }
        picked.push(*word);
    }
    if picked.is_empty() { words.join(" ") } else { picked.join(" ") }
}

/// The rule text that makes `raw` come out as `payee` from now on, or None when the rules already
/// do: the suggested text, else the bank's whole text. Either is offered only when it would win
/// over every rule there: a longer rule wins, and of two as long the one already there.
pub fn rule_for(b: &Budget, raw: &str, payee: &str) -> Option<String> {
    rule_among(&PayeeRules::new(b), raw, payee)
}
fn rule_among(rules: &PayeeRules, raw: &str, payee: &str) -> Option<String> {
    let name = payee.trim();
    if raw.trim().is_empty() || name.is_empty() {
        return None;
    }
    let winner = rules.best(raw);
    if winner.is_some_and(|r| r["payee"].as_str().unwrap_or("").trim() == name) {
        return None;
    }
    let beaten = winner.map_or(0, |r| normalize_payee(r["match"].as_str().unwrap_or("")).chars().count());
    let text = format!(" {}", normalize_payee(raw));
    [suggest_match(raw, name), normalize_payee(raw)]
        .into_iter()
        .find(|candidate| !candidate.is_empty() && candidate.chars().count() > beaten && text.contains(&format!(" {candidate}")))
}

/// A bank text seen on a payee's transactions, with the rule text that would give it the payee.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    pub text: String,
    #[serde(rename = "match")]
    pub matched: String,
}

/// `payeeRuleSuggestion`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// For one bank text: the rule text that would give it the payee.
    #[serde(rename = "match")]
    pub matched: Option<String>,
    /// Without one: the bank texts on the payee's transactions that the rules don't give it yet.
    pub seen: Vec<Seen>,
}

/// The bank texts (`importedPayee`, trimmed) on `payee`'s transactions that the rules give
/// another payee or none, each once whatever its case and punctuation, in the budget's order: the
/// first `limit` of them, each with its rule text.
pub fn seen(b: &Budget, payee: &str, limit: usize) -> Vec<Seen> {
    let rules = PayeeRules::new(b);
    let mut tried = HashSet::new();
    let mut found = vec![];
    for t in b.transactions.iter().filter(|t| t.payee == payee) {
        if found.len() >= limit {
            break;
        }
        let raw = t.extra.get("importedPayee").and_then(Value::as_str).unwrap_or("").trim();
        if raw.is_empty() || !tried.insert(normalize_payee(raw)) {
            continue;
        }
        if let Some(matched) = rule_among(&rules, raw, payee) {
            found.push(Seen { text: raw.to_owned(), matched });
        }
    }
    found
}

/// `payeeRuleSuggestion`: with `text`, the rule text for that bank text; without, the payee's
/// bank texts that need one.
pub fn suggestion(b: &Budget, payee: &str, text: Option<&str>, limit: usize) -> Suggestion {
    match text {
        Some(text) => Suggestion { matched: rule_for(b, text, payee), seen: vec![] },
        None => Suggestion { matched: None, seen: seen(b, payee, limit) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{purchase, sample};
    use serde_json::json;

    fn with_rules(rules: Value) -> Budget {
        let mut b = sample();
        b.extra.insert("payeeRules".into(), rules);
        b
    }

    #[test]
    fn the_suggested_text_leaves_out_the_processors_prefix_and_stops_at_a_store_number() {
        assert_eq!(suggest_match("SQ *BLUE BOTTLE COFFEE 12345 OAKLAND", "Blue Bottle"), "blue bottle coffee");
        assert_eq!(suggest_match("PURCHASE AUTHORIZED ON 09/14 STARBUCKS STORE 1234", "Starbucks"), "starbucks store");
        // A word of the payee's own name stays.
        assert_eq!((suggest_match("PAYPAL *SPOTIFY", "PayPal"), suggest_match("PAYPAL *SPOTIFY", "Spotify")), ("paypal spotify".into(), "spotify".into()));
        // At most three words, up to the first with two digits or more.
        assert_eq!(suggest_match("ACME HARDWARE SUPPLY DEPOT", ""), "acme hardware supply");
        assert_eq!((suggest_match("SHELL 57442 HOUSTON", ""), suggest_match("7 ELEVEN 2231", "")), ("shell".into(), "7 eleven".into()));
        // "On" is a prefix only after "authorized"; with nothing left, all of the text.
        assert_eq!(suggest_match("ON THE BORDER", ""), "on the border");
        assert_eq!(suggest_match("12345 67890", ""), "12345 67890");
    }

    #[test]
    fn a_rule_is_offered_only_where_it_would_win_over_the_rules_there() {
        let raw = "SQ *BLUE BOTTLE COFFEE CO 99";
        assert_eq!(rule_for(&with_rules(json!([])), raw, " Blue Bottle ").as_deref(), Some("blue bottle coffee"));
        // The rules already name it.
        assert_eq!(rule_for(&with_rules(json!([{"id": "r", "match": "Blue Bottle", "payee": "Blue Bottle "}])), raw, "Blue Bottle"), None);
        // A longer rule for another payee, or one as long that is there first, wins over the
        // suggestion: the bank's whole text is offered.
        for pattern in ["blue bottle coffee co", "BLUE BOTTLE COFFEE"] {
            let b = with_rules(json!([{"id": "r", "match": pattern, "payee": "Other"}]));
            assert_eq!(rule_for(&b, raw, "Blue Bottle").as_deref(), Some("sq blue bottle coffee co 99"), "{pattern}");
        }
        // Nothing wins over a rule of the whole text.
        assert_eq!(rule_for(&with_rules(json!([{"id": "r", "match": "SQ BLUE", "payee": "Other"}])), "SQ *BLUE", "Blue"), None);
        assert_eq!((rule_for(&with_rules(json!([])), "  ", "Blue"), rule_for(&with_rules(json!([])), "BLUE", " ")), (None, None));
    }

    #[test]
    fn a_payees_bank_texts_are_each_listed_once_up_to_the_limit() {
        let mut b = with_rules(json!([{"id": "r", "match": "BOTTLE ROASTERS", "payee": "Blue Bottle"}]));
        for (id, payee, text) in [("1", "Blue Bottle", "SQ *BLUE BOTTLE 1"), ("2", "Blue Bottle", "sq blue-bottle 1"), ("3", "Blue Bottle", "  "),
            ("4", "Blue Bottle", "BOTTLE ROASTERS"), ("5", "Other", "OTHER STORE"), ("6", "Blue Bottle", "BLUE BOTTLE CAFE"), ("7", "Blue Bottle", "BB KIOSK")] {
            let mut t = purchase();
            (t.id, t.payee) = (id.into(), payee.into());
            t.extra.insert("importedPayee".into(), json!(text));
            b.transactions.push(t);
        }
        let texts = |limit: usize| seen(&b, "Blue Bottle", limit).into_iter().map(|s| (s.text, s.matched)).collect::<Vec<_>>();
        assert_eq!(texts(SEEN), [("SQ *BLUE BOTTLE 1".into(), "blue bottle 1".into()), ("BLUE BOTTLE CAFE".into(), "blue bottle cafe".into()), ("BB KIOSK".into(), "bb kiosk".into())]);
        assert_eq!(texts(2).len(), 2);
        // Through the read, for one text or for the payee's.
        let one = crate::commands::read(&b, "payeeRuleSuggestion", &json!({"payee": "Blue Bottle", "text": "SQ *BLUE BOTTLE 1"})).unwrap();
        assert_eq!(one, json!({"match": "blue bottle 1", "seen": []}));
        let all = crate::commands::read(&b, "payeeRuleSuggestion", &json!({"payee": "Blue Bottle", "limit": 1})).unwrap();
        assert_eq!(all, json!({"match": null, "seen": [{"text": "SQ *BLUE BOTTLE 1", "match": "blue bottle 1"}]}));
        assert!(crate::commands::read(&b, "payeeRuleSuggestion", &json!({})).is_err());
    }
}
