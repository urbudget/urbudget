//! SMS alerts use bank matching and stable import IDs, but are not proof of settlement.
use crate::{
    bank_import,
    domain::{Budget, Split},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;

/// Transport data, not a bank-format parser. Source identities are supplied by Android.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Message {
    pub id: String,
    pub sender: String,
    pub received_date: String,
    /// When in the day it came, "HH:MM", when the phone knows; it tells apart a day's alerts.
    #[serde(default)]
    pub received_time: String,
    pub body: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Evidence {
    pub source_id: String,
    pub quote: String,
}
/// What a message says happened. The model reads the facts; accounts are the app's and the user's.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Transaction {
    pub date: String,
    /// Signed, in the budget's currency. None until the user enters what a foreign purchase cost.
    pub amount: Option<String>,
    /// The amount as the message writes it, in its own currency.
    pub currency: String,
    pub written_amount: String,
    pub payee: String,
    pub memo: String,
    pub kind: String,
    /// Words of the message naming the card or account ("4417", "***0091"), copied exactly.
    pub account_ref: Option<String>,
    /// A transfer's other account, copied the same way.
    pub other_ref: Option<String>,
    /// A transfer's other account by the name the user gave it, when the message says what it is
    /// ("your term deposit") rather than naming it in a way the app can match: the model's
    /// reading, for the app to resolve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_account: Option<String>,
    pub category_id: Option<String>,
    /// The account's balance the message gives after this money moved, as a plain decimal: what a
    /// new account's starting balance is worked out from. Never a limit or a card's credit left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<String>,
    /// A card's credit left that the message gives after this money moved ("Available limit"), as a
    /// plain decimal: with the card's limit, what's owed and held. Never the limit itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available: Option<String>,
    /// Filled by the app from a remembered card or the account's name, or chosen by the user.
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub transfer_account_id: Option<String>,
    /// The amount in parts: two or more lines that add up to it, in place of
    /// [Self::category_id]. The user splits a purchase between categories in the review; the
    /// assistant gives parts when one text is money of two kinds, such as a deposit paid back
    /// (a transfer from the deposit's account) with its profit (income).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<SplitLine>,
    /// Unassigned chosen in the review for the whole of it, with no category: money out is then
    /// taken from Unassigned on purpose (`ledger::classify`), not filed under Uncategorized to
    /// wait for one. Money in with no category is Unassigned's either way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unassigned: bool,
}
/// One line of a transaction in parts.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SplitLine {
    /// Signed like the transaction's amount, as a plain decimal.
    pub amount: String,
    pub category_id: Option<String>,
    #[serde(default)]
    pub memo: String,
    /// Ready to Assign, rather than no category yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unassigned: bool,
    /// The other account, for a part that is a transfer with it: the money of this line moved
    /// between the two accounts, and has no category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_account_id: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub source_ids: Vec<String>,
    /// transaction, pending (a hold), ignore, or unclear (moves money but isn't one transaction).
    pub disposition: String,
    /// Why an ignored message isn't a transaction, as a code the review groups by.
    pub skip: Option<String>,
    pub note: String,
    pub evidence: Vec<Evidence>,
    pub transaction: Option<Transaction>,
    /// Fields the user should look at: date, amount, payee, kind, category.
    #[serde(default)]
    pub unsure: Vec<String>,
    /// The template that read this text on the phone, when one did (the assistant reviewed it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// The payee as the bank wrote it, copied from the text (by a template, or the assistant): what
    /// the user's payee is learned from, and what the transaction keeps as its bank text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// Settled on the phone without going to the model: a trusted skip template's text, or a code.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Analysis {
    pub items: Vec<Item>,
}

pub fn cents(text: &str) -> Result<i64, String> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    // A currency with three decimals writes a third that's often 0: "12.500" is exactly 12.50.
    let fraction = if fraction.len() > 2 && fraction[2..].bytes().all(|c| c == b'0') { &fraction[..2] } else { fraction };
    if whole.is_empty()
        || !whole.bytes().all(|x| x.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|x| x.is_ascii_digit())
        || (digits.contains('.') && fraction.is_empty())
    {
        return Err(crate::t!(
            "Write an exact amount with at most two decimal places."
        ));
    }
    let amount = whole
        .parse::<i64>()
        .ok()
        .and_then(|v| v.checked_mul(100))
        .and_then(|v| v.checked_add(format!("{fraction:0<2}").parse::<i64>().ok()?))
        .filter(|v| *v > 0 && *v <= 1_000_000_000_000)
        .ok_or_else(|| crate::t!("Invalid transaction amount."))?;
    Ok(if text.starts_with('-') {
        -amount
    } else {
        amount
    })
}

fn total(messages: &[Message]) -> usize {
    messages.iter().map(|m| m.body.len()).sum()
}
/// The messages one request carries. Most may be read on the phone (junk) or only reviewed, so a
/// request holds up to 1,000; the service caps how many the model reads in full.
pub fn validate_messages(messages: &[Message]) -> Result<(), String> {
    if messages.is_empty() || messages.len() > 1_000 || total(messages) > 1_000_000 {
        return Err(crate::t!("Choose 1–1,000 messages, at most 1 MB in total."));
    }
    validate_sources(messages)
}
/// The messages one review holds, read 200 at a time: a phone's whole history of bank alerts.
fn validate_review(messages: &[Message]) -> Result<(), String> {
    if messages.is_empty() || messages.len() > 10_000 || total(messages) > 8_000_000 {
        return Err(crate::t!("A review holds 1–10,000 messages, at most 8 MB in total."));
    }
    validate_sources(messages)
}
fn validate_sources(messages: &[Message]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for m in messages {
        if !m.id.starts_with("sms:")
            || m.id.len() > 100
            || !ids.insert(&m.id)
            || m.sender.is_empty()
            || m.sender.len() > 200
            || m.body.trim().is_empty()
            || m.body.len() > 65_536
            || !valid_date(&m.received_date)
            || !(m.received_time.is_empty() || chrono::NaiveTime::parse_from_str(&m.received_time, "%H:%M").is_ok())
        {
            return Err(crate::t!("Invalid or repeated source message."));
        }
    }
    Ok(())
}
fn valid_date(date: &str) -> bool {
    date.len() == 10 && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
}
fn active_account(b: &Budget, id: &str) -> bool {
    b.accounts.iter().any(|a| a.id == id && !a.archived)
}

pub const SKIPS: [&str; 7] = [
    "code", "security", "balance", "declined", "rewards", "marketing", "other",
];
const UNSURE: [&str; 5] = ["date", "amount", "payee", "kind", "category"];

/// An unsigned amount as a message writes it, in any currency (some use three decimals).
fn written(text: &str) -> bool {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    !whole.is_empty()
        && whole.len() <= 15
        && fraction.len() <= 3
        && (fraction.is_empty() == !text.contains('.'))
        && whole.bytes().chain(fraction.bytes()).all(|x| x.is_ascii_digit())
}
fn reference(text: &Option<String>) -> bool {
    text.as_ref()
        .map_or(true, |r| !r.trim().is_empty() && r.len() <= 80)
}

/// A plain decimal without the zeros that change nothing: "0120.50" and "120.5" are one number.
fn plain(n: &str) -> String {
    let n = n.trim_start_matches('-');
    let (whole, fraction) = n.split_once('.').unwrap_or((n, ""));
    let (whole, fraction) = (whole.trim_start_matches('0'), fraction.trim_end_matches('0'));
    format!("{}{}{fraction}", if whole.is_empty() { "0" } else { whole }, if fraction.is_empty() { "" } else { "." })
}

/// Whether a text writes this amount, however it groups its digits, marks its decimals or
/// writes its digits ("1,065.97", "1.065,97", "١٢٠٫٥٠", "1 249,00"): its separators all grouping,
/// the last one a decimal point, or as [currency] writes it. An amount the text doesn't write
/// was made up, by a reading that went wrong or by a text written to mislead it.
fn writes(body: &str, amount: &str, currency: &str) -> bool {
    use crate::sms_templates::{decimal, digit, numbers};
    let wanted = plain(amount);
    let chars: Vec<char> = body.chars().collect();
    numbers(&chars).into_iter().any(|(start, end)| {
        let number = &chars[start..end];
        let ascii = |part: &[char]| part.iter().filter_map(|c| digit(*c)).filter_map(|d| char::from_digit(d, 10)).collect::<String>();
        if plain(&ascii(number)) == wanted || plain(&decimal(&number.iter().collect::<String>(), currency)) == wanted {
            return true;
        }
        number.iter().rposition(|c| digit(*c).is_none()).is_some_and(|last| plain(&format!("{}.{}", ascii(&number[..last]), ascii(&number[last + 1..]))) == wanted)
    })
}

/// Whether a text holds this quote, exactly or but for how its spaces are written (a bank's
/// non-breaking space between an amount's groups).
fn quotes(body: &str, quote: &str) -> bool {
    let spaced = |text: &str| text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect::<String>();
    body.contains(quote) || spaced(body).contains(&spaced(quote))
}

/// Validate coverage and references independently of the model, and again at the save boundary.
pub fn validate_analysis(
    b: &Budget,
    messages: &[Message],
    analysis: &Analysis,
) -> Result<(), String> {
    validate_analysis_at(b, messages, analysis).map_err(|(_, error)| error)
}

/// [validate_analysis], saying which item is wrong (its place in the analysis) when one is: the
/// assistant is told which text to fix, not to look through hundreds for it.
pub fn validate_analysis_at(
    b: &Budget,
    messages: &[Message],
    analysis: &Analysis,
) -> Result<(), (Option<usize>, String)> {
    validate_review(messages).map_err(|e| (None, e))?;
    let sources: HashMap<_, _> = messages.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut seen = HashSet::new();
    if analysis.items.is_empty() || analysis.items.len() > messages.len() {
        return Err((None, crate::t!("Account for every message.")));
    }
    for (at, item) in analysis.items.iter().enumerate() {
        let wrong = |error: String| Err((Some(at), error));
        // A skipped message is said by its skip code; everything else says what it is.
        let ignored = item.disposition == "ignore";
        if item.source_ids.is_empty() || (!ignored && item.note.trim().is_empty()) || item.note.len() > 2000 {
            return wrong(crate::t!("Every item needs its sources and a note."));
        }
        for id in &item.source_ids {
            if !sources.contains_key(id.as_str()) || !seen.insert(id.as_str()) {
                return wrong(crate::t!("Unknown or repeated source message."));
            }
        }
        // Money the user may add is backed by the message's own words.
        let backed = matches!(item.disposition.as_str(), "transaction" | "pending");
        if (backed && item.evidence.is_empty()) || item.evidence.len() > 50 {
            return wrong(crate::t!("Include source evidence for every item."));
        }
        for e in &item.evidence {
            if !item.source_ids.contains(&e.source_id)
                || e.quote.trim().is_empty()
                || !quotes(&sources[e.source_id.as_str()].body, &e.quote)
            {
                return wrong(crate::t!(
                    "Evidence must quote an item's original message exactly."
                ));
            }
        }
        if item.unsure.len() > UNSURE.len()
            || item.unsure.iter().any(|u| !UNSURE.contains(&u.as_str()))
        {
            return wrong(crate::t!("unsure lists only date, amount, payee, kind or category."));
        }
        let fields = match (item.disposition.as_str(), &item.transaction) {
            ("transaction" | "pending", Some(t)) if item.skip.is_none() => t,
            ("ignore", None) if item.skip.as_deref().is_some_and(|s| SKIPS.contains(&s)) => continue,
            ("unclear", None) if item.skip.is_none() => continue,
            _ => {
                return wrong(crate::t!(
                    "Give a transaction for transaction and pending, a skip code for ignore, and neither for unclear."
                ))
            }
        };
        transaction(b, &item.source_ids, &sources, fields).map_err(|e| (Some(at), e))?;
    }
    if seen.len() != messages.len() {
        return Err((None, crate::t!(
            "The analysis omitted messages. Account for every source exactly once."
        )));
    }
    Ok(())
}
fn transaction(
    b: &Budget,
    ids: &[String],
    sources: &HashMap<&str, &Message>,
    t: &Transaction,
) -> Result<(), String> {
    if !valid_date(&t.date)
        || t.payee.trim().is_empty()
        || t.payee.len() > 500
        || t.memo.len() > 2000
        || !crate::domain::currency_code(&t.currency)
        || !written(&t.written_amount)
    {
        return Err(crate::t!("Check the date, payee, currency and written amount."));
    }
    // Only a foreign amount the message doesn't convert waits for the user.
    let amount = match &t.amount {
        Some(amount) => Some(cents(amount)?),
        None if t.currency != b.currency => None,
        None => return Err(crate::t!("Give the amount in the budget's currency.")),
    };
    if !reference(&t.account_ref) || !reference(&t.other_ref) {
        return Err(crate::t!("Check the card and account references."));
    }
    if t.balance.as_ref().is_some_and(|b| !written(b.strip_prefix('-').unwrap_or(b))) {
        return Err(crate::t!("Write a balance as a plain number, or leave it out."));
    }
    if t.available.as_ref().is_some_and(|b| !written(b.strip_prefix('-').unwrap_or(b))) {
        return Err(crate::t!("Write the credit left as a plain number, or leave it out."));
    }
    // Checked against the account list when the model gives it: a later rename mustn't break the review.
    if t.other_account.as_ref().is_some_and(|n| n.trim().is_empty() || n.len() > 200 || t.kind != "transfer") {
        return Err(crate::t!("Name the other account only for a transfer."));
    }
    // A card reference must be in every grouped message; a transfer's other side in one of them.
    if t.account_ref.as_ref().is_some_and(|r| !ids.iter().all(|id| sources[id.as_str()].body.contains(r)))
        || t.other_ref.as_ref().is_some_and(|r| !ids.iter().any(|id| sources[id.as_str()].body.contains(r)))
    {
        return Err(crate::t!(
            "Copy card and account references exactly from the message."
        ));
    }
    let spending = |id: &str| b.categories.iter().any(|c| c.id == id && c.payment_account().is_none());
    if let Some(category) = &t.category_id {
        if t.kind == "transfer" || !spending(category) {
            return Err(crate::t!("Choose an existing spending category, never for a transfer."));
        }
    }
    if !t.splits.is_empty() {
        // Lines replace the one category, and a transfer has neither.
        let Some(whole) = amount.filter(|_| t.kind != "transfer" && t.transfer_account_id.is_none() && t.category_id.is_none()) else {
            return Err(crate::t!("Split only a purchase or income whose amount is known, with its categories in the lines."));
        };
        let lines = t.splits.iter().map(|line| cents(&line.amount)).collect::<Result<Vec<_>, _>>()?;
        let filed = t.splits.iter().all(|line| {
            line.memo.len() <= 2000 && !(line.unassigned && line.category_id.is_some()) && line.category_id.as_deref().map_or(true, spending)
        });
        if !(2..=100).contains(&lines.len()) || !filed || lines.iter().try_fold(0i64, |sum, c| sum.checked_add(*c)) != Some(whole) {
            return Err(crate::t!("Give a split 2–100 lines that add up to the amount, each in a spending category or none."));
        }
        // A part that is a transfer names another open account, and has no category of its own.
        // With every part a transfer the money has no part left to file: that's a plain transfer.
        let moved = |line: &&SplitLine| line.transfer_account_id.is_some();
        if t.splits.iter().filter(moved).any(|line| {
            let other = line.transfer_account_id.as_deref().unwrap_or_default();
            !active_account(b, other) || t.account_id.as_deref() == Some(other) || line.category_id.is_some() || line.unassigned
        }) || t.splits.iter().all(|line| line.transfer_account_id.is_some())
        {
            return Err(crate::t!("A part that is a transfer names another open account and has no category, beside at least one part that isn't a transfer."));
        }
    }
    if t.account_id.as_deref().is_some_and(|a| !active_account(b, a))
        || t.transfer_account_id.as_deref().is_some_and(|a| {
            !active_account(b, a) || t.account_id.as_deref() == Some(a) || t.kind != "transfer"
        })
    {
        return Err(crate::t!("Choose open accounts, and a different one for a transfer."));
    }
    match (t.kind.as_str(), amount) {
        ("expense", Some(a)) if a < 0 => Ok(()),
        ("income" | "refund", Some(a)) if a > 0 => Ok(()),
        ("expense" | "income" | "refund" | "transfer", None) | ("transfer", Some(_)) => Ok(()),
        _ => Err(crate::t!(
            "Check the transaction direction: money out is negative."
        )),
    }
}

/// Whether the money in a reading is the texts' own: each item's written amount, and its amount in
/// the budget's currency, are numbers one of its texts gives. Checked on what the assistant or
/// a template read, never at the save boundary: the user may correct an amount, and types the one
/// a foreign purchase was billed. Says which item is wrong.
pub fn validate_amounts(b: &Budget, messages: &[Message], analysis: &Analysis) -> Result<(), (Option<usize>, String)> {
    let sources: HashMap<_, _> = messages.iter().map(|m| (m.id.as_str(), m)).collect();
    for (at, item) in analysis.items.iter().enumerate() {
        let Some(t) = &item.transaction else { continue };
        let written_there = |amount: &str, currency: &str| item.source_ids.iter().any(|id| sources.get(id.as_str()).is_some_and(|m| writes(&m.body, amount, currency)));
        if !written_there(&t.written_amount, &t.currency) || t.amount.as_ref().is_some_and(|a| !written_there(a, &b.currency)) {
            return Err((Some(at), crate::t!("Copy the amounts from the message: the written amount, and the amount in the budget's currency, are numbers the message gives.")));
        }
    }
    Ok(())
}

/// Ready to import: its amount is known and its accounts are chosen.
pub fn importable(item: &Item) -> Option<&Transaction> {
    item.transaction.as_ref().filter(|t| {
        matches!(item.disposition.as_str(), "transaction" | "pending")
            && t.account_id.is_some()
            && t.amount.is_some()
            && (t.kind != "transfer" || t.transfer_account_id.is_some())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub index: usize,
    pub account_id: String,
    pub row: bank_import::Row,
    /// The child category a payee rule gives the reviewed category, to show before the text is
    /// added (see `rule_label`). Never in the analysis: the person accepts, changes or clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<RuleLabel>,
    /// The transaction the text surely is, when the budget already has it (see `known`): the
    /// review files the text as already there instead of asking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known: Option<String>,
}
/// A payee rule's child category for an item's reviewed category.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuleLabel {
    pub rule_id: String,
    pub category_id: String,
    pub subcategory_id: String,
}
/// The words the bank wrote for who was paid, as payee rules read a bank file's: the text's own
/// wording when the reading kept it, else the payee read from it.
fn bank_words<'a>(item: &'a Item, t: &'a Transaction) -> &'a str {
    item.raw.as_deref().filter(|r| !r.trim().is_empty()).unwrap_or(&t.payee)
}
/// The child a payee rule gives the item's reviewed category: only for a purchase to be added
/// whole (not a transfer, refund or split) under an ordinary category on a budget account, by the
/// winning rule for the bank's words, when that rule's category is the reviewed one and its child
/// is active. Nothing is read from the message text, earlier purchases or the assistant.
pub fn rule_label(b: &Budget, item: &Item) -> Option<RuleLabel> {
    let t = importable(item)?;
    let category = t.category_id.as_deref()?;
    let account = t.account_id.as_deref()?;
    let purchase = t.kind == "expense" && t.transfer_account_id.is_none() && t.splits.is_empty()
        && t.amount.as_deref().and_then(|a| cents(a).ok()).is_some_and(|a| a < 0);
    let lines = crate::subcategories::Lines::new(b);
    if !purchase || !lines.eligible_at(account, None, Some(category)) {
        return None;
    }
    let rule = crate::workflows::payee_rule(b, bank_words(item, t))?;
    if rule.get("categoryId").and_then(serde_json::Value::as_str) != Some(category) {
        return None;
    }
    let index = crate::subcategories::Index::new(b);
    match index.default(&lines, rule) {
        crate::subcategories::Resolution::Valid(d) if !d.archived => Some(RuleLabel {
            rule_id: rule.get("id").and_then(serde_json::Value::as_str)?.to_owned(),
            category_id: category.to_owned(),
            subcategory_id: d.id.clone(),
        }),
        _ => None,
    }
}
fn imported(b: &Budget) -> HashSet<String> {
    b.extra
        .get("smsImportedMessageIds")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}
fn review_item(b: &Budget, item: &Item) -> Result<bank_import::Row, String> {
    let t = importable(item).ok_or_else(|| crate::t!("Choose the account and amount first."))?;
    // What it's matched to is judged by the bank's own words, as a bank file's row is.
    let mut row = bank_import::review_worded(
        b,
        t.account_id.as_deref().unwrap(),
        vec![(bank_import::BankTransaction {
            fit: item.source_ids.iter().min().unwrap().clone(),
            date: t.date.clone(),
            payee: t.payee.clone(),
            memo: if let Some(reference)=t.other_ref.as_deref().filter(|_|b.accounts.iter().any(|a|crate::deposits::is_account(a)&&t.transfer_account_id.as_ref()==Some(&a.id))){
                // Carry only a display suffix through the ordinary import review.
                let digits:String=reference.chars().filter(char::is_ascii_digit).collect();
                if digits.len()>=4{format!("{} · CD ••••{}",t.memo,&digits[digits.len()-4..]).trim_start_matches(" · ").to_owned()}else{t.memo.clone()}
            }else{t.memo.clone()},
            amount: cents(t.amount.as_deref().unwrap())?,
            transfer_account_id: t.transfer_account_id.clone(),
        }, Some(bank_words(item, t).to_owned()))],
    )?
    .remove(0);
    row.category_id = t.category_id.clone();
    // The reviewed model/user fields are authoritative. Bank matching must not re-interpret them.
    row.rename = None;
    row.refund_of = None;
    // Each text is reviewed on its own and decided as add, match or skip: a lender's statement
    // (read across a whole file) and a schedule's occurrence (its own action) aren't offered here.
    row.statement_charge = None;
    row.schedule_link = None;
    Ok(row)
}
/// Bank-review rows for the items that are ready; the rest wait for the user's choices.
pub fn preview(
    b: &Budget,
    messages: &[Message],
    analysis: &Analysis,
) -> Result<Vec<Review>, String> {
    validate_analysis(b, messages, analysis)?;
    let imported = imported(b);
    let mut result = vec![];
    for (index, item) in analysis.items.iter().enumerate() {
        if let Some(t) = importable(item) {
            let mut row = review_item(b, item)?;
            if !row.duplicate && item.source_ids.iter().any(|id| imported.contains(id)) {
                row.duplicate = true;
                (row.suggested_action, row.suggested_match_id, row.match_reason) = ("skip".into(), None, bank_import::reason::KNOWN.into());
            }
            let suggestion = rule_label(b, item).filter(|_| !row.duplicate);
            result.push(Review {
                index,
                account_id: t.account_id.clone().unwrap(),
                row,
                suggestion,
                known: None,
            });
        }
    }
    // Each text is reviewed on its own: two suggested the same transaction both wait for a choice.
    let mut claims: HashMap<String, usize> = HashMap::new();
    for r in result.iter().filter_map(|r| r.row.suggested_match_id.clone()) {
        *claims.entry(r).or_default() += 1;
    }
    for r in &mut result {
        if r.row.suggested_match_id.as_ref().is_some_and(|id| claims[id] > 1) {
            (r.row.suggested_action, r.row.suggested_match_id, r.row.match_reason) = ("review".into(), None, bank_import::reason::SHARED.into());
        }
    }
    known(b, analysis, &imported, &mut result);
    Ok(result)
}

/// Marks each text for a purchase the budget already has (a bank file brought it in) with the one
/// transaction the review offers that is surely it, even when that import claimed it or the same
/// amount recurs on other days (the 8.00 laundry every few days). Surely it is in the text's
/// account on the same day, or the same transfer entered from its other account (the card payment
/// entered from the current account); and no text imported into that account already took it,
/// which would make this a second purchase. A text that waits on a possible duplicate or a
/// transfer, and two texts sure of the same transaction, still ask.
fn known(b: &Budget, analysis: &Analysis, imported: &HashSet<String>, result: &mut [Review]) {
    let asks = |row: &bank_import::Row| {
        !row.duplicate && !row.possible_duplicate && row.transfer_candidates.is_empty()
            && match row.suggested_action.as_str() {
                "review" | "match" => true,
                "new" | "skip" => false,
                _ => !row.candidates.is_empty(),
            }
    };
    if !result.iter().any(|r| asks(&r.row)) {
        return;
    }
    let saved: HashMap<&str, &crate::domain::Transaction> = b.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
    // The bank IDs the import gave the texts taken into each account.
    let mut taken: HashMap<String, HashSet<String>> = HashMap::new();
    for r in result.iter_mut().filter(|r| asks(&r.row)) {
        let Some(text) = importable(&analysis.items[r.index]) else { continue };
        let account = r.account_id.as_str();
        let claimed = taken.entry(account.to_owned())
            .or_insert_with(|| imported.iter().map(|id| bank_import::bank_id(account, &format!("fit:{id}"))).collect());
        let mut sure = r.row.candidates.iter().filter(|id| saved.get(id.as_str()).is_some_and(|there| {
            let side = there.account_id == account
                || text.transfer_account_id.as_deref().is_some_and(|other| there.account_id == other && there.transfer_account_id.as_deref() == Some(account));
            let ids = there.extra.get("bankImportIds").and_then(serde_json::Value::as_array);
            side && there.date == text.date && !ids.into_iter().flatten().any(|id| id.as_str().is_some_and(|id| claimed.contains(id)))
        }));
        if let (Some(id), None) = (sure.next(), sure.next()) {
            r.known = Some(id.clone());
        }
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for id in result.iter().filter_map(|r| r.known.clone()) {
        *count.entry(id).or_default() += 1;
    }
    for r in result.iter_mut() {
        if r.known.as_ref().is_some_and(|id| count[id] > 1) {
            r.known = None;
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Decision {
    pub index: usize,
    pub action: String,
    pub match_id: Option<String>,
    /// The decision is what the review suggested, left to it by the person: it's applied only
    /// while it's still the suggestion (see `bank_import::Row::suggested_action`).
    #[serde(default)]
    pub suggested: bool,
    /// The child category the person reviewed for a text being added. None: no child.
    #[serde(default)]
    pub reviewed_subcategory: Option<ReviewedSubcategory>,
}
/// A child category chosen in the review: a rule's suggestion taken (`source` "rule", with the
/// rule), one picked (`"manual"`), or the parent alone on purpose (`"none"`, no child).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewedSubcategory {
    pub source: String,
    #[serde(default)]
    pub rule_id: Option<String>,
    pub category_id: String,
    #[serde(default)]
    pub subcategory_id: Option<String>,
}
impl ReviewedSubcategory {
    fn check(&self) -> Result<(), String> {
        let shaped = match self.source.as_str() {
            "rule" => self.rule_id.is_some() && self.subcategory_id.is_some(),
            "manual" => self.rule_id.is_none() && self.subcategory_id.is_some(),
            "none" => self.rule_id.is_none() && self.subcategory_id.is_none(),
            _ => false,
        };
        if shaped { Ok(()) } else { Err(crate::t!("Invalid subcategory data.")) }
    }
    /// The child to save on the new transaction's line, checked again now: an active child of the
    /// line's category on a line that can carry one, and for a rule's, still that rule's choice.
    /// None (the parent alone) when the choice went stale since the review.
    fn child(&self, b: &Budget, item: &Item, t: &crate::domain::Transaction) -> Option<String> {
        let [line] = t.splits.as_slice() else { return None };
        let id = self.subcategory_id.as_deref()?;
        if line.category_id.as_deref() != Some(self.category_id.as_str()) {
            return None;
        }
        let lines = crate::subcategories::Lines::new(b);
        let index = crate::subcategories::Index::new(b);
        let mut chosen = line.clone();
        crate::subcategories::set_child(&mut chosen, Some(id.to_owned()));
        let active = matches!(index.line(&lines, t, &chosen), crate::subcategories::Resolution::Valid(d) if !d.archived);
        let still = self.source != "rule" || rule_label(b, item).is_some_and(|l| {
            Some(l.rule_id.as_str()) == self.rule_id.as_deref() && l.category_id == self.category_id && l.subcategory_id == id
        });
        (active && still).then(|| id.to_owned())
    }
}

/// One caller commit/undo step for every account. Never trust model-supplied bank review rows.
/// Only the items with a decision are imported; the others stay with the user.
pub fn apply_batch(
    mut b: Budget,
    messages: &[Message],
    analysis: &Analysis,
    decisions: Vec<Decision>,
) -> Result<Budget, String> {
    let review = preview(&b, messages, analysis)?;
    if decisions.is_empty() {
        return Err(crate::t!("Choose at least one transaction to add."));
    }
    let mut seen = HashSet::new();
    let mut imported = imported(&b);
    let mut matches = HashSet::new();
    for decision in decisions {
        if !seen.insert(decision.index) {
            return Err(crate::t!("Repeated review decision."));
        }
        let row = review
            .iter()
            .find(|r| r.index == decision.index)
            .ok_or_else(|| crate::t!("Unknown review decision."))?;
        if !matches!(decision.action.as_str(), "new" | "match" | "skip") {
            return Err(crate::t!("Choose add, match or skip."));
        }
        if let Some(label) = &decision.reviewed_subcategory {
            label.check()?;
        }
        if decision.action == "skip" || row.row.duplicate {
            continue;
        }
        // A suggestion left to the review is applied only while it's still the suggestion, for the
        // budget as it was before this batch: a text's twin just added would suggest itself.
        if decision.suggested && (row.row.suggested_action != decision.action || (decision.action == "match" && row.row.suggested_match_id != decision.match_id)) {
            return Err(crate::t!("The budget or this change is different from what you reviewed. Review it again."));
        }
        if decision.action == "match"
            && !matches.insert(
                decision
                    .match_id
                    .clone()
                    .ok_or_else(|| crate::t!("Choose a match."))?,
            )
        {
            return Err(crate::t!(
                "Two messages cannot match the same transaction. Group them or skip one."
            ));
        }
        // Sequential previews also catch a transfer imported by an earlier account in this batch:
        // one of its transactions this could be, seen from the other account (a split's part has
        // no transaction of its own here). One in this account is another transfer of the same
        // money (two placements of one amount on one day), added as well.
        let mut current = review_item(&b, &analysis.items[decision.index])?;
        // Checked here against the text's own words; the bank review needn't again.
        current.suggested_action.clear();
        let other_side = current.candidates.iter().filter(|id| !row.row.candidates.contains(id)).any(|id| {
            b.transactions.iter().find(|t| &t.id == id).map_or(true, |t| t.account_id != row.account_id)
        });
        if decision.action == "new"
            && other_side
            && (current.transfer_account_id.is_some() || !current.transfer_candidates.is_empty())
        {
            return Err(crate::t!("These messages may describe both sides of one transfer. Group them before importing."));
        }
        let adding = decision.action == "new";
        let new_id = current.id.clone();
        // The transaction this text is, kept with the bank's words for the payee unless it has some.
        let target = if adding { Some(new_id.clone()) } else { decision.match_id.clone() };
        let bank_words = analysis.items[decision.index].raw.clone().filter(|r| !r.trim().is_empty())
            .filter(|_| adding || !target.as_ref().is_some_and(|id| b.transactions.iter().any(|t| &t.id == id && t.extra.contains_key("importedPayee"))));
        let defaults: Vec<_> = if adding {
            ["payeeRules", "payees"]
                .into_iter()
                .filter_map(|key| b.extra.remove(key).map(|value| (key, value)))
                .collect()
        } else {
            vec![]
        };
        let categories_before = b.categories.len();
        b = apply(
            b,
            &row.account_id,
            vec![bank_import::Choice {
                row: current,
                action: decision.action,
                match_id: decision.match_id,
            }],
        )?;
        for (key, value) in defaults {
            b.extra.insert(key.into(), value);
        }
        // What the bank called the payee, beside what the user calls it: the next text with that name
        // is read as theirs, and payee rules match the bank's words as they do a bank file's.
        if let (Some(words), Some(id)) = (bank_words, &target) {
            if let Some(t) = b.transactions.iter_mut().find(|t| &t.id == id && t.account_id == row.account_id) {
                t.extra.insert("importedPayee".into(), json!(words));
            }
        }
        if adding {
            let proposed = analysis.items[decision.index].transaction.as_ref().unwrap();
            if !proposed.splits.is_empty() {
                // The user's split, line for line. Spending left without a category waits in
                // Uncategorized, as one that's not split does.
                let on_budget = b.accounts.iter().any(|a| a.id == row.account_id && a.on_budget());
                let mut lines = Vec::with_capacity(proposed.splits.len());
                for line in &proposed.splits {
                    let amount = cents(&line.amount)?;
                    let moved = line.transfer_account_id.as_deref();
                    let waiting = on_budget && amount < 0 && line.category_id.is_none() && !line.unassigned && moved.is_none();
                    let mut extra = serde_json::Map::new();
                    extra.insert("unassigned".into(), json!(line.unassigned));
                    if !line.memo.is_empty() { extra.insert("memo".into(), json!(line.memo)); }
                    // A part moved to or from another account: a transfer of its own, as the
                    // register's split transfers are, not yet cleared on the other side.
                    if let Some(other) = moved {
                        extra.insert("transferAccountId".into(), json!(other));
                        extra.insert("transferStatus".into(), json!("uncleared"));
                    }
                    lines.push(Split {
                        category_id: if waiting { Some(bank_import::uncategorized(&mut b)) } else { line.category_id.clone() },
                        amount,
                        extra: extra.into(),
                    });
                }
                b.transactions.iter_mut().find(|t| t.id == new_id).expect("new reviewed transaction").splits = lines;
            } else if let Some(category) = &proposed.category_id {
                let transaction = b
                    .transactions
                    .iter_mut()
                    .find(|t| t.id == new_id)
                    .expect("new reviewed transaction");
                if let Some(split) = transaction.splits.first_mut() {
                    split.category_id = Some(category.clone());
                    split.extra.remove("unassigned");
                    crate::subcategories::set_child(split, None);
                }
                // The child the person reviewed, checked against the line as it's saved, with
                // the rules back in place. One gone stale leaves the parent alone: never another.
                if let Some(label) = &decision.reviewed_subcategory {
                    let saved = b.transactions.iter().find(|t| t.id == new_id).expect("new reviewed transaction");
                    if let Some(child) = label.child(&b, &analysis.items[decision.index], saved) {
                        let transaction = b.transactions.iter_mut().find(|t| t.id == new_id).expect("new reviewed transaction");
                        crate::subcategories::set_child(&mut transaction.splits[0], Some(child));
                    }
                }
            } else if proposed.unassigned && proposed.transfer_account_id.is_none() {
                let transaction = b.transactions.iter_mut().find(|t| t.id == new_id).expect("new reviewed transaction");
                if let [split] = transaction.splits.as_mut_slice() {
                    crate::ledger::set_category(split, None);
                }
                // The Uncategorized filed under on the way in, if it was made for this and nothing else is in it.
                if b.categories.len() > categories_before {
                    let made = b.categories.last().map(|c| c.id.clone()).unwrap_or_default();
                    if !b.transactions.iter().any(|t| t.splits.iter().any(|s| s.category_id.as_deref() == Some(made.as_str()))) {
                        b.categories.pop();
                    }
                }
            }
        }
        imported.extend(analysis.items[decision.index].source_ids.iter().cloned());
    }
    let mut ids: Vec<_> = imported.into_iter().collect();
    ids.sort();
    b.extra.insert("smsImportedMessageIds".into(), json!(ids));
    crate::domain::validate(&b)?;
    Ok(b)
}

pub fn apply(
    budget: Budget,
    account: &str,
    choices: Vec<bank_import::Choice>,
) -> Result<Budget, String> {
    bank_import::apply_from(budget, account, choices, bank_import::Source::Alert)
}
