//! Durable, account-bound sync state. Network delivery belongs to services; these methods
//! deliberately never advance a library delivery sequence or claim a cross-file transaction.
#[cfg(feature = "history-qa")]
pub mod history_qa;
pub(crate) mod confirmed;
pub(crate) mod frozen;
pub(crate) mod journal;
pub use journal::expand_prepared_upload;
use std::borrow::Cow;
pub(crate) mod suffix;
pub use crate::ordered_edits::Publication;
use crate::{domain::Budget, store::Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteIdentity {
    pub account_id: String,
    pub key_generation: String,
    pub catalog_epoch: String,
    pub budget_id: String,
    pub incarnation: String,
}

#[cfg(test)]
mod tests {
    mod register;
    mod upload;
    use super::*;
    use crate::{
        budgets::{Budgets, LifecycleJob},
        test_support::sample,
    };
    use serde_json::json;
    fn identity() -> RemoteIdentity {
        RemoteIdentity {
            account_id: "account-a".into(),
            key_generation: "1".into(),
            catalog_epoch: "epoch-one".into(),
            budget_id: "remote-a".into(),
            incarnation: "incarnation-one".into(),
        }
    }
    fn save(store: &mut Store, budget: &Budget) -> crate::store::Status {
        let token = store.status().unwrap().token;
        store.save(budget, &token).unwrap()
    }
    fn bound(store: &mut Store) -> Binding {
        let budget = sample();
        let status = save(store, &budget);
        let binding = Binding {
            identity: identity(),
            remote_version: "1".into(),
            writers: Default::default(),
            acknowledged_local_revision: status.revision,
            base: budget,
        };
        store.bind_sync(&binding).unwrap();
        binding
    }
    /// Signs an account in to every budget under `dir`, `held` saying whether its key is here.
    fn signed_in(dir: &std::path::Path, account: &'static str) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        use crate::gate::{install, Answer};
        use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
        let held = Arc::new(AtomicBool::new(true));
        let key = held.clone();
        install(dir, Arc::new(move |who| match who == account {
            false => Answer::SignIn,
            true if key.load(Ordering::SeqCst) => Answer::Open,
            true => Answer::Unlock,
        }));
        held
    }
    #[test]
    fn window_change_requires_a_contiguous_committed_suffix_and_current_access() {
        let dir = tempfile::tempdir().unwrap();
        let held = signed_in(dir.path(), "guest");
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let mut binding = bound(&mut store);
        store.set_resource_access("guest", "grant", 1, "viewer").unwrap();
        let before = store.load_light().unwrap();
        let mut row = crate::test_support::purchase();
        row.extra.insert("source".into(), json!({"id":"private"}));
        binding.base.transactions.push(row);
        binding.remote_version = "2".into();
        let first = store.receive_actions(&binding.base, &before.token, &binding, &[], false).unwrap();
        let (status, patch) = store.received_window_patch(&before.token).unwrap().unwrap();
        assert_eq!(status.token, first.token);
        let mut replay = crate::store::for_window(&before.budget);
        patch.clone().apply(&mut replay);
        assert_eq!(replay, crate::store::for_window(&store.saved().unwrap().0));
        assert_eq!(replay.transactions[0].extra.get("hasImportSource"), Some(&json!(true)));
        assert!(!replay.transactions[0].extra.contains_key("source"));
        assert!(store.received_window_patch(&first.token).unwrap().is_none());
        held.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(store.received_window_patch(&before.token).is_err());
        assert!(store.saved_light().is_err());
        held.store(true, std::sync::atomic::Ordering::SeqCst);

        binding.base.transactions.clear();
        binding.remote_version = "3".into();
        store.receive_actions(&binding.base, &first.token, &binding, &[], false).unwrap();
        let (_, batch) = store.received_window_patch(&before.token).unwrap().unwrap();
        let mut initial = crate::store::for_window(&before.budget);
        batch.apply(&mut initial);
        assert_eq!(initial, binding.base);
        let (_, patch) = store.received_window_patch(&first.token).unwrap().unwrap();
        patch.clone().apply(&mut replay);
        assert_eq!(replay, binding.base);
        let other = Store::open(&path).unwrap();
        assert!(other.received_window_patch(&first.token).unwrap().is_none());
        // Writes on a second connection invalidate the cache even without a revision bump.
        other.set_sync_blocked(true).unwrap();
        assert!(store.received_window_patch(&first.token).unwrap().is_none());
        assert_eq!(store.saved_light().unwrap().1.token, store.status().unwrap().token);
    }

    #[test]
    fn a_viewer_receives_and_an_open_window_hears_of_every_change_at_once() {
        let dir=tempfile::tempdir().unwrap();
        let held=signed_in(dir.path(),"guest");
        let path=dir.path().join("budget.db");
        let mut sync=Store::open(&path).unwrap();
        let mut binding=bound(&mut sync);
        sync.set_resource_access("guest","grant",1,"editor").unwrap();
        let mut window=Store::open(&path).unwrap();
        let (mut local,before)=window.saved().unwrap();
        local.name="stale".into();
        // An editor open while they were one: its draft goes when it closes, and no other is kept.
        let draft=EditorCheckpoint{editor_id:"open".into(),epoch:"1".into(),process_owner:process_owner(),target:json!({}),baseline:json!({}),draft:json!({"amount":"5"})};
        window.keep_open_editor(&draft).unwrap();
        assert_eq!(window.editor_checkpoints().unwrap().len(),1);
        sync.set_resource_access("guest","grant",2,"viewer").unwrap();
        window.clear_editor_checkpoint("open","1").unwrap();
        window.keep_open_editor(&draft).unwrap();
        assert!(window.editor_checkpoints().unwrap().is_empty());
        assert!(window.checkpoint_editor(&draft).is_err());
        assert!(window.save(&local,&before.token).is_err());
        // Each sync pass opens the file for itself.
        let mut sync=Store::open(&path).unwrap();
        let token=sync.status().unwrap().token;
        binding.remote_version="2".into();
        binding.base.name="Accepted server edit".into();
        sync.receive_actions(&binding.base,&token,&binding,&[],false).unwrap();
        assert_eq!(window.saved().unwrap().0.name,"Accepted server edit");
        // Locked, nothing here reads it, and nothing had to touch the file. Unlocked, it's back.
        held.store(false,std::sync::atomic::Ordering::SeqCst);
        assert!(window.saved().unwrap_err().starts_with("ACCESS_CHANGED"));
        assert!(Store::open(&path).unwrap().saved().is_err());
        held.store(true,std::sync::atomic::Ordering::SeqCst);
        assert!(window.saved().is_ok());
        // Someone else signed in.
        signed_in(dir.path(),"other");
        assert!(window.saved().is_err());
    }
    #[test]
    fn a_shared_file_is_closed_to_a_process_that_cannot_say_who_is_signed_in() {
        let dir=tempfile::tempdir().unwrap();
        let mut store=Store::open(&dir.path().join("budget.db")).unwrap();
        save(&mut store,&sample());
        assert!(store.saved().is_ok(), "a private budget asks nobody");
        store.set_resource_access("someone","grant",1,"owner").unwrap();
        assert!(store.saved().is_err(), "a shared owner needs the same signed-in account");
        assert!(store.require_resource_owner().is_err());
        store.set_resource_access("someone","grant",2,"editor").unwrap();
        assert!(store.saved().is_err());
        assert_eq!(Store::read_only(&dir.path().join("budget.db"),"",true).unwrap_err().split(':').next(),Some("ACCESS_CHANGED"));
        assert!(Store::read_only(&dir.path().join("budget.db"),"",false).is_ok(), "its revision says nothing of what is in it");
        signed_in(dir.path(),"someone");
        assert!(store.saved().is_ok());
    }
    #[test]
    fn a_withdrawn_copy_can_only_be_read_by_the_recovery_writer() {
        let dir = tempfile::tempdir().unwrap();
        let held = signed_in(dir.path(), "guest");
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let status = save(&mut store, &sample());
        store.set_resource_access("guest", "grant", 1, "editor").unwrap();
        let permit = store.permit().unwrap();
        held.store(false, std::sync::atomic::Ordering::SeqCst);
        let work = store.freeze_withdrawal("guest", "grant", true).unwrap().unwrap();
        assert_eq!(work["budget"]["name"], sample().name);
        held.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(store.set_resource_access("guest", "grant", 2, "editor").is_err());
        assert!(store.saved().is_err() && store.require_resource_owner().is_err());
        assert!(permit.check().is_err());
        assert!(store.save(&sample(), &status.token).is_err());
        assert_eq!(store.freeze_withdrawal("guest", "grant", true).unwrap(), Some(work));
    }
    #[test]
    fn preview_files_keep_their_original_identity_and_grant() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        save(&mut store, &sample());
        store.connection.execute_batch("DROP TABLE resource_access;
            CREATE TABLE resource_access(id INTEGER PRIMARY KEY,grant_id TEXT,revision INTEGER,role TEXT);
            CREATE TABLE resource_session(id INTEGER PRIMARY KEY,account TEXT,generation TEXT);
            INSERT INTO resource_session VALUES(1,'guest','1');
            INSERT INTO resource_access VALUES(1,'grant',2,'editor');").unwrap();
        install_schema(&store.connection).unwrap();
        assert!(store.saved().is_err());
        signed_in(dir.path(), "guest");
        assert!(store.saved().is_ok());
        assert!(store.set_resource_access("other", "grant", 3, "editor").is_err());
        assert!(store.set_resource_access("guest", "other", 3, "editor").is_err());
        assert!(store.set_resource_access("guest", "grant", 1, "editor").is_err());
        store.set_resource_access("guest", "grant", 3, "viewer").unwrap();
    }
    #[test]
    fn a_copy_behind_on_its_owners_own_record_is_behind() {
        let dir=tempfile::tempdir().unwrap();
        let path=dir.path().join("budget.db");
        let mut store=Store::open(&path).unwrap();
        let binding=bound(&mut store);
        assert_eq!(Store::sync_probe(&path).unwrap(),SyncProbe::Clean(identity(),"1".into()));
        let mut own=OwnRecord{stamp:3,..Default::default()};
        own.view.learned.insert("fromANewerApp".into());
        own.known.insert("t/one".into(),json!({"importedPayee":"SHOP 42"}));
        store.set_own_record(&own).unwrap();
        assert_eq!(store.own_record().unwrap(),own);
        assert_eq!(Store::sync_probe(&path).unwrap(),SyncProbe::Clean(identity(),"1+3".into()));
        let head=|personal|crate::budgets::CatalogHead{account_id:binding.identity.account_id.clone(),key_generation:"1".into(),
            catalog_epoch:"epoch-one".into(),budget_id:"remote-a".into(),incarnation:"incarnation-one".into(),version:"1".into(),
            state:"active".into(),name:"n".into(),currency:"SAR".into(),metadata:json!({"access":{"personal":personal}})};
        assert!(!pending_work(&store.connection,Some(&head(3))).unwrap());
        assert!(pending_work(&store.connection,Some(&head(4))).unwrap());
        store.detach_sync().unwrap();
        assert_eq!(store.own_record().unwrap(),OwnRecord::default());
    }

    #[test]
    fn an_unsent_merge_survives_restart_and_can_rebase_again_without_a_delivery_slot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let mut binding = bound(&mut store);
        let first = store.status().unwrap().token;
        binding.remote_version = "2".into();
        binding.base.accounts[0].name = "Received".into();
        let mut merged = binding.base.clone();
        merged.name = "My pending edit".into();
        assert!(store.save_sync_v2(&merged, &first, &binding, None).is_err());
        store.save_merge_with_notices(&merged, &first, &binding, None, &[]).unwrap();
        drop(store);
        let mut store = Store::open(&path).unwrap();
        assert!(store.sync_dirty().unwrap());
        assert!(store.pending_upload().unwrap().is_none());
        let previous = store.sync_binding().unwrap().unwrap();
        assert_eq!(previous.base, binding.base);
        assert_eq!(previous.acknowledged_local_revision, -1);
        let (saved, status) = store.saved().unwrap();
        assert_eq!(saved, merged);
        binding.remote_version = "3".into();
        binding.base.accounts[1].name = "Also received".into();
        merged.accounts[1].name = "Also received".into();
        assert!(store.save_merge_with_notices(&merged, &first, &binding, None, &[]).is_err());
        store.save_merge_with_notices(&merged, &status.token, &binding, None, &[]).unwrap();
        assert_eq!(store.saved().unwrap().0, merged);
        assert!(store.sync_dirty().unwrap());
        assert!(store.pending_upload().unwrap().is_none());
        let mask = crate::sync_changes::describe(Some(&binding.base), &merged);
        assert_eq!(mask["fields"], json!({"name":{"set":"My pending edit"}}));
    }

    #[test]
    fn merge_notices_survive_reopen_and_stale_dismissals() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let mut b = bound(&mut store);
        let notes = vec!["Review February".to_owned()];
        let token = store.status().unwrap().token;
        b.remote_version = "2".into();
        store.save_merge_with_notices(&b.base, &token, &b, None, &notes).unwrap();
        assert_eq!(Store::sync_probe(&path).unwrap(), SyncProbe::Changed);
        let (old, _) = store.sync_notices("account-a").unwrap().unwrap();
        drop(store);
        let mut store = Store::open(&path).unwrap();
        assert!(store.sync_notices("account-b").unwrap().is_none());
        assert_eq!(store.sync_notices("account-a").unwrap().unwrap().1, notes);
        let token = store.status().unwrap().token;
        b.remote_version = "3".into();
        store.save_merge_with_notices(&b.base, &token, &b, None, &notes).unwrap();
        store.dismiss_notices("account-a", &old).unwrap();
        let (new, pending) = store.sync_notices("account-a").unwrap().unwrap();
        assert_eq!(pending, notes);
        store.dismiss_notices("account-a", &new).unwrap();
        assert!(store.sync_notices("account-a").unwrap().is_none());
    }

    fn prepare(store: &mut Store, name: &str) -> UploadIntent {
        let mut candidate = store.saved().unwrap().0;
        candidate.name = name.into();
        let status = save(store, &candidate);
        let intent = UploadIntent {
            operation_id: "operation-one".into(),
            identity: identity(),
            expected_version: "1".into(),
            local_revision: status.revision,
            candidate,
            manifest: json!({"kind":"update"}),
            payload: vec![1, 2, 3],
            metadata: "sealed metadata".into(),
            digest: "request-digest".into(),
        };
        store.prepare_upload(&intent, &status.token).unwrap();
        intent
    }

    #[test]
    fn status_requires_both_a_complete_journal_and_the_observed_head() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        let binding = bound(&mut store);
        let id = binding.identity;
        let head = crate::budgets::CatalogHead {
            account_id: id.account_id, key_generation: id.key_generation, catalog_epoch: id.catalog_epoch,
            budget_id: id.budget_id, incarnation: id.incarnation, version: binding.remote_version,
            state: "active".into(), name: String::new(), currency: String::new(), metadata: Value::Null,
        };
        let pending = |head: &crate::budgets::CatalogHead| pending_work(&store.connection, Some(head)).unwrap();
        assert!(!pending(&head));
        for field in ["version", "catalogEpoch", "keyGeneration", "incarnation", "budgetId", "accountId"] {
            let mut changed = json!(head);
            changed[field] = json!("2");
            assert!(pending(&serde_json::from_value(changed).unwrap()), "{field}");
        }
        store.connection.execute_batch("INSERT INTO sync_catchup VALUES(1,'2')").unwrap();
        assert!(pending(&head));
        assert!(store.sync_dirty().unwrap());
        store.connection.execute_batch("DELETE FROM sync_catchup").unwrap();
        assert!(!pending(&head));
        let mut edited = binding.base;
        edited.name = "pending".into();
        save(&mut store, &edited);
        assert!(pending_work(&store.connection, Some(&head)).unwrap());
    }

    #[test]
    fn idle_probe_is_index_only_and_never_hides_pending_work() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        assert!(Store::sync_probe(&path).is_err());
        assert!(!path.exists());
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        let mut binding = bound(&mut store);
        let token = store.status().unwrap().token;
        let clean = SyncProbe::Clean(identity(), "1".into());
        assert_eq!(Store::sync_probe(&path).unwrap(), clean);
        assert_eq!(store.status().unwrap().token, token);
        // EXPLAIN checks the bytecode. A table read or JSON extraction
        // would decode the entire binding despite the index.
        let mut stmt = store.connection.prepare(&format!("EXPLAIN {HEADER}")).unwrap();
        let ops = stmt.query_map([], |r| r.get::<_, String>(1)).unwrap()
            .collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert!(!ops.iter().any(|op| op == "Function" || op == "PureFunc"), "{ops:?}");
        drop(stmt);
        store.set_sync_blocked(true).unwrap();
        assert_eq!(Store::sync_probe(&path).unwrap(), SyncProbe::Changed);
        store.set_sync_blocked(false).unwrap();
        store.connection.execute_batch("INSERT INTO sync_catchup VALUES(1,'2')").unwrap();
        assert_eq!(Store::sync_probe(&path).unwrap(), SyncProbe::Changed);
        store.connection.execute_batch("DELETE FROM sync_catchup").unwrap();
        binding.acknowledged_local_revision = -1;
        write_binding(&store.connection, &binding).unwrap();
        assert_eq!(Store::sync_probe(&path).unwrap(), SyncProbe::Changed);
        binding.acknowledged_local_revision = store.status().unwrap().revision;
        store.bind_sync(&binding).unwrap();
        store.connection.execute_batch("DROP INDEX sync_binding_header").unwrap();
        assert!(Store::sync_probe(&path).is_err());
        drop(store);
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        assert_eq!(Store::sync_probe(&path).unwrap(), clean);
        let mut edit = binding.base;
        edit.name = "Offline edit".into();
        save(&mut store, &edit);
        assert_eq!(Store::sync_probe(&path).unwrap(), SyncProbe::Changed);
        prepare(&mut store, "Prepared edit");
        drop(store);
        assert_eq!(Store::sync_probe(&path).unwrap(), SyncProbe::Prepared);
    }

    #[test]
    fn a_failed_personal_record_cannot_advance_the_download() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        let prior = bound(&mut store);
        let mut next = prior.clone();
        next.base.name = "Incoming".into();
        next.remote_version = "2".into();
        let status = store.status().unwrap();
        let mut own = OwnRecord::default();
        own.view.learned.insert("newField".into());
        store.connection.execute_batch("CREATE TRIGGER reject_personal BEFORE INSERT ON own_record
            BEGIN SELECT RAISE(ABORT,'personal write failed'); END;").unwrap();
        let err = store.install_download(&next, &status.token, true, false, Some(&own)).unwrap_err();
        assert!(err.contains("personal write failed"), "{err}");
        drop(store);
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        assert_eq!(store.sync_binding().unwrap(), Some(prior));
        assert_eq!(store.status().unwrap().token, status.token);
        assert!(store.own_record().unwrap().view.learned.is_empty());
        store.connection.execute_batch("DROP TRIGGER reject_personal").unwrap();
        store.install_download(&next, &status.token, true, false, Some(&own)).unwrap();
        assert_eq!(store.own_record().unwrap().view, own.view);
    }

    #[test]
    fn unknown_upload_survives_restart_and_acknowledges_only_captured_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        bound(&mut store);
        let intent = prepare(&mut store, "Uploaded snapshot");
        let mut later = intent.candidate.clone();
        later.name = "Later local edit".into();
        save(&mut store, &later);
        drop(store);
        let mut store = Store::open_budget(&path, "local-a").unwrap();
        assert_eq!(store.pending_upload().unwrap(), Some(intent.clone()));
        let receipt = json!({"accepted":true,"version":"2"});
        store
            .acknowledge_upload(&intent.operation_id, &intent.digest, Some("2"), &receipt)
            .unwrap();
        assert_eq!(
            store.sync_binding().unwrap().unwrap().base,
            intent.candidate
        );
        assert_eq!(store.saved().unwrap().0, later);
        assert!(store.sync_dirty().unwrap());
        store
            .acknowledge_upload(&intent.operation_id, &intent.digest, Some("2"), &receipt)
            .unwrap();
        assert!(store.pending_upload().unwrap().is_none());
    }
    #[test]
    fn storage_relocation_preserves_an_unknown_upload_and_its_ancestry() {
        let d = tempfile::tempdir().unwrap();
        let mut old = Store::open_budget(&d.path().join("budget.sqlite3"), "local-a").unwrap();
        let binding = bound(&mut old);
        let intent = prepare(&mut old, "Pending migration");
        std::fs::write(
            d.path().join("budgets.json"),
            serde_json::to_vec(
                &json!({"current":"local-a","budgets":[{"id":"local-a","folder":""}]}),
            )
            .unwrap(),
        )
        .unwrap();
        let catalog = Budgets::load(d.path()).unwrap();
        let mut moved =
            Store::open_budget(&catalog.database("local-a").unwrap(), "local-a").unwrap();
        assert_eq!(moved.pending_upload().unwrap(), Some(intent.clone()));
        assert_eq!(moved.sync_binding().unwrap(), Some(binding));
        let receipt = json!({"outcome":"accepted","version":"2"});
        assert!(old
            .acknowledge_upload(&intent.operation_id, &intent.digest, Some("2"), &receipt)
            .is_err());
        moved
            .acknowledge_upload(&intent.operation_id, &intent.digest, Some("2"), &receipt)
            .unwrap();
        assert!(!moved.sync_dirty().unwrap());
        assert_eq!(
            moved.sync_binding().unwrap().unwrap().base,
            intent.candidate
        );
    }
    #[test]
    fn rejected_receipt_keeps_ancestry_and_dirty_content() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        let base = bound(&mut s);
        let intent = prepare(&mut s, "Pending edit");
        let receipt = json!({"accepted":false,"code":"conflict"});
        s.acknowledge_upload(&intent.operation_id, &intent.digest, None, &receipt)
            .unwrap();
        assert_eq!(s.sync_binding().unwrap(), Some(base));
        assert!(s.sync_dirty().unwrap());
        assert_eq!(s.saved().unwrap().0, intent.candidate);
    }
    #[test]
    fn compare_parent_checks_the_whole_record_and_understands_old_json() {
        let d = tempfile::tempdir().unwrap();
        let mut store = Store::open(&d.path().join("parent.db")).unwrap();
        let mut parent = bound(&mut store);
        assert!(store.matches_sync_binding(&parent).unwrap());
        let raw: String = store.connection.query_row(
            "SELECT data FROM sync_binding_v2", [], |r| r.get(0)).unwrap();
        assert_eq!(raw, serde_json::to_string(&parent).unwrap());
        store.connection.execute("UPDATE sync_binding_v2 SET data=?1",
            [serde_json::to_string_pretty(&parent).unwrap()]).unwrap();
        assert!(store.matches_sync_binding(&parent).unwrap());
        let mut other = parent.clone();
        other.base.name.push('!');
        assert!(!store.matches_sync_binding(&other).unwrap());
        parent.writers.confirmed.insert("row".into(), "other".into());
        assert!(!store.matches_sync_binding(&parent).unwrap());
        write_binding_at(&store.connection, &parent, 42).unwrap();
        assert!(!store.matches_sync_binding(&parent).unwrap());
        parent.acknowledged_local_revision = 42;
        assert!(store.matches_sync_binding(&parent).unwrap());
        assert_eq!(store.sync_binding().unwrap().unwrap(), parent);
        store.connection.execute("UPDATE sync_binding_v2 SET data='{}'", []).unwrap();
        assert!(store.matches_sync_binding(&parent).is_err());
    }

    #[test]
    fn both_header_projections_survive_upgrade_and_rollback() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("upgrade.db");
        let mut store = Store::open(&path).unwrap();
        let parent = bound(&mut store);
        store.connection.execute_batch("DROP INDEX sync_binding_header;
            CREATE INDEX sync_binding_header ON sync_binding_v2(json_extract(data,'$.identity'),
            json_extract(data,'$.remoteVersion'),json_extract(data,'$.acknowledgedLocalRevision'))").unwrap();
        let expected = (parent.identity.clone(), parent.remote_version.clone(), parent.acknowledged_local_revision);
        assert_eq!(binding_header(&store.connection).unwrap().unwrap(), expected);
        let prior = Connection::open(&path).unwrap();
        let mut query = prior.prepare(LEGACY_HEADER).unwrap();
        let read = |s: &mut rusqlite::Statement<'_>| s.query_row([], |r| {
            let id = serde_json::from_str::<RemoteIdentity>(&r.get::<_,String>(0)?).unwrap();
            Ok((id, r.get::<_,String>(1)?, r.get::<_,i64>(2)?))
        }).unwrap();
        assert_eq!(read(&mut query), expected);
        drop(store);
        let upgraded = Store::open(&path).unwrap();
        assert_eq!(upgraded.sync_binding().unwrap().as_ref(), Some(&parent));
        assert_eq!(binding_header(&upgraded.connection).unwrap().unwrap(), expected);
        assert_eq!(read(&mut query), expected);
        assert_eq!(prior.query_row("SELECT count(*) FROM pragma_index_info('sync_binding_header')", [], |r|r.get::<_,u32>(0)).unwrap(),1);
        write_binding_at(&upgraded.connection, &parent, -1).unwrap();
        assert_eq!(read(&mut query).2, -1);
    }

    #[test]
    fn large_records_keep_the_last_byte_and_reject_missing_fields() {
        let d = tempfile::tempdir().unwrap();
        let mut store = Store::open(&d.path().join("ledger.db")).unwrap();
        let mut binding = bound(&mut store);
        binding.writers.confirmed.insert("long".into(), "𐐀".repeat(300_000));
        write_binding(&store.connection, &binding).unwrap();
        assert!(store.matches_sync_binding(&binding).unwrap());
        let raw = serde_json::to_string_pretty(&binding).unwrap();
        store.connection.execute("UPDATE sync_binding_v2 SET data=?1", [&raw]).unwrap();
        assert!(store.matches_sync_binding(&binding).unwrap());
        binding.writers.confirmed.get_mut("long").unwrap().push('x');
        assert!(!store.matches_sync_binding(&binding).unwrap());
        let invalid = format!("{{\"extra\":\"{}\"}}", "z".repeat(1_048_576));
        store.connection.execute("UPDATE sync_binding_v2 SET data=?1", [invalid]).unwrap();
        assert!(store.sync_binding().is_err());
        assert!(store.matches_sync_binding(&binding).is_err());
    }

    #[test]
    fn large_upload_reopens_as_exact_legacy_text_and_keeps_receipt_identity() {
        let d = tempfile::tempdir().unwrap();
        let mut library = Budgets::load(d.path()).unwrap();
        let id = library.create().unwrap();
        let path = library.database(&id).unwrap();
        let mut store = Store::open_budget(&path, &id).unwrap();
        let base = bound(&mut store);
        let status = store.status().unwrap();
        let mut intent = UploadIntent {
            operation_id: "large".into(), identity: identity(), expected_version: "1".into(),
            local_revision: status.revision, candidate: base.base,
            manifest: json!({"kind":"update","unicode":"ميزانية\n💾"}),
            payload: (0..=255).cycle().take(1024 * 1024).collect(),
            metadata: "a\"b\u{0}c".into(), digest: "digest".into(),
        };
        // SQLite refuses incremental writes to indexed columns. Force a
        // failure after reservation and verify that nothing can resume it.
        store.connection.execute_batch("CREATE INDEX inject_failure ON sync_upload_v2(data)").unwrap();
        assert!(store.prepare_upload(&intent, &status.token).is_err());
        assert!(store.pending_upload().unwrap().is_none());
        store.connection.execute_batch("DROP INDEX inject_failure").unwrap();
        store.prepare_upload(&intent, &status.token).unwrap();
        store.prepare_upload(&intent, &status.token).unwrap();
        *intent.payload.last_mut().unwrap() ^= 1;
        assert!(store.prepare_upload(&intent, &status.token).is_err());
        *intent.payload.last_mut().unwrap() ^= 1;
        drop(store);
        let mut store = Store::open_budget(&path, &id).unwrap();
        let raw: String = store.connection.query_row(
            "SELECT data FROM sync_upload_v2 WHERE typeof(data)='text' AND json_valid(data)",
            [], |r| r.get(0)).unwrap();
        assert_eq!(raw, serde_json::to_string(&intent).unwrap());
        assert_eq!(store.pending_upload().unwrap().as_ref(), Some(&intent));
        let mut slot = library.prepare_delivery("account-a", "large", Some(&id),
            &intent.manifest, &intent.payload, &intent.metadata, "digest").unwrap();
        drop(library);
        let mut library = Budgets::load(d.path()).unwrap();
        assert_eq!(library.pending_delivery("account-a").unwrap().as_ref(), Some(&slot));
        let receipt = json!({"outcome":"accepted","version":"2"});
        let catalog = Connection::open(d.path().join("library.sqlite3")).unwrap();
        catalog.execute_batch("CREATE INDEX inject_failure ON delivery_slot(data)").unwrap();
        assert!(library.record_delivery_receipt("account-a", &slot.sequence, "digest", &receipt).is_err());
        assert_eq!(library.pending_delivery("account-a").unwrap().as_ref(), Some(&slot));
        catalog.execute_batch("DROP INDEX inject_failure").unwrap();
        library.record_delivery_receipt("account-a", &slot.sequence, "digest", &receipt).unwrap();
        assert!(library.record_delivery_receipt("account-a", &slot.sequence, "digest", &json!({})).is_err());
        slot.receipt = Some(receipt.clone());
        slot.state = "received".into();
        assert_eq!(library.pending_delivery("account-a").unwrap().as_ref(), Some(&slot));
        let raw: String = catalog.query_row(
            "SELECT data FROM delivery_slot WHERE typeof(data)='text' AND json_valid(data)",
            [], |r| r.get(0)).unwrap();
        assert_eq!(raw, serde_json::to_string(&slot).unwrap());
        store.acknowledge_upload("large", "digest", Some("2"), &receipt).unwrap();
        library.complete_delivery("account-a", &slot.sequence, "digest").unwrap();
        assert!(library.pending_delivery("account-a").unwrap().is_none());
    }

    #[test]
    fn prepared_bytes_and_identity_are_immutable() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        bound(&mut s);
        let intent = prepare(&mut s, "Pending");
        let token = s.status().unwrap().token;
        let mut changed = intent.clone();
        changed.payload.push(9);
        assert!(s.prepare_upload(&changed, &token).is_err());
        assert_eq!(s.pending_upload().unwrap(), Some(intent));
        let mut other = s.sync_binding().unwrap().unwrap();
        other.identity.account_id = "other-account".into();
        assert!(s.bind_sync(&other).is_err());
    }
    #[test]
    fn an_unpublished_or_wrong_base_cannot_claim_saved_content_is_synced() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        let mut binding = bound(&mut s);
        binding.base.name = "Different content".into();
        assert!(s.bind_sync(&binding).is_err());
        binding.base = sample();
        binding.remote_version = "0".into();
        assert!(s.bind_sync(&binding).is_err());
    }
    #[test]
    fn plain_binding_cannot_bypass_incarnation_adoption_checks() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        let mut binding = bound(&mut s);
        binding.identity.incarnation = "restored".into();
        assert!(s.bind_sync(&binding).is_err());
        assert_eq!(s.sync_binding().unwrap().unwrap().identity, identity());
    }
    #[test]
    fn detaching_keeps_the_content_and_lets_it_upload_as_a_new_identity_only() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        bound(&mut s);
        // An edit whose upload was prepared for the old identity and never sent.
        let stale = prepare(&mut s, "Edited before the reset");
        let (content, status) = s.saved().unwrap();
        let checkpoint = EditorCheckpoint {
            editor_id: "editor".into(),
            epoch: "one".into(),
            process_owner: "process".into(),
            target: json!({"kind":"transaction"}),
            baseline: Value::Null,
            draft: json!({"amount":"-"}),
        };
        s.checkpoint_editor(&checkpoint).unwrap();
        assert_eq!(s.detach_sync().unwrap(), Some(identity()));
        assert!(s.sync_binding().unwrap().is_none());
        assert!(s.pending_upload().unwrap().is_none(), "the old prepared upload must not survive");
        assert!(s.sync_dirty().unwrap());
        let (after, now) = s.saved().unwrap();
        assert_eq!((after, now.revision, now.token.as_str()), (content.clone(), status.revision, status.token.as_str()));
        assert_eq!(s.editor_checkpoints().unwrap(), [checkpoint]);
        // Nothing of the old identity can be prepared again: not its request, not an update to it.
        assert!(s.prepare_upload(&stale, &status.token).is_err());
        let fresh = RemoteIdentity {
            key_generation: "2".into(),
            catalog_epoch: "epoch-two".into(),
            budget_id: "remote-b".into(),
            incarnation: "incarnation-two".into(),
            ..identity()
        };
        let mut intent = UploadIntent {
            operation_id: "operation-two".into(),
            identity: fresh.clone(),
            expected_version: "1".into(),
            manifest: json!({"kind":"update"}),
            digest: "second-digest".into(),
            ..stale.clone()
        };
        assert!(s.prepare_upload(&intent, &status.token).is_err(), "a new identity starts from nothing");
        intent.expected_version = "0".into();
        intent.manifest = json!({"kind":"create"});
        s.prepare_upload(&intent, &status.token).unwrap();
        let receipt = json!({"outcome":"accepted","version":"1"});
        s.acknowledge_upload(&intent.operation_id, &intent.digest, Some("1"), &receipt).unwrap();
        let binding = s.sync_binding().unwrap().unwrap();
        assert_eq!((binding.identity, binding.remote_version.as_str(), binding.base), (fresh, "1", content));
        assert!(!s.sync_dirty().unwrap());
        // A second detach is as good as the first, and a file with no identity has none to end.
        s.forget_completed_upload(&intent.operation_id).unwrap();
        assert!(s.detach_sync().unwrap().is_some());
        assert_eq!(s.detach_sync().unwrap(), None);
        // A budget removed from its account is not brought back this way.
        s.set_sync_blocked(true).unwrap();
        assert!(s.detach_sync().is_err());
    }
    #[test]
    fn delivery_slot_cannot_substitute_bytes_for_the_prepared_budget_intent() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Budgets::load(d.path()).unwrap();
        let id = l.create().unwrap();
        let mut s = Store::open_budget(&l.database(&id).unwrap(), &id).unwrap();
        bound(&mut s);
        let i = prepare(&mut s, "Pending");
        assert!(l
            .prepare_delivery(
                "account-a",
                &i.operation_id,
                Some(&id),
                &i.manifest,
                &[9, 9],
                &i.metadata,
                &i.digest
            )
            .is_err());
        assert!(l.pending_delivery("account-a").unwrap().is_none());
        assert_eq!(l.account_state("account-a").unwrap()["nextSequence"], "1");
    }
    #[test]
    fn merge_content_base_and_intent_roll_back_together() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        let original = bound(&mut s);
        let token = s.status().unwrap().token;
        let mut remote = original.base.clone();
        remote.currency = "EUR".into();
        let mut merged = remote.clone();
        merged.name = "Local and remote".into();
        let binding = Binding {
            remote_version: "2".into(),
            base: remote,
            ..original.clone()
        };
        let intent = UploadIntent {
            operation_id: "merge-operation".into(),
            identity: identity(),
            expected_version: "2".into(),
            local_revision: -1,
            candidate: merged.clone(),
            manifest: json!({}),
            payload: vec![4],
            metadata: String::new(),
            digest: "merge-digest".into(),
        };
        s.connection.execute_batch("CREATE TRIGGER fail_preparation BEFORE INSERT ON sync_upload_v2 BEGIN SELECT RAISE(ABORT,'injected failure'); END;").unwrap();
        assert!(s
            .save_sync_v2(&merged, &token, &binding, Some(&intent))
            .is_err());
        assert_eq!(s.saved().unwrap().0, original.base);
        assert_eq!(s.sync_binding().unwrap(), Some(original));
        assert!(s.pending_upload().unwrap().is_none());
    }
    #[test]
    fn global_sequence_waits_for_per_budget_ack_and_restarts_idempotently() {
        let d = tempfile::tempdir().unwrap();
        let mut library = Budgets::load(d.path()).unwrap();
        let id = library.create().unwrap();
        let mut s = Store::open_budget(&library.database(&id).unwrap(), &id).unwrap();
        bound(&mut s);
        library.mark_available(&id).unwrap();
        let intent = prepare(&mut s, "Upload");
        let slot = library
            .prepare_delivery(
                "account-a",
                &intent.operation_id,
                Some(&id),
                &intent.manifest,
                &intent.payload,
                &intent.metadata,
                &intent.digest,
            )
            .unwrap();
        let receipt = json!({"accepted":true,"version":"2"});
        library
            .record_delivery_receipt("account-a", &slot.sequence, &slot.digest, &receipt)
            .unwrap();
        assert!(library
            .complete_delivery("account-a", &slot.sequence, &slot.digest)
            .is_err());
        s.acknowledge_upload(&intent.operation_id, &intent.digest, Some("2"), &receipt)
            .unwrap();
        drop(library);
        let mut library = Budgets::load(d.path()).unwrap();
        library
            .complete_delivery("account-a", &slot.sequence, &slot.digest)
            .unwrap();
        library
            .complete_delivery("account-a", &slot.sequence, &slot.digest)
            .unwrap();
        assert_eq!(
            library.account_state("account-a").unwrap()["nextSequence"],
            "2"
        );
        assert!(library.pending_delivery("account-a").unwrap().is_none());
    }
    #[test]
    fn replacing_a_restored_installation_drops_its_unanswered_request_and_keeps_the_edits() {
        let d = tempfile::tempdir().unwrap();
        let mut library = Budgets::load(d.path()).unwrap();
        let id = library.create().unwrap();
        let mut s = Store::open_budget(&library.database(&id).unwrap(), &id).unwrap();
        let binding = bound(&mut s);
        library.mark_available(&id).unwrap();
        // An earlier request completed, so this identity has moved past sequence 1.
        let first = prepare(&mut s, "First upload");
        let slot = library
            .prepare_delivery("account-a", &first.operation_id, Some(&id), &first.manifest, &first.payload, &first.metadata, &first.digest)
            .unwrap();
        let receipt = json!({"outcome":"rejected","code":"conflict"});
        library.record_delivery_receipt("account-a", &slot.sequence, &slot.digest, &receipt).unwrap();
        // The server has answered this one: it is completed, never abandoned.
        let answered = library.pending_delivery("account-a").unwrap().unwrap();
        assert!(library.replace_installation("account-a", &answered).is_err());
        s.acknowledge_upload(&first.operation_id, &first.digest, None, &receipt).unwrap();
        library.complete_delivery("account-a", &slot.sequence, &slot.digest).unwrap();
        s.forget_completed_upload(&first.operation_id).unwrap();
        let before = library.account_state("account-a").unwrap();
        assert_eq!(before["nextSequence"], "2");
        let mut state = before.clone();
        state["registered"] = json!(true);
        library.set_account_state("account-a", &state).unwrap();
        // The next request is the one the server refuses as behind its sequence.
        let second = prepare(&mut s, "Edit made after the restore");
        let other_id = library.create().unwrap();
        let mut other = Store::open_budget(&library.database(&other_id).unwrap(), &other_id).unwrap();
        bound(&mut other);
        let mut candidate = other.saved().unwrap().0;
        candidate.name = "Separate unsent budget".into();
        let edit = save(&mut other, &candidate);
        let orphan = UploadIntent {
            operation_id: "waiting".into(), candidate, local_revision: edit.revision,
            manifest: json!({"kind":"update","accountId":"account-a","installationId":before["installationId"]}),
            ..second.clone()
        };
        other.prepare_upload(&orphan, &edit.token).unwrap();
        let original = other.ordered_publication().unwrap();
        library.recover_unslotted("account-a", &mut other).unwrap();
        assert!(other.pending_request().unwrap().is_some());
        let stale = library
            .prepare_delivery("account-a", &second.operation_id, Some(&id), &second.manifest, &second.payload, &second.metadata, &second.digest)
            .unwrap();
        let cancelled = json!({"outcome":"cancelled","code":"installation_replaced"});
        s.acknowledge_upload(&second.operation_id, &stale.digest, None, &cancelled).unwrap();
        let installation = library.replace_installation("account-a", &stale).unwrap();
        let after = library.account_state("account-a").unwrap();
        assert_eq!(after["installationId"], installation);
        assert_ne!(after["installationId"], before["installationId"]);
        assert_eq!(after["nextSequence"], "1");
        assert_eq!(after["replacedInstallation"], before["installationId"]);
        for _ in 0..2 { library.recover_unslotted("account-a", &mut other).unwrap(); }
        assert!(other.pending_request().unwrap().is_none());
        assert_eq!(other.ordered_publication().unwrap(), original);
        assert!(other.sync_dirty().unwrap());
        assert_eq!(other.saved().unwrap().0.name, "Separate unsent budget");
        assert!(after.get("registered").is_none(), "the new identity must register");
        assert!(library.pending_delivery("account-a").unwrap().is_none());
        // The budget's last synced base is untouched and its changes still wait to upload.
        assert_eq!(s.sync_binding().unwrap(), Some(binding));
        assert!(s.sync_dirty().unwrap());
        assert!(s.pending_upload().unwrap().is_none());
        assert_eq!(s.saved().unwrap().0.name, "Edit made after the restore");
        // Under the new identity sequence 1 is a different request from the old identity's.
        s.forget_completed_upload(&second.operation_id).unwrap();
        let again = prepare(&mut s, "Edit made after the restore, and one more");
        let fresh = library
            .prepare_delivery("account-a", &again.operation_id, Some(&id), &again.manifest, &again.payload, &again.metadata, &again.digest)
            .unwrap();
        assert_eq!((fresh.sequence.as_str(), fresh.installation_id.as_str()), ("1", installation.as_str()));
    }
    #[test]
    fn control_receipt_requires_durable_local_application() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Budgets::load(d.path()).unwrap();
        let job = LifecycleJob {
            operation_id: "key-operation".into(),
            local_budget_id: None,
            kind: "keySetup".into(),
            payload: json!({}),
            state: "pending".into(),
            receipt: None,
        };
        l.enqueue_job(&job).unwrap();
        let slot = l
            .prepare_delivery(
                "account-a",
                &job.operation_id,
                None,
                &json!({"kind":"keySetup"}),
                &[],
                "",
                "digest",
            )
            .unwrap();
        let receipt = json!({"generation":"1"});
        l.record_delivery_receipt("account-a", &slot.sequence, &slot.digest, &receipt)
            .unwrap();
        assert!(l
            .complete_delivery("account-a", &slot.sequence, &slot.digest)
            .is_err());
        l.finish_job(&job.operation_id, &receipt).unwrap();
        l.complete_delivery("account-a", &slot.sequence, &slot.digest)
            .unwrap();
    }
    #[test]
    fn already_prepared_legacy_sql_is_fenced_after_schema_migration() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("b.db");
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch("CREATE TABLE metadata(id INTEGER PRIMARY KEY,revision INTEGER NOT NULL,saved_at TEXT NOT NULL,name TEXT NOT NULL,currency TEXT NOT NULL);INSERT INTO metadata VALUES(1,0,'','Old budget','SAR');PRAGMA user_version=2;").unwrap();
        let mut statement = legacy
            .prepare("UPDATE metadata SET name=?1 WHERE id=1")
            .unwrap();
        let mut modern = Store::open(&path).unwrap();
        assert!(statement.execute(["Legacy overwrite"]).is_err());
        assert!(legacy
            .execute("UPDATE metadata SET name='New legacy statement'", [])
            .is_err());
        let mut budget = modern.saved().unwrap().0;
        budget.name = "Modern save".into();
        save(&mut modern, &budget);
        assert_eq!(modern.saved().unwrap().0.name, "Modern save");
    }
    #[test]
    fn a_dead_process_checkpoint_keeps_its_draft_without_holding_incoming_changes() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        let binding = bound(&mut s);
        let checkpoint = |owner: String| EditorCheckpoint {
            editor_id: format!("editor-{owner}"),
            epoch: "one".into(),
            process_owner: owner,
            target: json!({"kind":"transaction"}),
            baseline: Value::Null,
            draft: json!({"amount":"-"}),
        };
        // The app was killed with a form open: the row stays, written by a process now gone.
        let orphan = checkpoint("1234-earlier-run".into());
        s.checkpoint_editor(&orphan).unwrap();
        assert!(s.live_editor_checkpoints().unwrap().is_empty());
        let mut incoming = binding.base.clone();
        incoming.name = "Changed on another device".into();
        let next = Binding {
            remote_version: "2".into(),
            base: incoming.clone(),
            ..binding.clone()
        };
        let token = s.status().unwrap().token;
        s.save_sync_v2(&incoming, &token, &next, None).unwrap();
        assert_eq!(s.saved().unwrap().0, incoming);
        assert_eq!(s.editor_checkpoints().unwrap(), [orphan.clone()]);
        // A form this process has open still holds them.
        let live = checkpoint(process_owner());
        s.checkpoint_editor(&live).unwrap();
        assert_eq!(s.live_editor_checkpoints().unwrap(), [live.clone()]);
        let mut later = incoming.clone();
        later.name = "Changed again".into();
        let after = Binding {
            remote_version: "3".into(),
            base: later.clone(),
            ..binding.clone()
        };
        let token = s.status().unwrap().token;
        assert!(s.save_sync_v2(&later, &token, &after, None).is_err());
        s.clear_editor_checkpoint(&live.editor_id, &live.epoch).unwrap();
        // Another incarnation replaces the budget, so it waits for the orphaned draft too.
        let mut restored = after.clone();
        restored.identity.incarnation = "restored".into();
        assert!(s.adopt_sync_v2(&later, &token, &restored).is_err());
        assert_eq!(s.saved().unwrap().0, incoming);
    }
    #[test]
    fn clean_restore_rebinds_but_dirty_or_checkpointed_content_is_preserved() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("b.db")).unwrap();
        let mut binding = bound(&mut s);
        s.set_sync_blocked(true).unwrap();
        binding.identity.incarnation = "restored".into();
        binding.remote_version = "3".into();
        binding.base.name = "Restored".into();
        let token = s.status().unwrap().token;
        s.adopt_sync_v2(&binding.base, &token, &binding).unwrap();
        assert!(!s.sync_blocked().unwrap());
        let mut edited = binding.base.clone();
        edited.name = "Keep my edit".into();
        save(&mut s, &edited);
        binding.identity.incarnation = "restored-again".into();
        binding.remote_version = "5".into();
        let token = s.status().unwrap().token;
        assert!(s.adopt_sync_v2(&binding.base, &token, &binding).is_err());
        assert_eq!(s.saved().unwrap().0, edited);
        let checkpoint = EditorCheckpoint {
            editor_id: "editor".into(),
            epoch: "one".into(),
            process_owner: "process".into(),
            target: json!({"field":"amount"}),
            baseline: Value::Null,
            draft: json!({"amount":"-"}),
        };
        s.checkpoint_editor(&checkpoint).unwrap();
        s.set_sync_blocked(true).unwrap();
        assert_eq!(s.editor_checkpoints().unwrap(), [checkpoint]);
        assert!(s.save(&edited, &token).is_err());
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub identity: RemoteIdentity,
    pub remote_version: String,
    pub acknowledged_local_revision: i64,
    #[serde(default, skip_serializing_if = "WriterState::empty")]
    pub writers: WriterState,
    pub base: Budget,
}

// A receive stamps the revision allocated by its transaction. Borrow the
// ledger and writer history while serializing that revision.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BindingRecord<'a> {
    identity: &'a RemoteIdentity,
    remote_version: &'a str,
    acknowledged_local_revision: i64,
    #[serde(skip_serializing_if = "WriterState::empty")]
    writers: &'a WriterState,
    base: &'a Budget,
}

/// The last accepted edit per property. A receipt past a gap proves delivery,
/// but its optimistic writers cannot be used to apply the missing pages.
pub type Writers = std::collections::BTreeMap<String, String>;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WriterState {
    pub confirmed: Writers,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Writers>,
}
impl WriterState {
    fn empty(&self) -> bool { self.confirmed.is_empty() && self.gap.is_none() }
}

/// The exact request prepared before HTTP. Neither a later save nor a retry may alter it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadIntent<C = Budget> {
    pub operation_id: String,
    pub identity: RemoteIdentity,
    pub expected_version: String,
    pub local_revision: i64,
    pub candidate: C,
    pub manifest: Value,
    pub payload: Vec<u8>,
    pub metadata: String,
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorCheckpoint {
    pub editor_id: String,
    pub epoch: String,
    #[serde(default)]
    pub process_owner: String,
    pub target: Value,
    pub baseline: Value,
    pub draft: Value,
}

/// Names this process on the editor checkpoints it writes: different in every run of the app.
pub fn process_owner() -> String {
    static OWNER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    OWNER
        .get_or_init(|| format!("{}-{}", std::process::id(), crate::budgets::new_id()))
        .clone()
}

pub fn decimal(value: &str) -> Result<u64> {
    if value.is_empty()
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|c| c.is_ascii_digit())
    {
        return Err("Invalid decimal sync version.".into());
    }
    value
        .parse()
        .map_err(|_| "Sync version exceeds the supported range.".into())
}
pub fn valid_identity(identity: &RemoteIdentity) -> Result<()> {
    if [
        &identity.account_id,
        &identity.budget_id,
        &identity.incarnation,
        &identity.catalog_epoch,
    ]
    .iter()
    .any(|s| s.is_empty() || s.len() > 256)
    {
        return Err("Incomplete sync identity.".into());
    }
    decimal(&identity.key_generation)?;
    Ok(())
}

/// The storage protocol this connection writes as: the newest this build knows (see `format`).
/// An older app registers its own constant, which the storage triggers compare.
pub(crate) fn register_writer(connection: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    connection
        .create_scalar_function(
            "urbudget_storage_protocol",
            0,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |_| Ok(crate::format::ORDERED_WRITER as i64),
        )
        .map_err(|e| e.to_string())
}

/// Called inside Store's schema transaction. A connection opened by an older application
/// cannot evaluate these triggers, including after SQLite reparses a cached old statement.
pub(crate) fn install_schema(connection: &Connection) -> Result<()> {
    connection.execute_batch("
        CREATE TABLE IF NOT EXISTS sync_edit_log(edit_id TEXT PRIMARY KEY, revision INTEGER NOT NULL, version TEXT NOT NULL,
            ordinal INTEGER NOT NULL, outcome TEXT NOT NULL, path_count INTEGER NOT NULL, recovery BLOB, trace BLOB);
        CREATE TABLE IF NOT EXISTS sync_catchup(id INTEGER PRIMARY KEY CHECK(id=1), through TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_local_lineage(edit_id TEXT PRIMARY KEY, predecessors BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS local_requests(request_id TEXT PRIMARY KEY, fingerprint TEXT NOT NULL, revision INTEGER NOT NULL, patch BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_execution(operation_id TEXT PRIMARY KEY, digest TEXT NOT NULL, body BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_history_roots(id INTEGER PRIMARY KEY CHECK(id=1), revisions TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_reversals(revision INTEGER PRIMARY KEY, body BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_authored(revision INTEGER PRIMARY KEY, body BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS resource_access(id INTEGER PRIMARY KEY CHECK(id=1),account_id TEXT NOT NULL,grant_id TEXT NOT NULL,revision INTEGER NOT NULL,role TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS own_record(id INTEGER PRIMARY KEY CHECK(id=1),stamp INTEGER NOT NULL,learned TEXT NOT NULL,known BLOB NOT NULL);
        CREATE TRIGGER IF NOT EXISTS check_resource_write BEFORE INSERT ON sync_authored
          WHEN EXISTS(SELECT 1 FROM resource_access WHERE role NOT IN ('editor','owner'))
          BEGIN SELECT RAISE(ABORT,'read_only'); END;
        CREATE INDEX IF NOT EXISTS sync_reversal_targets ON sync_authored(json_extract(CAST(body AS TEXT),'$.action.reverseOf'));
        CREATE INDEX IF NOT EXISTS sync_pending_creations ON sync_authored(revision)
            WHERE coalesce(json_array_length(CAST(body AS TEXT),'$.createdTransactions'),1)>0;
        CREATE INDEX IF NOT EXISTS sync_pending_deletions ON sync_authored(revision)
            WHERE coalesce(json_array_length(CAST(body AS TEXT),'$.deletedTransactions'),1)>0;
        CREATE INDEX IF NOT EXISTS sync_log_revision ON sync_edit_log(revision);
        CREATE TABLE IF NOT EXISTS sync_notices_v2(id INTEGER PRIMARY KEY CHECK(id=1), scope TEXT NOT NULL, version TEXT NOT NULL, token TEXT NOT NULL, messages TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_binding_v2(id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL CHECK(json_valid(data)));
        CREATE INDEX IF NOT EXISTS sync_binding_header ON sync_binding_v2(
            json_extract(data,'$.identity','$.remoteVersion','$.acknowledgedLocalRevision'));
        CREATE TABLE IF NOT EXISTS sync_upload_v2(operation_id TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(rtrim(data))), state TEXT NOT NULL CHECK(state IN ('prepared','terminal')), receipt TEXT CHECK(receipt IS NULL OR json_valid(receipt)));
        CREATE UNIQUE INDEX IF NOT EXISTS sync_one_prepared_upload ON sync_upload_v2(state) WHERE state='prepared';
        CREATE TABLE IF NOT EXISTS sync_local_state(id INTEGER PRIMARY KEY CHECK(id=1), dirty INTEGER NOT NULL DEFAULT 1, blocked INTEGER NOT NULL DEFAULT 0, retired INTEGER NOT NULL DEFAULT 0);
        INSERT OR IGNORE INTO sync_local_state(id) VALUES(1);
        CREATE TABLE IF NOT EXISTS editor_checkpoints(editor_id TEXT PRIMARY KEY, epoch TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
    ").map_err(|e| e.to_string())?;
    suffix::install(connection)?;
    // Preserve the index name for older readers using INDEXED BY. Either
    // projection also works with the other index via a singleton table read.
    if !connection.is_autocommit() && legacy_header(connection)? {
        connection.execute_batch("DROP INDEX sync_binding_header;
            CREATE INDEX sync_binding_header ON sync_binding_v2(
                json_extract(data,'$.identity','$.remoteVersion','$.acknowledgedLocalRevision'));")
            .map_err(|e| e.to_string())?;
    }
    if !connection.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('sync_edit_log') WHERE name='trace')", [], |row| row.get::<_,bool>(0)).map_err(|e|e.to_string())? {
        connection.execute_batch("ALTER TABLE sync_edit_log ADD COLUMN trace BLOB;").map_err(|e|e.to_string())?;
    }
    // A file from the earlier sharing preview stored the account separately.
    // A missing identity must leave it closed, never rebind it to the current user.
    if !connection.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('resource_access') WHERE name='account_id')", [], |r| r.get::<_, bool>(0)).map_err(|e| e.to_string())? {
        let tx = connection.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute_batch("ALTER TABLE resource_access ADD COLUMN account_id TEXT NOT NULL DEFAULT '';
            UPDATE resource_access SET role='removed' WHERE role='revoked';").map_err(|e| e.to_string())?;
        if has_table(&tx, "resource_session")? {
            tx.execute_batch("UPDATE resource_access SET account_id=coalesce((SELECT account FROM resource_session WHERE id=1),'');").map_err(|e|e.to_string())?;
        }
        tx.execute_batch("UPDATE resource_access SET account_id=coalesce((SELECT json_extract(data,'$.identity.accountId') FROM sync_binding_v2 WHERE id=1),'') WHERE account_id='';").map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    let has_retired = {
        let mut query = connection
            .prepare("PRAGMA table_info(sync_local_state)")
            .map_err(|e| e.to_string())?;
        let fields = query
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?;
        fields
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
            .iter()
            .any(|name| name == "retired")
    };
    if !has_retired {
        connection
            .execute_batch(
                "ALTER TABLE sync_local_state ADD COLUMN retired INTEGER NOT NULL DEFAULT 0;",
            )
            .map_err(|e| e.to_string())?;
    }
    for table in [
        "metadata",
        "accounts",
        "categories",
        "transactions",
        "assignments",
        "assignment_extras",
        "budget_extras",
        "sync_local_lineage",
        "sync_execution",
        "local_requests",
        "sync_history_roots",
        "sync_reversals",
        "sync_authored",
        "sync_edit_log",
        "sync_base",
        "sync_binding_v2",
        "sync_upload_v2",
        "sync_local_state",
        "editor_checkpoints",
    ] {
        for action in ["INSERT", "UPDATE", "DELETE"] {
            connection.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS storage_v3_{table}_{action} BEFORE {action} ON {table} BEGIN SELECT CASE WHEN urbudget_storage_protocol() < 3 THEN RAISE(ABORT, 'This budget requires a newer UrBudget storage writer.') END; END;"))
                .map_err(|e| e.to_string())?;
        }
    }
    for table in [
        "accounts",
        "categories",
        "transactions",
        "assignments",
        "assignment_extras",
        "budget_extras",
    ] {
        for action in ["INSERT", "UPDATE", "DELETE"] {
            connection.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS sync_dirty_{table}_{action} AFTER {action} ON {table} BEGIN UPDATE sync_local_state SET dirty=1 WHERE id=1; END;"))
                .map_err(|e| e.to_string())?;
        }
    }
    for table in [
        "metadata",
        "accounts",
        "categories",
        "transactions",
        "assignments",
        "assignment_extras",
        "budget_extras",
        "sync_local_lineage",
        "sync_execution",
        "local_requests",
        "sync_history_roots",
        "sync_reversals",
        "sync_authored",
        "sync_edit_log",
        "sync_base",
        "sync_binding_v2",
        "sync_upload_v2",
        "editor_checkpoints",
    ] {
        for action in ["INSERT", "UPDATE", "DELETE"] {
            connection.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS retired_storage_{table}_{action} BEFORE {action} ON {table} WHEN (SELECT retired FROM sync_local_state WHERE id=1)=1 BEGIN SELECT RAISE(ABORT,'This budget moved to newer managed storage. Reopen UrBudget.'); END;")).map_err(|e|e.to_string())?;
        }
    }
    connection.execute_batch("CREATE TRIGGER IF NOT EXISTS sync_dirty_metadata AFTER UPDATE OF revision,name,currency ON metadata BEGIN UPDATE sync_local_state SET dirty=1 WHERE id=1; END;")
        .map_err(|e| e.to_string())
}

/// The tables storage-protocol triggers guard, beside the `storage_v3_*` ones above.
const GUARDED: [&str; 12] = [
    "metadata",
    "accounts",
    "categories",
    "transactions",
    "assignments",
    "assignment_extras",
    "budget_extras",
    "sync_base",
    "sync_binding_v2",
    "sync_upload_v2",
    "sync_local_state",
    "editor_checkpoints",
];

/// Fences writers older than storage protocol 4. Called only inside the transaction that adopts
/// a budget's schema 3: a schema change reprepares every statement, so even a connection an older
/// app already holds open is refused at its next write. Never on an ordinary open.
pub(crate) fn install_writer_floor(connection: &Connection, floor: u32) -> Result<()> {
    // Historical floors retain their exact table set. The journal was
    // introduced with writer 6 and is protected with the budget itself.
    let tables = ["sync_authored", "sync_catchup","sync_edit_log"];
    let protected = if floor >= 9 { &tables[..] } else if floor>=7 {&tables[..2]} else { &[] };
    for table in GUARDED.into_iter().chain(protected.iter().copied()) {
        for action in ["INSERT", "UPDATE", "DELETE"] {
            connection.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS storage_v{floor}_{table}_{action} BEFORE {action} ON {table} BEGIN SELECT CASE WHEN urbudget_storage_protocol() < {floor} THEN RAISE(ABORT, 'This budget requires a newer UrBudget storage writer.') END; END;"))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(crate) fn action_writer_installed(db: &Connection) -> Result<bool> {
    // The v9 journal already forbids a return to the legacy writer.
    Ok(has_writer(db, 9)? || has_writer(db, 10)? || has_writer(db, 11)? || has_writer(db, 12)? || has_writer(db, 13)? || has_writer(db, crate::format::ORDERED_WRITER)?)
}

fn has_writer(db: &Connection, floor:u32) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='trigger' AND name=?1)",
        [format!("storage_v{floor}_metadata_INSERT")],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

pub(crate) fn ensure_action_writer(db: &Connection) -> Result<()> {
    if !has_writer(db, crate::format::ORDERED_WRITER)? {
        install_writer_floor(db, crate::format::ORDERED_WRITER)?;
    }
    Ok(())
}

// Read only the authenticated writer index, without decoding a second ledger.
pub(crate) fn checkpoint_writers(connection: &Connection) -> Result<Writers> {
    confirmed::snapshot(connection, writers_in_snapshot)
}
fn writers_in_snapshot(connection:&Connection)->Result<Writers> {
    if confirmed::active(connection)? || suffix::tip(connection)?.is_some() {
        let writers = read_binding(connection)?.ok_or("Missing sync checkpoint.")?.writers;
        return Ok(writers.gap.unwrap_or(writers.confirmed));
    }
    let raw: Option<String> = connection.query_row(
        "SELECT coalesce(json_extract(data,'$.writers.gap'), json_extract(data,'$.writers.confirmed'), '{}')
         FROM sync_binding_v2 WHERE id=1", [], |r| r.get(0)
    ).optional().map_err(|e| e.to_string())?;
    raw.map(|s| serde_json::from_str(&s).map_err(|e| format!("Unreadable writer history: {e}")))
        .transpose().map(Option::unwrap_or_default)
}

// SQLite already holds the text until the row callback returns. Frozen
// uploads include a byte array in the legacy JSON representation, so an
// additional String can be several times the size of the encrypted image.
pub(crate) fn json_column<T: serde::de::DeserializeOwned>(r: &rusqlite::Row<'_>) -> Result<T> {
    let text = r.get_ref(0).map_err(|e| e.to_string())?.as_str().map_err(|e| e.to_string())?;
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn matches_binding(db: &Connection, expected: &Binding) -> Result<bool> {
    confirmed::snapshot(db, |c| matches_in_snapshot(c, expected))
}
fn matches_in_snapshot(db: &Connection, expected: &Binding) -> Result<bool> {
    #[cfg(feature = "test-support")]
    let _profile = crate::test_support::sync_metrics::span("parent_verify");
    if confirmed::active(db)? || suffix::tip(db)?.is_some() {
        return Ok(read_binding(db)?.as_ref() == Some(expected));
    }
    db.query_row(&format!("SELECT {} FROM sync_binding_v2 WHERE id=1", frozen::SOURCE), [], |r| {
        Ok(frozen::matches(db, "sync_binding_v2", r, expected).and_then(|same| {
            if same { return Ok(true); }
            frozen::read::<Binding>(db, "sync_binding_v2", r).map(|current| &current == expected)
        }))
    }).optional().map_err(|e| e.to_string())?.unwrap_or(Ok(false))
}

pub(crate) fn read_binding(connection: &Connection) -> Result<Option<Binding>> {
    read_parent(connection).map(|(b,_)| b)
}

pub(crate) fn read_parent(connection: &Connection) -> Result<(Option<Binding>, Option<confirmed::Proof>)> {
    confirmed::snapshot(connection, |db| {
        if confirmed::active(db)? {
            let (binding, proof) = confirmed::read(db)?;
            Ok((Some(binding), Some(proof)))
        } else {
            Ok((legacy_binding(db)?, None))
        }
    })
}

fn legacy_binding(connection: &Connection) -> Result<Option<Binding>> {
    #[cfg(feature = "test-support")]
    let _profile = crate::test_support::sync_metrics::span("parent_load");
    let result = connection
        .query_row(&format!("SELECT {} FROM sync_binding_v2 WHERE id=1", frozen::SOURCE), [],
            |r| Ok(frozen::read(connection, "sync_binding_v2", r).and_then(|b| suffix::replay(connection,b))))
        .optional().map_err(|e| e.to_string())?
        .transpose().map_err(|e| format!("Unreadable sync ancestry: {e}"))?;
    #[cfg(feature = "test-support")]
    if let Some(binding) = &result {
        crate::test_support::sync_metrics::count("parent_writer_entries", binding.writers.confirmed.len());
    }
    Ok(result)
}
pub(crate) fn write_binding(connection: &Connection, binding: &Binding) -> Result<()> {
    write_binding_at(connection, binding, binding.acknowledged_local_revision)
}

pub(crate) fn write_binding_at(connection: &Connection, binding: &Binding, revision: i64) -> Result<()> {
    if confirmed::active(connection)? {
        return Err(crate::format::update_required());
    }
    write_checkpoint(connection, binding, revision, "sync_binding_v2")
}

fn write_checkpoint(connection: &Connection, binding: &Binding, revision: i64, table: &str) -> Result<()> {
    #[cfg(feature = "test-support")]
    let _profile = crate::test_support::sync_metrics::span("parent_replace");
    valid_identity(&binding.identity)?;
    decimal(&binding.remote_version)?;
    crate::domain::validate(&binding.base)?;
    let record = BindingRecord {
        identity: &binding.identity,
        remote_version: &binding.remote_version,
        acknowledged_local_revision: revision,
        writers: &binding.writers,
        base: &binding.base,
    };
    // Let SQLite keep the only serialized copy while updating the
    // expression index and validating the new ledger.
    let mut statement = connection.prepare(
        &format!("INSERT INTO {table} VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data"),
    ).map_err(|e| e.to_string())?;
    let json = frozen::binding_json(&record)?;
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("binding_write_bytes", json.len());
    statement.raw_bind_parameter(1, json).map_err(|e| e.to_string())?;
    statement.raw_execute().map_err(|e| e.to_string())?;
    Ok(())
}

// The durable inputs select exactly one transition. Unknown delivery stays
// prepared. A terminal receipt may be retried across a library crash.
#[derive(Debug, PartialEq)]
enum Resolution<'a> {
    Repeat,
    Rejected,
    Advance(&'a str),
    FetchThrough(&'a str),
}

impl<C> UploadIntent<C> {
    fn resolution<'a>(&self, state: &str, previous: Option<&str>, version: Option<&'a str>, receipt: &Value) -> Result<Resolution<'a>> {
        if receipt.get("outcome").is_some_and(|v| (v == "accepted") != version.is_some())
            || receipt.pointer("/budget/version").is_some_and(|v| version.is_some_and(|s| v != s)) {
            return Err("Receipt does not match the upload outcome.".into());
        }
        match (state, previous) {
            ("terminal", Some(raw)) if serde_json::from_str::<Value>(raw).is_ok_and(|prior| prior == *receipt) => return Ok(Resolution::Repeat),
            ("terminal", _) => return Err("The server returned a different result for a completed operation.".into()),
            ("prepared", None) => {}
            _ => return Err("Invalid delivery state.".into()),
        }
        let Some(version) = version else { return Ok(Resolution::Rejected) };
        let next = decimal(version)?;
        let parent = decimal(&self.expected_version)?;
        if next <= parent { return Err("Accepted sync version did not advance.".into()); }
        Ok(if matches!(self.manifest["payload"]["context"]["writer"].as_str(), Some("actions-1" | "effects-1" | "effects-base-1")) && next != parent + 1 {
            Resolution::FetchThrough(version)
        } else {
            Resolution::Advance(version)
        })
    }
}

pub(crate) fn write_intent(connection: &rusqlite::Transaction<'_>, intent: &UploadIntent) -> Result<()> {
    validate_intent(intent)?;
    write_record(connection, intent)
}

fn validate_intent(intent: &UploadIntent) -> Result<()> {
    valid_identity(&intent.identity)?;
    decimal(&intent.expected_version)?;
    if intent.operation_id.is_empty() || intent.digest.is_empty() {
        return Err("Upload intent requires an operation ID and request digest.".into());
    }
    crate::domain::validate(&intent.candidate)
}

fn write_record<C: Serialize>(connection: &rusqlite::Transaction<'_>, intent: &UploadIntent<C>) -> Result<()> {
    let existing = connection
        .query_row(
            &format!("SELECT {},state FROM sync_upload_v2 WHERE operation_id=?1", frozen::SOURCE),
            [&intent.operation_id],
            |r| if r.get::<_,String>(2)? == "prepared" {
                Ok(frozen::matches(connection, "sync_upload_v2", r, intent))
            } else { Ok(Ok(false)) },
        )
        .optional().map_err(|e| e.to_string())?.transpose()?;
    match existing {
        Some(true) => Ok(()),
        Some(false) => Err("An immutable sync operation cannot be reused or changed.".into()),
        None => frozen::intent(connection, intent),
    }
}

// Local review messages never travel on the advisory channel. Keep a token for the
// exact set shown so a dismissal cannot erase a newer warning from another window.
pub(crate) fn write_notices(db: &Connection, binding: &Binding, notes: &[String]) -> Result<()> {
    if notes.is_empty() { return Ok(()) }
    let scope = serde_json::to_string(&binding.identity).map_err(|e|e.to_string())?;
    let prior: Option<String> = db.query_row("SELECT messages FROM sync_notices_v2 WHERE id=1 AND scope=?1",
        [&scope], |r|r.get(0)).optional().map_err(|e|e.to_string())?;
    let mut messages: Vec<String> = serde_json::from_str(prior.as_deref().unwrap_or("[]")).map_err(|e|e.to_string())?;
    for message in notes {
        if !messages.contains(message) {messages.push(message.clone());}
    }
    db.execute("INSERT OR REPLACE INTO sync_notices_v2 VALUES(1,?1,?2,?3,?4)",
        params![scope, binding.remote_version, crate::budgets::new_id(), serde_json::to_string(&messages).map_err(|e|e.to_string())?])
        .map_err(|e|e.to_string())?;
    Ok(())
}

/// An indexed routing hint. Equality never proves the contents of a binding.
/// Re-read the binding, personal state and revision under the publication lock.
#[derive(PartialEq, Eq, Debug)]
pub struct PublicationHint {
    token: String,
    changes: u64,
    personal: u64,
}

/// Scheduling only. Any delivery or local write still reads the full binding
/// and verifies its evidence in the normal store transaction.
#[derive(Debug, PartialEq, Eq)]
pub enum SyncProbe {
    Prepared,
    Terminal,
    Changed,
    /// With the position it is at ([`position`]).
    Clean(RemoteIdentity, String),
}

/// How far a copy has come: the budget's version and, in a shared budget, the stamp of this
/// person's own record beside it. A copy is behind when either is.
pub fn position(version: &str, stamp: u64) -> String {
    if stamp == 0 { version.into() } else { format!("{version}+{stamp}") }
}
/// A file nobody opened since the update hasn't got the tables a shared budget needs.
pub(crate) fn has_table(db: &Connection, name: &str) -> Result<bool> {
    db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name=?1)", [name], |r| r.get(0)).map_err(|e| e.to_string())
}
pub(crate) fn access_row(db: &Connection) -> Result<Option<(String, String)>> {
    if !has_table(db, "resource_access")? { return Ok(None); }
    db.query_row("SELECT account_id,role FROM resource_access", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional().map_err(|e| e.to_string())
}
/// Why the budget in `folder` can't be read here now, if it can't.
pub(crate) fn closed(db: &Connection, folder: &std::path::Path) -> Result<Option<crate::gate::Answer>> {
    Ok(match access_row(db)? {
        None => None,
        Some((account, role)) if !account.is_empty() && matches!(role.as_str(), "owner" | "editor" | "viewer") =>
            crate::gate::closed(folder, &account),
        Some(_) => Some(crate::gate::Answer::SignIn),
    })
}
pub(crate) fn check_access(db: &Connection, folder: &std::path::Path) -> Result<()> {
    closed(db, folder)?.map_or(Ok(()), crate::gate::Answer::check)
}
fn own_stamp(db: &Connection) -> Result<u64> {
    if !has_table(db, "own_record")? { return Ok(0); }
    let stamp: Option<i64> = db.query_row("SELECT stamp FROM own_record", [], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    u64::try_from(stamp.unwrap_or_default()).map_err(|e| e.to_string())
}

/// This person's own fields of a shared budget, as their devices last agreed on them, and the
/// names the others' newer apps use. A private budget has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnRecord {
    pub stamp: u64,
    pub view: crate::audience::View,
    pub known: crate::audience::Personal,
}

// SQLite maintains this index in the same transaction as the binding. Scanning
// the singleton index avoids reading the ledger embedded in the table row.
const LEGACY_HEADER: &str = "SELECT json_extract(data,'$.identity'), json_extract(data,'$.remoteVersion'),
    json_extract(data,'$.acknowledgedLocalRevision') FROM sync_binding_v2 INDEXED BY sync_binding_header";

fn legacy_header(db: &Connection) -> Result<bool> {
    db.query_row("SELECT count(*)=3 FROM pragma_index_info('sync_binding_header')", [], |r| r.get(0))
        .map_err(|e| e.to_string())
}

const HEADER: &str = "SELECT json_extract(data,'$.identity','$.remoteVersion','$.acknowledgedLocalRevision')
    FROM sync_binding_v2 INDEXED BY sync_binding_header";

pub(crate) fn binding_header(db: &Connection) -> Result<Option<(RemoteIdentity, String, i64)>> {
    confirmed::snapshot(db, |c| {
        if confirmed::active(c)? {
            let h = confirmed::read(c)?.0;
            return Ok(Some((h.identity, h.remote_version, h.acknowledged_local_revision)));
        }
        legacy_header_and_suffix(c)
    })
}

fn legacy_header_and_suffix(db: &Connection) -> Result<Option<(RemoteIdentity, String, i64)>> {
    let checkpoint = checkpoint_header(db)?;
    match (checkpoint, suffix::tip(db)?) {
        (Some((identity,_,_)), Some((version,revision))) => Ok(Some((identity,version,revision))),
        (None, Some(_)) => Err("Missing sync checkpoint.".into()),
        (header, None) => Ok(header),
    }
}

fn checkpoint_header(db: &Connection) -> Result<Option<(RemoteIdentity, String, i64)>> {
    // A read-only probe can precede the first writable open after upgrading.
    // Use the installed expression so idle probes never parse an entire ledger.
    if legacy_header(db)? {
        let header: Option<(String, String, i64)> = db.query_row(LEGACY_HEADER, [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        }).optional().map_err(|e| e.to_string())?;
        return header.map(|(raw, version, ack)| {
            let identity = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            Ok((identity, version, ack))
        }).transpose();
    }
    let header: Option<String> = db.query_row(HEADER, [], |r| r.get(0))
        .optional().map_err(|e| e.to_string())?;
    header.map(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string())).transpose()
}

// Both the scheduler and the displayed status must see prepared sends
// and gaps left by an accepted receipt, even after a process restart.
pub(crate) fn has_local_work(db: &Connection) -> Result<bool> {
    confirmed::snapshot(db, |c| {
        journal::history::check_pair(c)?;
        c.query_row("SELECT dirty OR EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='prepared')
            OR ?1 OR EXISTS(SELECT 1 FROM sync_authored)
         FROM sync_local_state WHERE id=1", [confirmed::has_gap(c)?], |r|r.get(0)).map_err(|e|e.to_string())
    })
}

/// UI status is durable in both directions. A clean journal can still be
/// behind the catalog, even when no sync pass has run since a restart.
pub(crate) fn pending_work(db: &Connection, head: Option<&crate::budgets::CatalogHead>) -> Result<bool> {
    let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
    if has_local_work(&tx)? { return Ok(true); }
    let Some(head) = head else { return Ok(true) };
    if head.state != "active" { return Ok(false); }
    let stamp = own_stamp(&tx)?;
    Ok(!matches!(binding_header(&tx)?, Some((id, version, _))
        if id == head.identity() && position(&version, stamp) == head.position()))
}

/// Only the redacted, fully validated counters used by the local diagnostic.
/// Never send a checkpoint, writer identities or row contents to the script.
pub fn confirmed_counters(path: &std::path::Path) -> Result<Value> {
    Store::inspect_file(path, |db| {
        journal::request(db, None)?;
        let (_, proof) = confirmed::read(db)?;
        Ok(serde_json::json!({
            "appliedThrough": proof.head.version,
            "confirmedSteps": proof.head.steps,
            "confirmedPages": proof.head.pages,
        }))
    })
}

impl Store {
    pub fn sync_probe(path: &std::path::Path) -> Result<SyncProbe> {
        Self::inspect_file(path, |tx| {
            if confirmed::active(tx)? {
                journal::request(tx, None)?;
                #[cfg(feature = "history-qa")]
                if history_qa::allowed(path) && history_qa::terminal(tx)?.is_some() {
                    return Ok(SyncProbe::Terminal);
                }
            } else {
                crate::store::check_versions(tx)?;
            }
            if !confirmed::active(tx)? && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='terminal')", [], |r| r.get::<_,bool>(0)
            ).map_err(|e| e.to_string())? {
                return Ok(SyncProbe::Terminal);
            }
            let (prepared, changed, revision): (bool, bool, i64) = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='prepared'),
                        dirty OR blocked OR retired OR ?1
                        OR EXISTS(SELECT 1 FROM sync_authored) OR EXISTS(SELECT 1 FROM sync_notices_v2),
                        (SELECT revision FROM metadata WHERE id=1)
                 FROM sync_local_state WHERE id=1", [confirmed::has_gap(tx)?], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            ).map_err(|e| e.to_string())?;
            if prepared {
                return Ok(SyncProbe::Prepared);
            }
            if changed {
                return Ok(SyncProbe::Changed);
            }
            match binding_header(tx)? {
                Some((identity, version, ack)) if ack == revision && version != "0" => {
                    Ok(SyncProbe::Clean(identity, position(&version, own_stamp(tx)?)))
                }
                _ => Ok(SyncProbe::Changed),
            }
        })
    }

    pub fn sync_notices(&self, account: &str) -> Result<Option<(String,Vec<String>)>> {
        let row: Option<(String,String,String)> = self.connection.query_row(
            "SELECT token,messages,scope FROM sync_notices_v2 WHERE id=1", [],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(|e|e.to_string())?;
        let Some((token,raw,scope)) = row else { return Ok(None) };
        let identity: RemoteIdentity = serde_json::from_str(&scope).map_err(|e|e.to_string())?;
        if identity.account_id != account || !self.sync_binding()?.is_some_and(|b| b.identity==identity) {return Ok(None)}
        Ok(Some((token,serde_json::from_str(&raw).map_err(|e|e.to_string())?)))
    }
    pub fn dismiss_notices(&self, account:&str, token:&str) -> Result<()> {
        if self.sync_notices(account)?.is_some_and(|(id,_)|id==token) {
            self.connection.execute("DELETE FROM sync_notices_v2 WHERE token=?1",[token]).map_err(|e|e.to_string())?;
        }
        Ok(())
    }

    /// Only bypass eager reconciliation for an ordinary queue with a matching
    /// head. Upgrades, catch-up, prepared sends and unconfirmed legacy edits
    /// stay on the original path. Read the small fields from one snapshot.
    pub fn publication_hint(
        &self,
        identity: &RemoteIdentity,
        version: &str,
        shared: Option<(&str, u64, &str, u64)>,
    ) -> Result<Option<PublicationHint>> {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("route");
        let tx = self.connection.unchecked_transaction().map_err(|e| e.to_string())?;
        let plain: bool = tx.query_row(
            "SELECT dirty AND NOT blocked AND NOT retired
             AND EXISTS (SELECT 1 FROM sync_authored)
             AND NOT EXISTS (SELECT 1 FROM sync_upload_v2 WHERE state='prepared')
             FROM sync_local_state WHERE id=1", [], |r| r.get(0)
        ).map_err(|e| e.to_string())?;
        let ready = confirmed::can_prepare(&tx)?;
        #[cfg(feature = "history-qa")]
        let ready = ready || (history_qa::enabled(&tx)? && !confirmed::has_gap(&tx)?);
        if !plain || !ready || version == "0" || !binding_header(&tx)?.is_some_and(|(id, v, ack)|
            id == *identity && v == version && ack >= 0)
        {
            return Ok(None);
        }
        let personal = own_stamp(&tx)?;
        match (shared, crate::store::access_stamp(&tx)?) {
            (None, None) => {}
            (Some((grant, revision, role, minimum)), Some((account, g, r, current)))
                if account == identity.account_id && grant == g && u64::try_from(r) == Ok(revision)
                    && role == current && matches!(role, "owner" | "editor")
                    && personal >= minimum => {}
            _ => return Ok(None),
        }
        Ok(Some(PublicationHint {
            token: self.status()?.token,
            changes: self.connection.total_changes(),
            personal,
        }))
    }

    pub fn sync_binding(&self) -> Result<Option<Binding>> {
        read_binding(&self.connection)
    }

    /// Compare the entire verified parent across a download, including writers
    /// and base. Only older or differently formatted rows need a second decode.
    pub fn matches_sync_binding(&self, expected: &Binding) -> Result<bool> {
        matches_binding(&self.connection, expected)
    }

    /// Establishes verified ancestry. Callers must never infer this from budget names.
    pub fn bind_sync(&mut self, binding: &Binding) -> Result<()> {
        let (mut saved, status) = self.saved()?;
        for key in crate::store::HEAVY_EXTRAS {
            saved.extra.remove(*key);
        }
        if binding.acknowledged_local_revision == status.revision
            && (binding.remote_version == "0" || binding.base != saved)
        {
            return Err("Unpublished or different content cannot be marked acknowledged.".into());
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        if tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='prepared')",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())?
        {
            return Err("Resolve the pending sync operation before changing its binding.".into());
        }
        if let Some(previous) = read_binding(&tx)? {
            if previous.identity != binding.identity {
                return Err(
                    "Changing a sync identity requires checked adoption or a new local copy."
                        .into(),
                );
            }
            if decimal(&binding.remote_version)? < decimal(&previous.remote_version)? {
                return Err("An older remote version cannot replace verified ancestry.".into());
            }
        }
        if binding.acknowledged_local_revision == status.revision {
            crate::ordered_edits::retire(&tx, status.revision)?;
        }
        write_binding(&tx, binding)?;
        let revision: i64 = tx
            .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE sync_local_state SET dirty=?1 WHERE id=1",
            [revision != binding.acknowledged_local_revision],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }
    /// Ends this file's tie to the cloud identity it synced as and keeps everything else, so the
    /// budget can be enrolled again as a new one. For the device that reset the account key: the
    /// reset deleted that identity from the server with all that was sealed under the old key,
    /// so nothing here can be acknowledged against it again.
    ///
    /// An upload prepared for the old identity goes with it. The caller holds no delivery for
    /// this budget, so that request never left this device, and the server would refuse it now.
    /// The saved budget, its revision, its drafts and its backups stay as they are, and the
    /// content counts as not uploaded yet. Returns the identity it had, `None` if it had none.
    ///
    /// A budget its owner shared goes back to being theirs alone: resetting ended the sharing.
    pub fn detach_sync(&mut self) -> Result<Option<RemoteIdentity>> {
        self.require_resource_owner()?;
        self.check_sync_writable()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let previous = read_binding(&tx)?;
        if confirmed::active(&tx)? { return Err(crate::format::update_required()); }
        tx.execute_batch(
            "DELETE FROM sync_execution; DELETE FROM sync_local_lineage; DELETE FROM local_requests; DELETE FROM sync_history_roots; DELETE FROM sync_reversals; DELETE FROM sync_edit_log; DELETE FROM sync_catchup; DELETE FROM sync_authored; DELETE FROM sync_binding_v2; DELETE FROM sync_notices_v2; DELETE FROM sync_upload_v2; DELETE FROM own_record; DELETE FROM resource_access; UPDATE sync_local_state SET dirty=1 WHERE id=1;",
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(previous.map(|binding| binding.identity))
    }
    pub fn sync_dirty(&self) -> Result<bool> {
        has_local_work(&self.connection)
    }
    pub fn sync_blocked(&self) -> Result<bool> {
        self.connection
            .query_row(
                "SELECT blocked OR retired FROM sync_local_state WHERE id=1",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())
    }
    pub fn set_sync_blocked(&self, blocked: bool) -> Result<()> {
        self.connection
            .execute(
                "UPDATE sync_local_state SET blocked=?1 WHERE id=1",
                [blocked],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Whose shared budget this is and what they are in it: `viewer`, `editor`, `owner`, or
    /// `removed` for one kept because it had work nobody else has. A removed copy stays that way.
    pub fn set_resource_access(&self, account: &str, grant: &str, revision: u64, role: &str) -> Result<()> {
        if account.is_empty() || grant.is_empty() || !matches!(role, "viewer" | "editor" | "owner" | "removed") {
            return Err("Invalid resource access".into());
        }
        let revision = i64::try_from(revision).map_err(|e| e.to_string())?;
        let updated = self.connection.execute("INSERT INTO resource_access(id,account_id,grant_id,revision,role) VALUES(1,?1,?2,?3,?4)
            ON CONFLICT(id) DO UPDATE SET revision=?3,role=?4
            WHERE account_id=?1 AND grant_id=?2 AND role<>'removed'
              AND (revision<=?3 OR (?4='owner' AND role<>'owner'))
              AND (revision,role)<>(?3,?4)", params![account, grant, revision, role]).map_err(|e| e.to_string())?;
        if updated == 0 && !self.connection.query_row("SELECT (account_id,grant_id,revision,role)=(?1,?2,?3,?4) FROM resource_access WHERE id=1",
            params![account,grant,revision,role], |r| r.get::<_, bool>(0)).map_err(|e| e.to_string())? {
            return Err("ACCESS_CHANGED: The grant changed.".into());
        }
        Ok(())
    }
    /// The account and role in the file, none for a private budget.
    pub fn resource_access(&self) -> Result<Option<(String, String)>> {
        access_row(&self.connection)
    }
    /// The account is out of this budget, or may only read it now. Says whether the copy holds
    /// work nobody else has: saved changes never sent, or something being typed. Such a copy is
    /// kept to recover from. Any other has nothing the budget's own people don't.
    pub fn retire(&mut self) -> Result<bool> {
        // A stale handle must not authorize removal of a copy whose
        // storage has since changed, even when it appears clean.
        crate::store::check_versions(&self.connection)?;
        let work = has_local_work(&self.connection)? || !self.editor_checkpoints()?.is_empty() || self.read_recovery()?.is_some();
        if work {
            self.connection.execute("UPDATE resource_access SET role='removed'", []).map_err(|e| e.to_string())?;
        }
        Ok(work)
    }
    /// A full export, new linked budget or connection can outlive access.
    /// Keep the check on the open file so a second window sees a demotion.
    pub fn require_resource_owner(&self) -> Result<()> {
        self.require_resource_reader()?;
        match self.resource_access()? {
            Some((_, role)) if role != "owner" =>
                Err("OWNER_REQUIRED: Only the owner can do that with a shared budget.".into()),
            _ => Ok(()),
        }
    }

    /// What comes with anything taken from this budget to be kept: see [`crate::gate::Permit`].
    pub fn permit(&self) -> Result<crate::gate::Permit> {
        self.check_resource(false)?;
        let account = access_row(&self.connection)?.map(|(account, _)| account);
        Ok(self.connection.path().filter(|p| !p.is_empty())
            .map_or_else(Default::default, |path| crate::gate::Permit::file(std::path::Path::new(path), account)))
    }
    pub fn require_resource_reader(&self) -> Result<()> {
        self.check_resource(false)
    }
    pub(crate) fn check_resource(&self, author: bool) -> Result<()> {
        check_access(&self.connection, self.folder())?;
        if author && matches!(self.resource_access()?, Some((_, role)) if !matches!(role.as_str(), "editor" | "owner")) {
            return Err(format!("ACCESS_CHANGED: {}", crate::t!("You can view this budget, but not change it. Its owner can make you an editor.")));
        }
        Ok(())
    }

    pub fn own_record(&self) -> Result<OwnRecord> {
        let mut own = Self::stored_own_record(&self.connection)?;
        own.view.protect(&own.known);
        Ok(own)
    }

    // Journal proofs fingerprint the exact persisted evidence. An older
    // view that needs narrowing cannot be silently treated as unchanged.
    fn stored_own_record(db: &Connection) -> Result<OwnRecord> {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("personal_read");
        let row: Option<(i64, String, Vec<u8>)> = db.query_row("SELECT stamp,learned,known FROM own_record", [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(|e| e.to_string())?;
        let Some((stamp, learned, known)) = row else { return Ok(OwnRecord::default()) };
        #[cfg(feature = "test-support")]
        crate::test_support::sync_metrics::count("personal_read_bytes", learned.len() + known.len());
        Ok(OwnRecord {
            stamp: u64::try_from(stamp).map_err(|e| e.to_string())?,
            view: crate::audience::View { learned: serde_json::from_str(&learned).map_err(|e| e.to_string())? },
            known: serde_json::from_slice(&known).map_err(|e| e.to_string())?,
        })
    }
    /// A personal-only acknowledgement has no financial page to install.
    pub fn set_own_record(&self, own: &OwnRecord) -> Result<()> {
        Self::write_own_record(&self.connection, own)
    }

    pub(crate) fn write_own_record(db: &Connection, own: &OwnRecord) -> Result<()> {
        db.execute("INSERT OR REPLACE INTO own_record VALUES(1,?1,?2,?3)", params![
            i64::try_from(own.stamp).map_err(|e| e.to_string())?,
            serde_json::to_string(&own.view.learned).map_err(|e| e.to_string())?,
            serde_json::to_vec(&own.known).map_err(|e| e.to_string())?]).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub(crate) fn check_sync_writable(&self)->Result<()>{
        self.check_resource(true)?;
        self.check_receive()
    }
    pub(crate) fn check_receive(&self) -> Result<()> {
        // A newer UrBudget's cloud copy holds the budget: refused before anything is read.
        self.check_update_hold()?;
        if self.sync_blocked()? {
            Err(crate::t!("This budget was removed from its account. Recover it as a copy to edit it."))
        } else {
            Ok(())
        }
    }
    pub fn pending_upload(&self) -> Result<Option<UploadIntent>> {
        Self::prepared_from(&self.connection)
    }
    pub(crate) fn prepared_from(connection: &Connection) -> Result<Option<UploadIntent>> {
        journal::full(connection)
    }

    /// Retry the exact wire bytes without reconstructing the local result.
    pub fn pending_request(&self) -> Result<Option<UploadIntent<()>>> {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("retry");
        journal::request(&self.connection, None)
    }
    pub fn prepare_upload(&mut self, intent: &UploadIntent, expected_token: &str) -> Result<()> {
        self.freeze_upload(Cow::Borrowed(intent), expected_token, None).map(drop)
    }

    /// Move the exact candidate used to seal the request into the durable intent.
    /// The caller cannot pair a different budget with the execution proof.
    pub fn prepare_publication(
        &mut self,
        upload: UploadIntent<Publication<'_>>,
        expected_token: &str,
    ) -> Result<UploadIntent> {
        #[cfg(any(test, feature = "history-qa"))]
        if confirmed::active(&self.connection)? {
            return journal::history::delivery::freeze_full(self, upload, expected_token);
        }
        let UploadIntent {
            operation_id, identity, expected_version, local_revision, candidate,
            manifest, payload, metadata, digest,
        } = upload;
        let (candidate, evidence) = candidate.into_parts();
        let intent = UploadIntent {
            operation_id, identity, expected_version, local_revision, candidate,
            manifest, payload, metadata, digest,
        };
        self.freeze_upload(Cow::Owned(intent), expected_token, Some(evidence)).map(Cow::into_owned)
    }

    fn freeze_upload<'a>(
        &mut self,
        intent: Cow<'a, UploadIntent>,
        expected_token: &str,
        publication: Option<crate::ordered_edits::Evidence<'_>>,
    ) -> Result<Cow<'a, UploadIntent>> {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("freeze");
        self.check_sync_writable()?;
        let (saved, status) = self.publication_view()?;
        let partial =
            intent.local_revision < status.revision && intent.manifest.get("editIds").is_some();
        if status.token != expected_token
            || (!partial && (status.revision != intent.local_revision || *saved != intent.candidate))
        {
            return Err("The saved budget changed before its upload was prepared.".into());
        }
        let local_id = self.id().to_owned();
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let revision: i64 = tx
            .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let data_version: i64 = tx
            .pragma_query_value(None, "data_version", |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if revision != status.revision
            || format!("{local_id}:{revision}:{data_version}") != expected_token
        {
            return Err("The saved budget changed before its upload was prepared.".into());
        }
        if !confirmed::can_prepare(&tx)? {
            return Err("SYNC_GAP: Fetch earlier edits before publishing again.".into());
        }
        // The public retry API can receive an expanded copy of the same
        // journal. Never turn that retry into a replacement execution.
        if publication.is_none()
            && intent.manifest["payload"]["context"]["writer"] == "effects-1"
            && journal::full(&tx)?.as_ref() == Some(intent.as_ref())
        {
            return Ok(intent);
        }
        // A newly sealed publication already borrows its exact parent.
        // Compare it to the persisted record inside this write transaction
        // without decoding a second ledger. Older uploads lack that proof.
        let loaded;
        let parent = match publication.as_ref().and_then(|e| e.parent()) {
            Some(expected) if matches_binding(&tx, expected)? => Some(expected),
            // Keep the original verification and conflict classification
            // for stale inputs and callers without borrowed evidence.
            _ => {
                loaded = read_binding(&tx)?;
                loaded.as_ref()
            }
        };
        if let Some(binding) = parent {
            if binding.identity != intent.identity
                || binding.remote_version != intent.expected_version
            {
                return Err("The upload does not match this budget's verified ancestry.".into());
            }
            let compact = publication.is_some() && journal::eligible(&intent, binding);
            if let Some(execution) = crate::ordered_edits::verify_frozen(&tx, binding, &intent, partial, publication)? {
                if compact {
                    validate_intent(&intent)?;
                    let saved = journal::persist(&tx, intent.into_owned(), binding, execution)?;
                    tx.commit().map_err(|e| e.to_string())?;
                    return Ok(Cow::Owned(saved));
                }
                tx.execute(
                    "INSERT OR REPLACE INTO sync_execution(operation_id,digest,body) VALUES(?1,?2,?3)",
                    params![intent.operation_id, intent.digest, serde_json::to_vec(&execution).map_err(|e| e.to_string())?],
                ).map_err(|e| e.to_string())?;
            }
        } else if intent.expected_version != "0" || partial {
            return Err("An existing remote budget requires verified ancestry.".into());
        }
        write_intent(&tx, &intent)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(intent)
    }

    /// Accepted content advances ancestry to the *captured* snapshot. Rejection/cancellation
    /// advances only the receipt, keeping the old base and dirty local content. The service
    /// completes its library delivery slot only after this transaction succeeds.
    pub fn acknowledge_upload(
        &mut self,
        operation_id: &str,
        digest: &str,
        accepted_version: Option<&str>,
        receipt: &Value,
    ) -> Result<()> {
        self.apply_receipt(
            operation_id,
            digest,
            accepted_version,
            receipt,
            #[cfg(any(test, feature = "history-qa"))]
            None,
        )
    }

    fn apply_receipt(
        &mut self,
        operation_id: &str,
        digest: &str,
        accepted_version: Option<&str>,
        receipt: &Value,
        #[cfg(any(test, feature = "history-qa"))] slot: Option<&crate::budgets::DeliverySlot>,
    ) -> Result<()> {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("acknowledge");
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let (intent, state, previous) = tx
            .query_row(
                &format!("SELECT {},state,receipt FROM sync_upload_v2 WHERE operation_id=?1", frozen::SOURCE),
                [operation_id],
                |r| Ok((frozen::read::<journal::Stored>(&tx, "sync_upload_v2", r), r.get::<_,String>(2)?, r.get::<_,Option<String>>(3)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or("The sync operation is missing; preserve this budget for recovery.")?;
        let intent = intent?;
        if intent.operation_id != operation_id || intent.digest != digest {
            return Err("The receipt does not match the immutable request.".into());
        }
        if confirmed::active(&tx)? || matches!(intent.candidate, journal::Candidate::History(_)) {
            #[cfg(any(test, feature = "history-qa"))]
            if confirmed::writer::authorized(&tx)? {
                return journal::history::delivery::confirm(
                    tx,
                    &mut self.memo,
                    slot.ok_or("Missing durable library outcome.")?,
                    intent,
                    &state,
                    previous.as_deref(),
                    accepted_version,
                    receipt,
                );
            }
            return Err(crate::format::update_required());
        }
        let raw_receipt = serde_json::to_string(receipt).map_err(|e| e.to_string())?;
        let transition = intent.resolution(&state, previous.as_deref(), accepted_version, receipt)?;
        match transition {
            Resolution::Repeat => return Ok(()),
            Resolution::Rejected => {
                if matches!(intent.candidate, journal::Candidate::Journal(_)) {
                    journal::request(&tx, Some(operation_id))?.ok_or("Missing prepared upload.")?;
                }
            }
            Resolution::Advance(version) | Resolution::FetchThrough(version) => {
                let mut prior = read_binding(&tx)?;
                if prior
                    .as_ref()
                    .is_some_and(|b| b.identity != intent.identity)
                {
                    return Err(
                        "The pending operation belongs to another binding; preserve it for recovery."
                            .into(),
                    );
                }
                let (mut intent, execution) = intent.materialize(
                    &tx, prior.as_mut(), matches!(transition, Resolution::FetchThrough(_)),
                )?;
                intent.payload = Vec::new();
                let confirmed = crate::ordered_edits::acknowledged(
                    &tx,
                    &intent,
                    receipt,
                    version,
                    prior.as_ref(),
                    execution,
                )?;
                crate::ordered_edits::retire(&tx, intent.local_revision)?;
                if matches!(transition, Resolution::FetchThrough(_)) {
                    if let Some(binding) = prior
                        .as_mut()
                        .filter(|_| intent.manifest.get("editIds").is_some())
                    {
                        binding.writers.gap = Some(confirmed);
                        write_binding(&tx, binding)?;
                    }
                    // The DB appended after another writer. Its receipt covers our
                    // prefix, but only reading the gap can advance confirmed state.
                    confirmed::require_through(&tx, version)?;
                    tx.execute("UPDATE sync_local_state SET dirty=1 WHERE id=1", [])
                        .map_err(|e| e.to_string())?;
                } else {
                    write_binding(
                        &tx,
                        &Binding {
                            identity: intent.identity,
                            remote_version: version.into(),
                            writers: WriterState {
                                confirmed,
                                gap: None,
                            },
                            acknowledged_local_revision: intent.local_revision,
                            base: intent.candidate,
                        },
                    )?;
                    let revision: i64 = tx
                        .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
                        .map_err(|e| e.to_string())?;
                    tx.execute(
                        "UPDATE sync_local_state SET dirty=?1 WHERE id=1",
                        [revision != intent.local_revision],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }
        tx.execute("DELETE FROM sync_execution WHERE operation_id=?1",[operation_id]).map_err(|e|e.to_string())?;
        tx.execute(
            "UPDATE sync_upload_v2 SET state='terminal',receipt=?2 WHERE operation_id=?1",
            params![operation_id, raw_receipt],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    /// Called with the catalog write lock and no outstanding delivery.
    /// Only an explicitly replaced installation makes a prepared request
    /// obsolete. Ordinary unslotted preparations must resume verbatim.
    pub(crate) fn retire_unreserved(&mut self, account: &str, previous: Option<&str>) -> Result<()> {
        let tx = self.connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
        let history = confirmed::active(&tx)?;
        if history {
            #[cfg(not(feature = "history-qa"))]
            return Ok(());
            #[cfg(feature = "history-qa")]
            if !history_qa::enabled(&tx)? { return Ok(()); }
        } else {
            crate::store::check_versions(&tx)?;
            tx.execute("DELETE FROM sync_upload_v2 WHERE state='terminal'", []).map_err(|e| e.to_string())?;
        }
        if let Some(old) = previous {
            if let Some(request) = journal::request(&tx, None)? {
                if request.identity.account_id == account && request.manifest["accountId"] == account
                    && request.manifest["installationId"] == old {
                    tx.execute("DELETE FROM sync_execution WHERE operation_id=?1", [&request.operation_id])
                        .map_err(|e| e.to_string())?;
                    tx.execute("DELETE FROM sync_upload_v2 WHERE state='prepared' AND operation_id=?1",
                        [&request.operation_id]).map_err(|e| e.to_string())?;
                    tx.execute("UPDATE sync_local_state SET dirty=1 WHERE id=1", []).map_err(|e| e.to_string())?;
                }
            }
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// Only after the library's delivery slot completion is durable.
    pub fn forget_completed_upload(&self, operation_id: &str) -> Result<()> {
        if confirmed::active(&self.connection)? {
            return Err(crate::format::update_required());
        }
        self.connection
            .execute(
                "DELETE FROM sync_upload_v2 WHERE operation_id=?1 AND state='terminal'",
                [operation_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    /// What's typed in an open editor, kept in case it's cut short. Not in a budget this account
    /// may only read: nothing typed into one can be saved, and the save says so itself.
    pub fn keep_open_editor(&self, checkpoint: &EditorCheckpoint) -> Result<()> {
        self.check_resource(false)?;
        if matches!(self.resource_access()?, Some((_, role)) if role == "viewer") {
            return Ok(());
        }
        self.checkpoint_editor(checkpoint)
    }
    pub fn checkpoint_editor(&self, checkpoint: &EditorCheckpoint) -> Result<()> {
        self.check_resource(true)?;
        if checkpoint.editor_id.is_empty() || checkpoint.epoch.is_empty() {
            return Err("An editor checkpoint requires its identity and epoch.".into());
        }
        self.connection.execute("INSERT INTO editor_checkpoints VALUES(?1,?2,?3) ON CONFLICT(editor_id) DO UPDATE SET epoch=excluded.epoch,data=excluded.data",
            params![checkpoint.editor_id,checkpoint.epoch,serde_json::to_string(checkpoint).map_err(|e| e.to_string())?]).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn editor_checkpoints(&self) -> Result<Vec<EditorCheckpoint>> {
        let mut statement = self
            .connection
            .prepare("SELECT data FROM editor_checkpoints ORDER BY editor_id")
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
    }
    /// The checkpoints of editors that may still be open: those this process wrote. One left by
    /// a process that has since died is a draft to recover, kept until it's discarded, and no
    /// longer a form on screen that incoming changes would pull the ground from under.
    pub fn live_editor_checkpoints(&self) -> Result<Vec<EditorCheckpoint>> {
        let owner = process_owner();
        Ok(self
            .editor_checkpoints()?
            .into_iter()
            .filter(|checkpoint| checkpoint.process_owner == owner)
            .collect())
    }
    /// Someone who has just become a viewer closes the editor they had open too.
    pub fn clear_editor_checkpoint(&self, editor_id: &str, epoch: &str) -> Result<()> {
        self.check_resource(false)?;
        let removed = self.connection
            .execute(
                "DELETE FROM editor_checkpoints WHERE editor_id=?1 AND epoch=?2",
                params![editor_id, epoch],
            )
            .map_err(|e| e.to_string())?;
        if removed != 0 && self.live_editor_checkpoints().is_ok_and(|held| held.is_empty()) {
            crate::store::wake_sync(self.folder(), false);
        }
        Ok(())
    }
}
