//! What the sharing screens show, the same in every app: whose budget it is, who is in it and
//! what can be done now, each action with the words to ask about it and the request it sends.
//!
//! A roster suggests actions and authorizes none of them. Only the user's alias and verified
//! local name can identify a budget.
use super::*;

pub(super) fn changed() -> String {
    t!("Access changed. Refresh and try again.")
}

pub(super) fn check_account(cloud: &Cloud, c: &Value) -> Result<()> {
    if c.get("forEmail")
        .is_some_and(|s| cloud.email().as_deref() != s.as_str())
    {
        return Err(changed());
    }
    Ok(())
}

fn role_label(person: &Value) -> Result<String> {
    budgets::role_label(&string(person, "role")?).map_err(|_| changed())
}

/// What someone given `role` can do, said to the owner who gives it.
fn role_about(role: &str) -> String {
    if role == "viewer" {
        t!("Can view the full transaction history without changing it.")
    } else {
        t!("Can add and edit transactions and plans. Only the owner can share, export or delete the budget.")
    }
}

/// The same, said to the person who has it.
fn my_role(role: &str) -> String {
    if role == "viewer" {
        t!("You can view this budget and its history. Ask the owner for edit access.")
    } else {
        t!("You can edit transactions and plans. Only the owner can share, export or delete this budget.")
    }
}

fn waiting() -> String {
    t!("This shared budget is waiting for its owner's device. It syncs again once they open UrBudget.")
}

/// The day an invitation stops working, as people write it.
pub(super) fn day(at: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(at)
        .map(|at| crate::i18n::day_month(at.with_timezone(&chrono::Local).date_naive()))
        .unwrap_or_default()
}

/// One thing that can be done: its button and the request it sends. Without a `confirm` it is
/// done at once. With one it is asked about first, `detail` saying what follows from it.
struct Act(Value);
impl Act {
    fn new(label: String, request: Value) -> Self {
        Self(json!({"label":label,"request":request}))
    }
    fn on(r: &Value, label: String, name: &str, grant: &Value) -> Self {
        Self::new(label, json!({"action":name,"uid":r["uid"],"budgetId":r["budgetId"],
            "mine":r["grantId"],"grant":grant,"roster":r["roster"]}))
    }
    fn role(mut self, role: &str) -> Result<Self> {
        self.0["request"]["role"] = json!(role);
        self.0["label"] = json!(budgets::role_label(role)?);
        self.0["detail"] = json!(role_about(role));
        Ok(self)
    }
    fn asking(mut self, question: String, detail: String) -> Self {
        self.0["confirm"] = json!(question);
        self.0["detail"] = json!(detail);
        self
    }
    /// It takes something away: drawn as every app draws that.
    fn destructive(mut self) -> Self {
        self.0["destructive"] = json!(true);
        self
    }
}
/// Row by row: what to call a budget, the state it's in and what can be done with it.
#[derive(Default)]
struct Row {
    actions: Vec<Value>,
    people: Vec<Value>,
    /// Under the name: "Shared with 2 people".
    summary: Vec<String>,
    /// A sentence about something unfinished or in the way.
    note: Option<String>,
}
impl Row {
    fn can(&mut self, act: Act) {
        self.actions.push(act.0);
    }
}

pub(super) fn preview(v: &Value) -> Result<Value> {
    let role = string(v, "role")?;
    let join = Act::new(t!("Join budget"), json!({"action":"accept"}));
    let decline = Act::new(t!("Decline invitation"), json!({"action":"decline"}))
        .asking(t!("Decline this invitation?"), t!("It stops working. They can invite you again."))
        .destructive();
    Ok(json!({"preview":{
        "title":string(v,"email")?, "role":role, "info":role_label(v)?, "about":my_role(&role),
        "note":format!("{} {}", t!("Only join if you trust the sender. The owner can see your email address."), t!("Check the reference with the sender. The name appears after joining.")),
        "actions":[join.0, decline.0]
    }}))
}

fn guest(r: &Value, title: &str, active: bool, paid: bool) -> Row {
    let mut row = Row { summary: vec![t!("Shared with you")], ..Row::default() };
    let grant = &r["grantId"];
    if r["offered"] == 1 {
        row.note = Some(if r["consent"] == 1 {
            t!("Ownership accepted. Keep syncing until the transfer finishes.")
        } else if !active || r["rotating"] == 1 {
            t!("Wait for access to update before accepting ownership.")
        } else if !paid {
            format!("{} {}", t!("You've been offered this budget. If you accept, you pay for sync and its owner loses access."), t!("An active Sync plan is required to accept."))
        } else {
            t!("You've been offered this budget. If you accept, you pay for sync and its owner loses access.")
        });
        if active && paid && r["consent"] == 0 && r["rotating"] != 1 && r["status"] == "active" {
            row.can(Act::on(r, t!("Accept ownership"), "consent", grant).asking(
                t!("Take over “{budget}”?", budget = title),
                t!("You pay for sync from now on, and the previous owner loses access."),
            ));
        }
        row.can(Act::on(r, t!("Cancel transfer"), "cancel", grant));
    }
    if r["offered"] != 1 && (r["status"] != "active" || r["rotating"] == 1 || r["consent"] == 1) {
        row.note = Some(waiting());
    }
    row.can(Act::on(r, t!("Leave budget"), "leave", grant)
        .asking(t!("Leave “{budget}”?", budget = title), t!("It's removed from your devices, and you need a new invitation to come back."))
        .destructive());
    row
}

/// `kept`: this device holds the invitation, so it can be shown again.
fn member(r: &Value, p: &Value, active: bool, can_offer: bool, kept: bool) -> Result<Value> {
    let (grant, person) = (&p["grant"], string(p, "email")?);
    let mut row = Row::default();
    let mut tag = None;
    if p["status"] == "invited" {
        tag = Some(t!("Invited"));
        row.note = Some(t!("The invitation works until {date}.", date = day(p["expires"].as_str().unwrap_or_default())));
        if kept && !crate::format::COMPATIBILITY_RELEASE {
            let mut show = Act::on(r, t!("Show invitation"), "code", grant);
            show.0["request"]["email"] = json!(person);
            row.can(show);
        }
        row.can(Act::on(r, t!("Withdraw invitation"), "remove", grant).asking(
            t!("Withdraw the invitation to {person}?", person = person),
            t!("It stops working, even if they have it already."),
        ).destructive());
    } else {
        if p["offered"] == 1 {
            tag = Some(t!("Offered ownership"));
            row.note = Some(t!("If they accept, they pay for sync and you lose access to this budget."));
            row.can(Act::on(r, t!("Cancel transfer"), "cancel", grant));
        } else if p["status"] != "active" {
            tag = Some(t!("Joining"));
            row.note = Some(t!("They're in the next time UrBudget syncs on your device."));
        } else if active {
            let next = if p["role"] == "viewer" { "editor" } else { "viewer" };
            row.can(Act::on(r, String::new(), "role", grant).role(next)?);
            if can_offer {
                row.can(Act::on(r, t!("Transfer ownership"), "offer", grant).asking(
                    t!("Make {person} the owner?", person = person),
                    t!("If they accept, they pay for sync and you lose access to this budget."),
                ));
            }
        }
        row.can(Act::on(r, t!("Remove access"), "remove", grant).asking(
            t!("Remove {person}?", person = person),
            t!("They lose access the next time their devices sync. They can keep copies they already have."),
        ).destructive());
    }
    Ok(json!({"title":person,"role":p["role"],"info":role_label(p)?,"about":role_about(&string(p, "role")?),
        "tag":tag,"note":row.note,"actions":row.actions}))
}

/// The latest save can't be opened, so nothing new reaches anyone ([`restore`]): who made it, and
/// the way back to the last one that opens.
fn stuck(row: &mut Row, r: &Value, title: &str, stuck: &restore::Stuck) {
    let person = r["people"].as_array().into_iter().flatten().find(|p| p["grant"] == r["savedBy"]).and_then(|p| p["email"].as_str());
    if stuck.newer && r["savedBy"].is_string() {
        // Someone who is still here may well have updated first.
        row.note = Some(match person {
            Some(person) => t!("{person} changed this budget with a newer UrBudget. Update UrBudget on this device to open it.", person = person),
            None => t!("Update UrBudget to open this budget."),
        });
        return;
    }
    if stuck.asked {
        row.note = Some(t!("Access is being updated. It finishes the next time UrBudget syncs."));
        return;
    }
    let Some(source) = &stuck.source else { return };
    row.note = Some(match person {
        Some(person) => t!("The last change, by {person}, can't be opened.", person = person),
        None => t!("The last change can't be opened."),
    });
    let mut restore = Act::on(r, t!("Restore last readable version"), "restore", &r["grantId"]);
    let request = &mut restore.0["request"];
    request["version"] = json!(stuck.version);
    request["newer"] = json!(stuck.newer);
    request["source"] = json!(source.token());
    row.can(restore.asking(t!("Restore “{budget}” for everyone?", budget = title),
        t!("Update UrBudget first. This restores the last verified version available here or in encrypted history. Later changes may be lost for everyone.")
    ).destructive());
}

/// A budget this account shares already.
fn owned(r: &Value, active: bool, paid: bool, admitting: bool, offers: &BTreeMap<String, Offer>) -> Result<Row> {
    let mut row = Row::default();
    let members = r["people"].as_array().ok_or_else(changed)?;
    let settling = r["rotating"] == 1 || r["consent"] == 1;
    let offered = members.iter().any(|p| p["offered"] == 1);
    let joining = members.iter().any(|p| p["status"] == "accepted");
    let can_offer = !settling && !offered && !joining;
    for p in members {
        let kept = p["grant"].as_str().is_some_and(|grant| offers.contains_key(grant));
        row.people.push(member(r, p, active, can_offer, kept)?);
    }
    let invited = members.iter().filter(|p| p["status"] == "invited").count();
    let count = members.len() - invited;
    if count > 0 {
        row.summary.push(t!("Shared with {count|# person|# people}", count = count));
    }
    if invited > 0 {
        row.summary.push(t!("{count|# invitation|# invitations} waiting", count = invited));
    }
    if members.is_empty() {
        row.summary.push(t!("Only you so far"));
    }
    if admitting && active && can_offer && members.len() < 7 {
        for role in ["viewer", "editor"] {
            row.can(Act::on(r, String::new(), "invite", &r["grantId"]).role(role)?);
        }
    } else if active {
        // Why nobody can be invited now.
        row.note = Some(if settling {
            t!("Access is being updated. It finishes the next time UrBudget syncs.")
        } else if offered {
            t!("Cancel the transfer to invite someone.")
        } else if joining {
            t!("Someone is joining. You can invite another person once they're in.")
        } else if !paid {
            t!("Renew Sync to invite people.")
        } else if !admitting {
            t!("New invitations are paused for now. Try again later.")
        } else {
            t!("This budget has all the people it can hold. Remove someone to invite another.")
        });
    }
    Ok(row)
}

pub(in super::super) async fn load(
    cloud: &Cloud,
    db: &Database,
    library: &Library,
    params: &Value,
) -> Result<Value> {
    check_account(cloud, params)?;
    let (account, b) = probe_bootstrap(cloud, library).await?.ok_or_else(changed)?;
    let mut result = json!({"rows":[],"join":t!("Invitation"),"setup":t!("Turn on or unlock sync on this device, and you'll join right after.")});
    if crate::format::COMPATIBILITY_RELEASE || b["admissions"] != true {
        result["join"] = Value::Null;
    }
    let Some(key) = held_key(cloud, &account, &b).filter(|_| b["protocol"] == 2) else {
        // Someone with no key yet has nothing here to unlock.
        if b["keyGeneration"].is_string() {
            result["notice"] = t!("Unlock sync on this device first.").into();
        }
        return Ok(result);
    };
    let (_, transport, mut b) = connect_bootstrap(cloud, library, account.clone(), b).await?;
    trust::check(library, &key, &mut b)?;
    let list = query(&transport, &b, "/sharing/resources?manage=1").await?;
    let entries = library.lock().sync_entries()?;
    let mut unopened = restore::all(library, &account)?;
    let paid = b["entitlement"]["active"] == true;
    let admitting = !crate::format::COMPATIBILITY_RELEASE && paid && b["canSponsor"] != false && b["admissions"] == true && b["publicationPaused"] != true;
    let mut rows = vec![];
    for r in list["resources"].as_array().ok_or_else(changed)? {
        let uid = string(r, "uid")?;
        let remote = string(r, "budgetId")?;
        let entry = entries.iter().find(|e| {
            e.account_id.as_deref() == Some(&account)
                && e.remote_id.as_deref() == Some(&remote)
                && e.budget_uid.as_deref() == Some(&uid)
                && e.closed.is_none()
        });
        // Pending and trashed guest grants need a way out even without a readable local name.
        let title = entry.map(|e| e.name.clone()).unwrap_or_else(|| {
            format!("{} #{}", t!("Shared budget"), uid.chars().take(4).collect::<String>().to_uppercase())
        });
        let active = r["state"] == "active";
        let shared = r["role"] != "owner" || r["epoch"] != 0;
        let mut about = None;
        let row = if r["role"] != "owner" {
            about = Some(my_role(&string(r, "role")?));
            guest(r, &title, active, paid)
        } else if shared {
            let offers = trust::of(&key, &b, &uid).map(|record| record.offers).unwrap_or_default();
            let mut row = owned(r, active, paid, admitting, &offers)?;
            if let Some(mut save) = unopened.remove(&uid).filter(|_| active) {
                let source = match head_for(library, &account, &remote)? {
                    Some(head) if head.version == save.version && head.budget_uid.as_ref() == Some(&uid) => {
                        let copy = restore::copy(db, library, &account, &head)?;
                        restore::Source::select(&head, r, copy.as_ref().map(|(binding,_)| binding))
                    }
                    _ => None,
                };
                save.asked &= source.is_some() && source == save.source;
                save.source = source;
                if save.source.is_some() || (save.newer && r["savedBy"].is_string()) {
                    stuck(&mut row, r, &title, &save);
                } else {
                    row.note = Some(t!("Use a device that already has a copy of this budget to restore it."));
                }
            }
            row
        } else {
            if !active || !admitting || b["sharing"] != true || entry.is_none_or(|e| e.update_required) {
                continue;
            }
            let Some(head) = head_for(library, &account, &remote)? else {
                continue;
            };
            if head.budget_uid.as_deref() != Some(&uid) || head.access.is_some() {
                continue;
            }
            let mut row = Row::default();
            if !effects_stream(&head) {
                row.note = Some(t!("Update all devices, then save a change and sync this budget before sharing."));
            } else if r["rotating"] == 1 {
                row.note = Some(t!("Access is being updated. It finishes the next time UrBudget syncs."));
            } else {
                row.can(Act::on(r, t!("Share budget"), "promote", &r["grantId"]).asking(
                    t!("Share “{budget}”?", budget = title),
                    format!("{} {}", t!("Update all devices first. Older apps will stop syncing this budget. Members can see its full transaction history."), t!("Memos and account notes are shared. Bank connections and assistant notes stay private.")),
                ));
            }
            row
        };
        rows.push(json!({"uid":uid,"id":entry.map(|e| &e.id),"title":title,"shared":shared,"role":r["role"],"info":role_label(r)?,
            "needsPlan":r["offered"] == 1 && r["consent"] != 1 && !paid,
            "waiting":r["status"] == "accepted" || r["rotating"] == 1,
            "about":about,"summary":row.summary.join(" · "),"note":row.note,"actions":row.actions,"people":row.people}));
    }
    if admitting && b["sharing"] == true {
        let library = library.lock();
        for e in entries.iter().filter(|e| e.account_id.is_none() && e.lifecycle == "active" && !e.missing) {
            // Kept here on purpose, so it says why it can't be shared rather than being left out.
            if library.device_only(&e.id)? {
                rows.push(json!({"id":e.id,"title":e.name,"shared":false,"role":"owner","info":budgets::role_label("owner")?,"summary":"",
                    "note":t!("This budget is kept only on this device. Add it to sync to share it."),"actions":[],"people":[]}));
            }
        }
    }
    // The shared ones first, each list by name.
    rows.sort_by_key(|row| (row["shared"] != true, row["title"].as_str().unwrap_or_default().to_lowercase()));
    check_account(cloud, params)?;
    if cloud.selected_account().as_deref() != Some(&account)
        || held_key(cloud, &account, &b).is_none()
    {
        return Err(changed());
    }
    result["rows"] = Value::Array(rows);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_nobody_can_open_names_who_made_it_and_offers_the_way_back() {
        let shown = |saved_by: Value, newer: bool, asked: bool| {
            let r = json!({"uid":"u","budgetId":"b","grantId":"own","roster":3,"savedBy":saved_by,
                "people":[{"grant":"g","email":"sam@example.test"}]});
            let mut row = Row { note: Some("New invitations are paused.".into()), ..Row::default() };
            stuck(&mut row, &r, "Home", &restore::Stuck { version: "4".into(), newer, asked,
                source: Some(serde_json::from_value(json!({"first":4,"floor":2,"epoch":1,"grant":"own","roster":3,"incarnation":"i"})).unwrap()) });
            (row.note.unwrap(), row.actions)
        };
        let (note, actions) = shown(json!("g"), false, false);
        assert!(note.contains("sam@example.test") && note.contains("can't be opened"), "{note}");
        assert_eq!(actions[0]["request"]["source"].as_str().unwrap().len(), 64);
        assert_eq!(actions[0]["request"], json!({"action":"restore","uid":"u","budgetId":"b","mine":"own","grant":"own","roster":3,"version":"4","newer":false,"source":actions[0]["request"]["source"]}));
        assert_eq!((&actions[0]["confirm"], &actions[0]["destructive"]), (&json!("Restore “Home” for everyone?"), &json!(true)));
        // Theirs or one of the owner's own devices may simply be ahead of this one.
        for (by, says) in [("g", "sam@example.test changed this budget with a newer UrBudget"), ("own", "Update UrBudget")] {
            let (note, actions) = shown(json!(by), true, false);
            assert!(note.contains(says) && actions.is_empty(), "{note}");
        }
        // Whoever saved it is out, so there is nobody to wait for.
        let (note, actions) = shown(Value::Null, true, false);
        assert!(!note.contains('@') && actions[0]["detail"].as_str().unwrap().contains("Update UrBudget first"), "{note}");
        // Chosen already, it waits for the next pass.
        assert!(shown(json!("g"), false, true).1.is_empty());
    }
}

#[cfg(test)]
mod ownership_guidance {
    use super::*;

    #[test]
    fn offer_explains_payment_and_preserves_a_way_out() {
        let mut r = json!({"grantId":"g","offered":1,"status":"active","rotating":0,"consent":0});
        let has = |row:&Row, action: &str| row.actions.iter().any(|a| a["request"]["action"] == action);
        let free = guest(&r,"Family",true,false);
        assert!(free.note.as_ref().unwrap().contains("Sync plan"));
        assert!(!has(&free,"consent") && has(&free,"cancel") && has(&free,"leave"));
        assert!(has(&guest(&r,"Family",true,true),"consent"));
        r["consent"] = json!(1);
        let pending = guest(&r,"Family",true,true);
        assert!(!has(&pending,"consent"));
        assert!(pending.note.unwrap().contains("accepted"));
    }
}
