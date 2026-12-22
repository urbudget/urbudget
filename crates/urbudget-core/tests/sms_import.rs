mod common;

use urbudget_core::{
    bank_import::{self, Choice, Row},
    domain::{Budget, Cleared},
    sms_import,
};

fn file(id: &str, amount: &str) -> String {
    format!("Date,Payee,Memo,Amount,Id\n2026-10-24,Example shop,SMS,{amount},{id}\n")
}
fn row(b: &Budget, account: &str, csv: &str) -> Row {
    common::bank_rows(b, account, csv, "csv", "ymd", false)
        .unwrap()
        .remove(0)
}
fn choice(row: Row, matched: Option<String>) -> Choice {
    Choice {
        row,
        action: if matched.is_some() { "match" } else { "new" }.into(),
        match_id: matched,
    }
}

#[test]
fn sms_stays_uncleared_and_repeat_imports_keep_their_identity_after_corrections() {
    let b = common::budget("SAR");
    let csv = file("sms:example", "-12.34");
    let r = row(&b, "main", &csv);
    let b = sms_import::apply(b, "main", vec![choice(r, None)]).unwrap();
    assert_eq!(b.transactions.len(), 1);
    assert_eq!(b.transactions[0].status, Cleared::Uncleared);
    assert_eq!(b.transactions[0].amount, -1234);
    assert_eq!(b.transactions[0].extra["approved"], false);
    assert!(row(&b, "main", &csv).duplicate);
    assert!(row(&b, "main", &file("sms:example", "-13.00")).duplicate);
    assert!(!row(&b, "main", &file("sms:other-time", "-12.34")).duplicate);
}

#[test]
fn sms_matches_preserve_uncleared_cleared_and_reconciled_status() {
    for status in [Cleared::Uncleared, Cleared::Cleared, Cleared::Reconciled] {
        let b = common::budget("SAR");
        let r = row(&b, "main", &file("bank:existing", "-12.34"));
        let mut b = bank_import::apply(b, "main", vec![choice(r, None)]).unwrap();
        b.transactions[0].status = status;
        let r = row(&b, "main", &file("sms:new", "-12.34"));
        let id = b.transactions[0].id.clone();
        let b = sms_import::apply(b, "main", vec![choice(r, Some(id))]).unwrap();
        assert_eq!(b.transactions.len(), 1);
        assert_eq!(b.transactions[0].status, status);
        assert!(row(&b, "main", &file("sms:new", "-12.34")).duplicate);
    }
}

#[test]
fn sms_transfer_and_its_matched_other_side_stay_uncleared() {
    let mut b = common::budget("SAR");
    let mut savings = b.accounts[0].clone();
    savings.id = "savings".into();
    savings.name = "Savings".into();
    b.accounts.push(savings);
    let csv = "Date,Payee,Memo,Amount,Id,TransferAccountId\n2026-10-24,Transfer,SMS,-100,sms:out,savings\n";
    let r = row(&b, "main", csv);
    let b = sms_import::apply(b, "main", vec![choice(r, None)]).unwrap();
    assert_eq!(b.transactions[0].status, Cleared::Uncleared);
    assert_eq!(b.transactions[0].transfer_status, Some(Cleared::Uncleared));
    let r = row(&b, "savings", &file("sms:in", "100"));
    let id = b.transactions[0].id.clone();
    let b = sms_import::apply(b, "savings", vec![choice(r, Some(id))]).unwrap();
    assert_eq!(b.transactions.len(), 1);
    assert_eq!(b.transactions[0].transfer_status, Some(Cleared::Uncleared));
}

#[test]
fn an_invalid_later_choice_returns_no_partial_budget() {
    let b = common::budget("SAR");
    let good = row(&b, "main", &file("sms:good", "-1"));
    let bad = row(&b, "main", &file("sms:bad", "-2"));
    assert!(sms_import::apply(
        b,
        "main",
        vec![choice(good, None), choice(bad, Some("missing".into()))]
    )
    .is_err());
}

/// A text for a purchase a bank file already brought in is surely that transaction, and the review
/// files it as already there (`known`). On another day it may be the same amount again, one an
/// earlier text took is a second purchase, and two texts sure of the one transaction both still ask.
#[test]
fn a_text_for_a_purchase_the_budget_has_names_it_unless_it_could_be_another() {
    use serde_json::json;
    use sms_import::{Analysis, Message};
    let b = common::budget("SAR");
    let r = row(&b, "card", &file("bank:existing", "-12.34"));
    let b = bank_import::apply(b, "card", vec![choice(r, None)]).unwrap();
    let id = b.transactions[0].id.clone();
    let review = |b: &Budget, texts: &[(&str, &str)]| -> Vec<Option<String>> {
        let messages: Vec<Message> = texts.iter().map(|(id, date)| Message {
            id: (*id).into(), sender: "Bank".into(), received_date: (*date).into(), received_time: String::new(),
            body: "Purchase SAR 12.34 at Example shop card *1234".into(),
        }).collect();
        let items: Vec<_> = texts.iter().map(|(id, date)| json!({
            "sourceIds": [id], "disposition": "transaction", "skip": null, "note": "Purchase", "unsure": [],
            "evidence": [{"sourceId": id, "quote": "SAR 12.34"}],
            "transaction": {"date": date, "amount": "-12.34", "currency": "SAR", "writtenAmount": "12.34", "payee": "Example shop", "memo": "",
                "kind": "expense", "accountRef": "*1234", "otherRef": null, "categoryId": null, "accountId": "card", "transferAccountId": null}
        })).collect();
        let analysis: Analysis = serde_json::from_value(json!({"items": items})).unwrap();
        sms_import::preview(b, &messages, &analysis).unwrap().into_iter().map(|r| r.known).collect()
    };
    assert_eq!(review(&b, &[("sms:a", "2026-10-24")]), [Some(id.clone())]);
    assert_eq!(review(&b, &[("sms:a", "2026-10-26")]), [None]);
    assert_eq!(review(&b, &[("sms:a", "2026-10-24"), ("sms:b", "2026-10-24")]), [None, None]);
    // The text "sms:earlier", imported into the card, took it already (the import's ID for it).
    let mut taken = b.clone();
    taken.extra.insert("smsImportedMessageIds".into(), json!(["sms:earlier"]));
    taken.transactions[0].extra["bankImportIds"].as_array_mut().unwrap()
        .push(json!("bank:5df1d97bb416496bf74f6c926b501649419dea6d387197deba1c701345e464c5"));
    assert_eq!(review(&taken, &[("sms:a", "2026-10-24")]), [None]);
}
