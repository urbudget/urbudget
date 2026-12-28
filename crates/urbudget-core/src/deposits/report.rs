use super::*;
use crate::reports::ForecastEvent;

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Totals {
    opening: i64,
    placed: i64,
    returned: i64,
    distributed: i64,
    retained: i64,
    fees: i64,
    earned: i64,
    closing: i64,
    gain: i64,
    other_change: i64,
    balance: i64,
    on_budget_balance: i64,
    off_budget_balance: i64,
    on_budget_principal: i64,
    off_budget_principal: i64,
    principal: i64,
    difference: i64,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Due {
    principal: i64,
    profit: i64,
    cash: i64,
    renewing: i64,
    unknown: usize,
}
pub(crate) fn today(p: &Value) -> Result<String, String> {
    let d = optional(p, "today").unwrap_or_else(crate::calendar::local_today);
    day(&d)?;
    Ok(d)
}
pub(crate) fn includes(p: &Value, id: &str) -> bool {
    (text(p, "accountId").is_empty() || p["accountId"] == id)
        && p["accountIds"]
            .as_array()
            .is_none_or(|a| a.is_empty() || a.iter().any(|i| i == id))
}
pub(crate) fn month_range(p: &Value, on: &str) -> Result<(String, String), String> {
    let from = optional(p, "from").unwrap_or_else(|| format!("{}-01", &on[..4]));
    let to = optional(p, "to").unwrap_or_else(|| on[..7].into());
    if !valid_month(&from) || !valid_month(&to) || from > to {
        return Err(t!("Choose a valid report period."));
    }
    Ok((from, to))
}
/// What a certificate does next: its first payment not recorded yet, whether the day has come
/// (`due`) or comes within a week (`soon`), and, once it's due, the entries that would settle it.
fn next(t: &Term, now: NaiveDate) -> Value {
    let Some((date, profit, cash)) = t.projections().into_iter().next() else {
        return Value::Null;
    };
    let Ok(on) = day(&date) else {
        return Value::Null;
    };
    let maturity = date == t.maturity;
    let due = on <= now;
    let actions: &[&str] = match t.plan.as_str() {
        _ if !due => &[],
        _ if !maturity => &["payout"],
        "redeem" => &["redeem"],
        "renewPrincipal" => &["renewPrincipal"],
        "renewAll" => &["renewAll"],
        _ => &["redeem", "renewAll"],
    };
    json!({"date":date,"principal":if maturity{t.remaining()}else{0},"profit":profit,"cash":cash,
        "maturity":maturity,"due":due,"soon":!due && (on - now).num_days() <= 7,
        "unknown":t.estimate().is_none(),"actions":actions})
}
/// Historical flows use the selected months. Allocation and the maturity
/// ladder use today's posted balances and remain independent of that period.
pub fn report(b: &Budget, p: &Value) -> Result<Value, String> {
    validate(b)?;
    let on = today(p)?;
    let (from, to) = month_range(p, &on)?;
    let range = |date: &str| date[..7] >= from[..] && date[..7] <= to[..] && date <= on.as_str();
    let mut terms = terms(b)?;
    terms.retain(|t| includes(p, &t.account_id));
    terms.sort_by(|a, b| (&a.maturity, &a.reference).cmp(&(&b.maturity, &b.reference)));
    let period = crate::reports::months_in(&crate::reports::Filter {
        from: from.clone(),
        to: to.clone(),
        account_ids: vec![],
        category_ids: vec![],
    })?;
    let mut months: BTreeMap<String, Totals> =
        period.into_iter().map(|m| (m, Totals::default())).collect();
    let mut sums = Totals::default();
    let mut accounts = BTreeMap::new();
    for a in b
        .accounts
        .iter()
        .filter(|a| is_account(a) && includes(p, &a.id))
    {
        sums.opening += a.opening_balance;
        sums.closing += a.opening_balance;
        accounts.insert(a.id.as_str(), (a, a.opening_balance, 0_i64));
    }
    for x in ledger::transactions(b) {
        if x.date > on {
            continue;
        }
        for (id, amount, _) in ledger::postings(&x) {
            if let Some((_, balance, _)) = accounts.get_mut(id) {
                *balance += amount;
                if x.date[..7] < from[..] {
                    sums.opening += amount
                }
                if x.date[..7] <= to[..] {
                    sums.closing += amount
                }
                if let Some(m) = months.get_mut(&x.date[..7]) {
                    m.closing += amount
                }
            }
        }
    }
    let mut activity = vec![];
    let mut certificates = vec![];
    let mut upcoming = vec![];
    let mut ladder: BTreeMap<String, Due> = BTreeMap::new();
    for t in &terms {
        if t.start > on {
            continue;
        }
        let (account, _, allocated) = accounts.get_mut(t.account_id.as_str()).ok_or_else(link_error)?;
        if t.funding_id.is_some() && range(&t.start) {
            sums.placed += t.principal;
            activity.push(json!({"date":t.start,"accountId":t.account_id,"id":t.id,"reference":t.reference,"name":super::views::name(t),"mode":"open","principal":t.principal,"profit":0,"fee":0,"transactionId":t.funding_id}))
        }
        let mut locked = t.principal;
        for e in &t.payments {
            if e.date <= on {
                locked -= e.principal
            }
            if !range(&e.date) {
                continue;
            }
            sums.returned += e.principal;
            if e.mode == "renewAll" {
                sums.retained += e.profit
            } else {
                sums.distributed += e.profit
            }
            sums.fees += e.fee;
            activity.push(json!({"date":e.date,"accountId":t.account_id,"id":t.id,"reference":t.reference,"name":super::views::name(t),"mode":e.mode,
                "destination":e.destination,"principal":e.principal,"profit":e.profit,"fee":e.fee,"receivingAccount":b.accounts.iter().find(|a|&a.id==if e.mode=="renewAll"{&t.account_id}else{&e.destination}).map(|a|&a.name),"transactionId":e.transaction_id}))
        }
        if t.closed.as_ref().is_none_or(|closed| closed > &on) {
            *allocated += locked
        }
        let mut certificate = json!(t);
        let name = super::views::name(t);
        certificate["name"] = json!(name);
        certificate["bank"] = json!(account.name);
        certificate["onBudget"] = json!(account.on_budget());
        for link in certificate
            .get_mut("links")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            link["name"] = json!(b
                .categories
                .iter()
                .find(|c| link["id"] == c.id)
                .map(|c| &c.name));
        }
        certificate["outstanding"] = json!(if t.pending() { t.remaining() } else { 0 });
        certificate["ratePpm"] = json!(t.rate_ppm());
        certificate["estimatedProfit"] = json!(t.outstanding());
        certificate["revision"] = json!(revision(t));
        certificate["earned"] = json!(t.payments.iter().map(|p| p.profit - p.fee).sum::<i64>());
        let (start, maturity, now) = (day(&t.start)?, day(&t.maturity)?, day(&on)?);
        certificate["daysLeft"] = json!((maturity - now).num_days());
        certificate["progress"] = json!(((now - start).num_days() * 100
            / (maturity - start).num_days().max(1))
        .clamp(0, 100));
        certificate["next"] = next(t, now);
        certificates.push(certificate);
        for (date, profit, cash) in t.projections() {
            let maturity = date == t.maturity;
            let principal = if maturity { t.remaining() } else { 0 };
            let review = maturity && t.plan == "review";
            let renewed = if review { 0 } else { principal + profit - cash };
            let unknown = t.estimate().is_none() || review;
            let entry = ladder.entry(date[..7].into()).or_default();
            entry.principal += principal;
            entry.profit += profit;
            entry.renewing += renewed;
            entry.cash += cash;
            entry.unknown += usize::from(unknown);
            upcoming.push(json!({"id":t.id,"accountId":t.account_id,"bank":account.name,"reference":t.reference,"name":name,"date":date,
                "receipts":t.receipts(&date,profit,cash).into_iter().map(|(id,amount,income)|json!({"accountId":id,"name":b.accounts.iter().find(|a|a.id==id).map(|a|&a.name),"amount":amount,"income":income})).collect::<Vec<_>>(),"destination":t.destination,"principal":principal,"profit":profit,"cash":cash,"renewing":renewed,"unknown":unknown,
                "due":date<=on,"maturity":maturity,"plan":t.plan}))
        }
    }
    let mut allocation = vec![];
    // What each account's certificates earned over the months, less their fees.
    let gained = |id: &str| -> i64 {
        let of = |e: &Value, key: &str| e[key].as_i64().unwrap_or(0);
        activity.iter().filter(|e| e["accountId"] == id).map(|e| of(e, "profit") - of(e, "fee")).sum()
    };
    for (_, (a, balance, allocated)) in accounts {
        sums.balance += balance;
        sums.principal += allocated;
        if a.on_budget() {
            sums.on_budget_balance += balance;
            sums.on_budget_principal += allocated
        } else {
            sums.off_budget_balance += balance;
            sums.off_budget_principal += allocated
        }
        allocation.push(json!({"accountId":a.id,"name":a.name,"balance":balance,"principal":allocated,"difference":balance-allocated,"gain":gained(&a.id),
            "certificates":terms.iter().filter(|t| t.account_id == a.id && t.start <= on && t.pending()).count(),"archived":a.archived,"onBudget":a.on_budget()}))
    }
    for e in &activity {
        let m = months.get_mut(&text(e, "date")[..7]).ok_or_else(link_error)?;
        let principal = e["principal"].as_i64().unwrap_or(0);
        let profit = e["profit"].as_i64().unwrap_or(0);
        if e["mode"] == "open" {
            m.placed += principal
        } else {
            m.returned += principal
        }
        if e["mode"] == "renewAll" {
            m.retained += profit
        } else {
            m.distributed += profit
        }
        m.fees += e["fee"].as_i64().unwrap_or(0);
    }
    let mut balance = sums.opening;
    let mut monthly = vec![];
    for (month, m) in months {
        balance += m.closing;
        monthly.push(json!({"month":month,"balance":balance,"placed":m.placed,"returned":m.returned,"retained":m.retained,
            "distributed":m.distributed,"earned":m.retained+m.distributed,"fees":m.fees,"gain":m.retained+m.distributed-m.fees}));
    }
    activity.sort_by(|a, b| text(b, "date").cmp(text(a, "date")));
    upcoming.sort_by(|a, b| text(a, "date").cmp(text(b, "date")));
    // The bank entries to look at belong to one account's page, never to a report across accounts.
    let matches = match optional(p, "accountId") {
        Some(account) => super::views::review_matches(b, &account, &on)?,
        None => vec![],
    };
    sums.difference = sums.balance - sums.principal;
    sums.earned = sums.retained + sums.distributed;
    sums.gain = sums.earned - sums.fees;
    let internal_fees: i64 = activity
        .iter()
        .filter(|e| e["mode"] == "renewAll")
        .map(|e| e["fee"].as_i64().unwrap_or(0))
        .sum();
    sums.other_change =
        sums.closing - sums.opening - sums.placed + sums.returned - sums.retained + internal_fees;
    Ok(
        json!({"today":on,"from":from,"to":to,"currency":b.currency,"totals":sums,"allocation":allocation,
        "months":monthly,"ladder":ladder,"upcoming":upcoming,"activity":activity,"certificates":certificates,"matches":matches}),
    )
}
pub(crate) fn forecast_events(
    b: &Budget,
    today: &str,
    through: &str,
    events: &[ForecastEvent],
) -> Result<Vec<ForecastEvent>, String> {
    let mut out = vec![];
    if !b.extra.contains_key(KEY) {
        return Ok(out);
    }
    let mut scheduled = HashMap::new();
    for e in events.iter().filter(|e| e.amount > 0) {
        scheduled
            .entry((e.date.clone(), e.account_id.clone(), e.amount))
            .or_insert_with(Vec::new)
            .push(e);
    }
    for t in terms(b)?.into_iter().filter(Term::pending) {
        for (date, expected, total) in t.projections() {
            for (account, amount, profit) in t.receipts(&date, expected, total) {
                if !cash(b, account) {
                    continue;
                }
                if date.as_str() <= today || date.as_str() > through || amount <= 0 {
                    continue;
                }
                let key = (date.clone(), account.to_owned(), amount);
                if let Some(group) = scheduled.get_mut(&key) {
                    if let Some(pos) = group.iter().position(|e| {
                        e.invested
                            || e.payee
                                .split(|c: char| !c.is_alphanumeric())
                                .any(|s| s == t.reference)
                    }) {
                        group.swap_remove(pos);
                        continue;
                    }
                }
                out.push(ForecastEvent {
                    account_id: account.into(),
                    amount,
                    date: date.clone(),
                    payee: format!("{} · {}", crate::i18n::tr("Term deposit"), t.reference),
                    peer_id: None,
                    category_id: None,
                    schedule_id: None,
                    invested: amount > profit,
                    spending: 0,
                    needs_category: false,
                    income: profit,
                    by_category: vec![],
                    due_date: None,
                    count: None,
                    expected: true,
                });
            }
        }
    }
    Ok(out)
}

/// What a certificate or a savings account still pays into an account that has been closed: no
/// forecast can count it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedPayout {
    pub account_id: String,
    pub name: String,
    pub destination: String,
}
/// The certificates that expect to pay into a closed account after today, by `through`.
pub(crate) fn closed_payouts(b: &Budget, today: &str, through: &str) -> Result<Vec<ClosedPayout>, String> {
    if !b.extra.contains_key(KEY) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for t in terms(b)?.iter().filter(|t| t.pending()) {
        for (date, profit, cash) in t.projections() {
            if date.as_str() <= today || date.as_str() > through {
                continue;
            }
            for (id, ..) in t.receipts(&date, profit, cash).into_iter().filter(|r| r.1 > 0) {
                if let Some(a) = closed(b, id) {
                    out.push(ClosedPayout { account_id: t.account_id.clone(), name: super::views::name(t), destination: a.name.clone() });
                }
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}
pub(crate) fn closed<'a>(b: &'a Budget, id: &str) -> Option<&'a Account> {
    b.accounts.iter().find(|a| a.id == id && a.archived)
}

pub(crate) fn write_csv(w: &mut csv::Writer<Vec<u8>>, data: &Value) -> Result<(), String> {
    let mut write = |fields: Vec<String>| w.write_record(fields).map_err(|e| e.to_string());
    let n = |x: &Value, k: &str| decimal(x[k].as_i64().unwrap_or(0));
    let safe = |s: &str| {
        if s.trim_start().starts_with(['=', '+', '-', '@']) {
            format!("'{s}")
        } else {
            s.to_string()
        }
    };
    write(vec![
        "Term deposits".into(),
        "Balance today".into(),
        "Outstanding principal".into(),
        "Unallocated".into(),
        "On budget".into(),
    ])?;
    for a in data["allocation"].as_array().into_iter().flatten() {
        write(vec![
            safe(text(a, "name")),
            n(a, "balance"),
            n(a, "principal"),
            n(a, "difference"),
            a["onBudget"].to_string(),
        ])?;
    }
    write(vec![
        "Certificate".into(),
        "Budget category".into(),
        "Locked amount".into(),
    ])?;
    for t in data["certificates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["onBudget"] == true && t["closed"].is_null())
    {
        for link in t["links"].as_array().into_iter().flatten() {
            write(vec![
                safe(text(t, "reference")),
                safe(text(link, "name")),
                n(link, "amount"),
            ])?;
        }
    }
    write(
        [
            "Deposit month",
            "Closing value",
            "Placed",
            "Principal returned",
            "Profit paid out",
            "Profit retained",
            "Fees",
            "Net earnings",
        ]
        .map(String::from)
        .to_vec(),
    )?;
    for m in data["months"].as_array().into_iter().flatten() {
        write(vec![
            text(m, "month").into(),
            n(m, "balance"),
            n(m, "placed"),
            n(m, "returned"),
            n(m, "distributed"),
            n(m, "retained"),
            n(m, "fees"),
            n(m, "gain"),
        ])?;
    }
    write(
        [
            "Date",
            "Certificate",
            "Action",
            "Principal",
            "Profit",
            "Fee",
            "Receiving account",
        ]
        .map(String::from)
        .to_vec(),
    )?;
    for e in data["activity"].as_array().into_iter().flatten() {
        write(vec![
            text(e, "date").into(),
            safe(text(e, "reference")),
            text(e, "mode").into(),
            n(e, "principal"),
            n(e, "profit"),
            n(e, "fee"),
            safe(text(e, "receivingAccount")),
        ])?;
    }
    write(
        [
            "Expected date",
            "Bank",
            "Certificate",
            "Principal due",
            "Estimated profit",
            "Expected cash",
            "Renewing",
            "Review",
        ]
        .map(String::from)
        .to_vec(),
    )?;
    for e in data["upcoming"].as_array().into_iter().flatten() {
        write(vec![
            text(e, "date").into(),
            safe(text(e, "bank")),
            safe(text(e, "reference")),
            n(e, "principal"),
            n(e, "profit"),
            n(e, "cash"),
            n(e, "renewing"),
            if e["unknown"] == true {
                "Check terms".into()
            } else {
                String::new()
            },
        ])?;
    }
    write(
        [
            "Expected receipt",
            "Certificate",
            "Receiving account",
            "Amount",
            "Of which profit",
        ]
        .map(String::from)
        .to_vec(),
    )?;
    for e in data["upcoming"].as_array().into_iter().flatten() {
        for r in e["receipts"].as_array().into_iter().flatten() {
            write(vec![
                text(e, "date").into(),
                safe(text(e, "reference")),
                safe(text(r, "name")),
                n(r, "amount"),
                n(r, "income"),
            ])?;
        }
    }
    Ok(())
}
