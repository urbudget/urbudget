//! One publication journal, with a wire representation chosen before freezing.
//! A compatible private snapshot uses the same resolved execution and individual
//! receipts as a checkpoint. A retry always uses its original durable bytes.
use super::*;
use serde::Serialize;

/// A private snapshot cannot represent this budget. Only a positive signal
/// from the server means updating other devices will actually unblock it.
/// Explain the sealed revision, never the latest edit or a different budget.
pub(super) fn format_hold(bootstrap: &Value, budget: &Budget) -> String {
    if bootstrap["waitsForUpdates"] == true {
        return t!("Your changes are saved on this device. They sync once UrBudget is updated on your other devices.");
    }
    if budget.extra.contains_key(urbudget_core::savings::KEY)
        || budget.extra.contains_key(urbudget_core::deposits::KEY)
        || budget.accounts.iter().any(urbudget_core::deposits::is_account)
    {
        return t!("Savings and deposits need a newer sync format. Changes to this budget stay on this device until your account supports it.");
    }
    t!("This budget needs a newer sync format. Changes stay on this device until your account supports it.")
}

#[derive(Debug, PartialEq)]
pub(super) enum Plan {
    Deferred,
    PrivateSnapshot,
    /// Use the oldest safe representation of this exact publication.
    OnDemand,
    Checkpoint,
    Delta,
}

impl Plan {
    pub(super) fn select(
        bootstrap: &Value,
        parent: Option<&Head>,
        version: &str,
        update: bool,
    ) -> Result<Self> {
        if parent.is_some_and(|h| h.payload.as_ref().is_some_and(|p| p.context.get("writer").is_some()) && !effects_stream(h)) {
            return Err("UPDATE_REQUIRED: Unknown stream writer.".into());
        }
        if parent.is_some_and(|h| h.version != version) || (parent.is_none() && version != "0") {
            return Err("CONFLICT: Publication requires the current budget version.".into());
        }
        let promoted = parent.is_some_and(effects_stream);
        if !promoted {
            if parent.is_some_and(|h| h.access.is_some()) {
                return Err("UPDATE_REQUIRED: A shared budget requires a resolved stream.".into());
            }
            if crate::format::COMPATIBILITY_RELEASE || bootstrap["effects"] != true {
                if bootstrap["snapshotEdits"] != 1 || bootstrap["editProofs"] != 1
                    || bootstrap["editReceipts"] != 1
                    // An imported protocol-1 head is already in the v2 catalog.
                    // A real edit can replace it just as a released client would.
                    // Never run background conversion while enrollment is closed.
                    || parent.is_some_and(|h| !h.payload.as_ref().is_some_and(|p| {
                        p.format == "v2" || (p.format == "legacy-v1" && p.context["budgetId"] == h.budget_id)
                    }))
                {
                    return Ok(Self::Deferred);
                }
                // A committed local upgrade can outlive the enrollment window.
                // Never apply one budget's reservation to another or to a restore.
                let reserved = parent.is_some_and(|h| bootstrap["upgradeReservations"].as_array()
                    .is_some_and(|grants| grants.iter().any(|g| g["budgetId"] == h.budget_id
                        && g["incarnation"] == h.incarnation && bootstrap["keyGeneration"] == h.key_generation)));
                return Ok(if (bootstrap["budgetUpgrades"] == 1 || reserved) && update {
                    Self::OnDemand
                } else {
                    Self::PrivateSnapshot
                });
            }
        }
        if bootstrap["editProofs"] != 1 || bootstrap["editReceipts"] != 1 {
            return Err("UPDATE_REQUIRED: The server must support resolved edits and per-edit receipts. Your edits are saved locally.".into());
        }
        let n = urbudget_core::sync_storage::decimal(version)?;
        Ok(if promoted && update && n % 32 != 0 {
            Self::Delta
        } else {
            Self::Checkpoint
        })
    }

    /// Decide on the exact resolved prefix, including for restore. Never
    /// strip new content, relax a stored schema floor, or send a private
    /// checkpoint under a shared key. None leaves the journal untouched.
    pub(super) fn seal(
        &self,
        key: &crypto::Key,
        context: &mut Value,
        budget: &Budget,
        writers: &Writers,
        page: Option<&Value>,
    ) -> Result<Option<(Vec<u8>, Payload)>> {
        match self {
            Self::Deferred => Ok(None),
            Self::PrivateSnapshot | Self::OnDemand => {
                if context.get("writer").is_some() || context["accountId"] == "resource"
                    || page.is_some() || crate::store::HEAVY_EXTRAS.iter().any(|k| budget.extra.contains_key(*k))
                {
                    return Err("Invalid private snapshot inputs.".into());
                }
                if budget.schema_version != crate::format::DEFAULT_BUDGET_SCHEMA
                    || crate::format::needs_newer_schema(budget)
                {
                    if *self == Self::OnDemand {
                        return encode(key, context, budget, writers, None).map(Some);
                    }
                    return Ok(None);
                }
                crate::format::check_checkpoint(budget, 2)?;
                // Released readers consume format and budget. Updated peers
                // can also read writer guards until an older device saves.
                let image = pack(&Checkpoint { format: 2, budget, writers })?;
                seal_page(key, context, budget, &image).map(Some)
            }
            Self::Checkpoint | Self::Delta => encode(key, context, budget, writers, page).map(Some),
        }
    }

    pub(super) fn delta(&self) -> bool {
        matches!(self, Self::Delta)
    }
}

#[derive(Serialize)]
struct Checkpoint<'a> {
    format: u8,
    budget: &'a Budget,
    writers: &'a Writers,
}
#[derive(Serialize)]
struct Delta<'a> {
    format: u8,
    saves: &'a Value,
}

// Count the exact serialized recovery image without constructing a second JSON
// tree. Reserve far more than the gzip stored-block overhead and AEAD framing.
// Above this bound verify the actual compressed image before accepting a delta.
#[derive(Default)]
struct Counter(usize);
impl std::io::Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
// Stream JSON through gzip. Bound *both* sides even when a single string
// dwarfs the buffer or an incompressible checkpoint cannot be uploaded.
struct Limited<W> {
    sink: W,
    left: usize,
    error: &'static str,
}
impl<W: std::io::Write> std::io::Write for Limited<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.left {
            return Err(std::io::Error::other(self.error));
        }
        let written = self.sink.write(bytes)?;
        self.left -= written;
        Ok(written)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.sink.flush()
    }
}

pub(super) fn pack(value: &impl Serialize) -> Result<Vec<u8>> {
    let output = Limited {
        sink: Vec::new(),
        left: MAX_CIPHERTEXT - crypto::FRAME_BYTES,
        error: TOO_LARGE,
    };
    #[cfg(feature = "test-support")]
    urbudget_core::test_support::sync_metrics::count("gzip_passes", 1);
    let input = Limited {
        sink: flate2::write::GzEncoder::new(output, flate2::Compression::default()),
        left: crypto::MAX_PLAINTEXT as usize,
        error: "PAYLOAD_TOO_LARGE: The recovery checkpoint exceeds the reader limit.",
    };
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, input);
    serde_json::to_writer(&mut writer, value).map_err(|e| e.to_string())?;
    let encoder = writer.into_inner().map_err(|e| e.to_string())?.sink;
    encoder
        .finish()
        .map(|out| out.sink)
        .map_err(|e| e.to_string())
}

pub(super) fn encode(
    key: &crypto::Key,
    context: &mut Value,
    budget: &Budget,
    writers: &Writers,
    page: Option<&Value>,
) -> Result<(Vec<u8>, Payload)> {
    #[cfg(feature = "test-support")]
    let _time = urbudget_core::test_support::sync_metrics::span("encode");
    crate::format::check_checkpoint(budget, 10)?;
    let format = 10;
    // A save that says it is from an app after this one, for the sharing checks.
    #[cfg(feature = "test-support")]
    let (format, page) = if std::env::var_os("SYNC_QA_NEWER").is_some() { (99, None) } else { (format, page) };
    let full = Checkpoint {
        format,
        budget,
        writers,
    };
    let mut packed = None;
    if let Some(page) = page {
        let saves = Delta {
            format: 10,
            saves: page,
        };
        if let Ok(delta) = pack(&saves) {
            let mut size = Counter::default();
            serde_json::to_writer(&mut size, &full).map_err(|e| e.to_string())?;
            #[cfg(feature = "test-support")]
            urbudget_core::test_support::sync_metrics::count("wire_checkpoint_bytes", size.0);
            // Bound a 31-page suffix to <8 MiB. Compare actual sizes on high fan-out.
            if delta.len() + crypto::FRAME_BYTES <= 256 * 1024 && sharing::limits::page_fits(context, &saves) {
                let small =
                    size.0 <= MAX_CIPHERTEXT * 4 / 5 && delta.len().saturating_mul(8) < size.0;
                if !small {
                    let image = pack(&full)?;
                    check_upload_size(image.len() + crypto::FRAME_BYTES)?;
                    packed = Some(image);
                }
                if packed
                    .as_ref()
                    .is_none_or(|image| delta.len() < image.len())
                {
                    context["writer"] = json!("effects-1");
                    return seal_page(key, context, budget, &delta);
                }
            }
        }
    }
    context["writer"] = json!("effects-base-1");
    sharing::limits::check_whole(context, &full)?;
    let image = match packed {
        Some(image) => image,
        None => pack(&full)?,
    };
    check_upload_size(image.len() + crypto::FRAME_BYTES)?;
    seal_page(key, context, budget, &image)
}

#[cfg(feature = "test-support")]
pub mod memo_comparison;

#[cfg(test)]
mod tests {
    use super::*;
    fn head(version: &str, writer: &str) -> Head {
        serde_json::from_value(json!({"budgetId":"b","incarnation":"i","keyGeneration":"1","version":version,
            "state":"active","updatedSequence":"1","updatedAt":"date","device":"a","deletedAt":null,"retainedUntil":null,
            "payload":{"format":"v2","length":1,"meta":"m","context":{"writer":writer}}})).unwrap()
    }
    #[test]
    fn current_reader_matches_the_compatible_reader_and_rejects_future_content() {
        let mut b = urbudget_core::test_support::sample();
        let mut row = urbudget_core::test_support::purchase();
        row.extra
            .insert("unknown".into(), json!({"array":[0,"string",null]}));
        b.transactions.push(row);
        let image = json!({"format":10,"budget":b,"writers":{}});
        let context = json!({"accountId":"a","budgetId":"b","keyGeneration":"1","incarnation":"i",
            "writer":"effects-base-1","operationId":"op","parentVersion":"2"});
        let key = [3; 32];
        let mut cases = vec![image.clone(); 5];
        cases[1]["format"] = json!(11);
        cases[2]["budget"]["schemaVersion"] = json!(u64::MAX);
        cases[3]["writers"] = Value::Null;
        cases[4]["budget"]["transactions"][0]["amount"] = json!("invalid");
        for (n, image) in cases.into_iter().enumerate() {
            // Pre-streaming checkpoint producer.
            let old = crypto::compress(&serde_json::to_vec(&image).unwrap()).unwrap();
            let (bytes, payload) = seal_page(&key, &context, &b, &old).unwrap();
            let mut target = head("3", "none");
            target.payload = Some(payload);
            let compatible = decode_checkpoint(&target, image);
            let current = decrypt(&key, "a", &target, &bytes);
            assert_eq!(current, compatible);
            assert_eq!(current.is_ok(), n == 0);
            if (1..=3).contains(&n) {
                assert!(current.unwrap_err().starts_with("UPDATE_REQUIRED:"));
            }
        }
    }

    #[test]
    fn streaming_limits_accept_exactly_the_bound_and_never_partially_write_an_overrun() {
        use std::io::Write;
        let mut limit = Limited {
            sink: Vec::new(),
            left: 4,
            error: TOO_LARGE,
        };
        limit.write_all(b"abc").unwrap();
        assert!(limit.write_all(b"de").is_err());
        limit.write_all(b"d").unwrap();
        assert_eq!(limit.sink, b"abcd");
        assert!(limit
            .write_all(b"x")
            .unwrap_err()
            .to_string()
            .starts_with("PAYLOAD_TOO_LARGE"));
    }

    #[test]
    fn private_snapshots_require_receipts_and_never_downgrade_a_promoted_budget() {
        let mut bootstrap =
            json!({"effects":true,"editProofs":1,"editReceipts":1,"live":false});
        let plan = |b: &Value, h: &Head, update| Plan::select(b, Some(h), &h.version, update);
        let promoted = head("2", "effects-base-1");
        assert!(plan(&bootstrap, &head("4", "ordered-1"), true).is_err());
        let mut legacy = head("4", "snapshot");
        legacy.payload.as_mut().unwrap().context.as_object_mut().unwrap().remove("writer");
        let initial = if crate::format::COMPATIBILITY_RELEASE { Plan::Deferred } else { Plan::Checkpoint };
        assert_eq!(Plan::select(&bootstrap, None, "0", false).unwrap(), initial);
        assert_eq!(plan(&bootstrap, &legacy, true).unwrap(), initial);
        assert_eq!(plan(&bootstrap, &promoted, true).unwrap(), Plan::Delta);
        assert_eq!(
            plan(&bootstrap, &promoted, false).unwrap(),
            Plan::Checkpoint
        );
        assert_eq!(
            plan(&bootstrap, &head("32", "effects-1"), true).unwrap(),
            Plan::Checkpoint
        );
        bootstrap["effects"] = json!(false);
        assert_eq!(plan(&bootstrap, &promoted, true).unwrap(), Plan::Delta);
        assert_eq!(plan(&bootstrap, &legacy, true).unwrap(), Plan::Deferred);
        bootstrap["snapshotEdits"] = json!(1);
        assert_eq!(plan(&bootstrap, &legacy, true).unwrap(), Plan::PrivateSnapshot);
        assert_eq!(plan(&bootstrap, &legacy, false).unwrap(), Plan::PrivateSnapshot);
        assert_eq!(Plan::select(&bootstrap, None, "0", false).unwrap(), Plan::PrivateSnapshot);
        assert!(Plan::select(&bootstrap, Some(&promoted), "1", true).is_err());
        assert_eq!(plan(&bootstrap, &promoted, false).unwrap(), Plan::Checkpoint);
        for key in ["snapshotEdits", "editProofs", "editReceipts"] {
            let mut older = bootstrap.clone();
            older[key] = json!(0);
            assert_eq!(plan(&older, &legacy, true).unwrap(), Plan::Deferred);
        }
        legacy.payload.as_mut().unwrap().format = "legacy-v1".into();
        assert_eq!(plan(&bootstrap, &legacy, true).unwrap(), Plan::Deferred);
        legacy.payload.as_mut().unwrap().context["budgetId"] = json!(legacy.budget_id);
        assert_eq!(plan(&bootstrap, &legacy, true).unwrap(), Plan::PrivateSnapshot);
        bootstrap["editProofs"] = json!(0);
        assert!(plan(&bootstrap, &promoted, true).is_err());
    }
    #[test]
    fn private_snapshot_is_readable_and_cannot_drop_new_content() {
        let mut budget = urbudget_core::test_support::sample();
        budget.schema_version = 2;
        let key = [3; 32];
        let context = json!({"format":"v2","accountId":"a","budgetId":"b","keyGeneration":"1",
            "incarnation":"i","operationId":"op","parentVersion":"2"});
        let seal = |b: &Budget, mut c: Value| {
            Plan::PrivateSnapshot.seal(&key, &mut c, b, &Writers::new(), None)
        };
        let (bytes, payload) = seal(&budget, context.clone()).unwrap().unwrap();
        assert_eq!(payload.context, context);
        let mut target = head("3", "none");
        target.payload = Some(payload);
        assert_eq!(decrypt(&key, "a", &target, &bytes).unwrap().0, budget);
        let mut shared = context.clone();
        shared["accountId"] = json!("resource");
        assert!(seal(&budget, shared).is_err());
        for schema in 3..=5 {
            budget.schema_version = schema;
            assert!(seal(&budget, context.clone()).unwrap().is_none());
        }
        budget.schema_version = 2;
        budget.accounts[0].extra.insert("confirmReconciledChanges".into(), json!(true));
        assert!(seal(&budget, context.clone()).unwrap().is_none());
        budget.extra.insert(crate::store::HEAVY_EXTRAS[0].into(), json!([1]));
        assert!(seal(&budget, context).is_err());
    }

    #[test]
    fn only_one_representation_is_emitted_and_checkpoint_size_counts_escaped_text() {
        let mut b = urbudget_core::test_support::sample();
        b.extra.insert("future".into(), json!("\"".repeat(5000)));
        let writers = Writers::new();
        let full = Checkpoint {
            format: 10,
            budget: &b,
            writers: &writers,
        };
        let mut counter = Counter::default();
        serde_json::to_writer(&mut counter, &full).unwrap();
        assert_eq!(counter.0, serde_json::to_vec(&full).unwrap().len());
        let key = [1; 32];
        for page in [None, Some(json!([{"id":"one","groups":[]}]))] {
            let mut context = json!({"accountId":"a","budgetId":"b","keyGeneration":"1","incarnation":"i","operationId":"op","parentVersion":"2"});
            let (bytes, payload) = encode(&key, &mut context, &b, &writers, page.as_ref()).unwrap();
            assert_eq!(
                payload.context["writer"],
                if page.is_some() {
                    "effects-1"
                } else {
                    "effects-base-1"
                }
            );
            let mut target = head("3", "none");
            target.payload = Some(payload);
            let opened = open_page(&key, "a", &target, &bytes).unwrap();
            assert_eq!(opened.get("saves"), page.as_ref());
            assert_eq!(opened.get("budget").is_some(), page.is_none());
        }
    }
}
