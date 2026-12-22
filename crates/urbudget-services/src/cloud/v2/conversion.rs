//! Re-encrypt an authenticated legacy checkpoint without opening a local file,
//! restoring trash, manufacturing an edit or dropping unknown fields.
use super::*;

fn convert(
    key: &crypto::Key,
    account: &str,
    head: &Head,
    operation: &str,
    bytes: &[u8],
) -> Result<(Vec<u8>, Payload)> {
    if !head
        .payload
        .as_ref()
        .is_some_and(|p| p.format == "legacy-v1" && p.context["budgetId"] == head.budget_id)
    {
        return Err("Missing legacy checkpoint.".into());
    }
    let original = open_page(key, account, head, bytes)?;
    let (budget, owners) = decode_checkpoint(head, original.clone())?;
    let writers: Writers = if owners.is_null() {
        Writers::new()
    } else {
        serde_json::from_value(owners).map_err(|e| e.to_string())?
    };
    let context = json!({"format":"v2","accountId":account,"keyGeneration":head.key_generation,"budgetId":head.budget_id,
        "incarnation":head.incarnation,"operationId":operation,"parentVersion":head.version,"writer":"effects-base-1"});
    #[derive(serde::Serialize)]
    struct Image<'a> {
        format: u8,
        budget: &'a Value,
        writers: &'a Writers,
    }
    let packed = publish::pack(&Image {
        format: 10,
        budget: &original["budget"],
        writers: &writers,
    })?;
    let (bytes, payload) = seal_page(key, &context, &budget, &packed)?;
    let target = Head {
        payload: Some(payload.clone()),
        ..head.clone()
    };
    let check = open_page(key, account, &target, &bytes)?;
    if check["budget"] != original["budget"]
        || check["writers"] != json!(writers)
        || decode_checkpoint(&target, check)?.0 != budget
    {
        return Err("Legacy conversion failed verification. Original retained.".into());
    }
    Ok((bytes, payload))
}

async fn one(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    head: &Head,
) -> Result<()> {
    if publish::Plan::select(bootstrap, Some(head), &head.version, false)?
        == publish::Plan::Deferred
    {
        return Ok(());
    }
    let (_, source) = transport.page(bootstrap, head, None).await?;
    let operation = budgets::new_id();
    let (bytes, payload) = convert(key, account, head, &operation, &source)?;
    let manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":operation,
        "kind":"convertLegacy","keyGeneration":head.key_generation,"catalogEpoch":bootstrap["catalogEpoch"],
        "budgetId":head.budget_id,"incarnation":head.incarnation,"expectedVersion":head.version,"payload":payload});
    let digest = hash(canonical(&manifest).as_bytes());
    library.lock().prepare_delivery(
        account,
        &operation,
        None,
        &manifest,
        &bytes,
        &payload.meta,
        &digest,
    )?;
    let receipt = deliver(transport, db, library, account)
        .await?
        .ok_or("Missing conversion receipt.")?;
    if receipt["code"] == "conflict" {
        return Ok(());
    } // Another device won. Reconcile on the next pass.
    accepted(&receipt)?;
    let updated: Head =
        serde_json::from_value(receipt["budget"].clone()).map_err(|e| e.to_string())?;
    if updated.budget_id != head.budget_id
        || updated.incarnation != head.incarnation
        || updated.key_generation != head.key_generation
        || updated.state != head.state
        || updated.deleted_at != head.deleted_at
        || updated.retained_until != head.retained_until
        || updated.legacy != head.legacy
        || updated.payload.as_ref() != Some(&payload)
        || updated.version != (urbudget_core::sync_storage::decimal(&head.version)? + 1).to_string()
    {
        return Err("Unexpected conversion receipt.".into());
    }
    observe(library, account, bootstrap, Some(key), &updated)?;
    Ok(())
}

pub(super) async fn run(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
) -> Result<()> {
    let cached = library.lock().catalog_heads(account)?;
    let mut error = None;
    for row in cached {
        if row.metadata["payload"]["format"] != "legacy-v1"
            || row.metadata["keyGeneration"] != bootstrap["keyGeneration"]
        {
            continue;
        }
        let head: Head = serde_json::from_value(row.metadata).map_err(|e| e.to_string())?;
        if !matches!(head.state.as_str(), "active" | "trashed") {
            continue;
        }
        if let Err(e) = one(transport, db, library, account, bootstrap, key, &head).await {
            if installation_replaced(&e)
                || rate_limited(&e)
                || library.lock().pending_delivery(account)?.is_some()
            {
                return Err(e);
            }
            error.get_or_insert(e);
        }
    }
    error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversion_authenticates_and_preserves_unrecognized_properties() {
        let key = [1; 32];
        let mut original = json!(urbudget_core::test_support::sample());
        original["futureExtension"] = json!({"data":[false,null,{"value":77}]});
        let source = publish::pack(&json!({"format":1,"budget":original})).unwrap();
        let bytes = crypto::seal(&key, b"urbudget:budget:abc", &source).unwrap();
        let h:Head=serde_json::from_value(json!({"budgetId":"abc","incarnation":"i","keyGeneration":"3","version":"10",
            "state":"trashed","updatedSequence":"9","updatedAt":"date","device":"original","deletedAt":"a","retainedUntil":"z",
            "payload":{"format":"legacy-v1","length":bytes.len(),"meta":"m","context":{"budgetId":"abc"}}})).unwrap();
        let (output, payload) = convert(&key, "account", &h, "op", &bytes).unwrap();
        let updated = Head {
            payload: Some(payload),
            ..h.clone()
        };
        assert_eq!(
            open_page(&key, "account", &updated, &output).unwrap()["budget"],
            original
        );
        assert!(convert(&[2; 32], "account", &h, "op", &bytes).is_err());
        let mut corrupt = bytes.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(convert(&key, "account", &h, "op", &corrupt).is_err());
    }
}
