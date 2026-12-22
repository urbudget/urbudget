//! Household management for all hosts. Only the user's alias and verified local name can
//! identify a budget. A roster can suggest actions but cannot authorize any of them.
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

fn role(person: &Value) -> Result<String> {
    budgets::role_label(&string(person, "role")?).map_err(|_| changed())
}

pub(super) fn preview(v: &Value) -> Result<Value> {
    Ok(json!({"preview":{
        "title":string(v,"email")?, "info":role(v)?,
        "actions":[
            {"label":t!("Join budget"),"request":{"action":"accept"},
             "detail":t!("Only join if you trust the sender. The owner can see your email address.")},
            {"label":t!("Decline invitation"),"request":{"action":"decline"}}
        ]
    }}))
}

fn transfer() -> String {
    t!("The new owner pays for sync. The previous owner loses access.")
}

fn action(
    r: &Value,
    label: String,
    name: &str,
    grant: &Value,
    role: &str,
    detail: String,
) -> Value {
    json!({"label":label,"detail":detail,"request":{
        "action":name,"uid":r["uid"],"budgetId":r["budgetId"],"mine":r["grantId"],
        "grant":grant,"roster":r["roster"],"role":role
    }})
}

fn waiting() -> String {
    t!("This shared budget is waiting for its owner's device. It syncs again once they open UrBudget.")
}

fn guest(r: &Value, active: bool, paid: bool) -> Vec<Value> {
    let mut actions = vec![];
    let grant = &r["grantId"];
    if r["offered"] == 1 {
        if active && paid && r["consent"] == 0 {
            actions.push(action(
                r,
                t!("Accept ownership"),
                "consent",
                grant,
                "",
                transfer(),
            ));
        }
        actions.push(action(
            r,
            t!("Cancel transfer"),
            "cancel",
            grant,
            "",
            String::new(),
        ));
    }
    actions.push(action(
        r,
        t!("Leave budget"),
        "leave",
        grant,
        "",
        t!("You will need a new invitation to rejoin."),
    ));
    actions
}

fn member(r: &Value, p: &Value, active: bool, can_offer: bool) -> Result<Value> {
    let grant = &p["grant"];
    let mut actions = vec![];
    let mut info = role(p)?;
    if p["offered"] == 1 {
        info = format!("{} · {}", info, transfer());
        actions.push(action(
            r,
            t!("Cancel transfer"),
            "cancel",
            grant,
            "",
            String::new(),
        ));
    } else if p["status"] == "active" && active {
        let (label, next) = if p["role"] == "viewer" {
            (t!("Make editor"), "editor")
        } else {
            (t!("Make viewer"), "viewer")
        };
        actions.push(action(r, label, "role", grant, next, String::new()));
        if can_offer {
            actions.push(action(
                r,
                t!("Transfer ownership"),
                "offer",
                grant,
                "",
                transfer(),
            ));
        }
    }
    if p["status"] == "invited" {
        info = format!(
            "{} · {} · {}",
            info,
            t!("Invitation"),
            p["expires"]
                .as_str()
                .unwrap_or_default()
                .get(..10)
                .unwrap_or_default()
        );
        actions.push(action(
            r,
            t!("Withdraw invitation"),
            "remove",
            grant,
            "",
            String::new(),
        ));
    } else {
        if p["status"] != "active" {
            info = format!("{} · {}", info, waiting());
        }
        actions.push(action(
            r,
            t!("Remove access"),
            "remove",
            grant,
            "",
            t!("People can keep copies they already have."),
        ));
    }
    Ok(json!({"title":p["email"],"info":info,"actions":actions}))
}

pub(in super::super) async fn load(
    cloud: &Cloud,
    library: &Library,
    params: &Value,
) -> Result<Value> {
    check_account(cloud, params)?;
    let (account, b) = probe_bootstrap(cloud, library).await?.ok_or_else(changed)?;
    let mut result = json!({"rows":[],"join":t!("Invitation"),"setup":t!("Set up or unlock sync, then accept this invitation again.")});
    if b["admissions"] != true {
        result["join"] = Value::Null;
    }
    let Some(key) = held_key(cloud, &account, &b).filter(|_| b["protocol"] == 2) else {
        result["notice"] = t!("Unlock sync on this device first.").into();
        return Ok(result);
    };
    let (_, transport, mut b) = connect_bootstrap(cloud, library, account.clone(), b).await?;
    trust::check(library, &key, &mut b)?;
    let list = query(&transport, &b, "/sharing/resources?manage=1").await?;
    let entries = library.lock().sync_entries()?;
    let paid = b["entitlement"]["active"] == true;
    let admitting = paid && b["canSponsor"] != false && b["admissions"] == true && b["publicationPaused"] != true;
    let mut rows = vec![];
    for r in list["resources"].as_array().ok_or_else(changed)? {
        let uid = string(r, "uid")?;
        let remote = string(r, "budgetId")?;
        let entry = entries.iter().find(|e| {
            e.account_id.as_deref() == Some(&account)
                && e.remote_id.as_deref() == Some(&remote)
                && e.budget_uid.as_deref() == Some(&uid)
                && e.closed.is_none()
                && !e.update_required
        });
        let active = r["state"] == "active";
        let mut actions = vec![];
        let mut info = role(r)?;
        let mut people = vec![];
        let mine = &r["grantId"];
        if r["role"] != "owner" {
            actions = guest(r, active, paid);
            if r["offered"] == 1 {
                info = format!("{} · {}", info, transfer());
            }
        } else if r["epoch"] == 0 {
            if !active || !admitting || b["sharing"] != true || entry.is_none() {
                continue;
            }
            let Some(head) = head_for(library, &account, &remote)? else {
                continue;
            };
            if head.budget_uid.as_deref() != Some(&uid) || head.access.is_some() {
                continue;
            }
            if !effects_stream(&head) {
                info = t!(
                    "Update all devices, then save a change and sync this budget before sharing."
                );
            } else if r["rotating"] != 1 {
                actions.push(action(r, t!("Share budget"), "promote", mine, "",
                    t!("Update all devices first. Older apps will stop syncing this budget. Members can see its full transaction history.")));
            }
        } else {
            let members = r["people"].as_array().ok_or_else(changed)?;
            let can_offer = r["rotating"] != 1
                && !members
                    .iter()
                    .any(|p| p["offered"] == 1 || p["status"] == "accepted");
            if admitting && active && members.len() < 7 && can_offer {
                for (label, next) in [
                    (t!("Invite viewer"), "viewer"),
                    (t!("Invite editor"), "editor"),
                ] {
                    actions.push(action(
                        r,
                        label,
                        "invite",
                        mine,
                        next,
                        t!("People can keep copies they already have."),
                    ));
                }
            }
            for p in members {
                people.push(member(r, p, active, can_offer)?);
            }
        }
        if r["status"] != "active" || r["rotating"] == 1 || r["consent"] == 1 {
            info = format!("{} · {}", info, waiting());
        }
        // Pending and trashed guest grants need a way out even without a readable local name.
        let title = entry
            .map(|e| e.name.clone())
            .unwrap_or_else(|| format!("#{}", uid.chars().take(10).collect::<String>()));
        rows.push(json!({"title":title,"info":info,"actions":actions,"people":people}));
    }
    check_account(cloud, params)?;
    if cloud.selected_account().as_deref() != Some(&account)
        || held_key(cloud, &account, &b).is_none()
    {
        return Err(changed());
    }
    result["rows"] = Value::Array(rows);
    Ok(result)
}
