//! Only resolved effects cross the wire. Older formats are input or frozen retries.
use super::*;
use serde::Serialize;

#[derive(Debug, PartialEq)]
pub(super) enum Plan {
    Deferred,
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
        let promoted = parent.is_some_and(|h| h.version == version && effects_stream(h));
        if !promoted && bootstrap["effects"] != true {
            // Deployment or enrollment paused. Leave the journal editable and
            // reconsider automatically on the next bootstrap, before freezing.
            return Ok(Self::Deferred);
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
pub(super) fn pack(value: &impl Serialize) -> Result<Vec<u8>> {
    let raw = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if raw.len() as u64 > crypto::MAX_PLAINTEXT {
        return Err("PAYLOAD_TOO_LARGE: The recovery checkpoint exceeds the reader limit.".into());
    }
    crypto::compress(&raw)
}

pub(super) fn encode(
    key: &crypto::Key,
    context: &mut Value,
    budget: &Budget,
    writers: &Writers,
    page: Option<&Value>,
) -> Result<(Vec<u8>, Payload)> {
    crate::format::check_checkpoint(budget, 10)?;
    let full = Checkpoint {
        format: 10,
        budget,
        writers,
    };
    let mut packed = None;
    if let Some(page) = page {
        if let Ok(delta) = pack(&Delta {
            format: 10,
            saves: page,
        }) {
            let mut size = Counter::default();
            serde_json::to_writer(&mut size, &full).map_err(|e| e.to_string())?;
            // Bound a 31-page suffix to <8 MiB. Compare actual sizes on high fan-out.
            if delta.len() + 44 <= 256 * 1024 {
                let small =
                    size.0 <= MAX_CIPHERTEXT * 4 / 5 && delta.len().saturating_mul(8) < size.0;
                if !small {
                    let image = pack(&full)?;
                    check_upload_size(image.len() + 44)?;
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
    let image = match packed {
        Some(image) => image,
        None => pack(&full)?,
    };
    check_upload_size(image.len() + 44)?;
    seal_page(key, context, budget, &image)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn head(version: &str, writer: &str) -> Head {
        serde_json::from_value(json!({"budgetId":"b","incarnation":"i","keyGeneration":"1","version":version,
            "state":"active","updatedSequence":"1","updatedAt":"date","device":"a","deletedAt":null,"retainedUntil":null,
            "payload":{"format":"v2","length":1,"meta":"m","context":{"writer":writer}}})).unwrap()
    }
    #[test]
    fn no_downgrade_after_activation_and_no_new_legacy_uploads() {
        let mut bootstrap =
            json!({"effects":true,"editProofs":1,"editReceipts":1,"actions":false,"live":false});
        let plan = |b: &Value, h: &Head, update| Plan::select(b, Some(h), &h.version, update);
        let promoted = head("2", "effects-base-1");
        let legacy = head("4", "ordered-1");
        assert_eq!(
            Plan::select(&bootstrap, None, "0", false).unwrap(),
            Plan::Checkpoint
        );
        assert_eq!(plan(&bootstrap, &legacy, true).unwrap(), Plan::Checkpoint);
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
        bootstrap["editProofs"] = json!(0);
        assert!(plan(&bootstrap, &promoted, true).is_err());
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
