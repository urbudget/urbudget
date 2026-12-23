//! Exercise the ordinary library and budget state machines with the
//! disposable format-six writer and a synthetic, idempotent remote.
use super::*;
use crate::budgets::{Budgets, DeliverySlot};
use crate::sync_storage::UploadIntent;
use crate::test_support::sync_metrics;
use sha2::{Digest, Sha256};
type Request = UploadIntent<()>;

mod eligibility_tests;

struct Device {
    lib: Budgets,
    store: Store,
    id: String,
    path: PathBuf,
}
impl Device {
    fn open(root: &Path, id: &str) -> Check<Self> {
        let lib = Budgets::load(root)?;
        let path = lib.database(id)?;
        let mut store = Store::from_connection(connect(&path)?, &path, id);
        store.saved_light()?;
        Ok(Self {
            lib,
            store,
            id: id.into(),
            path,
        })
    }
    fn new(n: usize) -> Check<(tempfile::TempDir, Self, Binding)> {
        let (dir, source, parent) = fixture_rows(n)?;
        let mut lib = Budgets::load(dir.path())?;
        let id = lib.create_owned(Some("test"))?;
        lib.ensure_account("test")?;
        let path = lib.database(&id)?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        connect(&source)?.backup("main", &path, None)?;
        drop(lib);
        migrate(&path, true)?;
        let device = Self::open(dir.path(), &id)?;
        Ok((dir, device, parent))
    }
    fn request<T>(
        &self,
        b: &Binding,
        cut: i64,
        actions: &Value,
        candidate: T,
        delta: bool,
    ) -> Check<UploadIntent<T>> {
        let account = self.lib.account_state("test")?;
        let sequence = account["nextSequence"].as_str().unwrap();
        let id = format!("op-{sequence}");
        let ids: Vec<_> = actions
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["actionId"].clone())
            .collect();
        let proofs: Vec<_> = ids.iter().map(|v| format!("proof-{v}")).collect();
        let manifest = json!({"editIds":ids,"editProofs":proofs,"accountId":"test","installationId":account["installationId"],"kind":"update",
            "operationId":id,"expectedVersion":b.remote_version,"keyGeneration":"1","catalogEpoch":"a","budgetId":"b","incarnation":"i",
            "payload":{"format":"v2","meta":"original metadata","length":3,"sha256":format!("{:x}",Sha256::digest([42,17,23])),
            "context":{"format":"v2","accountId":"test","keyGeneration":"1","budgetId":"b","incarnation":"i",
             "operationId":id,"parentVersion":b.remote_version,"writer":if delta {"effects-1"}else{"effects-base-1"}}}});
        Ok(UploadIntent {
            operation_id: id.clone(),
            identity: b.identity.clone(),
            expected_version: b.remote_version.clone(),
            local_revision: cut,
            candidate,
            manifest,
            payload: vec![42, 17, 23],
            metadata: "original metadata".into(),
            digest: format!("digest-{id}"),
        })
    }
    fn freeze(&mut self, b: &Binding, limited: bool) -> Check<Request> {
        let status = self.store.status()?;
        if limited {
            let draft = self.store.plan_posting()?.ok_or("missing warm memo")?;
            assert!(draft.page().is_array());
            let actions = json!([draft.action()]);
            let req = self.request(b, status.revision, &actions, draft, true)?;
            Ok(self.store.freeze_posting(req, &status.token)?)
        } else {
            let (cut, actions) = self.store.publication_prefix(&status, &b.base)?;
            let publication = Store::resolve_upload(b, actions.clone(), false)?;
            let intent = self.request(b, cut, &actions, publication, false)?;
            Ok(self
                .store
                .prepare_publication(intent, &status.token)?
                .into_request())
        }
    }
    fn reserve(&mut self, r: &Request) -> Check<DeliverySlot> {
        let proof = self.store.witness(r)?;
        Ok(self.lib.reserve_history(&self.id, r, proof)?)
    }
    fn record(&mut self, slot: &DeliverySlot, reply: &Value) -> Check<()> {
        self.lib
            .record_delivery_receipt("test", &slot.sequence, &slot.digest, reply)?;
        Ok(())
    }
    fn finish(&mut self, slot: &DeliverySlot) -> Check<()> {
        self.lib
            .complete_delivery("test", &slot.sequence, &slot.digest)?;
        self.store.cleanup_history(&self.lib, &slot.operation_id)?;
        Ok(())
    }
}
fn reply(slot: &DeliverySlot, version: Option<&str>) -> Value {
    let mut r = json!({"operationId":slot.operation_id,"sequence":slot.sequence,"accountId":"test","digest":slot.digest,
        "outcome":"rejected","kind":"update"});
    if let Some(v) = version {
        r["outcome"] = json!("accepted");
        r["acceptedVersion"] = json!(v);
        r["editProofs"] = slot.manifest["editProofs"].clone();
        r["edits"] = Value::Array(
            slot.manifest["editIds"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(i, id)| json!({"id":id,"ordinal":i}))
                .collect(),
        );
    }
    r
}

fn expected(s: &mut Store, b: &Binding) -> Check<Binding> {
    let (cut, actions) = s.publication_prefix(&s.status()?, &b.base)?;
    let candidate = Store::resolve_upload(b, actions, true)?;
    Ok(Binding {
        remote_version: (sync::decimal(&b.remote_version)? + 1).to_string(),
        identity: b.identity.clone(),
        base: candidate.budget().clone(),
        acknowledged_local_revision: cut,
        writers: sync::WriterState {
            confirmed: candidate.writers().clone(),
            gap: None,
        },
    })
}

#[test]
fn fresh_delivery_reuses_exact_parent_and_ownership() -> Check<()> {
    let (_dir, mut d, mut b) = Device::new(7)?;
    for (i, text) in ["one", "two", "two", "δ 📖"].into_iter().enumerate() {
        sync_metrics::start(|| 0);
        queue_memos(&mut d.store, &[text])?;
        let save = sync_metrics::finish();
        if i > 0 {
            assert!(!save.contains_key("confirmed_cold_read"), "{save:?}");
        }
        let next = expected(&mut d.store, &b)?;
        let revision = d.store.status()?.revision;
        sync_metrics::start(|| 0);
        let request = d.freeze(&b, true)?;
        let slot = d.reserve(&request)?;
        let receipt = reply(&slot, Some(&next.remote_version));
        d.record(&slot, &receipt)?;
        d.store
            .settle_history(&d.lib, "test", Some(&next.remote_version), &receipt)?;
        d.finish(&slot)?;
        let report = sync_metrics::finish();
        if cfg!(unix) {
            assert!(!report.contains_key("confirmed_cold_read"), "{report:?}");
        }
        assert!(!report.contains_key("parent_replace"));
        assert_eq!(report["private_replay_clone_rows"].units, 1);
        assert_eq!(d.store.status()?.revision, revision);
        assert!(!d.store.sync_dirty()?);
        assert_eq!(d.store.sync_binding()?.unwrap(), next);
        assert_eq!(snapshot(&d.path)?.1.unwrap().steps, i + 1);
        b = next;
    }
    Ok(())
}

#[test]
fn frozen_prefix_is_preserved_across_a_later_edit_and_restarts() -> Check<()> {
    let (dir, mut d, b) = Device::new(3)?;
    queue_memos(&mut d.store, &["a"])?;
    let next = expected(&mut d.store, &b)?;
    let request = d.freeze(&b, true)?;
    let id = d.id.clone();
    drop(d);
    let mut d = Device::open(dir.path(), &id)?;
    assert_eq!(d.store.pending_request()?.as_ref(), Some(&request));
    assert_eq!(d.store.pending_upload()?.unwrap().candidate, next.base);
    let slot = d.reserve(&request)?;
    let response = reply(&slot, Some("3"));
    assert!(d
        .store
        .settle_history(&d.lib, "test", Some("3"), &response)
        .is_err());
    queue_memos(&mut d.store, &["b"])?;
    d.record(&slot, &response)?;
    drop(d);
    let mut d = Device::open(dir.path(), &id)?;
    assert!(d
        .lib
        .complete_delivery("test", &slot.sequence, &slot.digest)
        .is_err());
    d.store
        .settle_history(&d.lib, "test", Some("3"), &response)?;
    assert!(d.store.cleanup_history(&d.lib, &slot.operation_id).is_err());
    d.store
        .settle_history(&d.lib, "test", Some("3"), &response)?;
    assert!(d
        .store
        .settle_history(&d.lib, "test", Some("4"), &response)
        .is_err());
    assert_eq!(d.store.sync_binding()?.unwrap(), next);
    assert_eq!(d.store.saved_light()?.0.transactions[0].memo, "b");
    assert_eq!(d.store.ordered_publication()?.as_array().unwrap().len(), 1);
    assert!(d.store.sync_dirty()?);
    d.finish(&slot)?;
    let last = expected(&mut d.store, &next)?;
    let req = d.freeze(&next, false)?;
    let slot = d.reserve(&req)?;
    let r = reply(&slot, Some("4"));
    d.record(&slot, &r)?;
    d.store.settle_history(&d.lib, "test", Some("4"), &r)?;
    d.finish(&slot)?;
    assert_eq!(snapshot(&d.path)?.0, last);
    migrate(&d.path, false)?;
    assert_eq!(Store::open(&d.path)?.sync_binding()?.unwrap(), last);
    Ok(())
}

use sync::journal::history::delivery::{self, Posting};

impl Device {
    fn draft(&mut self, b: &Binding) -> Check<UploadIntent<Posting>> {
        let draft = self.store.plan_posting()?.ok_or("missing verified memo")?;
        let actions = json!([draft.action()]);
        self.request(b, self.store.status()?.revision, &actions, draft, true)
    }
    fn deliver(&mut self, b: &Binding, warm: bool, version: &str) -> Check<()> {
        let request = self.freeze(b, warm)?;
        let slot = self.reserve(&request)?;
        let r = reply(&slot, Some(version));
        self.record(&slot, &r)?;
        self.store
            .settle_history(&self.lib, "test", Some(version), &r)?;
        self.finish(&slot)
    }
}

#[test]
#[ignore = "run alone with history-allocations"]
fn warm_upload_cost() -> Check<()> {
    let mut baseline = None;
    let mut save_baseline = None;
    for n in [500, 5000, 50000] {
        let (_dir, mut d, mut b) = Device::new(n)?;
        queue_memos(&mut d.store, &["prime"])?;
        d.deliver(&b, true, "3")?;
        b.remote_version = "3".into();
        let mut save = 0;
        let mut send = 0;
        sync_metrics::start(|| 0);
        let start = std::time::Instant::now();
        for i in 4..12 {
            let note = format!("memo {i}");
            let v = i.to_string();
            let before = allocated();
            queue_memos(&mut d.store, &[&note])?;
            let saved = allocated();
            d.deliver(&b, true, &v)?;
            save += saved - before;
            send += allocated() - saved;
            b.remote_version = v;
        }
        let ms = start.elapsed().as_secs_f64() * 125.;
        let metrics = sync_metrics::finish();
        let bytes = send / 8;
        eprintln!(
            "WARM n={n} save={} delivery={bytes} mean_ms={ms:.3} cloned={} cold={:?}",
            save / 8,
            metrics["private_replay_clone_rows"].units,
            metrics.get("confirmed_cold_read")
        );
        assert_eq!(metrics["private_replay_clone_rows"].units, 8);
        if cfg!(unix) {
            assert!(!metrics.contains_key("confirmed_cold_read"));
            assert!(bytes <= *baseline.get_or_insert(bytes) + 65536);
            assert!(save / 8 <= *save_baseline.get_or_insert(save / 8) + 65536);
        }
        let (binding, head) = snapshot(&d.path)?;
        assert_eq!(binding.remote_version, "11");
        assert_eq!(head.unwrap().steps, 9);
        assert_eq!(binding.base.transactions[0].memo, "memo 11");
    }
    Ok(())
}

#[test]
fn freeze_collisions_and_reservation_are_exact() -> Check<()> {
    let (_dir, mut d, b) = Device::new(1)?;
    queue_memos(&mut d.store, &["one"])?;
    let token = d.store.status()?.token;
    let duplicate = d.draft(&b)?;
    let mut other = d.draft(&b)?;
    other.payload.push(42);
    let r = d.freeze(&b, true)?;
    assert_eq!(d.store.freeze_posting(duplicate, &token)?, r);
    assert!(d.store.freeze_posting(other, &token).is_err());
    assert!(migrate(&d.path, false).is_err());
    let mut forged = r.clone();
    forged.metadata.push('!');
    assert!(d.reserve(&forged).is_err());
    assert!(d.lib.pending_delivery("test")?.is_none());
    let proof = d.store.witness(&r)?;
    if cfg!(unix) {
        assert!(proof.is_some())
    }
    connect(&d.path)?.execute_batch(
        "UPDATE sync_local_state SET blocked=1; UPDATE sync_local_state SET blocked=0;",
    )?;
    sync_metrics::start(|| 0);
    let slot = d.lib.reserve_history(&d.id, &r, proof)?;
    assert!(sync_metrics::finish().contains_key("confirmed_cold_read"));
    assert_eq!(slot.sequence, "1");
    assert_eq!(d.reserve(&r)?.payload, r.payload);
    assert!(d.reserve(&forged).is_err());
    Ok(())
}

#[test]
fn reject_cancel_or_replace_keeps_authored_identity() -> Check<()> {
    for kind in ["rejected", "cancelled", "expired", "installation_replaced"] {
        let (_dir, mut d, b) = Device::new(2)?;
        queue_memos(&mut d.store, &["pending"])?;
        let actions = d.store.ordered_publication()?;
        let req = d.freeze(&b, true)?;
        let slot = d.reserve(&req)?;
        let mut r = reply(&slot, None);
        if kind == "installation_replaced" {
            r["outcome"] = json!("cancelled");
            r["code"] = json!(kind);
        } else {
            r["outcome"] = json!(kind);
            r["acceptedVersion"] = Value::Null;
            r["budget"] = json!({"version":"4"});
            d.record(&slot, &r)?;
        }
        for _ in 0..2 {
            d.store.settle_history(&d.lib, "test", None, &r)?;
        }
        if kind == "installation_replaced" {
            assert!(d.store.cleanup_history(&d.lib, &slot.operation_id).is_err());
            d.lib.replace_installation("test", &slot)?;
            d.store.cleanup_history(&d.lib, &slot.operation_id)?;
        } else {
            d.finish(&slot)?;
        }
        assert_eq!(d.store.sync_binding()?.unwrap(), b);
        assert!(d.store.sync_dirty()?);
        assert_eq!(d.store.ordered_publication()?, actions);
        assert!(d.store.pending_request()?.is_none());
        d.deliver(&b, false, "3")?;
        assert_eq!(snapshot(&d.path)?.0.base.transactions[0].memo, "pending");
    }
    Ok(())
}

#[test]
fn gap_keeps_parent_until_verified_catchup() -> Check<()> {
    let (dir, mut d, b) = Device::new(2)?;
    queue_memos(&mut d.store, &["pending"])?;
    let mut next = expected(&mut d.store, &b)?;
    d.deliver(&b, true, "5")?;
    let id = d.id.clone();
    drop(d);
    let mut d = Device::open(dir.path(), &id)?;
    let mut gap = b.clone();
    gap.writers.gap = Some(next.writers.confirmed.clone());
    assert_eq!(d.store.sync_binding()?.unwrap(), gap);
    assert_eq!(
        sync::checkpoint_writers(&d.store.connection)?,
        next.writers.confirmed
    );
    assert_eq!(confirmed::gap(&d.store.connection)?.as_deref(), Some("5"));
    assert!(d.store.sync_dirty()?);
    assert!(matches!(
        Store::sync_probe(&d.path)?,
        sync::SyncProbe::Changed
    ));
    assert!(d.freeze(&gap, false).is_err());
    let token = d.store.status()?.token;
    next.remote_version = "4".into();
    assert!(d
        .store
        .receive_actions(&next.base, &token, &next, &[], false)
        .is_err());
    assert_eq!(d.store.sync_binding()?.unwrap(), gap);
    next.remote_version = "5".into();
    let status = d
        .store
        .receive_actions(&next.base, &token, &next, &[], false)?;
    next.acknowledged_local_revision = status.revision;
    assert_eq!(snapshot(&d.path)?.0, next);
    Ok(())
}

#[test]
fn interrupted_or_foreign_evidence_never_reserves() -> Check<()> {
    for sql in [
        "DELETE FROM sync_execution",
        "DELETE FROM sync_upload_v2",
        "UPDATE sync_upload_v2 SET data=replace(data,'urbudget-upload/2/','urbudget-upload/3/')",
        "UPDATE sync_execution SET body=x'00'",
        "UPDATE sync_authored SET body=CAST(body||' ' AS BLOB)",
        "UPDATE sync_confirmed_head SET data=json_set(data,'$.format',2)",
        "DELETE FROM sync_confirmed_head",
    ] {
        let (_dir, mut d, b) = Device::new(1)?;
        queue_memos(&mut d.store, &["once"])?;
        let r = d.freeze(&b, true)?;
        let proof = d.store.witness(&r)?;
        assert_eq!(connect(&d.path)?.execute(sql, [])?, 1);
        assert!(d.lib.reserve_history(&d.id, &r, proof).is_err(), "{sql}");
        assert!(d.lib.pending_delivery("test")?.is_none());
        assert!(d.store.pending_request().is_err(), "{sql}");
        assert!(d.store.pending_upload().is_err(), "{sql}");
        assert!(Store::sync_probe(&d.path).is_err(), "{sql}");
        assert_eq!(d.lib.account_state("test")?["nextSequence"], "1");
    }
    Ok(())
}

#[test]
fn invalid_receipts_pin_both_files() -> Check<()> {
    for field in [
        "/editProofs/0",
        "/edits/0/id",
        "/edits/0/ordinal",
        "/acceptedVersion",
        "/operationId",
        "/digest",
        "/accountId",
        "/kind",
        "/sequence",
        "/outcome",
        "/budget/version",
    ] {
        let (_dir, mut d, b) = Device::new(1)?;
        queue_memos(&mut d.store, &["once"])?;
        let req = d.freeze(&b, true)?;
        let slot = d.reserve(&req)?;
        let mut reply = reply(&slot, Some("3"));
        reply["budget"] = json!({"version":"3"});
        *reply.pointer_mut(field).unwrap() = json!("other");
        if field.starts_with("/edit") {
            assert!(d.record(&slot, &reply).is_err());
            assert!(d.lib.pending_delivery("test")?.unwrap().receipt.is_none());
            // Exercise the independent settlement fence on a file written
            // before the catalog validated the evidence itself.
            let mut db = rusqlite::Connection::open(_dir.path().join("library.sqlite3"))?;
            let tx = db.transaction()?;
            let mut old = slot.clone();
            old.receipt = Some(reply.clone());
            old.state = "received".into();
            crate::sync_storage::frozen::receive(&tx, "test", &old)?;
            tx.commit()?;
        } else {
            d.record(&slot, &reply)?;
        }
        assert!(
            d.store
                .settle_history(&d.lib, "test", Some("3"), &reply)
                .is_err(),
            "{field}"
        );
        assert!(d
            .lib
            .complete_delivery("test", &slot.sequence, &slot.digest)
            .is_err());
        assert_eq!(d.store.pending_request()?, Some(req));
        assert_eq!(d.store.sync_binding()?.unwrap(), b);
        assert!(d.store.sync_dirty()?);
    }
    Ok(())
}

#[test]
fn freeze_errors_leave_no_half_record() -> Check<()> {
    let (_dir, mut d, b) = Device::new(1)?;
    queue_memos(&mut d.store, &["retry"])?;
    let bad = d.draft(&b)?;
    let token = d.store.status()?.token;
    let peer = connect(&d.path)?;
    peer.execute_batch("BEGIN IMMEDIATE")?;
    assert!(d.store.freeze_posting(bad, &token).is_err());
    peer.execute_batch("ROLLBACK")?;
    let mut req = d.draft(&b)?;
    let c = &d.store.connection;
    let pages: i64 = c.pragma_query_value(None, "page_count", |r| r.get(0))?;
    c.pragma_update(None, "max_page_count", pages)?;
    req.payload.resize(2 * 1024 * 1024, 17);
    req.manifest["payload"]["length"] = json!(req.payload.len());
    req.manifest["payload"]["sha256"] = json!(format!("{:x}", Sha256::digest(&req.payload)));
    let error = d.store.freeze_posting(req, &token).unwrap_err();
    assert!(error.contains("full"), "{error}");
    assert!(d.store.pending_request()?.is_none());
    assert!(d.lib.pending_delivery("test")?.is_none());
    assert!(d.store.sync_dirty()?);
    d.store
        .connection
        .pragma_update(None, "max_page_count", pages + 1000)?;
    d.deliver(&b, false, "3")
}

const CRASH: &str = "URBUDGET_TEST_DELIVERY_CUT";
const DEVICE: &str = "URBUDGET_TEST_DELIVERY_ID";

// The fixture's remote uses one durable row. A lost reply must probe or
// retry that same operation with identical encrypted bytes and proof order.
fn resume(dir: &Path, id: &str, mode: &str) -> Check<()> {
    let mut d = Device::open(dir, id)?;
    let b = d.store.sync_binding()?.unwrap();
    let grant = (mode == "shared").then(|| eligibility_tests::approval(&b, "editor"));
    let slot = if let Some(slot) = d.lib.pending_delivery("test")? {
        // A recovered account slot identifies the operation. It cannot
        // authorize a new send. A stored terminal receipt only needs settlement.
        if let Some(a) = grant.as_ref().filter(|_| slot.receipt.is_none()) {
            let req = d.store.pending_request()?.ok_or("missing shared request")?;
            ensure(eligibility_tests::reserve(&mut d, &req, a)? == slot)?;
        }
        slot
    } else {
        if d.lib.account_state("test")?["nextSequence"] == "2" {
            d.store.cleanup_history(&d.lib, "op-1")?;
            return Ok(());
        }
        let req = if let Some(r) = d.store.pending_request()? {
            r
        } else {
            let clean = !d.store.sync_dirty()?;
            if clean {
                match mode {
                    "payee" => {
                        eligibility_tests::change(&mut d.store, "payee", "new vendor")?;
                    }
                    "status" => {
                        eligibility_tests::change(&mut d.store, "status", "uncleared")?;
                    }
                    _ => queue_memos(&mut d.store, &["one"])?,
                }
            }
            match &grant {
                Some(a) if clean => eligibility_tests::freeze(&mut d, &b, a)?,
                Some(a) => eligibility_tests::complete(&mut d, &b, a)?,
                None => d.freeze(&b, clean && mode != "checkpoint")?,
            }
        };
        match &grant {
            Some(a) => eligibility_tests::reserve(&mut d, &req, a)?,
            None => d.reserve(&req)?,
        }
    };
    delivery::interrupt("reserved");
    let mut remote = Connection::open(dir.join("remote.db"))?;
    let tx = remote.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS receipts(sequence TEXT PRIMARY KEY, request BLOB, receipt BLOB)")?;
    let mut request = slot.clone();
    request.state = "prepared".into();
    request.receipt = None;
    let bytes = serde_json::to_vec(&request)?;
    let v = match mode {
        "shared" | "status" => Some("4"),
        "gap" => Some("6"),
        "reject" | "cancel" => None,
        _ => Some("3"),
    };
    let mut r = reply(&slot, v);
    if mode == "cancel" {
        r["outcome"] = json!("cancelled");
    }
    if slot.receipt.is_none() {
        tx.execute(
            "INSERT INTO receipts VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
            rusqlite::params![slot.sequence, bytes, serde_json::to_vec(&r)?],
        )?;
        delivery::interrupt("published");
    }
    let (old, raw): (Vec<u8>, Vec<u8>) = tx.query_row(
        "SELECT request,receipt FROM receipts WHERE sequence='1'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(bytes, old);
    let saved: Value = serde_json::from_slice(&raw)?;
    assert_eq!(r, saved);
    tx.commit()?;
    delivery::interrupt("accepted");
    if slot.receipt.is_none() {
        d.record(&slot, &saved)?;
    }
    delivery::interrupt("recorded");
    d.store.settle_history(&d.lib, "test", v, &saved)?;
    d.lib
        .complete_delivery("test", &slot.sequence, &slot.digest)?;
    delivery::interrupt("sequence");
    d.store.cleanup_history(&d.lib, &slot.operation_id)?;
    Ok(())
}

#[test]
#[ignore = "run by crash matrix in its own temporary library"]
fn delivery_child() -> Check<()> {
    let root = std::env::current_dir()?;
    ensure(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("urbudget-confirmed-trial-"),
    )?;
    let mode = std::env::var(CRASH)?;
    let (kind, _) = mode.split_once(':').ok_or("missing phase")?;
    delivery::HOOK.with(|f| {
        f.set(|at| {
            if std::env::var(CRASH).unwrap().split_once(':').unwrap().1 == at {
                std::process::exit(73);
            }
        })
    });
    if kind == "shared" {
        eligibility_tests::open_gate(&root);
    }
    resume(&root, &std::env::var(DEVICE)?, kind)
}

#[test]
fn crash_matrix_resumes_one_operation() -> Check<()> {
    let append = concat!(
        "prepared-request prepared-pair prepared reserve reserved published ",
        "accepted receipt recorded outcomes retired terminal history head ",
        "dirty acknowledged completed sequence cleanup cleaned"
    );
    for (mode, phases) in [
        ("payee", append),
        ("status", append),
        ("shared", append),
        ("append", append),
        ("checkpoint", "prepared checkpoint head acknowledged"),
        (
            "gap",
            "accepted terminal checkpoint head dirty acknowledged sequence",
        ),
        ("reject", "recorded terminal acknowledged sequence"),
        ("cancel", "receipt terminal acknowledged cleanup"),
    ] {
        for phase in phases.split_whitespace() {
            let (root, d, b) = match mode {
                "shared" => {
                    let (root, d, b, _) = eligibility_tests::shared(3, "editor")?;
                    (root, d, b)
                }
                "status" => {
                    let (root, mut d, mut b) = Device::new(1)?;
                    b.base.schema_version = 4;
                    b.remote_version = "3".into();
                    b.acknowledged_local_revision = d
                        .store
                        .receive_actions(&b.base, &d.store.status()?.token, &b, &[], false)?
                        .revision;
                    (root, d, b)
                }
                _ => Device::new(1)?,
            };
            let id = d.id.clone();
            drop(d);
            let output = std::process::Command::new(std::env::current_exe()?)
                .current_dir(root.path())
                .env(CRASH, format!("{mode}:{phase}"))
                .env(DEVICE, &id)
                .args([
                    "--exact",
                    "store::confirmed_trial::cases::delivery::delivery_child",
                    "--ignored",
                    "--nocapture",
                ])
                .output()?;
            assert_eq!(
                output.status.code(),
                Some(73),
                "{mode}:{phase} {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            for _ in 0..2 {
                resume(root.path(), &id, mode)?;
            }
            let mut d = Device::open(root.path(), &id)?;
            let c = &d.store.connection;
            let rejected = matches!(mode, "reject" | "cancel");
            assert_eq!(
                c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))?,
                "ok"
            );
            assert_eq!(c.query_row("SELECT (SELECT count(*) FROM sync_execution)+(SELECT count(*) FROM sync_upload_v2)",[],|r|r.get::<_,i64>(0))?,0);
            assert_eq!(
                c.query_row("SELECT count(*) FROM sync_edit_log", [], |r| r
                    .get::<_, i64>(0))?,
                i64::from(!rejected)
            );
            assert_eq!(
                c.query_row("SELECT count(*) FROM sync_authored", [], |r| r
                    .get::<_, i64>(0))?,
                i64::from(rejected)
            );
            assert_eq!(d.lib.account_state("test")?["nextSequence"], "2");
            assert!(d.lib.pending_delivery("test")?.is_none());
            assert_eq!(
                Connection::open(root.path().join("remote.db"))?.query_row(
                    "SELECT count(*) FROM receipts",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                1
            );
            let saved = d.store.saved_light()?.0;
            match mode {
                "payee" => assert_eq!(saved.transactions[0].payee, "new vendor"),
                "status" => assert_eq!(saved.transactions[0].status, Cleared::Uncleared),
                _ => assert_eq!(saved.transactions[0].memo, "one"),
            }
            if mode == "shared" {
                assert_eq!(
                    saved.transactions[0].extra["importedPayee"],
                    "private-original"
                );
                assert_eq!(d.store.own_record()?.stamp, 5);
            }
            let after = d.store.sync_binding()?.unwrap();
            assert_eq!(d.store.sync_dirty()?, rejected || mode == "gap");
            if rejected {
                assert_eq!(after, b);
            } else if mode == "gap" {
                assert_eq!(after.base, b.base);
                assert_eq!(confirmed::gap(&d.store.connection)?.as_deref(), Some("6"));
                assert!(after.writers.gap.is_some());
            } else {
                assert_eq!(
                    after.remote_version,
                    if matches!(mode, "shared" | "status") {
                        "4"
                    } else {
                        "3"
                    }
                );
                assert_eq!(&after.base, d.store.saved_light()?.0);
            }
        }
    }
    Ok(())
}

#[test]
fn undo_withdrawal_and_later_reversal_do_not_rewrite_a_pin() -> Check<()> {
    for pending in [false, true] {
        let (_dir, mut d, b) = Device::new(1)?;
        let steps = json!([{"method":"saveTransaction","params":{"transaction":{"id":"tx","memo":"mine"},"removeFields":[]}}]);
        let (edit, _) = d.store.edit_steps(
            &d.store.status()?.token,
            serde_json::from_value(steps)?,
            "2026-10",
            None,
            None,
        )?;
        let next = expected(&mut d.store, &b)?;
        let frozen = if pending {
            Some(d.freeze(&b, true)?)
        } else {
            None
        };
        let undo = d.store.history_step(
            &d.store.status()?.token,
            edit.inverse,
            edit.status.revision,
            false,
        )?;
        if let Some(req) = frozen {
            assert_eq!(d.store.pending_request()?.as_ref(), Some(&req));
            let slot = d.reserve(&req)?;
            let r = reply(&slot, Some("3"));
            d.record(&slot, &r)?;
            d.store.settle_history(&d.lib, "test", Some("3"), &r)?;
            d.finish(&slot)?;
            assert_eq!(d.store.sync_binding()?.unwrap(), next);
            assert_eq!(d.store.ordered_publication()?.as_array().unwrap().len(), 1);
            d.deliver(&next, false, "4")?;
        }
        let after = snapshot(&d.path)?.0;
        assert_eq!(after.base, b.base);
        assert_eq!(after.acknowledged_local_revision, undo.status.revision);
        assert_eq!(after.remote_version, if pending { "4" } else { "2" });
    }
    Ok(())
}

#[test]
fn checkpoint_at_bound_and_prefix_cut_are_exact() -> Check<()> {
    let (_dir, mut d, mut b) = Device::new(1)?;
    assert!(d.store.plan_posting()?.is_none());
    receive_batch(
        &mut d.store,
        &mut b,
        (2..2 + confirmed::MAX_STEPS).map(memo).collect(),
    )?;
    queue_memos(&mut d.store, &["new"])?;
    assert!(d.store.plan_posting()?.is_none());
    let next = expected(&mut d.store, &b)?;
    d.deliver(&b, false, &next.remote_version)?;
    let (actual, head) = snapshot(&d.path)?;
    assert_eq!(head.unwrap().steps, 0);
    assert_eq!(actual, next);
    let (_dir, mut d, b) = Device::new(1)?;
    queue_memos(&mut d.store, &vec!["same"; 511])?;
    for n in 511..=513 {
        if n > 511 {
            queue_memos(&mut d.store, &["same"])?;
        }
        let revision = d.store.status()?.revision;
        assert_eq!(
            d.store.publication_cut(revision)?,
            revision - i64::from(n == 513)
        );
        let (cut, actions) = d.store.publication_prefix(&d.store.status()?, &b.base)?;
        assert_eq!(actions.as_array().unwrap().len(), n.min(512));
        assert_eq!(cut, d.store.publication_cut(revision)?);
    }
    let next = expected(&mut d.store, &b)?;
    d.deliver(&b, false, "3")?;
    assert_eq!(d.store.sync_binding()?.unwrap(), next);
    assert!(d.store.sync_dirty()?);
    assert_eq!(d.store.ordered_publication()?.as_array().unwrap().len(), 1);
    let last = expected(&mut d.store, &next)?;
    d.deliver(&next, false, "4")?;
    assert_eq!(snapshot(&d.path)?.0, last);
    Ok(())
}

#[test]
fn later_draft_is_preserved_and_stale_proof_cannot_freeze() -> Check<()> {
    let (_dir, mut d, b) = Device::new(1)?;
    queue_memos(&mut d.store, &["one"])?;
    let stale = d.draft(&b)?;
    let checkpoint = sync::EditorCheckpoint {
        editor_id: "draft".into(),
        epoch: "current".into(),
        process_owner: "test".into(),
        target: json!("tx"),
        baseline: json!("one"),
        draft: json!("typing"),
    };
    d.store.checkpoint_editor(&checkpoint)?;
    assert!(d.store.plan_posting()?.is_none());
    d.store.clear_editor_checkpoint("draft", "current")?;
    assert!(d
        .store
        .freeze_posting(stale, &d.store.status()?.token)
        .is_err());
    let req = d.freeze(&b, false)?;
    d.store.checkpoint_editor(&checkpoint)?;
    let slot = d.reserve(&req)?;
    let r = reply(&slot, Some("3"));
    d.record(&slot, &r)?;
    d.store.settle_history(&d.lib, "test", Some("3"), &r)?;
    d.finish(&slot)?;
    assert_eq!(d.store.editor_checkpoints()?[0].draft, checkpoint.draft);
    Ok(())
}

// The old app owns the sender. Read its committed intent under one
// snapshot and recreate the edit in a separate, temporary library. No
// access to credentials, no second upload and no writes to the sender.
pub(super) fn compare_service(path: &Path, marker: &str) -> Check<()> {
    let reply: Value = serde_json::from_reader(std::io::stdin().lock())?;
    let receipt = reply.get("receipt").unwrap_or(&reply);
    let sequence = receipt["sequence"]
        .as_str()
        .ok_or("missing receipt sequence")?;
    let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = source.unchecked_transaction()?;
    let b = sync::read_binding(&tx)?.ok_or("missing parent")?;
    ensure(b.base.name == format!("Trial {marker}"))?;
    let original = Store::prepared_from(&tx)?.ok_or("no prepared upload")?;
    let (request, after) = original.replace(());
    let mut actions = crate::ordered_edits::through(&tx, request.local_revision)?;
    ensure(actions.len() == 1)?;
    let reference = Store::resolve_upload(&b, json!(actions), true)?;
    ensure(reference.budget() == &after)?;
    drop(tx);
    let account = &b.identity.account_id;
    let installation = request.manifest["installationId"]
        .as_str()
        .ok_or("missing installation")?;
    let root = tempfile::tempdir()?;
    let mut lib = Budgets::load(root.path())?;
    let id = lib.create_owned(Some(account))?;
    lib.ensure_account(account)?;
    let target = lib.database(&id)?;
    drop(lib);
    let library = Connection::open(root.path().join("library.sqlite3"))?;
    ensure(
        library.execute(
            "UPDATE account_sync SET next_sequence=?2,installation_id=?3 WHERE account_id=?1",
            rusqlite::params![account, sequence, installation],
        )? == 1,
    )?;
    drop(library);
    std::fs::create_dir_all(target.parent().unwrap())?;
    let mut s = Store::open(&target)?;
    s.save(&b.base, &s.status()?.token)?;
    s.connection.execute(
        "UPDATE metadata SET revision=?1",
        [b.acknowledged_local_revision],
    )?;
    drop(s);
    let mut s = Store::open(&target)?;
    s.bind_sync(&b)?;
    sync::ensure_action_writer(&s.connection)?;
    drop(s);
    migrate(&target, true)?;
    let mut d = Device::open(root.path(), &id)?;
    let edit = PreparedEdit {
        patch: Patch::diff(&b.base, &after),
        inverse: None,
        authored: actions.pop(),
        candidate: Candidate::Budget(Box::new(after)),
    };
    let status = d
        .store
        .commit_prepared(&d.store.status()?.token, Origin::User, edit)?
        .status;
    ensure(status.revision == request.local_revision)?;
    let draft = d.store.plan_posting()?.ok_or("not a private memo")?;
    ensure(reference.page() == Some(draft.page()))?;
    ensure(
        &d.store
            .freeze_posting(request.clone().replace(draft).0, &status.token)?
            == &request,
    )?;
    let slot = d.reserve(&request)?;
    drop(d);
    let mut d = Device::open(root.path(), &id)?;
    ensure(d.store.pending_request()?.as_ref() == Some(&request))?;
    ensure(d.lib.pending_delivery(account)?.as_ref() == Some(&slot))?;
    d.lib
        .record_delivery_receipt(account, sequence, &slot.digest, receipt)?;
    let version = receipt["acceptedVersion"]
        .as_str()
        .or_else(|| receipt["budget"]["version"].as_str())
        .ok_or("missing accepted version")?;
    d.store
        .settle_history(&d.lib, account, Some(version), receipt)?;
    d.lib.complete_delivery(account, sequence, &slot.digest)?;
    d.store.cleanup_history(&d.lib, &slot.operation_id)?;
    let (verified, h) = snapshot(&d.path)?;
    ensure(
        verified.remote_version == version
            && verified.acknowledged_local_revision == status.revision
            && &verified.base == reference.budget()
            && &verified.writers.confirmed == reference.writers()
            && h.ok_or("missing history")?.steps == 1,
    )?;
    migrate(&d.path, false)?;
    ensure(Store::open(&d.path)?.sync_binding()?.as_ref() == Some(&verified))
}
