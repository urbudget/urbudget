//! Account secrets are always encrypted with the existing recovery/unlock key.
//! Resource keys live only for the operation that needs them.
use super::*;
use hpke::{
    aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256 as Kem, Deserializable,
    Kem as _, OpModeR, OpModeS, Serializable,
};
use urbudget_sync_transport::Access;
use zeroize::Zeroizing;

type Secret = Zeroizing<crypto::Key>;
type Public = <Kem as hpke::Kem>::PublicKey;
const BAD_KEY: &str = "SHARING_KEY: Unable to authenticate the resource key.";
const INFO: &[u8] = b"urbudget/resource-envelope/1";
pub(super) struct Keys {
    id: String,
    private: <Kem as hpke::Kem>::PrivateKey,
    pub(super) proof: Secret,
}

fn public_key(raw: &str) -> Result<Public> {
    Public::from_bytes(&BASE64.decode(raw).map_err(|_| BAD_KEY)?).map_err(|_| BAD_KEY.into())
}
fn bundle_aad(b: &Value, id: &str) -> Vec<u8> {
    canonical(&json!([
        "urbudget/account-keys/1",
        b["accountId"],
        b["keyGeneration"],
        id
    ]))
    .into_bytes()
}
fn provision(key: &crypto::Key, b: &Value) -> Result<Value> {
    let (private, public) = Kem::gen_keypair();
    let id = budgets::new_id();
    let mut raw = Zeroizing::new(private.to_bytes().to_vec());
    raw.extend_from_slice(&*Zeroizing::new(crypto::random::<32>()?));
    let bundle = crypto::seal(key, &bundle_aad(b, &id), &raw)?;
    Ok(
        json!({"keyId":id,"publicKey":BASE64.encode(public.to_bytes()),"bundle":BASE64.encode(bundle)}),
    )
}
pub(super) async fn ensure(
    transport: &Transport<'_>,
    b: &mut Value,
    key: &crypto::Key,
) -> Result<()> {
    if b["sharing"] != true || b["sharingKey"].is_object() {
        return Ok(());
    }
    let proposal = provision(key, b)?;
    let response: Value = transport
        .response(
            transport
                .scoped(Method::POST, "/sharing/keys", b)?
                .json(&proposal),
        )
        .await?
        .json()
        .await
        .map_err(|_| BAD_KEY)?;
    // A racing device can win provision-once. Always verify the committed bundle.
    b["sharingKey"] = response["key"].clone();
    Keys::open(key, b)?;
    Ok(())
}
impl Keys {
    pub(super) fn open(key: &crypto::Key, b: &Value) -> Result<Self> {
        let bundle = &b["sharingKey"];
        let id = string(bundle, "keyId")?;
        let encrypted = BASE64
            .decode(string(bundle, "bundle")?)
            .map_err(|_| BAD_KEY)?;
        let raw = Zeroizing::new(
            crypto::open(key, &bundle_aad(b, &id), &encrypted).map_err(|_| BAD_KEY)?,
        );
        if raw.len() != 64 {
            return Err(BAD_KEY.into());
        }
        let private =
            <Kem as hpke::Kem>::PrivateKey::from_bytes(&raw[..32]).map_err(|_| BAD_KEY)?;
        if BASE64.encode(Kem::sk_to_pk(&private).to_bytes()) != bundle["publicKey"] {
            return Err(BAD_KEY.into());
        }
        Ok(Self {
            id,
            private,
            proof: Zeroizing::new(raw[32..].try_into().map_err(|_| BAD_KEY)?),
        })
    }
    fn wrap(&self, uid: &str, epoch: u64, reader: &Value, key: &crypto::Key) -> Result<Value> {
        let grant = string(reader, "grantId")?;
        let recipient = string(reader, "keyId")?;
        let aad = canonical(&json!([
            uid,
            epoch,
            self.id,
            string(reader, "accountId")?,
            recipient,
            grant
        ]));
        let pk = public_key(&string(reader, "publicKey")?)?;
        let sender = OpModeS::Auth((self.private.clone(), Kem::sk_to_pk(&self.private)));
        let (enc, cipher) = hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, Kem>(
            &sender,
            &pk,
            INFO,
            key,
            aad.as_bytes(),
        )
        .map_err(|_| BAD_KEY)?;
        let mut sealed = enc.to_bytes().to_vec();
        sealed.extend_from_slice(&cipher);
        Ok(json!({"grant":grant,"keyId":recipient,"sealed":BASE64.encode(sealed)}))
    }
    fn unwrap(&self, uid: &str, a: &Access, account: &str) -> Result<Secret> {
        if self.id != a.key_id || a.epoch == 0 {
            return Err(BAD_KEY.into());
        }
        let raw = BASE64.decode(&a.sealed).map_err(|_| BAD_KEY)?;
        if raw.len() != 80 {
            return Err(BAD_KEY.into());
        }
        let enc = <Kem as hpke::Kem>::EncappedKey::from_bytes(&raw[..32]).map_err(|_| BAD_KEY)?;
        let aad = canonical(&json!([
            uid,
            a.epoch,
            a.owner_key,
            account,
            a.key_id,
            a.grant
        ]));
        let sender = OpModeR::Auth(public_key(&a.owner_public)?);
        let bytes = Zeroizing::new(
            hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, Kem>(
                &sender,
                &self.private,
                &enc,
                INFO,
                &raw[32..],
                aad.as_bytes(),
            )
            .map_err(|_| BAD_KEY)?,
        );
        Ok(Zeroizing::new(
            bytes.as_slice().try_into().map_err(|_| BAD_KEY)?,
        ))
    }
}

pub(super) fn content(key: &crypto::Key, b: &Value, h: &Head) -> Result<Secret> {
    match &h.access {
        None => Ok(Zeroizing::new(*key)),
        Some(a) => Keys::open(key, b)?.unwrap(
            h.budget_uid.as_deref().ok_or(BAD_KEY)?,
            a,
            &string(b, "accountId")?,
        ),
    }
}
pub(super) fn purpose(key: &crypto::Key, context: &Value, meta: bool) -> Result<Secret> {
    let mut out = Zeroizing::new(*key);
    if context["accountId"] == "resource" {
        hkdf::Hkdf::<Sha256>::new(Some(b"urbudget/resource/1"), key)
            .expand(if meta { b"metadata" } else { b"content" }, out.as_mut())
            .map_err(|_| BAD_KEY)?;
    }
    Ok(out)
}
pub(super) fn scope(h: &Head) -> Result<Value> {
    let a = h.access.as_ref().ok_or(BAD_KEY)?;
    Ok(
        json!({"uid":h.budget_uid.as_deref().ok_or(BAD_KEY)?,"epoch":a.epoch,"grant":a.grant,"roster":a.roster,"writeRevision":a.write_revision}),
    )
}
pub(super) fn context(c: &mut Value, uid: &str, epoch: u64) {
    c["accountId"] = json!("resource");
    c["budgetId"] = json!(uid);
    c["keyGeneration"] = json!(epoch.to_string());
}
pub(super) fn matches(c: &Value, h: &Head, account: &str) -> bool {
    c["incarnation"] == h.incarnation
        && if let Some(a) = &h.access {
            c["accountId"] == "resource"
                && c["keyGeneration"] == a.epoch.to_string()
                && h.budget_uid
                    .as_ref()
                    .is_some_and(|uid| c["budgetId"] == *uid)
        } else {
            c["accountId"] == account
                && c["keyGeneration"] == h.key_generation
                && c["budgetId"] == h.budget_id
        }
}

// The same allow-list applies to imports, key changes and normal saves.
// Anything unfamiliar remains in the account's sealed private snapshot.
// Never pass a raw authored action, before-image or connector material to a peer.
pub(super) fn ledger(source: &Budget) -> std::borrow::Cow<'_, Budget> {
    use std::borrow::Cow;
    fn private(key: &str) -> bool {
        matches!(
            key,
            "simplefin"
                | "bankImportRows"
                | "importAudit"
                | "sourceExport"
                | "raw"
                | "attachment"
                | "credentials"
                | "token"
                | "secret"
                | "accessToken"
                | "draft"
                | "smsImportedMessageIds"
        )
    }
    fn allowed(key: &str) -> bool {
        matches!(
            key,
            "receivables"
                | "reimbursementDeposit"
                | "loanAccountIds"
                | "loanPeriods"
                | "payoffPlan"
                | "linesOfCredit"
                | "periodAdjustments"
                | "sourceLegGeneration"
                | "transferLegGeneration"
                | "expectedIncomeChanges"
                | "categoryGroups"
                | "groupOrder"
                | "categoryOrder"
                | "dateFormat"
                | "numberFormat"
                | "createdAt"
                | "goal"
                | "flagNames"
                | "flag"
                | "hidden"
                | "hiddenUntil"
                | "accountType"
                | "onBudget"
                | "closed"
                | "paymentAccountId"
                | "creditLimit"
                | "startingBalance"
                | "unassigned"
                | "payday"
                | "note"
                | "payees"
                | "payeeRules"
                | "scheduledTransactions"
                | "schedules"
                | "scheduledSubtransactions"
                | "scheduledDate"
                | "scheduleId"
                | "transferAccountId"
                | "transferStatus"
                | "parentId"
                | "legId"
                | "loans"
                | "loanAllocations"
                | "loanCharge"
                | "loanInterest"
                | "loanPauseReason"
                | "investments"
                | "investment"
                | "targetChanges"
                | "approved"
                | "memo"
                | "moneyMoves"
                | "expectedIncome"
                | "reimburses"
                | "forecastEveryday"
                | "forecastTreatment"
                | "keepCategory"
                | "netWorth"
                | "payee"
                | "parentPayee"
                | "subcategoryId"
                | "subcategories"
                | "confirmReconciledChanges"
                | "calculationAsOfDate"
                | "calculationAsOfMonth"
        )
    }
    fn clean(value: &Value) -> bool {
        match value {
            Value::Object(m) => m.iter().all(|(k, v)| !private(k) && clean(v)),
            Value::Array(rows) => rows.iter().all(clean),
            _ => true,
        }
    }
    fn public(m: &serde_json::Map<String, Value>) -> bool {
        m.iter().all(|(k, v)| allowed(k) && clean(v))
    }
    // Most saves already contain only ledger fields. In that case we can
    // publish the verified view directly without copying every transaction.
    if public(&source.extra)
        && source.accounts.iter().all(|a| public(&a.extra))
        && source.categories.iter().all(|c| public(&c.extra))
        && source.assignments.iter().all(|a| public(&a.extra))
        && source
            .transactions
            .iter()
            .all(|t| public(&t.extra) && t.splits.iter().all(|s| public(&s.extra)))
    {
        return Cow::Borrowed(source);
    }
    fn strip_secrets(value: &mut Value) {
        match value {
            Value::Object(m) => m.retain(|k, v| {
                if private(k) {
                    return false;
                }
                strip_secrets(v);
                true
            }),
            Value::Array(rows) => rows.iter_mut().for_each(strip_secrets),
            _ => {}
        }
    }
    let retain = |k: &String, v: &mut Value| {
        strip_secrets(v);
        allowed(k)
    };
    let mut budget = source.clone();
    budget.extra.retain(retain);
    for a in &mut budget.accounts {
        a.extra.retain(retain)
    }
    for c in &mut budget.categories {
        c.extra.retain(retain)
    }
    for a in &mut budget.assignments {
        a.extra.retain(retain)
    }
    for t in &mut budget.transactions {
        if !public(&t.extra) {
            t.extra.retain(retain);
        }
        for s in &mut t.splits {
            if !public(&s.extra) {
                s.extra.retain(retain);
            }
        }
    }
    Cow::Owned(budget)
}
// One resolved group contains only final values. A batch can contain
// intermediate import metadata even if the last edit removes it. In that
// case send the checked public checkpoint with the same ordered receipts.
pub(super) fn delta<'a>(
    base: &Budget,
    candidate: &Budget,
    public: &Budget,
    page: Option<&'a Value>,
) -> Option<&'a Value> {
    let page = page?;
    let [save] = page.as_array()?.as_slice() else {
        return None;
    };
    let [group] = save["groups"].as_array()?.as_slice() else {
        return None;
    };
    (group["reason"].is_null()
        && std::ptr::eq(candidate, public)
        && matches!(ledger(base), std::borrow::Cow::Borrowed(_)))
    .then_some(page)
}
pub(super) fn archive(
    library: &Library,
    account: &str,
    key: &crypto::Key,
    uid: &str,
    budget: &Budget,
) -> Result<()> {
    let raw = serde_json::to_vec(budget).map_err(|e| e.to_string())?;
    let sealed = crypto::seal(
        key,
        canonical(&json!(["private", account, uid])).as_bytes(),
        &crypto::compress(&raw)?,
    )?;
    library.lock().archive_private(account, uid, &sealed)
}
async fn query(transport: &Transport<'_>, b: &Value, path: &str) -> Result<Value> {
    transport
        .response(transport.scoped(Method::GET, path, b)?)
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn checkpoint(
    transport: &Transport<'_>,
    b: &Value,
    key: &crypto::Key,
    uid: &str,
    epoch: u64,
    roster: u64,
    context: &mut Value,
) -> Result<(Secret, Value)> {
    let response = query(transport, b, &format!("/sharing/{uid}/roster")).await?;
    let keys = Keys::open(key, b)?;
    let secret = Zeroizing::new(crypto::random::<32>()?);
    let mut wraps = Vec::new();
    for reader in response["readers"].as_array().ok_or(BAD_KEY)? {
        if reader["roster"] != roster {
            return Err("ACCESS_CHANGED".into());
        }
        if reader["status"] == "invited" {
            continue;
        }
        wraps.push(keys.wrap(uid, epoch + 1, reader, &secret)?);
    }
    if wraps.is_empty() || wraps.len() > 8 {
        return Err(BAD_KEY.into());
    }
    self::context(context, uid, epoch + 1);
    Ok((secret, json!(wraps)))
}

async fn rotate(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    b: &Value,
    key: &crypto::Key,
    resource: &Value,
) -> Result<()> {
    let account = string(b, "accountId")?;
    let remote = string(resource, "budgetId")?;
    let uid = string(resource, "uid")?;
    let head = head_for(library, &account, &remote)?.ok_or("Missing source for key change")?;
    if head.state != "active" {
        return Ok(());
    }
    if head.budget_uid.as_ref() != Some(&uid) || !effects_stream(&head) {
        return Err("SHARING_SOURCE: A verified ordered checkpoint is required.".into());
    }
    // Always read the server prefix, even if this device has an open editor.
    let (budget, writers) = transport.read_stream(b, key, &account, &head, None).await?;
    let public = ledger(&budget);
    if matches!(public, std::borrow::Cow::Owned(_)) {
        archive(library, &account, key, &uid, &budget)?
    }
    let op = budgets::new_id();
    let mut context = json!({"format":"v2","operationId":op,"parentVersion":head.version,"incarnation":head.incarnation});
    let (secret, wraps) = checkpoint(
        transport,
        b,
        key,
        &uid,
        resource["epoch"].as_u64().ok_or(BAD_KEY)?,
        resource["roster"].as_u64().ok_or(BAD_KEY)?,
        &mut context,
    )
    .await?;
    let (bytes, payload) = publish::encode(&secret, &mut context, &public, &writers, None)?;
    let manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":op,"kind":"update",
        "keyGeneration":b["keyGeneration"],"catalogEpoch":b["catalogEpoch"],"budgetId":remote,"expectedVersion":head.version,
        "incarnation":head.incarnation,"payload":payload,"resource":{"uid":uid,"grant":resource["grantId"],"epoch":resource["epoch"],
        "roster":resource["roster"],"writeRevision":resource["writeRevision"],"wraps":wraps}});
    library.lock().prepare_delivery(
        &account,
        &op,
        None,
        &manifest,
        &bytes,
        &payload.meta,
        &hash(canonical(&manifest).as_bytes()),
    )?;
    let receipt = deliver(transport, db, library, &account)
        .await?
        .ok_or("Missing key change receipt")?;
    if receipt["outcome"] == "accepted" {
        super::super::live::signal(transport.auth.cloud);
    } else if receipt["code"] != "conflict" && receipt["code"] != "access_changed" {
        return Err("SHARING_HOLD: Key change deferred.".into());
    }
    Ok(())
}
pub(super) async fn maintain(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    b: &Value,
    key: &crypto::Key,
) -> Result<()> {
    if b["sharingMaintenance"] != true
        || b["sharingKey"].is_null()
        || b["publicationPaused"] == true
        || prepare_backoff(b).is_some()
    {
        return Ok(());
    }
    let account = string(b, "accountId")?;
    let rows = query(transport, b, "/sharing/resources").await?;
    let mut last = Ok(());
    for r in rows["resources"]
        .as_array()
        .ok_or("Invalid resource list")?
    {
        if r["maintenance"] != 1 {
            continue;
        }
        if library.lock().pending_delivery(&account)?.is_some() {
            break;
        }
        if let Err(e) = rotate(transport, db, library, b, key, r).await {
            last = Err(e)
        }
    }
    last
}

// Never move the cursor past a grant change until every existing local
// connection has a durable write fence. Keep revoked work off the upload path.
pub(super) fn fence(
    db: &Database,
    library: &Library,
    account: &str,
    heads: &BTreeMap<String, Head>,
    withdrawn: &mut Vec<String>,
    held: &std::collections::BTreeSet<String>,
    key: Option<&crypto::Key>,
) -> Result<()> {
    if heads.is_empty() && withdrawn.is_empty() && held.is_empty() {
        return Ok(());
    }
    let entries = library.lock().sync_entries()?;
    for e in entries.iter().filter(|e| {
        e.account_id.as_deref() == Some(account) && !e.missing && e.availability == "local"
    }) {
        let Some(remote) = e.remote_id.as_ref() else {
            continue;
        };
        if held.contains(remote) {
            library_api::with_store(db, library, &e.id, |s| s.lock_resource())?;
            if db.store().is_ok_and(|s| s.id() == e.id) {
                library.lock().clear_current()?;
                db.replace(None);
            }
            continue;
        }
        let removed = withdrawn.contains(remote);
        let current = heads.get(remote).and_then(|h| h.access.as_ref());
        if !removed && current.is_none() {
            continue;
        }
        let old = head_for(library, account, remote)?;
        let prior = old.as_ref().and_then(|h| h.access.as_ref());
        let Some(a) = current.or(prior) else { continue };
        let lost_write =
            prior.is_some_and(|p| p.grant != a.grant || p.write_revision != a.write_revision);
        let (retire, copy) = library_api::with_store(db, library, &e.id, |s| {
            let pending = s.sync_dirty()?
                || !s.editor_checkpoints()?.is_empty()
                || s.read_recovery()?.is_some();
            let retire = removed || ((lost_write || a.role == "viewer") && pending);
            let copy = if retire && pending && key.is_some() {
                s.saved().ok().map(|x| x.0)
            } else {
                None
            };
            if key.is_none() && !retire {
                s.lock_resource()?
            } else {
                s.set_resource_access(
                    &a.grant,
                    a.write_revision,
                    if retire { "revoked" } else { &a.role },
                )?;
            }
            Ok((retire, copy))
        })?;
        if retire {
            if let (Some(key), Some(copy), Some(uid)) = (key, copy, e.budget_uid.as_ref()) {
                archive(library, account, key, uid, &copy)?;
            }
            if db.store().is_ok_and(|s| s.id() == e.id) {
                db.replace(None)
            }
            if !removed {
                withdrawn.push(remote.clone())
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn account(account: &str, key: &crypto::Key) -> Value {
        let mut b = json!({"accountId":account,"keyGeneration":"0"});
        b["sharingKey"] = provision(key, &b).unwrap();
        b
    }
    #[test]
    fn authenticated_envelope_binds_account_grant_sender_resource_and_epoch() {
        let owner = account("owner", &[1; 32]);
        let guest = account("guest", &[2; 32]);
        let sender = Keys::open(&[1; 32], &owner).unwrap();
        let recipient = Keys::open(&[2; 32], &guest).unwrap();
        let other_device = Keys::open(&[2; 32], &guest).unwrap();
        assert_eq!(*recipient.proof, *other_device.proof);
        assert_ne!(*sender.proof, *recipient.proof);
        assert!(Keys::open(&[3; 32], &guest).is_err());
        let reader = json!({"accountId":"guest","grantId":"first","keyId":recipient.id,"publicKey":guest["sharingKey"]["publicKey"]});
        let envelope = sender.wrap("uid", 3, &reader, &[5; 32]).unwrap();
        let a = Access {
            role: "editor".into(),
            grant: "first".into(),
            write_revision: 1,
            roster: 4,
            epoch: 3,
            rotating: 0,
            sealed: string(&envelope, "sealed").unwrap(),
            key_id: recipient.id.clone(),
            owner_key: sender.id.clone(),
            owner_public: string(&owner["sharingKey"], "publicKey").unwrap(),
        };
        assert_eq!(a.sealed.len(), 107);
        assert_eq!(*other_device.unwrap("uid", &a, "guest").unwrap(), [5; 32]);
        assert!(recipient.unwrap("other", &a, "guest").is_err());
        assert!(recipient.unwrap("uid", &a, "outsider").is_err());
        assert!(recipient
            .unwrap(
                "uid",
                &Access {
                    epoch: 4,
                    ..a.clone()
                },
                "guest"
            )
            .is_err());
        assert!(recipient
            .unwrap(
                "uid",
                &Access {
                    grant: "rejoined".into(),
                    ..a.clone()
                },
                "guest"
            )
            .is_err());
        assert!(recipient
            .unwrap(
                "uid",
                &Access {
                    owner_public: string(&guest["sharingKey"], "publicKey").unwrap(),
                    ..a
                },
                "guest"
            )
            .is_err());
        let c = json!({"accountId":"resource"});
        assert_ne!(
            *purpose(&[5; 32], &c, false).unwrap(),
            *purpose(&[5; 32], &c, true).unwrap()
        );
    }
    #[test]
    fn projection_borrows_clean_data_but_filters_nested_private_values() {
        let mut b = Budget::default();
        b.extra
            .insert("categoryGroups".into(), json!([{"name":"group"}]));
        assert!(matches!(ledger(&b), std::borrow::Cow::Borrowed(_)));
        b.extra["categoryGroups"][0]["token"] = json!("sensitive");
        assert_eq!(
            ledger(&b).extra["categoryGroups"],
            json!([{"name":"group"}])
        );
        assert_eq!(b.extra["categoryGroups"][0]["token"], "sensitive");
    }
    #[test]
    fn personal_imports_and_extensions_do_not_enter_shared_checkpoints() {
        let mut b = Budget::default();
        for k in [
            "simplefin",
            "unknownField",
            "sourceExport",
            "bankImportRows",
            "smsImportedMessageIds",
        ] {
            b.extra.insert(k.into(), json!("sensitive"));
        }
        b.extra.insert("categoryGroups".into(), json!(["group"]));
        assert_eq!(ledger(&b).extra.len(), 1);
        assert_eq!(b.extra.len(), 6);
    }
}
