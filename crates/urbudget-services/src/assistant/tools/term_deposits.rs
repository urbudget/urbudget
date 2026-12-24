use super::*;
use proposals::{Card, Highlight, Row};
use urbudget_core::deposits;

pub(super) fn read_spec() -> Spec {
    Spec{name:"get_term_deposits", description:"Certificates of deposit, fixed deposits and term accounts. Posted earnings, fees, returned principal and net gain use the selected months. Allocation, amounts still locked, next payouts and the maturity ladder are as of today. Rate is an annual percentage. Quotes and upcoming payouts are estimates. An unknown amount needs review. All money is in budget currency. Use the returned certificate id and revision when proposing a change.",
    parameters:object(json!({"accountIds":{"type":"array","items":{"type":"string"}},"from":{"type":"string","description":MONTH},"to":{"type":"string","description":MONTH}}),&[]), proposes:false}
}

pub(super) fn proposal_spec() -> Spec {
    let amount = json!({"type":"string","description":"Nonnegative decimal in budget currency, e.g. 120.50."});
    let mut fields = json!({
        "mode":{"type":"string","enum":["open","existing","edit","payout","partial","redeem","renewPrincipal","renewAll","batch"]},
        "accountId":{"type":"string","description":"Term deposit account."},
        "id":{"type":"string","description":"Active certificate id except for open and existing."},
        "revision":{"type":"string"},"date":{"type":"string","description":DATE},
        "reference":{"type":"string","description":"Masked reference or short label, preserving leading zeroes."},
        "maturity":{"type":"string","description":DATE},
        "plan":{"type":"string","enum":["review","redeem","renewPrincipal","renewAll"]},
        "interval":{"type":"string","enum":["0","1","3","6","12"],"description":"Payout interval in months. 0 at maturity."},
        "rate":{"type":"string","description":"Simple annual percent, actual/365. Only when agreed."},
        "source":{"type":"string","description":"Funding cash account id."},
        "destination":{"type":"string","description":"Receiving checking or cash account id. It can differ from the source."},
        "profitDestination":{"type":"string","description":"Separate cash account for profit. Empty means the same as destination. A payout uses destination directly."},
        "profitTransactionId":{"type":"string","description":"Existing separate profit credit in profitDestination."},
        "allocations":{"type":"array","items":object(json!({"id":{"type":"string"},"revision":{"type":"string"},"profit":amount}),&["id","revision","profit"])},
        "categoryId":{"type":"string","description":"Principal category id or empty for Unassigned."},
        "feeCategoryId":{"type":"string"},"transactionId":{"type":"string","description":"Confirmed matching register entry, to avoid recording it twice."}
    });
    for name in ["principal", "profit", "fee", "quoted", "total"] {
        fields[name] = amount.clone()
    }
    Spec{name:"propose_term_deposit",description:"Propose one reviewed term deposit action. First read get_term_deposits. Open with a cash transfer or use existing for principal already in the tracking balance. Give date, principal and terms. Terms for open, existing, edit or a renewal are reference, destination, maturity, plan, interval and optional rate or quoted total profit. Preserve unchanged terms on edits. For an active term supply id and revision. Give date and confirmed actual profit (including explicit zero) for every payment. Partial also requires withdrawn principal. Include fee and feeCategoryId if charged. Redeem returns all remaining principal. RenewPrincipal pays profit out and renewAll retains it. For one combined credit, use batch with date, destination, total and allocations for at least two confirmed full redemptions. Never assume a deposit has paid or renewed. Check for existing entries first.",
    parameters:object(fields,&["mode","accountId"]),proposes:true}
}

pub(super) fn display(v: &mut Value) {
    match v {
        Value::Array(rows) => {
            for row in rows {
                display(row)
            }
        }
        Value::Object(fields) => {
            fields.remove("legs");
            for (key, field) in fields {
                if let Some(n) = field.as_i64() {
                    if !matches!(
                        key.as_str(),
                        "interval" | "unknown" | "brokerAccounts" | "unreportedBrokerIncome"
                    ) {
                        *field = json!(money(n))
                    }
                } else {
                    display(field)
                }
            }
        }
        _ => {}
    }
}
pub(super) fn get(args: &Value, ctx: &Context) -> Result<Outcome, String> {
    let mut data = deposits::report(
        ctx.budget,
        &json!({"today":ctx.today,"accountIds":strings(args,"accountIds"),"from":args["from"],"to":args["to"]}),
    )?;
    let names = Names::new(ctx.budget);
    for e in data["upcoming"].as_array_mut().into_iter().flatten() {
        for r in e["receipts"].as_array_mut().into_iter().flatten() {
            if let Some(id) = r["accountId"].as_str() {
                r["account"] = json!(names.account(id))
            }
        }
    }
    display(&mut data);
    read(data, tr("Term deposits").into())
}
pub(super) fn proposal(args: &Value, ctx: &Context) -> Result<Outcome, String> {
    let schema = proposal_spec().parameters;
    let mut params = json!({});
    for (k, v) in args.as_object().ok_or("Provide the deposit action.")? {
        if k == "replaces" {
            continue;
        }
        if k == "allocations" && args["mode"] == "batch" {
            for a in v
                .as_array()
                .ok_or("Give the certificates in this credit.")?
            {
                let id = a["id"].as_str().ok_or("Choose a certificate.")?;
                if !params["revisions"][id].is_null()
                    || !a["revision"].is_string()
                    || !a["profit"].is_string()
                {
                    return Err(
                        "Confirm a unique certificate, revision and profit for each part.".into(),
                    );
                }
                params["revisions"][id] = a["revision"].clone();
                params[format!("profit_{id}")] = a["profit"].clone();
            }
            continue;
        }
        if schema["properties"][k].is_null() || !v.is_string() {
            return Err(format!("Check deposit field {k}."));
        }
        params[k] = v.clone();
    }
    let mode = args["mode"].as_str().unwrap_or_default();
    if !matches!(mode, "open" | "existing" | "batch") && params["revision"].is_null() {
        return Err("Read the current certificate with get_term_deposits first.".into());
    }
    if !matches!(mode, "open" | "existing" | "edit" | "batch")
        && params["profit"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .is_empty()
    {
        return Err("Confirm the actual profit, including zero.".into());
    }
    if mode != "edit" && params["date"].as_str().is_some_and(|d| d > ctx.today) {
        return Err("A future payment is a projection. Wait until it posts.".into());
    }
    params["today"] = json!(ctx.today);
    let form = deposits::form(ctx.budget, &params)?;
    if mode == "batch" {
        for id in params["revisions"]
            .as_object()
            .into_iter()
            .flat_map(|a| a.keys())
        {
            if form["params"]["revisions"][id] != params["revisions"][id] {
                return Err("A certificate has changed. Read the deposits again.".into());
            }
        }
    }
    let title = form["title"].as_str().unwrap_or("Term deposits").to_owned();
    propose(
        Change::TermDeposit {
            params,
            seed: new_id("cd"),
        },
        title,
        ctx,
        tr("Term deposits").into(),
    )
}
pub(in crate::assistant) fn card(
    params: &Value,
    before: &Budget,
    after: &Budget,
) -> Result<Card, String> {
    let names = Names::new(after);
    let account = params["accountId"].as_str().unwrap_or_default();
    let form = deposits::form(before, params)?;
    let mut rows = vec![];
    if let Some(t) = before
        .extra
        .get("termDeposits")
        .and_then(Value::as_array)
        .and_then(|ts| ts.iter().find(|t| t["id"] == params["id"]))
    {
        rows.push(Row {
            label: t["reference"].as_str().unwrap_or_default().to_owned(),
            detail: Some(form["title"].as_str().unwrap_or_default().to_owned()),
            ..Row::default()
        });
    }
    for field in form["fields"].as_array().into_iter().flatten() {
        let key = field["name"].as_str().unwrap_or_default();
        let Some(value) = params[key].as_str() else {
            continue;
        };
        let detail = field["options"]
            .as_array()
            .and_then(|opts| opts.iter().find(|o| o["id"] == value))
            .and_then(|o| o["name"].as_str())
            .unwrap_or(value);
        rows.push(Row {
            label: field["label"].as_str().unwrap_or_default().to_owned(),
            detail: Some(detail.to_string()),
            ..Row::default()
        });
    }
    let mut touched = vec![];
    for x in &after.transactions {
        if before.transactions.iter().any(|old| old.id == x.id)
            && params["transactionId"] != x.id
            && params["profitTransactionId"] != x.id
        {
            continue;
        }
        touched.push(x.id.clone());
        rows.push(Row {
            label: names.account(&x.account_id),
            amount: Some(x.amount),
            detail: Some(x.date.clone()),
            ..Row::default()
        });
        for s in &x.splits {
            rows.push(Row {
                label: s
                    .extra
                    .get("memo")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                amount: Some(s.amount),
                detail: Some(names.category_shown(s.category_id.as_deref())),
                ..Row::default()
            });
        }
    }
    Ok(Card {
        kicker: t!("Proposal · {account}", account = names.account(account)),
        rows,
        highlight: Highlight {
            transactions: touched,
            ..Default::default()
        },
        ..Default::default()
    })
}
