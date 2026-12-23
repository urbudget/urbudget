//! Format-six writer for disposable tests. No network or library locks
//! are held while planning, writing or confirming a budget.
use super::*;
use crate::ordered_edits::{self as edits, effects};
use crate::store::memo::Window;
use confirmed::{writer, Source};
use rusqlite::{Transaction, TransactionBehavior::Immediate};

use visibility::trial::{self as visibility_check, Authority};

fn eligible(tx: &Connection, revision: i64, cut: i64, shared: bool) -> Result<()> {
    require(writer::authorized(tx)? && confirmed::active(tx)? && confirmed::gap(tx)?.is_none())?;
    let ready: bool = tx
        .query_row(
            "SELECT dirty AND NOT retired AND NOT blocked
         AND EXISTS(SELECT 1 FROM resource_access)=?3
         AND EXISTS(SELECT 1 FROM own_record)=?3
         AND NOT EXISTS(SELECT 1 FROM editor_checkpoints)
         AND NOT EXISTS(SELECT 1 FROM sync_upload_v2)
         AND NOT EXISTS(SELECT 1 FROM sync_execution)
         AND (SELECT revision FROM metadata WHERE id=1)=?1
         AND CASE WHEN EXISTS(SELECT 1 FROM sync_authored LIMIT 1 OFFSET 512)
           THEN (SELECT revision FROM sync_authored ORDER BY revision LIMIT 1 OFFSET 511)
           ELSE ?1 END=?2
         FROM sync_local_state WHERE id=1",
            params![revision, cut, shared],
            |r| r.get(0),
        )
        .map_err(err)?;
    require(ready)
}

fn next(version: &str) -> Result<String> {
    Ok(decimal(version)?.checked_add(1).ok_or(BROKEN)?.to_string())
}

fn persist(
    tx: &Transaction<'_>,
    request: UploadIntent<()>,
    journal: &History,
) -> Result<UploadIntent<()>> {
    journal.validate(tx, &request)?;
    let body = serde_json::to_vec(&journal).map_err(err)?;
    let marker = format!("{FORMAT}{}", tag_for(FORMAT, &request, &body)?);
    let stored = request.replace(marker).0;
    persist_pair(tx, &stored, &body)?;
    interrupt("prepared-pair");
    Ok(stored.into_request())
}

// An opaque result. The caller sees only the ordered action to prove and
// the effects to seal. The caller cannot replace the local outcome.
pub struct Posting {
    proof: Proof,
    journal: History,
    action: Value,
    page: Value,
    revision: i64,
}

impl Posting {
    // Audit the exact local journal, including its serialized form. The
    // encrypted page cannot prove what happens to hidden fields or Undo.
    #[cfg(feature = "history-qa")]
    pub(crate) fn compare_local(&self, reference: Publication<'_>) -> Result<()> {
        require(reference.page() == Some(&self.page))?;
        let (expected, evidence) = reference.into_parts();
        let parent = evidence.parent().ok_or(BROKEN)?;
        let bytes = serde_json::to_vec(&self.journal).map_err(err)?;
        let decoded: History = serde_json::from_slice(&bytes).map_err(err)?;
        let (actual, execution) = decoded.restore(parent.clone())?;
        require(actual == expected && evidence.matches_execution(&execution)?)
    }

    pub fn action(&self) -> &Value {
        &self.action
    }
    pub fn page(&self) -> &Value {
        &self.page
    }
}

impl Store {
    #[cfg(test)]
    pub(crate) fn plan_posting(&mut self) -> Result<Option<Posting>> {
        self.plan_for(None)
    }
    pub fn plan_for(&mut self, authority: Option<&Authority>) -> Result<Option<Posting>> {
        self.check_sync_writable()?;
        if self.read_recovery()?.is_some() || !self.editor_checkpoints()?.is_empty() {
            return Ok(None);
        }
        let Some(w) = &self.memo else { return Ok(None) };
        let Some((before, saved)) = &w.original else {
            return Ok(None);
        };
        let tx = self.connection.unchecked_transaction().map_err(err)?;
        let p = w.proof();
        if !p.current(&tx)?
            || p.head.steps == confirmed::MAX_STEPS
            || p.head.pages == confirmed::MAX_STEPS
        {
            return Ok(None);
        }
        let revision = p.head.revision.checked_add(1).ok_or(BROKEN)?;
        if authority.is_some() != w.shared.is_some() {
            return Ok(None);
        }
        let scope = visibility_check::bind(&tx, &p.head, authority, w.shared.as_ref())?;
        eligible(&tx, revision, revision, scope.is_some())?;
        let queue = edits::through(&tx, revision)?;
        let [action] = queue.as_slice() else {
            return Ok(None);
        };
        let Some((execution, writers, page)) = effects::posting::resolve(
            before,
            saved,
            w.usage,
            &w.writers,
            action,
            w.shared.as_ref().map(|s| &s.view),
        )?
        else {
            return Ok(None);
        };
        let plan = writer::prepare(
            &tx,
            p,
            Source::Local,
            &next(&p.head.version)?,
            revision,
            saved,
            &writers,
        )?;
        if !plan.fits() {
            return Ok(None);
        }
        let journal = History {
            format: 2,
            parent: p.head.clone(),
            prefix: prefix(&tx, revision)?,
            scope,
            change: Change::Register {
                patch: saved.clone(),
                writers,
            },
            execution,
        };
        Ok(Some(Posting {
            proof: p.clone(),
            journal,
            revision,
            action: serde_json::to_value(action).map_err(err)?,
            page,
        }))
    }

    #[cfg(test)]
    pub(crate) fn freeze_posting(
        &mut self,
        upload: UploadIntent<Posting>,
        token: &str,
    ) -> Result<UploadIntent<()>> {
        self.freeze_for(upload, token, None)
    }
    pub fn freeze_for(
        &mut self,
        upload: UploadIntent<Posting>,
        token: &str,
        authority: Option<&Authority>,
    ) -> Result<UploadIntent<()>> {
        self.check_sync_writable()?;
        require(self.status()?.token == token && self.read_recovery()?.is_none())?;
        let (request, draft) = upload.replace(());
        let tx = self
            .connection
            .transaction_with_behavior(Immediate)
            .map_err(err)?;
        if let Some(saved) = super::super::request(&tx, None)? {
            require(saved == request)?;
            visibility_check::recheck(&tx, &draft.journal, authority, false)?;
            // An identical retry must also match the exact execution bytes.
            // No missing half can be repaired by this path.
            return persist(&tx, request, &draft.journal);
        }
        let w = self.memo.as_mut().ok_or(BROKEN)?;
        require(
            w.proof() == &draft.proof
                && draft.proof.current(&tx)?
                && draft.revision == request.local_revision,
        )?;
        visibility_check::recheck(&tx, &draft.journal, authority, true)?;
        eligible(&tx, draft.revision, draft.revision, authority.is_some())?;
        let request = persist(&tx, request, &draft.journal)?;
        let proof = Proof::capture(&tx, draft.proof.head)?;
        tx.commit().map_err(err)?;
        w.install(proof);
        interrupt("prepared");
        Ok(request)
    }
}

// Checkpoints, unsupported edits, partial queues and exhausted history
// budgets keep the full interpreter and the original execution evidence.
pub(crate) fn freeze_full(
    s: &mut Store,
    upload: UploadIntent<Publication<'_>>,
    token: &str,
) -> Result<UploadIntent> {
    freeze_complete(s, upload, token, None)
}

pub fn freeze_complete(
    s: &mut Store,
    upload: UploadIntent<Publication<'_>>,
    token: &str,
    authority: Option<&Authority>,
) -> Result<UploadIntent> {
    s.check_sync_writable()?;
    require(upload.candidate.is_private() == authority.is_none() && s.read_recovery()?.is_none())?;
    let (request, publication) = upload.replace(());
    let (saved, status) = s.publication_view()?;
    let cut = request.local_revision;
    require(
        status.token == token && (cut < status.revision || saved.as_ref() == publication.budget()),
    )?;
    let id = s.id().to_owned();
    let tx = s
        .connection
        .transaction_with_behavior(Immediate)
        .map_err(err)?;
    let existing = super::super::request(&tx, None)?;
    if existing.is_none() {
        eligible(&tx, status.revision, cut, authority.is_some())?;
    }
    let (parent, p) = confirmed::read(&tx)?;
    require(
        format!(
            "{}:{}:{}",
            id,
            status.revision,
            tx.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0))
                .map_err(err)?
        ) == token,
    )?;
    let scope = visibility_check::full(&tx, &p.head, authority, &parent.base, &publication)?;
    let (candidate, evidence) = publication.into_parts();
    let intent = request.replace(candidate).0;
    let execution =
        edits::verify_frozen(&tx, &parent, &intent, cut < status.revision, Some(evidence))?
            .ok_or(BROKEN)?;
    let (request, candidate) = intent.replace(());
    let journal = History {
        format: 2,
        parent: p.head,
        prefix: prefix(&tx, cut)?,
        scope,
        change: Change::Checkpoint(candidate),
        execution,
    };
    if let Some(ref saved) = existing {
        require(saved == &request)?;
    }
    let saved = persist(&tx, request, &journal)?;
    let expanded = saved
        .replace(match journal.change {
            Change::Checkpoint(b) => b,
            _ => unreachable!(),
        })
        .0;
    tx.commit().map_err(err)?;
    s.memo = None;
    interrupt("prepared");
    Ok(expanded)
}

thread_local! { pub(crate) static HOOK: std::cell::Cell<fn(&str)>=std::cell::Cell::new(|_|{}); }
pub(crate) fn interrupt(phase: &str) {
    #[cfg(feature = "history-qa")]
    crate::sync_storage::history_qa::interrupt(phase);
    HOOK.with(|h| (h.get())(phase))
}

// The service has authenticated the reply. Cross-check its envelope and
// the frozen proof order before touching either journal half.
fn outcome(request: &UploadIntent<()>, version: Option<&str>, receipt: &Value) -> Result<()> {
    require(
        receipt["operationId"] == request.operation_id
            && receipt["digest"] == request.digest
            && receipt["accountId"] == request.identity.account_id
            && receipt["kind"] == request.manifest["kind"],
    )?;
    match (receipt["outcome"].as_str(), version) {
        (Some("accepted"), Some(v)) => {
            let reported = receipt
                .get("acceptedVersion")
                .or_else(|| receipt.pointer("/budget/version"));
            require(
                reported.is_some_and(|n| n == v)
                    && receipt.pointer("/budget/version").is_none_or(|n| n == v),
            )?;
            Store::verify_edit_receipts(&request.manifest, receipt)
        }
        // The Worker emits JSON null for non-acceptances. A private
        // rejection may also include the *current* remote head.
        (Some("rejected" | "cancelled" | "expired"), None) => {
            require(receipt["acceptedVersion"].is_null())
        }
        _ => Err(BROKEN.into()),
    }
}

pub(in crate::sync_storage) fn confirm(
    tx: Transaction<'_>,
    window: &mut Option<Box<Window>>,
    slot: &crate::budgets::DeliverySlot,
    intent: Stored,
    state: &str,
    previous: Option<&str>,
    version: Option<&str>,
    receipt: &Value,
) -> Result<()> {
    let transition = intent.resolution(state, previous, version, receipt)?;
    let (request, stored) = intent.replace(());
    let Candidate::History(expected) = stored else {
        return Err(BROKEN.into());
    };
    require(confirmed::active(&tx)?)?;
    check_pair(&tx)?;
    require(
        slot.operation_id == request.operation_id
            && slot.digest == request.digest
            && request.manifest["installationId"] == slot.installation_id
            && slot.account_id == request.identity.account_id
            && slot.payload == request.payload
            && slot.manifest == request.manifest
            && slot.metadata == request.metadata
            && receipt["sequence"] == slot.sequence
            && (slot.receipt.as_ref() == Some(receipt)
                || (slot.receipt.is_none()
                    && receipt["outcome"] == "cancelled"
                    && receipt["code"] == "installation_replaced")),
    )?;
    outcome(&request, version, receipt)?;
    if matches!(transition, Resolution::Repeat) {
        return Ok(());
    }
    let warm = match window.as_ref() {
        Some(w)
            if w.original.is_some()
                && w.proof().current(&tx)?
                && matches!(transition, Resolution::Advance(_)) =>
        {
            Some(&w.proof().head)
        }
        _ => None,
    };
    let (journal, checked) = History::load(&tx, &request, &expected, warm)?;
    let head = journal.parent.clone();
    let op = &request.operation_id;
    let cut = request.local_revision;
    let mut finish = None;
    let mut refresh = None;
    if let Some(version) = version {
        let queue = edits::through(&tx, cut)?;
        require(queue.len() == request.manifest["editIds"].as_array().ok_or(BROKEN)?.len())?;
        let gap = matches!(transition, Resolution::FetchThrough(_));
        if !gap && !journal.execution.needs_before() {
            if let Change::Register { patch, writers } = &journal.change {
                edits::record_outcomes(
                    &tx,
                    &queue,
                    &journal.execution,
                    cut,
                    &head.version,
                    version,
                    None,
                )?;
                finish = Some(Settlement::Append(patch.clone(), writers.clone()));
            }
        }
        if finish.is_none() {
            let (mut parent, _) = checked.ok_or(BROKEN)?;
            let (candidate, execution) = journal.restore(parent.clone())?;
            edits::record_outcomes(
                &tx,
                &queue,
                &execution,
                cut,
                &head.version,
                version,
                Some((&candidate, &parent)),
            )?;
            if gap {
                parent.writers.gap = Some(execution.writers);
            } else {
                parent.base = candidate;
                parent.writers.confirmed = execution.writers;
                parent.acknowledged_local_revision = cut;
                parent.remote_version = version.into();
            }
            finish = Some(Settlement::Replace(parent));
        }
        interrupt("outcomes");
        edits::retire(&tx, cut)?;
        interrupt("retired");
    }
    // Release exactly this pin, only inside the same atomic transaction.
    require(
        tx.execute(
            "DELETE FROM sync_execution WHERE operation_id=?1 AND digest=?2",
            params![op, request.digest],
        )
        .map_err(err)?
            == 1,
    )?;
    require(tx.execute("UPDATE sync_upload_v2 SET state='terminal',receipt=?2 WHERE operation_id=?1 AND state='prepared' AND receipt IS NULL",
        params![op,serde_json::to_string(receipt).map_err(err)?]).map_err(err)?==1)?;
    interrupt("terminal");
    if let (Some(settlement), Some(version)) = (finish, version) {
        require(confirmed::head(&tx)? == head)?;
        let p = Proof::capture(&tx, head)?;
        let gap = matches!(transition, Resolution::FetchThrough(_));
        let proof = match settlement {
            Settlement::Append(patch, changes) => {
                let plan = writer::prepare_for(
                    &tx,
                    &p,
                    Source::Local,
                    version,
                    cut,
                    &patch,
                    &changes,
                    Some(op),
                )?;
                if warm.is_some() {
                    refresh = Some(changes);
                }
                plan.commit(&tx, &interrupt)?
            }
            Settlement::Replace(b) => writer::replace_from(
                &tx,
                &p,
                Source::Local,
                &b,
                gap.then_some(version),
                Some(op),
                &interrupt,
            )?,
        };
        require(
            tx.execute(
                "UPDATE sync_local_state SET dirty=?1 OR EXISTS(SELECT 1 FROM sync_authored)
              OR (SELECT revision FROM metadata WHERE id=1)<>?2 WHERE id=1",
                params![gap, cut],
            )
            .map_err(err)?
                == 1,
        )?;
        interrupt("dirty");
        let proof = Proof::capture(&tx, proof.head)?;
        tx.commit().map_err(err)?;
        if let (Some(w), Some(changes)) = (window.as_mut(), refresh) {
            changes.apply(&mut w.writers);
            w.original = None;
            w.install(proof);
        } else {
            *window = None;
        }
    } else {
        tx.commit().map_err(err)?;
        *window = None;
    }
    interrupt("acknowledged");
    Ok(())
}

enum Settlement {
    Append(Patch, WriterChanges),
    Replace(Binding),
}

// Hand off an idle read-only connection, never a store lock. The two
// data_version values belong to their own connections and are never
// compared to each other. A restart loses the witness and takes full replay.
pub struct Witness {
    observed: Option<(Connection, (u64, u64), Proof)>,
    authority: Option<Authority>,
    operation: String,
    digest: String,
}
impl Witness {
    pub(crate) fn verify(
        self,
        path: &std::path::Path,
        op: &str,
        digest: &str,
    ) -> Result<UploadIntent<()>> {
        require(op == self.operation && digest == self.digest)?;
        let (observer, proof) = match self.observed {
            Some((db, file, p)) => {
                require(crate::store::memo::file_identity(path) == Some(file))?;
                (db, Some(p))
            }
            None => (
                Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .map_err(err)?,
                None,
            ),
        };
        let tx = observer.unchecked_transaction().map_err(err)?;
        let warm = match &proof {
            Some(p) if p.current(&tx)? => Some(&p.head),
            _ => None,
        };
        prepared(&tx, Some(op), |saved| {
            let (request, candidate) = saved.replace(());
            let Candidate::History(tag) = candidate else {
                return Err(BROKEN.into());
            };
            let (journal, _) = History::load(&tx, &request, &tag, warm)?;
            visibility_check::recheck(&tx, &journal, self.authority.as_ref(), warm.is_some())?;
            Ok(request)
        })?
        .ok_or_else(|| BROKEN.into())
    }
}

impl Store {
    #[cfg(test)]
    pub(crate) fn witness(&self, request: &UploadIntent<()>) -> Result<Option<Witness>> {
        self.witness_for(request, None)
    }
    pub fn witness_for(
        &self,
        request: &UploadIntent<()>,
        authority: Option<&Authority>,
    ) -> Result<Option<Witness>> {
        require(request.manifest.get("resource").is_some() == authority.is_some())?;
        let observed = self.observer()?;
        if observed.is_none() && authority.is_none() {
            return Ok(None);
        }
        Ok(Some(Witness {
            observed,
            authority: authority.cloned(),
            operation: request.operation_id.clone(),
            digest: request.digest.clone(),
        }))
    }
    fn observer(&self) -> Result<Option<(Connection, (u64, u64), Proof)>> {
        let (Some(w), Some(file)) = (&self.memo, self.file_identity) else {
            return Ok(None);
        };
        let path = std::path::Path::new(self.connection.path().ok_or(BROKEN)?);
        require(crate::store::memo::file_identity(path) == Some(file))?;
        if !confirmed::snapshot(&self.connection, |c| w.proof().current(c))? {
            return Ok(None);
        }
        let observer =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(err)?;
        let proof = confirmed::snapshot(&observer, |c| {
            let h = confirmed::head(c)?;
            require(h == w.proof().head)?;
            Proof::capture(c, h)
        })?;
        if !confirmed::snapshot(&self.connection, |c| w.proof().current(c))? {
            return Ok(None);
        }
        require(crate::store::memo::file_identity(path) == Some(file))?;
        Ok(Some((observer, file, proof)))
    }

    pub fn settle_history(
        &mut self,
        library: &crate::budgets::Budgets,
        account: &str,
        version: Option<&str>,
        receipt: &Value,
    ) -> Result<()> {
        let slot = library.pending_delivery(account)?.ok_or(BROKEN)?;
        require(slot.local_budget_id.as_deref() == Some(self.id()))?;
        self.apply_receipt(
            &slot.operation_id,
            &slot.digest,
            version,
            receipt,
            Some(&slot),
        )
    }

    // A crash after the account transaction can leave a terminal row.
    // Check completion before taking the financial write lock.
    pub fn cleanup_history(
        &mut self,
        library: &crate::budgets::Budgets,
        op: &str,
    ) -> Result<()> {
        let row:Option<(String,String)>=self.connection.query_row(
            "SELECT receipt,json_extract(data,'$.manifest.installationId') FROM sync_upload_v2 WHERE operation_id=?1 AND state='terminal'",
            [op], |r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
        let Some((raw, installation)) = row else {
            return Ok(());
        };
        let receipt: Value = serde_json::from_str(&raw).map_err(err)?;
        let account = receipt["accountId"].as_str().ok_or(BROKEN)?;
        require(
            receipt["operationId"] == op
                && (library.delivery_done(
                    account,
                    receipt["sequence"].as_str().ok_or(BROKEN)?,
                    receipt["digest"].as_str().ok_or(BROKEN)?,
                )? || (receipt["code"] == "installation_replaced"
                    && receipt["outcome"] == "cancelled"
                    && library.account_state(account)?["installationId"]
                        .as_str()
                        .is_some_and(|id| id != installation))),
        )?;
        let tx = self
            .connection
            .transaction_with_behavior(Immediate)
            .map_err(err)?;
        let current = match &self.memo {
            Some(w) => w.proof().current(&tx)?,
            None => false,
        };
        require(tx.execute("DELETE FROM sync_upload_v2 WHERE operation_id=?1 AND state='terminal' AND receipt=?2",
            params![op,raw]).map_err(err)?==1)?;
        interrupt("cleanup");
        let proof = if current {
            Some(Proof::capture(&tx, confirmed::head(&tx)?)?)
        } else {
            None
        };
        tx.commit().map_err(err)?;
        if let (Some(w), Some(p)) = (&mut self.memo, proof) {
            w.install(p);
        } else {
            self.memo = None;
        }
        interrupt("cleaned");
        Ok(())
    }
}
