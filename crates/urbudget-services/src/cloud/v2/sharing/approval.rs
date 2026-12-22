//! A service can schedule maintenance, but only a local user decision can
//! authorize release of a key. A contact is read from the other unlocked
//! device (e.g. a QR code), never obtained from the service's directory.
use super::*;
use serde::{Deserialize, Serialize};

const REVIEW: &str = "SHARING_REVIEW: Verify the people in this budget before sharing.";
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Contact {
    account_id: String,
    key_id: String,
    public_key: String,
}
impl Contact {
    fn read(v: &Value) -> Result<Self> {
        let c: Self = serde_json::from_value(v.clone()).map_err(|_| REVIEW)?;
        if c.account_id.is_empty() || c.key_id.is_empty() {
            return Err(REVIEW.into());
        }
        public_key(&c.public_key)?;
        Ok(c)
    }
    fn own(b: &Value, key: &crypto::Key) -> Result<Self> {
        let keys = Keys::open(key, b)?;
        Ok(Self {
            account_id: string(b, "accountId")?,
            key_id: keys.id,
            public_key: BASE64.encode(Kem::sk_to_pk(&keys.private).to_bytes()),
        })
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Decision {
    remote: String,
    grant: String,
    signer: Contact,
    recipients: BTreeMap<String, Contact>,
}
fn decision(state: &Value, uid: &str) -> Result<Decision> {
    serde_json::from_value(state["sharingApprovals"][uid].clone()).map_err(|_| REVIEW.into())
}
fn verify(rows: &[Value], d: &Decision, own: &Contact, remote: &str, roster: u64) -> Result<()> {
    if remote != d.remote || own != &d.signer {
        return Err(REVIEW.into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        if row["roster"] != roster {
            return Err(REVIEW.into());
        }
        if row["status"] == "invited" {
            continue;
        }
        let grant = string(row, "grantId")?;
        if !matches!(row["status"].as_str(), Some("active" | "accepted"))
            || d.recipients.get(&grant) != Some(&Contact::read(row)?)
            || !seen.insert(grant)
        {
            return Err(REVIEW.into());
        }
    }
    if !seen.contains(&d.grant) || d.recipients.get(&d.grant) != Some(own) || seen.len() > 8 {
        return Err(REVIEW.into());
    }
    Ok(())
}
pub(super) fn authorize(
    library: &Library,
    b: &Value,
    key: &crypto::Key,
    uid: &str,
    remote: &str,
    roster: u64,
    rows: &[Value],
) -> Result<()> {
    let own = Contact::own(b, key)?;
    let state = library.lock().account_state(&own.account_id)?;
    verify(rows, &decision(&state, uid)?, &own, remote, roster)
}
pub(crate) fn owned(state: &Value, account: &str, h: &Head) -> bool {
    let (Some(a), Some(uid)) = (&h.access, &h.budget_uid) else {
        return false;
    };
    decision(state, uid).is_ok_and(|d| {
        d.remote == h.budget_id
            && d.grant == a.grant
            && d.signer.account_id == account
            && d.signer.key_id == a.owner_key
            && d.signer.public_key == a.owner_public
    })
}
pub(crate) fn approved_head(state: &Value, b: &Value, h: &Head) -> bool {
    let Some(a) = &h.access else { return true };
    let Some(uid) = &h.budget_uid else {
        return false;
    };
    let Ok(d) = decision(state, uid) else {
        return false;
    };
    d.remote == h.budget_id
        && d.grant == a.grant
        && d.signer.key_id == a.owner_key
        && d.signer.public_key == a.owner_public
        && b["sharingKey"]["keyId"] == a.key_id
        && (a.role == "owner") == (b["accountId"] == d.signer.account_id)
}
pub(crate) async fn control(
    transport: &Transport<'_>,
    library: &Library,
    b: &Value,
    key: &crypto::Key,
    cmd: Option<&Value>,
) -> Result<Value> {
    let own = Contact::own(b, key)?;
    let Some(c) = cmd else {
        let mut result = query(transport, b, "/sharing/resources").await?;
        result["contact"] = json!(own);
        return Ok(result);
    };
    let action = string(c, "action")?;
    let uid = string(c, "uid")?;
    let grant = string(c, "grant")?;
    let mut state = library.lock().account_state(&own.account_id)?;
    let mut d = match action.as_str() {
        "promote" | "consent" | "approve" => {
            let remote = string(c, "budgetId")?;
            // A second owner device intentionally has no trusted catalog head yet.
            // It must confirm the exact identity and supply its own verified contacts.
            if action == "approve" {
                let catalog = query(transport, b, "/sharing/resources").await?;
                if !catalog["resources"].as_array().is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r["uid"] == uid
                            && r["budgetId"] == remote
                            && r["grantId"] == grant
                            && r["role"] == "owner"
                            && r["status"] == "active"
                            && r["epoch"] != 0
                    })
                }) {
                    return Err(REVIEW.into());
                }
            } else {
                let head = head_for(library, &own.account_id, &remote)?.ok_or(REVIEW)?;
                if head.budget_uid.as_ref() != Some(&uid)
                    || (action == "promote" && head.access.is_some())
                    || (action != "promote"
                        && !head.access.as_ref().is_some_and(|a| {
                            a.grant == grant && (a.role == "owner" || action == "consent")
                        }))
                {
                    return Err(REVIEW.into());
                }
            }
            let mut recipients = BTreeMap::from([(grant.clone(), own.clone())]);
            if let Some(members) = c["verifiedMembers"].as_array() {
                for m in members {
                    if action == "promote"
                        || recipients
                            .insert(string(m, "grantId")?, Contact::read(m)?)
                            .is_some()
                    {
                        return Err(REVIEW.into());
                    }
                }
            }
            Some(Decision {
                remote,
                grant: grant.clone(),
                signer: own.clone(),
                recipients,
            })
        }
        "accept" | "verifyOwner" => Some(Decision {
            remote: format!("grant_{grant}"),
            grant: grant.clone(),
            signer: Contact::read(&c["verifiedOwner"])?,
            recipients: BTreeMap::new(),
        }),
        "invite" => {
            let record = decision(&state, &uid)?;
            let target = Contact::read(&c["verifiedRecipient"])?;
            if record.grant != grant || record.signer != own || c["target"] != target.account_id {
                return Err(REVIEW.into());
            }
            Some(record)
        }
        "remove" | "leave" => decision(&state, &uid).ok(),
        _ => None,
    };
    // Revoke local consent before attempting a removal, even if the reply is lost.
    if matches!(action.as_str(), "remove" | "leave") {
        if let Some(record) = &mut d {
            record.recipients.remove(&grant);
            state["sharingApprovals"][&uid] = if action == "leave" {
                Value::Null
            } else {
                json!(record)
            };
            library.lock().set_account_state(&own.account_id, &state)?;
        }
    }
    let answer: Value = if matches!(action.as_str(), "approve" | "verifyOwner") {
        json!({"approved":true})
    } else {
        let mut wire = c.clone();
        for k in [
            "verifiedOwner",
            "verifiedMembers",
            "verifiedRecipient",
            "budgetId",
        ] {
            wire.as_object_mut().ok_or(REVIEW)?.remove(k);
        }
        transport
            .response(
                transport
                    .scoped(Method::POST, "/sharing/membership", b)?
                    .json(&wire),
            )
            .await?
            .json()
            .await
            .map_err(|e| e.to_string())?
    };
    if let Some(mut d) = d.filter(|_| !matches!(action.as_str(), "remove" | "leave")) {
        if action == "invite" {
            let fresh = string(&answer, "grant")?;
            if d.recipients
                .insert(fresh, Contact::read(&c["verifiedRecipient"])?)
                .is_some()
            {
                return Err(REVIEW.into());
            }
        }
        let mut catalog = library.lock();
        let mut state = catalog.account_state(&own.account_id)?;
        state["sharingApprovals"][&uid] = json!(d);
        state["resourceRefresh"] = json!(true);
        catalog.set_account_state(&own.account_id, &state)?;
    }
    Ok(answer)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_locally_approved_budget_and_exact_participants_can_receive_keys() {
        let owner =
            super::super::provision(&[3; 32], &json!({"accountId":"owner","keyGeneration":"1"}))
                .unwrap();
        let me = Contact {
            account_id: "owner".into(),
            key_id: string(&owner, "keyId").unwrap(),
            public_key: string(&owner, "publicKey").unwrap(),
        };
        let d = Decision {
            remote: "home".into(),
            grant: "owner".into(),
            signer: me.clone(),
            recipients: BTreeMap::from([("owner".into(), me.clone())]),
        };
        let row = json!({"accountId":"owner","grantId":"owner","keyId":me.key_id,"publicKey":me.public_key,"roster":2,"status":"active"});
        assert!(decision(&json!({}), "home").is_err());
        assert!(verify(&[row.clone()], &d, &me, "home", 2).is_ok());
        assert!(verify(&[row.clone()], &d, &me, "elsewhere", 2).is_err());
        for field in ["accountId", "grantId", "keyId", "publicKey"] {
            let mut changed = row.clone();
            changed[field] = json!("different");
            assert!(verify(&[changed.clone()], &d, &me, "home", 2).is_err());
            assert!(verify(&[row.clone(), changed], &d, &me, "home", 2).is_err());
        }
    }
}
