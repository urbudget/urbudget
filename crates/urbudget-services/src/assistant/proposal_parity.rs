use super::super::attachments::{convert, Files, Mapping};
use super::*;
fn base() -> Budget {
    let x: Value =
        serde_json::from_str(include_str!("../../../../shared/fixtures/loan-writes.json")).unwrap();
    let mut b: Budget = serde_json::from_value(x["budget"].clone()).unwrap();
    let plan = &mut b.extra.get_mut("loans").unwrap()[0]["payoffPlan"];
    plan["linkedScheduleId"] = json!("car-transfer");
    plan["firstScheduleDate"] = json!("2027-01-18");
    b.extra
        .insert("schedules".into(), json!([x["schedules"]["car-transfer"]]));
    urbudget_core::format::raise_to_floor(&mut b, 2);
    urbudget_core::domain::validate(&b).unwrap();
    b
}
#[test]
fn csv_mapped() {
    let mut files = Files::empty();
    let mapping: Mapping = serde_json::from_value(
        json!({"headerRow":1,"date":"A","payee":"B","amount":"C","dateOrder":"ymd"}),
    )
    .unwrap();
    for s in ["1.234", "(12.00) DR", "-12.00 DR", "12.00- DR", "(-12.00)", "1e3", "12.00 DR", "12 EUR"] {
        let csv = format!("Date,Payee,Amount\n2027-01-01,Test,{s}\n");
        let meta = files.insert("statement.csv", csv.as_bytes().to_vec());
        let (rows, skipped) = convert(&files, &meta.id, &mapping, "USD").unwrap();
        let b = base();
        let session = crate::bank_statement::start(&b, "cash", &csv, "parity", "", None).unwrap();
        let preview = crate::bank_statement::preview_statement(&b, "cash", &csv, &session).unwrap();
        let amounts: Vec<_> = preview.review.items.iter().map(|item| item.row.amount).collect();
        assert_eq!(rows.iter().map(|r| r.amount).collect::<Vec<_>>(), amounts, "{s}");
        if amounts.is_empty() {
            assert_eq!(skipped.len(), 1);
            assert!(skipped[0].contains('2'));
        } else {
            assert!(skipped.is_empty());
            assert_eq!(amounts, [-1200]);
        }
    }
}
fn apply(b: &Budget, ch: Change) -> Result<Budget, String> {
    let p = build(ch, "Test".into(), b)?;
    let Recheck::Same(patch) = recheck(&p, b) else {
        return Err("changed".into());
    };
    let mut after = b.clone();
    patch.apply(&mut after);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.db");
    let mut db = urbudget_core::store::Store::open(&path)?;
    let t = db.status()?.token;
    let token = db.save(b, &t)?.token;
    if db.heavy_unchanged(&token, &after)? {
        db.edit_whole(&token, after)?;
    } else {
        db.save_checked(&after, &token)?;
    }
    drop(db);
    Ok(urbudget_core::store::Store::open(&path)?.load()?.budget)
}
#[test]
fn payee() {
    let b = base();
    let save = |b, id: &str, matching: &str, payee: &str| {
        workflows::apply(
            b,
            &json!({"type":"savePayeeRule","rule":{"id":id,"match":matching,"payee":payee}}),
        )
    };
    let b = save(b, "r1", "grocer", "Food").unwrap();
    for (matching, payee) in [("grocer", "Other"), ("empty", "")] {
        let err = save(b.clone(), "r2", matching, payee).err();
        let result = apply(
            &b,
            Change::Payees {
                renames: vec![],
                removed: vec![],
                rules: vec![Rule {
                    id: "r2".into(),
                    matching: matching.into(),
                    payee: payee.into(),
                    category: None,
                }],
            },
        );
        assert!(err.is_some());
        assert_eq!(result.unwrap_err(),err.unwrap());
    }
}
#[test]
fn close_account() {
    let b = base();
    let regular = urbudget_core::accounts::update(
        b.clone(),
        serde_json::from_value(json!({"id":"cash","archived":true})).unwrap(),
    )
    .unwrap();
    let via = apply(
        &b,
        Change::Accounts {
            ops: vec![AccountOp::Close {
                id: "cash".into(),
                closed: true,
            }],
        },
    );
    println!(
        "ordinary paused {} via assistant {:?}",
        regular.extra["schedules"][0]["paused"],
        via.as_ref()
            .map(|v| v.extra["schedules"][0]["paused"].clone())
    );
    assert_eq!(regular.extra["schedules"][0]["paused"], true);
    assert_eq!(via.unwrap().extra["schedules"], regular.extra["schedules"]);
}
#[test]
fn reactivated_reimbursement() {
    use urbudget_core::reimburse;
    let mut b = base();
    b.categories.push(
        serde_json::from_value(json!({"id":"food","name":"Food","group":"Everyday","target":0}))
            .unwrap(),
    );
    b.transactions.push(serde_json::from_value(json!({"id":"shop","date":"2026-01-02","accountId":"cash","amount":-10000,"payee":"Shop","memo":"","status":"cleared","splits":[{"categoryId":"food","amount":-10000}]})).unwrap());
    let req=serde_json::from_value(json!({"expenseId":"shop","amount":10000,"deposit":{"accountId":"cash","date":"2026-01-04","id":"back","status":"cleared"}})).unwrap();
    let b = reimburse::reimburse(b, req).unwrap();
    let ordinary = |b: Budget, n| {
        let mut t = b
            .transactions
            .iter()
            .find(|t| t.id == "back")
            .unwrap()
            .clone();
        t.amount = n;
        t.splits[0].amount = n;
        workflows::upsert_transaction(b, t).unwrap()
    };
    let assistant = |b: &Budget, n| {
        apply(
            b,
            Change::Edits {
                edits: vec![Edit {
                    id: "back".into(),
                    amount: Some(n),
                    previous_amount: Some(
                        b.transactions
                            .iter()
                            .find(|t| t.id == "back")
                            .unwrap()
                            .amount,
                    ),
                    ..Edit::default()
                }],
                rules: vec![],
            },
        )
        .unwrap()
    };
    let mut normal = b.clone();
    let mut via = b;
    for n in [-6000, 2500] {
        normal = ordinary(normal, n);
        via = assistant(&via, n);
        for (route, v) in [("normal", &normal), ("assistant", &via)] {
            let t = v.transactions.iter().find(|t| t.id == "back").unwrap();
            println!(
                "{} {n} split {} reimbursed {} ",
                route,
                json!(t.splits),
                reimburse::details(v, "shop").unwrap().reimbursed
            );
        }
    }
    assert_eq!(reimburse::details(&normal, "shop").unwrap().reimbursed, 0);
    assert_eq!(reimburse::details(&via, "shop").unwrap().reimbursed, 0);
    assert!(reimburse::reverse(normal, "back", "shop", None).is_err());
    assert!(reimburse::reverse(via, "back", "shop", None).is_err());
}
