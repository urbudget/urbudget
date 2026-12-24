//! Copying a set-aside file is a two-database operation. Reserve an invisible
//! destination, commit its whole contents, then publish in the catalog. Only
//! an authorized retry can finish a reservation. Startup never grants access.
use super::*;
use crate::{domain::Budget, store::Store, sync_storage::EditorCheckpoint};
use sha2::{Digest, Sha256};

fn origin(id: &str, withdrawn_account: Option<&str>) -> String {
    let value = json!(["recovery-source/1", id, withdrawn_account]);
    format!("{:x}", Sha256::digest(value.to_string()))
}

fn changed() -> String {
    format!("ACCESS_CHANGED: {}", t!("The recovery source changed."))
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Saved {
        id: &'a str,
        selected: Option<&'a str>,
        revision: i64,
        editor: bool,
    },
    Withdrawn {
        id: &'a str,
        account: &'a str,
        sealed: &'a [u8],
    },
}

impl<'a> Source<'a> {
    /// Resolve the *new* file's enrollment in the same transaction that
    /// publishes it. A detached editor is never an account-budget owner.
    fn enrollment(self, db: &Connection) -> Result<Option<&'a str>> {
        match self {
            Self::Saved {
                id,
                selected,
                editor: true,
                ..
            } => {
                if !Budgets::detached_edit(db, id, selected.ok_or_else(changed)?)? {
                    return Err(changed());
                }
                Ok(None)
            }
            Self::Saved { id, selected, .. } => Ok(if copy_eligible(db, id, selected)? {
                selected
            } else {
                None
            }),
            Self::Withdrawn {
                id,
                account,
                sealed,
            } => {
                // A prior build may still be finishing its original handoff.
                let available: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM withdrawn_work WHERE account_id=?1 AND id=?2 AND sealed=?3)
                     AND NOT EXISTS(SELECT 1 FROM lifecycle_jobs WHERE kind='initialize' AND state='pending'
                       AND json_extract(data,'$.payload.withdrawn.account')=?1
                       AND json_extract(data,'$.payload.withdrawn.source')=?2)",
                    params![account, id, sealed], |r| r.get(0)).map_err(error)?;
                if !available {
                    return Err(format!(
                        "ACCESS_CHANGED: {}",
                        t!("The recovery source is no longer available.")
                    ));
                }
                Ok(None)
            }
        }
    }

    fn request(
        self,
        enrollment: Option<&str>,
        budget: &Budget,
        drafts: &[EditorCheckpoint],
        journal: &Option<Value>,
    ) -> Result<String> {
        // The catalog holds an opaque retry key, never a second copy of
        // transaction data, raw form values or secrets.
        let mut digest = Sha256::new();
        let scope = match self {
            Self::Saved {
                id,
                selected,
                revision,
                editor,
            } => json!(["file", id, revision, selected, editor, enrollment]),
            Self::Withdrawn { id, account, .. } => json!(["withdrawn", account, id]),
        };
        serde_json::to_writer(&mut digest, &("recovery/1", scope, budget, drafts, journal))
            .map_err(error)?;
        Ok(format!("{:x}", digest.finalize()))
    }
}

impl Budgets {
    /// Catalog-only identity for the library. Never open or decrypt copies to render the list.
    pub fn recovered_destinations(&self) -> Result<std::collections::HashMap<String, i64>> {
        let mut q = self.connection.prepare(
            "SELECT destination, number FROM recovered_local_copies"
        ).map_err(error)?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    }

    /// Replaying the host command after an interrupted response must not
    /// require a sealed source that was consumed by the original commit.
    pub fn withdrawn_receipt(&self, account: &str, id: &str) -> Result<Option<String>> {
        self.connection
            .query_row(
                "SELECT b.id FROM recovery_copies r JOIN local_budgets b ON b.id=r.destination
             JOIN device_only p ON p.local_budget_id=b.id
             WHERE r.origin=?1 AND r.published=1 AND b.lifecycle='active' AND b.account_id IS NULL
             AND NOT EXISTS(SELECT 1 FROM withdrawn_work WHERE account_id=?2 AND id=?3)",
                params![origin(id, Some(account)), account, id],
                |r| r.get(0),
            )
            .optional()
            .map_err(error)
    }

    /// Permanent deletion also covers scratch files left by an interrupted
    /// copy. Only the owning reservation can authorize removal. A published
    /// result is independent and must never be deleted with the original.
    pub(super) fn discard_unpublished(
        &self,
        tx: &Connection,
        source: &str,
        account: Option<&str>,
    ) -> Result<()> {
        let mut q = tx
            .prepare(
                "SELECT destination FROM recovery_copies WHERE origin=?1 AND published=0
            AND NOT EXISTS(SELECT 1 FROM local_budgets WHERE id=destination)",
            )
            .map_err(error)?;
        let ids = q
            .query_map([origin(source, account)], |r| r.get::<_, String>(0))
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        for id in ids {
            let _lease = self
                .claim_local_lease(&id)?
                .ok_or("Another process is initializing this budget.")?;
            let parent = self.data_dir.join("v2/budgets");
            for dir in [parent.join(format!(".recovery-{id}")), parent.join(&id)] {
                if dir.try_exists().map_err(error)? {
                    if dir.is_symlink() {
                        return Err(changed());
                    }
                    std::fs::remove_dir_all(dir).map_err(error)?;
                }
            }
            tx.execute(
                "DELETE FROM recovery_copies WHERE destination=?1 AND published=0",
                [id],
            )
            .map_err(error)?;
        }
        Ok(())
    }

    pub fn recover_saved(
        &mut self,
        store: &mut Store,
        selected: Option<&str>,
        still_selected: impl Fn() -> bool,
    ) -> Result<String> {
        let permit = store.permit()?;
        let access = store.resource_access()?;
        let editor = matches!(&access, Some((account, role)) if role == "editor"
            && Some(account.as_str()) == selected && self.detached_edit_recovery(store.id(), account)?);
        if !editor {
            store.require_resource_owner()?;
        }
        let (mut budget, status) = store.saved()?;
        let drafts = store.editor_checkpoints()?;
        let journal = store.read_recovery()?;
        budget.name = format!("{} (Recovered)", budget.name);
        let source = Source::Saved {
            id: store.id(),
            selected,
            revision: status.revision,
            editor,
        };
        self.publish_recovery(source, budget, drafts, journal, || {
            permit.check()?;
            if !still_selected()
                || store.resource_access()? != access
                || store.status()?.token != status.token
            {
                return Err(changed());
            }
            Ok(())
        })
    }

    pub fn recover_withdrawn(
        &mut self,
        account: &str,
        id: &str,
        sealed: &[u8],
        budget: Budget,
        drafts: Vec<EditorCheckpoint>,
        journal: Option<Value>,
        unlocked: impl Fn() -> bool,
    ) -> Result<String> {
        self.publish_recovery(
            Source::Withdrawn {
                account,
                id,
                sealed,
            },
            budget,
            drafts,
            journal,
            || if unlocked() { Ok(()) } else { Err(changed()) },
        )
    }

    fn publish_recovery(
        &mut self,
        source: Source<'_>,
        mut budget: Budget,
        mut drafts: Vec<EditorCheckpoint>,
        journal: Option<Value>,
        check: impl Fn() -> Result<()>,
    ) -> Result<String> {
        check()?;
        let account = source.enrollment(&self.connection)?;
        // Copies contain abandoned drafts, never a live editor in this process.
        for draft in &mut drafts {
            draft.process_owner.clear();
        }
        drafts.sort_by(|a, b| a.editor_id.cmp(&b.editor_id));
        let request = source.request(account, &budget, &drafts, &journal)?;
        if let Some(draft) = journal {
            // A previously recovered file can already contain "recovery-file".
            let mut editor_id = "recovery-file".to_owned();
            for n in 1.. {
                if !drafts.iter().any(|d| d.editor_id == editor_id) {
                    break;
                }
                editor_id = format!("recovery-file-{n}");
            }
            drafts.push(EditorCheckpoint {
                editor_id,
                epoch: request.clone(),
                process_owner: String::new(),
                target: json!({"kind":"budget"}),
                baseline: json!({}),
                draft,
            });
            drafts.sort_by(|a, b| a.editor_id.cmp(&b.editor_id));
        }
        // No local_budgets row exists while the file is being initialized:
        // neither library enumeration nor sync can observe a partial copy.
        let from = match source {
            Source::Saved { id, .. } => origin(id, None),
            Source::Withdrawn { id, account, .. } => origin(id, Some(account)),
        };
        self.connection.execute(
            "INSERT INTO recovery_copies(request,destination,origin) VALUES(?1,?2,?3) ON CONFLICT(request) DO NOTHING",
            params![request, new_id(),from]).map_err(error)?;
        let id: String = self
            .connection
            .query_row(
                "SELECT destination FROM recovery_copies WHERE request=?1",
                [&request],
                |r| r.get(0),
            )
            .map_err(error)?;
        let _lease = self
            .claim_local_lease(&id)?
            .ok_or("Another process is initializing this budget.")?;
        let published: bool = self
            .connection
            .query_row(
                "SELECT published FROM recovery_copies WHERE request=?1 AND destination=?2",
                params![request, id],
                |r| r.get(0),
            )
            .map_err(error)?;
        let folder = format!("v2/budgets/{id}");
        let path = folder_path(&self.data_dir, &folder)?;
        if published {
            check()?;
            let active: bool = self
                .connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM local_budgets WHERE id=?1 AND folder=?2
                 AND lifecycle='active' AND account_id IS ?3)",
                    params![id, folder, account],
                    |r| r.get(0),
                )
                .map_err(error)?;
            if active && path.join("budget.sqlite3").is_file() {
                return Ok(id);
            }
            return Err(changed());
        }
        // The source may have been purged in another process while the
        // reservation was being acquired. Don't materialize it in that case.
        if source.enrollment(&self.connection)? != account {
            return Err(changed());
        }
        // A dot in the staging folder prevents even older versions' lost-
        // catalog scans from mistaking an uncommitted file for a budget.
        let stage = path.with_file_name(format!(".recovery-{id}"));
        let renamed = path.try_exists().map_err(error)?;
        let dir = if renamed { &path } else { &stage };
        let file = dir.join("budget.sqlite3");
        if dir.is_symlink() || file.is_symlink() || (renamed && !file.is_file()) {
            return Err(changed());
        }
        {
            let mut store = Store::open_budget(&file, &id)?;
            store.initialize_recovery(&mut budget, &drafts)?;
        }
        // Move the closed SQLite directory, including any WAL sidecars.
        // Recovery after a failed catalog commit rechecks the renamed file.
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        if source.enrollment(&tx)? != account {
            return Err(changed());
        }
        check()?;
        insert_local(&tx, &id, &folder, account, account.is_none())?;
        tx.execute(
            "UPDATE local_budgets SET name=?2,currency=?3 WHERE id=?1",
            params![id, budget.name, budget.currency],
        )
        .map_err(error)?;
        if let Source::Withdrawn {
            account,
            id: source_id,
            sealed,
        } = source
        {
            if tx
                .execute(
                    "DELETE FROM withdrawn_work WHERE account_id=?1 AND id=?2 AND sealed=?3",
                    params![account, source_id, sealed],
                )
                .map_err(error)?
                != 1
            {
                return Err(changed());
            }
        }
        if tx.execute("UPDATE recovery_copies SET published=1 WHERE request=?1 AND destination=?2 AND published=0",
            params![request,id]).map_err(error)? != 1 { return Err(changed()); }
        bump(&tx)?;
        if !renamed {
            publish_file(&stage, &path)?;
        }
        tx.commit().map_err(error)?;
        crate::store::wake_sync(&path.join("budget.sqlite3"), true);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::sample;

    fn draft(id: &str) -> EditorCheckpoint {
        EditorCheckpoint {
            editor_id: id.into(),
            epoch: "source".into(),
            process_owner: crate::sync_storage::process_owner(),
            target: json!({}),
            baseline: json!({}),
            draft: json!({"memo":id}),
        }
    }

    fn source(catalog: &mut Budgets) -> Store {
        let id = catalog.create_owned(Some("owner")).unwrap();
        let mut store = Store::open_budget(&catalog.database(&id).unwrap(), &id).unwrap();
        let token = store.status().unwrap().token;
        store.save(&sample(), &token).unwrap();
        catalog.mark_available(&id).unwrap();
        store.checkpoint_editor(&draft("one")).unwrap();
        store.checkpoint_editor(&draft("two")).unwrap();
        store
    }

    #[test]
    fn a_failed_second_checkpoint_rolls_back_the_entire_first_revision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut copy = Store::open_budget(&path, "copy").unwrap();
        let fault = Connection::open(&path).unwrap();
        fault
            .execute_batch(
                "CREATE TRIGGER full BEFORE INSERT ON editor_checkpoints
            WHEN NEW.editor_id='two' BEGIN SELECT RAISE(ABORT, 'injected failure'); END;",
            )
            .unwrap();
        let drafts = [draft("one"), draft("two")];
        let error = copy
            .initialize_recovery(&mut sample(), &drafts)
            .unwrap_err();
        assert!(error.contains("injected failure"), "{error}");
        drop(copy);
        fault.execute_batch("DROP TRIGGER full").unwrap();
        drop(fault);
        let mut copy = Store::open_budget(&path, "copy").unwrap();
        assert_eq!(copy.status().unwrap().revision, 0);
        assert!(copy.editor_checkpoints().unwrap().is_empty());
        copy.initialize_recovery(&mut sample(), &drafts).unwrap();
        assert_eq!(copy.status().unwrap().revision, 1);
        assert_eq!(copy.editor_checkpoints().unwrap(), drafts);
        assert!(copy
            .initialize_recovery(&mut sample(), &drafts[..1])
            .is_err());
        assert_eq!(copy.editor_checkpoints().unwrap(), drafts);
    }

    #[test]
    fn publication_can_resume_after_rename_and_lost_reply_without_a_second_copy() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Budgets::load(dir.path()).unwrap();
        let mut original = source(&mut catalog);
        let mut lost = None;
        // Fail the catalog commit itself, after its file rename.
        catalog
            .connection
            .execute_batch(
                "CREATE TABLE barrier(id TEXT REFERENCES local_budgets(id)
            DEFERRABLE INITIALLY DEFERRED);
            CREATE TRIGGER abort_publish AFTER UPDATE OF published ON recovery_copies
            BEGIN INSERT INTO barrier VALUES('missing'); END;",
            )
            .unwrap();
        let err = catalog
            .recover_saved(&mut original, Some("owner"), || true)
            .unwrap_err();
        assert!(err.contains("FOREIGN KEY"), "{err}");
        catalog
            .connection
            .execute_batch("DROP TRIGGER abort_publish; DROP TABLE barrier;")
            .unwrap();
        let reserved: String = catalog
            .connection
            .query_row(
                "SELECT destination FROM recovery_copies WHERE published=0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(dir
            .path()
            .join("v2/budgets")
            .join(&reserved)
            .join("budget.sqlite3")
            .is_file());
        drop(catalog);
        for i in 0..2 {
            let mut catalog = Budgets::load(dir.path()).unwrap();
            assert_eq!(catalog.sync_entries().unwrap().len(), 1 + i);
            assert_eq!(catalog.try_list_all().unwrap().len(), 1 + i);
            assert!(catalog
                .recover_saved(&mut original, Some("owner"), || false)
                .is_err());
            let id = catalog
                .recover_saved(&mut original, Some("owner"), || true)
                .unwrap();
            assert_eq!(id, reserved);
            if let Some(previous) = lost.replace(id.clone()) {
                assert_eq!(id, previous);
            }
            assert_eq!(catalog.sync_entries().unwrap().len(), 2);
            assert_eq!(
                catalog
                    .sync_entry(&id)
                    .unwrap()
                    .unwrap()
                    .account_id
                    .as_deref(),
                Some("owner")
            );
            let copy = Store::open_budget(&catalog.database(&id).unwrap(), &id).unwrap();
            assert_eq!(copy.editor_checkpoints().unwrap().len(), 2);
            assert!(copy.live_editor_checkpoints().unwrap().is_empty());
        }
    }

    #[test]
    fn an_interrupted_sealed_copy_cannot_consume_another_source_or_skip_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Budgets::load(dir.path()).unwrap();
        catalog
            .keep_withdrawn("guest", "old", b"sealed", Some(&json!({"check":"old"})))
            .unwrap();
        let attempt = |c: &mut Budgets, allowed: &dyn Fn() -> bool| {
            c.recover_withdrawn(
                "guest",
                "old",
                b"sealed",
                sample(),
                vec![draft("one")],
                None,
                allowed,
            )
        };
        let n = std::cell::Cell::new(0);
        assert!(attempt(&mut catalog, &|| {
            n.set(n.get() + 1);
            n.get() == 1
        })
        .is_err());
        assert_eq!(n.get(), 2);
        drop(catalog);
        let mut catalog = Budgets::load(dir.path()).unwrap();
        assert!(catalog.sync_entries().unwrap().is_empty());
        assert!(catalog.withdrawn_unlock("guest", "old").unwrap().is_some());
        assert!(attempt(&mut catalog, &|| false).is_err());
        assert!(catalog
            .recover_withdrawn("guest", "old", b"other", sample(), vec![], None, || true)
            .is_err());
        let id = attempt(&mut catalog, &|| true).unwrap();
        assert!(catalog.device_only(&id).unwrap());
        assert_eq!(
            catalog.withdrawn_receipt("guest", "old").unwrap().as_ref(),
            Some(&id)
        );
        assert!(catalog.withdrawn_receipt("other", "old").unwrap().is_none());
        assert!(catalog.withdrawn_ids("guest").unwrap().is_empty());
        assert!(catalog.withdrawn_unlock("guest", "old").unwrap().is_none());
        assert!(attempt(&mut catalog, &|| true).is_err());
        assert_eq!(catalog.try_list_all().unwrap().len(), 1);
    }

    #[test]
    fn a_published_copy_upgrades_once_and_keeps_its_number_when_opened() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Budgets::load(dir.path()).unwrap();
        let mut original = source(&mut catalog);
        let id = catalog.recover_saved(&mut original, Some("other"), || true).unwrap();
        // Reproduce a pre-upgrade catalog with an unacknowledged result.
        catalog.connection.execute_batch("DROP TRIGGER remember_local_copy;
            DROP TRIGGER forget_local_copy; DROP TRIGGER stop_local_copy;
            DROP TABLE recovered_local_copies;").unwrap();
        drop(catalog);
        let mut catalog = Budgets::load(dir.path()).unwrap();
        let label = catalog.recovered_destinations().unwrap()[&id];
        catalog.set_current(&id).unwrap();
        let receipts: i64 = catalog.connection.query_row(
            "SELECT count(*) FROM recovery_copies WHERE destination=?1", [&id], |r| r.get(0)).unwrap();
        assert_eq!(receipts, 0);
        drop(catalog);
        let catalog = Budgets::load(dir.path()).unwrap();
        assert_eq!(catalog.recovered_destinations().unwrap()[&id], label);
        catalog.connection.execute("UPDATE local_budgets SET account_id='new' WHERE id=?1", [&id]).unwrap();
        assert!(!catalog.recovered_destinations().unwrap().contains_key(&id));
    }

    #[test]
    fn the_recovery_journal_cannot_overwrite_an_existing_draft_and_retry_tracks_edits() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Budgets::load(dir.path()).unwrap();
        let mut original = source(&mut catalog);
        original.checkpoint_editor(&draft("recovery-file")).unwrap();
        let path = catalog
            .database(original.id())
            .unwrap()
            .with_file_name("recovery.json");
        std::fs::write(&path, br#"{"budget":{"memo":"journal"}}"#).unwrap();
        let id = catalog
            .recover_saved(&mut original, Some("other"), || true)
            .unwrap();
        assert!(catalog.device_only(&id).unwrap());
        let copy = Store::open_budget(&catalog.database(&id).unwrap(), &id).unwrap();
        let drafts = copy.editor_checkpoints().unwrap();
        assert_eq!(drafts.len(), 4);
        assert!(drafts
            .iter()
            .any(|d| d.draft["budget"]["memo"] == "journal"));
        assert!(drafts.iter().any(|d| d.draft["memo"] == "recovery-file"));
        assert!(path.exists());
        assert_eq!(
            catalog
                .recover_saved(&mut original, Some("other"), || true)
                .unwrap(),
            id
        );
        original.checkpoint_editor(&draft("later")).unwrap();
        assert_ne!(
            catalog
                .recover_saved(&mut original, Some("other"), || true)
                .unwrap(),
            id
        );
    }
    #[test]
    fn deleting_the_source_reclaims_only_its_unpublished_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Budgets::load(dir.path()).unwrap();
        let mut original = source(&mut catalog);
        let id = original.id().to_owned();
        catalog
            .quarantine_binding(&id, &json!({"reason":"key_changed"}))
            .unwrap();
        let published = catalog.recover_saved(&mut original, None, || true).unwrap();
        original.checkpoint_editor(&draft("stale")).unwrap();
        let checks = std::cell::Cell::new(0);
        assert!(catalog
            .recover_saved(&mut original, None, || {
                checks.set(checks.get() + 1);
                checks.get() == 1
            })
            .is_err());
        let pending: String = catalog
            .connection
            .query_row(
                "SELECT destination FROM recovery_copies WHERE published=0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let path = dir.path().join(format!("v2/budgets/.recovery-{pending}"));
        assert!(path.exists());
        drop(original);
        let lease = catalog.claim_local_lease(&pending).unwrap().unwrap();
        assert!(catalog.purge_local(&id).is_err());
        drop(lease);
        catalog.purge_local(&id).unwrap();
        assert!(!path.exists());
        assert!(catalog.database(&published).unwrap().is_file());
    }
    #[test]
    fn trashing_an_unopened_copy_does_not_prevent_a_new_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Budgets::load(dir.path()).unwrap();
        let mut original = source(&mut catalog);
        let id = catalog.recover_saved(&mut original, None, || true).unwrap();
        catalog.remove(&id).unwrap();
        let next = catalog.recover_saved(&mut original, None, || true).unwrap();
        assert_ne!(id, next);
        assert_eq!(catalog.lifecycle(&id).unwrap().as_deref(), Some("trashed"));
        assert_eq!(
            catalog.recover_saved(&mut original, None, || true).unwrap(),
            next
        );
    }
}
