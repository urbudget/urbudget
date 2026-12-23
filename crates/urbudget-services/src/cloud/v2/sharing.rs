//! A budget several people share. One key opens its content, and a new one replaces it whenever
//! someone is out.
//!
//! - [`keys`]: an account's own pair of keys, and the envelope that carries a budget's key to it.
//! - [`trust`]: who is in a budget, as its owner's devices wrote it down. Only that record says
//!   who is sent a key and whose key is believed; the server's list never does.
//! - [`personal`]: each person's own fields, which only their devices exchange.
//! - [`house`]: what an owner's device does with all three: let people in, put them out, hand over.
//! - [`access`]: what a change in someone's access does to the copies on this device.
//! - [`limits`]: how much one person's save may ask of everyone else's device.
//! - [`restore`]: a save nobody can open, and the owner putting back the last one that does.
use super::*;
use hpke::{
    aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256 as Kem, Deserializable,
    Kem as _, OpModeR, OpModeS, Serializable,
};
use serde::{Deserialize, Serialize};
use urbudget_sync_transport::Access;
use zeroize::Zeroizing;
mod access;
mod house;
pub(super) mod panel;
mod keys;
pub(super) mod limits;
pub(super) mod personal;
pub(super) mod restore;
mod trust;
pub(super) use access::settle;
pub(super) use house::{command, maintain, House};
pub(super) use keys::Keys;
use keys::{provision, Contact, Letter, Person, Seat, Secret};
use trust::{Offer, Owner, Record};

const BAD_KEY: &str = "SHARING_KEY: Unable to authenticate the resource key.";

/// What has to be in `b` before a shared budget opens: this account's sharing keys, and the
/// records of who is in what that this device may go by.
pub(super) async fn ensure(transport: &Transport<'_>, library: &Library, b: &mut Value, key: &crypto::Key) -> Result<()> {
    if b["sharing"] == true && !b["sharingKey"].is_object() {
        let proposal = provision(key, b)?;
        let response: Value = transport.response(transport.scoped(Method::POST, "/sharing/keys", b)?.json(&proposal))
            .await?.json().await.map_err(|_| BAD_KEY)?;
        // A racing device can win provision-once. Always verify the committed bundle.
        b["sharingKey"] = response["key"].clone();
        Keys::open(key, b)?;
    }
    trust::check(library, key, b)
}

/// Every owner since this person's record was written. Each hand-over names the next in the
/// envelope the earlier one sealed, so the server can't put anyone in between.
fn owners(keys: &Keys, record: &Record, uid: &str, account: &str, a: &Access) -> Result<Vec<Owner>> {
    let mut owners = record.owners.clone();
    let mut handed = a.introductions.clone();
    handed.sort_by_key(|i| i.epoch);
    for i in handed {
        let last = owners.last().ok_or(BAD_KEY)?;
        if i.epoch < last.from { continue; }
        let letter = keys.unseal(&Seat { uid, epoch: i.epoch, grant: &a.grant, account }, &last.contact, &i.sealed)?;
        owners.push(Owner { from: i.epoch + 1, contact: letter.next.ok_or(BAD_KEY)? });
    }
    Ok(owners)
}
/// Opens an envelope sealed by whoever owned the budget at its epoch.
fn letter(keys: &Keys, owners: &[Owner], seat: &Seat, sealed: &str) -> Result<Letter> {
    let owner = owners.iter().rev().find(|o| o.from <= seat.epoch).ok_or(BAD_KEY)?;
    keys.unseal(seat, &owner.contact, sealed)
}
/// The key of a budget's content: the account's own for a private budget.
pub(super) fn content(key: &crypto::Key, b: &Value, h: &Head) -> Result<Secret> {
    if h.access.is_none() { return Ok(Zeroizing::new(*key)) }
    Ok(opened(key, b, h)?.0)
}
/// The present key of a shared budget and the owner who made it, if this device may go by both.
fn opened(key: &crypto::Key, b: &Value, h: &Head) -> Result<(Secret, Owner)> {
    let a = h.access.as_ref().ok_or(BAD_KEY)?;
    let (uid, account) = (h.budget_uid.as_deref().ok_or(BAD_KEY)?, string(b, "accountId")?);
    let keys = Keys::open(key, b)?;
    let record = trust::of(key, b, uid)?;
    if !record.bound(&h.budget_id, &a.grant) { return Err(BAD_KEY.into()); }
    let owners = owners(&keys, &record, uid, &account, a)?;
    let latest = owners.last().ok_or(BAD_KEY)?;
    let (current, me) = (&latest.contact, keys.contact());
    if current.key_id != a.owner_key || me.key_id != a.key_id || (a.role == "owner") != (current == &me) {
        return Err(BAD_KEY.into());
    }
    if !trust::seen(b, uid).allows(a.epoch, &owners) {
        return Err("SHARING_KEY: The server returned an earlier key of this budget.".into());
    }
    let letter = letter(&keys, &owners, &Seat { uid, epoch: a.epoch, grant: &a.grant, account: &account }, &a.sealed)?;
    if letter.record > record.version {
        return Err("SHARING_KEY: The server returned an earlier record of who is in this budget.".into());
    }
    Ok((letter.key()?, latest.clone()))
}
/// Someone is out and the present key is still the one they had. Only the owner's record says so,
/// so nothing goes up from here until a new key does.
pub(super) fn owes_key(b: &Value, h: &Head) -> bool {
    let (Some(a), Some(uid)) = (&h.access, &h.budget_uid) else { return false };
    a.role == "owner" && a.epoch < trust::least(b, uid)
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
    Ok(json!({"uid":h.budget_uid.as_deref().ok_or(BAD_KEY)?,"epoch":a.epoch,"grant":a.grant,"roster":a.roster,"writeRevision":a.write_revision}))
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
                && h.budget_uid.as_ref().is_some_and(|uid| c["budgetId"] == *uid)
        } else {
            c["accountId"] == account && c["keyGeneration"] == h.key_generation && c["budgetId"] == h.budget_id
        }
}
async fn query(transport: &Transport<'_>, b: &Value, path: &str) -> Result<Value> {
    transport.response(transport.scoped(Method::GET, path, b)?).await?.json().await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn account(account: &str, key: &crypto::Key) -> Value {
        let mut b = json!({"accountId":account,"keyGeneration":"0"});
        b["sharingKey"] = provision(key, &b).unwrap();
        b
    }
    fn access(epoch: u64, introductions: Vec<urbudget_sync_transport::Introduction>) -> Access {
        Access { role: "editor".into(), grant: "g".into(), write_revision: 1, roster: 4, epoch, rotating: 0, sealed: String::new(),
            key_id: String::new(), owner_key: String::new(), personal: 0, introductions }
    }

    #[test]
    fn an_envelope_opens_only_for_the_person_grant_sender_budget_and_key_it_was_sealed_for() {
        let (owner, guest) = (account("owner", &[1; 32]), account("guest", &[2; 32]));
        let sender = Keys::open(&[1; 32], &owner).unwrap();
        let recipient = Keys::open(&[2; 32], &guest).unwrap();
        // Every device of an account has the same pair, and nobody else's opens it.
        assert_eq!(*recipient.proof, *Keys::open(&[2; 32], &guest).unwrap().proof);
        assert_ne!(*sender.proof, *recipient.proof);
        assert!(Keys::open(&[3; 32], &guest).is_err());
        let seat = |uid, epoch, grant, account| Seat { uid, epoch, grant, account };
        let sealed = sender.seal(&seat("uid", 3, "first", "guest"), &recipient.contact(), &Letter::new(&[5; 32])).unwrap();
        let sealed = string(&sealed, "sealed").unwrap();
        assert_eq!(*recipient.unseal(&seat("uid", 3, "first", "guest"), &sender.contact(), &sealed).unwrap().key().unwrap(), [5; 32]);
        for other in [seat("other", 3, "first", "guest"), seat("uid", 4, "first", "guest"), seat("uid", 3, "rejoined", "guest"), seat("uid", 3, "first", "outsider")] {
            assert!(recipient.unseal(&other, &sender.contact(), &sealed).is_err());
        }
        assert!(recipient.unseal(&seat("uid", 3, "first", "guest"), &recipient.contact(), &sealed).is_err());
        let c = json!({"accountId":"resource"});
        assert_ne!(*purpose(&[5; 32], &c, false).unwrap(), *purpose(&[5; 32], &c, true).unwrap());
    }

    #[test]
    fn a_member_follows_hand_overs_and_nobody_the_owner_did_not_name() {
        let made: Vec<_> = (1..=4u8).map(|i| (account(&format!("p{i}"), &[i; 32]), [i; 32])).collect();
        let keys: Vec<_> = made.iter().map(|(b, key)| Keys::open(key, b).unwrap()).collect();
        let [first, second, third, me] = &keys[..] else { unreachable!() };
        let record = Record { owners: vec![Owner { from: 0, contact: first.contact() }], ..Record::default() };
        let seal = |from: &Keys, epoch, next: Option<&Keys>| {
            let mut letter = Letter::new(&[epoch as u8; 32]);
            letter.next = next.map(Keys::contact);
            string(&from.seal(&Seat { uid: "uid", epoch, grant: "g", account: "p4" }, &me.contact(), &letter).unwrap(), "sealed").unwrap()
        };
        let handed = |epoch, sealed| urbudget_sync_transport::Introduction { epoch, sealed };
        // The budget went from the first to the second at key 4, and on to the third at key 7.
        let path = vec![handed(7, seal(second, 7, Some(third))), handed(4, seal(first, 4, Some(second)))];
        let known = owners(me, &record, "uid", "p4", &access(9, path.clone())).unwrap();
        assert_eq!(known.iter().map(|o| (o.from, &o.contact)).collect::<Vec<_>>(),
            [(0, &first.contact()), (5, &second.contact()), (8, &third.contact())]);
        let opens = |from: &Keys, epoch| letter(me, &known, &Seat { uid: "uid", epoch, grant: "g", account: "p4" }, &seal(from, epoch, None)).is_ok();
        assert!(opens(first, 3) && opens(first, 4) && opens(second, 5) && opens(second, 7) && opens(third, 8) && opens(third, 9));
        // An earlier owner's key opens nothing sealed since, and a stranger's never does.
        assert!(!opens(first, 5) && !opens(second, 8) && !opens(third, 7) && !opens(me, 9));
        // The server left a hand-over out, or made one up.
        let without = owners(me, &record, "uid", "p4", &access(9, vec![])).unwrap();
        assert!(letter(me, &without, &Seat { uid: "uid", epoch: 9, grant: "g", account: "p4" }, &seal(third, 9, None)).is_err());
        assert!(owners(me, &record, "uid", "p4", &access(9, vec![handed(4, seal(third, 4, Some(third)))])).is_err());
        assert!(owners(me, &record, "uid", "p4", &access(9, vec![handed(4, seal(first, 4, None))])).is_err());
    }
}
