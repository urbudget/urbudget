mod common;
use serde_json::{json, Value};
use urbudget_core::{domain::Cleared, sms_import::*};

fn messages() -> Vec<Message> {
    [
        "Purchase SAR 12.34 at Shop card *1234",
        "Refund SAR 3.50 at Shop card *5678",
    ]
    .iter()
    .enumerate()
    .map(|(i, body)| Message {
        id: format!("sms:{i}"),
        sender: "Bank".into(),
        received_date: "2026-10-31".into(),
        received_time: String::new(),
        body: body.to_string(),
    })
    .collect()
}
fn value() -> Value {
    json!({"items":[
        {"sourceIds":["sms:0"],"disposition":"transaction","skip":null,"note":"Purchase","evidence":[{"sourceId":"sms:0","quote":"SAR 12.34"}],"unsure":[],
         "transaction":{"date":"2026-10-31","amount":"-12.34","currency":"SAR","writtenAmount":"12.34","payee":"Shop","memo":"","kind":"expense","accountRef":"*1234","otherRef":null,"categoryId":null,"accountId":"main","transferAccountId":null}},
        {"sourceIds":["sms:1"],"disposition":"transaction","skip":null,"note":"Refund","evidence":[{"sourceId":"sms:1","quote":"Refund SAR 3.50"}],"unsure":[],
         "transaction":{"date":"2026-10-31","amount":"3.50","currency":"SAR","writtenAmount":"3.50","payee":"Shop","memo":"","kind":"refund","accountRef":"*5678","otherRef":null,"categoryId":null,"accountId":"card","transferAccountId":null}}
    ]})
}
fn analysis(v: Value) -> Analysis {
    serde_json::from_value(v).unwrap()
}
fn decisions() -> Vec<Decision> {
    (0..2)
        .map(|index| Decision {
            index,
            action: "new".into(),
            match_id: None,
            suggested: false,
            reviewed_subcategory: None,
        })
        .collect()
}

#[test]
fn two_accounts_commit_together_and_sources_survive_changed_amounts_and_accounts() {
    let b = common::budget("SAR");
    let a = analysis(value());
    let saved = apply_batch(b, &messages(), &a, decisions()).unwrap();
    assert_eq!(saved.transactions.len(), 2);
    assert!(saved
        .transactions
        .iter()
        .all(|t| t.status == Cleared::Uncleared));
    assert_eq!(saved.transactions[0].account_id, "main");
    assert_eq!(saved.transactions[1].account_id, "card");
    let mut retry = value();
    retry["items"][0]["transaction"]["accountId"] = json!("card");
    retry["items"][0]["transaction"]["amount"] = json!("-99.00");
    let retry = analysis(retry);
    assert!(preview(&saved, &messages(), &retry)
        .unwrap()
        .iter()
        .all(|r| r.row.duplicate));
    assert_eq!(
        apply_batch(saved, &messages(), &retry, decisions())
            .unwrap()
            .transactions
            .len(),
        2
    );
}
#[test]
fn omitted_repeated_and_fabricated_source_ids_are_rejected() {
    let b = common::budget("SAR");
    let mut v = value();
    v["items"].as_array_mut().unwrap().pop();
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
    for id in ["sms:0", "sms:invented"] {
        let mut v = value();
        v["items"][1]["sourceIds"] = json!([id]);
        assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
    }
}
#[test]
fn fabricated_evidence_and_mappings_and_invalid_money_cannot_reach_import() {
    let b = common::budget("SAR");
    for (key, bad) in [
        ("amount", "-1.001"),
        ("amount", "-1e3"),
        ("amount", "0"),
        ("amount", "99999999999999999999999999"),
        ("currency", "sar"),
        ("writtenAmount", "12,34"),
        ("writtenAmount", "-12.34"),
        ("date", "2026-02-30"),
        ("accountRef", "*9999"),
        ("otherRef", "*9999"),
        ("transferAccountId", "card"),
        ("accountId", "invented"),
        ("categoryId", "invented"),
        ("kind", "income"),
    ] {
        let mut v = value();
        v["items"][0]["transaction"][key] = json!(bad);
        assert!(
            apply_batch(b.clone(), &messages(), &analysis(v), decisions()).is_err(),
            "{key}={bad}"
        );
    }
    let mut v = value();
    v["items"][0]["evidence"][0]["quote"] = json!("SAR 999");
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
}
#[test]
fn every_nontransaction_has_a_disposition_and_cannot_smuggle_a_transaction() {
    let b = common::budget("SAR");
    for (disposition, skip) in [("ignore", json!("code")), ("unclear", Value::Null)] {
        let mut v = value();
        v["items"][1]["disposition"] = json!(disposition);
        v["items"][1]["skip"] = skip;
        assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_err());
        v["items"][1]["transaction"] = Value::Null;
        let a = analysis(v);
        assert!(validate_analysis(&b, &messages(), &a).is_ok());
        assert_eq!(preview(&b, &messages(), &a).unwrap().len(), 1);
        let saved = apply_batch(b.clone(), &messages(), &a, decisions()[..1].to_vec()).unwrap();
        assert_eq!(saved.transactions.len(), 1);
        assert_eq!(saved.extra["smsImportedMessageIds"], json!(["sms:0"]));
    }
    let mut v = value();
    v["items"][1]["disposition"] = json!("ignore");
    v["items"][1]["transaction"] = Value::Null;
    for skip in [Value::Null, json!("invented")] {
        v["items"][1]["skip"] = skip;
        assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_err());
    }
    let mut v = value();
    v["items"][0]["unsure"] = json!(["account"]);
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
}

#[test]
fn facts_without_an_account_wait_for_the_user_and_only_decided_items_import() {
    let b = common::budget("SAR");
    let mut v = value();
    // What the model returns: the facts and the card, never the account.
    v["items"][1]["transaction"]["accountId"] = Value::Null;
    let a = analysis(v);
    assert!(validate_analysis(&b, &messages(), &a).is_ok());
    assert!(importable(&a.items[1]).is_none());
    assert_eq!(preview(&b, &messages(), &a).unwrap().iter().map(|r| r.index).collect::<Vec<_>>(), vec![0]);
    assert!(apply_batch(b.clone(), &messages(), &a, decisions()).is_err());
    let saved = apply_batch(b.clone(), &messages(), &a, decisions()[..1].to_vec()).unwrap();
    assert_eq!(saved.transactions.len(), 1);
    assert_eq!(saved.extra["smsImportedMessageIds"], json!(["sms:0"]));
    assert!(apply_batch(b, &messages(), &a, vec![]).is_err());
}

#[test]
fn a_foreign_amount_waits_for_the_billed_amount_and_a_home_amount_cannot() {
    let b = common::budget("SAR");
    let mut v = value();
    v["items"][0]["transaction"]["currency"] = json!("EUR");
    v["items"][0]["transaction"]["writtenAmount"] = json!("42.000");
    v["items"][0]["transaction"]["amount"] = Value::Null;
    let a = analysis(v.clone());
    assert!(validate_analysis(&b, &messages(), &a).is_ok());
    assert!(importable(&a.items[0]).is_none());
    v["items"][0]["transaction"]["currency"] = json!("SAR");
    assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_err());
    v["items"][0]["transaction"]["currency"] = json!("EUR");
    v["items"][0]["transaction"]["amount"] = json!("-171.50");
    assert_eq!(apply_batch(b, &messages(), &analysis(v), decisions()).unwrap().transactions[0].amount, -17150);
}

#[test]
fn a_pending_hold_imports_only_when_chosen() {
    let b = common::budget("SAR");
    let mut v = value();
    v["items"][0]["disposition"] = json!("pending");
    let a = analysis(v.clone());
    assert_eq!(preview(&b, &messages(), &a).unwrap().len(), 2);
    let saved = apply_batch(b.clone(), &messages(), &a, decisions()[1..].to_vec()).unwrap();
    assert_eq!(saved.extra["smsImportedMessageIds"], json!(["sms:1"]));
    v["items"][0]["transaction"] = Value::Null;
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
}

#[test]
fn transfers_take_no_category_and_other_kinds_take_no_transfer_account() {
    let mut b = common::budget("SAR");
    b.categories.push(urbudget_core::domain::Category {
        id: "shopping".into(),
        name: "Shopping".into(),
        group: "Spending".into(),
        target: 0,
        extra: Default::default(),
    });
    let mut v = value();
    v["items"][0]["transaction"]["kind"] = json!("transfer");
    v["items"][0]["transaction"]["categoryId"] = json!("shopping");
    assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_err());
    v["items"][0]["transaction"]["categoryId"] = Value::Null;
    // A transfer whose other side isn't chosen yet waits.
    assert!(importable(&analysis(v.clone()).items[0]).is_none());
    v["items"][0]["transaction"]["transferAccountId"] = json!("main");
    assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_err());
    v["items"][0]["transaction"]["transferAccountId"] = json!("card");
    assert!(importable(&analysis(v.clone()).items[0]).is_some());
    // The model may name a transfer's other account, and only a transfer's: the phone resolves the name.
    v["items"][0]["transaction"]["otherAccount"] = json!("Card");
    assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_ok());
    v["items"][1]["transaction"]["otherAccount"] = json!("Card");
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
}

#[test]
fn a_balance_is_a_plain_number_or_nothing() {
    let b = common::budget("SAR");
    let mut v = value();
    for (balance, ok) in [("9120.40", true), ("-12.50", true), ("0", true), ("9,120.40", false), ("SAR 9120", false), ("", false)] {
        v["items"][0]["transaction"]["balance"] = json!(balance);
        assert_eq!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_ok(), ok, "{balance}");
    }
    v["items"][0]["transaction"]["balance"] = Value::Null;
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_ok());
}

#[test]
fn a_review_holds_a_phones_history_and_a_request_up_to_a_thousand_texts() {
    let b = common::budget("SAR");
    let many = |n: usize| -> Vec<Message> {
        (0..n).map(|i| Message { id: format!("sms:{i}"), sender: "Bank".into(), received_date: "2026-10-31".into(), received_time: "09:30".into(), body: format!("Your code is {i:04}") }).collect()
    };
    // A skipped message is said by its skip code: no note or quote needed.
    let codes = |n: usize| analysis(json!({"items": (0..n).map(|i| json!({"sourceIds":[format!("sms:{i}")],"disposition":"ignore","skip":"code","note":"",
        "evidence":[],"transaction":null,"unsure":[]})).collect::<Vec<_>>()}));
    // Most of a request's texts may be read on the phone or only reviewed; the service caps the full reads.
    assert!(validate_messages(&many(1_000)).is_ok());
    assert!(validate_messages(&many(1_001)).is_err());
    assert!(validate_analysis(&b, &many(3000), &codes(3000)).is_ok());
    assert!(preview(&b, &many(3000), &codes(3000)).unwrap().is_empty());
    assert!(validate_analysis(&b, &many(10_001), &codes(10_001)).is_err());
    let mut late = many(1);
    late[0].received_time = "25:99".into();
    assert!(validate_messages(&late).is_err());
}

#[test]
fn money_needs_its_messages_words_and_an_unclear_message_needs_a_note() {
    let b = common::budget("SAR");
    let mut v = value();
    v["items"][0]["evidence"] = json!([]);
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
    let mut v = value();
    v["items"][0] = json!({"sourceIds":["sms:0"],"disposition":"unclear","skip":null,"note":"","evidence":[],"transaction":null,"unsure":[]});
    assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_err());
    v["items"][0]["note"] = json!("Two purchases in one text");
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_ok());
}

#[test]
fn a_category_with_no_payment_account_is_a_spending_category() {
    // A budget brought over from YNAB writes "paymentAccountId": null on every ordinary category.
    let mut b = common::budget("SAR");
    for (id, payment) in [("groceries", Value::Null), ("visa-payment", json!("card"))] {
        b.categories.push(urbudget_core::domain::Category {
            id: id.into(),
            name: id.into(),
            group: "Spending".into(),
            target: 0,
            extra: json!({ "paymentAccountId": payment }).as_object().unwrap().clone(),
        });
    }
    let mut v = value();
    v["items"][0]["transaction"]["categoryId"] = json!("groceries");
    assert!(validate_analysis(&b, &messages(), &analysis(v.clone())).is_ok());
    v["items"][0]["transaction"]["categoryId"] = json!("visa-payment");
    assert!(validate_analysis(&b, &messages(), &analysis(v)).is_err());
}

#[test]
fn an_invalid_last_account_decision_has_no_partial_result_and_no_source_acknowledgement() {
    let b = common::budget("SAR");
    let before = b.clone();
    let mut d = decisions();
    d[1].action = "match".into();
    d[1].match_id = Some("missing".into());
    assert!(apply_batch(b.clone(), &messages(), &analysis(value()), d).is_err());
    assert_eq!(b, before);
}
#[test]
fn grouping_two_transfer_alerts_uses_all_sources_and_one_ledger_transaction() {
    let b = common::budget("SAR");
    let mut m = messages();
    m[0].body = "Transfer out SAR 12.34".into();
    m[1].body = "Transfer in SAR 12.34".into();
    let mut v = value();
    v["items"].as_array_mut().unwrap().pop();
    v["items"][0]["sourceIds"] = json!(["sms:1", "sms:0"]);
    v["items"][0]["transaction"]["accountRef"] = Value::Null;
    v["items"][0]["transaction"]["kind"] = json!("transfer");
    v["items"][0]["transaction"]["transferAccountId"] = json!("card");
    let saved = apply_batch(
        b,
        &m,
        &analysis(v),
        vec![Decision {
            index: 0,
            action: "new".into(),
            match_id: None,
            suggested: false,
            reviewed_subcategory: None,
        }],
    )
    .unwrap();
    assert_eq!(saved.transactions.len(), 1);
    assert_eq!(
        saved.extra["smsImportedMessageIds"],
        json!(["sms:0", "sms:1"])
    );
    assert_eq!(
        saved.transactions[0].transfer_status,
        Some(Cleared::Uncleared)
    );
}
#[test]
fn exact_amount_boundaries_never_round() {
    assert_eq!(cents("-0.01").unwrap(), -1);
    assert_eq!(cents("10000000000.00").unwrap(), 1_000_000_000_000);
    // A third decimal that's 0, as a currency with three writes it, is exact.
    assert_eq!(cents("-12.500").unwrap(), -1250);
    assert_eq!(cents("1.250").unwrap(), 125);
    for invalid in [
        "1.001",
        "1.",
        "+1",
        "-0",
        "1,234",
        "1e2",
        "NaN",
        "10000000000.01",
    ] {
        assert!(cents(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn two_transfers_of_the_same_money_the_same_way_are_both_added() {
    let b = common::budget("SAR");
    let mut v = value();
    for i in 0..2 {
        v["items"][i]["transaction"]["kind"] = json!("transfer");
        v["items"][i]["transaction"]["accountId"] = json!("main");
        v["items"][i]["transaction"]["transferAccountId"] = json!("card");
        v["items"][i]["transaction"]["amount"] = json!("-12.34");
    }
    // Two placements of one amount on one day are two, not one told twice.
    let added = apply_batch(b.clone(), &messages(), &analysis(v), decisions()).unwrap();
    assert_eq!(added.transactions.len(), b.transactions.len() + 2);
}

#[test]
fn reciprocal_transfer_proposals_require_grouping_or_skipping_one() {
    let b = common::budget("SAR");
    let mut v = value();
    v["items"][0]["transaction"]["kind"] = json!("transfer");
    v["items"][0]["transaction"]["transferAccountId"] = json!("card");
    v["items"][1]["transaction"]["kind"] = json!("transfer");
    v["items"][1]["transaction"]["transferAccountId"] = json!("main");
    v["items"][1]["transaction"]["amount"] = json!("12.34");
    assert!(apply_batch(b.clone(), &messages(), &analysis(v.clone()), decisions()).is_err());
    let mut d = decisions();
    d[1].action = "skip".into();
    assert_eq!(
        apply_batch(b, &messages(), &analysis(v), d)
            .unwrap()
            .transactions
            .len(),
        1
    );
}

#[test]
fn explicit_category_and_source_tombstones_survive_import_and_fresh_start() {
    let mut b = common::budget("SAR");
    b.categories.push(urbudget_core::domain::Category {
        id: "shopping".into(),
        name: "Shopping".into(),
        group: "Spending".into(),
        target: 0,
        extra: Default::default(),
    });
    let mut v = value();
    v["items"][0]["transaction"]["categoryId"] = json!("shopping");
    v["items"][1]["transaction"]["categoryId"] = json!("shopping");
    let saved = apply_batch(b, &messages(), &analysis(v), decisions()).unwrap();
    assert!(saved
        .transactions
        .iter()
        .all(|t| t.splits[0].category_id.as_deref() == Some("shopping")));
    let fresh = urbudget_core::fresh_start::create(&saved, "Restart", "2026-10-31").unwrap();
    assert_eq!(
        fresh.extra["smsImportedMessageIds"],
        json!(["sms:0", "sms:1"])
    );
}

#[test]
fn reviewed_payee_and_uncategorized_choice_win_over_bank_defaults() {
    let mut b = common::budget("SAR");
    b.categories.push(urbudget_core::domain::Category {
        id: "shopping".into(),
        name: "Shopping".into(),
        group: "Spending".into(),
        target: 0,
        extra: Default::default(),
    });
    let rules = json!([{"id":"r","match":"Shop","payee":"Renamed Shop","categoryId":"shopping"}]);
    let payees = json!([{"id":"p","name":"Shop","categoryId":"shopping"}]);
    b.extra.insert("payeeRules".into(), rules.clone());
    b.extra.insert("payees".into(), payees.clone());
    let a = analysis(value());
    assert!(preview(&b, &messages(), &a)
        .unwrap()
        .iter()
        .all(|r| r.row.rename.is_none() && r.row.category_id.is_none()));
    let saved = apply_batch(b, &messages(), &a, decisions()).unwrap();
    assert_eq!(saved.extra["payeeRules"], rules);
    assert_eq!(saved.extra["payees"], payees);
    assert!(saved.transactions.iter().all(|t| t.payee == "Shop"));
    assert_eq!(
        saved.transactions[0].splits[0].category_id.as_deref(),
        Some("local-uncategorized")
    );
    assert_eq!(saved.transactions[1].splits[0].category_id, None);
}

#[test]
fn spending_put_in_unassigned_in_the_review_is_taken_from_it_not_filed_to_wait_for_a_category() {
    let b = common::budget("SAR");
    let mut v = value();
    v["items"][0]["transaction"]["unassigned"] = json!(true);
    let saved = apply_batch(b, &messages(), &analysis(v), decisions()).unwrap();
    let split = &saved.transactions[0].splits[0];
    assert!(saved.transactions[0].amount < 0);
    assert_eq!((split.category_id.as_deref(), split.extra.get("unassigned")), (None, Some(&json!(true))));
    // Nothing waits in an Uncategorized made for it.
    assert!(!saved.categories.iter().any(|c| c.id == "local-uncategorized"));
}

#[test]
fn an_added_text_keeps_the_banks_words_beside_the_users_payee() {
    let b = common::budget("SAR");
    let mut v = value();
    // The user renamed the bank's "Shop" to "Corner Shop" in the review.
    v["items"][0]["raw"] = json!("Shop");
    v["items"][0]["transaction"]["payee"] = json!("Corner Shop");
    v["items"][1]["transaction"]["payee"] = json!("Shop Refunds");
    let saved = apply_batch(b, &messages(), &analysis(v), decisions()).unwrap();
    let bank = |t: &urbudget_core::domain::Transaction| t.extra.get("importedPayee").and_then(Value::as_str).map(String::from);
    assert_eq!((saved.transactions[0].payee.as_str(), bank(&saved.transactions[0]).as_deref()), ("Corner Shop", Some("Shop")));
    // A reading without the bank's words keeps its payee as the bank text, as before.
    assert_eq!(bank(&saved.transactions[1]).as_deref(), Some("Shop Refunds"));
    // So the next text with that name is known as theirs, a branch number or not.
    let names = urbudget_core::workflows::BankNames::new(&saved);
    assert_eq!(names.get("SHOP 0412").map(|(p, _)| p), Some("Corner Shop"));
}

fn with_categories(ids: &[&str]) -> urbudget_core::domain::Budget {
    let mut b = common::budget("SAR");
    for id in ids {
        b.categories.push(urbudget_core::domain::Category { id: id.to_string(), name: id.to_string(), group: "Spending".into(), target: 0, extra: Default::default() });
    }
    b
}

#[test]
fn a_split_made_in_the_review_is_added_line_for_line() {
    let b = with_categories(&["food", "home"]);
    let mut v = value();
    v["items"][0]["transaction"]["splits"] = json!([
        {"amount":"-10.00","categoryId":"food","memo":"Lunch"},
        {"amount":"-2.34","categoryId":null}
    ]);
    v["items"][1]["transaction"]["splits"] = json!([
        {"amount":"3.00","categoryId":"home"},
        {"amount":"0.50","categoryId":null,"unassigned":true}
    ]);
    let a = analysis(v);
    // The review's own row says nothing of one category: the lines have them.
    assert!(preview(&b, &messages(), &a).unwrap().iter().all(|r| r.row.category_id.is_none()));
    let saved = apply_batch(b, &messages(), &a, decisions()).unwrap();
    let lines = |t: &urbudget_core::domain::Transaction| t.splits.iter().map(|s| (s.category_id.clone(), s.amount, s.extra.get("memo").and_then(Value::as_str).map(String::from),
        s.extra.get("unassigned").and_then(Value::as_bool))).collect::<Vec<_>>();
    // Spending left without a category waits in Uncategorized, as when it isn't split.
    assert_eq!(lines(&saved.transactions[0]), vec![
        (Some("food".to_string()), -1000, Some("Lunch".to_string()), Some(false)),
        (Some("local-uncategorized".to_string()), -234, None, Some(false)),
    ]);
    assert_eq!(lines(&saved.transactions[1]), vec![(Some("home".to_string()), 300, None, Some(false)), (None, 50, None, Some(true))]);
    assert_eq!(saved.transactions[0].amount, -1234);
}

#[test]
fn a_split_adds_up_to_a_known_amount_of_a_purchase_or_income() {
    let b = with_categories(&["food", "home"]);
    let good = json!([{"amount":"-10.00","categoryId":"food"},{"amount":"-2.34","categoryId":"home"}]);
    let check = |change: &dyn Fn(&mut Value)| {
        let mut v = value();
        v["items"][0]["transaction"]["splits"] = good.clone();
        change(&mut v["items"][0]["transaction"]);
        serde_json::from_value::<Analysis>(v).is_ok_and(|a| validate_analysis(&b, &messages(), &a).is_ok())
    };
    assert!(check(&|_| {}));
    let wrong: [(&str, &dyn Fn(&mut Value)); 10] = [
        ("short of the amount", &|t| t["splits"][1]["amount"] = json!("-2.00")),
        ("one line", &|t| t["splits"] = json!([{"amount":"-12.34","categoryId":"food"}])),
        ("a zero line", &|t| t["splits"] = json!([{"amount":"-12.34","categoryId":"food"},{"amount":"0","categoryId":null}])),
        ("a card payment line", &|t| t["splits"][1]["categoryId"] = json!("card-payment")),
        ("an invented category", &|t| t["splits"][1]["categoryId"] = json!("invented")),
        ("Ready to Assign with a category", &|t| t["splits"][1]["unassigned"] = json!(true)),
        ("a category beside the lines", &|t| t["categoryId"] = json!("food")),
        ("a transfer", &|t| { t["kind"] = json!("transfer"); t["transferAccountId"] = json!("card"); }),
        ("an amount not known yet", &|t| { t["currency"] = json!("EUR"); t["amount"] = Value::Null; }),
        ("an unknown field", &|t| t["splits"][0]["payee"] = json!("Someone")),
    ];
    for (what, change) in wrong {
        assert!(!check(change), "{what}");
    }
}

/// A text for a deposit paid back with its profit: one credit, most of it the money coming back.
fn matured() -> (urbudget_core::domain::Budget, Vec<Message>, Value) {
    let mut b = common::budget("SAR");
    b.accounts.push(urbudget_core::domain::Account { extra: Default::default(), id: "deposit".into(), name: "Term deposit".into(),
        kind: urbudget_core::domain::AccountKind::Tracking, opening_balance: 50_000_000, archived: false });
    let messages = vec![Message { id: "sms:cd".into(), sender: "Bank".into(), received_date: "2026-11-24".into(), received_time: String::new(),
        body: "Your deposit has matured. SAR 501,900.00 was credited to account *1234".into() }];
    let v = json!({"items":[
        {"sourceIds":["sms:cd"],"disposition":"transaction","skip":null,"note":"Deposit paid back","evidence":[{"sourceId":"sms:cd","quote":"SAR 501,900.00"}],"unsure":["amount"],
         "transaction":{"date":"2026-11-24","amount":"501900.00","currency":"SAR","writtenAmount":"501900.00","payee":"Term deposit","memo":"","kind":"income","accountRef":"*1234","otherRef":null,
            "categoryId":null,"accountId":"main","transferAccountId":null,
            "splits":[{"amount":"500000.00","categoryId":null,"memo":"Principal","transferAccountId":"deposit"},{"amount":"1900.00","categoryId":null,"memo":"Profit","unassigned":true}]}}
    ]});
    (b, messages, v)
}

#[test]
fn a_deposit_paid_back_with_its_profit_is_one_transaction_whose_parts_are_a_transfer_and_income() {
    let (b, messages, v) = matured();
    let a = analysis(v);
    let saved = apply_batch(b.clone(), &messages, &a, vec![Decision { index: 0, action: "new".into(), match_id: None, suggested: false, reviewed_subcategory: None }]).unwrap();
    let [t] = &saved.transactions[..] else { panic!("one transaction for the one text") };
    assert_eq!((t.account_id.as_str(), t.amount, t.transfer_account_id.as_deref()), ("main", 50_190_000, None));
    let parts: Vec<_> = t.splits.iter().map(|s| (s.amount, urbudget_core::ledger::transfer(s).map(String::from), s.extra.get("memo").and_then(Value::as_str).map(String::from))).collect();
    assert_eq!(parts, vec![(50_000_000, Some("deposit".to_string()), Some("Principal".to_string())), (190_000, None, Some("Profit".to_string()))]);
    // The deposit's account gives up what came back; the profit is in no other account.
    let month = urbudget_core::domain::calculate(&saved, "2026-11").unwrap();
    let balance = |id: &str| month.accounts.iter().find(|x| x.id == id).unwrap().balance;
    assert_eq!((balance("main"), balance("deposit")), (50_190_000, 0));
    // The same text again is the budget's already.
    assert!(preview(&saved, &messages, &a).unwrap()[0].row.duplicate);
}

#[test]
fn a_part_that_is_a_transfer_names_another_open_account_beside_a_part_that_isnt() {
    let (b, messages, good) = matured();
    let check = |change: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        change(&mut v["items"][0]["transaction"]);
        serde_json::from_value::<Analysis>(v).is_ok_and(|a| validate_analysis(&b, &messages, &a).is_ok())
    };
    assert!(check(&|_| {}));
    let wrong: [(&str, &dyn Fn(&mut Value)); 5] = [
        ("its own account", &|t| t["splits"][0]["transferAccountId"] = json!("main")),
        ("an invented account", &|t| t["splits"][0]["transferAccountId"] = json!("nowhere")),
        ("a category on the transfer", &|t| t["splits"][0]["categoryId"] = json!("card-payment")),
        ("Ready to Assign on the transfer", &|t| t["splits"][0]["unassigned"] = json!(true)),
        ("every part a transfer", &|t| { t["splits"][1]["transferAccountId"] = json!("card"); t["splits"][1]["unassigned"] = json!(false); }),
    ];
    for (what, change) in wrong {
        assert!(!check(change), "{what}");
    }
}

// Reviewed SMS children (Request 35) and B03 suggestions for texts (Request 44).

/// A budget with Food & Drinks and its Coffee and Tea children, a Coffee rule for the café's
/// words, and one text from the café read as a Food & Drinks purchase.
fn cafe() -> (urbudget_core::domain::Budget, Vec<Message>, Value) {
    let mut b = common::budget("SAR");
    b.categories.push(urbudget_core::domain::Category { extra: Default::default(), id: "food".into(), name: "Food & Drinks".into(), group: "Living".into(), target: 0 });
    b.categories.push(urbudget_core::domain::Category { extra: Default::default(), id: "rent".into(), name: "Rent".into(), group: "Living".into(), target: 0 });
    b.extra.insert("subcategories".into(), json!([
        {"id": "sc-coffee", "categoryId": "food", "name": "Coffee"},
        {"id": "sc-tea", "categoryId": "food", "name": "Tea"},
    ]));
    b.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "blue bottle", "payee": "Blue Bottle", "categoryId": "food", "subcategoryId": "sc-coffee"}]));
    let messages = vec![Message { id: "sms:cafe".into(), sender: "Bank".into(), received_date: "2026-12-01".into(), received_time: String::new(),
        body: "Purchase SAR 18.00 at SQ *BLUE BOTTLE 12 card *1234".into() }];
    let v = json!({"items":[
        {"sourceIds":["sms:cafe"],"disposition":"transaction","skip":null,"note":"Purchase","evidence":[{"sourceId":"sms:cafe","quote":"SAR 18.00"}],"unsure":[],"raw":"SQ *BLUE BOTTLE 12",
         "transaction":{"date":"2026-12-01","amount":"-18.00","currency":"SAR","writtenAmount":"18.00","payee":"Blue Bottle Coffee","memo":"","kind":"expense","accountRef":"*1234","otherRef":null,"categoryId":"food","accountId":"main","transferAccountId":null}}
    ]});
    (b, messages, v)
}
fn label(source: &str, rule: Option<&str>, category: &str, child: Option<&str>) -> Option<ReviewedSubcategory> {
    Some(ReviewedSubcategory { source: source.into(), rule_id: rule.map(String::from), category_id: category.into(), subcategory_id: child.map(String::from) })
}
fn added(b: urbudget_core::domain::Budget, messages: &[Message], v: &Value, reviewed: Option<ReviewedSubcategory>) -> Result<Option<String>, String> {
    let saved = apply_batch(b, messages, &analysis(v.clone()), vec![Decision { index: 0, action: "new".into(), match_id: None, suggested: false, reviewed_subcategory: reviewed }])?;
    let [t] = &saved.transactions[..] else { panic!("one transaction") };
    assert_eq!(t.splits[0].category_id.as_deref(), Some("food"), "the reviewed parent, whatever the child");
    assert_eq!(t.payee, "Blue Bottle Coffee", "the reviewed payee, not the rule's");
    Ok(urbudget_core::subcategories::child_of(&t.splits[0]).map(String::from))
}

#[test]
fn a_rules_child_shows_in_the_review_and_only_the_reviewed_choice_is_saved() {
    let (b, m, v) = cafe();
    let review = preview(&b, &m, &analysis(v.clone())).unwrap();
    let suggestion = review[0].suggestion.clone().unwrap();
    assert_eq!((suggestion.rule_id.as_str(), suggestion.category_id.as_str(), suggestion.subcategory_id.as_str()), ("r1", "food", "sc-coffee"));
    assert_eq!(serde_json::to_value(&review[0]).unwrap()["suggestion"], json!({"ruleId": "r1", "categoryId": "food", "subcategoryId": "sc-coffee"}));
    // Confirmed, changed to another child, cleared on purpose, or left out.
    assert_eq!(added(b.clone(), &m, &v, label("rule", Some("r1"), "food", Some("sc-coffee"))).unwrap().as_deref(), Some("sc-coffee"));
    assert_eq!(added(b.clone(), &m, &v, label("manual", None, "food", Some("sc-tea"))).unwrap().as_deref(), Some("sc-tea"));
    assert_eq!(added(b.clone(), &m, &v, label("none", None, "food", None)).unwrap(), None);
    assert_eq!(added(b.clone(), &m, &v, None).unwrap(), None, "a rule is never applied after the review");
    // A choice that doesn't hold together is refused before anything is saved.
    assert!(added(b.clone(), &m, &v, label("magic", None, "food", Some("sc-tea"))).is_err());
    assert!(added(b, &m, &v, label("none", None, "food", Some("sc-tea"))).is_err());
}

#[test]
fn a_child_gone_stale_since_the_review_saves_the_parent_alone_and_never_another_child() {
    let (b, m, v) = cafe();
    let coffee = || label("rule", Some("r1"), "food", Some("sc-coffee"));
    // The rule now gives Tea: the Coffee taken from it is stale, and Tea was never reviewed.
    let mut changed = b.clone();
    changed.extra["payeeRules"][0]["subcategoryId"] = json!("sc-tea");
    assert_eq!(added(changed, &m, &v, coffee()).unwrap(), None);
    // Coffee archived, or gone.
    let mut archived = b.clone();
    archived.extra["subcategories"][0]["archived"] = json!(true);
    assert_eq!(added(archived.clone(), &m, &v, coffee()).unwrap(), None);
    assert_eq!(added(archived, &m, &v, label("manual", None, "food", Some("sc-coffee"))).unwrap(), None);
    let mut gone = b.clone();
    gone.extra["subcategories"].as_array_mut().unwrap().remove(0);
    assert_eq!(added(gone, &m, &v, label("manual", None, "food", Some("sc-coffee"))).unwrap(), None);
    // A child of another category than the one reviewed.
    assert_eq!(added(b.clone(), &m, &v, label("manual", None, "rent", Some("sc-coffee"))).unwrap(), None);
    // The reviewed parent itself gone still fails the whole batch.
    let mut no_parent = b;
    no_parent.categories.retain(|c| c.id != "food");
    no_parent.extra.remove("payeeRules");
    no_parent.extra.remove("subcategories");
    assert!(apply_batch(no_parent, &m, &analysis(v), vec![Decision { index: 0, action: "new".into(), match_id: None, suggested: false, reviewed_subcategory: coffee() }]).is_err());
}

#[test]
fn only_a_whole_purchase_to_add_under_the_rules_own_category_gets_a_suggestion() {
    let (b, m, v) = cafe();
    let suggested = |v: Value| preview(&b, &m, &analysis(v)).unwrap()[0].suggestion.clone();
    assert!(suggested(v.clone()).is_some());
    let mut other = v.clone();
    other["items"][0]["transaction"]["categoryId"] = json!("rent");
    assert_eq!(suggested(other), None, "another category than the rule's");
    let mut uncategorized = v.clone();
    uncategorized["items"][0]["transaction"]["categoryId"] = Value::Null;
    assert_eq!(suggested(uncategorized), None);
    let mut refund = v.clone();
    refund["items"][0]["transaction"]["kind"] = json!("refund");
    refund["items"][0]["transaction"]["amount"] = json!("18.00");
    assert_eq!(suggested(refund), None);
    let mut split = v.clone();
    split["items"][0]["transaction"]["categoryId"] = Value::Null;
    split["items"][0]["transaction"]["splits"] = json!([{"amount": "-10.00", "categoryId": "food", "memo": ""}, {"amount": "-8.00", "categoryId": "rent", "memo": ""}]);
    assert_eq!(suggested(split), None);
    let mut transfer = v.clone();
    transfer["items"][0]["transaction"]["kind"] = json!("transfer");
    transfer["items"][0]["transaction"]["categoryId"] = Value::Null;
    transfer["items"][0]["transaction"]["transferAccountId"] = json!("card");
    assert_eq!(suggested(transfer), None);
    // Already added: a duplicate gets none.
    let saved = apply_batch(b.clone(), &m, &analysis(v.clone()), vec![Decision { index: 0, action: "new".into(), match_id: None, suggested: false, reviewed_subcategory: None }]).unwrap();
    let again = preview(&saved, &m, &analysis(v)).unwrap();
    assert!(again[0].row.duplicate && again[0].suggestion.is_none());
    assert_eq!(again[0].row.suggested_action, "skip");
}

/// Two coffees at one shop on one day: each is suggested as new, and both are added as reviewed.
/// The first one added looks like the second, which isn't the budget changing under the review.
#[test]
fn twin_purchases_left_to_the_review_are_both_added() {
    let b = common::budget("SAR");
    let two: Vec<Message> = ["sms:a", "sms:b"].iter().map(|id| Message { id: id.to_string(), ..messages()[0].clone() }).collect();
    let mut v = value();
    let first = v["items"][0].clone();
    v["items"] = ["sms:a", "sms:b"].iter().map(|id| {
        let mut item = first.clone();
        item["sourceIds"] = json!([id]);
        item["evidence"][0]["sourceId"] = json!(id);
        item
    }).collect();
    let rows = preview(&b, &two, &analysis(v.clone())).unwrap();
    assert!(rows.iter().all(|r| r.row.suggested_action == "new"), "{:?}", rows.iter().map(|r| &r.row.suggested_action).collect::<Vec<_>>());
    let reviewed = decisions().into_iter().map(|d| Decision { suggested: true, ..d }).collect();
    let before = b.transactions.len();
    let saved = apply_batch(b, &two, &analysis(v), reviewed).unwrap();
    assert_eq!(saved.transactions.len(), before + 2);
}

#[test]
fn a_texts_own_words_say_which_purchase_it_is_and_two_texts_never_take_one() {
    let (mut b, _, _) = cafe();
    let mut entered = urbudget_core::domain::Transaction {
        extra: Default::default(), id: "entered".into(), date: "2026-12-01".into(), account_id: "main".into(), payee: "Electricity Co".into(),
        memo: String::new(), amount: -9_000, status: Cleared::Uncleared, transfer_account_id: None, transfer_status: None,
        splits: vec![urbudget_core::domain::Split { extra: Default::default(), category_id: Some("rent".into()), amount: -9_000 }],
    };
    entered.extra.insert("approved".into(), json!(true));
    b.transactions.push(entered);
    let text = |id: &str, raw: &str| Message { id: id.into(), sender: "Bank".into(), received_date: "2026-12-02".into(), received_time: String::new(), body: format!("Paid SAR 90.00 to {raw}") };
    let item = |id: &str, raw: &str| json!({"sourceIds":[id],"disposition":"transaction","skip":null,"note":"Bill","evidence":[{"sourceId":id,"quote":"SAR 90.00"}],"unsure":[],"raw":raw,
        "transaction":{"date":"2026-12-02","amount":"-90.00","currency":"SAR","writtenAmount":"90.00","payee":"Utilities","memo":"","kind":"expense","accountRef":null,"otherRef":null,"categoryId":"rent","accountId":"main","transferAccountId":null}});
    // The reading says "Utilities"; the text says the electricity company's name.
    let one = vec![text("sms:a", "ELECTRICITY CO")];
    let v = json!({"items": [item("sms:a", "ELECTRICITY CO")]});
    let row = &preview(&b, &one, &analysis(v.clone())).unwrap()[0].row;
    assert_eq!((row.suggested_action.as_str(), row.suggested_match_id.as_deref(), row.match_reason.as_str()), ("match", Some("entered"), "sameMerchant"));
    // Taken as suggested, it's applied while it still is; once the purchase is gone, it isn't.
    let took = || vec![Decision { index: 0, action: "match".into(), match_id: Some("entered".into()), suggested: true, reviewed_subcategory: None }];
    assert_eq!(apply_batch(b.clone(), &one, &analysis(v.clone()), took()).unwrap().transactions.len(), 1);
    let mut renamed = b.clone();
    renamed.transactions[0].payee = "Water Board".into();
    assert_eq!(apply_batch(renamed, &one, &analysis(v), took()).unwrap_err(), "The budget or this change is different from what you reviewed. Review it again.");
    // Two texts that both look like it: neither is suggested it.
    let two = vec![text("sms:a", "ELECTRICITY CO"), text("sms:b", "ELECTRICITY CO")];
    let v = json!({"items": [item("sms:a", "ELECTRICITY CO"), item("sms:b", "ELECTRICITY CO")]});
    let rows = preview(&b, &two, &analysis(v)).unwrap();
    assert!(rows.iter().all(|r| r.row.suggested_action == "review" && r.row.match_reason == "sharedCandidate"));
}

/// Brief 04 wave 3: a text is decided as add, match or skip, so its row never offers a
/// schedule's unentered occurrence (a file's own action), though a file's row would.
#[test]
fn a_texts_row_never_offers_a_schedules_occurrence() {
    let (mut b, _, _) = cafe();
    let template = json!({"id": "template", "date": "2026-12-02", "accountId": "main", "payee": "Electricity Co", "memo": "", "amount": -9_000,
        "status": "uncleared", "splits": [{"categoryId": "rent", "amount": -9_000}]});
    b.extra.insert("schedules".into(), json!([{"id": "power", "nextDate": "2026-12-02", "anchorDate": "2026-11-02", "frequency": "monthly", "transaction": template}]));
    let file = urbudget_core::bank_import::review(&b, "main", vec![urbudget_core::bank_import::BankTransaction {
        fit: "f".into(), date: "2026-12-02".into(), payee: "ELECTRICITY CO".into(), memo: String::new(), amount: -9_000, transfer_account_id: None }]).unwrap();
    assert!(file[0].schedule_link.is_some(), "a file's row is offered it");
    let one = vec![Message { id: "sms:a".into(), sender: "Bank".into(), received_date: "2026-12-02".into(), received_time: String::new(), body: "Paid SAR 90.00 to ELECTRICITY CO".into() }];
    let v = json!({"items": [{"sourceIds":["sms:a"],"disposition":"transaction","skip":null,"note":"Bill","evidence":[{"sourceId":"sms:a","quote":"SAR 90.00"}],"unsure":[],"raw":"ELECTRICITY CO",
        "transaction":{"date":"2026-12-02","amount":"-90.00","currency":"SAR","writtenAmount":"90.00","payee":"Utilities","memo":"","kind":"expense","accountRef":null,"otherRef":null,"categoryId":"rent","accountId":"main","transferAccountId":null}}]});
    let rows = preview(&b, &one, &analysis(v)).unwrap();
    assert_eq!(rows[0].row.schedule_link, None);
    assert_eq!(rows[0].row.statement_charge, None);
}
