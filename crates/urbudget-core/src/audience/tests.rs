use super::*;
use crate::domain::Transaction;
use serde_json::json;

fn ledger() -> Budget {
    Budget { transactions: vec![crate::test_support::purchase()], ..crate::test_support::sample() }
}
#[test]
fn personal_fields_cannot_be_promoted_by_an_unrelated_shared_record() {
    let mut budget = ledger();
    budget.extra.insert("futureBudget".into(), json!("my data"));
    budget.transactions[0].extra.insert("futurePrivate".into(), json!("my note"));
    budget.categories[0].extra.insert(crate::snooze::KEY.into(), json!({"2027-01":true}));
    let mut view = View::default();
    let own = view.personal(&budget);
    let mut wire = view.shared(&budget).into_owned();
    assert_eq!(wire.categories[0].extra[crate::snooze::KEY]["2027-01"], true);
    for name in ["futurePrivate", "futureBudget", "futureShared"] {
        wire.accounts[0].extra.insert(name.into(), json!(1));
    }
    view.learn(&wire);
    view.learn_shared(&wire, &own);
    let local = join(view.shared(&wire).into_owned(), &own);
    assert_eq!(local.transactions[0].extra["futurePrivate"], "my note");
    assert_eq!(local.extra["futureBudget"], "my data");
    let sent = view.shared(&local);
    assert!(sent.transactions[0].extra.get("futurePrivate").is_none());
    assert!(sent.extra.get("futureBudget").is_none());
    assert_eq!(sent.accounts[0].extra["futureShared"], 1);
}

fn full() -> Budget {
    let mut b = ledger();
    b.extra.insert("assistantNotes".into(), json!(["Never touch the holiday money"]));
    b.extra.insert("smsImportedMessageIds".into(), json!(["sms:1", "sms:2"]));
    b.extra.insert("sourceExport".into(), json!({"data": {}}));
    b.extra.insert("ynabMonths".into(), json!([{"month": "2026-12", "note": "Gifts this month"}]));
    b.extra.insert("freshStartHistory".into(), json!({"loanPeriods": [{"accountId": "loan"}]}));
    b.accounts[0].extra.insert("simplefin".into(), json!({"id": "bank-1"}));
    b.accounts[0].extra.insert("note".into(), json!("Joint account"));
    let t = &mut b.transactions[0];
    t.extra.insert("importedPayee".into(), json!("AMZN Mktp US*2K4"));
    t.extra.insert("bankImportIds".into(), json!(["hash"]));
    t.extra.insert("bankImportRows".into(), json!({"hash": "row"}));
    t.extra.insert("transferSource".into(), json!({"memo": "Rent", "import_id": "YNAB:1"}));
    t.splits[0].extra.insert("source".into(), json!({"id": "s"}));
    t.splits[0].extra.insert("memo".into(), json!("Half"));
    let mut template = t.clone();
    template.id = "template".into();
    b.extra.insert("schedules".into(), json!([{"id": "rent", "anchorDate": "2026-12-01", "nextDate": "2027-01-01",
        "frequency": "monthly", "paused": false, "transaction": template}]));
    b
}
fn synced(mut b: Budget) -> Budget {
    for key in DEVICE { b.extra.remove(*key); }
    b
}

#[test]
fn the_two_halves_make_the_budget_again() {
    let (view, b) = (View::default(), full());
    let shared = view.shared(&b).into_owned();
    let personal = view.personal(&b);
    assert_eq!(join(shared.clone(), &personal), synced(b.clone()));
    // Nothing is in both halves, and joining again changes nothing.
    assert!(matches!(view.shared(&shared), Cow::Borrowed(_)));
    assert!(view.personal(&shared).is_empty());
    assert_eq!(join(join(shared, &personal), &personal), synced(b));
}

#[test]
fn others_see_the_ledger_and_not_the_person() {
    let view = View::default();
    let b = full();
    let mut b = b;
    b.extra.insert("payees".into(), json!([{"id": "p", "name": "Corner shop", "deleted": false, "bankAlias": "CRNR 0042"}]));
    b.extra["ynabMonths"][0]["age_of_money"] = json!("row-of-the-import");
    assert_eq!(join(view.shared(&b).into_owned(), &view.personal(&b)), synced(b.clone()));
    let sent = serde_json::to_string(&view.shared(&b)).unwrap();
    for own in ["CRNR 0042", "row-of-the-import", "holiday", "sms:1", "bank-1", "AMZN", "YNAB:1", "sourceExport"] {
        assert!(!sent.contains(own), "{own} was sent");
    }
    for ledger in ["Corner shop", "Gifts this month", "Joint account", "loanPeriods", "bankImportRows", "\"Rent\"", "\"Half\""] {
        assert!(sent.contains(ledger), "{ledger} was left out");
    }
}

#[test]
fn a_newer_apps_field_is_passed_on_only_if_it_was_sent() {
    let mut b = ledger();
    b.extra.insert("fromTheFuture".into(), json!(1));
    b.transactions[0].extra.insert("alsoNew".into(), json!({"a": 1}));
    let mut view = View::default();
    assert!(!view.shared(&b).extra.contains_key("fromTheFuture"));
    assert_eq!(view.personal(&b).len(), 2);
    view.learn(&b);
    assert!(matches!(view.shared(&b), Cow::Borrowed(_)));
    assert!(view.personal(&b).is_empty());
}

#[test]
fn paths_follow_the_same_table() {
    let view = View::default();
    for path in ["name", "transactions/t1", "transactions/t1/payee", "transactions/t1/splits/lg-1/memo",
        "transactions/t1/~evidence/\"source\"", "transactions/~order", "assignments/2026-12/food", "extras/schedules/rent/transaction/splits/lg/memo",
        "extras/schedules/~order", "transactions/t1/transferSource/memo", "extras/ynabMonths/2026-12/note"] {
        assert!(view.shows_path(path), "{path}");
    }
    for path in ["bankLinks/a1", "transactions/t1/importedPayee", "transactions/t1/splits/lg-1/source", "accounts/a1/simplefin/id",
        "extras/assistantNotes", "extras/schedules/rent/transaction/importedPayee", "extras/schedules/rent/transaction/splits/lg/source",
        "transactions/t1/transferSource/import_id", "extras/somethingNew"] {
        assert!(!view.shows_path(path), "{path}");
    }
}

#[test]
fn own_fields_wait_for_their_record_and_leave_with_it() {
    let view = View::default();
    let base = full();
    let known = {
        let mut known = view.personal(&base);
        known.insert("t/not-here-yet".into(), json!({"importedPayee": "NEW SHOP"}));
        known
    };
    // Nothing changed: the entry for a transaction another device has just made stays.
    assert_eq!(settle(&view, &known, &base, &base), known);
    // The transaction arrives and gets its own fields.
    let mut arrived = view.shared(&base).into_owned();
    arrived.transactions.push(Transaction { id: "not-here-yet".into(), ..crate::test_support::purchase() });
    let joined = join(arrived, &known);
    assert_eq!(joined.transactions.last().unwrap().extra["importedPayee"], "NEW SHOP");
    // Deleting it, or clearing a field, takes the entry away.
    let next = settle(&view, &known, &joined, &base);
    assert!(!next.contains_key("t/not-here-yet"));
    let mut cleared = base.clone();
    cleared.accounts[0].extra.remove("simplefin");
    cleared.extra.remove("assistantNotes");
    let next = settle(&view, &known, &base, &cleared);
    assert!(!next.contains_key("b/assistantNotes") && !next.keys().any(|k| k.starts_with("a/")));
}

// A separate `mod tests;` has no inline fixtures. Keep scanning the code after
// that declaration. Match lines independently of checkout EOLs and indentation.
fn before_inline_tests(source: &str) -> &str {
    let mut lines = source.split_inclusive('\n').peekable();
    let mut offset = 0;
    while let Some(line) = lines.next() {
        if line.trim() == "#[cfg(test)]"
            && lines.peek().is_some_and(|next| {
                let declaration = next.trim_start();
                declaration.starts_with("mod ") && !declaration.contains(';')
            })
        {
            return &source[..offset];
        }
        offset += line.len();
    }
    source
}

#[test]
fn audience_scan_keeps_production_fields_on_both_checkout_line_endings() {
    for newline in ["\n", "\r\n"] {
        let production = ["#[cfg(test)]", "mod tests;", "item.extra.get(\"field\");", ""].join(newline);
        for indent in ["", "    "] {
            let source = format!("{production}{indent}#[cfg(test)]{newline}{indent}mod fixtures {{{newline}    item.extra.get(\"fake\");{newline}}}");
            assert_eq!(before_inline_tests(&source), production);
        }
    }
}

/// Reads the engine's source for the names of record fields. A field that isn't in the table
/// would be kept from the others without anyone having decided so.
#[test]
fn every_field_the_engine_names_has_an_audience() {
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() { if name != "test_support" { sources(&path, out); } }
            else if name.ends_with(".rs") && !name.contains("test") && !path.components().any(|c| c.as_os_str() == "tests") { out.push(path); }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for dir in ["urbudget-core/src", "urbudget-services/src"] { sources(&root.join(dir), &mut files); }
    let mut unknown = BTreeSet::new();
    let mut found = 0;
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let text = before_inline_tests(&text);
        for part in text.split(".extra").skip(1) {
            let part = part.trim_start();
            let rest = [".get(\"", ".get_mut(\"", ".insert(\"", ".remove(\"", ".contains_key(\"", ".entry(\"", "[\""]
                .iter().find_map(|call| part.strip_prefix(call));
            let Some(name) = rest.and_then(|rest| rest.split('"').next()) else { continue };
            found += 1;
            // A payoff plan keeps unknown keys of its own (`loan_records`).
            if name != "futureKey" && audience(name).is_none() { unknown.insert(format!("{name} ({})", path.file_name().unwrap().to_string_lossy())); }
        }
    }
    assert!(found > 300, "the scan found only {found} fields");
    assert!(unknown.is_empty(), "Say in `audience` who these fields are for: {unknown:?}");
    // The ones named through a constant.
    use crate::*;
    for name in [ahead::INCOME_CHANGES, reconciled::SETTING, split_identity::LEG, target_changes::KEY, snooze::KEY, subcategories::KEY,
        subcategories::REFERENCE, forecast_treatment::KEY, investments::KEY, deposits::KEY, savings::KEY, reimburse::LINK, reimburse::NEW_DEPOSIT,
        posting_facts::KEY, posting_facts::WAITING, posting_facts::SOURCE_GENERATION, posting_facts::DESTINATION_GENERATION,
        payee_rules::KEEP_CATEGORY, loan_records::keys::LOANS, loan_records::keys::PAYOFF_PLAN, loan_records::keys::PERIOD_ADJUSTMENTS,
        loan_records::keys::LOAN_ALLOCATIONS, loan_records::keys::LOAN_CHARGE, loan_records::keys::LOAN_PERIODS,
        loan_records::keys::LOAN_PAUSE_REASON, loan_records::keys::LOAN_ACCOUNT_IDS] {
        assert!(audience(name).is_some(), "{name}");
    }
}

#[test]
fn loan_history_and_bank_matches_survive_without_nested_credentials_or_stale_amounts() {
    let mut b = full();
    b.transactions[0].extra.insert("bankImportMatches".into(), json!({"cash":"matched"}));
    b.extra.insert("freshStartHistory".into(), json!({"loanPeriods":[
        {"id":"one","amount":42,"extension":{"accessToken":"private","frequency":3}},
        {"id":"two","amount":75}
    ]}));
    let view = View::default();
    let mut shared = view.shared(&b).into_owned();
    assert!(!serde_json::to_string(&shared).unwrap().contains("private"));
    assert_eq!(shared.transactions[0].extra["bankImportMatches"]["cash"], "matched");
    let rows = shared.extra.get_mut("freshStartHistory").unwrap()["loanPeriods"].as_array_mut().unwrap();
    rows[0]["amount"] = json!(85);
    rows.reverse();
    let joined = join(shared, &view.personal(&b));
    let rows = &joined.extra["freshStartHistory"]["loanPeriods"];
    assert_eq!(rows[1]["amount"], 85);
    assert_eq!(rows[1]["extension"]["accessToken"], "private");
    assert!(rows[0].get("extension").is_none());
}
