//! Two independent native writers, actual local commits and simulated ordered server receipts.
use serde_json::json;
use urbudget_core::{
    domain::Budget,
    store::Store,
    sync_storage::{Binding, RemoteIdentity, UploadIntent},
};

fn fixture() -> (tempfile::TempDir, Store, Binding) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    let b:Budget=serde_json::from_value(json!({
        "name":"Home","currency":"USD","schemaVersion":3,
        "accounts":(["cash","card"].map(|id| json!({
            "id":id, "name":id, "kind":"cash", "openingBalance":0,"archived":false
        }))),
        "assignments":[], "categories":[{"id":"travel","name":"Travel","group":"Life","target":0},{"id":"food","name":"Food","group":"Living","target":0}],
        "transactions":[{"id":"t","date":"2026-10-12","accountId":"cash","amount":-100,
            "payee":"Shop","memo":"","status":"uncleared",
            "splits":[{"amount":-60,"categoryId":"food","legId":"lg-first"},{"amount":-40,"categoryId":"food","legId":"lg-second"}]}]
    })).unwrap();
    let base = save(&mut s, &b);
    let binding = Binding {
        base,
        identity: RemoteIdentity {
            account_id: "me".into(),
            key_generation: "1".into(),
            catalog_epoch: "epoch".into(),
            budget_id: "house".into(),
            incarnation: "one".into(),
        },
        remote_version: "1".into(),
        writers: Default::default(),
        acknowledged_local_revision: s.status().unwrap().revision,
    };
    s.bind_sync(&binding).unwrap();
    (dir, s, binding)
}
fn save(s: &mut Store, b: &Budget) -> Budget {
    let token = s.status().unwrap().token;
    s.save(b, &token).unwrap();
    s.saved().unwrap().0
}
fn prepare_page(
    s: &mut Store,
    b: &Binding,
    checkpoint: bool,
) -> (serde_json::Value, serde_json::Value) {
    let (saved, status) = s.saved().unwrap();
    let (cut, actions) = s
        .publication_prefix(&status, &b.base)
        .unwrap();
    let ids: Vec<_> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["actionId"].clone())
        .collect();
    let edits: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(ordinal, id)| json!({"id":id, "ordinal":ordinal}))
        .collect();
    let candidate = Store::apply_tracked(
        b.base.clone(),
        actions.clone(),
        &mut b.writers.confirmed.clone(),
    )
    .unwrap();
    if cut == status.revision {
        assert_eq!(candidate, saved);
    }
    let writer = if checkpoint { "effects-base-1" } else { "effects-1" };
    // receive_verified may have advanced the local acknowledgement or rebased
    // history. Freeze against exactly the durable binding, like the sender.
    let current=s.sync_binding().unwrap().unwrap();
    assert_eq!(current.identity,b.identity);
    assert_eq!(current.remote_version,b.remote_version);
    assert_eq!(current.base,b.base);
    let execution=Store::resolve_upload(&current,actions.clone(),!checkpoint).unwrap();
    assert_eq!(execution.budget(),&candidate);
    if let Some(page)=execution.page() {
        let (installed,actual)=Store::install_page(b.base.clone(),page.clone(),current.writers.confirmed.clone()).unwrap();
        assert_eq!(installed,candidate);
        assert_eq!(&actual,execution.writers());
    } else { assert!(checkpoint); }
    s.prepare_publication(UploadIntent {
        operation_id:format!("page-{}",b.remote_version), identity:b.identity.clone(),expected_version:b.remote_version.clone(),
        local_revision:cut, candidate: execution, manifest:json!({"kind":"update","editIds":ids,"payload":{"context":{"writer":writer}}}),
        payload:vec![42],metadata:"sealed".into(),digest:"immutable".into(),
    },&status.token).unwrap();
    (actions, json!({"edits":edits}))
}

fn receive_and_ack(
    s: &mut Store,
    parent: &Budget,
    writers: &urbudget_core::sync_storage::Writers,
    version: u32,
) -> Budget {
    let (local, ss) = s.saved().unwrap();
    let mut binding = s.sync_binding().unwrap().unwrap();
    let projected = s
        .project_pending(
            &ss.token,
            Some(&binding.base),
            &local,
            parent,
            Some(writers.clone()),
            &[],
        )
        .unwrap();
    binding.base = parent.clone();
    binding.remote_version = version.to_string();
    binding.writers.confirmed = writers.clone();
    s.receive_verified(&projected.budget, &ss.token, &binding, &[], true, &[])
        .unwrap();
    let (_, receipt) = prepare_page(s, &binding, false);
    s.acknowledge_upload(
        &format!("page-{version}"),
        "immutable",
        Some(&(version + 1).to_string()),
        &receipt,
    )
    .unwrap();
    assert!(!s.sync_dirty().unwrap());
    assert!(!s.has_pending_edits().unwrap());
    let result = s.sync_binding().unwrap().unwrap().base;
    assert_eq!(result, s.saved().unwrap().0);
    result
}

fn commit(s: &mut Store, steps: serde_json::Value) {
    s.edit_steps(
        &s.status().unwrap().token,
        serde_json::from_value(steps).unwrap(),
        "2026-10",
        Some("2026-10"),
        None,
    )
    .unwrap();
}

type J = serde_json::Value;
fn check(start: impl FnOnce(&mut Budget), saves: &[J], peer: impl FnOnce(&mut Budget)) -> Budget {
    settle(start, saves, peer).2
}
fn settle(start: impl FnOnce(&mut Budget), saves: &[J], peer: impl FnOnce(&mut Budget)) -> (tempfile::TempDir, Store, Budget) {
    let (_old, _s, mut binding) = fixture();
    let mut first = binding.base.clone();
    start(&mut first);
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    binding.base = save(&mut s, &first);
    binding.acknowledged_local_revision = s.status().unwrap().revision;
    s.bind_sync(&binding).unwrap();
    for step in saves { commit(&mut s, step.clone()); }
    let mut remote = binding.base;
    peer(&mut remote);
    let end = receive_and_ack(&mut s, &remote, &Default::default(), 2);
    (dir, s, end)
}
fn act(action: J) -> J { json!([{"method":"workflow","params":{"action":action}}]) }
fn rent(account: &str, amount: i64, splits: J) -> J {
    json!({"id":"rent","nextDate":"2026-11-01","anchorDate":"2026-11-01","frequency":"monthly",
      "transaction":{"id":"rent-t","date":"2026-11-01","accountId":account,"payee":"Landlord","memo":"",
        "amount":amount,"status":"uncleared","splits":splits}})
}
fn plain(category: &str) -> J { rent("cash", -100, json!([{"categoryId":category,"amount":-100}])) }
fn to_card() -> J {
    let mut r = rent("cash", -100, json!([]));
    r["transaction"]["transferAccountId"] = json!("card");
    r["transaction"]["transferStatus"] = json!("uncleared");
    r
}
fn put(b: &mut Budget, r: J) { b.extra.insert("schedules".into(), json!([r])); }
fn save_rent(r: J) -> J { act(json!({"type":"saveSchedule","schedule":r})) }
fn keyed(a: i64, b: i64) -> J {
    rent("cash", a + b, json!([{"legId":"lg-a","categoryId":"food","amount":a},{"legId":"lg-b","categoryId":"travel","amount":b}]))
}
fn spare(b: &mut Budget) {
    let mut a = b.accounts[0].clone();
    a.id = "spare".into(); a.name = "Spare".into();
    b.accounts.push(a);
}

#[test] fn f1_amount_and_category() {
    check(|b| put(b, plain("food")), &[act(json!({"type":"changeSchedule","id":"rent","category":"travel"}))],
        |b| put(b, rent("cash", -120, json!([{"categoryId":"food","amount":-120}]))));
}
#[test] fn f1_transfer_amount_and_new_category() {
    check(|b| put(b, to_card()), &[act(json!({"type":"changeSchedule","id":"rent","amount":-120}))],
        |b| put(b, plain("food")));
}
#[test] fn f1_two_keyed_lines() {
    check(|b| put(b, keyed(-60, -40)), &[save_rent(keyed(-70, -40))], |b| put(b, keyed(-60, -50)));
}
#[test] fn f1_transfer_to_its_own_account() {
    check(|b| put(b, plain("food")), &[save_rent(to_card())],
        |b| put(b, rent("card", -100, json!([{"categoryId":"food","amount":-100}]))));
}
#[test] fn f2_repaired_schedule() {
    check(|_| {}, &[save_rent(plain("travel")), act(json!({"type":"deleteSchedule","id":"rent"}))],
        |b| b.categories.retain(|c| c.id != "travel"));
}

fn posting(id: &str, amount: i64) -> urbudget_core::domain::Transaction {
    serde_json::from_value(json!({"id":id,"date":"2026-10-12","accountId":"cash","amount":amount,"payee":"Shop",
        "memo":"","status":"uncleared","splits":[{"amount":amount,"categoryId":"food"}]})).unwrap()
}
fn choice(id: &str, amount: i64, transfer: Option<&str>) -> J {
    json!({"action":"match","matchId":id,"row":{"id":format!("bank:{id}"),"date":"2026-10-12","payee":"",
        "memo":"","amount":amount,"transferAccountId":transfer}})
}
fn import(choices: J) -> J { json!([{"method":"bankApply","params":{"accountId":"cash","choices":choices}}]) }
#[test] fn f3_superseded_first_import_keeps_its_schema() {
    let end = check(|b| b.transactions = vec![posting("t", -100)],
        &[import(json!([choice("t", -100, Some("card"))]))],
        |b| b.transactions[0].account_id = "card".into());
    assert_eq!(end.schema_version, 3);
}
#[test] fn f4_refused_row_after_an_accepted_row() {
    check(|b| b.transactions = vec![posting("a", -200), posting("t", -100)],
        &[import(json!([choice("a", -200, None), choice("t", -100, Some("card"))]))],
        |b| b.transactions.iter_mut().find(|t| t.id == "t").unwrap().account_id = "card".into());
}

fn tracking(b: &mut Budget, id: &str, opening: i64) {
    b.accounts.push(serde_json::from_value(json!({"id":id,"name":id,"kind":"tracking",
        "openingBalance":opening,"archived":false})).unwrap());
}
fn replace_travel() -> J { act(json!({"type":"deleteCategory","id":"travel","replacement":"food"})) }
#[test] fn f5_replacement_with_a_merged_invalid_loan_plan() {
    check(loan_plan, &[replace_travel()],
    // One device lowered the plan while another raised the minimum.
    |b| b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["acceptedMonthly"] = json!(30000));
}
#[test] fn f6_replacement_with_an_unsettled_broker_account() {
    check(|b| {
        tracking(b, "broker", 1000);
        b.extra.insert("investments".into(), json!([{"accountId":"broker","source":"manual","sourceAccount":"",
            "asOf":"2026-10-31","currency":"USD","rate":"1","total":1000,"positions":[],"cash":[],
            "values":[["2026-10-01",1000],["2026-10-31",1000]],"syncedAt":""}]));
    }, &[replace_travel()], |b| {
        let mut t = posting("d", -100);
        t.transfer_account_id = Some("broker".into());
        t.transfer_status = Some(urbudget_core::domain::Cleared::Uncleared);
        b.transactions.push(t);
    });
}
#[test] fn f7_schedule_in_an_account_whose_creation_was_undone() {
    check(spare, &[save_rent(rent("spare", -100, json!([{"categoryId":"food","amount":-100}])))],
        |b| b.accounts.retain(|a| a.id != "spare"));
}
#[test] fn f7_undone_account_with_a_new_schedule_elsewhere() {
    check(spare, &[json!([{"patch":{"accounts":{"upsert":[],"delete":["spare"]}}}])],
        |b| put(b, rent("spare", -100, json!([{"categoryId":"food","amount":-100}]))));
}
#[test] fn f7_undo_of_a_deleted_schedule() {
    let (_d, mut s, mut b) = fixture();
    let mut start = b.base.clone();
    put(&mut start, plain("travel"));
    b.base = save(&mut s, &start);
    b.acknowledged_local_revision = s.status().unwrap().revision;
    s.bind_sync(&b).unwrap();
    let steps = serde_json::from_value(act(json!({"type":"deleteSchedule","id":"rent"}))).unwrap();
    let token = s.status().unwrap().token;
    let edit = s.edit_steps(&token, steps, "2026-10", Some("2026-10"), None).unwrap().0;
    let (_, receipt) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt).unwrap();
    let token = s.status().unwrap().token;
    s.history_patch(&token, edit.inverse, Some(edit.status.revision)).unwrap();
    let now = s.sync_binding().unwrap().unwrap();
    let mut remote = now.base;
    remote.categories.retain(|c| c.id != "travel");
    receive_and_ack(&mut s, &remote, &now.writers.confirmed, 3);
}
#[test] fn f8_unkeyed_line_beside_keyed_lines() {
    check(|b| put(b, keyed(-60, -40)), &[save_rent(keyed(-70, -40))], |b| put(b, rent("cash", -110, json!([
        {"legId":"lg-a","categoryId":"food","amount":-60},{"legId":"lg-b","categoryId":"travel","amount":-40},
        {"categoryId":"food","amount":-10}]))));
}
#[test] fn f9_reimbursed_expense_whose_account_is_gone() {
    check(|b| { let mut e = posting("e", -100); e.account_id = "card".into(); b.transactions.push(e); },
        &[json!([{"method":"reimburse","params":{"expenseId":"e","amount":100,
            "deposit":{"id":"back","accountId":"cash","date":"2026-10-20"}}}])],
        |b| { b.transactions.retain(|t| t.id != "e"); b.accounts.retain(|a| a.id != "card"); });
}

// Both people's changes stay, whichever arrives first.
fn template(b: &Budget) -> J { b.extra["schedules"][0]["transaction"].clone() }
#[test] fn schedule_amount_and_category_both_stay() {
    let amount = act(json!({"type":"changeSchedule","id":"rent","amount":-120}));
    let category = act(json!({"type":"changeSchedule","id":"rent","category":"travel"}));
    let mine = check(|b| put(b, plain("food")), &[category], |b| put(b, rent("cash", -120, json!([{"categoryId":"food","amount":-120}]))));
    let theirs = check(|b| put(b, plain("food")), &[amount], |b| put(b, plain("travel")));
    for end in [mine, theirs] {
        let t = template(&end);
        assert_eq!((&t["amount"], &t["splits"][0]["amount"], &t["splits"][0]["categoryId"]), (&json!(-120), &json!(-120), &json!("travel")), "{t}");
        assert_eq!(t["splits"].as_array().unwrap().len(), 1);
    }
}
#[test] fn schedule_lines_add_up() {
    let end = check(|b| put(b, keyed(-60, -40)), &[save_rent(keyed(-70, -40))], |b| put(b, keyed(-60, -50)));
    let t = template(&end);
    assert_eq!((&t["amount"], &t["splits"][0]["amount"], &t["splits"][1]["amount"]), (&json!(-120), &json!(-70), &json!(-50)), "{t}");
}
#[test] fn a_new_schedule_keeps_its_deleted_category() {
    let end = check(|_| {}, &[save_rent(plain("travel"))], |b| b.categories.retain(|c| c.id != "travel"));
    assert_eq!(template(&end)["splits"][0]["categoryId"], "travel");
    assert!(end.categories.iter().any(|c| c.id == "travel"));
}
#[test] fn a_category_a_new_schedule_uses_is_not_deleted() {
    let end = check(|_| {}, &[act(json!({"type":"deleteCategory","id":"travel"}))], |b| put(b, plain("travel")));
    assert_eq!(template(&end)["splits"][0]["categoryId"], "travel");
    assert!(end.categories.iter().any(|c| c.id == "travel"));
}
#[test] fn unclearing_what_another_device_deleted() {
    let end = check(|b| { let mut t = posting("t", -100); t.status = urbudget_core::domain::Cleared::Cleared; b.transactions = vec![t]; b.schema_version = 3; },
        &[act(json!({"type":"bulk","ids":["t"],"operation":"status","accountId":"all","value":"uncleared"}))], |b| b.transactions.clear());
    assert!(end.transactions.is_empty());
}

// Someone whose change was left out is told once, on the device they made it on.
fn told(s: &Store) -> Vec<String> { s.sync_notices("me").unwrap().map_or(vec![], |(_, notes)| notes) }
fn lost(name: &str) -> Vec<String> {
    vec![format!("Your change to “{name}” couldn't be combined with a change from another device, so it wasn't kept. Check it, and make the change again if you still need it.")]
}
fn loan_plan(b: &mut Budget) {
    tracking(b, "car", -1_200_000);
    b.extra.insert("loans".into(), json!([{"accountId":"car","categoryId":"travel","annualRateBasisPoints":600,
        "monthlyPayment":35000,"monthlyFees":0,"rateHistory":[],"payoffPlan":{"version":1,"effectiveMonth":"2027-01",
        "firstDueDate":"2027-01-20","dueDay":20,"mode":"monthly","acceptedMonthly":45000,
        "fundFromCategory":false,"sourceAccountId":"cash"}}]));
}
#[test] fn a_change_that_could_not_be_combined_is_told_once() {
    let lower = |b: &mut Budget| b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["acceptedMonthly"] = json!(30000);
    let memo = |text: &str| json!([{"method":"saveTransaction","params":{"transaction":{"id":"t","memo":text},"removeFields":[]}}]);
    let (dir, mut s, end) = settle(loan_plan, &[memo("kept"), replace_travel()], lower);
    assert!(end.categories.iter().any(|c| c.id == "travel"), "the replacement was set aside");
    assert_eq!(end.transactions[0].memo, "kept");
    assert_eq!(told(&s), lost("Travel"));
    // It waits for the person through a restart, and their OK is the end of it.
    drop(s);
    s = Store::open(&dir.path().join("budget.db")).unwrap();
    let (token, notes) = s.sync_notices("me").unwrap().unwrap();
    assert_eq!(notes, lost("Travel"));
    s.dismiss_notices("me", &token).unwrap();
    commit(&mut s, memo("later"));
    let now = s.sync_binding().unwrap().unwrap();
    receive_and_ack(&mut s, &now.base, &now.writers.confirmed, 4);
    assert_eq!(told(&s), Vec::<String>::new());
}
#[test] fn a_refused_deletion_names_what_stayed() {
    let (_d, s, end) = settle(|_| {}, &[act(json!({"type":"deleteCategory","id":"travel"}))], |b| put(b, plain("travel")));
    assert!(end.categories.iter().any(|c| c.id == "travel"));
    assert_eq!(told(&s), lost("Travel"));
}
#[test] fn changes_that_were_kept_or_outlived_say_nothing() {
    // The other device's change arrives, is combined with this one's, and neither is a loss.
    let (_d, s, _) = settle(|b| put(b, plain("food")), &[act(json!({"type":"changeSchedule","id":"rent","category":"travel"}))],
        |b| put(b, rent("cash", -120, json!([{"categoryId":"food","amount":-120}]))));
    assert_eq!(told(&s), Vec::<String>::new());
    // An Undo of what someone has changed since does nothing: their later change simply stands.
    let (_d, mut s, b) = fixture();
    let steps = serde_json::from_value(json!([{"method":"saveTransaction","params":{"transaction":{"id":"t","memo":"mine"},"removeFields":[]}}])).unwrap();
    let edit = s.edit_steps(&s.status().unwrap().token, steps, "2026-10", Some("2026-10"), None).unwrap().0;
    let (_, receipt) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt).unwrap();
    s.history_patch(&s.status().unwrap().token, edit.inverse, Some(edit.status.revision)).unwrap();
    let now = s.sync_binding().unwrap().unwrap();
    let (mut remote, mut writers) = (now.base, now.writers.confirmed);
    remote.transactions[0].memo = "theirs".into();
    writers.insert("transactions/t/memo".into(), "another-save".into());
    let end = receive_and_ack(&mut s, &remote, &writers, 3);
    assert_eq!(end.transactions[0].memo, "theirs");
    assert_eq!(told(&s), Vec::<String>::new());
    // Nor does what both devices did: the app entering the same scheduled payment, or a deletion.
    let mut due = plain("food");
    for date in ["nextDate", "anchorDate"] { due[date] = json!("2026-10-05"); }
    due["transaction"]["date"] = json!("2026-10-05");
    let enter = json!([{"method":"applySchedules","params":{"through":"2026-10-20"}}]);
    let (_d, s, end) = settle(|b| put(b, due.clone()), &[enter.clone()], |b| *b = check(|b| put(b, due.clone()), &[enter], |_| ()));
    assert_eq!(end.transactions.iter().filter(|t| t.payee == "Landlord").count(), 1);
    assert_eq!(told(&s), Vec::<String>::new());
    let delete = act(json!({"type":"bulk","ids":["t"],"operation":"delete","accountId":"all"}));
    let (_d, s, _) = settle(|_| {}, &[delete], |b| b.transactions.clear());
    assert_eq!(told(&s), Vec::<String>::new());
}
#[test] fn an_edit_to_something_deleted_elsewhere_is_told() {
    let memo = json!([{"method":"saveTransaction","params":{"transaction":{"id":"t","memo":"mine"},"removeFields":[]}}]);
    let (_d, s, end) = settle(|_| {}, &[memo], |b| b.transactions.clear());
    assert!(end.transactions.is_empty());
    // Its name went with it.
    assert_eq!(told(&s), ["One of your changes couldn't be combined with a change from another device, so it wasn't kept. Check what you changed last in this budget."]);
}

// Every device carries a replacement out by itself, and one on an earlier version knows nothing of
// savings goals or of a rate finer than a basis point. Both travel as a write before it.
#[test] fn a_replacement_ends_the_same_on_a_version_that_moves_no_goals_or_finer_rates() {
    let (_d, mut s, _) = fixture();
    let set = |s: &mut Store, f: &dyn Fn(&mut Budget)| { let mut b = s.saved().unwrap().0; f(&mut b); save(s, &b) };
    set(&mut s, &|b| {
        b.accounts[1].extra.insert("accountType".into(), json!("savings"));
        b.accounts.push(serde_json::from_value(json!({"id":"cd","name":"Term","kind":"tracking","accountType":"termDeposit","openingBalance":100000,"archived":false})).unwrap());
    });
    commit(&mut s, json!([{"method":"savings","params":{"accountId":"card","mode":"goal","categoryId":"travel","target":"50"}}]));
    commit(&mut s, json!([{"method":"termDeposit","params":{"accountId":"cd","mode":"existing","date":"2026-01-01","maturity":"2027-01-01","principal":"1000","rate":"4.125","destination":"cash","reference":"A1","categoryId":"travel"}}]));
    let before = s.saved().unwrap().0;
    let steps = serde_json::from_value(replace_travel()).unwrap();
    let edit = s.edit_steps(&s.status().unwrap().token, steps, "2026-10", Some("2026-10"), None).unwrap().0;
    let after = s.saved().unwrap().0;
    assert_eq!(after.extra["savingsPlans"][0]["goals"][0]["id"], "food");
    assert_eq!((&after.extra["termDeposits"][0]["categoryId"], &after.extra["termDeposits"][0]["ratePpm"]), (&json!("food"), &json!(41250)));
    let status = s.status().unwrap();
    let base = s.sync_binding().unwrap().unwrap().base;
    let (_, actions) = s.publication_prefix(&status, &base).unwrap();
    let last = actions.as_array().unwrap().last().unwrap().clone();
    // The rows first, whole, then the replacement by itself.
    assert!(last.get("replaceCategory").is_none(), "{last}");
    assert!(last["extras"]["savingsPlans"].is_object() && last["extras"]["termDeposits"].is_object(), "{last}");
    assert_eq!(last["then"].as_array().unwrap().len(), 1);
    assert_eq!(last["then"][0]["replaceCategory"]["id"], "travel");
    // One Undo takes back all of it.
    let token = s.status().unwrap().token;
    s.history_patch(&token, edit.inverse, Some(edit.status.revision)).unwrap();
    let undone = s.saved().unwrap().0;
    assert_eq!((&undone.extra, undone.categories.len()), (&before.extra, before.categories.len()));
}

// A category's goal moves to its replacement while another device follows the replacement on a
// second savings account. A category has one goal, so the change that came first stays and the
// other's maker is told, as when both link the same category.
#[test] fn a_moved_goal_gives_way_to_one_linked_elsewhere_first() {
    let savings = |id: &str, goals: J| json!({"id":id,"terms":[],"credits":[],"goals":goals});
    let (_d, s, end) = settle(|b| {
        for a in &mut b.accounts { if a.kind == urbudget_core::domain::AccountKind::Cash { a.extra.insert("accountType".into(), json!("savings")); } }
        b.accounts.push(serde_json::from_value(json!({"id":"pot","name":"Pot","kind":"cash","accountType":"savings","openingBalance":0,"archived":false})).unwrap());
        b.extra.insert("savingsPlans".into(), json!([savings("cash", json!([{"id":"travel","target":5000}]))]));
    }, &[replace_travel()], |b| {
        b.extra.insert("savingsPlans".into(), json!([savings("cash", json!([{"id":"travel","target":5000}])), savings("pot", json!([{"id":"food","target":700}]))]));
    });
    assert_eq!(told(&s), lost("Travel"));
    assert_eq!(end.extra["savingsPlans"][1]["goals"], json!([{"id":"food","target":700}]));
    assert!(end.categories.iter().any(|c| c.id == "travel"), "the replacement goes with the goal it moved");
    urbudget_core::domain::validate(&end).unwrap();
}
