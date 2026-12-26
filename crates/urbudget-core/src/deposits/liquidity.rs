//! Liquid cash and envelope funding are independent measures. This snapshot
//! always uses the whole budget, even on a report filtered to a single bank.
use super::*;

pub fn report(b: &Budget, p: &Value) -> Result<Value, String> {
    crate::domain::validate(b)?;
    let on = super::report::today(p)?;
    let start = day(&on)?;
    let through =
        optional(p, "through").unwrap_or_else(|| (start + chrono::Duration::days(90)).to_string());
    let end = day(&through)?;
    if end < start || (end - start).num_days() > 366 * 5 {
        return Err(t!("Choose a forecast up to five years ahead."));
    }
    let accounts: HashMap<_, _> = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    let mut sums: HashMap<_, _> = b
        .accounts
        .iter()
        .map(|a| (a.id.as_str(), a.opening_balance))
        .collect();
    for x in ledger::transactions(b) {
        if x.date > on {
            continue;
        }
        for (id, n, _) in ledger::postings(&x) {
            if let Some(total) = sums.get_mut(id) {
                *total += n
            }
        }
    }
    let mut liquid = 0i64;
    let mut locked = 0i64;
    let mut outside = 0i64;
    let mut funds = 0i64;
    for a in &b.accounts {
        let n = sums[a.id.as_str()];
        if a.on_budget() {
            funds += if a.kind == AccountKind::Credit {
                n.max(0)
            } else {
                n
            }
        }
        if cash_account(a) {
            liquid += n
        }
        if is_account(a) {
            if a.on_budget() {
                locked += n
            } else {
                outside += n
            }
        }
    }
    let mut by_category: BTreeMap<String, (i64, Vec<Value>)> = BTreeMap::new();
    let (mut next, mut next_name) = (None::<String>, None::<String>);
    let mut next_cash = None::<String>;
    let mut upcoming = vec![];
    let mut linked = 0i64;
    let mut incomplete = false;
    for t in terms(b)?
        .into_iter()
        .filter(|t| t.pending() && t.start <= on)
    {
        let a = accounts.get(t.account_id.as_str()).ok_or_else(link_error)?;
        if a.on_budget() {
            for link in &t.links {
                let x = by_category.entry(link.id.clone()).or_default();
                x.0 += link.amount;
                linked += link.amount;
                x.1.push(json!({"accountId":a.id,"bank":a.name,"id":t.id,"reference":t.reference,"amount":link.amount,"maturity":t.maturity}))
            }
        }
        if t.maturity >= on && next.as_ref().is_none_or(|s| t.maturity < *s) {
            next = Some(t.maturity.clone());
            next_name = Some(super::views::name(&t))
        }
        for (date, profit, expected) in t.projections() {
            if date <= on {
                continue;
            }
            let mut receipts = vec![];
            for (id, n, income) in t.receipts(&date, profit, expected) {
                if !accounts.get(id).is_some_and(|a| cash_account(a)) {
                    incomplete = true;
                    continue;
                }
                if next_cash.as_ref().is_none_or(|s| date < *s) {
                    next_cash = Some(date.clone())
                }
                receipts.push(json!({"accountId":id,"destination":accounts[id].name,"amount":n,"income":income}));
            }
            if date <= through {
                upcoming.push(json!({"accountId":a.id,"reference":t.reference,"date":date,"plan":t.plan,
                    "onBudget":a.on_budget(),"receipts":receipts,"maturity":date==t.maturity,"review":t.plan=="review"||t.estimate().is_none()}))
            }
        }
    }
    upcoming.sort_by(|a, b| text(a, "date").cmp(text(b, "date")));
    let summary = crate::engine::calculate_in(
        b,
        &on[..7],
        &crate::calendar::CalculationContext::new(&on[..7], &on)?,
    )?;
    let mut categories = vec![];
    for (id, (reserved, certificates)) in by_category {
        let available = summary
            .categories
            .iter()
            .find(|v| v.id == id)
            .map_or(0, |v| v.available);
        let name = b
            .categories
            .iter()
            .find(|c| c.id == id)
            .map_or(&id, |c| &c.name);
        categories.push(json!({"categoryId":id,"name":name,"available":available,"locked":reserved,
            "accessible":(available-reserved).max(0),"fundingGap":(reserved-available.max(0)).max(0),"certificates":certificates}));
    }
    let mut data = json!({"today":on,"through":through,"currency":b.currency,"budgetFunds":funds,"unassigned":summary.ready_to_assign,
        "liquid":liquid,"locked":locked,"offBudget":outside,"linked":linked,"unlinked":locked-linked,
        "categories":categories,"nextMaturity":next,"nextName":next_name,"nextReceipt":next_cash,"upcoming":upcoming});
    // Insufficient forecast data must never hide today's ledger or block access
    // to a certificate that needs attention.
    let f = match crate::reports::forecast(b, &on, &through) {
        Ok(v) => v,
        Err(e) => {
            data["incomplete"] = json!(true);
            data["forecastError"] = json!(e);
            return Ok(data);
        }
    };
    incomplete |= f.incomplete;
    let mut changes = HashMap::new();
    let mut inflow = 0i64;
    let mut outflow = 0i64;
    for e in &f.events {
        if !accounts
            .get(e.account_id.as_str())
            .is_some_and(|a| cash_account(a))
        {
            continue;
        }
        if e.peer_id
            .as_deref()
            .and_then(|id| accounts.get(id))
            .is_some_and(|a| cash_account(a))
        {
            continue;
        }
        *changes.entry(e.date.as_str()).or_insert(0i64) += e.amount;
        if e.amount > 0 {
            inflow += e.amount
        } else {
            outflow -= e.amount
        }
    }
    let (mut balance, mut minimum, mut known_min) = (liquid, liquid, liquid);
    let mut low = on.clone();
    let mut first = None;
    let mut known_first = None;
    let mut projected = liquid;
    // What an app warns of and shows as the lowest: whichever line is lower, so the two agree.
    let (mut lowest, mut lowest_on, mut short_from) = (liquid, on.clone(), None);
    let mut months = vec![];
    // Each day's balance from today, as the forecast gives its own: month ends alone would hide a dip between them.
    let (mut known, mut line) = (vec![], vec![]);
    for (i, d) in start.iter_days().take_while(|d| *d <= end).enumerate() {
        let date = d.to_string();
        balance += changes.get(date.as_str()).copied().unwrap_or_default();
        if balance < 0 && known_first.is_none() {
            known_first = Some(date.clone())
        }
        known_min = known_min.min(balance);
        projected = balance
            + f.ahead
                .change
                .get(i)
                .or(f.ahead.change.last())
                .copied()
                .unwrap_or_default();
        if projected < minimum {
            minimum = projected;
            low = date.clone()
        }
        if projected < 0 && first.is_none() {
            first = Some(date.clone())
        }
        let lower = balance.min(projected);
        if lower < lowest {
            lowest = lower;
            lowest_on = date.clone()
        }
        if lower < 0 && short_from.is_none() {
            short_from = Some(date.clone())
        }
        known.push(balance);
        line.push(projected);
        if d == end || crate::calendar::month_end(d) == d {
            months.push(json!({"date":date,"known":balance,"projected":projected}))
        }
    }
    data.as_object_mut().unwrap().extend(json!({"incomplete":incomplete,"inflow":inflow,"outflow":outflow,"end":projected,
        "minimum":minimum,"lowestDate":low,"shortfall":(-minimum).max(0),"firstShortfall":first,
        "scheduledShortfall":(-known_min).max(0),"firstScheduledShortfall":known_first,
        "lowest":{"amount":lowest,"date":lowest_on},"gap":short_from.map(|d| json!({"amount":-lowest,"date":d})),"months":months,"known":known,"line":line}).as_object().unwrap().clone());
    Ok(data)
}
fn cash_account(a: &Account) -> bool {
    a.kind == AccountKind::Cash && a.on_budget() && !a.archived
}
