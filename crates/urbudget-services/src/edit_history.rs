//! The budget's own Undo and Redo: one history per open budget, the same on every host. The
//! phones reach it through `runtime.rs`, the desktop through its Tauri commands (`edits.rs`).
//!
//! An edit records its inverse change. Undo and Redo commit the latest one and move what undoes
//! it to the other side. A history holds at its budget's revision (`token`) only: a save it didn't
//! record (a sync, another writer, an import) leaves an empty one.
//!
//! Replies are JSON, as the apps read them: `{token, savedAt, databasePath, isNew, undoAvailable,
//! redoAvailable}`, with `patch` and `summary` for an edit, an Undo and a Redo, and `budget` for a
//! budget opened or restored (`opened`).
//! An assistant card whose change moves comes back to the caller to tell its conversation.
use crate::{assistant, domain, edit_review::Approval, patch::Patch, store::{RequestReceipt, Snapshot, Status, Store}, t, Database};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{LockResult, Mutex, MutexGuard};

/// An assistant card (conversation, proposal) and where it stands after the budget's own Undo or
/// Redo. The caller tells its conversation: the history doesn't know the assistant.
pub type Card = ((String, String), assistant::proposals::Status);

type Proposal = (String, String);

#[derive(Default)]
pub struct History { pub token: String, pub undo: Vec<HistoryEntry>, pub redo: Vec<HistoryEntry> }

/// Revision is the immutable local journal key. Tokens protect the current
/// view. They change as the stack moves, so they cannot identify its rows.
#[derive(Clone)]
pub struct HistoryEntry {
    revision: i64,
    inverse: Patch,
    // Move the card with its own inverse, including across intervening edits.
    pub(crate) proposal: Option<Proposal>,
}

impl History {
    pub(crate) fn latest_proposal(&self) -> Option<&Proposal> {
        self.undo.last()?.proposal.as_ref()
    }
}

/// The histories of the budgets this process has open, by budget ID.
#[derive(Default)]
pub struct Histories(Mutex<HashMap<String, History>>);

impl Histories {
    /// The histories themselves, for the runtime's assistant cards. Lock the store first.
    pub fn lock(&self) -> LockResult<MutexGuard<'_, HashMap<String, History>>> { self.0.lock() }

    fn guard(&self) -> MutexGuard<'_, HashMap<String, History>> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Budget `id`'s history at `token`: a new one if it was kept for another revision.
    fn at<'a>(histories: &'a mut HashMap<String, History>, id: &str, token: &str) -> &'a mut History {
        let history = histories.entry(id.to_owned()).or_default();
        if history.token != token { *history = History { token: token.to_owned(), ..History::default() }; }
        history
    }

    fn protect(&self, store:&Store, expected:&str) -> Result<(),String> {
        let revisions = self.guard().get(store.id()).filter(|h| h.token==expected)
            .map(|h| h.undo.iter().chain(&h.redo).map(|e| e.revision).collect::<Vec<_>>());
        if let Some(ids)=revisions { store.protect_history(&ids)?; }
        Ok(())
    }

    /// What budget `id` can undo and redo at `token`.
    pub fn available(&self, id: &str, token: &str) -> (bool, bool) {
        let mut histories = self.guard();
        let history = Self::at(&mut histories, id, token);
        (!history.undo.is_empty(), !history.redo.is_empty())
    }

    /// The open budget's revision and what it can undo and redo, as an edit's reply has them.
    pub fn status(&self, db: &Database) -> Result<Value, String> {
        if !db.is_open() { return Ok(crate::library_api::empty_snapshot()); }
        let store = db.store()?;
        let status = store.status()?;
        let (undo, redo) = self.available(store.id(), &status.token);
        Ok(ack(&status, undo, redo))
    }

    /// The open budget as an app opens it (`load_budget`, a restore): `opened`, with the budget
    /// whole, heavy extras and all, or `light` for a client that keeps the light copy. Empty when
    /// no budget is open.
    pub fn snapshot(&self, db: &Database, light: bool) -> Result<Value, String> {
        if !db.is_open() { return Ok(crate::library_api::empty_snapshot()); }
        self.snapshot_of(&mut *db.store()?, light)
    }

    /// A light window may still have a revision from the last burst of receives.
    pub fn refresh(&self, db: &Database, from: &str) -> Result<Value, String> {
        if !db.is_open() { return Ok(crate::library_api::empty_snapshot()); }
        let mut store = db.store()?;
        if let Some((status, patch)) = store.received_window_patch(from)? {
            let (undo, redo) = self.available(store.id(), &status.token);
            let mut reply = ack(&status, undo, redo);
            let schema = store.saved_light()?.0.schema_version;
            reply["authoringLimit"] = json!(store.authoring_limit(schema));
            reply["patch"] = value(patch)?;
            reply["editResult"] = json!({"version":1,"kind":"patch","baseToken":from});
            return Ok(reply);
        }
        self.snapshot_of(&mut store, true)
    }

    fn snapshot_of(&self, store: &mut Store, light: bool) -> Result<Value, String> {
        if light {
            return window_reply(store, Some(self));
        }
        let snapshot = store.load()?;
        let (undo, redo) = self.available(store.id(), &snapshot.token);
        let mut reply = opened(&snapshot, undo, redo);
        reply["authoringLimit"] = json!(store.authoring_limit(snapshot.budget.schema_version));
        Ok(reply)
    }

    /// Puts into `reply`, a budget as `opened` gives it, what the open budget can undo and redo at
    /// its revision. A reply with no budget, or for one that isn't open, stays as it is.
    pub fn mark(&self, db: &Database, reply: &mut Value) {
        let (Some(token), Ok(store)) = (reply["token"].as_str(), db.store()) else { return };
        let (undo, redo) = self.available(store.id(), token);
        reply["undoAvailable"] = json!(undo);
        reply["redoAvailable"] = json!(redo);
    }

    /// Moves the budget's history from `previous` to `saved`, returning what can be undone and redone.
    pub fn record(&self, store: &Store, previous: &str, inverse: Option<Patch>, saved: &Status) -> (bool, bool) {
        self.record_with_card(store, previous, inverse, saved, None)
    }

    fn record_with_card(&self, store: &Store, previous: &str, inverse: Option<Patch>, saved: &Status, proposal: Option<Proposal>) -> (bool, bool) {
        let mut histories = self.guard();
        let history = histories.entry(store.id().to_owned()).or_default();
        if history.token != previous { *history = History::default(); }
        if let Some(inverse) = inverse {
            // Keep inverse changes rather than fifty whole ledgers in a phone's memory.
            history.undo.push(HistoryEntry { revision: saved.revision, inverse, proposal });
            if history.undo.len() > 50 { history.undo.remove(0); }
            history.redo.clear();
        }
        history.token = saved.token.clone();
        (!history.undo.is_empty(), !history.redo.is_empty())
    }

    /// Restoring a backup, the same on every host: the store's restore (`Store::restore_backup`: a
    /// verified copy of the file as it is, `budget` saved over it as it is, the recovery file
    /// left by an edit that couldn't be saved gone), kept here as one change with one Undo. The
    /// person chose the backup and confirmed the replacement, so nothing more is asked; its Undo
    /// is reviewed as every Undo is. The reply is the open budget, as `snapshot` gives it.
    pub fn restore(&self, db: &Database, budget: &domain::Budget, expected: &str, light: bool) -> Result<Value, String> {
        let changed = || t!("CONFLICT: The database changed. Fetch the saved budget before restoring.");
        let mut store = db.store().map_err(|_| changed())?;
        if store.status()?.token != expected { return Err(changed()); }
        let (before, _) = store.saved()?;
        store.restore_backup(budget, expected)?;
        let saved = store.status()?;
        self.record(&store, expected, (&before != budget).then(|| Patch::diff(budget, &before)), &saved);
        self.snapshot_of(&mut store, light)
    }

    /// Saves the change the recovery file keeps (an edit that couldn't be saved) as one edit with
    /// one Undo, as `edit` saves them, and the file goes. One kept on an older revision is refused
    /// and stays, to export: saved over the newer budget it could take back what came after. With
    /// no file, nothing changes. `p` is `edit`'s request without `steps`, and so is the reply: a
    /// change that needs the person's approval replies `{review}`, nothing saved and the file kept.
    pub fn restore_recovery(&self, db: &Database, p: &Value) -> Result<Value, String> {
        self.commit_edit(db, p, true, None)
    }

    /// The recovery file's change as an edit's steps: none without a file. Both budgets are light:
    /// the store puts back what the light copy leaves out (`restore_steps`).
    fn recovery_steps(store: &mut Store) -> Result<Value, String> {
        Ok(match store.read_recovery()? {
            None => json!([]),
            Some(kept) if kept["matches"] != true => return Err(t!("CONFLICT: The database changed. Your edits are safe in the recovery draft. Fetch the database or export your draft before continuing.")),
            Some(kept) => {
                let kept: domain::Budget = serde_json::from_value(kept["budget"].clone()).map_err(|e| e.to_string())?;
                let saved = crate::store::for_window(&store.snapshot_draft(None)?);
                json!([{"patch": Patch::diff(&saved, &kept)}])
            }
        })
    }

    /// Runs `steps` on the store's budget as one edit: one commit, one undo. The reply carries what
    /// changed, so no budget crosses to the app and back. `undoable: false` is a change nobody made
    /// by hand (a new budget's first setup): it has no Undo, and nothing before it can be undone
    /// across it.
    pub fn edit(&self, db: &Database, p: &Value) -> Result<Value, String> {
        self.commit_edit(db, p, false, None)
    }

    /// `edit`'s reply for a change with nothing in it, without committing one (an edit, even an
    /// empty one, ends a waiting recovery file): the revision `expectedToken` names, still the open
    /// budget's, an empty patch, and `month`'s totals when it's sent.
    pub fn unchanged(&self, db: &Database, p: &Value) -> Result<Value, String> {
        let expected = field::<String>(p, "expectedToken")?;
        let mut store = db.store()
            .map_err(|_| t!("CONFLICT: The budget changed. Reload it before saving your edit."))?;
        let status = store.status()?;
        if status.token != expected { return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit.")); }
        let summary = match optional::<String>(p, "month")? {
            Some(month) => Some(store.read_draft(None, |b| totals(b, &month, optional::<String>(p, "asOfMonth")?.as_deref(), optional::<String>(p, "asOfDate")?.as_deref()))?),
            None => None,
        };
        let (undo, redo) = self.available(store.id(), &status.token);
        let mut reply = ack(&status, undo, redo);
        reply["patch"] = json!({});
        reply["summary"] = value(summary)?;
        Ok(edit_result(reply, p))
    }

    fn request(
        &self,
        store: &mut Store,
        method: &str,
        p: &Value,
    ) -> Result<(Option<(String, String)>, Option<Value>), String> {
        let Some(id) = optional::<String>(p, "requestId")? else {
            return Ok((None, None));
        };
        use sha2::{Digest, Sha256};
        let fingerprint = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&(method, p)).map_err(|e| e.to_string())?)
        );
        let Some(receipt) = store.request_receipt(&id, &fingerprint)? else {
            return Ok((Some((id, fingerprint)), None));
        };
        let mut reply = if let RequestReceipt::Current { patch, status } = receipt {
            let (undo, redo) = self.available(store.id(), &status.token);
            let mut reply = ack(&status, undo, redo);
            reply["patch"] = patch_reply(*patch, 0, p)?;
            reply
        } else {
            let mut reply = self.snapshot_of(store, p["light"] == true)?;
            reply["patch"] = json!({});
            reply
        };
        reply["replayed"] = json!(true);
        let month = optional::<String>(p, "month")?;
        let as_of = optional::<String>(p, "asOfMonth")?;
        let day = optional::<String>(p, "asOfDate")?;
        reply["summary"] = value(month.and_then(|m| {
            store
                .read_draft(None, |b| totals(b, &m, as_of.as_deref(), day.as_deref()))
                .ok()
        }))?;
        Ok((None, Some(edit_result(reply, p))))
    }

    /// An edit's commit. Refused for an approval it doesn't have (`edit_review`), the reply is the
    /// review of that change, worked out under the same lock, with nothing saved: `{review}`. The
    /// app shows it and sends the edit again with its key as `approval`.
    pub(crate) fn commit_edit(&self, db: &Database, p: &Value, recovering: bool, proposal: Option<Proposal>) -> Result<Value, String> {
        self.commit_reserved(db, p, recovering, proposal, None)
    }

    pub(crate) fn commit_reserved(&self, db: &Database, p: &Value, recovering: bool, proposal: Option<Proposal>,
        reservation: Option<urbudget_core::sync_storage::RemoteIdentity>) -> Result<Value, String> {
        let expected = field::<String>(p, "expectedToken")?;
        // Without one, the reply's `summary` is null (its totals are this month's, unsent).
        let month = optional::<String>(p, "month")?;
        let totals_month = month.clone().unwrap_or_else(crate::engine::current_month);
        let as_of = optional::<String>(p, "asOfMonth")?;
        // The reply's totals are seen on this day when it's sent, as `calculate`'s are.
        let day = optional::<String>(p, "asOfDate")?;
        // One guard from the token check to the reply. Sync can close the budget at any moment.
        let mut store = db.store()
            .map_err(|_| t!("CONFLICT: The budget changed. Reload it before saving your edit."))?;
        let approval = approval(p)?;
        let asked = approval.is_some();
        let (request,replay)=self.request(&mut store,if recovering {"restore_recovery"} else {"edit_budget"},p)?;
        if let Some(reply)=replay { return Ok(reply) }
        self.protect(&store,&expected)?;
        let committed = store.with_reservation(reservation, |s| s.with_request(request,|s|s.approved(approval, |s| {
            if recovering {
                s.edit_recovery(&expected, &totals_month, as_of.as_deref(), day.as_deref())
            } else {
                s.edit_steps(&expected, field(p, "steps")?, &totals_month, as_of.as_deref(), day.as_deref())
            }
        })));
        let (edit, summary) = match committed {
            Err(error) if needs_review(&error, asked) => {
                let steps = if recovering { Self::recovery_steps(&mut store)? } else { p["steps"].clone() };
                let steps = serde_json::from_value(steps).map_err(|e| e.to_string())?;
                return review(store.preview_steps(&expected, steps, as_of.as_deref())?);
            }
            other => other?,
        };
        let summary = month.map(|_| summary);
        let changed = !edit.patch.is_empty();
        let undoable = optional::<bool>(p, "undoable")?.unwrap_or(true);
        // Not undoable: the history starts again after it, as after a save it didn't record.
        let previous = if undoable || !changed { expected.as_str() } else { "" };
        let kept = kept_moves(&edit.patch, &edit.inverse);
        let (undo, redo) = self.record_with_card(&store, previous, (changed && undoable).then_some(edit.inverse), &edit.status, proposal);
        let mut reply = ack(&edit.status, undo, redo);
        reply["patch"] = patch_reply(edit.patch, kept, p)?;
        reply["summary"] = value(summary)?;
        Ok(edit_result(reply, p))
    }

    /// Undo (or Redo) of the latest change, over the saved budget at `expected`, committed as a
    /// patch (`edit_patch`, which leaves `recovery.json` alone). One that touches protected
    /// reconciled entries needs its own approval: without it (or with another review's key),
    /// nothing moves and `Moved::review` is its review, worked out under the same lock. With
    /// nothing to undo or redo, nothing changes. The card whose change it was comes back for the
    /// caller to tell its conversation once the store is released.
    pub fn undo_redo(&self, store: &mut Store, redo: bool, expected: &str, approval: Option<Approval>) -> Result<Moved, String> {
        let status = store.status()?;
        if status.token != expected { return Err(conflict()); }
        let mut histories = self.guard();
        let history = Self::at(&mut histories, store.id(), &status.token);
        let next = if redo { history.redo.last() } else { history.undo.last() }.cloned();
        let mut card = None;
        let asked = approval.is_some();
        let (patch, kept, status) = match next {
            Some(next) => {
                let edit = match store.approved(approval, |s| s.history_step(&status.token, next.inverse, next.revision, redo)) {
                    Err(error) if needs_review(&error, asked) => {
                        // Still the head of its stack: popped only after success.
                        let head = if redo { history.redo.last() } else { history.undo.last() }.expect("unmoved").inverse.clone();
                        let review = value(store.preview_patch(&status.token, head)?)?;
                        let (undo, redo) = (!history.undo.is_empty(), !history.redo.is_empty());
                        return Ok(Moved { patch: Patch::default(), kept: 0, status, undo, redo, card: None, review: Some(review) });
                    }
                    other => other?,
                };
                // Popped only after success.
                use assistant::proposals::Status as CardStatus;
                card = next.proposal.clone().map(|id| (id, if redo { CardStatus::Applied } else { CardStatus::Undone }));
                let kept = kept_moves(&edit.patch, &edit.inverse);
                let inverse = HistoryEntry { revision: edit.status.revision, inverse: edit.inverse, proposal: next.proposal };
                if redo { history.redo.pop(); history.undo.push(inverse); }
                else { history.undo.pop(); history.redo.push(inverse); }
                history.token = edit.status.token.clone();
                (edit.patch, kept, edit.status)
            }
            None => (Patch::default(), 0, status),
        };
        Ok(Moved { patch, kept, status, undo: !history.undo.is_empty(), redo: !history.redo.is_empty(), card, review: None })
    }

    /// `undo_redo` as an app asks for it: the reply says what changed, with `month`'s totals when
    /// it's sent, and no budget crosses; or, needing approval, `{review}` with nothing moved.
    pub fn undo_redo_patch(&self, db: &Database, redo: bool, p: &Value) -> Result<(Value, Option<Card>), String> {
        let (expected, month) = (field::<String>(p, "expectedToken")?, optional::<String>(p, "month")?);
        let as_of = optional::<String>(p, "asOfMonth")?;
        let day = optional::<String>(p, "asOfDate")?;
        let mut store = db.store().map_err(|_| conflict())?;
        let (request,replay)=self.request(&mut store,if redo {"redo_budget"} else {"undo_budget"},p)?;
        if let Some(reply)=replay {return Ok((reply,None))}
        self.protect(&store,&expected)?;
        let moved = store.with_request(request,|s|self.undo_redo(s, redo, &expected, approval(p)?))?;
        if let Some(review) = moved.review { return Ok((json!({"review": review}), None)); }
        // Committed: failed totals must not read as a failed undo. Null tells the app to ask.
        let summary = month.and_then(|month| store.read_draft(None, |b| totals(b, &month, as_of.as_deref(), day.as_deref())).ok());
        drop(store);
        let mut reply = ack(&moved.status, moved.undo, moved.redo);
        reply["patch"] = patch_reply(moved.patch, moved.kept, p)?;
        reply["summary"] = value(summary)?;
        Ok((edit_result(reply, p), moved.card))
    }
}

/// What an Undo or Redo did (`Histories::undo_redo`): the change and the revision it made, what
/// can be undone and redone then, and the assistant card that moved with it. With `review`,
/// nothing moved: it needs the person's approval, and this is its review.
/// An undo or a redo: what it changed, and how much of the money moves list it kept (`kept_moves`).
pub struct Moved { pub patch: Patch, kept: usize, pub status: Status, pub undo: bool, pub redo: bool, pub card: Option<Card>, pub review: Option<Value> }

fn conflict() -> String {
    t!("CONFLICT: The budget changed after that edit. Review the current budget before undoing.")
}

/// A refusal the person answers by reviewing the change (`edit_review`): one without an approval
/// it needs, or, when a key was sent (`asked`), with one given for another review. Without a key,
/// `STALE_PREVIEW` is a sheet's own preview gone stale, which no review answers.
pub(crate) fn needs_review(error: &str, asked: bool) -> bool {
    error.starts_with(crate::edit_review::CONFIRM_RECONCILED)
        || error.starts_with(crate::edit_review::CONFIRM_SYNC)
        || asked && error.starts_with(crate::edit_review::STALE_PREVIEW)
}

/// A refused change's reply: its review, nothing saved.
fn review(review: crate::edit_review::Review) -> Result<Value, String> {
    Ok(json!({"review": value(review)?}))
}

/// A service's change of the open budget as an app saves it: `edit`'s request and reply (`p` with
/// `expectedToken`, `month`, `asOfMonth`, `asOfDate`, `light` and `approval` as it sends them)
/// for `steps`, at `token`. A runtime method that works a change out itself saves it this way.
pub fn request(p: &Value, token: &str, steps: Value) -> Value {
    let mut request = json!({"expectedToken": token, "steps": steps});
    for key in ["month", "asOfMonth", "asOfDate", "light", "approval"] {
        if let Some(value) = p.get(key) { request[key] = value.clone(); }
    }
    request
}

/// Tagged results let hosts reject a patch for a different revision without
/// retrying a committed edit. Existing patch/snapshot fields carry the data once.
fn edit_result(mut reply:Value, request:&Value) -> Value {
    let base=&request["expectedToken"];
    reply["editResult"] = if reply["budget"].is_object() {
        json!({"version":1,"kind":"snapshot"})
    } else if reply["token"]==*base && reply["patch"]==json!({}) {
        json!({"version":1,"kind":"unchanged","baseToken":base})
    } else {
        json!({"version":1,"kind":"patch","baseToken":base})
    };
    reply
}

/// A save's reply: the revision it made and what can be undone and redone there.
pub fn ack(saved: &Status, undo: bool, redo: bool) -> Value {
    json!({"token":saved.token,"savedAt":saved.saved_at,"databasePath":saved.database_path,
        "isNew":saved.saved_at.is_empty(),"undoAvailable":undo,"redoAvailable":redo})
}

/// Library open and sync fallback must expose exactly the same fields.
pub(crate) fn window_reply(store: &mut Store, histories: Option<&Histories>) -> Result<Value, String> {
    let id = store.id().to_owned();
    let (budget, status) = store.saved_window()?;
    let (undo, redo) = histories.map(|h| h.available(&id, &status.token)).unwrap_or_default();
    let mut reply = ack(&status, undo, redo);
    let schema = budget.as_ref().schema_version;
    reply["budget"] = value(budget.as_ref())?;
    reply["authoringLimit"] = json!(store.authoring_limit(schema));
    Ok(reply)
}

/// A budget as an app opens it: `ack`'s fields with the budget in the form `snapshot` holds.
pub fn opened(snapshot: &Snapshot, undo: bool, redo: bool) -> Value {
    json!({"budget":snapshot.budget,"token":snapshot.token,"savedAt":snapshot.saved_at,"databasePath":snapshot.database_path,
        "isNew":snapshot.saved_at.is_empty(),"undoAvailable":undo,"redoAvailable":redo})
}

/// A change as this client wants it: `light` for one that keeps the light copy. Only the reply:
/// history keeps the stored form.
///
/// The list of money moves only grows, by a row for each amount assigned, and a patch holds it
/// whole. Its first `kept` rows (`kept_moves`) are the ones the app has: the reply carries the rest,
/// as `extras.append: {moneyMoves: {from: kept, rows}}`.
pub fn patch_reply(mut patch: Patch, kept: usize, p: &Value) -> Result<Value, String> {
    if p["light"].as_bool().unwrap_or(false) { crate::store::for_window_patch(&mut patch); }
    let moves = if kept == 0 { None } else { patch.extras.as_mut().and_then(|e| e.set.remove(MOVES)) };
    let mut reply = value(patch)?;
    if let Some(Value::Array(mut rows)) = moves {
        reply["extras"]["append"] = json!({MOVES: {"from": kept, "rows": rows.split_off(kept)}});
    }
    Ok(reply)
}
const MOVES: &str = "moneyMoves";
/// How many of the budget's money moves an edit left as they were, from the first on: 0 when it
/// changed none, or when there were none before.
fn kept_moves(patch: &Patch, inverse: &Patch) -> usize {
    fn rows(p: &Patch) -> Option<&Vec<Value>> { p.extras.as_ref()?.set.get(MOVES)?.as_array() }
    let (Some(after), Some(before)) = (rows(patch), rows(inverse)) else { return 0 };
    after.iter().zip(before).take_while(|(a, b)| a == b).count()
}

/// A reply's totals: seen on the request's `asOfDate` when it sends one, else by its month.
pub(crate) fn totals(b: &domain::Budget, month: &str, as_of: Option<&str>, day: Option<&str>) -> Result<domain::Summary, String> {
    crate::store::edit_totals(b, month, as_of, day)
}

fn value<T: serde::Serialize>(v: T) -> Result<Value, String> { serde_json::to_value(v).map_err(|e| e.to_string()) }
fn field<T: DeserializeOwned>(p: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(p.get(key).cloned().ok_or_else(|| format!("Missing {key}."))?).map_err(|e| format!("Invalid {key}: {e}"))
}
fn optional<T: DeserializeOwned>(p: &Value, key: &str) -> Result<Option<T>, String> {
    match p.get(key).filter(|v| !v.is_null()) { Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("Invalid {key}: {e}")), None => Ok(None) }
}
/// An apply path's optional `approval`: the key of the review the person saw (`edit_review`).
fn approval(p: &Value) -> Result<Option<Approval>, String> { optional(p, "approval") }

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use urbudget_core::test_support::{purchase, sample};

    #[test]
    fn an_edit_after_redoing_an_assignment_is_saved() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("budget.db")).unwrap();
        let token = store.status().unwrap().token;
        let mut budget = sample();
        budget.transactions.push(purchase());
        store.save(&budget, &token).unwrap();
        let token = json!(store.status().unwrap().token);
        let (db, histories) = (Database::new(Some(store)), Histories::default());
        let edit = |token: &Value, method: &str, params: Value| histories.edit(&db, &json!({"expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10",
            "steps": [{"method": method, "params": params}]})).unwrap()["token"].clone();
        let assign = |month: &str| json!({"action": {"type": "assignAmount", "month": month, "categoryId": "food", "amount": 100}});
        let token = edit(&token, "workflow", assign("2026-11"));
        // Its place in the file is before the other one's; Redo puts it back at the end.
        let token = edit(&token, "workflow", assign("2026-10"));
        let ask = |token: &Value| json!({"expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10"});
        let token = histories.undo_redo_patch(&db, false, &ask(&token)).unwrap().0["token"].clone();
        let token = histories.undo_redo_patch(&db, true, &ask(&token)).unwrap().0["token"].clone();
        // An edit of something else, on the copy the Redo left.
        let id = purchase().id;
        edit(&token, "workflow", json!({"action": {"type": "bulk", "ids": [id], "operation": "flag", "value": "green", "accountId": "all"}}));
        let saved = db.store().unwrap().saved().unwrap().0;
        assert_eq!(saved.assignments.iter().map(|a| a.month.as_str()).collect::<Vec<_>>(), ["2026-10", "2026-11"]);
        assert_eq!(saved.transactions[0].extra["flag"], "green");
    }

    #[test]
    fn a_reply_carries_only_the_money_moves_an_edit_added_or_took_back() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("budget.db")).unwrap();
        let token = store.status().unwrap().token;
        store.save(&sample(), &token).unwrap();
        let token = store.status().unwrap().token;
        let (db, histories) = (Database::new(Some(store)), Histories::default());
        let assign = |amount: i64, token: &Value| histories.edit(&db, &json!({"expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10",
            "steps": [{"method": "workflow", "params": {"action": {"type": "assignAmount", "month": "2026-10", "categoryId": "food", "amount": amount}}}]})).unwrap();
        // The first one starts the list, so it's sent whole.
        let first = assign(100, &json!(token));
        assert_eq!(first["patch"]["extras"]["set"][MOVES].as_array().unwrap().len(), 1);
        assert!(first["patch"]["extras"].get("append").is_none());
        let second = assign(200, &first["token"]);
        let append = &second["patch"]["extras"]["append"][MOVES];
        assert!(second["patch"]["extras"]["set"].get(MOVES).is_none(), "{second}");
        assert_eq!((&append["from"], append["rows"].as_array().unwrap().len()), (&json!(1), 1));
        // Undo takes the row back, Redo puts the same one there again: both keep the first.
        let ask = |token: &Value| json!({"expectedToken": token, "month": "2026-10", "asOfMonth": "2026-10"});
        let (undone, _) = histories.undo_redo_patch(&db, false, &ask(&second["token"])).unwrap();
        assert_eq!(undone["patch"]["extras"]["append"][MOVES], json!({"from": 1, "rows": []}));
        let (redone, _) = histories.undo_redo_patch(&db, true, &ask(&undone["token"])).unwrap();
        assert_eq!(&redone["patch"]["extras"]["append"][MOVES], append);
        let (undone, _) = histories.undo_redo_patch(&db, false, &ask(&redone["token"])).unwrap();
        let (undone, _) = histories.undo_redo_patch(&db, false, &ask(&undone["token"])).unwrap();
        assert_eq!(undone["patch"]["extras"]["delete"], json!([MOVES]));
    }

    /// An open budget with one saved purchase ("tx"), and its token.
    fn open_budget() -> (tempfile::TempDir, Database, String) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("budget.db")).unwrap();
        let token = store.status().unwrap().token;
        let mut budget = sample();
        budget.transactions.push(purchase());
        let token = store.save(&budget, &token).unwrap().token;
        (folder, Database::new(Some(store)), token)
    }
    fn memo_edit(memo: &str, token: &str) -> Value {
        json!({"steps":[{"method":"workflow","params":{"action":{"type":"bulk","ids":["tx"],"operation":"memo","value":memo}}}],
            "expectedToken":token,"month":"2026-10","asOfMonth":"2026-10","light":true})
    }
    fn at(token: &Value) -> Value { json!({"expectedToken":token,"month":"2026-10","asOfMonth":"2026-10","light":true}) }
    fn saved_memo(db: &Database) -> String { db.store().unwrap().saved().unwrap().0.transactions[0].memo.clone() }
    fn stacks(reply: &Value) -> (Value, Value) { (reply["undoAvailable"].clone(), reply["redoAvailable"].clone()) }

    #[test]
    fn delayed_requests_refresh_after_another_save_and_never_apply_again_after_eviction() {
        let (_dir,db,token)=open_budget();
        let service=Histories::default();
        let mut first=memo_edit("first",&token);
        first["requestId"]=json!("initial");
        let initial=service.edit(&db,&first).unwrap();
        let duplicate=service.edit(&db,&first).unwrap();
        assert_eq!(duplicate["editResult"]["kind"],"patch");
        assert_eq!(duplicate["token"],initial["token"]);
        let mut current=initial["token"].clone();
        for i in 1..=65 {
            let mut request=memo_edit(&format!("v{i}"),current.as_str().unwrap());
            request["requestId"]=json!(format!("after-{i}"));
            current=service.edit(&db,&request).unwrap()["token"].clone();
            if i==63 {
                let replay=service.edit(&db,&first).unwrap();
                assert_eq!(replay["editResult"]["kind"],"snapshot");
                assert_eq!(replay["budget"]["transactions"][0]["memo"],"v63");
                assert_eq!(replay["token"],current);
            }
        }
        assert!(service.edit(&db,&first).unwrap_err().contains("CONFLICT"));
        assert_eq!(saved_memo(&db),"v65");
        assert_eq!(service.status(&db).unwrap()["token"],current);
    }

    #[test]
    fn an_edit_undoes_and_redoes_as_one_change_and_a_save_it_didnt_record_ends_its_history() {
        let (_folder, db, token) = open_budget();
        let histories = Histories::default();
        assert_eq!(stacks(&histories.status(&db).unwrap()), (json!(false), json!(false)));

        let edited = histories.edit(&db, &memo_edit("Edited", &token)).unwrap();
        assert_eq!(edited["editResult"],json!({"version":1,"kind":"patch","baseToken":token}));
        assert_eq!(stacks(&edited), (json!(true), json!(false)));
        assert_eq!(edited["patch"]["transactions"]["upsert"][0]["memo"], "Edited");
        assert!(edited["summary"]["accounts"].is_array());
        assert_eq!(histories.status(&db).unwrap(), {
            let mut ack = edited.clone();
            ack.as_object_mut().unwrap().retain(|k, _| k != "patch" && k != "summary" && k != "editResult");
            ack
        });

        // Undo of a memo asks nothing: it moves at once.
        let (undone, card) = histories.undo_redo_patch(&db, false, &at(&edited["token"])).unwrap();
        assert!(card.is_none());
        assert_eq!((stacks(&undone), saved_memo(&db)), ((json!(false), json!(true)), String::new()));
        assert_eq!(undone["patch"]["transactions"]["upsert"][0]["memo"], "");
        let stale = "CONFLICT: The budget changed after that edit. Review the current budget before undoing.";
        assert_eq!(histories.undo_redo_patch(&db, true, &at(&edited["token"])).unwrap_err(), stale);

        let (redone, _) = histories.undo_redo_patch(&db, true, &at(&undone["token"])).unwrap();
        assert_eq!((stacks(&redone), saved_memo(&db)), ((json!(true), json!(false)), "Edited".to_owned()));
        // Nothing left to redo: the token stays and nothing changes.
        let (same, _) = histories.undo_redo_patch(&db, true, &at(&redone["token"])).unwrap();
        assert_eq!(same["editResult"]["kind"],"unchanged");
        assert_eq!((same["token"].clone(), same["patch"].clone()), (redone["token"].clone(), json!({})));

        // A save the history didn't record (a sync, an import, the window's own commit) ends it.
        {
            let mut store = db.store().unwrap();
            let (mut budget, status) = store.saved().unwrap();
            budget.name = "Saved elsewhere".into();
            store.save(&budget, &status.token).unwrap();
        }
        let status = histories.status(&db).unwrap();
        assert_eq!(stacks(&status), (json!(false), json!(false)));
        let (nothing, _) = histories.undo_redo_patch(&db, false, &at(&status["token"])).unwrap();
        assert_eq!((nothing["token"].clone(), nothing["patch"].clone()), (status["token"].clone(), json!({})));
    }

    #[test]
    fn an_edit_that_isnt_undoable_has_no_undo_and_ends_the_history_before_it() {
        let (_folder, db, token) = open_budget();
        let histories = Histories::default();
        let edited = histories.edit(&db, &memo_edit("Edited", &token)).unwrap();
        let mut setup = memo_edit("Set up", edited["token"].as_str().unwrap());
        setup["undoable"] = json!(false);
        let settled = histories.edit(&db, &setup).unwrap();
        assert_eq!((stacks(&settled), saved_memo(&db)), ((json!(false), json!(false)), "Set up".to_owned()));
        assert_eq!(stacks(&histories.status(&db).unwrap()), (json!(false), json!(false)));
        // The next edit is undone back to it.
        let next = histories.edit(&db, &memo_edit("Next", settled["token"].as_str().unwrap())).unwrap();
        let (undone, _) = histories.undo_redo_patch(&db, false, &at(&next["token"])).unwrap();
        assert_eq!((stacks(&undone), saved_memo(&db)), ((json!(false), json!(true)), "Set up".to_owned()));
    }

    #[test]
    fn each_card_tracks_its_own_undo_and_redo_through_intervening_edits() {
        use assistant::proposals::Status;
        let (_dir, db, mut token) = open_budget();
        let stack = Histories::default();
        let card = |id: &str| ("thread".to_owned(), id.to_owned());
        for (memo, proposal) in [("card one", Some(card("1"))), ("manual", None), ("card two", Some(card("2")))] {
            let reply = stack.commit_edit(&db, &memo_edit(memo, &token), false, proposal).unwrap();
            token = reply["token"].as_str().unwrap().into();
        }
        for (redo, expected) in [(false, Some("2")), (false, None), (false, Some("1")),
                                  (true, Some("1")), (true, None), (true, Some("2"))] {
            let (reply, moved) = stack.undo_redo_patch(&db, redo, &at(&json!(token))).unwrap();
            assert_eq!(moved, expected.map(|id| (card(id), if redo { Status::Applied } else { Status::Undone })));
            token = reply["token"].as_str().unwrap().into();
        }
    }

    /// The phones' Undo of an assistant card's change tells the card's conversation, which reads the
    /// budget's folder: it used to do that while it still held the budget, and waited for itself.
    #[test]
    fn undoing_an_assistant_cards_change_moves_the_card_without_waiting_on_the_budget() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = std::sync::Arc::new(crate::runtime::Runtime::new(folder.path()).unwrap());
        let call = |method: &str, p: Value| runtime.call(method, p);
        let mut budget = sample();
        budget.transactions.push(purchase());
        call("save_budget", json!({"budget":budget,"expectedToken":""})).unwrap();
        let token = runtime.load().unwrap()["token"].as_str().unwrap().to_owned();
        let edited = call("edit_budget", memo_edit("Edited", &token)).unwrap();
        let card = ("thread".to_owned(), "proposal".to_owned());
        runtime.history.lock().unwrap().values_mut().for_each(|h| h.undo.last_mut().unwrap().proposal = Some(card.clone()));

        let (sent, received) = std::sync::mpsc::channel();
        let undoing = runtime.clone();
        let p = at(&edited["token"]);
        std::thread::spawn(move || { let _ = sent.send(undoing.call("undo_budget", p)); });
        let undone = received.recv_timeout(Duration::from_secs(20)).expect("Undo must not wait on the budget it holds").unwrap();
        assert_eq!(stacks(&undone), (json!(false), json!(true)));
        assert!(runtime.history.lock().unwrap().values().all(|h| h.latest_proposal().is_none() && h.redo.last().unwrap().proposal.as_ref() == Some(&card)));
    }
}
