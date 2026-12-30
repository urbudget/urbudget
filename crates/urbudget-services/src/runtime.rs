//! Native host command router. SQLite and the service state live for the process lifetime so
//! sync, bank imports and assistant edits all observe the same saved revision and draft.
use crate::{assistant, budgets, cloud, commands, domain, host, ibkr, simplefin, store::Store, t, vault, ynab_capture, Database, Library};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use crate::edit_history::Histories;

pub struct Runtime {
    pub db: Database,
    pub library: Library,
    pub cloud: cloud::Cloud,
    pub assistant: assistant::Assistant,
    pub simplefin: simplefin::SimpleFin,
    pub ibkr: ibkr::Ibkr,
    pub pending_import: ynab_capture::PendingImport,
    pub data_dir: PathBuf,
    /// The phones' anonymous usage counts (usage.rs); the desktop keeps its own in its window.
    pub usage: crate::usage::Usage,
    pub(crate) reporting: crate::reporting::Reporting,
    /// Search sessions (search.rs): read independently of the command queue.
    pub search: crate::search::Sessions,
    pub(crate) history: Histories,
    commands: tokio::sync::Mutex<()>,
    bank_commands: tokio::sync::Mutex<()>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine;

    #[test]
    fn host_envelope_moves_the_register_without_rebuilding_it() {
        let snapshot = json!({"budget":{"transactions":[{"id":"a"}]}});
        let rows = snapshot["budget"]["transactions"].as_array().unwrap().as_ptr();
        let result = envelope("load_budget", None, None, Ok(snapshot));
        assert_eq!(result["ok"]["budget"]["transactions"].as_array().unwrap().as_ptr(), rows);
        assert_eq!(result["ok"]["budget"]["transactions"][0]["id"], "a");
        assert_eq!(result["budget"], Value::Null);
    }

    #[test]
    fn a_schedules_dates_need_no_budget() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let dates = |p: Value| runtime.call("scheduleDates", p).unwrap();
        assert_eq!(dates(json!({"nextDate": "2026-01-31", "frequency": "monthly"})), json!({"following": ["2026-02-28", "2026-03-31", "2026-04-30"]}));
        // Moved on from the 31st, a monthly schedule keeps its anchor's day.
        assert_eq!(dates(json!({"nextDate": "2026-02-28", "anchorDate": "2026-01-31", "frequency": "monthly", "count": 1})), json!({"following": ["2026-03-31"]}));
        assert_eq!(dates(json!({"nextDate": "2026-01-31", "anchorDate": "", "frequency": "never"})), json!({"following": []}));
        assert!(runtime.call("scheduleDates", json!({"frequency": "monthly"})).is_err(), "the next date is required");
        assert_eq!(crate::engine_calls::call("scheduleDates", None, &json!({"nextDate": "2026-01-31", "frequency": "monthly", "count": 1})).unwrap(),
            json!({"following": ["2026-02-28"]}), "the phones' invoke answers it too");
    }

    #[test]
    fn native_runtime_commits_reopens_undoes_and_rejects_stale_writers() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let initial = runtime.call("load_budget", json!({})).unwrap();
        assert_eq!(initial["isNew"], true);
        // The welcome state: with no budget open, posting what's due is refused and makes none.
        let automatic = runtime.answer_now("edit_budget", json!({"steps":[{"method":"applySchedules","params":{"through":"2026-10-21"}}],"expectedToken":initial["token"]}));
        assert_eq!(automatic["error"]["code"], "CONFLICT", "{automatic}");
        assert_eq!(automatic["budget"], json!({"id":null,"token":null,"changed":false,"replaced":false}));
        assert!(runtime.library.lock().list().is_empty(), "foreground upkeep must not turn the unconfigured library into a user budget");
        let mut budget = urbudget_core::test_support::sample();
        budget.name = "Native first".into();
        let first = runtime.call("save_budget", json!({"budget":budget,"expectedToken":initial["token"]})).unwrap();
        assert_eq!(first["isNew"], false);
        let status = runtime.call("native_budget_status", json!({})).unwrap();
        assert_eq!(status["token"], first["token"]);
        assert!(status.get("budget").is_none(), "unchanged refresh probes must not serialize the ledger");
        let second = runtime.call("edit_budget", rename_edit("Native second", &first["token"])).unwrap();
        assert!(second.get("budget").is_none(), "native writes already own their committed snapshot");
        assert_eq!(second["undoAvailable"], true);
        assert!(runtime.call("edit_budget", rename_edit("Stale", &first["token"])).unwrap_err().contains("CONFLICT"));
        assert!(patch_step(&runtime, "undo_budget", &first["token"]).unwrap_err().contains("CONFLICT"));
        let undone = history_step(&runtime, "undo_budget", &second["token"]);
        assert_eq!(undone["budget"]["name"], "Native first");
        assert_eq!(undone["redoAvailable"], true);
        let redone = history_step(&runtime, "redo_budget", &undone["token"]);
        assert_eq!(redone["budget"]["name"], "Native second");
        drop(runtime);
        let reopened = Runtime::new(folder.path()).unwrap();
        assert_eq!(reopened.call("load_budget", json!({})).unwrap()["budget"]["name"], "Native second");
        let report = crate::block_on(async {
            let _editing = reopened.commands.lock().await;
            tokio::time::timeout(std::time::Duration::from_secs(2), reopened.dispatch("sync_now", json!({}))).await.expect("sync must not wait for the UI command queue").unwrap()
        });
        assert_eq!(report["state"], "signed_out");
        assert!(reopened.db.store().is_ok(), "sync must release the database lock before awaiting");
    }

    #[test]
    fn native_library_tokens_cannot_commit_into_another_budget() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let initial = runtime.load().unwrap();
        let budget = urbudget_core::test_support::sample();
        assert!(initial["budget"].is_null(),"an empty library has no placeholder budget");
        runtime.call("save_budget",json!({"budget":budget,"expectedToken":""})).unwrap();
        let initial=runtime.load().unwrap();
        let second = runtime.call("create_budget", json!({"budget":budget})).unwrap();
        runtime.call("library_open", json!({"id":second})).unwrap();
        assert!(runtime.call("edit_budget", rename_edit("Elsewhere", &initial["token"])).unwrap_err().contains("CONFLICT"));
        assert_eq!(runtime.library.lock().list().len(), 2);
    }

    #[test]
    fn an_edits_ack_cannot_adopt_a_sync_revision_before_the_client_caches_it() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let acknowledgement = runtime.call("edit_budget", rename_edit("Local commit", &token)).unwrap();
        // Sync finishes after the write's lock is released but before the app receives/caches
        // its acknowledgement. The ack must still describe only the change it submitted.
        {
            let mut store = runtime.db.store().unwrap();
            let (mut remote, status) = store.saved().unwrap();
            remote.name = "Arrived from sync".into();
            store.save_synced(&remote, &status.token, 7, &remote).unwrap();
        }
        let probe = runtime.native_status().unwrap();
        assert_ne!(probe["token"], acknowledgement["token"]);
        let rejected = runtime.call("edit_budget", rename_edit("Stale follow-up edit", &acknowledgement["token"])).unwrap_err();
        assert!(rejected.contains("CONFLICT"));
        let loaded = runtime.load().unwrap();
        assert_eq!(loaded["token"], probe["token"]);
        assert_eq!(loaded["budget"]["name"], "Arrived from sync");
    }

    #[test]
    fn failed_native_commit_cannot_leak_a_hidden_draft_into_a_later_patch() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let first = runtime.load().unwrap();
        let original = urbudget_core::test_support::sample();
        runtime.call("save_budget", json!({"budget":original,"expectedToken":first["token"]})).unwrap();
        let path = runtime.db.store().unwrap().status().unwrap().database_path;
        let external = rusqlite::Connection::open(path).unwrap();
        external.execute_batch("CREATE TRIGGER reject_native_save BEFORE UPDATE ON metadata BEGIN SELECT RAISE(ABORT, 'Simulated disk failure'); END;").unwrap();
        let expected = runtime.native_status().unwrap()["token"].as_str().unwrap().to_owned();
        let rejected = json!({"steps":[{"patch":{"name":"Rejected edit","extras":{"set":{"failedEditMustNotLeak":true},"delete":[]}}}],"expectedToken":expected});
        assert!(runtime.call("edit_budget", rejected).unwrap_err().contains("Simulated disk failure"));
        {
            let mut store = runtime.db.store().unwrap();
            assert_eq!(store.full_draft(None).unwrap(), store.saved().unwrap().0);
            assert_eq!(store.full_draft(None).unwrap(), original);
            assert!(store.read_recovery().unwrap().is_some(), "failed edit remains explicitly recoverable");
        }
        external.execute_batch("DROP TRIGGER reject_native_save;").unwrap();
        let expected = runtime.native_status().unwrap()["token"].as_str().unwrap().to_owned();
        let mut later = original.clone();
        later.name = "Accepted patch".into();
        let patch = crate::patch::Patch::diff(&original, &later);
        runtime.call("edit_budget", json!({"steps":[{"patch":patch}],"expectedToken":expected,"month":"2026-10"})).unwrap();
        let saved = runtime.load().unwrap();
        assert_eq!(saved["budget"]["name"], "Accepted patch");
        assert!(saved["budget"].get("failedEditMustNotLeak").is_none());
    }

    #[test]
    fn service_probes_and_local_edits_do_not_wait_behind_a_bank_download() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        runtime.call("save_budget",json!({"budget":urbudget_core::test_support::sample(),"expectedToken":""})).unwrap();
        let initial = runtime.load().unwrap();
        crate::block_on(async {
            let _bank_network = runtime.bank_commands.lock().await;
            {
                let _commit_queue = runtime.commands.lock().await;
                for method in ["native_budget_status", "cloud_status", "simplefin_status", "ynab_tokens", "library_snapshot", "list_backups", "backup_retention", "method_table"] {
                    tokio::time::timeout(std::time::Duration::from_secs(1), runtime.dispatch(method, json!({})))
                        .await.unwrap_or_else(|_| panic!("{method} waited for the command queue")).unwrap();
                }
                // English is already the language: this checks the call, not a switch other tests could see.
                let switched = tokio::time::timeout(std::time::Duration::from_secs(1), runtime.dispatch("set_language", json!({"language":"en"})))
                    .await.expect("set_language waited for the command queue").unwrap();
                assert_eq!(switched, Value::Null);
            }
            let saved = tokio::time::timeout(std::time::Duration::from_secs(1), runtime.dispatch("edit_budget", rename_edit("Edited while the bank is waiting", &initial["token"])))
                .await.expect("bank work cannot hold the local edit queue").unwrap();
            assert_ne!(saved["token"], initial["token"]);
        });
        let refused = runtime.call("simplefin_import", json!({"account":"cash","through":"2026-10-21","choices":[],"expectedToken":initial["token"]})).unwrap_err();
        assert!(refused.contains("CONFLICT"), "bank imports must retain the reviewed revision");
        let refused = runtime.call("simplefin_holdings", json!({"expectedToken":initial["token"]})).unwrap_err();
        assert!(refused.contains("CONFLICT"), "a brokerage's holdings go into the budget that was reviewed");
        // With no download at hand there are no holdings to bring in, and nothing is saved: the
        // reply of an edit that changed nothing.
        let before = runtime.load().unwrap();
        let none = runtime.call("simplefin_holdings", json!({"month":"2026-10"})).unwrap();
        assert_eq!((&none["token"], &none["patch"]), (&before["token"], &json!({})));
        assert!(none["summary"]["accounts"].is_array());
        assert!(runtime.call("simplefin_holdings", json!({})).unwrap()["summary"].is_null(), "no month, no totals");
    }

    /// A bank connection's import that would change a protected reconciled entry (here the
    /// lender's statement replacing a reconciled estimate) comes back as its review with nothing
    /// saved (F05); imported again with the review's key, it saves, as an edit with one Undo.
    #[test]
    fn a_bank_connection_import_needing_approval_returns_its_review_and_saves_with_its_key() {
        use urbudget_core::bank_import::{review, BankTransaction};
        use urbudget_core::domain::{Budget, Cleared};
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let initial = runtime.load().unwrap();
        let b: Budget = serde_json::from_value(json!({
            "schemaVersion": 2, "name": "Loan", "currency": "USD", "transactions": [], "assignments": [],
            "accounts": [{"id": "cash", "name": "Checking", "kind": "cash", "openingBalance": 5_000_000, "archived": false},
                {"id": "car", "name": "Car loan", "kind": "tracking", "openingBalance": -1_200_000, "archived": false, "simplefin": {"id": "sf-car"}}],
            "categories": [{"id": "auto", "name": "Auto", "group": "Bills", "target": 0, "goal": {"goal_type": "LOAN", "loanAccountIds": ["car"]}}],
            "loans": [{"accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 35000, "monthlyFees": 0, "rateHistory": [],
                "payoffPlan": {"version": 1, "effectiveMonth": "2027-01", "firstDueDate": "2027-01-20", "dueDay": 20, "mode": "monthly",
                    "acceptedMonthly": 45000, "fundFromCategory": true, "sourceAccountId": "cash"}}]
        })).unwrap();
        let mut b = urbudget_core::commands::apply(b, "loanRecordPayment", &json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash",
            "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20"})).unwrap().budget;
        for t in b.transactions.iter_mut() {
            t.status = Cleared::Reconciled;
            if t.transfer_account_id.is_some() { t.transfer_status = Some(Cleared::Reconciled); }
        }
        urbudget_core::reconciled::set(b.accounts.iter_mut().find(|a| a.id == "car").unwrap(), true);
        let saved = runtime.call("save_budget", json!({"budget": b, "expectedToken": initial["token"]})).unwrap();
        let rows = review(&b, "car", vec![BankTransaction { fit: "int".into(), date: "2027-01-21".into(), payee: "INTEREST".into(),
            memo: String::new(), amount: -6000, transfer_account_id: None }]).unwrap();
        assert!(rows[0].statement_charge.is_some());
        let mut p = json!({"account": "car", "through": "2027-01-21", "expectedToken": saved["token"],
            "choices": [{"row": rows[0], "action": "new", "matchId": null}]});
        let asked = runtime.call("simplefin_import", p.clone()).unwrap();
        let key = asked["review"]["previewKey"].as_str().unwrap().to_owned();
        assert!(!asked["review"]["reconciled"].is_null());
        assert_eq!(runtime.load().unwrap()["token"], saved["token"], "nothing saved");
        p["approval"] = json!({"previewKey": key});
        let imported = runtime.call("simplefin_import", p).unwrap();
        assert_ne!(imported["token"], saved["token"]);
        assert_eq!(imported["undoAvailable"], true);
        assert!(imported.get("budget").is_none(), "an edit's reply");
        assert!(imported["summary"].is_null(), "no month, no totals");
        let budget = saved_budget(&runtime);
        let charges: Vec<&Value> = budget["transactions"].as_array().unwrap().iter()
            .filter(|t| t["accountId"] == "car" && t["amount"] == -6000).collect();
        assert_eq!(charges.len(), 1);
        assert_eq!(charges[0]["loanCharge"]["source"], "statement");
        assert_eq!(budget["accounts"][1]["simplefin"]["lastSync"], "2027-01-21", "synced through the review's day");
    }

    #[test]
    fn assignment_and_schedule_extensions_survive_native_save_reopen_and_scheduled_posting() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let initial = runtime.load().unwrap();
        let mut budget = serde_json::to_value(urbudget_core::test_support::sample()).unwrap();
        budget["assignments"][0]["customNote"] = json!({"legacyId":"a-17"});
        budget["schedules"] = json!([{
            "id":"planned","nextDate":"2026-10-21","anchorDate":"2026-10-21","frequency":"monthly","paused":false,
            "customSchedule":{"origin":"desktop"},
            "transaction":{"id":"template","date":"2026-10-21","accountId":"cash","payee":"Rent","memo":"","amount":-100,"status":"uncleared","splits":[{"categoryId":"food","amount":-100,"customSplit":"keep"}],"customTransaction":"keep"}
        }]);
        let saved = runtime.call("save_budget", json!({"budget":budget,"expectedToken":initial["token"]})).unwrap();
        let posted = runtime.call("edit_budget", json!({"steps":[{"method":"applySchedules","params":{"through":"2026-10-21"}}],"expectedToken":saved["token"]})).unwrap();
        assert_eq!(posted["patch"]["transactions"]["upsert"].as_array().unwrap().len(), 1);
        drop(runtime);
        let reopened = Runtime::new(folder.path()).unwrap();
        let saved = reopened.load().unwrap();
        assert_eq!(saved["budget"]["assignments"][0]["customNote"]["legacyId"], "a-17");
        assert_eq!(saved["budget"]["schedules"][0]["customSchedule"]["origin"], "desktop");
        assert_eq!(saved["budget"]["schedules"][0]["transaction"]["customTransaction"], "keep");
    }

    /// A runtime with a saved budget that has `sourceExport`, the budget and the token of that save.
    fn imported_budget(folder: &Path) -> (Runtime, domain::Budget, String) {
        let runtime = Runtime::new(folder).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        budget.extra.insert("sourceExport".into(), json!({"data":{"server_knowledge":7}}));
        runtime.call("save_budget", json!({"budget":budget,"expectedToken":""})).unwrap();
        let token = runtime.load().unwrap()["token"].as_str().unwrap().to_owned();
        (runtime, budget, token)
    }

    #[test]
    fn local_retry_after_commit_is_exactly_once_even_after_reopen() {
        let folder=tempfile::tempdir().unwrap();
        let (runtime,_,token)=imported_budget(folder.path());
        let mut input=rename_edit("Saved once",&json!(token));
        input["requestId"]=json!("request-test");
        let original=runtime.call("edit_budget",input.clone()).unwrap();
        let retry=runtime.call("edit_budget",input.clone()).unwrap();
        assert_eq!(retry["replayed"],true);
        assert_eq!(retry["patch"],original["patch"]);
        assert_eq!(retry["token"],original["token"]);
        drop(runtime);
        let runtime=Runtime::new(folder.path()).unwrap();
        runtime.load().unwrap();
        let retry=runtime.call("edit_budget",input.clone()).unwrap();
        assert_eq!(retry["replayed"],true);
        let newer=runtime.call("edit_budget",rename_edit("Newer",&retry["token"])).unwrap();
        let refreshed=runtime.call("edit_budget",input.clone()).unwrap();
        assert_eq!(refreshed["replayed"],true);
        assert_eq!(refreshed["budget"]["name"],"Newer");
        assert_eq!(refreshed["patch"],json!({}));
        assert_eq!(refreshed["token"],newer["token"]);
        assert_eq!(runtime.load().unwrap()["token"],newer["token"]);
        input["steps"]=json!([]);
        assert!(runtime.call("edit_budget",input).is_err());
    }

    #[test]
    fn a_no_op_edit_pushes_no_undo_and_undo_keeps_source_export() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, budget, token) = imported_budget(folder.path());
        let same = runtime.call("edit_budget", rename_edit(&budget.name, &json!(token))).unwrap();
        assert_eq!(same["token"], token.as_str(), "nothing changed, so nothing was written");
        assert_eq!((&same["undoAvailable"], &same["patch"]), (&json!(false), &json!({})));
        let edited = runtime.call("edit_budget", rename_edit("Edited", &json!(token))).unwrap();
        assert_ne!(edited["token"], token.as_str());
        assert_eq!(edited["undoAvailable"], true);
        let again = runtime.call("edit_budget", rename_edit("Edited", &edited["token"])).unwrap();
        assert_eq!(again["token"], edited["token"]);
        let undone = history_step(&runtime, "undo_budget", &edited["token"]);
        assert_eq!(undone["budget"]["name"], urbudget_core::test_support::sample().name);
        assert_eq!(undone["undoAvailable"], false, "the no-op edits added nothing to undo");
        assert_eq!(undone["budget"]["sourceExport"]["data"]["server_knowledge"], 7);
        let redone = history_step(&runtime, "redo_budget", &undone["token"]);
        assert_eq!(redone["budget"]["name"], "Edited");
        assert_eq!(redone["budget"]["sourceExport"]["data"]["server_knowledge"], 7);
    }

    #[test]
    fn an_edits_ack_reports_the_saved_revision_and_undo_state() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, token) = imported_budget(folder.path());
        let edited = runtime.call("edit_budget", rename_edit("Row edit", &json!(token))).unwrap();
        let status = runtime.native_status().unwrap();
        for key in ["token", "savedAt", "databasePath", "isNew", "undoAvailable", "redoAvailable"] {
            assert_eq!(edited[key], status[key], "{key}");
        }
        assert_eq!((&edited["undoAvailable"], &edited["redoAvailable"], &edited["isNew"]), (&json!(true), &json!(false), &json!(false)));
    }

    #[test]
    fn a_later_edit_clears_redo_and_its_proposal() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, token) = imported_budget(folder.path());
        let first = runtime.call("edit_budget", rename_edit("First", &json!(token))).unwrap();
        let undone = history_step(&runtime, "undo_budget", &first["token"]);
        assert_eq!(undone["redoAvailable"], true);
        runtime.history.lock().unwrap().values_mut().for_each(|h| h.redo.last_mut().unwrap().proposal = Some(("thread".into(), "proposal".into())));
        // Nothing changes: redo and the proposal's undo both stay.
        let same = runtime.call("edit_budget", rename_edit(undone["budget"]["name"].as_str().unwrap(), &undone["token"])).unwrap();
        assert_eq!(same["redoAvailable"], true);
        assert!(runtime.history.lock().unwrap().values().all(|h| h.redo.last().unwrap().proposal.is_some()));
        let second = runtime.call("edit_budget", rename_edit("Second", &undone["token"])).unwrap();
        assert_eq!(second["redoAvailable"], false);
        assert!(runtime.history.lock().unwrap().values().all(|h| h.redo.is_empty() && h.latest_proposal().is_none()));
    }

    /// Setup stays compatible. A later local feature edit is backed up before adoption.
    #[test]
    fn ordinary_new_budgets_and_copies_start_compatible() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let file = |path: &Value| {
            let c = rusqlite::Connection::open_with_flags(path.as_str().unwrap(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let storage: u32 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
            let schema: Option<u32> = c.query_row("SELECT budget_schema FROM metadata WHERE id=1", [], |r| r.get(0)).ok();
            let fences: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name LIKE 'storage_v4_%'", [], |r| r.get(0)).unwrap();
            (storage, schema, fences)
        };
        let backups = |path: &Value| -> Vec<PathBuf> {
            std::fs::read_dir(Path::new(path.as_str().unwrap()).with_file_name("backups"))
                .map(|d| d.map(|e| e.unwrap().path()).collect()).unwrap_or_default()
        };
        let sample = urbudget_core::test_support::sample();
        let mut new = domain::Budget::brand_new();
        new.name = "New".into();
        new.accounts = sample.accounts.clone();
        new.categories = sample.categories.clone();
        let id = runtime.call("create_budget", json!({"budget":new,"localOnly":true})).unwrap();
        let opened = runtime.call("library_open", json!({"id":id})).unwrap();
        assert_eq!(opened["budget"]["schemaVersion"], domain::NEW_BUDGET_SCHEMA);
        let compat = crate::format::COMPATIBILITY_RELEASE;
        assert_eq!(file(&opened["databasePath"]), (3, None, 0));
        assert!(backups(&opened["databasePath"]).is_empty(), "nothing to back up before the first save");

        // A copy of an existing budget keeps its schema.
        let id = runtime.call("create_budget", json!({"budget":sample})).unwrap();
        let old = runtime.call("library_open", json!({"id":id})).unwrap();
        assert_eq!(old["budget"]["schemaVersion"], 2);
        assert_eq!(file(&old["databasePath"]), (3, None, 0));
        let steps = json!([{"method":"workflow","params":{"action":{"type":"createSubcategory","id":"sc-coffee","categoryId":"food","name":"Coffee"}}}]);
        if compat {
            let rejected = runtime.call("edit_budget", json!({"steps":steps,"expectedToken":old["token"],"month":"2026-10"}));
            assert!(rejected.unwrap_err().contains("newer version"));
            assert_eq!(runtime.load().unwrap()["token"], old["token"]);
            assert!(backups(&old["databasePath"]).is_empty());
            return;
        }
        // It asks nothing: the edit commits as it is.
        let edited = runtime.call("edit_budget", json!({"steps":steps,"expectedToken":old["token"],"month":"2026-10","asOfMonth":"2026-10"})).unwrap();
        assert!(edited.get("review").is_none(), "{edited}");
        assert_ne!(edited["token"], old["token"]);
        assert_eq!(file(&old["databasePath"]), (4, Some(3), 36));
        assert_eq!(saved_budget(&runtime)["schemaVersion"], 3);
        // The backup is the file as it was, and it opens.
        let [backup] = backups(&old["databasePath"]).try_into().unwrap();
        let before = Store::read_only(&backup, "", true).unwrap();
        assert_eq!((before.storage, before.schema, before.update_required), (3, 2, false));
        assert!(before.budget.unwrap().extra.get("subcategories").is_none());
    }

    fn status_edit(id: &str, status: &str, token: &Value) -> Value {
        json!({"steps":[{"method":"workflow","params":{"action":{"type":"bulk","ids":[id],"operation":"status","value":status,"accountId":"all"}}}],
            "expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"})
    }

    /// A runtime with one saved purchase.
    fn budget_with_a_purchase(folder: &Path) -> (Runtime, Value) {
        let runtime = Runtime::new(folder).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        budget.transactions.push(urbudget_core::test_support::purchase());
        runtime.call("save_budget", json!({"budget":budget,"expectedToken":""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        (runtime, token)
    }

    #[test]
    fn edit_budget_holds_the_commands_queue_but_not_bank_commands() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        crate::block_on(async {
            let short = std::time::Duration::from_millis(200);
            let bank_network = runtime.bank_commands.lock().await;
            let saved = tokio::time::timeout(std::time::Duration::from_secs(1), runtime.dispatch("edit_budget", status_edit("tx", "uncleared", &token)))
                .await.expect("bank work cannot hold the local edit queue").unwrap();
            drop(bank_network);
            // In line with `save_budget`, so an edit never runs ahead of the one before it.
            let commit_queue = runtime.commands.lock().await;
            assert!(tokio::time::timeout(short, runtime.dispatch("edit_budget", status_edit("tx", "cleared", &saved["token"]))).await.is_err(), "edit_budget must queue");
            assert!(tokio::time::timeout(short, runtime.dispatch("load_budget", json!({}))).await.is_err(), "load_budget must queue");
            drop(commit_queue);
            let saved = tokio::time::timeout(std::time::Duration::from_secs(1), runtime.dispatch("edit_budget", status_edit("tx", "cleared", &saved["token"])))
                .await.unwrap().unwrap();
            assert_eq!(saved["undoAvailable"], true);
        });
    }

    #[test]
    fn proposal_cleared() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let refused = "The budget changed after this proposal. Use the budget's undo history to review later changes.";
        let undo = |token: &Value| runtime.call("assistant_undo_commit", json!({"threadId":"thread","proposalId":"proposal","expectedToken":token})).unwrap_err();
        let first = runtime.call("edit_budget", status_edit("tx", "uncleared", &token)).unwrap();
        runtime.history.lock().unwrap().values_mut().for_each(|h| h.undo.last_mut().unwrap().proposal = Some(("thread".into(), "proposal".into())));
        // The proposal's undo is allowed through to the assistant, which doesn't know this one.
        assert_ne!(undo(&first["token"]), refused);
        // Nothing changed, so its undo stays.
        let same = runtime.call("edit_budget", status_edit("tx", "uncleared", &first["token"])).unwrap();
        assert_eq!(same["token"], first["token"]);
        assert_ne!(undo(&same["token"]), refused);
        let later = runtime.call("edit_budget", status_edit("tx", "cleared", &same["token"])).unwrap();
        assert_eq!(undo(&later["token"]), refused);
    }

    /// F05's guarded history (Request 50): an edit, Undo or Redo that changes a protected
    /// reconciled entry replies with its review instead, nothing saved, and goes through with the
    /// review's key. Refused or stale, both stacks, the revision and the budget stay as they were;
    /// other entries undo at once.
    #[test]
    fn undo_and_redo_of_a_protected_reconciled_change_are_reviewed_first() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        let mut groceries = urbudget_core::test_support::purchase();
        groceries.account_id = "cash".into();
        groceries.status = urbudget_core::domain::Cleared::Reconciled;
        // During rollout, exercise protection on an already-upgraded file.
        if crate::format::COMPATIBILITY_RELEASE { budget.schema_version = 3; }
        budget.transactions.push(groceries.clone());
        runtime.call("save_budget", json!({"budget":budget,"expectedToken":""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        let edit = |steps: &Value, token: &Value, key: Option<&Value>| {
            let mut p = json!({"steps":steps,"expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"});
            if let Some(key) = key { p["approval"] = json!({"previewKey":key}); }
            runtime.call("edit_budget", p)
        };
        let history = |method: &str, token: &Value, key: Option<&Value>| {
            let mut p = json!({"expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"});
            if let Some(key) = key { p["approval"] = json!({"previewKey":key}); }
            runtime.call(method, p)
        };
        let stacks = || {
            let id = runtime.db.store().unwrap().id().to_owned();
            let histories = runtime.history.lock().unwrap();
            let h = &histories[&id];
            (h.undo.len(), h.redo.len())
        };
        let amount = || saved_budget(&runtime)["transactions"].as_array().unwrap().iter().find(|t| t["id"] == "tx").unwrap()["amount"].clone();
        let reviewed = |reply: Value| -> Value {
            assert_eq!(reply.as_object().map(|o| o.len()), Some(1), "only the review: {reply}");
            assert_eq!(reply["review"]["approvals"], json!(["reconciled"]), "{reply}");
            reply["review"].clone()
        };

        // Protection adopts the newer format, which asks nothing (the owner's decision of
        // 19 December 2026): the edit commits as it is.
        let protect = json!([{"method":"workflow","params":{"action":{"type":"setReconciledProtection","accountId":"cash","enabled":true}}}]);
        let protected = edit(&protect, &token, None).unwrap();
        assert!(protected.get("review").is_none(), "{protected}");
        // 50 becomes 62: refused with its review, nothing saved.
        groceries.amount = -6_200;
        groceries.splits[0].amount = -6_200;
        let change = json!([{"method":"saveTransaction","params":{"transaction":groceries}}]);
        let review = reviewed(edit(&change, &protected["token"], None).unwrap());
        assert_eq!((runtime.native_status().unwrap()["token"].clone(), amount()), (protected["token"].clone(), json!(-5_000)));
        assert_eq!(reviewed(edit(&change, &protected["token"], None).unwrap())["previewKey"], review["previewKey"], "the same change, the same review");
        let changed = edit(&change, &protected["token"], Some(&review["previewKey"])).unwrap();
        let token = changed["token"].clone();
        assert_eq!((stacks(), amount()), ((2, 0), json!(-6_200)));

        // Undo without its key: its review, nothing moves.
        let undo = reviewed(history("undo_budget", &token, None).unwrap());
        assert_eq!(undo["reconciled"]["changes"][0]["after"]["amount"], -5_000);
        assert_eq!((stacks(), amount(), runtime.load().unwrap()["token"].clone()), ((2, 0), json!(-6_200), token.clone()));
        // An old revision is refused as any Undo is.
        assert!(history("undo_budget", &protected["token"], None).unwrap_err().starts_with("CONFLICT:"));
        // Another review's key is stale: the Undo's own review comes back.
        assert_eq!(reviewed(history("undo_budget", &token, Some(&review["previewKey"])).unwrap())["previewKey"], undo["previewKey"]);
        assert_eq!((stacks(), amount()), ((2, 0), json!(-6_200)));
        let undone = history("undo_budget", &token, Some(&undo["previewKey"])).unwrap();
        assert_eq!((stacks(), amount()), ((1, 1), json!(-5_000)));

        // Redo too.
        let redo = reviewed(history("redo_budget", &undone["token"], None).unwrap());
        assert_eq!(stacks(), (1, 1));
        let redone = history("redo_budget", &undone["token"], Some(&redo["previewKey"])).unwrap();
        assert_eq!((stacks(), amount()), ((2, 0), json!(-6_200)));
        let undo = reviewed(history("undo_budget", &redone["token"], None).unwrap());
        let undone = history("undo_budget", &redone["token"], Some(&undo["previewKey"])).unwrap();
        assert_eq!((stacks(), amount()), ((1, 1), json!(-5_000)));

        // A memo alone never asks, and its undo is immediate.
        let memo = edit(&memo_edit("Weekly shop", &undone["token"])["steps"], &undone["token"], None).unwrap();
        assert!(memo.get("review").is_none());
        let undone = history("undo_budget", &memo["token"], None).unwrap();
        assert!(undone.get("review").is_none());
        assert_eq!(stacks(), (1, 1));
    }

    /// A sheet's own preview gone stale (`STALE_PREVIEW` from a command, with no key sent) is an
    /// error to read again after, never a review.
    #[test]
    fn a_stale_preview_without_a_key_is_an_error_not_a_review() {
        assert!(!crate::edit_history::needs_review("STALE_PREVIEW: The preview changed.", false));
        assert!(crate::edit_history::needs_review("STALE_PREVIEW: The preview changed.", true));
        assert!(crate::edit_history::needs_review("CONFIRM_RECONCILED: Approve it.", false));
    }

    /// `undo_budget` or `redo_budget` as the apps ask.
    fn patch_step(runtime: &Runtime, method: &str, token: &Value) -> Result<Value, String> {
        runtime.call(method, json!({"expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"}))
    }
    /// `patch_step`'s reply with the budget it saved.
    fn history_step(runtime: &Runtime, method: &str, token: &Value) -> Value {
        let mut reply = patch_step(runtime, method, token).unwrap();
        reply["budget"] = saved_budget(runtime);
        reply
    }
    /// The rows as stored, heavy extras and all, read from the file rather than the store's copy.
    fn saved_budget(runtime: &Runtime) -> Value {
        serde_json::to_value(runtime.db.store().unwrap().saved().unwrap().0).unwrap()
    }
    /// Brief 01 wave 2a's case table (history depth): a sync's save (another connection, as the
    /// sync engine writes) clears Undo and Redo and carries the floor; a sync with nothing new
    /// writes nothing and keeps them.
    #[test]
    fn a_sync_save_clears_history_and_an_unchanged_sync_keeps_it() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        budget.transactions.push(urbudget_core::test_support::purchase());
        runtime.call("save_budget", json!({"budget":budget,"expectedToken":""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        let once = runtime.call("edit_budget", memo_edit("One", &token)).unwrap();
        runtime.call("edit_budget", memo_edit("Two", &once["token"])).unwrap();
        let path = runtime.db.store().unwrap().status().unwrap().database_path;
        let id = runtime.db.store().unwrap().id().to_owned();
        let depth = || { let h = runtime.history.lock().unwrap(); (h[&id].undo.len(), h[&id].redo.len()) };
        let file = || {
            let c = rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let storage: u32 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
            let schema: Option<u32> = c.query_row("SELECT budget_schema FROM metadata WHERE id=1", [], |r| r.get(0)).ok();
            (storage, schema)
        };
        assert_eq!((depth(), file()), ((2, 0), (3, None)));
        // Unchanged: nothing is written, history stays.
        let before = runtime.load().unwrap()["token"].clone();
        assert_eq!((depth(), runtime.load().unwrap()["token"].clone()), ((2, 0), before));
        // The sync engine saves a merged version that brought labels.
        let mut other = urbudget_core::store::Store::open_budget(std::path::Path::new(&path), &id).unwrap();
        let (mut merged, status) = other.saved().unwrap();
        merged.extra.insert("subcategories".into(), json!([{"id":"sc-coffee","categoryId":"food","name":"Coffee"}]));
        merged.transactions[0].splits[0].extra.insert("subcategoryId".into(), json!("sc-coffee"));
        merged.schema_version = 3;
        other.save_synced(&merged, &status.token, 7, &merged).unwrap();
        runtime.load().unwrap();
        assert_eq!((depth(), file()), ((0, 0), (4, Some(3))));
    }

    /// Request 35: the phones make their sample (and Learn's practice budget) with `create_budget`,
    /// and it has subcategories. It's written at schema 3 and storage protocol 4 at once, with no
    /// review, and the next subcategory needs none either.
    #[test]
    fn the_phones_sample_is_created_at_schema_3_with_no_review() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut sample = serde_json::to_value(urbudget_core::guide::practice::sample_budget("2026-10", Some("2026-10-20"), Some("Sample".into()), None).unwrap()).unwrap();
        sample["sample"] = json!({});
        let practice = urbudget_core::guide::practice::practice_budget("2026-10", "2026-10-20", None).unwrap();
        for (name, budget) in [("sample", sample), ("practice", serde_json::to_value(practice).unwrap())] {
            let id = runtime.call("create_budget", json!({"budget":budget,"localOnly":true})).unwrap();
            let opened = runtime.call("library_open", json!({"id":id})).unwrap();
            assert_eq!(opened["budget"]["schemaVersion"], 3, "{name}");
            assert_eq!(opened["budget"]["subcategories"].as_array().map(Vec::len), Some(4), "{name}");
            let path = runtime.db.store().unwrap().status().unwrap().database_path;
            let c = rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let storage: u32 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
            let schema: Option<u32> = c.query_row("SELECT budget_schema FROM metadata WHERE id=1", [], |r| r.get(0)).ok();
            assert_eq!((storage, schema), (4, Some(3)), "{name}");
            let add = json!({"steps":[{"method":"workflow","params":{"action":{"type":"createSubcategory","id":"sc-treats","categoryId":"sample-coffee","name":"Treats"}}}],
                "expectedToken":opened["token"],"month":"2026-10","asOfMonth":"2026-10"});
            runtime.call("edit_budget", add).unwrap();
            assert_eq!(saved_budget(&runtime)["subcategories"].as_array().map(Vec::len), Some(5), "{name}");
        }
    }

    fn memo_edit(memo: &str, token: &Value) -> Value {
        json!({"steps":[{"method":"workflow","params":{"action":{"type":"bulk","ids":["tx"],"operation":"memo","value":memo}}}],
            "expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"})
    }
    fn rename_edit(name: &str, token: &Value) -> Value {
        json!({"steps":[{"patch":{"name":name}}],"expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"})
    }
    fn recovery_bytes(runtime: &Runtime) -> Vec<u8> {
        let path = runtime.db.store().unwrap().status().unwrap().database_path;
        std::fs::read(Path::new(&path).with_file_name("recovery.json")).unwrap()
    }
    /// Refuses any commit that names the budget "Rejected", the way a full disk would. Only those:
    /// creating or dropping a trigger is another connection's write, which moves the token and so
    /// clears the undo history, and these tests need a failure with the history still there.
    fn reject_the_name(runtime: &Runtime) -> (rusqlite::Connection, Value) {
        let path = runtime.db.store().unwrap().status().unwrap().database_path;
        let external = rusqlite::Connection::open(path).unwrap();
        external.execute_batch("CREATE TRIGGER reject_native_save BEFORE UPDATE ON metadata WHEN NEW.name='Rejected' BEGIN SELECT RAISE(ABORT, 'Simulated disk failure'); END;").unwrap();
        let token = runtime.native_status().unwrap()["token"].clone();
        (external, token)
    }
    /// A runtime whose last edit failed, so its recovery file is waiting, with an edit to undo.
    fn failed_edit(folder: &Path) -> (Runtime, rusqlite::Connection, Value) {
        let (runtime, _) = budget_with_a_purchase(folder);
        let (external, token) = reject_the_name(&runtime);
        let saved = runtime.call("edit_budget", memo_edit("Saved", &token)).unwrap();
        let refused = runtime.call("edit_budget", rename_edit("Rejected", &saved["token"])).unwrap_err();
        assert!(refused.contains("Simulated disk failure"), "{refused}");
        assert_eq!(runtime.native_status().unwrap()["token"], saved["token"], "the failure saved nothing");
        assert!(runtime.call("read_recovery", json!({})).unwrap().is_object());
        (runtime, external, saved["token"].clone())
    }

    #[test]
    fn clearing_one_row_matches_full_totals_and_survives_undo_and_redo() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let check = |reply: &Value, month: &str| {
            let b: domain::Budget = serde_json::from_value(saved_budget(&runtime)).unwrap();
            let full = engine::calculate_at(&b, month, "2026-10").unwrap();
            assert_eq!(reply["summary"], value(full).unwrap());
            assert_eq!(reply["patch"]["transactions"]["upsert"].as_array().unwrap().len(), 1);
        };
        let first = runtime.call("edit_budget", status_edit("tx", "uncleared", &token)).unwrap();
        check(&first, "2026-10");
        let before = saved_budget(&runtime);
        let second = runtime.call("edit_budget", status_edit("tx", "cleared", &first["token"])).unwrap();
        check(&second, "2026-10");
        let after = saved_budget(&runtime);
        assert!(runtime.call("edit_budget", status_edit("tx", "uncleared", &first["token"])).unwrap_err().contains("CONFLICT"));
        assert_eq!(after, saved_budget(&runtime));
        let undone = patch_step(&runtime, "undo_budget", &second["token"]).unwrap();
        check(&undone, "2026-10");
        assert_eq!(before, saved_budget(&runtime));
        let redone = patch_step(&runtime, "redo_budget", &undone["token"]).unwrap();
        check(&redone, "2026-10");
        assert_eq!(after, saved_budget(&runtime));
        let mut changed = status_edit("tx", "uncleared", &redone["token"]);
        changed["month"] = json!("2026-11");
        check(&runtime.call("edit_budget", changed).unwrap(), "2026-11");
    }

    #[test]
    fn undo_redo_patch() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let before = saved_budget(&runtime);
        let edited = runtime.call("edit_budget", memo_edit("Edited", &token)).unwrap();
        let after = saved_budget(&runtime);

        let undone = patch_step(&runtime, "undo_budget", &edited["token"]).unwrap();
        assert!(undone.get("budget").is_none(), "no budget crosses");
        assert_eq!(undone["patch"]["transactions"]["upsert"][0]["memo"], "");
        assert!(undone["patch"].get("assignments").is_none(), "only what changed");
        assert_eq!(undone["undoAvailable"], false);
        assert_eq!(undone["redoAvailable"], true);
        assert_ne!(undone["token"], edited["token"]);
        assert_eq!(saved_budget(&runtime), before);
        for key in ["token", "savedAt", "databasePath", "isNew", "undoAvailable", "redoAvailable"] {
            assert_eq!(undone[key], runtime.native_status().unwrap()[key], "{key}");
        }
        let store = serde_json::from_value::<domain::Budget>(before.clone()).unwrap();
        assert_eq!(undone["summary"], value(totals(&store, "2026-10", Some("2026-10"), None).unwrap()).unwrap());

        let redone = patch_step(&runtime, "redo_budget", &undone["token"]).unwrap();
        assert_eq!(redone["patch"]["transactions"]["upsert"][0]["memo"], "Edited");
        assert_eq!(redone["undoAvailable"], true);
        assert_eq!(redone["redoAvailable"], false);
        assert_eq!(saved_budget(&runtime), after);

        let stale = "CONFLICT: The budget changed after that edit. Review the current budget before undoing.";
        assert_eq!(patch_step(&runtime, "undo_budget", &undone["token"]).unwrap_err(), stale);
        assert_eq!(patch_step(&runtime, "redo_budget", &undone["token"]).unwrap_err(), stale);
        assert_eq!(saved_budget(&runtime), after, "refused, nothing changed");
    }

    #[test]
    fn undo_redo_with_nothing_to_do_keeps_the_token() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        for method in ["undo_budget", "redo_budget"] {
            let reply = patch_step(&runtime, method, &token).unwrap();
            assert_eq!(reply["patch"], json!({}), "{method}");
            assert_eq!(reply["token"], token, "{method}");
            assert_eq!(reply["undoAvailable"], false, "{method}");
            assert_eq!(reply["redoAvailable"], false, "{method}");
            assert!(reply["summary"].is_object(), "{method}");
        }
    }

    #[test]
    fn undo_redo_with_no_budget_open_is_a_conflict() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        runtime.db.replace(None);
        let refused = patch_step(&runtime, "undo_budget", &token).unwrap_err();
        assert!(refused.starts_with("CONFLICT:"), "{refused}");
    }

    #[test]
    fn undo_redo_chain_limit_50() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, first) = budget_with_a_purchase(folder.path());
        let mut token = first;
        let mut after_each = vec![saved_budget(&runtime)];
        for n in 0..60 {
            token = runtime.call("edit_budget", memo_edit(&format!("Memo {n}"), &token)).unwrap()["token"].clone();
            after_each.push(saved_budget(&runtime));
        }
        for back in 1..=50 {
            let undone = patch_step(&runtime, "undo_budget", &token).unwrap();
            token = undone["token"].clone();
            assert_eq!(saved_budget(&runtime), after_each[60 - back], "undo {back}");
            assert_eq!(undone["undoAvailable"], back < 50, "undo {back}");
        }
        let extra = patch_step(&runtime, "undo_budget", &token).unwrap();
        assert_eq!(extra["patch"], json!({}), "fifty is the limit");
        assert_eq!(extra["token"], token);
        for forward in 1..=50 {
            let redone = patch_step(&runtime, "redo_budget", &token).unwrap();
            token = redone["token"].clone();
            assert_eq!(saved_budget(&runtime), after_each[10 + forward], "redo {forward}");
            assert_eq!(redone["redoAvailable"], forward < 50, "redo {forward}");
        }
    }

    #[test]
    fn undo_restores_deleted_source() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = serde_json::to_value(urbudget_core::test_support::sample()).unwrap();
        let mut row = serde_json::to_value(urbudget_core::test_support::purchase()).unwrap();
        row["source"] = json!({"id":"ynab-row","subtransactions":[{"id":"ynab-part"}],"memo":"Café 🛒"});
        row["splits"][0]["source"] = json!({"id":"ynab-part","amount":-50_000});
        budget["transactions"] = json!([row]);
        runtime.call("save_budget", json!({"budget":budget,"expectedToken":""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        let stored = saved_budget(&runtime);
        let row_text = |budget: &Value| serde_json::to_string(&budget["transactions"][0]).unwrap();
        assert!(row_text(&stored).contains("ynab-part"));

        let delete = json!({"steps":[{"method":"workflow","params":{"action":{"type":"bulk","ids":["tx"],"operation":"delete","value":null}}}],
            "expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"});
        let deleted = runtime.call("edit_budget", delete).unwrap();
        assert_eq!(saved_budget(&runtime)["transactions"], json!([]));

        let undone = patch_step(&runtime, "undo_budget", &deleted["token"]).unwrap();
        assert_eq!(row_text(&saved_budget(&runtime)), row_text(&stored), "stored byte for byte");
        assert_eq!(serde_json::to_string(&undone["patch"]["transactions"]["upsert"][0]).unwrap(), row_text(&stored), "and the app gets the same");

        // A later commit mustn't strip what the undo put back.
        let later = runtime.call("edit_budget", memo_edit("Later", &undone["token"])).unwrap();
        let again = saved_budget(&runtime);
        assert_eq!(again["transactions"][0]["source"], stored["transactions"][0]["source"]);
        assert_eq!(again["transactions"][0]["splits"][0]["source"], stored["transactions"][0]["splits"][0]["source"]);
        assert_eq!(later["undoAvailable"], true);
    }

    #[test]
    fn undo_keeps_a_legacy_row_without_created_at() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        assert!(saved_budget(&runtime)["transactions"][0].get("createdAt").is_none(), "this row is from before the field");
        let delete = json!({"steps":[{"method":"workflow","params":{"action":{"type":"bulk","ids":["tx"],"operation":"delete","value":null}}}],
            "expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"});
        let deleted = runtime.call("edit_budget", delete).unwrap();
        let undone = patch_step(&runtime, "undo_budget", &deleted["token"]).unwrap();
        // New to the diff, and still nothing to stamp: its place in a day depends on having no time.
        assert!(undone["patch"]["transactions"]["upsert"][0].get("createdAt").is_none());
        assert!(saved_budget(&runtime)["transactions"][0].get("createdAt").is_none());
    }

    /// A restore that changes heavy extras (`sourceExport`) is undone to the row, not just the draft.
    #[test]
    fn undo_of_a_heavy_restore_removes_source_export() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, token) = imported_budget(folder.path());
        let mut budget = saved_budget(&runtime);
        budget["sourceExport"] = json!({"data":{"server_knowledge":8}});
        let heavy = runtime.call("restore_budget", json!({"budget":budget,"expectedToken":token,"light":true})).unwrap();
        let undone = patch_step(&runtime, "undo_budget", &heavy["token"]).unwrap();
        assert_eq!(saved_budget(&runtime)["sourceExport"]["data"]["server_knowledge"], 7);
        assert_eq!(undone["patch"]["extras"]["set"]["sourceExport"]["data"]["server_knowledge"], 7);

        // One the budget had none before: taking it away has to reach the row, not just the draft.
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let mut budget = saved_budget(&runtime);
        budget["sourceExport"] = json!({"data":{"server_knowledge":9}});
        let heavy = runtime.call("restore_budget", json!({"budget":budget,"expectedToken":token,"light":true})).unwrap();
        assert_eq!(saved_budget(&runtime)["sourceExport"]["data"]["server_knowledge"], 9);
        let undone = patch_step(&runtime, "undo_budget", &heavy["token"]).unwrap();
        assert!(saved_budget(&runtime).get("sourceExport").is_none());
        assert_eq!(undone["patch"]["extras"]["delete"], json!(["sourceExport"]));
        let redone = patch_step(&runtime, "redo_budget", &undone["token"]).unwrap();
        assert_eq!(saved_budget(&runtime)["sourceExport"]["data"]["server_knowledge"], 9);
        assert_eq!(redone["undoAvailable"], true);
    }

    #[test]
    fn patch_undo_leaves_a_pending_recovery_file() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _external, token) = failed_edit(folder.path());
        let held = recovery_bytes(&runtime);
        let undone = patch_step(&runtime, "undo_budget", &token).unwrap();
        assert_ne!(undone["token"], token, "a real undo");
        assert_eq!(recovery_bytes(&runtime), held, "a plain undo leaves it too");
        assert_eq!(runtime.call("read_recovery", json!({})).unwrap()["budget"]["name"], "Rejected");
    }

    #[test]
    fn patch_redo_leaves_a_pending_recovery_file() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _external, token) = failed_edit(folder.path());
        let undone = patch_step(&runtime, "undo_budget", &token).unwrap();
        let held = recovery_bytes(&runtime);
        let redone = patch_step(&runtime, "redo_budget", &undone["token"]).unwrap();
        assert_ne!(redone["token"], undone["token"], "a real redo");
        assert_eq!(recovery_bytes(&runtime), held);
    }

    #[test]
    fn patch_undo_with_nothing_to_do_leaves_a_pending_recovery_file() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _external, token) = failed_edit(folder.path());
        let held = recovery_bytes(&runtime);
        let reply = patch_step(&runtime, "redo_budget", &token).unwrap();
        assert_eq!(reply["patch"], json!({}));
        assert_eq!(recovery_bytes(&runtime), held);
    }

    #[test]
    fn patch_undo_after_the_trigger_is_dropped_leaves_a_pending_recovery_file() {
        // The dropped trigger is another connection's write, so the token moved and there's no
        // history left to undo: the same reply a plain undo gives, and the file stays.
        let folder = tempfile::tempdir().unwrap();
        let (runtime, external, _) = failed_edit(folder.path());
        let held = recovery_bytes(&runtime);
        external.execute_batch("DROP TRIGGER reject_native_save;").unwrap();
        let token = runtime.native_status().unwrap()["token"].clone();
        let reply = patch_step(&runtime, "undo_budget", &token).unwrap();
        assert_eq!(reply["patch"], json!({}));
        assert_eq!(recovery_bytes(&runtime), held);
    }

    #[test]
    fn failed_patch_undo_leaves_the_recovery_file_and_history() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _) = budget_with_a_purchase(folder.path());
        let token = runtime.native_status().unwrap()["token"].clone();
        // What undoing the rename puts back is what the trigger will refuse.
        let named = runtime.call("edit_budget", rename_edit("Rejected", &token)).unwrap();
        let (_external, token) = reject_the_name(&runtime);
        assert_ne!(token, named["token"]);
        let renamed = runtime.call("edit_budget", rename_edit("Renamed", &token)).unwrap();
        runtime.call("edit_budget", rename_edit("Rejected", &renamed["token"])).unwrap_err();
        let held = recovery_bytes(&runtime);
        let before = saved_budget(&runtime);

        let refused = patch_step(&runtime, "undo_budget", &renamed["token"]).unwrap_err();
        assert!(refused.contains("Simulated disk failure"), "{refused}");
        assert_eq!(recovery_bytes(&runtime), held, "only an edit writes this file");
        assert_eq!(saved_budget(&runtime), before);
        {
            let mut store = runtime.db.store().unwrap();
            assert_eq!(store.full_draft(None).unwrap(), store.saved().unwrap().0);
        }
        let status = runtime.native_status().unwrap();
        assert_eq!(status["token"], renamed["token"]);
        assert_eq!(status["undoAvailable"], true, "the failed undo keeps its place");
        assert_eq!(status["redoAvailable"], false);
    }

    #[test]
    fn an_edit_after_a_failure_still_clears_the_recovery_file() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _external, token) = failed_edit(folder.path());
        let undone = patch_step(&runtime, "undo_budget", &token).unwrap();
        assert!(runtime.call("read_recovery", json!({})).unwrap().is_object());
        runtime.call("edit_budget", memo_edit("Later", &undone["token"])).unwrap();
        assert!(runtime.call("read_recovery", json!({})).unwrap().is_null());
    }

    #[test]
    fn shared_guests_can_read_but_cannot_create_backups_exports_or_connections() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, _) = imported_budget(folder.path());
        // Signed in and unlocked.
        urbudget_core::gate::install(folder.path(), std::sync::Arc::new(|_| urbudget_core::gate::Answer::Open));
        for (i, role) in ["viewer", "editor"].into_iter().enumerate() {
            runtime.db.store().unwrap().set_resource_access("me", "grant", i as u64 + 1, role).unwrap();
            assert!(runtime.call("load_budget", json!({})).is_ok());
            for method in ["backup_database", "export_budget", "list_backups", "fresh_start", "simplefin_connect", "restore_budget"] {
                assert!(runtime.call(method, json!({})).unwrap_err().starts_with("OWNER_REQUIRED"), "{method}");
            }
        }
        runtime.db.store().unwrap().set_resource_access("me", "grant", 3, "owner").unwrap();
        assert!(runtime.call("export_budget", json!({})).is_ok());
    }

    #[test]
    fn compact_export_parses_equal_to_the_default() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, _) = imported_budget(folder.path());
        let pretty = runtime.call("export_budget", json!({})).unwrap();
        let compact = runtime.call("export_budget", json!({"compact":true})).unwrap();
        let (pretty, compact) = (pretty.as_str().unwrap(), compact.as_str().unwrap());
        assert!(!compact.contains('\n') && compact.len() < pretty.len());
        assert_eq!(serde_json::from_str::<Value>(compact).unwrap(), serde_json::from_str::<Value>(pretty).unwrap());
        assert_eq!(serde_json::from_str::<Value>(compact).unwrap()["sourceExport"]["data"]["server_knowledge"], 7);
    }

    #[test]
    fn default_export_stays_pretty_and_refuses_when_closed() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, _) = imported_budget(folder.path());
        let budget = runtime.db.store().unwrap().full_draft(None).unwrap();
        assert_eq!(runtime.call("export_budget", json!({})).unwrap(), serde_json::to_string_pretty(&budget).unwrap());
        runtime.db.replace(None);
        assert_eq!(runtime.call("export_budget", json!({})).unwrap_err(), "Open or create a budget first.");
    }

    #[test]
    fn compact_export_is_null_when_closed() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _, _) = imported_budget(folder.path());
        runtime.db.replace(None);
        assert_eq!(runtime.call("export_budget", json!({"compact":true})).unwrap(), Value::Null);
    }

    const STALE: &str = "CONFLICT: The budget changed. Reload it before saving your edit.";
    fn totals_params() -> Value {
        json!({"month":"2026-10","asOfMonth":"2026-10"})
    }
    fn reconcile_params(balance: i64) -> Value {
        json!({"accountId":"cash","balance":balance,"date":"2026-10-21","adjustmentId":"adjustment"})
    }
    fn assign_params() -> Value {
        let month = engine::current_month();
        json!({"action":{"type":"assignAmount","month":month,"categoryId":"food","amount":1234},"previewMonth":month})
    }

    #[test]
    fn query_does_not_commit() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let draft = || runtime.db.store().unwrap().full_draft(None).unwrap();
        let before = draft();
        let rows = saved_budget(&runtime);
        for (method, params) in [("reconcile", reconcile_params(777)), ("workflow", assign_params())] {
            runtime.call("query_budget", json!({"method":method,"params":params,"expectedToken":token})).unwrap();
            assert_eq!(runtime.native_status().unwrap()["token"], token, "{method}");
            assert_eq!(draft(), before, "{method}");
            assert_eq!(saved_budget(&runtime), rows, "{method}");
            assert_eq!(runtime.native_status().unwrap()["undoAvailable"], false, "{method}");
        }
    }

    #[test]
    fn query_answers_as_the_stateless_call_does() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let budget: domain::Budget = serde_json::from_value(saved_budget(&runtime)).unwrap();
        let totals = runtime.call("query_budget", json!({"method":"calculate","params":totals_params(),"expectedToken":token})).unwrap();
        assert_eq!(totals, serde_json::to_value(engine::calculate_at(&budget, "2026-10", "2026-10").unwrap()).unwrap());
        let summary = runtime.call("query_budget", json!({"method":"workflow","params":assign_params()})).unwrap()["summary"].clone();
        let category = summary["categories"].as_array().unwrap().iter().find(|c| c["id"] == "food").unwrap();
        assert_eq!(category["assigned"], 1234);
    }

    #[test]
    fn query_is_independent_of_the_commands_queue() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        crate::block_on(async {
            let _commit_queue = runtime.commands.lock().await;
            let params = json!({"method":"calculate","params":totals_params(),"expectedToken":token});
            tokio::time::timeout(std::time::Duration::from_secs(1), runtime.dispatch("query_budget", params))
                .await.expect("query_budget waited for the command queue").unwrap();
        });
    }

    fn search_context(id: &str, token: &Value, access: &str) -> Value {
        json!({"scene":"main","budget":{"id":id,"token":token},"access":access,"platform":"ios","language":"en",
            "calculation":{"viewMonth":"2026-10","asOfMonth":"2026-10","asOfDate":"2026-10-20"}})
    }

    /// Request 57: search reads its own index, never behind the command queue, never a budget
    /// the context doesn't name, and nothing private from one that needs a newer UrBudget.
    #[test]
    fn search_is_independent_and_withholds_what_it_may_not_show() {
        use urbudget_core::search::contract::{errors, CONTRACT_VERSION};
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let id = runtime.db.store().unwrap().id().to_owned();
        let ctx = search_context(&id, &token, "open");
        assert!(runtime.call("search_open", json!({"contract":CONTRACT_VERSION + 1,"context":ctx})).unwrap_err().starts_with(errors::VERSION));
        let registry = runtime.call("search_registry", json!({})).unwrap();
        assert_eq!(registry["contract"], CONTRACT_VERSION);
        crate::block_on(async {
            let _commit_queue = runtime.commands.lock().await;
            let short = std::time::Duration::from_secs(5);
            let opened = tokio::time::timeout(short, runtime.dispatch("search_open", json!({"contract":CONTRACT_VERSION,"context":ctx,"expectedToken":token})))
                .await.expect("search_open waited for the command queue").unwrap();
            let session = opened["session"].as_str().unwrap().to_owned();
            assert_eq!(runtime.search.wait(&session, short).unwrap(), urbudget_core::search::contract::SourceState::Complete);
            let page = tokio::time::timeout(short, runtime.dispatch("search_query", json!({"context":ctx,"request":{"session":session,"request":1,"text":"shop"}})))
                .await.expect("search_query waited for the command queue").unwrap();
            let mut keys = vec![page["best"]["key"].clone()];
            keys.extend(page["groups"].as_array().unwrap().iter().flat_map(|g| g["hits"].as_array().unwrap()).map(|h| h["key"].clone()));
            assert!(keys.contains(&json!("transaction:tx")), "{page}");
            tokio::time::timeout(short, runtime.dispatch("search_close", json!({"session":session}))).await.unwrap().unwrap();
        });
        // Searching wrote nothing: the same saved revision and rows, no draft, nothing to undo.
        assert_eq!(runtime.native_status().unwrap()["token"], token);
        assert_eq!(runtime.native_status().unwrap()["undoAvailable"], false);
        {
            let mut store = runtime.db.store().unwrap();
            assert_eq!(store.full_draft(None).unwrap(), store.saved().unwrap().0);
        }
        // Another budget's identity: nothing read.
        let other = runtime.call("search_open", json!({"contract":CONTRACT_VERSION,"context":search_context("someone-else", &token, "open")})).unwrap();
        assert_eq!(other["budget"], "unavailable");
        // A budget a newer UrBudget made: no private rows even when the client says Open.
        runtime.library.lock().set_update_required(&id, true).unwrap();
        let opened = runtime.call("search_open", json!({"contract":CONTRACT_VERSION,"context":ctx})).unwrap();
        assert_eq!(opened["budget"], "unavailable");
        let page = runtime.call("search_query", json!({"context":ctx,"request":{"session":opened["session"],"request":1,"text":"shop"}})).unwrap();
        assert!(!page.to_string().contains("transaction:tx"), "{page}");
        runtime.library.lock().set_update_required(&id, false).unwrap();
        // A practice budget kept in the library (the desktop's) is the open budget: read as for Open.
        let kept = search_context(&id, &token, "practice");
        let opened = runtime.call("search_open", json!({"contract":CONTRACT_VERSION,"context":kept,"expectedToken":token})).unwrap();
        let session = opened["session"].as_str().unwrap().to_owned();
        assert_eq!(runtime.search.wait(&session, std::time::Duration::from_secs(5)).unwrap(), urbudget_core::search::contract::SourceState::Complete);
        let page = runtime.call("search_query", json!({"context":kept,"request":{"session":session,"request":1,"text":"shop"}})).unwrap();
        assert!(page.to_string().contains("transaction:tx"), "{page}");
        // New sources answer with the session's context key (contract section 1).
        let set = runtime.call("search_sources", json!({"session":session,"sources":{"savedViews":[]}})).unwrap();
        assert_eq!(set, json!({"contextKey": opened["contextKey"]}));
        // A practice budget that lives in the client comes with the request; nothing is read from the store.
        let practice = urbudget_core::guide::practice::practice_budget("2026-10", "2026-10-20", None).unwrap();
        let ctx = search_context("practice", &json!("practice"), "practice");
        let opened = runtime.call("search_open", json!({"contract":CONTRACT_VERSION,"context":ctx,"budget":practice})).unwrap();
        assert_ne!(opened["budget"], "unavailable");
        assert_eq!(runtime.call("search_registry", json!({"platform":"android"})).unwrap()["contract"], CONTRACT_VERSION);
    }

    /// What search and the register keep of a budget is no more open than its file is: signing out,
    /// or being put out of it, ends both without anyone telling them.
    #[test]
    fn what_was_prepared_from_a_shared_budget_closes_with_it() {
        use urbudget_core::gate::Answer;
        use urbudget_core::search::contract::{SourceState, CONTRACT_VERSION};
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let answer = std::sync::Arc::new(std::sync::Mutex::new(Answer::Open));
        let given = answer.clone();
        urbudget_core::gate::install(folder.path(), std::sync::Arc::new(move |_| *given.lock().unwrap()));
        let ctx = search_context(runtime.db.store().unwrap().id(), &token, "open");
        let long = std::time::Duration::from_secs(5);
        let prepare = || runtime.call("register_prepare", json!({})).map(|r| r["handle"].clone());
        let rows = |handle: &Value| runtime.call("register_query", json!({"handle":handle,"query":{"text":""},"account":"","today":"2026-12-17"}));
        let opened = runtime.call("search_open", json!({"contract":CONTRACT_VERSION,"context":ctx})).unwrap();
        let session = opened["session"].as_str().unwrap().to_owned();
        let asked = std::cell::Cell::new(0);
        let finds = || {
            asked.set(asked.get() + 1);
            runtime.call("search_query", json!({"context":ctx,"request":{"session":session,"request":asked.get(),"text":"shop"}})).unwrap().to_string().contains("transaction:tx")
        };
        let refresh = || {
            runtime.call("search_refresh", json!({"session":session,"context":ctx})).unwrap();
            runtime.search.wait(&session, long).unwrap()
        };
        let shared = |role: &str, revision| runtime.db.store().unwrap().set_resource_access("me", "grant", revision, role).unwrap();

        // A cached private register also changes scope when sharing begins.
        let private = prepare().unwrap();
        shared("owner", 1);
        assert!(rows(&private).is_err());
        assert_eq!(refresh(), SourceState::Complete);
        let mine = prepare().unwrap();
        *answer.lock().unwrap() = Answer::SignIn;
        assert!(!finds() && rows(&mine).is_err());
        *answer.lock().unwrap() = Answer::Open;

        shared("editor", 2);
        for shut in [Answer::SignIn, Answer::Unlock] {
            assert_eq!(refresh(), SourceState::Complete);
            let handle = prepare().unwrap();
            assert!(finds() && rows(&handle).is_ok());
            *answer.lock().unwrap() = shut;
            assert!(!finds());
            assert!(rows(&handle).unwrap_err().starts_with("REGISTER_NO_INDEX"));
            assert!(prepare().unwrap_err().starts_with("ACCESS_CHANGED"));
            assert_eq!(runtime.search.wait(&session, long).unwrap(), SourceState::Unavailable);
            // Open again, what was let go of is read afresh, not found where it was left.
            *answer.lock().unwrap() = Answer::Open;
            assert!(!finds() && rows(&handle).is_err());
        }
    }

    #[test]
    fn register_reads_are_independent_of_the_commands_queue() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        crate::block_on(async {
            let _commit_queue = runtime.commands.lock().await;
            let wait = std::time::Duration::from_secs(1);
            let prepared = tokio::time::timeout(wait, runtime.dispatch("register_prepare", json!({"expectedToken": token})))
                .await.expect("register_prepare waited for the command queue").unwrap();
            assert_eq!(prepared["revision"], json!(token));
            let ids = prepared["ids"].as_array().unwrap().clone();
            assert!(!ids.is_empty());
            let params = json!({"handle": prepared["handle"], "query": {"text": ""}, "account": "", "today": "2026-12-17"});
            let all = tokio::time::timeout(wait, runtime.dispatch("register_query", params))
                .await.expect("register_query waited for the command queue").unwrap();
            assert_eq!(all["count"], json!(ids.len()));
            tokio::time::timeout(wait, runtime.dispatch("register_release", json!({"all": true})))
                .await.expect("register_release waited for the command queue").unwrap();
            assert_eq!(runtime.search.register.open_handles(), 0);
        });
        // A stale revision is refused, as query_budget refuses it.
        let saved = runtime.call("edit_budget", memo_edit("Moved on", &token)).unwrap();
        assert_eq!(runtime.call("register_prepare", json!({"expectedToken": token})).unwrap_err(), STALE);
        runtime.call("register_prepare", json!({"expectedToken": saved["token"]})).unwrap();
    }

    #[test]
    fn query_refuses_a_stale_expected_token() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let saved = runtime.call("edit_budget", memo_edit("Moved on", &token)).unwrap();
        assert_eq!(runtime.call("query_budget", json!({"method":"calculate","params":totals_params(),"expectedToken":token})).unwrap_err(), STALE);
        runtime.call("query_budget", json!({"method":"calculate","params":totals_params(),"expectedToken":saved["token"]})).unwrap();
        // Without a token, whatever's stored now.
        runtime.call("query_budget", json!({"method":"calculate","params":totals_params()})).unwrap();
        runtime.call("query_budget", json!({"method":"calculate","params":totals_params(),"expectedToken":null})).unwrap();
    }

    #[test]
    fn query_with_a_token_on_a_closed_budget_replies_conflict() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        runtime.db.replace(None);
        assert_eq!(runtime.call("query_budget", json!({"method":"calculate","params":totals_params(),"expectedToken":token})).unwrap_err(), STALE);
    }

    #[test]
    fn query_without_a_token_on_a_closed_budget_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _) = budget_with_a_purchase(folder.path());
        runtime.db.replace(None);
        assert_eq!(runtime.call("query_budget", json!({"method":"calculate","params":totals_params()})).unwrap_err(), "Open or create a budget first.");
    }

    #[test]
    fn dry_run_reply_carries_the_reconcile_adjustment() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let budget: domain::Budget = serde_json::from_value(saved_budget(&runtime)).unwrap();
        let summary = serde_json::to_value(engine::calculate_at(&budget, "2026-10", "2026-10").unwrap()).unwrap();
        let cleared = summary["accounts"].as_array().unwrap().iter().find(|a| a["id"] == "cash").unwrap()["cleared"].as_i64().unwrap();
        let reply = runtime.call("query_budget", json!({"method":"reconcile","params":reconcile_params(cleared + 777),"expectedToken":token})).unwrap();
        let adjustment = reply["transactions"].as_array().unwrap().iter().find(|t| t["id"] == "adjustment").expect("the adjustment");
        assert_eq!(adjustment["amount"], 777);
        assert!(reply["summary"].is_null(), "only a workflow's preview has totals");
        // Nothing to adjust: no such row, and the dialog reads that as zero.
        let exact = runtime.call("query_budget", json!({"method":"reconcile","params":reconcile_params(cleared),"expectedToken":token})).unwrap();
        assert!(exact["transactions"].as_array().unwrap().iter().all(|t| t["id"] != "adjustment"));
    }

    fn usage_file(folder: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(folder.join("usage.json")).unwrap()).unwrap()
    }

    #[test]
    fn a_phone_with_no_library_yet_is_a_new_copy() {
        // The library the runtime makes as it starts doesn't make it look used.
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        assert_eq!(usage_file(folder.path())["first"], true);
        assert!(urbudget_core::budgets::kept_in(folder.path()), "the runtime made its library after counting");
        drop(runtime);
        // Started again before it was counted: still new.
        Runtime::new(folder.path()).unwrap();
        assert_eq!(usage_file(folder.path())["first"], true);

        // A phone that had a budget before counting began is in use, not new.
        let used = tempfile::tempdir().unwrap();
        let (runtime, _) = budget_with_a_purchase(used.path());
        drop(runtime);
        std::fs::remove_file(used.path().join("usage.json")).unwrap();
        Runtime::new(used.path()).unwrap();
        assert_eq!(usage_file(used.path())["first"], false);
        assert_eq!(usage_file(used.path())["cohort"], "");
    }

    #[test]
    fn a_debug_build_never_counts_on_urbudget_app() {
        // A debug build without a local server says nothing, and nothing is marked counted.
        if std::env::var_os("URBUDGET_API").is_some() { return; }
        assert_eq!(usage_site(), None);
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let report = json!({"platform":"android","channel":"play","version":"1.0.3"});
        assert_eq!(runtime.call("usage_report", report).unwrap(), Value::Null);
        assert_eq!(usage_file(folder.path())["first"], true);
        assert_eq!(usage_file(folder.path())["day"], "");
    }

    #[test]
    fn a_delayed_close_cannot_displace_a_new_selection() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let create = || runtime.call("create_budget", json!({"budget": urbudget_core::test_support::sample()})).unwrap();
        let (first, second) = (create(), create());
        runtime.call("library_open", json!({"id": first})).unwrap();
        runtime.call("library_open", json!({"id": second})).unwrap();
        let mut catalog = runtime.library.lock();
        assert!(!runtime.db.close_if_open(&mut catalog, first.as_str().unwrap()).unwrap());
        assert!(runtime.db.close_matching(&mut catalog, |_| Err("write failed".into())).is_err());
        assert_eq!(runtime.db.store().unwrap().id(), second.as_str().unwrap());
        assert_eq!(catalog.current(), second.as_str().unwrap());
        assert!(runtime.db.close_if_open(&mut catalog, second.as_str().unwrap()).unwrap());
        assert!(!runtime.db.is_open());
        assert_eq!(catalog.current(), "");
    }

    /// A budget opened again (A, then B, then A) still has its Undo, as every host reports it
    /// (`library_api::dispatch`), and the Undo works.
    #[test]
    fn a_budget_opened_again_keeps_its_undo() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        budget.transactions.push(urbudget_core::test_support::purchase());
        let first = runtime.call("create_budget", json!({"budget": budget})).unwrap();
        let second = runtime.call("create_budget", json!({"budget": urbudget_core::test_support::sample()})).unwrap();
        let opened = runtime.call("library_open", json!({"id": first})).unwrap();
        assert_eq!((&opened["undoAvailable"], &opened["redoAvailable"]), (&json!(false), &json!(false)));
        let edited = runtime.call("edit_budget", memo_edit("Edited", &opened["token"])).unwrap();
        assert_eq!(edited["undoAvailable"], true);
        let other = runtime.call("library_open", json!({"id": second})).unwrap();
        assert_eq!(other["undoAvailable"], false, "B has nothing to undo");
        let again = runtime.call("library_open", json!({"id": first})).unwrap();
        assert_eq!(again["token"], edited["token"]);
        assert_eq!((&again["undoAvailable"], &again["redoAvailable"]), (&json!(true), &json!(false)));
        assert_eq!(runtime.load_light().unwrap()["undoAvailable"], true);
        let undone = runtime.call("undo_budget", json!({"expectedToken": again["token"], "month": "2026-10"})).unwrap();
        assert_eq!(undone["redoAvailable"], true);
        assert_eq!(saved_budget(&runtime)["transactions"][0]["memo"], "");
    }

    /// A JSON backup restored (`restore_budget`) or one from the backup folder
    /// (`restore_backup_file`) replaces the budget as one change Undo takes back, after a backup
    /// of the budget as it was, and the recovery file left by an edit that failed goes.
    #[test]
    fn a_restore_is_one_change_undo_takes_back() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, _external, token) = failed_edit(folder.path());
        let mut backup = urbudget_core::test_support::sample();
        backup.name = "From the backup".into();
        let stale = runtime.call("restore_budget", json!({"budget": backup, "expectedToken": "stale"})).unwrap_err();
        assert!(stale.starts_with("CONFLICT:"), "{stale}");
        let restored = runtime.call("restore_budget", json!({"budget": backup, "expectedToken": token})).unwrap();
        assert_eq!((&restored["budget"]["name"], &restored["undoAvailable"]), (&json!("From the backup"), &json!(true)));
        assert!(restored["budget"]["transactions"].as_array().unwrap().is_empty());
        assert!(runtime.call("read_recovery", json!({})).unwrap().is_null(), "the recovery file went");
        let backups = runtime.db.store().unwrap().folder().join("backups");
        let mut copies: Vec<_> = std::fs::read_dir(&backups).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "sqlite3")).collect();
        copies.sort();
        let newest = copies.last().expect("the budget as it was is kept").clone();

        let undone = runtime.call("undo_budget", json!({"expectedToken": restored["token"], "month": "2026-10"})).unwrap();
        assert_eq!(undone["redoAvailable"], true);
        let saved = saved_budget(&runtime);
        assert_eq!((&saved["name"], &saved["transactions"][0]["memo"]), (&json!("My budget"), &json!("Saved")));

        // A copy from the backup folder goes the same way.
        let at = runtime.native_status().unwrap()["token"].clone();
        let restored = runtime.call("restore_backup_file", json!({"path": newest, "expectedToken": at})).unwrap();
        assert_eq!(restored["undoAvailable"], true);
        assert_eq!(restored["budget"]["transactions"][0]["memo"], "Saved", "the copy made before the restore");
    }

    /// The recovery file's change, saved as one edit (`restore_recovery`): refused like any edit
    /// when it can't be saved, kept when the budget moved on since, and gone once it's saved.
    #[test]
    fn the_recovery_file_is_saved_as_one_edit() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, external, token) = failed_edit(folder.path());
        let request = |token: &Value| json!({"expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10"});
        // The disk still refuses the name the edit tried; the file stays.
        assert!(runtime.call("restore_recovery", request(&token)).unwrap_err().contains("Simulated disk failure"));
        let kept = recovery_bytes(&runtime);
        let path = Path::new(&runtime.native_status().unwrap()["databasePath"].as_str().unwrap().to_owned()).with_file_name("recovery.json");
        std::fs::write(&path, String::from_utf8(kept.clone()).unwrap().replace("Rejected", "Recovered")).unwrap();
        let saved = runtime.call("restore_recovery", request(&token)).unwrap();
        assert_ne!(saved["token"], token);
        assert_eq!((&saved["undoAvailable"], &saved["patch"]["name"]), (&json!(true), &json!("Recovered")));
        assert_eq!(saved_budget(&runtime)["name"], "Recovered");
        assert!(runtime.call("read_recovery", json!({})).unwrap().is_null(), "the file went");
        // With no file, nothing changes.
        let none = runtime.call("restore_recovery", request(&saved["token"])).unwrap();
        assert_eq!(none["token"], saved["token"]);
        let undone = runtime.call("undo_budget", request(&saved["token"])).unwrap();
        assert_eq!(saved_budget(&runtime)["name"], "My budget");
        assert_eq!(saved_budget(&runtime)["transactions"][0]["memo"], "Saved", "only the recovered change is undone");

        // A file kept on an older revision is refused and stays.
        std::fs::write(&path, &kept).unwrap();
        external.execute_batch("DROP TRIGGER reject_native_save;").unwrap();
        let moved = runtime.native_status().unwrap()["token"].clone();
        assert_ne!(moved, undone["token"]);
        let refused = runtime.call("restore_recovery", request(&moved)).unwrap_err();
        assert!(refused.starts_with("CONFLICT:"), "{refused}");
        assert_eq!(runtime.call("read_recovery", json!({})).unwrap()["matches"], false);
    }

    /// The recovery file's change that moves a protected reconciled entry: `restore_recovery`
    /// replies with its review, the one `edit_budget` gives for that change, nothing saved and the
    /// file kept; with the review's key it's saved.
    #[test]
    fn the_recovery_file_is_reviewed_before_it_is_saved() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        let mut purchase = urbudget_core::test_support::purchase();
        purchase.status = urbudget_core::domain::Cleared::Reconciled;
        budget.transactions.push(purchase);
        urbudget_core::reconciled::set(budget.accounts.iter_mut().find(|a| a.id == "card").unwrap(), true);
        runtime.call("save_budget", json!({"budget": budget, "expectedToken": ""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        let request = |extra: Value| {
            let mut p = json!({"expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10"});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };

        // An edit kept in the file that moves a reconciled entry of an account that asks first.
        let mut moved = runtime.load().unwrap()["budget"]["transactions"][0].clone();
        moved["date"] = json!("2026-10-16");
        let kept = json!({"version": 2, "baseRevision": token.as_str().unwrap().split(':').nth(1).unwrap(),
            "patch": {"transactions": {"upsert": [moved], "delete": []}}});
        let path = Path::new(&runtime.native_status().unwrap()["databasePath"].as_str().unwrap().to_owned()).with_file_name("recovery.json");
        std::fs::write(&path, kept.to_string()).unwrap();
        let asked = runtime.call("restore_recovery", request(json!({}))).unwrap();
        let review = asked["review"].clone();
        assert!(!review["approvals"].as_array().unwrap().is_empty() && review["reconciled"].is_object(), "{asked}");
        let same = runtime.call("edit_budget", request(json!({"steps": [{"patch": kept["patch"]}]}))).unwrap();
        assert_eq!(review, same["review"], "the review edit_budget gives for that change");
        assert_eq!(runtime.native_status().unwrap()["token"], token, "nothing saved");
        assert!(runtime.call("read_recovery", json!({})).unwrap()["matches"] == true, "the file stays");

        let saved = runtime.call("restore_recovery", request(json!({"approval": {"previewKey": review["previewKey"]}}))).unwrap();
        assert_eq!(saved["undoAvailable"], true);
        assert_eq!(saved_budget(&runtime)["transactions"][0]["date"], "2026-10-16");
        assert!(runtime.call("read_recovery", json!({})).unwrap().is_null());
    }

    /// Fresh Start with `expectedToken` (the desktop's) is refused once the open budget moved on.
    #[test]
    fn fresh_start_can_require_the_revision_it_was_asked_on() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let refused = runtime.call("fresh_start", json!({"name": "Next", "asOf": "2026-10-31", "expectedToken": "stale"})).unwrap_err();
        assert!(refused.starts_with("CONFLICT:"), "{refused}");
        let id = runtime.call("fresh_start", json!({"name": "Next", "asOf": "2026-10-31", "expectedToken": token})).unwrap();
        let listed = serde_json::to_value(runtime.library.lock().list()).unwrap();
        assert!(listed.as_array().unwrap().iter().any(|b| b["id"] == id && b["name"] == "Next"), "{listed}");
        assert!(runtime.library.lock().device_only(id.as_str().unwrap()).unwrap(),
            "a signed-out copy cannot be enrolled by the next person to sign in");
        let kept = runtime.call("fresh_start", json!({"name": "Kept", "asOf": "2026-10-31", "localOnly": true})).unwrap();
        assert!(runtime.library.lock().device_only(kept.as_str().unwrap()).unwrap(), "a Fresh Start can stay on this device");
    }

    /// A bank connection's import saved as an edit's step: `bankApply` with `through` marks the
    /// linked account synced through that day; an account no longer linked is refused.
    #[test]
    fn a_bank_import_step_can_record_the_day_it_is_synced_through() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        budget.accounts[0].extra.insert("simplefin".into(), json!({"id": "sf-1"}));
        let linked = budget.accounts[0].id.clone();
        runtime.call("save_budget", json!({"budget": budget, "expectedToken": ""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        let step = |account: &str, through: &str| json!({"steps": [{"method": "bankApply", "params": {"accountId": account, "choices": [], "through": through}}],
            "expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10"});
        let unlinked = budget.accounts[1].id.clone();
        assert!(runtime.call("edit_budget", step(&unlinked, "2026-10-18")).is_err());
        assert!(runtime.call("edit_budget", step(&linked, "18 October")).is_err());
        runtime.call("edit_budget", step(&linked, "2026-10-18")).unwrap();
        assert_eq!(saved_budget(&runtime)["accounts"][0]["simplefin"]["lastSync"], "2026-10-18");
    }

    /// A read after `steps` (`what_if`: the desktop's `query_budget` and `budget_plan`) sees the
    /// budget they would make and saves nothing. One of the desktop window's copy reads that copy.
    #[test]
    fn a_read_after_steps_sees_the_budget_they_would_make_and_saves_nothing() {
        use urbudget_core::test_support::{purchase, sample};
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut store = Store::open(&folder.path().join("budget.db")).unwrap();
        let token = store.load().unwrap().token;
        let mut b = sample();
        b.accounts[1].id = "loan".into();
        b.accounts[1].kind = domain::AccountKind::Tracking;
        b.accounts[1].opening_balance = -100_000;
        b.categories.retain(|c| c.payment_account().is_none());
        b.extra.insert("loans".into(), json!([{
            "accountId":"loan", "categoryId":"food", "annualRateBasisPoints":1200,
            "monthlyPayment":10000, "monthlyFees":0
        }]));
        let saved_token = store.save(&b, &token).unwrap().token;
        let saved = store.snapshot_draft(None).unwrap();
        runtime.db.replace(Some(store));
        let mut payment = purchase();
        payment.account_id = "cash".into();
        payment.transfer_account_id = Some("loan".into());
        payment.transfer_status = Some(domain::Cleared::Uncleared);
        let save = |t: &domain::Transaction| json!({"steps": [{"method": "saveTransaction", "params": {"transaction": t}}]});
        for date in ["x", "2026-1-1", "2026-02-30", "2026-é-01"] {
            payment.date = date.into();
            let error = runtime.what_if(&save(&payment)).unwrap_err();
            assert!(error.contains("invalid date"), "{date}: {error}");
        }
        payment.date = "2026-10-15".into();
        let after = runtime.what_if(&save(&payment)).unwrap();
        assert_eq!(after.transactions.len(), 2, "a valid payment still adds its monthly interest");
        assert_eq!(after.transactions.iter().find(|t| t.id == "loan-interest:loan:2026-10").unwrap().amount, -1000);
        let mut plan = save(&payment);
        plan.as_object_mut().unwrap().extend([("today".into(), json!("2026-10-20")), ("from".into(), json!("2026-10")), ("to".into(), json!("2026-12"))]);
        assert!(runtime.call("budget_plan", plan).is_ok());
        assert_eq!(runtime.db.snapshot(None).unwrap(), saved, "a read saves nothing");
        assert_eq!(runtime.db.store().unwrap().status().unwrap().token, saved_token);

        // `validate` checks the copy it reads: the window's, with its change.
        assert_eq!(runtime.call("query_budget", json!({"method": "validate", "patch": {"name": "Window copy"}})).unwrap(), Value::Null);
        let refused = runtime.call("query_budget", json!({"method": "validate", "patch": {"currency": "x"}})).unwrap_err();
        assert!(refused.contains("currency"), "{refused}");
        assert_eq!(runtime.what_if(&json!({"patch": {"name": "Window copy"}})).unwrap().name, "Window copy");
        assert_eq!(runtime.db.snapshot(None).unwrap(), saved);
    }

    /// The phones' planner: `budget_plan` with `edits` answers with the plan they make and the steps
    /// that save them, saving nothing itself; those steps, sent as one edit, make that same plan.
    #[test]
    fn a_plan_with_edits_saves_nothing_and_its_steps_make_that_plan() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        runtime.call("save_budget", json!({"budget": urbudget_core::test_support::sample(), "expectedToken": ""})).unwrap();
        let token = runtime.load().unwrap()["token"].clone();
        // Saving a change checks it against the device's own month, so the test's months count from it.
        let first = chrono::Datelike::with_day(&chrono::Local::now().date_naive(), 1).unwrap();
        let month = |i: u32| (first + chrono::Months::new(i)).format("%Y-%m").to_string();
        let (now, next_month, after) = (month(0), month(1), month(2));
        let ask = |token: &Value, edits: Value| runtime.call("budget_plan",
            json!({"today": format!("{now}-20"), "from": now, "to": month(3), "edits": edits, "expectedToken": token}));
        let target = |plan: &Value, month: &str| plan["months"].as_array().unwrap().iter().find(|m| m["month"] == month).unwrap()["categories"]
            .as_array().unwrap().iter().find(|c| c["id"] == "food").unwrap()["monthTarget"].clone();

        let saved = ask(&token, json!([])).unwrap();
        assert_eq!(saved["steps"], json!([]));
        let was = target(&saved, &next_month).as_i64().unwrap();
        let tried = ask(&token, json!([{"type": "target", "categoryId": "food", "from": next_month, "through": next_month, "amount": was + 5000}])).unwrap();
        assert_eq!(target(&tried, &next_month), was + 5000);
        assert_eq!(target(&tried, &after), was);
        assert_eq!(runtime.load().unwrap()["token"], token, "a preview saves nothing");
        assert!(ask(&token, json!([{"type": "target", "categoryId": "nothing", "from": next_month, "through": null, "amount": 1}])).is_err());

        runtime.call("edit_budget", json!({"steps": tried["steps"], "expectedToken": token, "month": now, "asOfMonth": now})).unwrap();
        let next = runtime.load().unwrap()["token"].clone();
        assert_ne!(next, token);
        let applied = ask(&next, json!([])).unwrap();
        assert_eq!(applied["months"], tried["months"]);
        assert!(ask(&token, json!([])).is_err(), "a plan asked of an older budget is refused");
    }

    /// Every reply as the apps receive it (`answer`): `{ok, budget}` or `{error: {code, message},
    /// budget}`, where `budget` says what became of the open budget.
    #[test]
    fn every_reply_says_what_happened_to_the_budget() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let id = runtime.db.store().unwrap().id().to_owned();
        // A read: nothing moved.
        let read = runtime.answer_now("native_budget_status", json!({}));
        assert_eq!(read["ok"]["token"], token);
        assert_eq!(read["budget"], json!({"id": id, "token": token, "changed": false, "replaced": false}));
        // An edit: changed, the same budget.
        let edited = runtime.answer_now("edit_budget", memo_edit("Edited", &token));
        let saved = edited["ok"]["token"].clone();
        assert_eq!(edited["budget"], json!({"id": id, "token": saved, "changed": true, "replaced": false}));
        // A refusal: its code and message apart, and nothing moved.
        let stale = runtime.answer_now("edit_budget", memo_edit("Stale", &token));
        assert_eq!(stale["error"], json!({"code": "CONFLICT", "message": "The budget changed. Reload it before saving your edit."}));
        assert_eq!(stale["budget"]["changed"], false);
        assert_eq!(runtime.answer_now("nonsense", json!({}))["error"]["code"], Value::Null);
        // A restore puts other content in its place.
        let restored = runtime.answer_now("restore_budget", json!({"budget": urbudget_core::test_support::sample(), "expectedToken": saved}));
        assert_eq!((&restored["budget"]["changed"], &restored["budget"]["replaced"]), (&json!(true), &json!(true)), "{restored}");
        // Another budget opened.
        let other = runtime.call("create_budget", json!({"budget": urbudget_core::test_support::sample()})).unwrap();
        let opened = runtime.answer_now("library_open", json!({"id": other}));
        assert_eq!((&opened["budget"]["id"], &opened["budget"]["replaced"]), (&other, &json!(true)));
        // The method table says which calls answer beside the queue.
        let table = runtime.call("method_table", json!({})).unwrap();
        assert!(table["independent"]["prefixes"].as_array().unwrap().contains(&json!("sync_")));
        let methods = table["independent"]["methods"].as_array().unwrap();
        assert!(methods.contains(&json!("query_budget")) && methods.contains(&json!("scheduleDates")) && !methods.contains(&json!("edit_budget")));
        assert!(independent("sync_now") && independent("guideLesson") && !independent("edit_budget") && !independent("simplefin_import"));
    }

    /// A call beside the queue answers while another call holds the store (a save in progress):
    /// it reads the open budget without waiting, so its envelope's `budget` is null, not known.
    /// Typing in the register runs `register_query` on every keystroke.
    #[test]
    fn a_call_beside_the_queue_answers_while_the_store_is_held() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let prepared = runtime.call("register_prepare", json!({"expectedToken": token})).unwrap();
        let query = json!({"handle": prepared["handle"], "query": {"text": ""}, "account": "", "today": "2026-12-17"});
        let wait = std::time::Duration::from_secs(5);
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let (answer_tx, answer_rx) = std::sync::mpsc::channel();
        let (shared, asked) = (&runtime, query.clone());
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let _store = shared.db.store().unwrap();
                held_tx.send(()).unwrap();
                let _ = release_rx.recv_timeout(wait * 2);
            });
            held_rx.recv().unwrap();
            scope.spawn(move || {
                let replies = ["register_query", "search_registry", "sms_check_amounts"].map(|method| {
                    let p = match method {
                        "register_query" => asked.clone(),
                        "sms_check_amounts" => bank_reading(&[("Card 4417: EUR 12,50 at Cafe", "12.50", Some("-12.50"))], "EUR"),
                        _ => json!({}),
                    };
                    (method, shared.answer_now(method, p))
                });
                answer_tx.send(replies).unwrap();
            });
            let replies = answer_rx.recv_timeout(std::time::Duration::from_millis(1_500));
            release_tx.send(()).unwrap();
            let replies = replies.expect("a call beside the queue waited for the store");
            let (_, register) = &replies[0];
            assert_eq!(register["ok"]["count"], json!(prepared["ids"].as_array().unwrap().len()), "{register}");
            assert_eq!(replies[1].1["ok"]["contract"], urbudget_core::search::contract::CONTRACT_VERSION);
            assert_eq!(replies[2].1.get("ok"), Some(&Value::Null), "{}", replies[2].1);
            for (method, reply) in &replies {
                assert_eq!(reply.get("budget"), Some(&Value::Null), "{method}: not known while the store is busy");
            }
        });
        // With the store free again it's known, beside the queue or in it.
        assert_eq!(runtime.answer_now("register_query", query)["budget"]["token"], token);
        let queued = runtime.answer_now("edit_budget", memo_edit("Known", &token));
        assert_eq!(queued["budget"]["changed"], true);
    }

    /// A reading of bank texts as the apps make one for `smsBatchPreview`: one item per
    /// `(body, writtenAmount, amount)`, each its own text, in `currency`.
    fn bank_reading(texts: &[(&str, &str, Option<&str>)], currency: &str) -> Value {
        let messages: Vec<Value> = texts.iter().enumerate().map(|(i, (body, ..))| json!({
            "id": format!("m{i}"), "sender": "BANK", "receivedDate": "2026-12-01", "body": body,
        })).collect();
        let items: Vec<Value> = texts.iter().enumerate().map(|(i, (body, written, amount))| json!({
            "sourceIds": [format!("m{i}")], "disposition": "transaction", "skip": null, "note": format!("Shop {i}"),
            "evidence": [{"sourceId": format!("m{i}"), "quote": body}],
            "transaction": {"date": "2026-12-01", "amount": amount, "currency": currency, "writtenAmount": written,
                "payee": format!("Shop {i}"), "memo": "", "kind": "expense", "accountRef": null, "otherRef": null,
                "categoryId": null, "accountId": null, "transferAccountId": null},
        })).collect();
        json!({"messages": messages, "analysis": {"items": items}, "currency": currency})
    }

    /// `sms_check_amounts`: the amounts a reading gives are numbers its texts write, read every
    /// way the engine reads them, not only "1,234.50"; one a text doesn't give is refused, naming
    /// its item. It needs no budget.
    #[test]
    fn a_readings_amounts_are_checked_against_its_texts() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let fine = [
            ("Purchase of EUR 1 249,00 at Media Markt", "1249.00", Some("-1249.00")),
            ("Purchase of EUR 1 249,00 at Media Markt", "1249", Some("-1249")),
            ("تم خصم ١٢٠٫٥٠ يورو من بطاقتك", "120.50", Some("-120.50")),
            ("Achat de 1.065,97 EUR", "1065.97", Some("-1065.97")),
            // A foreign purchase whose cost the person hasn't typed yet.
            ("Spent USD 30.00 at Store", "30.00", None),
        ];
        for text in fine {
            let reply = runtime.answer_now("sms_check_amounts", bank_reading(&[text], "EUR"));
            assert_eq!(reply.get("ok"), Some(&Value::Null), "{text:?}: {reply}");
        }
        let made_up = bank_reading(&[fine[0], ("Purchase of EUR 12,00 at Cafe", "12.00", Some("-120.00"))], "EUR");
        let refused = runtime.answer_now("sms_check_amounts", made_up);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("\"Shop 1\": "), "{refused}");
        assert!(runtime.call("sms_check_amounts", json!({"messages": [], "analysis": {"items": []}})).unwrap_err().contains("currency"));
    }

    #[test]
    fn an_errors_code_is_its_leading_upper_case_word() {
        assert_eq!(failure("CONFIRM_RECONCILED: Approve the change."), json!({"error": {"code": "CONFIRM_RECONCILED", "message": "Approve the change."}}));
        assert_eq!(failure("SEARCH_VERSION: Update."), json!({"error": {"code": "SEARCH_VERSION", "message": "Update."}}));
        for plain in ["Invalid steps: missing field", "Open or create a budget first.", "A: b", "Résumé: x", " CONFLICT: padded"] {
            assert_eq!(failure(plain)["error"]["code"], Value::Null, "{plain}");
        }
        assert_eq!(failure("Open or create a budget first.")["error"]["message"], "Open or create a budget first.");
    }

    /// The assistant's notes for the budget save as an edit with one Undo; the same notes save
    /// nothing.
    #[test]
    fn assistant_notes_save_as_an_edit() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, token) = budget_with_a_purchase(folder.path());
        let saved = runtime.call("assistant_notes_commit", json!({"notes": ["Rent is due on the 1st"], "month": "2026-10"})).unwrap();
        assert_ne!(saved["token"], token);
        assert_eq!(saved["undoAvailable"], true);
        assert!(saved["summary"]["accounts"].is_array());
        assert!(saved.get("budget").is_none());
        let same = runtime.call("assistant_notes_commit", json!({"notes": ["Rent is due on the 1st"]})).unwrap();
        assert_eq!((&same["token"], &same["patch"]), (&saved["token"], &json!({})));
        let undone = patch_step(&runtime, "undo_budget", &saved["token"]).unwrap();
        assert_eq!(undone["undoAvailable"], false);

        // With `expectedToken`, a stale one is a conflict, as for any save, and saves nothing; a
        // current one saves.
        let stale = runtime.answer_now("assistant_notes_commit", json!({"notes": ["Pay day is the 25th"], "expectedToken": saved["token"]}));
        assert_eq!(stale["error"]["code"], "CONFLICT", "{stale}");
        assert_eq!(stale["budget"]["token"], undone["token"]);
        assert_eq!(stale["budget"]["changed"], false);
        assert_eq!(saved_budget(&runtime)["assistantNotes"], Value::Null);
        let current = runtime.call("assistant_notes_commit", json!({"notes": ["Pay day is the 25th"], "expectedToken": undone["token"]})).unwrap();
        assert_ne!(current["token"], undone["token"]);
        assert_eq!(saved_budget(&runtime)["assistantNotes"], json!(["Pay day is the 25th"]));
    }

    /// Due schedules posted as an edit's step (`applySchedules`, as every app posts them): one
    /// change with one Undo. A schedule whose line is in an archived subcategory still posts
    /// into it, as `Store::run_schedules` did (the occurrence's choice is its template's own).
    #[test]
    fn due_schedules_post_as_one_edit_even_into_an_archived_subcategory() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = serde_json::to_value(urbudget_core::test_support::sample()).unwrap();
        budget["schemaVersion"] = json!(3);
        budget["subcategories"] = json!([{"id":"sc-coffee","categoryId":"food","name":"Coffee","archived":true}]);
        budget["schedules"] = json!([{
            "id":"cafe","nextDate":"2026-10-20","anchorDate":"2026-10-20","frequency":"monthly","paused":false,
            "transaction":{"id":"template","date":"2026-10-20","accountId":"cash","payee":"Cafe","memo":"","amount":-100,"status":"uncleared",
                "splits":[{"categoryId":"food","amount":-100,"subcategoryId":"sc-coffee"}]}
        }]);
        let id = runtime.call("create_budget", json!({"budget":budget,"localOnly":true})).unwrap();
        let opened = runtime.call("library_open", json!({"id":id})).unwrap();
        let post = |token: &Value| runtime.call("edit_budget", json!({"steps":[{"method":"applySchedules","params":{"through":"2026-10-21"}}],
            "expectedToken":token,"month":"2026-10","asOfMonth":"2026-10"}));
        let posted = post(&opened["token"]).unwrap();
        assert_ne!(posted["token"], opened["token"]);
        assert_eq!(posted["undoAvailable"], true);
        let rows = posted["patch"]["transactions"]["upsert"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{posted}");
        assert_eq!(rows[0]["splits"][0]["subcategoryId"], "sc-coffee");
        // Nothing more is due: nothing commits, and the token stays.
        let again = post(&posted["token"]).unwrap();
        assert_eq!((&again["token"], &again["patch"]), (&posted["token"], &json!({})));
        // One Undo takes it back.
        let undone = patch_step(&runtime, "undo_budget", &again["token"]).unwrap();
        assert_eq!(undone["undoAvailable"], false);
        assert!(saved_budget(&runtime)["transactions"].as_array().unwrap().is_empty());
    }

    /// The desktop asks the runtime for the engine's calls that need no budget, as the phones ask
    /// `invoke`, and gets the same answers.
    #[test]
    fn the_budgetless_engine_calls_answer_as_the_phones_invoke_does() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        for (method, params) in [("budgetTemplates", json!({})), ("guideLesson", json!({})), ("guideLearn", json!({"platform": "desktop"})),
            ("sampleBudget", json!({"month": "2026-10", "today": "2026-10-20"})), ("practiceBudget", json!({"month": "2026-10", "today": "2026-10-20"}))] {
            assert_eq!(runtime.call(method, params.clone()).unwrap(), crate::engine_calls::call(method, None, &params).unwrap(), "{method}");
        }
        assert!(runtime.call("budgetTemplates", json!({})).unwrap()["templates"].is_array());
        assert!(runtime.call("calculate", json!({"month": "2026-10"})).unwrap_err().starts_with("Unknown native service command"), "a read of a budget goes through query_budget");
    }
}

fn value<T: serde::Serialize>(v: T) -> Result<Value, String> { serde_json::to_value(v).map_err(|e| e.to_string()) }
fn field<T: DeserializeOwned>(p: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(p.get(key).cloned().ok_or_else(|| format!("Missing {key}."))?).map_err(|e| format!("Invalid {key}: {e}"))
}
fn optional<T: DeserializeOwned>(p: &Value, key: &str) -> Result<Option<T>, String> {
    match p.get(key).filter(|v| !v.is_null()) { Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("Invalid {key}: {e}")), None => Ok(None) }
}
/// Where usage counts go: urbudget.app, and from a debug build only a local server (URBUDGET_API),
/// so tests, emulators and simulators never add to the real counts.
fn usage_site() -> Option<String> {
    if cfg!(debug_assertions) && std::env::var_os("URBUDGET_API").is_none() { return None; }
    Some(cloud::site())
}
/// The budget a read is of: the store's, at `expectedToken` when the app sends one, with `draft`
/// when it's sent: the desktop window's copy as a change to the saved budget (`window_patch`),
/// light as the window keeps it. The phones keep no copy of their own and send none.
fn read_copy(store: &mut Store, p: &Value, draft: &str) -> Result<domain::Budget, String> {
    let budget = store.working_copy(optional::<String>(p, "expectedToken")?.as_deref())?;
    match optional::<crate::patch::Patch>(p, draft)?.filter(|patch| !patch.is_empty()) {
        Some(patch) => store.snapshot_draft(Some(patch)),
        None => Ok(budget),
    }
}
#[cfg(test)]
use crate::edit_history::totals;

/// The methods that answer beside the command queue instead of waiting in it (`Runtime::dispatch`):
/// those whose names start with one of these…
pub const INDEPENDENT_PREFIXES: &[&str] = &["account_", "billing_", "sync_", "library_", "editor_", "register_"];
/// …these, and the engine's calls that need no budget (`engine_calls::BUDGETLESS`). Sync owns its own
/// operation lock and checks the store's revision after every download, so an offline sync never
/// makes local budgeting wait for its timeout; the assistant's background work only makes proposals.
pub const INDEPENDENT: &[&str] = &[
    "set_language", "host_events", "method_table", "native_budget_status", "query_budget", "database_status", "cloud_status",
    "assistant_stop", "assistant_cancel_sign_in", "assistant_status", "assistant_thread", "assistant_threads",
    "assistant_sign_in", "assistant_sign_out", "assistant_foreground", "assistant_settings", "assistant_set_key", "assistant_forget_key",
    "assistant_models", "assistant_report_reply", "assistant_sms_poll", "assistant_sms_cancel", "assistant_sms_lanes", "assistant_phone_reply",
    "simplefin_status", "simplefin_connect", "simplefin_accounts", "simplefin_disconnect", "simplefin_open", "simplefin_sync", "simplefin_preview",
    "ibkr_status", "ibkr_connect", "ibkr_fetch", "ibkr_file", "ibkr_disconnect", "ibkr_open",
    "ynab_tokens", "ynab_plans", "forget_ynab_token", "list_backups", "backup_retention", "usage_report", "reporting",
    // Search reads its own prepared index (search.rs): never behind an edit.
    "search_open", "search_query", "search_refresh", "search_sources", "search_resolve", "search_close", "search_registry",
    // Reads the store's copy, after `steps` when they're sent; saves nothing.
    "budget_plan",
    // The engine's answers the apps used to work out themselves: one reads the store's copy as
    // `query_budget` does, the others need no budget.
    "saved_view_problems", "date_presets", "decode_statement", "import_formats", "sms_check_amounts",
];

/// Whether `method` answers beside the command queue (`INDEPENDENT_PREFIXES`, `INDEPENDENT`).
pub fn independent(method: &str) -> bool {
    INDEPENDENT_PREFIXES.iter().any(|prefix| method.starts_with(prefix)) || INDEPENDENT.contains(&method)
        || crate::engine_calls::BUDGETLESS.contains(&method)
}

/// Credential changes and downloads of the bank connections: they keep their order with one
/// another, and a bank's network timeout holds neither the command queue nor status polls.
const BANK_NETWORK: &[&str] = &["simplefin_connect", "simplefin_accounts", "simplefin_disconnect", "simplefin_sync", "simplefin_preview", "ibkr_connect", "ibkr_fetch", "ibkr_disconnect"];

/// The methods that put other content in the open budget's place whole when they change it,
/// keeping its id: a restore, sync's reset, a YNAB import. The envelope says `replaced` for them.
pub const REPLACES: &[&str] = &["restore_budget", "restore_backup_file", "sync_reset", "fresh_start", "sync_ynab", "accept_ynab_import", "resolve_ynab"];

/// `method_table`: which methods answer beside the command queue, for an app that keeps its own
/// queue in step with the runtime's.
pub fn method_table() -> Value {
    let mut methods: Vec<&str> = INDEPENDENT.to_vec();
    methods.extend(crate::engine_calls::BUDGETLESS);
    json!({"independent": {"prefixes": INDEPENDENT_PREFIXES, "methods": methods}})
}

/// The open budget as the envelope reports it: its id and revision, or nulls.
#[derive(Clone, Default, PartialEq)]
pub struct Open { pub id: Option<String>, pub token: Option<String> }

/// Every reply of `Runtime::dispatch` as the apps receive it (the phones' `service`, the desktop's
/// `engine_call`): `{ok: <reply>, budget}`, or `{error: {code, message}, budget}`. `budget` is the
/// open budget after the call (`id`, `token`), whether its revision moved for any reason
/// (`changed`), and whether something else is in its place (`replaced`: another budget, none, or
/// content replaced whole, `REPLACES`).
///
/// `budget` is null when it isn't known: a call that answers beside the command queue
/// (`independent`) doesn't wait for the store, and found it busy (another call saving) before or
/// after it ran (`before` or `after` is `None`). An app takes a null `budget` after a call that can
/// change the budget (`library_`, `sync_`, `account_`…) as "it may have changed" and reads it again;
/// after a read (search, the register, status) it can ignore it. Queued calls always know.
pub fn envelope(method: &str, before: Option<&Open>, after: Option<&Open>, result: Result<Value, String>) -> Value {
    let budget = match (before, after) {
        (Some(before), Some(after)) => {
            let changed = before.token != after.token;
            let replaced = before.id != after.id || (changed && REPLACES.contains(&method));
            json!({"id": after.id, "token": after.token, "changed": changed, "replaced": replaced})
        }
        _ => Value::Null,
    };
    match result {
        Ok(reply) => {
            // Moving a decoded snapshot into the envelope avoids serializing
            // every transaction to a second JSON tree at the host boundary.
            let mut result = json!({});
            result["ok"] = reply;
            result["budget"] = budget;
            result
        }
        Err(error) => {
            let mut reply = failure(&error);
            reply["budget"] = budget;
            reply
        }
    }
}

/// An error as the envelope carries it: `{error: {code, message}}`. `code` is the message's
/// leading upper-case code (`CONFLICT`, `CONFIRM_RECONCILED`, …) or null; `message` the rest.
pub fn failure(error: &str) -> Value {
    let coded = error.split_once(':').filter(|(code, _)| {
        code.len() > 1 && code.starts_with(|c: char| c.is_ascii_uppercase())
            && code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    });
    let (code, message) = match coded { Some((code, rest)) => (Some(code), rest), None => (None, error) };
    json!({"error": {"code": code, "message": message.trim()}})
}

impl Runtime {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        // Before the library is loaded, which makes one: a folder with none is a new copy.
        let reporting = crate::reporting::Reporting::new(data_dir, !budgets::kept_in(data_dir));
        let usage = crate::usage::Usage::open(data_dir);
        vault::init(data_dir);
        // Before any budget is opened: it says who may read one that someone shared.
        let cloud = cloud::Cloud::new(data_dir);
        let mut library = budgets::Budgets::load(data_dir)?;
        crate::library_api::repair_local_catalog(&mut library)?;
        let store = crate::library_api::open_current(&mut library)?;
        Ok(Self {
            db: Database::new(store), library: Library(Mutex::new(library)),
            cloud, assistant: assistant::Assistant::new(data_dir.to_path_buf()),
            simplefin: simplefin::SimpleFin::new(data_dir), ibkr: ibkr::Ibkr::new(), pending_import: ynab_capture::PendingImport::default(),
            data_dir: data_dir.to_path_buf(),
            usage, reporting,
            search: crate::search::Sessions::default(),
            history: Histories::default(),
            commands: tokio::sync::Mutex::new(()),
            bank_commands: tokio::sync::Mutex::new(()),
        })
    }

    /// A complete snapshot for native clients. Unlike the desktop IPC light serializer this
    /// carries import metadata as well, for lossless existing-Android JSON migration/export.
    pub fn load(&self) -> Result<Value, String> {
        self.history.snapshot(&self.db, false)
    }

    /// `load` for a client that keeps the light copy and lets the store hold the rest.
    pub fn load_light(&self) -> Result<Value, String> {
        self.history.snapshot(&self.db, true)
    }

    /// `dispatch`, waited for: every test's call.
    pub fn call(&self, method: &str, p: Value) -> Result<Value, String> {
        crate::block_on(self.dispatch(method, p))
    }

    /// A call as an app makes it: `dispatch`'s reply in its `envelope`, which says what happened
    /// to the open budget. The phones' `service` and the desktop's `engine_call` both answer this.
    pub async fn answer(&self, method: &str, p: Value) -> Value {
        let _turn = self.turn(method).await;
        // A call beside the queue never waits for the store (the register's keystrokes, search,
        // status polls): a busy store leaves its budget unknown. A queued call holds the queue, and
        // the apps need its answer, so it waits.
        let wait = !independent(method);
        let before = self.open(wait);
        let result = self.route(method, p).await;
        let after = if before.is_some() { self.open(wait) } else { None };
        envelope(method, before.as_ref(), after.as_ref(), result)
    }

    /// `answer`, waited for: a phone's call.
    pub fn answer_now(&self, method: &str, p: Value) -> Value {
        crate::block_on(self.answer(method, p))
    }

    /// The open budget's id and revision, for the envelope. Without `wait`, `None` while another
    /// call holds the store (`Database::try_store`).
    fn open(&self, wait: bool) -> Option<Open> {
        let store = if wait { self.db.store() } else { self.db.try_store()? };
        Some(match store {
            Ok(store) => Open { id: Some(store.id().to_owned()), token: store.status().ok().map(|s| s.token) },
            Err(_) => Open::default(),
        })
    }

    /// Cheap native refresh probe: a stable revision needs no ledger read or JSON round trip.
    fn native_status(&self) -> Result<Value, String> {
        self.history.status(&self.db)
    }

    /// The revision a service's change is for: `expectedToken`, or the open budget's now. One the
    /// budget has moved past is refused with `stale`.
    fn revision(&self, p: &Value, stale: impl FnOnce() -> String) -> Result<String, String> {
        let now = self.db.store()?.status()?.token;
        match optional::<String>(p, "expectedToken")? {
            Some(token) if token != now => Err(stale()),
            _ => Ok(now),
        }
    }

    /// Only a validated, explicitly approved first upgrade needs the network.
    /// The first attempt returns before backup, journal append or history.
    /// Retry the local edit, never the external operation which produced it.
    async fn commit_user_edit(&self, p: &Value, recovering: bool, card: Option<(String,String)>) -> Result<Value,String> {
        let first = self.history.commit_edit(&self.db, p, recovering, card.clone());
        if !matches!(&first, Err(e) if e == crate::edit_review::RESERVE_UPGRADE) {
            return first;
        }
        let local = self.db.store()?.id().to_owned();
        let grant = cloud::v2::reserve_upgrade(&self.cloud, &self.library, &local).await?;
        self.history.commit_reserved(&self.db, p, recovering, card, Some(grant))
    }

    /// A change a service worked out, saved as an edit is (`Histories::edit`): `steps` at `token`,
    /// with one Undo and an edit's reply, or `{review}` when it needs the person's approval. A
    /// change with nothing in it commits nothing (`Histories::unchanged`).
    async fn save_change(&self, p: &Value, token: &str, steps: Value) -> Result<Value, String> {
        self.save_change_with_card(p, token, steps, None).await
    }

    async fn save_change_with_card(&self, p: &Value, token: &str, steps: Value, card: Option<(String, String)>) -> Result<Value, String> {
        let request = crate::edit_history::request(p, token, steps);
        if request["steps"].as_array().is_some_and(|steps| steps.iter().all(|s| s.get("patch").is_some_and(|patch| patch == &json!({})))) {
            return self.history.unchanged(&self.db, &request);
        }
        self.commit_user_edit(&request, false, card).await
    }

    /// A service's change as a patch step: nothing when the patch is empty.
    async fn save_patch(&self, p: &Value, token: &str, patch: crate::patch::Patch) -> Result<Value, String> {
        let steps = if patch.is_empty() { json!([]) } else { json!([{"patch": value(patch)?}]) };
        self.save_change(p, token, steps).await
    }

    /// Tells a card's conversation where it stands after the budget's own Undo or Redo. A
    /// conversation deleted since has nothing to tell.
    fn tell_card(&self, moved: Option<((String, String), assistant::proposals::Status)>) {
        if let Some(((thread, proposal), status)) = moved {
            let _ = assistant::assistant_mark(&self.db, &self.assistant, thread, proposal, status, None);
        }
    }

    /// The budget's own Undo or Redo: the reply says what changed and no budget crosses. It leaves
    /// `recovery.json` alone.
    fn undo_redo_patch(&self, redo: bool, p: &Value) -> Result<Value, String> {
        // Told once the store is released: telling a card reads the budget's folder from it.
        let (reply, moved) = self.history.undo_redo_patch(&self.db, redo, p)?;
        self.tell_card(moved);
        Ok(reply)
    }

    /// The copy of the store's budget a read is of (`read_copy`), then `steps` made on it, when
    /// they're sent: what a form shows before it saves them. Nothing is saved, and the store's lock
    /// is released before the steps run.
    fn what_if(&self, p: &Value) -> Result<domain::Budget, String> {
        let mut steps = optional::<Vec<commands::Step>>(p, "steps")?.filter(|steps| !steps.is_empty());
        // The guard ends with this statement: a report never holds up an edit.
        let budget = match self.db.store() {
            Ok(mut store) => {
                // A step's transaction keeps what the window's light copy leaves out.
                if let Some(steps) = steps.as_mut() { store.restore_steps(steps)?; }
                read_copy(&mut store, p, "patch")?
            }
            // A budget sync closed has moved on, for whoever asked about a revision of it.
            Err(_) if p.get("expectedToken").is_some_and(|t| !t.is_null()) => return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit.")),
            Err(error) => return Err(error),
        };
        match steps { Some(steps) => commands::apply_steps(budget, steps), None => Ok(budget) }
    }

    /// A read, or a dry run of a changing method, on a copy of the store's budget (`what_if`).
    /// Nothing commits, and no budget crosses from the app. `validate` checks the copy, as the
    /// engine checks a budget an app sends (`engine_calls`).
    fn query_budget(&self, p: &Value) -> Result<Value, String> {
        let method = field::<String>(p, "method")?;
        let params = p.get("params").cloned().unwrap_or_else(|| json!({}));
        if !params.is_object() { return Err("params must be a JSON object".into()); }
        let budget = self.what_if(p)?;
        if method == "validate" { domain::validate(&budget)?; }
        if !commands::changes_budget(&method) {
            let read = || commands::read(&budget, &method, &params);
            // The saved budget itself, with no draft or steps on it, is checked already.
            let sent = |key: &str| p.get(key).is_some_and(|v| !v.is_null());
            return if sent("patch") || sent("steps") { read() } else { domain::known_valid(&budget, read) };
        }
        let outcome = commands::apply(budget.clone(), &method, &params)?;
        let summary = outcome.preview(&params)?;
        let upsert = crate::patch::Patch::diff(&budget, &outcome.budget).transactions.map(|c| c.upsert).unwrap_or_default();
        Ok(json!({"summary":summary,"transactions":upsert}))
    }

    fn search_open(&self, p: &Value) -> Result<Value, String> {
        use urbudget_core::search::contract::{errors, ClientSources, SearchContext, CONTRACT_VERSION};
        if field::<u32>(p, "contract")? != CONTRACT_VERSION {
            return Err(format!("{} This version of search expects contract {CONTRACT_VERSION}.", errors::VERSION));
        }
        let context: SearchContext = field(p, "context")?;
        let sources: ClientSources = optional(p, "sources")?.unwrap_or_default();
        // Read on this private path; the store lock ends before indexing starts.
        let copy = crate::search::copy_for(&self.db, &self.library, &context, optional(p, "budget")?, |s| read_copy(s, p, "patch"))?;
        value(self.search.open(&context, sources, copy)?)
    }

    /// Tests' setup (`save_budget`, which no app sends): `budget` saved whole as the open budget,
    /// trusted, at `expectedToken`; with none open and no token, a new budget in the library. The
    /// reply is the budget as `load` gives it. The cloud's tests set budgets up with it too.
    #[cfg(any(test, feature = "test-support"))]
    fn seed(&self, p: &Value) -> Result<Value, String> {
        let budget = field::<domain::Budget>(p, "budget")?;
        let expected = field::<String>(p, "expectedToken")?;
        if !self.db.is_open() && expected.is_empty() {
            let mut catalog = self.library.lock();
            let id = cloud::v2::create_owned(&self.cloud, &mut catalog)?;
            let store = crate::library_api::fill_new(&mut catalog, &id, &budget)?;
            catalog.set_current(&id)?;
            self.db.replace(Some(store));
        } else {
            let mut store = self.db.store().map_err(|_| t!("CONFLICT: The budget changed. Reload it before saving your edit."))?;
            if store.status()?.token != expected { return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit.")); }
            store.save(&budget, &expected)?;
        }
        self.load()
    }

    /// Runs `method`, in its turn (`turn`).
    pub async fn dispatch(&self, method: &str, p: Value) -> Result<Value, String> {
        let _turn = self.turn(method).await;
        self.route(method, p).await
    }

    /// Waits for `method`'s turn, held until its call ends: in the command queue, which keeps the
    /// order of calls across the apps' threads, unless it's `independent`; and behind the bank
    /// connections' network work for theirs (`BANK_NETWORK`).
    async fn turn(&self, method: &str) -> (Option<tokio::sync::MutexGuard<'_, ()>>, Option<tokio::sync::MutexGuard<'_, ()>>) {
        let command = if independent(method) { None } else { Some(self.commands.lock().await) };
        let bank = if BANK_NETWORK.contains(&method) { Some(self.bank_commands.lock().await) } else { None };
        (command, bank)
    }

    async fn route(&self, method: &str, p: Value) -> Result<Value, String> {
        if method == "reporting" { return self.reporting.command(p).await; }
        let observation = self.reporting.observe(method, &p);
        let result = self.route_inner(method, p).await;
        if let Some(o) = observation { self.reporting.complete(o, &result); }
        result
    }

    async fn route_inner(&self, method: &str, p: Value) -> Result<Value, String> {
        let text = |key: &str| field::<String>(&p, key);
        // Authoring and reading use the store's normal gates. These commands
        // cross the resource boundary or replace the complete shared ledger.
        if matches!(method, "backup_database" | "list_backups" | "restore_backup_file"
            | "restore_budget" | "prune_backups" | "fresh_start"
            | "simplefin_connect" | "simplefin_disconnect" | "ibkr_connect" | "ibkr_disconnect") {
            if let Ok(store) = self.db.store() {
                store.require_resource_owner()?;
            }
        }
        match method {
            // The language of the messages the services return from now on ("ar" or "en").
            "set_language" => { crate::i18n::set_language(&text("language")?); Ok(Value::Null) }
            "method_table" => Ok(method_table()),
            // Counts this copy as in use, at most once a day (usage.rs). The app asks only while its
            // Count this copy as in use switch is on, with its `platform`, `channel` and `version`.
            "usage_report" => {
                let Some(site) = usage_site() else { return Ok(Value::Null) };
                self.usage.report(&site, &text("platform")?, &text("channel")?, &text("version")?).await?;
                Ok(Value::Null)
            }
            "host_events" => value(host::drain()),
            "load_budget" => {
                crate::cloud::v2::close_unreadable(&self.db, &self.library)?;
                // The desktop's backup setting from before the store kept one, moved there once.
                if let (Some(keep), true) = (optional::<usize>(&p, "legacyBackupKeep")?, self.db.is_open()) {
                    self.db.store()?.initialize_backup_retention(keep)?;
                }
                if !p["light"].as_bool().unwrap_or(false) {
                    self.load()
                } else if let Some(from) = p["sinceToken"].as_str().filter(|s| !s.is_empty()) {
                    self.history.refresh(&self.db, from)
                } else {
                    self.load_light()
                }
            }
            "native_budget_status" => self.native_status(),
            "snapshot_budget" => value(self.db.store()?.full_draft(None)?),
            "database_status" => value(self.db.store()?.status()?),
            #[cfg(any(test, feature = "test-support"))]
            "save_budget" => self.seed(&p),
            "edit_budget" => self.commit_user_edit(&p, false, None).await,
            "query_budget" => self.query_budget(&p),
            // The register's matcher (docs/plans/2026-12-17-search-review/register-contract.md):
            // an index per revision, read outside the store's lock and the command queue.
            "register_prepare" => {
                // The guard ends with this statement: indexing never holds up an edit.
                let (budget, token, permit) = {
                    let mut store = self.db.store()?;
                    let budget = read_copy(&mut store, &p, "patch")?;
                    (budget, store.status()?.token, store.permit()?)
                };
                Ok(self.search.register.prepare(&budget, &token, permit))
            }
            "register_query" => self.search.register.query(&p),
            "register_release" => { self.search.register.release(&p); Ok(Value::Null) }
            "search_open" => self.search_open(&p),
            "search_query" => value(self.search.query(&field(&p, "context")?, &field(&p, "request")?)?),
            "search_refresh" => {
                let context: urbudget_core::search::contract::SearchContext = field(&p, "context")?;
                let practice = optional(&p, "budget")?;
                // `patch` is the records changed since the prepared revision; the desktop window's
                // copy is `draftPatch`.
                let opened = self.search.refresh(&text("session")?, &context, optional(&p, "patch")?, optional::<String>(&p, "baseToken")?.as_deref().zip(optional(&p, "baseDraftGeneration")?),
                    || crate::search::copy_for(&self.db, &self.library, &context, practice, |s| read_copy(s, &p, "draftPatch")))?;
                value(opened)
            }
            "search_sources" => value(self.search.set_sources(&text("session")?, field(&p, "sources")?)?),
            "search_resolve" => value(self.search.resolve(&text("session")?, &field(&p, "context")?, field(&p, "destination")?)?),
            "search_close" => { self.search.close(&text("session")?); Ok(Value::Null) }
            // `platform` is accepted; the whole registry comes back and each entry names its platforms.
            "search_registry" => value(crate::search::registry_export()),
            // The rows as stored, heavy extras and all, read from the file rather than the store's
            // copy, so a test sees any drift between the two.
            "saved_budget" => {
                let (budget, status) = self.db.store()?.saved()?;
                Ok(json!({"budget":budget,"token":status.token}))
            }
            "undo_budget" | "redo_budget" => self.undo_redo_patch(method == "redo_budget", &p),
            // The notes the assistant keeps for the budget, made exactly `notes`: saved as an edit.
            // With `expectedToken`, the budget must still be at that revision, as for any save.
            "assistant_notes_commit" => {
                let token = self.revision(&p, || t!("CONFLICT: The budget changed. Reload it before saving your edit."))?;
                let patch = assistant::assistant_notes(&self.db, None, field(&p, "notes")?)?;
                self.save_patch(&p, &token, patch).await
            }
            "assistant_thread" => {
                let mut view = assistant::dispatch(method, p.clone(), &self.db, &self.assistant, &self.simplefin, &self.cloud).await?;
                let store = self.db.store()?;
                let (id, token) = (store.id().to_owned(), store.status()?.token);
                drop(store);
                let thread = text("id")?;
                let histories = self.history.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((_, proposal)) = histories.get(&id).filter(|h| h.token == token).and_then(|h| h.latest_proposal()).filter(|(of, _)| of == &thread) {
                    view["undoable"] = json!(proposal);
                }
                Ok(view)
            }
            // A card's change, made again on the budget as it is now and saved as an edit (its
            // funding steps when it moves money, else its patch). The card is marked applied once
            // the change is saved, and the budget's Undo takes it back as the card's (`History::
            // proposal`). One needing approval replies `{review, proposal}` with the card as it
            // was; one the budget moved past replies with the card made again and `patch: null`.
            "assistant_apply_commit" => {
                // The card is made again on the budget as it is now: at `expectedToken` when the
                // app sends it (stale is refused, as for any save), else whatever the app last saw.
                let token = self.revision(&p, || t!("CONFLICT: The budget changed. Reload it before saving your edit."))?;
                let mut asked = p.clone();
                asked["settle"] = json!(false);
                let result = assistant::dispatch("assistant_apply", asked, &self.db, &self.assistant, &self.simplefin, &self.cloud).await?;
                if result["patch"].is_null() {
                    let mut reply = self.native_status()?;
                    reply["patch"] = Value::Null;
                    reply["summary"] = Value::Null;
                    reply["proposal"] = result["proposal"].clone();
                    return Ok(reply);
                }
                let steps = match result.get("funding").filter(|f| !f.is_null()) {
                    Some(funding) => funding["steps"].clone(),
                    None => json!([{"patch": result["patch"]}]),
                };
                let card = (text("threadId")?, text("proposalId")?);
                let mut reply = self.save_change_with_card(&p, &token, steps, Some(card.clone())).await?;
                if reply.get("review").is_some() {
                    reply["proposal"] = result["proposal"].clone();
                    return Ok(reply);
                }
                reply["proposal"] = assistant::assistant_mark(&self.db, &self.assistant, card.0, card.1, assistant::proposals::Status::Applied, None)?;
                Ok(reply)
            }
            // The budget's Undo of a card's change, while it's still the latest: the Undo's reply,
            // or `{review}` when it needs the person's approval, with the card as it now stands.
            "assistant_undo_commit" => {
                let thread = text("threadId")?;
                let proposal = text("proposalId")?;
                let expected = text("expectedToken")?;
                let id = self.db.store()?.id().to_owned();
                let permitted = self.history.lock().unwrap_or_else(|e| e.into_inner()).get(&id).is_some_and(|history| {
                    history.token == expected && history.latest_proposal() == Some(&(thread.clone(), proposal.clone()))
                });
                if !permitted { return Err(t!("The budget changed after this proposal. Use the budget's undo history to review later changes.")); }
                assistant::verify_undo_proposal(&self.db, &self.assistant, &thread, &proposal)?;
                let (mut reply, _card) = self.history.undo_redo_patch(&self.db, false, &p)?;
                if reply.get("review").is_some() { return Ok(reply); }
                // Marked once the store is released: marking a card reads the budget's folder from it.
                reply["proposal"] = assistant::assistant_mark(&self.db, &self.assistant, thread, proposal, assistant::proposals::Status::Undone, None)?;
                Ok(reply)
            }
            m if m.starts_with("library_") || m.starts_with("editor_") => crate::library_api::dispatch(&self.cloud, &self.db, &self.library, &self.history, m, &p).await,
            // With `expectedToken`, the open budget must still be at that revision.
            "fresh_start" => value(crate::library_api::fresh_start(&self.cloud, &self.db, &self.library, &text("name")?, &text("asOf")?,
                optional::<String>(&p, "expectedToken")?.as_deref(), optional::<bool>(&p, "localOnly")?.unwrap_or(false))?),
            "create_budget" => {
                let budget = field::<domain::Budget>(&p, "budget")?;
                domain::validate(&budget)?;
                // Reading a standalone backup must remain possible even if its data
                // exceeds the authoring floor. Reserve a device-only copy up front.
                // A replacement of an existing file still uses restore_backup.
                let local_only = optional::<bool>(&p, "localOnly")?.unwrap_or(false)
                    || (crate::format::COMPATIBILITY_RELEASE && optional::<bool>(&p, "restoreCopy")?.unwrap_or(false)
                        && crate::format::needs_newer_schema(&budget));
                let mut library = self.library.lock();
                let id = cloud::v2::create_with_scope(&self.cloud, &mut library, &budget, local_only)?;
                crate::library_api::fill_new(&mut library, &id, &budget)?;
                value(id)
            }
            // A JSON copy of the saved budget in its backups folder; with `database`, a copy of its
            // database file (the desktop's Back up now).
            "backup_database" => value(if p["database"] == true { self.db.store()?.backup()? } else { self.db.store()?.backup_portable()? }),
            "list_backups" => {
                let folder = self.db.store()?.folder().join("backups");
                let entries = match std::fs::read_dir(&folder) { Ok(e) => e, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!([])), Err(e) => return Err(e.to_string()) };
                let mut files: Vec<_> = entries.filter_map(Result::ok).filter(|e| e.path().is_file()).filter(|e| {
                    let name = e.file_name().to_string_lossy().into_owned(); name.starts_with("budget-") && (name.ends_with(".json") || name.ends_with(".sqlite3"))
                }).map(|e| json!({"name":e.file_name().to_string_lossy(),"path":e.path().to_string_lossy(),"bytes":e.metadata().map(|m| m.len()).unwrap_or(0)})).collect();
                files.sort_by(|a,b| b["name"].as_str().cmp(&a["name"].as_str()));
                value(files)
            }
            "restore_backup_file" => {
                let root = self.db.store()?.folder().join("backups").canonicalize().map_err(|e| e.to_string())?;
                let path = PathBuf::from(text("path")?).canonicalize().map_err(|e| e.to_string())?;
                if path.parent() != Some(root.as_path()) || !path.is_file() { return Err(t!("Choose a backup from this budget's backup folder.")); }
                let budget = match path.extension().and_then(|s| s.to_str()) {
                    Some("json") => serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?,
                    Some("sqlite3") => Store::open(&path)?.load()?.budget,
                    _ => return Err(t!("Choose a JSON or SQLite budget backup.")),
                };
                self.history.restore(&self.db, &budget, &text("expectedToken")?, p["light"] == true)
            }
            "backup_retention" => value(self.db.store()?.backup_retention()?),
            "set_backup_retention" => { self.db.store()?.set_backup_retention(field(&p, "keep")?)?; Ok(Value::Null) }
            "prune_backups" => value(self.db.store()?.prune_backups(field(&p, "keep")?)?),
            // A JSON backup, or one from the budget's backup folder (`restore_backup_file`), replaces
            // the open budget as one edit Undo takes back (`Histories::restore`).
            "restore_budget" => self.history.restore(&self.db, &field(&p, "budget")?, &text("expectedToken")?, p["light"] == true),
            "restore_recovery" => self.commit_user_edit(&p, true, None).await,
            "read_recovery" => {
                let mut store = self.db.store()?;
                store.require_resource_reader()?;
                value(store.read_recovery()?)
            }
            "discard_recovery" => {
                let store = self.db.store()?;
                store.require_resource_reader()?;
                store.discard_recovery()?;
                Ok(Value::Null)
            }
            "export_budget" => {
                // The phones' exports and recovery copies. Compact, or a backup can pass the import
                // limit in indentation alone, and null once sync has closed the budget.
                let compact = p["compact"].as_bool().unwrap_or(false);
                let mut store = match self.db.store() {
                    Ok(store) => store,
                    Err(_) if compact => return Ok(Value::Null),
                    Err(error) => return Err(error),
                };
                store.require_resource_owner()?;
                let budget = store.full_draft(optional(&p, "patch")?)?;
                value(if compact { serde_json::to_string(&budget) } else { serde_json::to_string_pretty(&budget) }.map_err(|e| e.to_string())?)
            }
            // The account and sync, as the desktop reaches them too (`cloud::dispatch`).
            m if cloud::handles(m) => cloud::dispatch(&self.cloud, &self.db, &self.library, m, &p).await,
            "billing_context" => crate::billing::context(&self.cloud).await,
            "billing_verify" => crate::billing::verify(&self.cloud, p).await,
            "billing_apple_context" => crate::billing::apple_context(&self.cloud).await,
            "billing_apple_verify" => crate::billing::apple_verify(&self.cloud, text("transaction")?).await,
            // A bank connection's reviewed rows, saved as an edit's `bankApply` step with the day the
            // account is synced through, as the desktop saves them.
            "simplefin_import" => {
                let token = self.revision(&p, || t!("CONFLICT: The budget changed. Refresh the bank review before importing."))?;
                let step = json!({"method": "bankApply", "params": {"accountId": p["account"].as_str().unwrap_or_default(),
                    "choices": p["choices"], "through": p["through"].as_str().unwrap_or_default()}});
                self.save_change(&p, &token, json!([step])).await
            }
            "simplefin_sync" => {
                let expected = optional::<String>(&p, "expectedToken")?;
                if expected.as_ref().is_some_and(|token| self.db.store().and_then(|s| s.status()).map(|s| s.token != *token).unwrap_or(true)) {
                    return Err(t!("The budget changed. Refresh the bank review before downloading."));
                }
                let result = value(simplefin::simplefin_sync_compact(&self.db, &self.simplefin, None, p["refresh"].as_bool().unwrap_or(true)).await?)?;
                if expected.as_ref().is_some_and(|token| self.db.store().and_then(|s| s.status()).map(|s| s.token != *token).unwrap_or(true)) {
                    return Err(t!("The budget changed while downloading. Refresh the bank review before importing."));
                }
                Ok(result)
            }
            // What the last download's brokerage accounts hold goes into the budget, saved as an
            // edit. A download with no holdings, or none that changed, saves nothing.
            "simplefin_holdings" => {
                let token = self.revision(&p, || t!("CONFLICT: The budget changed. Refresh the bank review before importing."))?;
                let patch = simplefin::simplefin_holdings(&self.db, &self.simplefin, None)?;
                self.save_patch(&p, &token, patch).await
            }
            m if m.starts_with("assistant_") => assistant::dispatch(m, p, &self.db, &self.assistant, &self.simplefin, &self.cloud).await,
            m if m.starts_with("simplefin_") => simplefin::dispatch(m, p, &self.db, &self.simplefin).await,
            // A statement brought into the budget (`ibkr_apply`, a patch step) or its deposits
            // (`ibkr_import`, an `investmentImport` step, as the desktop saves them), saved as an
            // edit. A statement that brings nothing new saves nothing.
            "ibkr_apply" => {
                let token = self.revision(&p, || t!("CONFLICT: The budget changed. Sync with Interactive Brokers again."))?;
                let links = serde_json::from_value(p["links"].clone()).unwrap_or_default();
                let patch = ibkr::ibkr_apply(&self.db, &self.ibkr, None, links)?;
                self.save_patch(&p, &token, patch).await
            }
            "ibkr_import" => {
                let token = self.revision(&p, || t!("CONFLICT: The budget changed. Sync with Interactive Brokers again."))?;
                let step = json!({"method": "investmentImport", "params": {"accountId": p["account"].as_str().unwrap_or_default(), "choices": p["choices"]}});
                self.save_change(&p, &token, json!([step])).await
            }
            m if m.starts_with("ibkr_") => ibkr::dispatch(m, p, &self.db, &self.ibkr).await,
            "ynab_tokens" | "forget_ynab_token" | "ynab_plans" | "sync_ynab" | "accept_ynab_import" | "resolve_ynab" => ynab_capture::dispatch(method, p, &self.db, &self.pending_import).await,
            // A period's months, category by category, later ones rolled forward from the targets
            // (`plan::plan_with`): the desktop's Plan page and Budget calendar (Requests 72 and 73),
            // of the copy `query_budget` reads, after `steps` when they're sent. `spending` "usual":
            // everyday spending as recent months went, where that's more than targets ask. With
            // `edits` (`plan::edits`, the phones' planner; an empty list is none yet), the plan with
            // them in it, the steps that save them and each category's changes ahead.
            "budget_plan" => {
                let spending = if optional::<String>(&p, "spending")?.as_deref() == Some("usual") { urbudget_core::plan::Spending::Usual } else { urbudget_core::plan::Spending::Targets };
                if let Some(edits) = optional::<Vec<urbudget_core::plan::edits::Edit>>(&p, "edits")? {
                    return value(urbudget_core::plan::edits::edited(&self.what_if(&p)?, &edits, &text("today")?, &text("from")?, &text("to")?, spending)?);
                }
                value(urbudget_core::plan::plan_with(&self.what_if(&p)?, &text("today")?, &text("from")?, &text("to")?, spending)?)
            }
            // What stops each saved view opening as saved, in the copy `query_budget` reads
            // (`search::views`): `{views, slots?}` → `{views: [{id, problems}]}`.
            "saved_view_problems" => value(urbudget_core::search::views::problems_request(&self.what_if(&p)?, &p)?),
            // Whether a reading of bank texts has the texts' own money, in the budget's `currency`
            // (`engine_calls::check_amounts`): null, or an error naming the item.
            "sms_check_amounts" => crate::engine_calls::check_amounts(&p, &text("currency")?).map(|()| Value::Null),
            // Every date preset's days and months on `today` (`search::query::presets`).
            "date_presets" => value(json!({"presets": urbudget_core::search::query::presets(&text("today")?)?})),
            // A statement file's text from its bytes in base64, and a workbook's `sheet` (`bank_csv::decode_base64`).
            "decode_statement" => value(urbudget_core::bank_csv::decode_base64(&text("base64")?, optional::<String>(&p, "sheet")?.as_deref())?),
            // The display formats a budget made from an import in `currency` takes from the open
            // one's, `like` (`ynab_files::formats_like`).
            "import_formats" => value(urbudget_core::ynab_files::formats_like(&text("currency")?, p.get("like").unwrap_or(&Value::Null))),
            // The engine's calls that need no budget, as the phones' `invoke` answers them.
            m if crate::engine_calls::BUDGETLESS.contains(&m) => crate::engine_calls::call(m, None, &p),
            _ => Err(format!("Unknown native service command: {method}")),
        }
    }

}
