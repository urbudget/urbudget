//! Bank messages have one review contract, whether a provider is available or not.
//! Only exact, typed fields may produce money. Unknown layouts stay in the inbox.
use crate::{
    domain::Budget,
    sms_import::{self, Analysis, Evidence, Item, Message, Transaction},
    sms_templates::{self as formats, Lanes, Names, Outcome, Payee, Template},
};
use std::collections::HashSet;

fn lines(body: &str) -> Vec<String> {
    formats::normalised(body)
        .into_iter()
        .map(|s| s.into_iter().collect())
        .collect()
}

fn skip(m: &Message, reason: &str) -> Item {
    Item {
        source_ids: vec![m.id.clone()],
        disposition: "ignore".into(),
        skip: Some(reason.into()),
        note: String::new(),
        evidence: vec![],
        transaction: None,
        unsure: vec![],
        template: None,
        raw: None,
        kept: true,
    }
}

fn waiting(m: &Message) -> Item {
    Item {
        disposition: "unclear".into(),
        skip: None,
        note: m.sender.clone(),
        evidence: vec![Evidence {
            source_id: m.id.clone(),
            quote: m.body.trim().chars().take(100).collect(),
        }],
        ..skip(m, "other")
    }
}

fn format(m: &Message, pattern: Vec<String>, kind: &str, sign: &str, pending: bool) -> Template {
    let sender = formats::sender_key(&m.sender);
    Template {
        id: format!("device:{}", formats::template_id(&sender, &pattern)),
        sender,
        lines: pattern,
        outcome: Outcome {
            disposition: Some(if pending { "pending" } else { "transaction" }.into()),
            kind: Some(kind.into()),
            sign: Some(sign.into()),
            ..Default::default()
        },
        payee: None,
        note: String::new(),
    }
}

fn checked(b: &Budget, m: &Message, item: &Item) -> bool {
    let analysis = Analysis {
        items: vec![item.clone()],
    };
    let one = std::slice::from_ref(m);
    sms_import::validate_analysis(b, one, &analysis).is_ok()
        && sms_import::validate_amounts(b, one, &analysis).is_ok()
}

fn read(b: &Budget, m: &Message, t: &Template, names: Option<&Names>) -> Option<Item> {
    let compiled = formats::compile(t).ok()?;
    let r = compiled.read(&m.body)?;
    let mut item = formats::fill(b, &compiled, m, &r, names)?;
    if !checked(b, m, &item) {
        return None;
    }
    item.kept = true;
    Some(item)
}

fn event(title: &str) -> Option<(&'static str, &'static str, bool)> {
    let heading = title.to_lowercase();
    let heading = heading
        .trim_end_matches(':')
        .trim()
        .replace(['(', ')', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some(match heading.as_str() {
        "purchase"
        | "pos purchase via apple pay"
        | "pos purchase apple pay"
        | "pos purchase mada pay"
        | "pos purchase samsung pay"
        | "pos purchase google pay"
        | "pos purchase  pay"
        | "pos purchase - apple pay"
        | "شراء pos"
        | "شراء - pos"
        | "pos purchase"
        | "point of sale purchase"
        | "online purchase"
        | "international purchase"
        | "international online purchase"
        | "international pos purchase"
        | "internet purchase"
        | "bill payment"
        | "شراء"
        | "شراء عبر الانترنت دولي"
        | "شراء عبر الإنترنت دولي"
        | "شراء عبر الإنترنت"
        | "شراء انترنت"
        | "شراء إنترنت"
        | "شراء دولي"
        | "شراء عبر الانترنت"
        | "سداد فاتورة" => ("expense", "-", false),
        "refund"
        | "credit card refund"
        | "purchase refund"
        | "pos refund"
        | "استرداد"
        | "استرجاع مبلغ"
        | "استرداد مبلغ" => ("refund", "+", false),
        "salary"
        | "عملية ايداع"
        | "عملية إيداع"
        | "حوالة واردة راتب"
        | "salary deposit"
        | "deposit"
        | "إيداع راتب"
        | "ايداع راتب"
        | "إيداع"
        | "ايداع" => ("income", "+", false),
        "outgoing transfer" | "حوالة صادرة محلية" | "حوالة صادرة داخلية" | "حوالة صادرة" => {
            ("transfer", "-", false)
        }
        "incoming transfer" | "حوالة واردة محلية" | "حوالة واردة داخلية" | "حوالة واردة" => {
            ("transfer", "+", false)
        }
        "card authorization" | "authorization hold" | "حجز مبلغ" => ("expense", "-", true),
        _ => return None,
    })
}

const PRICE: &[&str] = &["amount", "purchase amount", "المبلغ", "بـ", "ب", "مبلغ"];
const TOTAL: &[&str] = &[
    "total amount",
    "total",
    "إجمالي المبلغ",
    "المبلغ الإجمالي",
    "المبلغ الاجمالي",
];

/// Presence of the number alone is insufficient. Even when another line makes
/// the layout unfamiliar, a stated direction, hold or final price is binding.
/// This applies before learning as well as when reusing previously saved rules.
pub fn consistent(b: &Budget, m: &Message, item: &Item) -> bool {
    if item.disposition == "unclear" {
        return true;
    }
    let body = lines(&m.body);
    let Some(title) = body.first() else {
        return false;
    };
    if risk(&m.body.to_lowercase()) {
        return item.transaction.is_none();
    }
    if let Some((kind, sign, pending)) = event(title) {
        let Some(tx) = &item.transaction else {
            return false;
        };
        if tx.kind != kind
            || (item.disposition == "pending") != pending
            || tx
                .amount
                .as_ref()
                .is_some_and(|a| a.starts_with('-') != (sign == "-"))
        {
            return false;
        }
    }
    let Some(tx) = &item.transaction else {
        return true;
    };
    let mut prices = [None, None];
    for line in &body[1..] {
        let Some((label, v)) = line.split_once(':') else {
            continue;
        };
        let label = label.trim().to_lowercase();
        let slot = if PRICE.contains(&label.as_str()) {
            0
        } else if TOTAL.contains(&label.as_str()) {
            1
        } else {
            continue;
        };
        let v = v.trim().to_uppercase();
        let Some(number) = v
            .strip_prefix(&b.currency)
            .or_else(|| v.strip_suffix(&b.currency))
        else {
            continue;
        };
        let chars: Vec<_> = number.trim().chars().collect();
        if formats::numbers(&chars) != [(0, chars.len())] {
            return false;
        }
        let Ok(cents) = sms_import::cents(&formats::decimal(number, &b.currency)) else {
            return false;
        };
        if prices[slot].replace(cents).is_some() {
            return false;
        }
    }
    prices[1].or(prices[0]).is_none_or(|expected| {
        tx.amount
            .as_deref()
            .and_then(|a| sms_import::cents(a).ok())
            .map(i64::abs)
            == Some(expected)
    })
}

/// Preserve all original source IDs for a conflicting suggestion. Do not let
/// a rejected direction or balance become a transaction or training example.
pub fn guard(b: &Budget, messages: &[Message], analysis: &mut Analysis) -> HashSet<usize> {
    let by_id: std::collections::HashMap<_, _> = messages
        .iter()
        .enumerate()
        .map(|(i, m)| (m.id.as_str(), i))
        .collect();
    let mut rejected = HashSet::new();
    for item in &mut analysis.items {
        let sources: Vec<_> = item
            .source_ids
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect();
        if let Some(&i) = sources
            .iter()
            .find(|&&i| !consistent(b, &messages[i], item))
        {
            rejected.extend(sources);
            *item = Item {
                source_ids: std::mem::take(&mut item.source_ids),
                kept: false,
                ..waiting(&messages[i])
            };
        }
    }
    rejected
}

// A label is interpreted only within a complete, recognised message. Balances,
// available credit and rates must never substitute for the transaction amount.
fn labelled(b: &Budget, m: &Message, body: &[String], names: &Names) -> Option<Item> {
    let title = body.first()?;
    let (kind, sign, pending) = event(title)?;
    let mut pattern = vec![title.clone()];
    let mut payee = false;
    let mut reference = false;
    for line in &body[1..] {
        if matches!(
            line.to_lowercase().as_str(),
            "apple pay"
                | "mada"
                | "google pay"
                | "samsung pay"
                | "مدى"
                | "مدى أثير"
                | "مدى اثير"
                | "ابل باي"
                | "أبل باي"
                | "آبل باي"
                | "سامسونج باي"
        ) {
            pattern.push(line.clone());
            continue;
        }
        if line.starts_with("مدى") && line.contains("باي") && !line.contains(':') {
            let label =
                line.trim_end_matches(|c: char| formats::digit(c).is_some() || "*• #".contains(c));
            let normalized = label
                .replace(['(', ')', '-'], " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !matches!(
                normalized.as_str(),
                "مدى ابل باي" | "مدى أبل باي" | "مدى آبل باي" | "مدى سامسونج باي"
            ) {
                return None;
            }
            pattern.push(format!("{label} {{ref}}"));
            reference = true;
            continue;
        }
        // Some alerts separate the card mask with whitespace and omit the colon.
        if !line.contains(':') {
            let (label, value) = line.rsplit_once(' ')?;
            if !matches!(
                label.to_lowercase().as_str(),
                "مدى أثير"
                    | "مدى اثير"
                    | "بطاقة مدى"
                    | "مدى"
                    | "بطاقة"
                    | "visa card"
                    | "mada card"
            ) || value
                .chars()
                .filter(|c| formats::digit(*c).is_some())
                .count()
                != 4
            {
                return None;
            }
            pattern.push(format!("{label} {{ref}}"));
            reference = true;
            continue;
        }
        let (label, value) = line.split_once(':')?;
        let label = label.trim();
        let v = value.trim();
        let slot = match label.to_lowercase().as_str() {
            label if PRICE.contains(&label) => {
                if v.chars()
                    .next()
                    .is_some_and(|c| formats::digit(c).is_some())
                {
                    "{amount} {currency}"
                } else {
                    "{currency} {amount}"
                }
            }
            key if TOTAL.contains(&key) && v.starts_with(&b.currency) => {
                pattern.push(format!("{label}: {} {{total}}", b.currency));
                continue;
            }
            "من" | "إلى" | "الى" | "from" | "to" if kind == "transfer" => {
                let ours = matches!(label.to_lowercase().as_str(), "من" | "from") == (sign == "-");
                if ours {
                    reference = true;
                    "{ref}"
                } else if v.chars().any(char::is_alphabetic) {
                    if payee {
                        "{any}"
                    } else {
                        payee = true;
                        "{payee}"
                    }
                } else {
                    "{other}"
                }
            }
            "إلى" | "الى" if kind == "income" => {
                reference = true;
                "{ref}"
            }
            "at" | "merchant" | "payee" | "من" | "لدى" | "جهة" | "from" | "beneficiary"
            | "المستفيد" | "إلى" | "to" => {
                payee = true;
                "{payee}"
            }
            "al fursan infinite card"
            | "al fursan card"
            | "card"
            | "credit card"
            | "visa card"
            | "mastercard"
            | "mada card"
            | "mada"
            | "debit card"
            | "account"
            | "بطاقة"
            | "بطاقة فيزا"
            | "مدى أثير"
            | "مدى اثير"
            | "حساب"
            | "مدى"
            | "فيزا" => {
                reference = true;
                "{ref}"
            }
            "عبر" | "الرسوم" if kind == "transfer" => "{any}",
            "رقم حسابك" | "في حسابك" | "الى حسابك" | "إلى حسابك" if kind == "income" =>
            {
                reference = true;
                "{ref}"
            }
            "balance"
            | "available balance"
            | "الرصيد"
            | "الرصيد المتبقي"
            | "المتبقي"
            | "available"
            | "country"
            | "الدولة"
            | "fees and vat"
            | "exchange rate"
            | "سعر الصرف"
            | "الرسوم والضريبة" => "{any}",
            "on" | "date" | "في" | "بتاريخ" | "التاريخ" => {
                let day = v.split_whitespace().next()?;
                let sep = day.chars().find(|c| matches!(c, '-' | '/' | '.'))?;
                let parts: Vec<_> = day.split(sep).map(|p| p.chars().count()).collect();
                let order = match parts.as_slice() {
                    [4, _, _] => "yyyy-mm-dd",
                    [_, _, 4] => "dd-mm-yyyy",
                    [_, _, 2] => "dd-mm-yy",
                    _ => return None,
                };
                let order = order.replace('-', &sep.to_string());
                let time = if v.len() > day.len() { " {time}" } else { "" };
                pattern.push(format!("{label}: {{date:{order}}}{time}"));
                continue;
            }
            _ => return None,
        };
        pattern.push(format!("{label}: {slot}"));
    }
    // A total without its original currency and amount may be a balance.
    if !pattern.iter().any(|s| s.contains("{amount}")) {
        return None;
    }
    let mut t = format(m, pattern, kind, sign, pending);
    if !payee {
        t.payee = Some(title.clone())
    }
    let mut item = read(b, m, &t, Some(names))?;
    // International purchases may quote both the base price and the final
    // total in the budget currency. The final total already includes fees.
    if t.lines.iter().any(|l| l.contains("{total}")) {
        let tx = item.transaction.as_mut()?;
        if tx.currency == b.currency {
            let total = formats::compile(&t).ok()?.read(&m.body)?.total?;
            let signed = if sign == "-" {
                format!("-{}", formats::decimal(&total, &b.currency))
            } else {
                formats::decimal(&total, &b.currency)
            };
            tx.amount = Some(signed);
            item.unsure.push("amount".into());
            if !checked(b, m, &item) {
                return None;
            }
        }
    }
    if !payee {
        item.unsure.push("payee".into());
    }
    if !reference && kind == "transfer" {
        return None;
    }
    if kind == "transfer" {
        item.unsure.push("kind".into());
    }
    item.template = None;
    Some(item)
}

fn builtin(b: &Budget, m: &Message, names: &Names) -> Option<Item> {
    if m.body.len() > 4096 || m.body.contains(['{', '}']) {
        return None;
    }
    let body = lines(&m.body);
    if body.len() > 1 {
        return labelled(b, m, &body, names);
    }
    // One-line alerts must consume the entire text. Don't absorb additional
    // financial fields or a failed payment into the merchant name.
    for (pattern, kind, sign) in [
        ("Purchase of {currency} {amount} at {payee}", "expense", "-"),
        (
            "Card {ref} spent {currency} {amount} at {payee}",
            "expense",
            "-",
        ),
        ("Paid {currency} {amount} to {payee}", "expense", "-"),
        ("Refund of {currency} {amount} from {payee}", "refund", "+"),
        ("Received {currency} {amount} from {payee}", "income", "+"),
        ("شراء {amount} {currency} من {payee}", "expense", "-"),
        ("شراء بمبلغ {amount} {currency} لدى {payee}", "expense", "-"),
        ("تم إيداع {amount} {currency} من {payee}", "income", "+"),
    ] {
        if let Some(mut item) = read(
            b,
            m,
            &format(m, vec![pattern.into()], kind, sign, false),
            Some(names),
        ) {
            let raw = item.raw.as_deref()?;
            if raw.len() > 96
                || raw.contains([':', ';', '/'])
                || raw.chars().filter(|c| formats::digit(*c).is_some()).count() > 3
            {
                return None;
            }
            item.template = None;
            return Some(item);
        }
    }
    None
}

fn risk(text: &str) -> bool {
    [
        "declined",
        "failed",
        "rejected",
        "cancelled",
        "canceled",
        "reversed",
        "insufficient",
        "unsuccessful",
        "not completed",
        "مرفوض",
        "لم تتم",
        "لم يتم",
        "رصيد غير كاف",
        "ملغي",
        "فشلت",
        "تم رفض",
        "إلغاء",
        "verification code",
        "otp",
        "رمز التحقق",
        "لا تشارك",
    ]
    .iter()
    .any(|s| text.contains(s))
}

// Recognize narrowly specified non-financial receipts. A second event
// or an amount is a reason to put the text back in review.
fn notice(lower: &str) -> Option<&'static str> {
    if [
        "sar",
        "amount",
        "purchase",
        "transaction",
        "transfer",
        "مبلغ",
        "شراء",
        "خصم",
        "ريال",
        "حوالة",
        "إيداع",
        "ايداع",
    ]
    .iter()
    .any(|word| lower.contains(word))
        || !formats::amounts(lower).is_empty()
    {
        return None;
    }
    let rows = lines(lower);
    match rows.as_slice() {
        [heading, details]
            if matches!(
                heading.trim_end_matches([' ', ':']),
                "إشعار" | "اشعار" | "notification"
            ) && [
                "تم تسجيل الدخول",
                "you have logged in",
                "you have successfully logged in",
                "successful login",
                "a successful login",
                "you logged in",
            ]
            .iter()
            .any(|p| details.starts_with(p)) =>
        {
            Some("security")
        }
        [title, miles, card]
            if title.starts_with("the earned miles ")
                && miles.starts_with("number of earned miles ")
                && card.contains("card") =>
        {
            Some("rewards")
        }
        _ => None,
    }
}

/// Keep local outcomes in the existing settled lane so the assistant can
/// neither see nor reclassify those messages. An explicit second reading with
/// a note can recheck money, but never sends a detected verification code.
pub fn plan(
    b: &Budget,
    messages: &[Message],
    templates: &[Template],
    payees: &[Payee],
    trusted: &HashSet<String>,
    again: bool,
) -> Lanes {
    let names = Names::new(b, payees);
    let old = formats::with_names(b, messages, templates, trusted, &names);
    let mut out = Lanes {
        conflicts: old.conflicts,
        ..Default::default()
    };
    let mut candidates = vec![None; messages.len()];
    for (i, item) in old.review.into_iter().chain(old.junk) {
        candidates[i] = Some(item);
    }
    for (i, m) in messages.iter().enumerate() {
        let lower = m.body.to_lowercase();
        if formats::looks_like_code(&m.body) {
            out.junk.push((i, skip(m, "code")));
            continue;
        }
        if let Some(reason) = notice(&lower) {
            out.junk.push((i, skip(m, reason)));
            continue;
        }
        if candidates[i]
            .as_ref()
            .is_some_and(|x| x.skip.as_deref() == Some("code"))
            || lower.contains("otp")
            || lower.contains("verification code")
            || lower.contains("رمز التحقق")
            || lower.contains("لا تشارك")
        {
            out.junk.push((i, waiting(m)));
            continue;
        }
        if risk(&lower) {
            out.read.push(i);
            continue;
        }
        let candidate = candidates[i]
            .take()
            .filter(|v| checked(b, m, v) && consistent(b, m, v));
        // A bank code or failed payment is never a training example. A
        // template that wasn't verified cannot authorize an unattended skip.
        if let Some(item) = candidate {
            if !again
                && (item.kept
                    || item
                        .template
                        .as_ref()
                        .is_some_and(|id| id.starts_with("device:")))
            {
                out.junk.push((i, Item { kept: true, ..item }))
            } else {
                out.review.push((i, item))
            }
            continue;
        }
        if !again {
            if let Some(item) = builtin(b, m, &names).filter(|item| consistent(b, m, item)) {
                if item.unsure.is_empty()
                    && item
                        .transaction
                        .as_ref()
                        .is_some_and(|t| t.amount.is_some() && t.currency == b.currency)
                {
                    out.junk.push((i, item))
                } else {
                    out.review.push((
                        i,
                        Item {
                            kept: false,
                            ..item
                        },
                    ))
                }
                continue;
            }
        }
        out.read.push(i)
    }
    out
}

pub fn offline(b: &Budget, messages: &[Message], lanes: Lanes) -> Result<Analysis, String> {
    let mut items = lanes.junk;
    for (i, item) in lanes.review {
        // A tentative skip is not authority to discard a message.
        let mut item = if item.transaction.is_some() {
            item
        } else {
            waiting(&messages[i])
        };
        item.kept = true;
        items.push((i, item));
    }
    items.extend(lanes.read.into_iter().map(|i| (i, waiting(&messages[i]))));
    items.sort_by_key(|v| v.0);
    let analysis = Analysis {
        items: items.into_iter().map(|v| v.1).collect(),
    };
    sms_import::validate_analysis(b, messages, &analysis)?;
    sms_import::validate_amounts(b, messages, &analysis).map_err(|e| e.1)?;
    Ok(analysis)
}

/// Learn a complete sender-scoped pattern only when the reviewed expense or
/// income provides both slots unambiguously. Prove it by replay before saving.
/// Never turn unrelated numbers, customer identifiers or codes into literals.
pub fn teach(b: &Budget, m: &Message, t: &Transaction) -> Option<Template> {
    if !matches!(t.kind.as_str(), "expense" | "income")
        || t.currency != b.currency
        || !t.splits.is_empty()
        || t.transfer_account_id.is_some()
        || t.date != m.received_date
        || risk(&m.body.to_lowercase())
        || formats::looks_like_code(&m.body)
        || m.body.contains(['{', '}'])
        || m.body.len() > 1200
    {
        return None;
    }
    let cents = sms_import::cents(t.amount.as_deref()?).ok()?;
    if cents == 0
        || cents == i64::MIN
        || (cents < 0) != (t.kind == "expense")
        || t.payee.chars().count() < 3
        || m.body.matches(&t.payee).count() != 1
    {
        return None;
    }
    let text = m.body.replacen(&t.payee, "{payee}", 1);
    let chars: Vec<_> = text.chars().collect();
    let numbers = formats::numbers(&chars);
    let [(a, z)] = numbers.as_slice() else {
        return None;
    };
    let n = chars[*a..*z].iter().collect::<String>();
    if sms_import::cents(&formats::decimal(&n, &b.currency)).ok()? != cents.abs() {
        return None;
    }
    let mut pattern = chars[..*a].iter().collect::<String>()
        + "{amount}"
        + &chars[*z..].iter().collect::<String>();
    if !formats::amounts(&text)
        .iter()
        .any(|s| sms_import::cents(s).ok() == Some(cents.abs()))
        || !pattern.contains(&b.currency)
        || pattern.matches(&b.currency).count() != 1
    {
        return None;
    }
    pattern = pattern.replace(&b.currency, "{currency}");
    if pattern.chars().any(|c| formats::digit(c).is_some())
        || pattern.lines().any(|l| l.trim_start().starts_with('?'))
    {
        return None;
    }
    let f = format(
        m,
        lines(&pattern),
        &t.kind,
        if cents < 0 { "-" } else { "+" },
        false,
    );
    let proof = read(b, m, &f, None)?;
    if !consistent(b, m, &proof) {
        return None;
    }
    let replay = proof.transaction?;
    (replay.payee == t.payee
        && replay.date == t.date
        && replay
            .amount
            .as_deref()
            .and_then(|s| sms_import::cents(s).ok())
            == Some(cents))
    .then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn budget() -> Budget {
        let mut b = crate::test_support::sample();
        b.currency = "SAR".into();
        b
    }
    fn alert(i: usize, body: &str) -> Message {
        Message {
            id: format!("sms:{i}"),
            sender: "Example".into(),
            received_date: "2026-11-20".into(),
            received_time: "10:20".into(),
            body: body.into(),
        }
    }
    fn resolve(texts: &[&str], patterns: &[Template]) -> Vec<Item> {
        let b = budget();
        let rows = texts
            .iter()
            .enumerate()
            .map(|(i, s)| alert(i, s))
            .collect::<Vec<_>>();
        let lanes = plan(&b, &rows, patterns, &[], &HashSet::new(), false);
        offline(&b, &rows, lanes).unwrap().items
    }
    #[test]
    fn evidence_overrides_an_assistant_or_a_stale_template() {
        let b = budget();
        let body = "Purchase\nAmount: SAR 15\nBalance: SAR 999\nAt: Cafe";
        let mut analysis = Analysis {
            items: resolve(&[body, body, body], &[]),
        };
        let rows = (0..3).map(|i| alert(i, body)).collect::<Vec<_>>();
        let t = analysis.items[0].transaction.as_mut().unwrap();
        t.amount = Some("15".into());
        t.kind = "refund".into();
        analysis.items[1].transaction.as_mut().unwrap().amount = Some("-999".into());
        assert_eq!(guard(&b, &rows, &mut analysis), HashSet::from([0, 1]));
        assert_eq!(analysis.items[0].disposition, "unclear");
        assert!(analysis.items[1].transaction.is_none());
        assert_eq!(analysis.items[2].disposition, "transaction");
        sms_import::validate_analysis(&b, &rows, &analysis).unwrap();
    }
    #[test]
    fn labels_and_signs_are_evidence_not_guesses() {
        let a=resolve(&["Online Purchase\nApple Pay\nVISA Card: *1234\nAmount: SAR 25.50\nBalance: SAR 999\nAt: Coffee\nOn: 19/11/26 10:00",
     "شراء-POS\nبـ: SAR ١٢.٣٠\nلدى: سوق\nمدى أثير: *1234\nفي: 20-11-26 10:20",
     "Refund of SAR 25.50 from Coffee","Salary deposit\nAmount: SAR 1200","Authorization hold\nAmount: SAR 11\nAt: Shop"],&[]);
        let t = |i: usize| a[i].transaction.as_ref().unwrap();
        assert_eq!(t(0).date, "2026-11-19");
        assert_eq!(t(0).account_ref.as_deref(), Some("*1234"));
        assert_eq!(t(0).amount.as_deref(), Some("-25.50"));
        assert_eq!(
            sms_import::cents(t(1).amount.as_deref().unwrap()).unwrap(),
            -1230
        );
        assert_eq!(t(2).kind, "refund");
        assert_eq!(t(3).kind, "income");
        assert_eq!(a[4].disposition, "pending");
    }
    #[test]
    fn total_includes_fees_and_no_exchange_rate_is_invented() {
        let rows = resolve(
            &[
                "International Purchase\nAmount: USD 10\nFees and VAT: SAR 1.5\nTotal amount: SAR 39\nAt: Shop",
                "International Purchase\nAmount: USD 10\nAt: Shop",
                "International Purchase\nAmount: SAR 37.5\nTotal amount: SAR 39\nAt: Shop",
            ],
            &[],
        );
        assert_eq!(
            rows.iter()
                .map(|r| r.transaction.as_ref().unwrap().amount.as_deref())
                .collect::<Vec<_>>(),
            [Some("-39"), None, Some("-39")]
        );
    }
    #[test]
    fn uncertainty_survives_and_codes_never_enter_the_assistant_lanes() {
        let b = budget();
        let rows = [
            "OTP: 112233 for purchase SAR 100",
            "Purchase of SAR 30 at Cafe declined",
            "Purchase\nBalance: SAR 200\nAt: Shop",
            "Purchase\nAmount: SAR 3\nAmount: SAR 9\nAt: Shop",
            "Unknown receipt",
            "Online Purchase\nAmount: SAR 50\nAt: Shop",
            "Notification\nYou have logged in successfully",
            "إشعار\nتم تسجيل الدخول من تطبيق البنك",
            "The earned miles have been credited\nNumber of earned miles 23\nVISA Card",
            "Notification\nYou have logged in and purchased SAR 50",
        ]
        .iter()
        .enumerate()
        .map(|(i, s)| alert(i, s))
        .collect::<Vec<_>>();
        let lanes = plan(&b, &rows, &[], &[], &HashSet::new(), false);
        assert_eq!(
            lanes.of(rows.len()),
            ["junk", "read", "read", "read", "read", "junk", "junk", "junk", "junk", "read"]
        );
        let items = offline(&b, &rows, lanes).unwrap().items;
        for (i, item) in items.iter().enumerate() {
            assert_eq!(item.source_ids, [rows[i].id.clone()]);
        }
        assert_eq!(items[0].skip.as_deref(), Some("code"));
        for i in [1, 2, 3, 4, 9] {
            assert_eq!(items[i].disposition, "unclear");
            assert!(items[i].transaction.is_none());
        }
        assert_eq!(
            plan(&b, &rows, &[], &[], &HashSet::new(), true).of(rows.len())[0],
            "junk"
        );
    }
    #[test]
    fn correction_is_replayed_and_scoped_to_one_sender() {
        let b = budget();
        let mut t = resolve(&["Purchase of SAR 3 at Cafe"], &[])
            .remove(0)
            .transaction
            .unwrap();
        let msg = alert(1, "You spent SAR 3 at Cafe");
        let f = teach(&b, &msg, &t).unwrap();
        assert!(!f.lines[0].contains("Cafe"));
        let restored: Template = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        let mut other = alert(2, "You spent SAR 15 at Market");
        other.sender = "Another".into();
        let rows = [alert(1, "You spent SAR 15 at Market"), other];
        let lanes = plan(&b, &rows, &[restored], &[], &HashSet::new(), false);
        let a = offline(&b, &rows, lanes).unwrap();
        assert_eq!(a.items[0].transaction.as_ref().unwrap().payee, "Market");
        assert_eq!(a.items[1].disposition, "unclear");
        assert!(teach(&b, &alert(1, "Card 0123 spent SAR 3 at Cafe"), &t).is_none());
        t.amount = Some("-5".into());
        assert!(teach(&b, &msg, &t).is_none());
    }
}
