//! Who is in a shared budget, as this person's own devices wrote it down.
//!
//! The server keeps a list too, and it decides who may ask for what. It never decides who gets a
//! key, or whose key to believe: that is this record, sealed with the account's key, in the same
//! place as the person's own fields. An owner's record holds the people let in. A member's holds
//! the owner their invitation came from.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Owner {
    /// The first key of the budget that this owner made.
    pub(super) from: u64,
    #[serde(flatten)]
    pub(super) contact: Contact,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Offer {
    pub(super) secret: String,
    pub(super) expires: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    /// New each time the budget is shared, taken over or joined, so an earlier record can't
    /// pass for a later one ([`Seen`]).
    pub(super) share: String,
    // Bound by an explicit promotion or by the invitation. Never learned on maintenance.
    pub(super) remote: String,
    pub(super) grant: String,
    /// Whether this account owns the budget.
    pub(super) owner: bool,
    pub(super) owners: Vec<Owner>,
    #[serde(default)]
    pub(super) members: BTreeMap<String, Person>,
    #[serde(default)]
    pub(super) offers: BTreeMap<String, Offer>,
    /// The member this owner is handing the budget to.
    #[serde(default)]
    pub(super) successor: Option<String>,
}

/// Shows that whoever answers an invitation holds it, and that the key is theirs.
pub(super) fn proof(secret: &str, uid: &str, grant: &str, who: &Person) -> Result<String> {
    use hmac::{Hmac, Mac};
    let secret = BASE64.decode(secret).map_err(|_| BAD_KEY)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&secret).map_err(|_| BAD_KEY)?;
    mac.update(canonical(&json!(["urbudget/invitation/1", uid, grant, who])).as_bytes());
    Ok(BASE64.encode(mac.finalize().into_bytes()))
}

impl Record {
    pub(super) fn bound(&self, remote: &str, grant: &str) -> bool {
        !remote.is_empty() && !grant.is_empty() && self.remote == remote && self.grant == grant
    }
    pub(super) fn owned(remote: &str, grant: &str, contact: Contact, from: u64, members: BTreeMap<String, Person>) -> Self {
        Self { remote: remote.into(), grant: grant.into(), share: budgets::new_id(), owner: true, owners: vec![Owner { from, contact }], members, ..Self::default() }
    }
    /// The record after the server's list `rows` was held against it, and the people on that
    /// list it doesn't know. Someone new is known by the proof their invitation let them make.
    pub(super) fn admit(&self, uid: &str, mine: &str, rows: &[Value]) -> Result<(Self, Vec<String>)> {
        let (mut next, mut strangers) = (self.clone(), vec![]);
        let mut listed = std::collections::BTreeSet::new();
        for row in rows {
            let grant = string(row, "grantId")?;
            if !listed.insert(grant.clone()) || !matches!(row["status"].as_str(), Some("active" | "accepted" | "waiting")) {
                return Err(BAD_KEY.into());
            }
            // `waiting`: the server isn't letting anyone new in for now.
            if grant == mine {
                if self.grant != grant || row["status"] != "active" || Person::read(row)?.contact != self.owners.last().ok_or(BAD_KEY)?.contact {
                    return Err(BAD_KEY.into());
                }
                continue;
            }
            if row["status"] == "waiting" {
                continue;
            }
            let who = Person::read(row)?;
            if next.members.get(&grant) == Some(&who) {
                continue;
            }
            let invited = next.offers.get(&grant).filter(|offer|
                chrono::DateTime::parse_from_rfc3339(&offer.expires).is_ok_and(|t| t > chrono::Utc::now()) && row["status"] == "accepted" && !next.members.contains_key(&grant));
            if match invited { Some(offer) => row["proof"] == proof(&offer.secret, uid, &grant, &who)?, None => false } {
                next.offers.remove(&grant);
                next.members.insert(grant, who);
            } else {
                strangers.push(grant);
            }
        }
        if listed.len() > 8 || !listed.contains(mine) { return Err(BAD_KEY.into()); }
        next.members.retain(|grant, _| listed.contains(grant));
        Ok((next, strangers))
    }
}

/// The latest record this device used for a budget. The server hands records over and could keep
/// an earlier one: who was let in since would be out, and who was put out would be back in.
#[derive(Default, Serialize, Deserialize)]
struct Seen {
    now: String,
    versions: BTreeMap<String, u64>,
}
impl Seen {
    fn admit(&mut self, share: &str, version: u64) -> bool {
        match self.versions.get(share) {
            Some(seen) if share != self.now || version < *seen => false,
            _ => {
                self.now = share.into();
                self.versions.insert(share.into(), version);
                true
            }
        }
    }
}
const SEEN: &str = "trustSeen";
const CELL: &str = "trust";
/// Where [`check`] leaves the records in the bootstrap. The server's own are never read.
const CHECKED: &str = "checkedTrust";

/// Opens a record, refusing one older than the last.
fn accept(state: &mut Value, account: &str, key: &crypto::Key, uid: &str, cell: &Value) -> Result<Record> {
    let version = cell["version"].as_u64().ok_or(BAD_KEY)?;
    let record: Record = personal::open(key, account, uid, CELL, version, &string(cell, "sealed")?)?;
    let mut seen: Seen = serde_json::from_value(state[SEEN][uid].clone()).unwrap_or_default();
    if !seen.admit(&record.share, version) {
        return Err("SHARING_KEY: The server returned an earlier record of who is in this budget.".into());
    }
    if !state[SEEN].is_object() {
        state[SEEN] = json!({});
    }
    state[SEEN][uid] = json!(seen);
    Ok(record)
}

/// Keeps in `b` only the records this device may go by. A budget left without one stays shut.
pub(super) fn check(library: &Library, key: &crypto::Key, b: &mut Value) -> Result<()> {
    let account = string(b, "accountId")?;
    let mut library = library.lock();
    let mut state = library.account_state(&account)?;
    let before = state[SEEN].clone();
    let mut rows = b["trust"].take();
    if let Some(rows) = rows.as_array_mut() {
        rows.retain(|row| row["uid"].as_str().is_some_and(|uid| accept(&mut state, &account, key, uid, row).is_ok()));
    }
    b[CHECKED] = rows;
    if state[SEEN] != before {
        library.set_account_state(&account, &state)?;
    }
    Ok(())
}
/// The record for a budget, as this pass began. [`check`] has been through them.
pub(super) fn of(key: &crypto::Key, b: &Value, uid: &str) -> Result<Record> {
    let row = b[CHECKED].as_array().into_iter().flatten().find(|row| row["uid"] == uid).ok_or(BAD_KEY)?;
    personal::open(key, &string(b, "accountId")?, uid, CELL, row["version"].as_u64().ok_or(BAD_KEY)?, &string(row, "sealed")?)
}

/// The one way a record changes: from the latest one, and only if no other device of this person
/// changed it meanwhile. Answers with what `edit` made of it.
pub(super) async fn change<T>(
    transport: &Transport<'_>, library: &Library, b: &Value, key: &crypto::Key, uid: &str,
    edit: impl Fn(Option<Record>) -> Result<(Record, T)>,
) -> Result<(Record, T)> {
    let account = string(b, "accountId")?;
    let mut last = String::new();
    for _ in 0..4 {
        let page = query(transport, b, &format!("/sharing/personal/{uid}?cell={CELL}")).await?;
        let stamp = page["stamp"].as_u64().ok_or(BAD_KEY)?;
        let current = page["cells"].as_array().and_then(|cells| cells.first()).map(|cell| {
            let mut library = library.lock();
            let mut state = library.account_state(&account)?;
            let record = accept(&mut state, &account, key, uid, cell)?;
            library.set_account_state(&account, &state)?;
            Ok::<_, String>(record)
        }).transpose()?;
        let (next, answer) = edit(current.clone())?;
        if current.as_ref() == Some(&next) {
            return Ok((next, answer));
        }
        let sealed = personal::seal(key, &account, uid, CELL, stamp + 1, &next)?;
        match personal::post(transport, b, uid, stamp, json!({CELL: sealed})).await {
            Ok(version) => {
                let mut library = library.lock();
                let mut state = library.account_state(&account)?;
                accept(&mut state, &account, key, uid, &json!({"version":version,"sealed":sealed}))?;
                library.set_account_state(&account, &state)?;
                return Ok((next, answer));
            }
            Err(error) if personal::changed_elsewhere(&error) => last = error,
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(account: &str, seed: u8) -> Person {
        let b = json!({"accountId":account,"keyGeneration":"0"});
        let made = provision(&[seed; 32], &b).unwrap();
        Person { account_id: account.into(), contact: serde_json::from_value(made).unwrap() }
    }
    fn row(grant: &str, status: &str, who: &Person, proof: &str) -> Value {
        let mut row = json!(who);
        row["grantId"] = json!(grant);
        row["status"] = json!(status);
        row["proof"] = json!(proof);
        row
    }

    #[test]
    fn only_someone_holding_the_invitation_is_let_in_and_only_with_their_own_key() {
        let (me, guest, other) = (person("owner", 1), person("guest", 2), person("other", 3));
        let secret = BASE64.encode([9; 32]);
        let mut record = Record::owned("private", "own", me.contact.clone(), 1, BTreeMap::new());
        record.offers.insert("g".into(), Offer { secret: secret.clone(), expires: "2999-01-01T00:00:00Z".into() });
        let mine = row("own", "active", &me, "");
        let good = proof(&secret, "uid", "g", &guest).unwrap();
        let (next, strangers) = record.admit("uid", "own", &[mine.clone(), row("g", "accepted", &guest, &good)]).unwrap();
        assert!(strangers.is_empty() && next.members["g"] == guest && next.offers.is_empty());
        assert!(next.bound("private", "own"));
        assert!(!next.bound("different", "own") && !next.bound("private", "another"));
        assert!(next.admit("uid", "own", &[mine.clone(), mine.clone()]).is_err());
        let mut expired = record.clone();
        expired.offers.get_mut("g").unwrap().expires = "2001-01-01T00:00:00Z".into();
        assert_eq!(expired.admit("uid", "own", &[mine.clone(), row("g", "accepted", &guest, &good)]).unwrap().1, ["g"]);
        // The server put its own key, account or grant in the member's place.
        for forged in [row("g", "accepted", &other, &good), row("x", "accepted", &guest, &good), row("g", "active", &guest, &good),
            row("g", "accepted", &Person { account_id: "guest".into(), contact: other.contact.clone() }, &good)] {
            let (next, strangers) = record.admit("uid", "own", &[mine.clone(), forged]).unwrap();
            assert!(next.members.is_empty() && strangers.len() == 1);
        }
        // Someone let in stays known, whoever left doesn't, and a changed key is a stranger's.
        assert_eq!(next.admit("uid", "own", &[mine.clone(), row("g", "active", &guest, "")]).unwrap(), (next.clone(), vec![]));
        assert!(next.admit("uid", "own", &[mine.clone()]).unwrap().0.members.is_empty());
        let swapped = Person { account_id: "guest".into(), contact: other.contact.clone() };
        assert_eq!(next.admit("uid", "own", &[mine, row("g", "active", &swapped, "")]).unwrap().1, ["g"]);
    }

    #[test]
    fn an_earlier_record_never_passes_for_the_latest() {
        let mut seen = Seen::default();
        assert!(seen.admit("first", 1) && seen.admit("first", 4) && seen.admit("first", 4));
        assert!(!seen.admit("first", 3));
        // Shared again after sharing ended: versions start over under a new name.
        assert!(seen.admit("second", 1));
        assert!(!seen.admit("first", 5));
        assert!(seen.admit("second", 2));
    }
}
