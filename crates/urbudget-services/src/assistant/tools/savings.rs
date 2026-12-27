use super::*;
use urbudget_core::savings;

pub(super) fn read_spec() -> Spec {
    Spec{name:"get_savings_report",description:"Savings & Deposits. Read liquid savings, locked principal, combined monthly balances, net earnings, average daily balances, growth, period yield percent, goals, linked credits, dated annual rate settings and next 12 months of estimated interest. Filters apply to the source accounts. Posted figures use selected months (year to date by default). Current balances, goals and projections are as of today. Money uses budget currency. Use the account revision for a savings proposal.",
        parameters:object(json!({"accountIds":{"type":"array","items":{"type":"string"}},"from":{"type":"string","description":MONTH},"to":{"type":"string","description":MONTH}}),&[]),proposes:false}
}
pub(super) fn proposal_spec() -> Spec {
    let string = json!({"type":"string"});
    Spec{name:"propose_savings",description:"Propose a reviewed savings change. First use get_savings_report. For configure give effective date, annual rate percent, method, calendar frequency in months, payment day (0 for month end), and receiving cash account id (self to retain). Same date replaces the rule. For goal give categoryId and optional target in budget currency. For credit confirm the actual bank amount, posted date, through date and destination. Match an existing inflow by transactionId when possible. For unlinkCredit give id (through date), unlinkGoal id (categoryId), removeRate id (effective date). Unlinking preserves the transaction or category.",
        parameters:object(json!({
            "mode":{"type":"string","enum":["configure","goal","credit","unlinkCredit","unlinkGoal","removeRate"]},
            "accountId":string,"revision":string,"id":string,"date":{"type":"string","description":DATE},
            "rate":string,"method":{"type":"string","enum":["daily365","daily360","minimum365"]},
            "frequency":{"type":"string","enum":["1","3","6","12"]},"payDay":string,
            "categoryId":string,"target":string,"amount":string,"through":string,"destination":string,"transactionId":string
        }),&["mode","accountId","revision"]),proposes:true}
}
pub(super) fn get(args: &Value, ctx: &Context) -> Result<Outcome, String> {
    let mut data = savings::report(
        ctx.budget,
        &json!({"today":ctx.today,"from":args["from"],"to":args["to"],"accountIds":strings(args,"accountIds")}),
    )?;
    if data["balancesOnly"] == true {
        // The same response serves chat and the read-only desktop integration.
        let balances = |value: &mut Value| {
            if let Some(row) = value.as_object_mut() {
                row.retain(|key, _| matches!(key.as_str(), "month" | "accountId" | "revision" | "name" | "archived" |
                    "balance" | "liquid" | "opening" | "closing" | "average" | "growth"));
            }
        };
        balances(&mut data["combined"]);
        balances(&mut data["savings"]);
        for key in ["accounts", "months"] {
            for row in data[key].as_array_mut().into_iter().flatten() { balances(row); }
        }
        for key in ["deposits", "credits", "estimates", "through", "incomplete"] {
            data.as_object_mut().unwrap().remove(key);
        }
        term_deposits::display(&mut data);
        return read(data, t!("savings account"));
    }
    let names = Names::new(ctx.budget);
    let annotate = |v: &mut Value| {
        if let Some(id) = v["destination"].as_str() {
            v["destinationName"] = json!(names.account(id));
        }
        if let Some(n) = v["ratePpm"].as_i64() {
            v.as_object_mut().unwrap().remove("ratePpm");
            v["annualPercent"] = json!(n as f64 / 10000.);
        }
    };
    for a in data["accounts"].as_array_mut().into_iter().flatten() {
        annotate(&mut a["current"]);
        for t in a["terms"].as_array_mut().into_iter().flatten() {
            annotate(t)
        }
    }
    for key in ["credits", "estimates"] {
        for e in data[key].as_array_mut().into_iter().flatten() {
            annotate(e)
        }
    }
    term_deposits::display(&mut data);
    read(data, t!("savings account"))
}
pub(super) fn proposal(args: &Value, ctx: &Context) -> Result<Outcome, String> {
    let mut params = json!({});
    let schema = proposal_spec().parameters;
    for (k, v) in args.as_object().ok_or("Provide the savings action.")? {
        if k == "replaces" {
            continue;
        }
        if schema["properties"][k].is_null() || !v.is_string() {
            return Err(format!("Check savings field {k}."));
        }
        params[k] = v.clone();
    }
    let required: &[&str] = match args["mode"].as_str() {
        Some("configure") => &[
            "date",
            "rate",
            "method",
            "frequency",
            "payDay",
            "destination",
        ],
        Some("credit") => {
            if args["date"].as_str().is_some_and(|d| d > ctx.today) {
                return Err("Confirm a posted bank credit first.".into());
            }
            &["amount", "date", "through", "destination"]
        }
        Some("goal") => {
            params["id"] = args["categoryId"].clone();
            &["categoryId"]
        }
        _ => &["id"],
    };
    for key in ["accountId", "revision"].iter().chain(required) {
        if !params[*key].as_str().is_some_and(|v| !v.trim().is_empty()) {
            return Err(format!("Read get_savings_report and confirm {key}."));
        }
    }
    params["today"] = json!(ctx.today);
    let form = savings::form(ctx.budget, &params)?;
    let title = form["title"].as_str().unwrap_or_default().to_owned();
    propose(
        Change::Savings { params },
        title,
        ctx,
        t!("savings account"),
    )
}
