use super::*;
use crate::deposits::views::amount;

#[derive(Default)]
struct Totals {
    opening: i64,
    closing: i64,
    balance: i64,
    weighted: i128,
    retained: i64,
    distributed: i64,
    linked: i64,
}
impl Totals {
    fn fields(&self, days: i64) -> Value {
        let avg = if days > 0 {
            self.weighted as f64 / days as f64
        } else {
            0.
        };
        let earned = self.retained + self.distributed;
        let period_yield = (avg > 0.).then(|| 100. * earned as f64 / avg);
        json!({"balance":self.balance,"opening":self.opening,"closing":self.closing,
            "growth":self.closing-self.opening,"netContributions":self.closing-self.opening-self.retained,
            "average":if days>0 { ((self.weighted + self.weighted.signum()*i128::from(days/2))/i128::from(days)) as i64 } else {0},"retained":self.retained,"distributed":self.distributed,
            "earned":earned,"yieldPercent":period_yield,"linked":self.linked})
    }
    fn add(&mut self, x: &Self) {
        self.opening += x.opening;
        self.closing += x.closing;
        self.balance += x.balance;
        self.weighted += x.weighted;
        self.retained += x.retained;
        self.distributed += x.distributed;
        self.linked += x.linked;
    }
}
pub fn report(b: &Budget, p: &Value) -> Result<Value, String> {
    validate(b)?;
    let on = today(p)?;
    let (from, to) = month_range(p, &on)?;
    let cd = crate::deposits::report(b, p)?;
    let plans = read(b)?;
    let start = day(&format!("{from}-01"))?;
    let end = calendar::month_end(day(&format!("{to}-01"))?).min(day(&on)?);
    let days = ((end - start).num_days() + 1).max(0);
    let summary = if plans
        .iter()
        .any(|v| !v.goals.is_empty() && includes(p, &v.id))
    {
        Some(crate::engine::calculate_in(
            b,
            &on[..7],
            &calendar::CalculationContext::new(&on[..7], &on)?,
        )?)
    } else {
        None
    };
    let mut data = BTreeMap::new();
    for a in b
        .accounts
        .iter()
        .filter(|a| is_account(a) && includes(p, &a.id))
    {
        let n = a.opening_balance;
        data.insert(
            a.id.as_str(),
            (
                a,
                Totals {
                    balance: n,
                    opening: n,
                    closing: n,
                    ..Default::default()
                },
            ),
        );
    }
    let mut monthly = BTreeMap::<String, (i64, i64)>::new();
    for x in ledger::transactions(b) {
        if x.date > on {
            continue;
        }
        for (id, n, _) in ledger::postings(&x) {
            if let Some((_, s)) = data.get_mut(id) {
                s.balance += n;
                let date = day(&x.date)?;
                if date < start {
                    s.opening += n;
                }
                if date <= end {
                    s.closing += n;
                    if date >= start {
                        // A posting contributes to every end-of-day balance from
                        // its date through the last day in the period, inclusive.
                        s.weighted += i128::from(n) * i128::from((end - date).num_days() + 1);
                        monthly.entry(x.date[..7].into()).or_default().0 += n;
                    }
                }
            }
        }
    }
    let mut accounts = vec![];
    let mut credits = vec![];
    let mut goals = vec![];
    let mut totals = Totals::default();
    for (id, (a, mut s)) in data {
        let plan = plans
            .iter()
            .find(|v| v.id == id)
            .cloned()
            .unwrap_or_else(|| Plan {
                id: id.into(),
                ..Default::default()
            });
        s.weighted += i128::from(s.opening) * i128::from(days);
        for c in &plan.credits {
            if c.date > on || c.date[..7] < from[..] || c.date[..7] > to[..] {
                continue;
            }
            if c.destination == id {
                s.retained += c.amount
            } else {
                s.distributed += c.amount
            }
            monthly.entry(c.date[..7].into()).or_default().1 += c.amount;
            credits.push(json!({"accountId":id,"name":a.name,"id":c.id,"date":c.date,"amount":c.amount,"destination":c.destination,"transactionId":c.transaction_id}));
        }
        for g in &plan.goals {
            // A goal an earlier version left behind when its category was deleted.
            let Some(cat) = b.categories.iter().find(|c| c.id == g.id) else { continue };
            let status = summary
                .as_ref()
                .and_then(|v| v.categories.iter().find(|c| c.id == g.id));
            let available = status.map_or(0, |c| c.available);
            let target = g
                .target
                .or_else(|| status.map(|c| c.month_target).filter(|n| *n > 0));
            s.linked += available.max(0);
            goals.push(json!({"accountId":id,"account":a.name,"categoryId":g.id,"category":cat.name,
                "available":available,"target":target,"remaining":target.map(|n|(n-available).max(0)),
                "progress":target.map(|n|((i128::from(available.max(0))*100/i128::from(n)).min(100)) as u32)}))
        }
        let mut entry = json!({"accountId":id,"name":a.name,"archived":a.archived,"terms":plan.terms,"revision":plan.revision(),"current":plan.terms_on(&on)});
        entry
            .as_object_mut()
            .unwrap()
            .extend(s.fields(days).as_object().unwrap().clone());
        // One account's page lists every credit posted for it, whatever the period.
        if text(p, "accountId") == id {
            entry["history"] = json!(plan.credits.iter().rev().map(|c| json!({"id":c.id,"date":c.date,"amount":c.amount,"destination":c.destination,"transactionId":c.transaction_id})).collect::<Vec<_>>());
        }
        accounts.push(entry);
        totals.add(&s);
    }
    credits.sort_by(|a, b| text(b, "date").cmp(text(a, "date")));
    let mut months = vec![];
    let mut liquid = totals.opening;
    for m in cd["months"].as_array().into_iter().flatten() {
        let month = text(m, "month");
        if month > &on[..7] {
            continue;
        }
        let (delta, interest) = monthly.get(month).copied().unwrap_or_default();
        liquid += delta;
        let locked = amount(m, "balance");
        let gain = amount(m, "gain");
        months.push(
            json!({"month":month,"liquid":liquid,"locked":locked,"combined":liquid+locked,
            "growth":delta,"interest":interest,"depositGain":gain,"netEarnings":interest+gain}),
        );
    }
    let through = day(&on)?
        .checked_add_months(Months::new(12))
        .ok_or_else(stale)?
        .to_string();
    let mut estimates = vec![];
    let mut incomplete = plans
        .iter()
        .filter(|v| includes(p, &v.id) && cash(b, &v.id))
        .any(|p| p.terms_on(&on).is_some_and(|t| !cash(b, &t.destination)));
    if plans
        .iter()
        .any(|v| !v.terms.is_empty() && includes(p, &v.id))
    {
        match crate::reports::forecast(b, &on, &through) {
            Ok(f) => {
                incomplete |= f.incomplete;
                estimates = f
                    .savings_interest
                    .into_iter()
                    .filter(|e| includes(p, &e.account_id))
                    .collect();
            }
            Err(_) => incomplete = true,
        }
    }
    let deposits = &cd["totals"];
    let combined = json!({"liquid":totals.balance,"locked":amount(deposits,"principal"),"onBudgetPrincipal":amount(deposits,"onBudgetPrincipal"),"offBudgetPrincipal":amount(deposits,"offBudgetPrincipal"),"depositBalance":amount(deposits,"balance"),"unallocated":amount(deposits,"difference"),"balance":totals.balance+amount(deposits,"balance"),
        "growth":totals.closing-totals.opening+amount(deposits,"closing")-amount(deposits,"opening"),
        "netEarnings":totals.distributed+totals.retained+amount(deposits,"gain"),
        "projectedInterest":estimates.iter().map(|x|x.amount).sum::<i64>()});
    // Measurement depends on the selected accounts, not on what the writer
    // can create. A goal or unrelated upgrade supplies no earnings history.
    let tracks_interest = plans.iter().any(|plan| includes(p, &plan.id)
        && (!plan.credits.is_empty() || !plan.terms.is_empty()));
    let has_deposits = cd["certificates"].as_array().is_some_and(|a| !a.is_empty());
    let balances_only = !tracks_interest && !has_deposits;
    Ok(
        json!({"balancesOnly":balances_only,"today":on,"currency":b.currency,"from":from,"to":to,"days":days,"through":through,"incomplete":incomplete,
        "combined":combined,"savings":totals.fields(days),"accounts":accounts,"credits":credits,"goals":goals,"months":months,"estimates":estimates,"deposits":cd}),
    )
}

pub fn csv(b: &Budget, p: &Value) -> Result<String, String> {
    let r = report(b, p)?;
    let mut w = csv::WriterBuilder::new()
        .flexible(true)
        .from_writer(Vec::new());
    let safe = |s: &str| {
        if s.trim_start().starts_with(['=', '+', '-', '@']) {
            format!("'{s}")
        } else {
            s.to_string()
        }
    };
    let n = |v: &Value, k: &str| decimal(amount(v, k));
    let mut write = |fields: Vec<String>| w.write_record(fields).map_err(|e| e.to_string());
    if r["balancesOnly"] == true {
        write(vec![
            "Savings".into(), b.currency.clone(), text(&r, "from").into(),
            text(&r, "to").into(), text(&r, "today").into(),
        ])?;
        write(vec!["Month".into(), "Balance".into(), "Change".into()])?;
        for m in r["months"].as_array().into_iter().flatten() {
            write(vec![text(m, "month").into(), n(m, "liquid"), n(m, "growth")])?;
        }
        write(["Savings account", "Balance today", "Opening", "Closing", "Average daily balance", "Growth"]
            .into_iter().map(String::from).collect())?;
        for a in r["accounts"].as_array().into_iter().flatten() {
            write(vec![
                safe(text(a, "name")), n(a, "balance"), n(a, "opening"),
                n(a, "closing"), n(a, "average"), n(a, "growth"),
            ])?;
        }
        return String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string());
    }
    write(vec![
        "Savings & Deposits".into(),
        b.currency.clone(),
        text(&r, "from").into(),
        text(&r, "to").into(),
        text(&r, "today").into(),
    ])?;
    write(
        vec![
            "Month",
            "Liquid savings",
            "Term deposits",
            "Combined",
            "Savings growth",
            "Interest",
            "Deposit gain",
            "Net earnings",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    )?;
    for m in r["months"].as_array().into_iter().flatten() {
        write(vec![
            text(m, "month").into(),
            n(m, "liquid"),
            n(m, "locked"),
            n(m, "combined"),
            n(m, "growth"),
            n(m, "interest"),
            n(m, "depositGain"),
            n(m, "netEarnings"),
        ])?;
    }
    write(
        vec![
            "Savings account",
            "Balance today",
            "Opening",
            "Closing",
            "Average daily balance",
            "Retained",
            "Paid out",
            "Interest",
            "Period yield %",
            "Growth",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    )?;
    for a in r["accounts"].as_array().into_iter().flatten() {
        write(vec![
            safe(text(a, "name")),
            n(a, "balance"),
            n(a, "opening"),
            n(a, "closing"),
            n(a, "average"),
            n(a, "retained"),
            n(a, "distributed"),
            n(a, "earned"),
            a["yieldPercent"]
                .as_f64()
                .map(|v| format!("{v:.4}"))
                .unwrap_or_default(),
            n(a, "growth"),
        ])?;
    }
    write(vec![
        "Savings account".into(),
        "Category".into(),
        "Available".into(),
        "Target".into(),
        "Remaining".into(),
    ])?;
    for g in r["goals"].as_array().into_iter().flatten() {
        write(vec![
            safe(text(g, "account")),
            safe(text(g, "category")),
            n(g, "available"),
            g["target"].as_i64().map(decimal).unwrap_or_default(),
            g["remaining"].as_i64().map(decimal).unwrap_or_default(),
        ])?;
    }
    let name = |id: &str| {
        safe(
            b.accounts
                .iter()
                .find(|a| a.id == id)
                .map_or(id, |a| &a.name),
        )
    };
    for (key, label) in [
        ("credits", "Posted interest"),
        ("estimates", "Estimated interest"),
    ] {
        write(vec![
            "Date".into(),
            "Savings account".into(),
            "Destination".into(),
            label.into(),
        ])?;
        for c in r[key].as_array().into_iter().flatten() {
            write(vec![
                text(c, "date").into(),
                name(text(c, "accountId")),
                name(text(c, "destination")),
                n(c, "amount"),
            ])?;
        }
    }
    crate::deposits::write_csv(&mut w, &r["deposits"])?;
    String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
