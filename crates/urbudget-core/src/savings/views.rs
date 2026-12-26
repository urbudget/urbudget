//! What the savings forms ask for: interest settings, a goal, and interest the bank has paid.
use super::*;
use crate::deposits::views::{category_option, choice, entry_option, expand, field, fullest, more, option, role};

fn label(mode: &str) -> &'static str {
    match mode {
        "configure" => tr("Interest settings"),
        "credit" => tr("Record interest"),
        "goal" => tr("Link goal"),
        "removeRate" => tr("Remove rate"),
        "unlinkCredit" => tr("Unlink credit"),
        _ => tr("Unlink goal"),
    }
}
fn method(key: &str) -> &'static str {
    match key {
        "daily360" => tr("Daily balance / 360"),
        "minimum365" => tr("Monthly minimum / 365"),
        _ => tr("Daily balance / 365"),
    }
}
fn freq(months: u32) -> &'static str {
    match months {
        3 => tr("Quarterly"),
        6 => tr("Twice a year"),
        12 => tr("Yearly"),
        _ => tr("Monthly"),
    }
}
fn pay_day(n: u32) -> String {
    if n == 0 {
        tr("Month end").into()
    } else {
        t!("Day {day}", day = n)
    }
}
pub fn form(b: &Budget, p: &Value) -> Result<Value, String> {
    build(b, p).map(expand)
}
fn build(b: &Budget, p: &Value) -> Result<Value, String> {
    let on = today(p)?;
    let id = text(p, "accountId");
    let mode = text(p, "mode");
    let key = text(p, "id");
    let plans = read(b)?;
    let plan = plans
        .iter()
        .find(|v| v.id == id)
        .cloned()
        .unwrap_or_else(|| Plan {
            id: id.into(),
            ..Default::default()
        });
    let mut fields = vec![];
    let mut title = label(mode).to_owned();
    let destinations = || {
        b.accounts
            .iter()
            .filter(|a| a.kind == AccountKind::Cash && a.on_budget() && !a.archived)
            .map(|a| option(&a.id, &a.name))
            .collect::<Vec<_>>()
    };
    let mut params = json!({"mode":mode,"accountId":id,"id":key,"revision":plan.revision()});
    let message;
    match mode {
        "configure" => {
            let date = if key.is_empty() { &on } else { key };
            let t = plan.terms_on(date);
            let choices = ["daily365", "daily360", "minimum365"]
                .into_iter()
                .map(|k| option(k, method(k)))
                .collect();
            fields.push(field(
                "date",
                tr("Effective date"),
                date,
                "date",
            ));
            fields.push(field(
                "rate",
                tr("Annual rate (%)"),
                &t.map(|v| percent(v.rate_ppm)).unwrap_or_default(),
                "percent",
            ));
            fields.push(more(choice(
                "method",
                tr("Calculation"),
                t.map_or("daily365", |v| &v.method),
                choices,
            )));
            fields.push(choice(
                "frequency",
                tr("How often it's paid"),
                &t.map_or(1, |v| v.frequency).to_string(),
                [1, 3, 6, 12]
                    .into_iter()
                    .map(|n| option(&n.to_string(), freq(n)))
                    .collect(),
            ));
            fields.push(choice(
                "payDay",
                tr("Payment day"),
                &t.map_or(0, |v| v.pay_day).to_string(),
                (0..=31)
                    .map(|n| option(&n.to_string(), &pay_day(n)))
                    .collect(),
            ));
            fields.push(role("account", choice(
                "destination",
                tr("Pay interest to"),
                t.map_or(id, |v| &v.destination),
                destinations(),
            )));
            message=tr("Use a new effective date for a rate change. The same date replaces its settings. A zero rate stops new accrual.");
        }
        "goal" => {
            let used: HashSet<_> = plans
                .iter()
                .flat_map(|p| p.goals.iter().map(|g| g.id.as_str()))
                .collect();
            let opts: Vec<_> = b
                .categories
                .iter()
                .filter(|c| {
                    c.payment_account().is_none()
                        && c.eligible_for_attention()
                        && (if key.is_empty() {
                            !used.contains(c.id.as_str())
                        } else {
                            key == c.id
                        })
                })
                .map(category_option)
                .collect();
            let current = fullest(b, &on, &opts)?
                .ok_or(tr("No unlinked budget categories available."))?;
            fields.push(role("category", choice(
                "categoryId",
                tr("Budget category"),
                &current,
                opts,
            )));
            let target = plan
                .goals
                .iter()
                .find(|g| g.id == key)
                .and_then(|g| g.target)
                .map(decimal)
                .unwrap_or_default();
            fields.push(field(
                "target",
                tr("Savings target (optional)"),
                &target,
                "money",
            ));
            message=tr("Tracks the category’s available balance. Leave the target blank to use its monthly target.");
        }
        "credit" => {
            let claimed = interest_and_deposit_ids(b);
            let mut txs = b
                .transactions
                .iter()
                .filter(|x| {
                    eligible(x)
                        && x.date <= on
                        && cash(b, &x.account_id)
                        && !claimed.contains(&x.id)
                })
                .collect::<Vec<_>>();
            txs.sort_by(|a, b| b.date.cmp(&a.date));
            let mut opts = vec![option("", tr("New credit"))];
            for x in txs {
                let value = decimal(x.amount);
                let mut opt = entry_option(b, x);
                opt["defaults"] = json!({"destination":x.account_id,"amount":value,"date":x.date,"through":x.date});
                opts.push(opt);
            }
            let matches = opts.len() > 1;
            if matches {
                fields.push(role("entry", choice(
                    "transactionId",
                    tr("Match existing credit"),
                    "",
                    opts,
                )))
            }
            fields.push(field("date", tr("Posted date"), &on, "date"));
            fields.push(more(field(
                "through",
                tr("Interest through"),
                &on,
                "date",
            )));
            fields.push(role("account", choice(
                "destination",
                tr("Received in"),
                plan.terms_on(&on).map_or(id, |v| &v.destination),
                destinations(),
            )));
            fields.push(field(
                "amount",
                tr("Actual interest"),
                "",
                "money",
            ));
            // With nothing to match, the fields say it all.
            message = if matches { tr("Use the bank’s posted amount. Match an existing transaction to keep it unchanged.") } else { "" };
        }
        "removeRate" | "unlinkGoal" | "unlinkCredit" => {
            title = format!(
                "{title} · {}",
                if mode == "unlinkGoal" {
                    b.categories
                        .iter()
                        .find(|c| c.id == key)
                        .map_or(key, |c| &c.name)
                } else {
                    key
                }
            );
            message=match mode{
                "unlinkCredit"=>tr("The transaction stays in the register and will no longer count as savings interest."),
                "unlinkGoal"=>tr("The category and its funds stay in the budget."),
                _=>tr("This changes estimates only. Posted transactions stay in the register.")
            };
        }
        _ => return Err(stale()),
    }
    if key.is_empty() {
        params.as_object_mut().unwrap().remove("id");
    }
    Ok(
        json!({"title":title,"message":message,"params":params,"fields":fields,
        "save":if mode.starts_with("unlink")||mode=="removeRate"{label(mode)}else{tr("Save")},"cancel":tr("Cancel")}),
    )
}
