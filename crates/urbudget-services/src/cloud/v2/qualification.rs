//! Opt-in. Run individually in a fresh process for resident memory comparisons.
use super::*;
use urbudget_core::test_support::{purchase, sample};

fn context() -> Value {
    json!({"format":"v2","accountId":"account","budgetId":"b",
        "incarnation":"i","keyGeneration":"7","parentVersion":"31","operationId":"op"})
}

fn round_trip(budget: &Budget) -> usize {
    let mut context = context();
    let key = [7; 32];
    let (bytes, payload) =
        publish::encode(&key, &mut context, budget, &Writers::new(), None).unwrap();
    assert_eq!(context["writer"], "effects-base-1");
    let head: Head = serde_json::from_value(json!({
        "budgetId":"b","incarnation":"i","keyGeneration":"7","version":"32",
        "state":"active","payload":payload,"updatedSequence":"32","updatedAt":"now","device":"peer"
    }))
    .unwrap();
    let (decoded, writers) = decrypt(&key, "account", &head, &bytes).unwrap();
    assert!(budget == &decoded);
    assert_eq!(writers, json!({}));
    eprintln!(
        "{} transactions, {} encrypted bytes",
        budget.transactions.len(),
        bytes.len()
    );
    bytes.len()
}

#[test]
#[ignore = "large synthetic register"]
fn checkpoint_register_100k() {
    let mut budget = sample();
    for n in 0..100_000 {
        let mut row = purchase();
        row.id = format!("purchase-{n}");
        row.payee = format!("Merchant {}", n % 123);
        budget.transactions.push(row);
    }
    round_trip(&budget);
}

#[test]
#[ignore = "incompressible checkpoint close to the upload limit"]
fn checkpoint_near_limit() {
    let mut budget = sample();
    // Independent deterministic test data in each memo, below the per-row bound.
    let mut state = 7_u64;
    let mut append = |budget: &mut Budget| {
        let mut data = [0; 3072];
        for chunk in data.chunks_exact_mut(8) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            chunk.copy_from_slice(&state.to_le_bytes());
        }
        let mut row = purchase();
        row.id = format!("purchase-{}", budget.transactions.len());
        row.memo = BASE64.encode(data);
        budget.transactions.push(row);
    };
    for _ in 0..16_930 {
        append(&mut budget);
    }
    let length = round_trip(&budget);
    assert!((49 * 1024 * 1024..=MAX_CIPHERTEXT).contains(&length));
    for _ in 0..600 {
        append(&mut budget);
    }
    // A tiny delta must not strand a budget that can't make its recovery image.
    let err = publish::encode(
        &[7; 32],
        &mut context(),
        &budget,
        &Writers::new(),
        Some(&json!([])),
    )
    .unwrap_err();
    assert!(err.starts_with("PAYLOAD_TOO_LARGE"), "{err}");
}
