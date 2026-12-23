//! Disposable local Worker integration. Only a newly downloaded QA file
//! can select this journal. The ordinary publisher remains the oracle.
use super::*;
pub(super) use trial::active;
use urbudget_core::{
    sync_storage::{
        history_qa::{self as trial, Authority, Permission, Posting},
        Publication,
    },
    test_support::MemoComparison,
};

const CHANGED: &str = "History trial lost its verified publication authority.";

// The identifiers come from the same head whose grant, owner succession,
// member key and resource envelope the normal sharing code authenticates.
// A restored manifest is never an input to this decision.
fn authority(
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    head: &Head,
    parent: &str,
) -> Result<Option<Authority>> {
    if bootstrap["accountId"] != account
        || head.state != "active"
        || bootstrap["keyGeneration"] != head.key_generation
    {
        return Err(CHANGED.into());
    }
    let Some(a) = &head.access else {
        return Ok(None);
    };
    if a.rotating != 0
        || bootstrap["sharedWritesPaused"] == true
        || !matches!(a.role.as_str(), "owner" | "editor")
    {
        return Err(CHANGED.into());
    }
    sharing::content(key, bootstrap, head)?;
    let verified = Permission {
        uid: head.budget_uid.clone().ok_or(CHANGED)?,
        grant: a.grant.clone(),
        role: a.role.clone(),
        write_revision: a.write_revision,
        epoch: a.epoch,
        roster: a.roster,
        personal: a.personal,
        member_key_id: a.key_id.clone(),
        owner_key_id: a.owner_key.clone(),
    };
    Ok(Some(Authority {
        identity: identity(account, bootstrap, head)?,
        version: parent.to_owned(),
        rotating: false,
        paused: false,
        observed: verified.clone(),
        verified: Some(verified),
    }))
}

pub(super) struct Trial {
    auth: Option<Authority>,
    posting: Option<(Posting, &'static str, MemoComparison)>,
}
impl Trial {
    pub(super) fn plan(
        store: &mut Store,
        account: &str,
        bootstrap: &Value,
        key: &crypto::Key,
        head: Option<&Head>,
        route: Option<&RemoteIdentity>,
        cut: i64,
        full: &Publication<'_>,
        delta: bool,
    ) -> Result<Option<Self>> {
        if !active(store)? {
            return Ok(None);
        }
        let head = head.ok_or(CHANGED)?;
        let auth = authority(account, bootstrap, key, head, &head.version)?;
        let mut trial = Self {
            auth,
            posting: None,
        };
        // No warm proof, changed head, checkpoint or unsupported operation
        // keeps the complete candidate and the original publication plan.
        if let Some(desired) = route.filter(|_| delta && full.page().is_some()) {
            if let Some(draft) = store.plan_for(trial.auth.as_ref())? {
                let hint = upload_hint(store, desired, head)?.ok_or(CHANGED)?;
                let access = head.access.as_ref().map(|a| {
                    (
                        a.grant.as_str(),
                        a.write_revision,
                        a.role.as_str(),
                        a.personal,
                    )
                });
                let (kind, check) = store
                    .compare_posting(&hint, cut, full, delta, access)?
                    .ok_or("Missing complete posting comparison.")?;
                if draft.action() != &check.action
                    || draft.page() != &check.page
                    || Some(draft.page()) != full.page()
                {
                    return Err(
                        "Incremental page or original action differs from complete publication."
                            .into(),
                    );
                }
                trial.posting = Some((draft, kind, check));
            }
        }
        Ok(Some(trial))
    }

    pub(super) fn page(&self) -> Option<&Value> {
        self.posting.as_ref().map(|(draft, ..)| draft.page())
    }
    pub(super) fn compare(
        &self,
        proves: &crypto::Key,
        seals: &crypto::Key,
        context: &Value,
        bytes: &[u8],
        proofs: Option<&Value>,
    ) -> Result<()> {
        if let Some((_, _, check)) = &self.posting {
            let [proof] = proofs
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .ok_or(CHANGED)?
            else {
                return Err(CHANGED.into());
            };
            memo_comparison::verify_for(proves, seals, context, bytes, proof, check, true)?;
        }
        Ok(())
    }
    pub(super) fn freeze(
        self,
        store: &mut Store,
        intent: UploadIntent<Publication<'_>>,
        token: &str,
    ) -> Result<UploadIntent<()>> {
        if intent.manifest["payload"]["context"]["writer"] == "effects-1" {
            if let Some((draft, kind, _)) = self.posting {
                let frozen =
                    trial::freeze_posting(store, intent, draft, token, self.auth.as_ref())?;
                eprintln!("history prepared incremental {kind}");
                return Ok(frozen);
            }
        }
        let frozen = trial::freeze_complete(store, intent, token, self.auth.as_ref())?;
        eprintln!("history prepared full");
        Ok(frozen.into_request())
    }
}

pub(super) fn reserve(
    db: &Database,
    library: &Library,
    local: &str,
    account: &str,
    bootstrap: &Value,
    key: Option<&crypto::Key>,
    head: Option<&Head>,
    request: &UploadIntent<()>,
) -> Result<bool> {
    library_api::with_catalog_store(db, library, local, |store, catalog| {
        if !active(store)? {
            return Ok(false);
        }
        let head = head.ok_or(CHANGED)?;
        if request.identity != identity(account, bootstrap, head)?
            || catalog.lifecycle(local)?.as_deref() != Some("active")
        {
            return Err(CHANGED.into());
        }
        if request.expected_version != head.version {
            // The peer advanced after freeze but before sequence allocation.
            // Reserve the exact durable operation against its verified local
            // parent so it can be cancelled. Never use an earlier permission.
            // before_send independently checks the live head for every slot.
            let base = store.sync_binding()?.ok_or(CHANGED)?;
            if catalog.pending_delivery(account)?.is_some()
                || store.pending_request()?.as_ref() != Some(request)
                || base.identity != request.identity
                || base.remote_version != request.expected_version
                || urbudget_core::sync_storage::decimal(&head.version)?
                    <= urbudget_core::sync_storage::decimal(&base.remote_version)?
            {
                return Err(CHANGED.into());
            }
        }
        let auth = authority(
            account,
            bootstrap,
            key.ok_or(CHANGED)?,
            head,
            &request.expected_version,
        )?;
        let witness = store.witness_for(request, auth.as_ref())?;
        catalog.reserve_history(local, request, witness)?;
        trial::interrupt("reserved");
        Ok(true)
    })
}

// Recover a lost response by reading the installation. Only genuine sends
// need a fresh key, head and grant. Never hold a SQLite lock over HTTP.
pub(super) async fn before_send(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    slot: &budgets::DeliverySlot,
) -> Result<Option<Value>> {
    let Some(local) = slot.local_budget_id.as_deref() else {
        return Ok(None);
    };
    let request = library_api::with_store(db, library, local, |s| {
        if !active(s)? {
            return Ok(None);
        }
        Ok(Some(s.pending_request()?.ok_or(CHANGED)?))
    })?;
    let Some(request) = request else {
        return Ok(None);
    };
    if let Some(terminal) = installation_receipt(transport, slot).await? {
        return Ok(Some(terminal));
    }
    let account = &slot.account_id;
    let mut bootstrap = transport.json(Method::GET, "/bootstrap", None).await?;
    let key = held_key(transport.auth.cloud, account, &bootstrap).ok_or(CHANGED)?;
    let cloud = transport.auth.cloud;
    if cloud.selected_account().as_deref() != Some(account) || bootstrap["accountId"] != *account {
        return Err(CHANGED.into());
    }
    let fresh: Value = transport
        .response(
            transport
                .scoped(Method::POST, "/budgets/status", &bootstrap)?
                .json(&json!({"ids":[request.identity.budget_id]})),
        )
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let head: Head =
        serde_json::from_value(fresh["budgets"][0]["head"].clone()).map_err(|_| CHANGED)?;
    if request.identity != identity(account, &bootstrap, &head)? {
        return Err(CHANGED.into());
    }
    if head.version != request.expected_version {
        // A peer won while this operation was staged. Resolve this exact
        // sequence without resending stale bytes. A racing acceptance still
        // settles normally. Cancellation leaves the queue for a fresh merge.
        let terminal = transport
            .json(
                Method::POST,
                &format!("/mutations/{}/cancel", slot.sequence),
                Some(json!({"digest":slot.digest,"manifest":slot.manifest})),
            )
            .await?;
        if terminal["state"] != "terminal" {
            return Err(CHANGED.into());
        }
        return Ok(Some(terminal));
    }
    let state = library.lock().account_state(account)?;
    if ContentAccess::for_account(&state, &bootstrap, true).for_budget(Some(&head))
        != ContentAccess::Publish
    {
        return Err(CHANGED.into());
    }
    if head.access.is_some() {
        sharing::ensure(transport, library, &mut bootstrap, &key).await?;
    }
    if !reserve(
        db,
        library,
        local,
        account,
        &bootstrap,
        Some(&key),
        Some(&head),
        &request,
    )? {
        return Err(CHANGED.into());
    }
    Ok(None)
}
