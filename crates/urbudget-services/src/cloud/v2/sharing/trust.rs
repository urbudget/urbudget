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
    /// The first key made since someone was last out. The owner's devices write nothing with an
    /// earlier one, whatever the server says about whether a new one is due.
    #[serde(default)]
    pub(super) least: u64,
    /// Which writing of the record this is: the place the server keeps it in, not what it says.
    #[serde(skip)]
    pub(super) version: u64,
}

/// Shows that whoever answers an invitation holds it, and that the key is theirs.
pub(super) fn proof(secret: &str, uid: &str, grant: &str, who: &Person) -> Result<String> {
    invitation_mac(secret, json!(["urbudget/invitation/1", uid, grant, who]))
}

/// Bind the time of use to the same recipient and one-time offer. The
/// server still atomically checks the expiry when accepting a membership.
pub(super) fn dated_proof(secret: &str, uid: &str, grant: &str, who: &Person, at: &str) -> Result<String> {
    invitation_mac(secret, json!(["urbudget/invitation/answer/1", uid, grant, who, at]))
}

fn invitation_mac(secret: &str, body: Value) -> Result<String> {
    use hmac::{Hmac, Mac};
    let secret = BASE64.decode(secret).map_err(|_| BAD_KEY)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&secret).map_err(|_| BAD_KEY)?;
    mac.update(canonical(&body).as_bytes());
    Ok(BASE64.encode(mac.finalize().into_bytes()))
}

impl Record {
    pub(super) fn bound(&self, remote: &str, grant: &str) -> bool {
        !remote.is_empty() && !grant.is_empty() && self.remote == remote && self.grant == grant
    }
    pub(super) fn owned(remote: &str, grant: &str, contact: Contact, from: u64, members: BTreeMap<String, Person>) -> Self {
        Self { remote: remote.into(), grant: grant.into(), share: budgets::new_id(), owner: true, owners: vec![Owner { from, contact }], members, ..Self::default() }
    }
    /// Someone who had the key of `epoch` is out: what comes next takes a new one.
    pub(super) fn put_out(&mut self, grant: &str, epoch: u64) {
        if self.members.remove(grant).is_some() {
            self.least = self.least.max(epoch + 1);
        }
    }
    /// The record after the server's list `rows` was held against it, and the people on that
    /// list it doesn't know. Someone new is known by the proof their invitation let them make.
    pub(super) fn admit(&self, uid: &str, mine: &str, epoch: u64, rows: &[Value]) -> Result<(Self, Vec<String>)> {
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
            let invited = next.offers.get(&grant).filter(|_| row["status"] == "accepted" && !next.members.contains_key(&grant));
            let valid = if let Some(offer) = invited {
                let expires = chrono::DateTime::parse_from_rfc3339(&offer.expires).map_err(|_| BAD_KEY)?;
                let timely = if expires > chrono::Utc::now() {
                    true
                } else if let Some(at) = row["answeredAt"].as_str() {
                    chrono::DateTime::parse_from_rfc3339(at).is_ok_and(|time|
                        time < expires && time >= expires - chrono::Duration::days(7))
                        && row["datedProof"] == dated_proof(&offer.secret, uid, &grant, &who, at)?
                } else {
                    false
                };
                timely && row["proof"] == proof(&offer.secret, uid, &grant, &who)?
            } else {
                false
            };
            if valid {
                next.offers.remove(&grant);
                next.members.insert(grant, who);
            } else {
                strangers.push(grant);
            }
        }
        if listed.len() > 8 || !listed.contains(mine) { return Err(BAD_KEY.into()); }
        for gone in self.members.keys().filter(|grant| !listed.contains(*grant)) {
            next.put_out(gone, epoch);
        }
        Ok((next, strangers))
    }
}

/// How far this device has come with a budget. The server hands everything over and could keep
/// what was there before: in an earlier record who was let in since would be out and who was put
/// out back in, and whoever is out can still open what is written with an earlier key.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Seen {
    now: String,
    versions: BTreeMap<String, u64>,
    /// The latest key that opened, and the owner who made it.
    #[serde(default)]
    epoch: u64,
    #[serde(default)]
    owner: Option<Owner>,
}
impl Seen {
    fn admit(&mut self, share: &str, version: u64) -> bool {
        // The personal clock belongs to the account and budget. A handover
        // or a new grant cannot erase the floor established by a later cell.
        if share.is_empty() || version == 0 || (self.now != share
            && self.versions.values().any(|seen| *seen >= version)) {
            return false;
        }
        match self.versions.get(share) {
            Some(seen) if share != self.now || version < *seen => false,
            _ => {
                if share != self.now {
                    // Shared again, keys start over.
                    (self.epoch, self.owner) = (0, None);
                }
                self.now = share.into();
                self.versions.insert(share.into(), version);
                true
            }
        }
    }
}
impl Seen {
    /// Whether a key of `epoch`, from the last of `owners`, can be the budget's key now.
    pub(super) fn allows(&self, epoch: u64, owners: &[Owner]) -> bool {
        epoch >= self.epoch && self.owner.as_ref().is_none_or(|owner| owners.contains(owner))
    }
    fn follow(&mut self, epoch: u64, owner: &Owner) {
        (self.epoch, self.owner) = (epoch, Some(owner.clone()));
    }
}
const SEEN: &str = "trustSeen";
const CELL: &str = "trust";
/// Where [`check`] leaves the records in the bootstrap. The server's own are never read.
const CHECKED: &str = "checkedTrust";

fn read(key: &crypto::Key, account: &str, uid: &str, cell: &Value) -> Result<Record> {
    let version = cell["version"].as_u64().ok_or(BAD_KEY)?;
    let record: Record = personal::open(key, account, uid, CELL, version, &string(cell, "sealed")?)?;
    Ok(Record { version, ..record })
}
/// Opens a record, refusing one older than the last.
fn accept(state: &mut Value, account: &str, key: &crypto::Key, uid: &str, cell: &Value) -> Result<Record> {
    let record = read(key, account, uid, cell)?;
    let mut seen: Seen = serde_json::from_value(state[SEEN][uid].clone()).unwrap_or_default();
    if !seen.admit(&record.share, record.version) {
        return Err("SHARING_KEY: The server returned an earlier record of who is in this budget.".into());
    }
    if !state[SEEN].is_object() {
        state[SEEN] = json!({});
    }
    state[SEEN][uid] = json!(seen);
    Ok(record)
}

/// Keeps in `b` only the records this device may go by. A budget left without one stays shut.
/// With each goes how far this device had come by the end of the last pass ([`Seen`]): the last
/// key that opened then is the least it takes from here on.
pub(super) fn check(library: &Library, key: &crypto::Key, b: &mut Value) -> Result<()> {
    let account = string(b, "accountId")?;
    let mut library = library.lock();
    let mut state = library.account_state(&account)?;
    let before = state[SEEN].clone();
    let mut rows = b["trust"].take();
    if let Some(rows) = rows.as_array_mut() {
        rows.retain_mut(|row| {
            let Some(uid) = row["uid"].as_str().map(str::to_owned) else { return false };
            let Ok(record) = accept(&mut state, &account, key, &uid, row) else { return false };
            row["least"] = json!(record.least);
            row["seen"] = state[SEEN][&uid].clone();
            true
        });
    }
    b[CHECKED] = rows;
    for cached in library.catalog_heads(&account)? {
        let head: Head = serde_json::from_value(cached.metadata).map_err(|e| e.to_string())?;
        let (Some(uid), Some(access)) = (&head.budget_uid, &head.access) else { continue };
        let Ok((_, owner)) = opened(key, b, &head) else { continue };
        let Some(row) = b[CHECKED].as_array_mut().into_iter().flatten().find(|row| row["uid"] == **uid) else { continue };
        let mut seen: Seen = serde_json::from_value(row["seen"].clone()).unwrap_or_default();
        seen.follow(access.epoch, &owner);
        row["seen"] = json!(seen);
        state[SEEN][uid] = json!(seen);
    }
    if state[SEEN] != before {
        library.set_account_state(&account, &state)?;
    }
    Ok(())
}
fn checked<'a>(b: &'a Value, uid: &str) -> Option<&'a Value> {
    b[CHECKED].as_array().into_iter().flatten().find(|row| row["uid"] == uid)
}
/// The record for a budget, as this pass began. [`check`] has been through them.
pub(super) fn of(key: &crypto::Key, b: &Value, uid: &str) -> Result<Record> {
    read(key, &string(b, "accountId")?, uid, checked(b, uid).ok_or(BAD_KEY)?)
}
/// How far this device has come with it.
pub(super) fn seen(b: &Value, uid: &str) -> Seen {
    checked(b, uid).and_then(|row| serde_json::from_value(row["seen"].clone()).ok()).unwrap_or_default()
}
/// The first key the owner's record lets this budget be written with.
pub(super) fn least(b: &Value, uid: &str) -> u64 {
    checked(b, uid).and_then(|row| row["least"].as_u64()).unwrap_or_default()
}

/// Whether a budget this account owns still has the key someone took with them.
pub(super) fn owing(library: &Library, b: &Value) -> Result<bool> {
    for cached in library.lock().catalog_heads(&string(b, "accountId")?)? {
        if owes_key(b, &serde_json::from_value(cached.metadata).map_err(|e| e.to_string())?) { return Ok(true); }
    }
    Ok(false)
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
        let (mut next, answer) = edit(current.clone())?;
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
                next.version = version;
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
        let (next, strangers) = record.admit("uid", "own", 1, &[mine.clone(), row("g", "accepted", &guest, &good)]).unwrap();
        assert!(strangers.is_empty() && next.members["g"] == guest && next.offers.is_empty());
        assert!(next.bound("private", "own"));
        assert!(!next.bound("different", "own") && !next.bound("private", "another"));
        assert!(next.admit("uid", "own", 1, &[mine.clone(), mine.clone()]).is_err());
        let mut expired = record.clone();
        expired.offers.get_mut("g").unwrap().expires = "2001-01-01T00:00:00Z".into();
        let mut timely = row("g", "accepted", &guest, &good);
        let when = "2000-12-30T12:00:00Z";
        timely["answeredAt"] = json!(when);
        timely["datedProof"] = json!(dated_proof(&secret, "uid", "g", &guest, when).unwrap());
        assert!(expired.admit("uid", "own", 1, &[mine.clone(), timely.clone()]).unwrap().1.is_empty());
        timely["answeredAt"] = json!("2000-12-31T12:00:00Z");
        assert_eq!(expired.admit("uid", "own", 1, &[mine.clone(), timely]).unwrap().1, ["g"]);
        assert_eq!(expired.admit("uid", "own", 1, &[mine.clone(), row("g", "accepted", &guest, &good)]).unwrap().1, ["g"]);
        // The server put its own key, account or grant in the member's place.
        for forged in [row("g", "accepted", &other, &good), row("x", "accepted", &guest, &good), row("g", "active", &guest, &good),
            row("g", "accepted", &Person { account_id: "guest".into(), contact: other.contact.clone() }, &good)] {
            let (next, strangers) = record.admit("uid", "own", 1, &[mine.clone(), forged]).unwrap();
            assert!(next.members.is_empty() && strangers.len() == 1);
        }
        // Someone let in stays known, whoever left doesn't, and a changed key is a stranger's.
        assert_eq!(next.admit("uid", "own", 1, &[mine.clone(), row("g", "active", &guest, "")]).unwrap(), (next.clone(), vec![]));
        // Whoever leaves takes the key along, so the next save waits for a new one.
        let left = next.admit("uid", "own", 1, &[mine.clone()]).unwrap().0;
        assert!(left.members.is_empty() && left.least == 2);
        assert_eq!((next.least, left.admit("uid", "own", 5, &[mine.clone()]).unwrap().0.least), (0, 2));
        let swapped = Person { account_id: "guest".into(), contact: other.contact.clone() };
        assert_eq!(next.admit("uid", "own", 1, &[mine, row("g", "active", &swapped, "")]).unwrap().1, ["g"]);
    }

    #[test]
    fn an_earlier_record_never_passes_for_the_latest() {
        let mut seen = Seen::default();
        assert!(seen.admit("first", 1) && seen.admit("first", 4) && seen.admit("first", 4));
        assert!(!seen.admit("first", 3));
        assert!(!seen.admit("unknown", 3));
        assert!(!seen.admit("unknown", 4));
        assert!(seen.admit("second", 5));
        assert!(!seen.admit("first", 6));
        assert!(seen.admit("second", 6));
        let mut fresh = Seen::default();
        assert!(fresh.admit("new owner", 2));
        fresh.epoch = 5;
        assert!(!fresh.admit("former grant", 1));
        assert_eq!(fresh.epoch, 5);
    }

    #[test]
    fn an_earlier_key_or_owner_never_passes_for_the_latest() {
        let owner = |from: u64, seed: u8| Owner { from, contact: person("owner", seed).contact };
        let (first, second) = (owner(0, 1), owner(5, 2));
        let mut seen = Seen::default();
        assert!(seen.admit("share", 1) && seen.allows(1, &[first.clone()]));
        seen.follow(4, &first);
        assert!(seen.allows(4, &[first.clone()]) && !seen.allows(3, &[first.clone()]));
        // Handed over. The former owner can't take the budget back by leaving that out.
        let path = [first.clone(), second.clone()];
        assert!(seen.allows(5, &path));
        seen.follow(5, &second);
        assert!(seen.allows(6, &path) && !seen.allows(9, &[first.clone()]));
        assert!(!seen.allows(9, &[first.clone(), Owner { from: 5, contact: first.contact.clone() }]));
        // The next record of the same share changes none of that; sharing again starts over.
        assert!(seen.admit("share", 2) && !seen.allows(4, &path));
        assert!(!seen.admit("again", 1));
        assert!(seen.admit("again", 3) && seen.allows(1, &[first]));
    }
}
