//! What a shared budget's upload tells the other people in it, from real saves in a real file.
use serde_json::{json, Value};
use urbudget_core::{
    audience::{self, View},
    domain::Budget,
    store::Store,
    sync_storage::{Binding, RemoteIdentity, Writers},
};

fn start() -> (tempfile::TempDir, Store, Binding) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let budget: Budget = serde_json::from_value(json!({
        "name":"Home","currency":"USD","schemaVersion":3,
        "assistantNotes":["Never touch the holiday money"],
        "accounts":[{"id":"cash","name":"Cash","kind":"cash","openingBalance":0,"archived":false,"simplefin":{"id":"bank-1"}}],
        "assignments":[], "categories":[{"id":"food","name":"Food","group":"Living","target":0}],
        "transactions":[{"id":"t","date":"2026-10-12","accountId":"cash","amount":-100,"payee":"Shop","memo":"","status":"uncleared",
            "importedPayee":"SHOP 0042 LONDON","splits":[{"amount":-60,"categoryId":"food","legId":"lg-first"},
                {"amount":-40,"categoryId":"food","legId":"lg-second","source":{"id":"raw"}}]}]
    })).unwrap();
    save(&mut store, &budget);
    let binding = Binding {
        base: store.saved().unwrap().0,
        identity: RemoteIdentity { account_id: "me".into(), key_generation: "1".into(), catalog_epoch: "e".into(),
            budget_id: "house".into(), incarnation: "one".into() },
        remote_version: "1".into(),
        writers: Default::default(),
        acknowledged_local_revision: store.status().unwrap().revision,
    };
    store.bind_sync(&binding).unwrap();
    (dir, store, binding)
}
fn save(store: &mut Store, budget: &Budget) {
    let token = store.status().unwrap().token;
    store.save(budget, &token).unwrap();
}

/// Edits the budget, resolves the upload for the others, and installs it the way they would.
fn send(edit: impl FnOnce(&mut Budget)) -> (Value, Budget, Writers) {
    let (_dir, mut store, binding) = start();
    let mut next = store.saved().unwrap().0;
    edit(&mut next);
    save(&mut store, &next);
    let view = View::default();
    let actions = store.ordered_publication().unwrap();
    let publication = Store::resolve_shared(&binding, actions.clone(), true, &view).unwrap();
    // Checkpoint-only peers skip replay. They still see precisely the
    // same filtered ledger and writer identities as a peer applying a page.
    let checkpoint = Store::resolve_shared(&binding, actions, false, &view).unwrap();
    assert!(checkpoint.page().is_none());
    assert_eq!(checkpoint.budget(), publication.budget());
    assert_eq!(checkpoint.wire(), publication.wire());
    assert_eq!(publication.budget(), &store.saved().unwrap().0, "this device keeps everything it has");
    let page = publication.page().expect("a page, not a checkpoint").clone();
    let (theirs, writers) = Store::install_page(view.shared(&binding.base).into_owned(), page.clone(), Default::default()).unwrap();
    assert_eq!((&theirs, &writers), publication.wire());
    // The other half brings it back to what this device has.
    assert_eq!(audience::join(theirs.clone(), &view.personal(publication.budget())), *publication.budget());
    (page, theirs, writers)
}

#[test]
fn an_ordinary_edit_sends_the_ledger_change_alone() {
    let (page, theirs, writers) = send(|b| b.transactions[0].memo = "Lunch".into());
    assert_eq!(theirs.transactions[0].memo, "Lunch");
    assert!(writers.contains_key("transactions/t/memo"));
    let sent = page.to_string();
    for own in ["SHOP 0042", "bank-1", "holiday", "raw"] { assert!(!sent.contains(own), "{own}: {sent}"); }
}

#[test]
fn a_new_imported_row_arrives_without_the_banks_wording() {
    let (page, theirs, _) = send(|b| {
        let mut row = b.transactions[0].clone();
        row.id = "new".into();
        row.payee = "Bakery".into();
        row.extra.insert("importedPayee".into(), json!("BAKERY 77 REF 1234"));
        row.extra.insert("bankImportIds".into(), json!(["hash"]));
        for (line, leg) in row.splits.iter_mut().zip(["lg-a", "lg-b"]) { line.extra.insert("legId".into(), json!(leg)); }
        b.transactions.push(row);
    });
    let sent = page.to_string();
    assert!(sent.contains("Bakery") && sent.contains("hash"));
    assert!(!sent.contains("REF 1234") && !sent.contains("importedPayee") && !sent.contains("\"raw\""), "{sent}");
    assert_eq!(theirs.transactions.len(), 2);
}

#[test]
fn a_change_to_your_own_fields_says_nothing_about_them() {
    let (page, _, writers) = send(|b| {
        b.extra.insert("assistantNotes".into(), json!(["Paid by a secret client"]));
        b.accounts[0].extra.insert("simplefin".into(), json!({"id": "bank-2"}));
        b.transactions[0].extra.insert("importedPayee".into(), json!("OTHER"));
    });
    let sent = page.to_string();
    for own in ["secret", "assistantNotes", "simplefin", "bank-2", "OTHER", "importedPayee"] { assert!(!sent.contains(own), "{own}: {sent}"); }
    assert!(writers.is_empty(), "{writers:?}");
}

#[test]
fn a_schedules_template_is_filtered_too() {
    let (page, theirs, _) = send(|b| {
        let mut template = b.transactions[0].clone();
        template.id = "template".into();
        b.extra.insert("schedules".into(), json!([{"id":"rent","anchorDate":"2026-12-01","nextDate":"2027-01-01",
            "frequency":"monthly","paused":false,"transaction":template}]));
    });
    assert!(!page.to_string().contains("SHOP 0042"), "{page}");
    assert_eq!(theirs.extra["schedules"][0]["transaction"]["payee"], "Shop");
}
