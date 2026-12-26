//! What an owner's device does: let people in, put them out, change the key and hand the budget
//! over. The record of people changes first and the server second, so a device that stops halfway
//! leaves the server behind, never ahead: someone it lists and the record doesn't is put out.
use super::*;
use super::super::read::Verified;
use crate::cloud::codes;
use urbudget_core::audience::View;
use urbudget_core::sync_storage::OwnRecord;

/// What an invitation carries to the person it is given to, outside the server. It travels as a
/// link ([`codes::invitation`]), inside a message people can send as it is.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Invitation {
    uid: String,
    grant: String,
    owner: Contact,
    secret: String,
}
// A display reference to match a message or QR to its preview. It is neither
// an invitation credential nor evidence of membership. No budget name leaves the device.
fn reference(grant: &str) -> String {
    let digest = hash(format!("invitation-display/1/{grant}").as_bytes());
    format!("{}-{}", &digest[..4], &digest[4..8]).to_ascii_uppercase()
}

fn check_recipient(person: &str, signed_in: Option<&str>, roster: &Value) -> Result<()> {
    let matches = |email: &str| email.trim().eq_ignore_ascii_case(person);
    if signed_in.is_some_and(matches) {
        return Err(t!("This is your own address. Sign in on your other device instead."));
    }
    if let Some(row) = roster.as_array().into_iter().flatten()
        .find(|p| p["email"].as_str().is_some_and(matches)) {
        return Err(if row["status"] == "invited" {
            t!("Already invited. Choose Show invitation or withdraw it first.")
        } else {
            t!("Already listed. Check their role.")
        });
    }
    Ok(())
}

impl Invitation {
    /// What the owner passes on: a message to send, and a code to scan when the two are together.
    fn pass_on(&self, person: &str, expires: &str) -> Result<Value> {
        let label = t!("Invitation {reference}", reference = reference(&self.grant));
        let link = codes::invitation(&serde_json::to_vec(self).map_err(|e| e.to_string())?);
        Ok(json!({
            "invitation": link,
            "qr": codes::drawn(&link)?,
            "person": person,
            "message": format!("{label}\n{}\n\n{link}", t!("Join my budget in UrBudget (urbudget.app). Sign in there as {person}, open Account & sync, then Shared budgets, choose Join a budget and paste this whole message.", person = person)),
            "notice": format!("{label}\n{} {}", t!("Send this to {person} privately. It works once, until {date}.", person = person, date = panel::day(expires)), t!("UrBudget won't send an email.")),
        }))
    }
    /// The one in what somebody pasted, scanned or opened.
    fn read(text: &str) -> Result<Self> {
        let invalid = || t!("This invitation isn't complete. Ask for it again.");
        let raw = codes::invitation_in(text)?.ok_or_else(invalid)?;
        let invitation: Self = serde_json::from_slice(&raw).map_err(|_| invalid())?;
        if BASE64.decode(&invitation.secret).map_or(true, |s| s.len() != 32) {
            return Err(invalid());
        }
        Ok(invitation)
    }
}

/// The owner's record, written now if the budget was just handed to this account.
async fn owned(transport: &Transport<'_>, library: &Library, b: &Value, key: &crypto::Key, head: &Head) -> Result<Record> {
    let uid = head.budget_uid.as_deref().ok_or(BAD_KEY)?;
    let record = trust::of(key, b, uid)?;
    if !record.bound(&head.budget_id, &record.grant) || head.access.as_ref().is_some_and(|a| a.grant != record.grant) {
        return Err(BAD_KEY.into());
    }
    if head.access.is_some() {
        // Only a device that opens the budget manages it: its key says how recent the record is.
        content(key, b, head)?;
    }
    if record.owner {
        return Ok(record);
    }
    let (keys, account) = (Keys::open(key, b)?, string(b, "accountId")?);
    let a = head.access.as_ref().filter(|a| a.role == "owner").ok_or_else(|| format!("OWNER_REQUIRED: {}", t!("Only the owner can do that with a shared budget.")))?;
    let owners = owners(&keys, &record, uid, &account, a)?;
    let me = owners.last().filter(|o| o.contact == keys.contact()).ok_or(BAD_KEY)?;
    let epoch = me.from - 1;
    let handed = a.introductions.iter().find(|i| i.epoch == epoch).ok_or(BAD_KEY)?;
    let letter = letter(&keys, &owners, &Seat { uid, epoch, grant: &a.grant, account: &account }, &handed.sealed)?;
    Ok(trust::change(transport, library, b, key, uid, |current| Ok((match current {
        Some(record) if record.owner && record.bound(&head.budget_id, &a.grant) => record,
        Some(record) if !record.bound(&head.budget_id, &a.grant) => return Err(BAD_KEY.into()),
        // The former owner has the key it came with.
        _ => Record { owners: owners.clone(), least: me.from, ..Record::owned(&head.budget_id, &a.grant, keys.contact(), 0, letter.members.clone()) },
    }, ()))).await?.0)
}

/// Everyone the next key goes to.
pub(in super::super) struct House {
    keys: Keys,
    record: Record,
    scope: Value,
    uid: String,
    grant: String,
    account: String,
    epoch: u64,
    /// The server is waiting for a new key, or the record asks for one.
    due: bool,
    /// Whom the server says agreed to take the budget over.
    heir: Option<String>,
    /// Members the server isn't letting in now.
    waiting: Vec<String>,
}
impl House {
    /// `None` when the list has to be read again first: it moved on, or someone was put out.
    pub(in super::super) async fn open(transport: &Transport<'_>, library: &Library, b: &Value, key: &crypto::Key, head: &Head, scope: &Value) -> Result<Option<Self>> {
        let (uid, grant) = (string(scope, "uid")?, string(scope, "grant")?);
        let mut record = owned(transport, library, b, key, head).await?;
        let epoch = scope["epoch"].as_u64().ok_or(BAD_KEY)?;
        if epoch != head.access.as_ref().map_or(0, |a| a.epoch) {
            // Another of the owner's devices changed the key meanwhile. This one goes by a key it
            // opened itself, never by a number alone.
            super::super::super::live::signal(transport.auth.cloud);
            return Ok(None);
        }
        if head.budget_uid.as_deref() != Some(&uid) || !record.bound(&head.budget_id, &grant) {
            return Err(BAD_KEY.into());
        }
        let list = query(transport, b, &format!("/sharing/{uid}/roster")).await?;
        let rows = list["readers"].as_array().ok_or(BAD_KEY)?;
        if rows.is_empty() || rows.iter().any(|row| row["roster"] != scope["roster"]) {
            super::super::super::live::signal(transport.auth.cloud);
            return Ok(None);
        }
        if !rows.iter().any(|r| r["grantId"] == grant && r["accountId"] == b["accountId"] && r["role"] == "owner") {
            return Err(BAD_KEY.into());
        }
        let (next, strangers) = record.admit(&uid, &grant, epoch, rows)?;
        if next != record || !strangers.is_empty() {
            // Judged again by the latest record: another of the owner's devices may know them.
            let (latest, strangers) = trust::change(transport, library, b, key, &uid,
                |current| current.filter(|r| r.owner && r.bound(&head.budget_id, &grant)).ok_or(BAD_KEY)?.admit(&uid, &grant, epoch, rows)).await?;
            let mut roster = scope["roster"].clone();
            for stranger in &strangers {
                roster = membership(transport, b, &json!({"uid":uid,"action":"remove","grant":stranger,"roster":roster})).await?["roster"].clone();
            }
            if !strangers.is_empty() {
                super::super::super::live::signal(transport.auth.cloud);
                return Ok(None);
            }
            record = latest;
        }
        let waiting = |row: &&Value| row["status"] == "waiting";
        Ok(Some(Self {
            keys: Keys::open(key, b)?,
            account: string(b, "accountId")?,
            epoch,
            due: epoch == 0 || epoch < record.least || rows.iter().any(|row| row["rotating"] == 1 || row["successor"].is_string() || row["keyed"] == 0 && !waiting(&row)),
            heir: rows[0]["successor"].as_str().map(str::to_owned),
            waiting: rows.iter().filter(waiting).filter_map(|row| row["grantId"].as_str().map(str::to_owned)).collect(),
            record,
            scope: scope.clone(),
            uid,
            grant,
        }))
    }
    /// A new key for the budget: `context` for what it seals, and the request's `resource`.
    pub(in super::super) fn rekey(&self, context: &mut Value) -> Result<(Secret, Value)> {
        let key = Zeroizing::new(crypto::random::<32>()?);
        super::context(context, &self.uid, self.epoch + 1);
        let mut resource = self.scope.clone();
        resource["wraps"] = json!(self.seal(&key)?);
        if let Some(heir) = &self.heir { resource["successor"] = json!(heir); }
        Ok((key, resource))
    }
    /// Its envelopes: for the owner and everyone let in, or on a hand-over for everyone but the
    /// owner, each naming the new one.
    fn seal(&self, key: &crypto::Key) -> Result<Vec<Value>> {
        let heir = match &self.heir {
            Some(grant) if self.record.successor.as_ref() == Some(grant) => Some((grant, self.record.members.get(grant).ok_or(BAD_KEY)?)),
            // The server says someone agreed whom this owner never chose.
            Some(_) => return Err("SHARING_HOLD: This owner didn't offer the budget to that member.".into()),
            None => None,
        };
        if heir.is_some() && !self.waiting.is_empty() {
            // Whoever gets no envelope now couldn't tell who the new owner is.
            return Err("SHARING_HOLD: Someone who joined can't be given a key yet.".into());
        }
        let me = Person { account_id: self.account.clone(), contact: self.keys.contact() };
        let members = self.record.members.iter().filter(|(grant, _)| !self.waiting.contains(grant));
        members.chain(heir.is_none().then_some((&self.grant, &me))).map(|(grant, who)| {
            let mut letter = Letter::new(key);
            if *grant == self.grant { letter.record = self.record.version; }
            if let Some((next, person)) = heir {
                letter.next = Some(person.contact.clone());
                if grant == next {
                    letter.members = self.record.members.iter().filter(|(g, _)| *g != next).map(|(g, p)| (g.clone(), p.clone())).collect();
                }
            }
            self.keys.seal(&Seat { uid: &self.uid, epoch: self.epoch + 1, grant, account: &who.account_id }, &who.contact, &letter)
        }).collect()
    }
}

/// Publishes the budget as it is on the server under a new key. The first time, that is what
/// makes it a shared one: the owner's own fields leave it for their own record. With `put_back`,
/// the owner chose the last state that opens over the server's copy ([`restore`]).
async fn rekey(transport: &Transport<'_>, db: &Database, library: &Library, b: &Value, key: &crypto::Key, head: &Head, house: &House, put_back: Option<(&restore::Source, &Value)>) -> Result<()> {
    let (account, uid) = (&house.account, &house.uid);
    let (budget, writers) = if let Some((source, row)) = put_back {
        let copy = restore::copy(db, library, account, head)?;
        if restore::Source::select(head, row, copy.as_ref().map(|p| &p.0)).as_ref() != Some(source) {
            restore::invalidate(library, account, uid)?;
            return Err(panel::changed());
        }
        let result = transport.read_sound(b, key, account, head, copy.as_ref().map(|(binding, own)| Verified::shared(binding, own)), source).await;
        if let Err(error) = &result {
            if error.starts_with("UNREADABLE:") || crate::format::is_update_required(error) {
                restore::invalidate(library, account, uid)?;
            }
        }
        result?
    } else {
        // The server's copy, even if this device has an open editor or edits of its own.
        transport.read_stream(b, key, account, head, None).await?
    };
    let mut view = View::default();
    if house.epoch == 0 {
        let own = personal::pull(transport, b, key, uid, OwnRecord::default()).await?;
        personal::push(transport, b, key, uid, own, view.personal(&budget)).await?;
    } else {
        view.learn(&budget);
    }
    let operation = budgets::new_id();
    let mut context = json!({"format":"v2","operationId":operation,"parentVersion":head.version,"incarnation":head.incarnation});
    let (secret, resource) = house.rekey(&mut context)?;
    let (bytes, payload) = publish::encode(&secret, &mut context, &view.shared(&budget), &view.shared_writers(&writers), None)?;
    let manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":operation,"kind":"update",
        "keyGeneration":b["keyGeneration"],"catalogEpoch":b["catalogEpoch"],"budgetId":head.budget_id,"expectedVersion":head.version,
        "incarnation":head.incarnation,"payload":payload,"resource":resource});
    library.lock().prepare_delivery(account, &operation, None, &manifest, &bytes, &payload.meta, &hash(canonical(&manifest).as_bytes()))?;
    let receipt = deliver(transport, db, library, account).await?.ok_or("Missing key change receipt")?;
    match receipt["code"].as_str() {
        // The budget or its people moved on first. The next pass looks again.
        _ if receipt["outcome"] == "accepted" => {}
        Some("conflict" | "access_changed") => {}
        _ => return accepted(&receipt),
    }
    super::super::super::live::signal(transport.auth.cloud);
    Ok(())
}

/// Does what only an owner's device can: a new key after someone left, a key for someone who
/// joined, a hand-over both agreed to.
pub(in super::super) async fn maintain(transport: &Transport<'_>, db: &Database, library: &Library, b: &Value, key: &crypto::Key) -> Result<()> {
    if b["sharingKey"].is_null() || b["publicationPaused"] == true || prepare_backoff(b).is_some() {
        return Ok(());
    }
    let account = string(b, "accountId")?;
    // What the server doesn't know of: the owner's record asks for a key, or the owner for a copy.
    let asked: BTreeMap<_, _> = restore::all(library, &account)?.into_iter().filter(|(_, s)| s.asked && s.source.is_some()).collect();
    let owed = |r: &Value| r["role"] == "owner" && r["epoch"].as_u64() < Some(trust::least(b, r["uid"].as_str().unwrap_or_default()));
    if b["sharingMaintenance"] != true && asked.is_empty() && !trust::owing(library, b)? {
        return Ok(());
    }
    let list = query(transport, b, if asked.is_empty() { "/sharing/resources" } else { "/sharing/resources?manage=1" }).await?;
    let mut last = Ok(());
    for r in list["resources"].as_array().ok_or("Invalid resource list")?.iter()
        .filter(|r| r["maintenance"] == 1 || owed(r) || r["uid"].as_str().is_some_and(|uid| asked.contains_key(uid))) {
        if library.lock().pending_delivery(&account)?.is_some() {
            break;
        }
        let done: Result<()> = async {
            let head = head_for(library, &account, &string(r, "budgetId")?)?.ok_or("Missing source for key change")?;
            if head.state != "active" { return Ok(()); }
            if head.budget_uid.as_deref() != r["uid"].as_str() || !effects_stream(&head) {
                return Err("SHARING_SOURCE: A verified ordered checkpoint is required.".into());
            }
            let scope = json!({"uid":r["uid"],"grant":r["grantId"],"epoch":r["epoch"],"roster":r["roster"],"writeRevision":r["writeRevision"]});
            let put_back = head.budget_uid.as_ref().and_then(|uid| asked.get(uid))
                .filter(|s| s.version == head.version).and_then(|s| s.source.as_ref()).map(|source| (source, r));
            match House::open(transport, library, b, key, &head, &scope).await? {
                Some(house) if house.due || put_back.is_some() => rekey(transport, db, library, b, key, &head, &house, put_back).await,
                _ => Ok(()),
            }
        }.await;
        match done {
            Err(error) if personal::changed_elsewhere(&error) || error.starts_with("access_changed:") =>
                super::super::super::live::signal(transport.auth.cloud),
            Err(error) => last = Err(error),
            Ok(()) => {}
        }
    }
    last
}

async fn membership(transport: &Transport<'_>, b: &Value, body: &Value) -> Result<Value> {
    transport.read_json(transport.scoped(Method::POST, "/sharing/membership", b)?.json(body)).await
}

/// Something someone does to a shared budget, by the names the apps send. None of the apps ever
/// has a key: `invite` answers with what to pass on, `code` with the same again while it lasts,
/// and `accept` takes it. `{action, uid, grant?, role?}`, or `{action: "accept", invitation}`.
pub(in super::super) async fn command(cloud: &Cloud, db: &Database, library: &Library, c: &Value) -> Result<Value> {
    let action = string(c, "action")?;
    panel::check_account(cloud, c)?;
    if crate::format::COMPATIBILITY_RELEASE && matches!(action.as_str(), "promote" | "invite" | "code" | "accept" | "preview") {
        return Err(t!("This change needs a newer version of UrBudget. Nothing was changed."));
    }
    if matches!(action.as_str(), "accept" | "preview" | "decline") {
        return answer_invitation(cloud, library, c, &action).await;
    }
    let (account, transport, mut b) = connect(cloud, library).await?;
    let key = held_key(cloud, &account, &b).ok_or_else(|| t!("Unlock sync on this device first."))?;
    ensure(&transport, library, &mut b, &key).await?;
    let uid = string(c, "uid")?;
    let list = query(&transport, &b, if matches!(action.as_str(), "restore" | "invite" | "code") { "/sharing/resources?manage=1" } else { "/sharing/resources" }).await?;
    let mine = list["resources"].as_array().into_iter().flatten().find(|r| r["uid"] == *uid).ok_or("That budget no longer exists.")?;
    // A confirmation made before a role change, rejoin or transfer is no longer valid.
    if c.get("roster").is_some_and(|n| n != &mine["roster"]) ||
        c.get("mine").is_some_and(|id| id != &mine["grantId"]) {
        return Err(panel::changed());
    }
    if action == "invite" && !matches!(c["role"].as_str(), Some("viewer" | "editor")) {
        return Err(panel::changed());
    }
    if action == "consent" {
        // Accept sponsorship only from a device which can actually read this grant and epoch.
        let head = head_for(library, &account, &string(mine, "budgetId")?)?.ok_or_else(panel::changed)?;
        let access = head.access.as_ref().ok_or_else(panel::changed)?;
        if head.budget_uid.as_deref() != Some(&uid) || mine["grantId"] != access.grant ||
            mine["epoch"] != access.epoch || mine["offered"] != 1 {
            return Err(panel::changed());
        }
        content(&key, &b, &head)?;
    }
    if action == "restore" {
        if mine["role"] != "owner" { return Err(panel::changed()); }
        let head = head_for(library, &account, &string(mine, "budgetId")?)?.ok_or_else(panel::changed)?;
        let copy = restore::copy(db, library, &account, &head)?;
        let source = restore::Source::select(&head, mine, copy.as_ref().map(|p| &p.0)).ok_or_else(panel::changed)?;
        if head.budget_uid.as_deref() != Some(&uid) || head.version != c["version"]
            || c["source"] != source.token() || c["mine"] != mine["grantId"] || c["roster"] != mine["roster"]
            || (c["newer"] == true && mine["savedBy"].is_string()) {
            return Err(panel::changed());
        }
        return restore::ask(cloud, library, &account, &uid, &head.version, &c["newer"], source);
    }
    let mut grant = match c["grant"].as_str() { Some(grant) => grant.to_owned(), None => string(mine, "grantId")? };
    let mut answer = json!({});
    if action == "promote" {
        let remote = string(c, "budgetId")?;
        let head = head_for(library, &account, &remote)?.ok_or(BAD_KEY)?;
        if mine["budgetId"] != remote || mine["role"] != "owner" || mine["grantId"] != grant
            || !effects_stream(&head) || head.budget_uid.as_deref() != Some(&uid) || head.access.is_some() || head.state != "active" {
            return Err(BAD_KEY.into());
        }
        let me = Keys::open(&key, &b)?.contact();
        trust::change(&transport, library, &b, &key, &uid, |current| Ok((match current {
            Some(record) if record.owner && record.bound(&remote, &grant) => record,
            _ => Record::owned(&remote, &grant, me.clone(), 1, BTreeMap::new()),
        }, ()))).await?;
    } else if !matches!(action.as_str(), "leave" | "consent") && !(action == "cancel" && mine["role"] != "owner") {
        let head = head_for(library, &account, &string(mine, "budgetId")?)?.ok_or("That budget no longer exists.")?;
        let owner = owned(&transport, library, &b, &key, &head).await?;
        if head.budget_uid.as_deref() != Some(&uid) || !owner.bound(&head.budget_id, &string(mine, "grantId")?) {
            return Err(BAD_KEY.into());
        }
        let epoch = head.access.as_ref().map_or(0, |a| a.epoch);
        let person = c["email"].as_str().unwrap_or_default().trim();
        let pass_on = |record: &Record, grant: &str| -> Result<Value> {
            // Accepted, withdrawn or run out meanwhile.
            let offer = record.offers.get(grant).filter(|o| chrono::DateTime::parse_from_rfc3339(&o.expires).is_ok_and(|t| t > chrono::Utc::now())).ok_or_else(panel::changed)?;
            let owner = record.owners.last().ok_or(BAD_KEY)?.contact.clone();
            Invitation { uid: uid.clone(), grant: grant.into(), owner, secret: offer.secret.clone() }.pass_on(person, &offer.expires)
        };
        if action == "code" {
            let email = mine["people"].as_array().into_iter().flatten()
                .find(|p| p["grant"] == grant && p["status"] == "invited")
                .and_then(|p| p["email"].as_str()).ok_or_else(panel::changed)?;
            if !email.eq_ignore_ascii_case(person) { return Err(panel::changed()); }
            return pass_on(&owner, &grant);
        }
        let secret = BASE64.encode(crypto::random::<32>()?);
        if action == "invite" {
            if person.is_empty() || person.len() > 1024 {
                return Err("invalid_email: Enter a valid email address.".into());
            }
            check_recipient(person, cloud.email().as_deref(), &mine["people"])?;
            grant = budgets::new_id();
        }
        let now = chrono::Utc::now();
        let (record, ()) = trust::change(&transport, library, &b, &key, &uid, |current| {
            let mut record = current.filter(|r| r.owner && r.share == owner.share).ok_or(BAD_KEY)?;
            match action.as_str() {
                "invite" => {
                    // Someone who joined in time may still be waiting for an
                    // owner to inspect the response. Retain their challenge.
                    record.offers.retain(|id, offer| {
                        chrono::DateTime::parse_from_rfc3339(&offer.expires).is_ok_and(|t| t > now)
                            || mine["people"].as_array().into_iter().flatten().any(|p| p["grant"] == *id)
                    });
                    let expires = (now + chrono::Duration::days(7)).to_rfc3339();
                    record.offers.insert(grant.clone(), Offer { secret: secret.clone(), expires });
                }
                "offer" => {
                    if !record.members.contains_key(&grant) { return Err(t!("That person isn't in this budget.")); }
                    record.successor = Some(grant.clone());
                }
                // Either ends an offer to hand the budget over, on the server as here.
                "remove" => {
                    record.put_out(&grant, epoch);
                    record.offers.remove(&grant);
                    record.successor = None;
                }
                "role" | "cancel" => record.successor = None,
                _ => return Err(format!("Unknown sharing action: {action}")),
            }
            Ok((record, ()))
        }).await?;
        if action == "invite" {
            answer = pass_on(&record, &grant)?;
        }
    }
    let done = membership(&transport, &b, &json!({"uid":uid,"action":action,"grant":grant,"roster":mine["roster"],"role":c["role"],"email":c["email"]})).await?;
    answer["grant"] = done["grant"].clone();
    super::super::super::live::signal(cloud);
    Ok(answer)
}

/// Whether the shared budget `uid` is here for the account signed in: it joined before, or owns it.
fn has(cloud: &Cloud, library: &Library, uid: &str) -> bool {
    let (Some(account), Ok(entries)) = (cloud.selected_account(), library.lock().sync_entries()) else { return false };
    entries.iter().any(|entry| shared_with(entry, &account, uid))
}
fn shared_with(entry: &budgets::Listing, account: &str, uid: &str) -> bool {
    entry.account_id.as_deref() == Some(account) && entry.budget_uid.as_deref() == Some(uid)
        && entry.access.is_some() && entry.closed.is_none() && entry.lifecycle == "active"
}

/// Joins a budget with the invitation its owner passed on. An account that doesn't sync yet
/// claims it first, which is what lets it set sync up, and answers `{needsSync: true}`.
async fn answer_invitation(cloud: &Cloud, library: &Library, c: &Value, action: &str) -> Result<Value> {
    let invitation = Invitation::read(c["invitation"].as_str().unwrap_or_default())?;
    let (uid, grant) = (&invitation.uid, &invitation.grant);
    let invalid = || t!("This invitation isn't complete. Ask for it again.");
    // Only the grant goes over the wire. The owner contact must match the private invitation.
    let transport = Transport::new(cloud, String::new())?;
    let preview = transport.json(Method::POST, "/sharing/preview", Some(json!({"grant":grant}))).await.map_err(|error| match cloud.email() {
        // The server says no more than that, so nobody learns whose it is by trying. An invitation
        // works once: opened again, it's this device that knows they're in.
        Some(_) if error.starts_with("invitation_unavailable:") && has(cloud, library, uid) => t!("You already have this budget. It's under Shared budgets."),
        Some(person) if error.starts_with("invitation_unavailable:") =>
            t!("This invitation doesn't work for {person}. It may be for another address, or have expired or been withdrawn.", person = person),
        _ => error,
    })?;
    if preview["uid"] != *uid || preview["keyId"] != invitation.owner.key_id ||
        preview["publicKey"] != invitation.owner.public_key {
        return Err(invalid());
    }
    match action {
        "preview" => {
            let mut result = panel::preview(&preview)?;
            let label = t!("Invitation {reference}", reference = reference(grant));
            let note = string(&result["preview"], "note")?;
            result["preview"]["note"] = json!(format!("{label}\n{note}"));
            return Ok(result);
        },
        "decline" => return transport.json(Method::POST, "/sharing/decline", Some(json!({"grant":grant}))).await,
        _ => {}
    }
    let mut last = String::new();
    for _ in 0..3 {
        let claimed = transport.json(Method::POST, "/sharing/claim", Some(json!({"grant":grant}))).await?;
        if claimed["uid"] != *uid || claimed["role"] != preview["role"] { return Err(invalid()); }
        let (account, b) = probe_bootstrap(cloud, library).await?.ok_or("OFFLINE: Sync will retry when a connection is available.")?;
        let Some(key) = held_key(cloud, &account, &b).filter(|_| b["protocol"] == 2) else { return Ok(json!({"needsSync":true})) };
        let (account, transport, mut b) = connect_bootstrap(cloud, library, account, b).await?;
        ensure(&transport, library, &mut b, &key).await?;
        // Whom to believe comes with the invitation and is written down before joining.
        let owner = Owner { from: 0, contact: invitation.owner.clone() };
        trust::change(&transport, library, &b, &key, uid,
            |_| Ok((Record { remote: format!("grant_{grant}"), grant: grant.clone(), share: grant.clone(), owners: vec![owner.clone()], ..Record::default() }, ()))).await?;
        let me = Person { account_id: account, contact: Keys::open(&key, &b)?.contact() };
        let proof = trust::proof(&invitation.secret, uid, grant, &me)?;
        let at = chrono::Utc::now().to_rfc3339();
        let dated = trust::dated_proof(&invitation.secret, uid, grant, &me, &at)?;
        match membership(&transport, &b, &json!({"uid":uid,"action":"accept","grant":grant,
            "roster":claimed["roster"],"proof":proof,"answeredAt":at,"datedProof":dated})).await {
            Ok(_) => {
                super::super::super::live::signal(cloud);
                return Ok(json!({"uid":uid,"role":claimed["role"]}));
            }
            // Someone else joined or left meanwhile.
            Err(error) if error.starts_with("access_changed:") => last = error,
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use urbudget_core::gate::Answer;

    #[test]
    fn only_a_shared_budget_this_account_can_open_is_one_it_has() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        urbudget_core::gate::install(folder.path(), std::sync::Arc::new(|account| if account == "sam" { Answer::Open } else { Answer::SignIn }));
        let mut catalog = runtime.library.lock();
        for (account, remote, uid, access) in [("sam", "grant_1", "shared", json!({"role": "viewer"})), ("sam", "own", "private", Value::Null), ("lina", "grant_2", "hers", json!({"role": "viewer"}))] {
            catalog.observe_catalog(&budgets::CatalogHead {
                account_id: account.into(), key_generation: "1".into(), catalog_epoch: "epoch".into(), budget_id: remote.into(), incarnation: "first".into(),
                version: "1".into(), state: "active".into(), name: uid.into(), currency: "SAR".into(), metadata: json!({"budgetUid": uid, "access": access}),
            }).unwrap();
        }
        let entries = catalog.sync_entries().unwrap();
        let had = |account: &str, uid: &str| entries.iter().any(|entry| shared_with(entry, account, uid));
        assert!(had("sam", "shared"));
        assert!(!had("sam", "private"), "a budget nobody shares takes no invitations");
        assert!(!had("lina", "hers"), "closed until she signs in here");
        assert!(!had("sam", "hers"));
        assert!(!had("sam", "unknown"));
    }
}

#[cfg(test)]
mod invitation_guidance {
    use super::*;

    #[test]
    fn rejects_self_and_existing_people_before_writing_an_offer() {
        let rows = json!([{"email":"SAM@example.test","status":"invited"},{"email":"member@example.test","status":"active"}]);
        let check = |person| check_recipient(person, Some("me@example.test"), &rows);
        assert_eq!(check("ME@example.test").unwrap_err(), t!("This is your own address. Sign in on your other device instead."));
        assert_eq!(check("sam@example.test").unwrap_err(), t!("Already invited. Choose Show invitation or withdraw it first."));
        assert_eq!(check("member@example.test").unwrap_err(), t!("Already listed. Check their role."));
        assert!(check("new@example.test").is_ok());
        assert_ne!(reference("grantA"), reference("grantB"));
        assert_eq!(reference("grantA"), reference("grantA"));
    }
}
