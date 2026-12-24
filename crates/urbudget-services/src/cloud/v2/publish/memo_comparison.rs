//! Inspect a single real sealed request without sealing or sending another.
//! The oracle deliberately materializes the checkpoint for an exact byte
//! comparison, independently of the streaming size counter in production.
use super::*;
use urbudget_core::{sync_storage::Publication, test_support::MemoComparison};

pub(in crate::cloud::v2) fn verify(
    key: &crypto::Key,
    context: &Value,
    bytes: &[u8],
    proof: &Value,
    check: MemoComparison,
    delta: bool,
) -> Result<()> {
    verify_for(key, key, context, bytes, proof, &check, delta)
}

pub(in crate::cloud::v2) fn verify_for(
    key: &crypto::Key,
    seals: &crypto::Key,
    context: &Value,
    bytes: &[u8],
    proof: &Value,
    check: &MemoComparison,
    delta: bool,
) -> Result<()> {
    let _time = urbudget_core::test_support::sync_metrics::span("wire_comparison");
    let expected = edit_proof(
        key,
        &string(context, "budgetId")?,
        &string(context, "incarnation")?,
        &check.action,
    );
    if proof != &expected {
        return Err("Different memo edit proof.".into());
    }
    let full = Checkpoint {
        format: 10,
        budget: &check.budget,
        writers: &check.writers,
    };
    let change = Delta {
        format: 10,
        saves: &check.page,
    };
    let full_bytes = serde_json::to_vec(&full).map_err(|e| e.to_string())?;
    let use_delta = if delta {
        let size = pack(&change)?.len();
        size + crypto::FRAME_BYTES <= 256 * 1024
            && ((full_bytes.len() <= MAX_CIPHERTEXT * 4 / 5 && size * 8 < full_bytes.len())
                || size < pack(&full)?.len())
    } else {
        false
    };
    let (writer, expected) = if use_delta {
        (
            "effects-1",
            serde_json::to_vec(&change).map_err(|e| e.to_string())?,
        )
    } else {
        ("effects-base-1", full_bytes)
    };
    let packed = crypto::open(
        &*sharing::purpose(seals, context, false)?,
        &aad(context, false),
        bytes,
    )?;
    if context["writer"] != writer || crypto::decompress(&packed)? != expected {
        return Err("Different memo checkpoint decision or plaintext.".into());
    }
    Ok(())
}

/// Exercise the shipping plan, proof and encoder in an isolated allocation test.
pub fn profile(
    version: &str,
    action: &Value,
    reference: &Publication<'_>,
    check: MemoComparison,
) -> Result<String> {
    let key = [7; 32];
    let head: Head = serde_json::from_value(json!({"budgetId":"b","incarnation":"i","keyGeneration":"1","version":version,
        "state":"active","updatedSequence":"1","updatedAt":"date","device":"a","deletedAt":null,"retainedUntil":null,
        "payload":{"format":"v2","length":1,"meta":"m","context":{"writer":"effects-1"}}})).map_err(|e| e.to_string())?;
    let plan = Plan::select(
        &json!({"effects":true,"editProofs":1,"editReceipts":1}),
        Some(&head),
        version,
        true,
    )?;
    let mut context = json!({"format":"v2","accountId":"a","keyGeneration":"1","budgetId":"b","incarnation":"i","operationId":"op","parentVersion":version});
    let proof = json!(edit_proof(&key, "b", "i", action));
    let (budget, writers) = reference.wire();
    let (bytes, _) = encode(&key, &mut context, budget, writers, reference.page())?;
    verify(&key, &context, &bytes, &proof, check, plan.delta())?;
    string(&context, "writer")
}
