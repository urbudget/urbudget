//! Liquid cash and envelope funding are independent measures. This snapshot
//! always uses the whole budget, even on a report filtered to a single bank.
use super::views::{amount, l, row, section};
use super::*;

pub fn report(b: &Budget, p: &Value) -> Result<Value, String> {
    crate::domain::validate(b)?;
    let on = super::report::today(p)?;
    let start = day(&on)?;
    let through =
        optional(p, "through").unwrap_or_else(|| (start + chrono::Duration::days(90)).to_string());
    let end = day(&through)?;
    if end < start || (end - start).num_days() > 366 * 5 {
        return Err("Choose a forecast up to five years ahead.".into());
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
    let mut next = None::<String>;
    let mut next_cash = None::<String>;
    let mut upcoming = vec![];
    let mut linked = 0i64;
    let mut incomplete = false;
    for t in terms(b)?
        .into_iter()
        .filter(|t| t.pending() && t.start <= on)
    {
        let a = accounts.get(t.account_id.as_str()).ok_or(LINK_ERROR)?;
        if a.on_budget() {
            for link in &t.links {
                let x = by_category.entry(link.id.clone()).or_default();
                x.0 += link.amount;
                linked += link.amount;
                x.1.push(json!({"accountId":a.id,"bank":a.name,"id":t.id,"reference":t.reference,"amount":link.amount,"maturity":t.maturity}))
            }
        }
        if t.maturity >= on && next.as_ref().is_none_or(|s| t.maturity < *s) {
            next = Some(t.maturity.clone())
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
        "categories":categories,"nextMaturity":next,"nextReceipt":next_cash,"upcoming":upcoming});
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
    let mut months = vec![];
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
        if d == end || crate::calendar::month_end(d) == d {
            months.push(json!({"date":date,"known":balance,"projected":projected}))
        }
    }
    data.as_object_mut().unwrap().extend(json!({"incomplete":incomplete,"inflow":inflow,"outflow":outflow,"end":projected,
        "minimum":minimum,"lowestDate":low,"shortfall":(-minimum).max(0),"firstShortfall":first,
        "scheduledShortfall":(-known_min).max(0),"firstScheduledShortfall":known_first,"months":months}).as_object().unwrap().clone());
    Ok(data)
}
fn cash_account(a: &Account) -> bool {
    a.kind == AccountKind::Cash && a.on_budget() && !a.archived
}

pub(crate) fn sections(data: &Value, out: &mut Vec<Value>) {
    let mut rows = vec![];
    for (key, first, label) in [
        (
            "scheduledShortfall",
            "firstScheduledShortfall",
            l("Scheduled cash shortfall", "عجز نقدي حسب الدفعات المجدولة"),
        ),
        (
            "shortfall",
            "firstShortfall",
            l("Projected cash shortfall", "عجز نقدي متوقع"),
        ),
    ] {
        if amount(data, key) > 0 {
            rows.push(row(
                label,
                &format!(
                    "{} {}",
                    l("First negative day", "أول يوم للعجز"),
                    text(data, first)
                ),
                amount(data, key),
            ))
        }
    }
    rows.push(row(
        l("Budget funds", "أموال الميزانية"),
        l(
            "Includes locked budget deposits",
            "تشمل الودائع المربوطة ضمن الميزانية",
        ),
        amount(data, "budgetFunds"),
    ));
    rows.push(row(
        l("Accessible cash", "النقد المتاح"),
        l(
            "Open cash accounts including savings",
            "الحسابات النقدية المفتوحة بما فيها الادخار",
        ),
        amount(data, "liquid"),
    ));
    rows.push(row(
        l("Locked in budget CDs", "الودائع المربوطة ضمن الميزانية"),
        &format!(
            "{} {} · {} {}",
            l("Linked", "مرتبط"),
            decimal(amount(data, "linked")),
            l("Unlinked", "غير مرتبط"),
            decimal(amount(data, "unlinked"))
        ),
        amount(data, "locked"),
    ));
    if let Some(date) = data["nextMaturity"].as_str() {
        rows.push(json!({"title":format!("{} {date}",l("Next maturity","الاستحقاق التالي")),"detail":format!("{} {}",l("Next expected receipt","الدفعة المتوقعة التالية"),data["nextReceipt"].as_str().unwrap_or("—")),"amount":0,"hideAmount":true,"actions":[]}))
    }
    section(
        out,
        l("Liquidity · All accounts", "السيولة · جميع الحسابات"),
        rows,
    );
    let mut future = vec![];
    if !data["minimum"].is_null() {
        future.push(row(
            l("Expected cash in", "التدفقات النقدية الداخلة"),
            l(
                "Scheduled and projected receipts",
                "الدفعات المجدولة والمتوقعة",
            ),
            amount(data, "inflow"),
        ));
        future.push(row(
            l("Expected cash out", "التدفقات النقدية الخارجة"),
            l("Scheduled cash obligations", "الالتزامات النقدية المجدولة"),
            amount(data, "outflow"),
        ));
        future.push(row(
            l("Lowest projected cash", "أدنى رصيد نقدي متوقع"),
            text(data, "lowestDate"),
            amount(data, "minimum"),
        ));
        for m in data["months"].as_array().into_iter().flatten() {
            future.push(row(
                text(m, "date"),
                &format!(
                    "{} {}",
                    l(
                        "Before spending and income assumptions",
                        "قبل افتراضات الإنفاق والدخل"
                    ),
                    decimal(amount(m, "known"))
                ),
                amount(m, "projected"),
            ));
        }
    }
    if data["incomplete"] == true {
        future.push(json!({"title":l("Forecast incomplete","التوقعات غير مكتملة"),"detail":text(data,"forecastError"),"actions":[],"amount":0,"hideAmount":true}))
    }
    section(
        out,
        &format!(
            "{} · {}",
            l("Cash forecast", "توقعات السيولة"),
            text(data, "through")
        ),
        future,
    );
    let mut categories = vec![];
    for c in data["categories"].as_array().into_iter().flatten() {
        let mut detail = format!(
            "{} {} · {} {}",
            l("Funded", "المموّل"),
            decimal(amount(c, "available")),
            l("Locked", "المربوط"),
            decimal(amount(c, "locked"))
        );
        if amount(c, "fundingGap") > 0 {
            detail.push_str(&format!(
                " · {} {}",
                l("Underfunded", "نقص التمويل"),
                decimal(amount(c, "fundingGap"))
            ))
        }
        categories.push(row(text(c, "name"), &detail, amount(c, "accessible")))
    }
    section(
        out,
        l("Accessible by category", "المتاح حسب الفئة"),
        categories,
    )
}
pub fn page(b: &Budget, p: &Value) -> Result<Value, String> {
    let data = report(b, p)?;
    let mut rows = vec![];
    sections(&data, &mut rows);
    let warning = amount(&data, "shortfall").max(amount(&data, "scheduledShortfall"));
    let label = if warning > 0 {
        l("Cash shortfall", "عجز نقدي")
    } else {
        l("Accessible cash", "النقد المتاح")
    };
    Ok(
        json!({"sections":rows,"title":l("Liquidity","السيولة"),"badge":{"label":label,"amount":if warning>0{warning}else{amount(&data,"liquid")},"warning":warning>0,"locked":amount(&data,"locked"),"lockedLabel":l("Locked","المربوط")}}),
    )
}
