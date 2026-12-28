//! The budget's own settings as the settings forms save them (`setBudgetSettings`): its name,
//! currency, date format, number format and the flag colours' names. Only what's given changes,
//! and keys another app keeps in `numberFormat` or `flagNames` stay. Also the accounts' links to
//! SimpleFIN bank accounts (`setBankLink`, `unlinkBank`).
//!
//! Moving the currency symbol with a new currency stays in the forms: it needs the platform's
//! currency symbols.
use serde_json::{json, Map, Value};

use crate::domain::{valid_text, Budget};
use crate::t;

/// The date formats the apps offer.
pub const DATE_FORMATS: [&str; 4] = ["iso", "dmy", "mdy", "dmmmy"];
/// The flag colours, in the order the apps list them.
pub const FLAG_COLOURS: [&str; 6] = ["red", "orange", "yellow", "green", "blue", "purple"];
/// The longest name a flag colour can have, in characters.
const FLAG_NAME_LENGTH: usize = 40;

fn invalid_format() -> String {
    t!("Choose one of the date and number formats offered.")
}

/// Applies `setBudgetSettings {name?, currency?, dateFormat?, numberFormat?: {decimal?, group?,
/// symbol?}, flagNames?: {colour: name}}`.
pub fn set(b: &mut Budget, action: &Value) -> Result<(), String> {
    let given = |key: &str| action.get(key).filter(|v| !v.is_null());
    if let Some(name) = given("name") {
        let name = name.as_str().map(str::trim).filter(|n| valid_text(n)).ok_or_else(|| t!("Invalid budget name or currency."))?;
        b.name = name.to_owned();
    }
    if let Some(currency) = given("currency") {
        let code = currency.as_str().filter(|c| crate::domain::currency_code(c))
            .ok_or_else(|| t!("Invalid budget name or currency."))?;
        b.currency = code.to_owned();
    }
    if let Some(format) = given("dateFormat") {
        let format = format.as_str().filter(|f| DATE_FORMATS.contains(f)).ok_or_else(invalid_format)?;
        b.extra.insert("dateFormat".into(), json!(format));
    }
    if let Some(format) = given("numberFormat") {
        set_number_format(b, format)?;
    }
    if let Some(names) = given("flagNames") {
        set_flag_names(b, names)?;
    }
    Ok(())
}

/// Merges the given parts of the number format into the saved one, keeping keys it doesn't name.
/// The thousands separator can't be the decimal mark.
pub(crate) fn set_number_format(b: &mut Budget, format: &Value) -> Result<(), String> {
    let given = format.as_object().ok_or_else(invalid_format)?;
    let mut saved = b.extra.get("numberFormat").and_then(Value::as_object).cloned().unwrap_or_default();
    for (key, value) in given {
        let allowed: &[&str] = match key.as_str() {
            "decimal" => &[".", ","],
            "group" => &[",", ".", " ", "'", ""],
            "symbol" => &["before", "after", "none"],
            _ => return Err(invalid_format()),
        };
        let text = value.as_str().filter(|text| allowed.contains(text)).ok_or_else(invalid_format)?;
        saved.insert(key.clone(), json!(text));
    }
    let mark = |key: &str, default: &str| saved.get(key).and_then(Value::as_str).unwrap_or(default).to_owned();
    if (given.contains_key("decimal") || given.contains_key("group")) && mark("decimal", ".") == mark("group", ",") {
        return Err(invalid_format());
    }
    b.extra.insert("numberFormat".into(), Value::Object(saved));
    Ok(())
}

/// Names the given flag colours, trimmed and cut to 40 characters; an empty name gives the
/// colour back its own. Without any names left, `flagNames` goes.
fn set_flag_names(b: &mut Budget, names: &Value) -> Result<(), String> {
    let given = names.as_object().ok_or_else(|| t!("Choose a flag colour to name."))?;
    let mut saved: Map<String, Value> = b.extra.get("flagNames").and_then(Value::as_object).cloned().unwrap_or_default();
    for (colour, name) in given {
        if !FLAG_COLOURS.contains(&colour.as_str()) {
            return Err(t!("Choose a flag colour to name."));
        }
        let name: String = match name {
            Value::Null => String::new(),
            Value::String(name) => name.trim().chars().take(FLAG_NAME_LENGTH).collect::<String>().trim_end().to_owned(),
            _ => return Err(t!("Choose a flag colour to name.")),
        };
        if name.is_empty() { saved.remove(colour); } else { saved.insert(colour.clone(), json!(name)); }
    }
    if saved.is_empty() {
        b.extra.remove("flagNames");
    } else {
        b.extra.insert("flagNames".into(), Value::Object(saved));
    }
    Ok(())
}

/// Links a budget account to a SimpleFIN account (`setBankLink {accountId, bankId, from,
/// flipSigns?, name?, org?}`): its downloads start on `from` and, with `flipSigns`, arrive with
/// their signs reversed. The account staying linked to the same bank account keeps the rest of its
/// link (its last sync), so the next download continues from there; any other budget account linked
/// to that bank account is unlinked, so each bank account fills one budget account. Whether `from`
/// is today or earlier and whether the currencies match stay with the forms, which know the day and
/// the bank account.
pub fn set_bank_link(b: &mut Budget, action: &Value) -> Result<(), String> {
    let text = |key: &str| action.get(key).and_then(Value::as_str);
    let account = text("accountId").ok_or_else(|| t!("Choose an account."))?;
    let bank = text("bankId").filter(|id| !id.is_empty()).ok_or_else(|| t!("Invalid bank identifiers"))?;
    let from = text("from").filter(|d| crate::domain::valid_date(d)).ok_or_else(|| t!("Invalid date"))?;
    let index = b.accounts.iter().position(|a| a.id == account && !a.archived).ok_or_else(|| t!("Choose an account."))?;
    if action["requireUnlinked"] == true && b.accounts.iter().any(|a| a.extra.get("simplefin").is_some_and(|l| l["id"] == bank)) {
        return Err(t!("Invalid bank identifiers"));
    }
    let mut link = b.accounts[index].extra.get("simplefin").filter(|l| l["id"] == bank)
        .and_then(Value::as_object).cloned().unwrap_or_default();
    // Persist the request in the budget. A crash or incomplete download must
    // not cancel a deliberate backfill. Only a successful import sets lastSync.
    if action["backfill"] == true { link.remove("lastSync"); }
    link.insert("id".into(), json!(bank));
    link.insert("from".into(), json!(from));
    if let Some(flip) = action.get("flipSigns").filter(|v| !v.is_null()) {
        link.insert("flipSigns".into(), json!(flip.as_bool().ok_or_else(|| t!("Invalid bank identifiers"))?));
    }
    for key in ["name", "org"] {
        if let Some(value) = text(key) { link.insert(key.into(), json!(value)); }
    }
    unlink_bank(b, bank);
    b.accounts[index].extra.insert("simplefin".into(), Value::Object(link));
    Ok(())
}

/// Unlinks every budget account linked to the SimpleFIN account `bank` (`unlinkBank`). Its
/// transactions stay.
pub fn unlink_bank(b: &mut Budget, bank: &str) {
    for a in &mut b.accounts {
        if a.extra.get("simplefin").is_some_and(|link| link["id"] == bank) {
            a.extra.remove("simplefin");
        }
    }
}

#[cfg(test)]
mod tests;
