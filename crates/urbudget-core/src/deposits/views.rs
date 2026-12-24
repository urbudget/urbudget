//! Shared form defaults, choices, report rows and review prompts. Clients use
//! their own controls and currency formatters. All amounts on rows are cents.
use super::*;
use crate::i18n::{language, tr, Language};
pub(crate) fn l(en: &'static str, ar: &'static str) -> &'static str {
    if language() == Language::Arabic {
        ar
    } else {
        tr(en)
    }
}
fn label(mode: &str) -> &'static str {
    match mode {
        "includeBudget" => l("Include in budget", "تضمين في الميزانية"),
        "excludeBudget" => l("Exclude from budget", "استبعاد من الميزانية"),
        "link" => l("Link category", "ربط فئة"),
        "unlink" => l("Unlink category", "إلغاء ربط الفئة"),
        "batch" => l("Combined credit", "دفعة مجمّعة"),
        "open" => l("Open certificate", "ربط وديعة"),
        "existing" => l("Use existing balance", "من الرصيد الحالي"),
        "edit" => l("Edit terms", "تعديل الشروط"),
        "payout" => l("Record profit", "تسجيل ربح"),
        "partial" => l("Partial withdrawal", "سحب جزئي"),
        "redeem" => l("Cash out", "استرداد"),
        "renewPrincipal" => l("Renew principal", "تجديد الأصل"),
        "renewAll" => l("Renew all", "تجديد الكل"),
        _ => l("Review at maturity", "المراجعة عند الاستحقاق"),
    }
}
fn action(mode: &str, account: &str, id: &str) -> Value {
    json!({"label":label(mode),"params":{"mode":mode,"accountId":account,"id":id}})
}
pub(crate) fn row(title: &str, detail: &str, amount: i64) -> Value {
    json!({"title":title,"detail":detail,"amount":amount,"actions":[]})
}
pub(crate) fn amount(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}
pub(crate) fn section(sections: &mut Vec<Value>, title: &str, rows: Vec<Value>) {
    if !rows.is_empty() {
        sections.push(json!({"title":title,"rows":rows}))
    }
}
pub fn page(b: &Budget, p: &Value) -> Result<Value, String> {
    if !text(p, "focus").is_empty() {
        return investment_view(b, p);
    }
    let data = report(b, p)?;
    let v = &data["totals"];
    let mut sections = vec![];
    let mut banks = vec![];
    for a in data["allocation"].as_array().unwrap() {
        let account = text(a, "accountId");
        let mut line = row(
            text(a, "name"),
            budget_label(a["onBudget"] == true),
            amount(a, "balance"),
        );
        if a["archived"] == false {
            line["actions"] = json!([
                action("open", account, ""),
                action(
                    if a["onBudget"] == true {
                        "excludeBudget"
                    } else {
                        "includeBudget"
                    },
                    account,
                    ""
                )
            ]);
            if data["certificates"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["accountId"] == account && t["closed"].is_null())
                .count()
                > 1
            {
                line["actions"]
                    .as_array_mut()
                    .unwrap()
                    .push(action("batch", account, ""))
            }
            if amount(a, "difference") > 0 {
                line["actions"]
                    .as_array_mut()
                    .unwrap()
                    .push(action("existing", account, ""))
            }
        }
        banks.push(line);
        if amount(a, "difference") != 0 {
            banks.push(row(
                l("Unallocated balance", "الرصيد غير الموزع"),
                text(a, "name"),
                amount(a, "difference"),
            ))
        }
    }
    section(&mut sections, l("Term deposits", "الودائع لأجل"), banks);
    let reminders = alerts(b, p)?;
    if let Some(list) = reminders["reminders"].as_array() {
        section(
            &mut sections,
            l("Due or coming up in 7 days", "مستحقة أو خلال ٧ أيام"),
            list.clone(),
        )
    }
    if let Some(account) = optional(p, "accountId") {
        let matches = review_matches(b, &account, text(&data, "today"))?;
        section(
            &mut sections,
            l("Review bank entries", "مراجعة المعاملات المصرفية"),
            matches,
        );
    }
    let mut due = vec![];
    for (month, m) in data["ladder"].as_object().unwrap() {
        let mut detail = format!(
            "{} {} · {} {} · {} {}",
            l("Maturing", "المستحق"),
            decimal(amount(m, "principal")),
            l("Est. profit", "الربح المتوقع"),
            decimal(amount(m, "profit")),
            l("Renewing", "التجديد"),
            decimal(amount(m, "renewing"))
        );
        if amount(m, "unknown") > 0 {
            detail.push_str(l(" · Check terms", " · راجع الشروط"))
        }
        due.push(row(month, &detail, amount(m, "cash")));
    }
    section(
        &mut sections,
        l("Expected cash by month", "النقد المتوقع شهرياً"),
        due,
    );
    let mut active = vec![];
    for t in data["certificates"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["closed"].is_null())
    {
        let id = text(t, "id");
        let next = data["upcoming"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id);
        let mut title = format!("{} · {}", text(t, "bank"), text(t, "reference"));
        if next.is_some_and(|n| n["due"] == true) {
            title.push_str(l(" · Due now", " · مستحقة"))
        }
        let mut info = format!(
            "{} – {} · {}",
            text(t, "start"),
            text(t, "maturity"),
            label(text(t, "plan"))
        );
        if let Some(rate) = t["rate"].as_i64() {
            info.push_str(&format!(" · {}%", decimal(rate)))
        }
        if let Some(profit) = t["estimatedProfit"].as_i64() {
            info.push_str(&format!(
                " · {} {}",
                l("Est. profit", "الربح المتوقع"),
                decimal(profit)
            ))
        }
        if let Some(n) = next {
            for receipt in n["receipts"].as_array().into_iter().flatten() {
                let dest = b
                    .accounts
                    .iter()
                    .find(|a| a.id == receipt["accountId"] && !a.archived)
                    .map(|a| a.name.as_str())
                    .unwrap_or(l("Choose destination", "اختر الحساب"));
                info.push_str(&format!(
                    " · {} → {} {}",
                    text(n, "date"),
                    dest,
                    decimal(amount(receipt, "amount"))
                ))
            }
        }
        let mut r = row(&title, &info, amount(t, "outstanding"));
        r["actions"] = Value::Array(
            [
                "redeem",
                "renewPrincipal",
                "renewAll",
                "payout",
                "partial",
                "edit",
            ]
            .iter()
            .map(|m| action(m, text(t, "accountId"), id))
            .collect(),
        );
        if t["onBudget"] == true {
            let account = text(t, "accountId");
            r["actions"]
                .as_array_mut()
                .unwrap()
                .push(action("link", account, id));
        }
        active.push(r);
        if t["onBudget"] == true {
            for link in t["links"].as_array().into_iter().flatten() {
                let mut line = row(
                    text(link, "name"),
                    &format!(
                        "{} · {}",
                        text(t, "reference"),
                        l("Linked principal", "الأصل المرتبط")
                    ),
                    amount(link, "amount"),
                );
                let mut actions = vec![];
                for mode in ["link", "unlink"] {
                    let mut a = action(mode, text(t, "accountId"), id);
                    if mode == "link" {
                        a["label"] = json!(l("Edit link", "تعديل الربط"))
                    }
                    a["params"]["categoryId"] = link["id"].clone();
                    actions.push(a)
                }
                line["actions"] = json!(actions);
                active.push(line);
            }
        }
    }
    section(&mut sections, l("Certificates", "شهادات الإيداع"), active);
    let span = format!("{} – {}", text(&data, "from"), text(&data, "to"));
    let mut totals = vec![];
    for (k, name) in [
        ("opening", l("Opening value", "القيمة الافتتاحية")),
        ("placed", l("New deposits", "ودائع جديدة")),
        ("returned", l("Principal returned", "الأصل المسترد")),
        ("distributed", l("Profit paid out", "الأرباح المصروفة")),
        (
            "retained",
            l("Profit reinvested", "الأرباح المعاد استثمارها"),
        ),
        ("fees", l("Fees", "الرسوم")),
        ("gain", l("Net earnings", "صافي الأرباح")),
        ("otherChange", l("Other changes", "تغيرات أخرى")),
        ("closing", l("Closing value", "القيمة الختامية")),
    ] {
        if amount(v, k) != 0 || matches!(k, "gain" | "closing") {
            totals.push(row(name, "", amount(v, k)))
        }
    }
    section(&mut sections, &span, totals);
    let mut history = vec![];
    for x in data["activity"].as_array().unwrap() {
        let mut title = format!("{} · {}", label(text(x, "mode")), text(x, "reference"));
        if let Some(a) = b
            .accounts
            .iter()
            .find(|a| a.id == x["destination"] && x["mode"] != "renewAll")
        {
            title.push_str(&format!(" → {}", a.name))
        }
        let detail = format!(
            "{} · {} {} · {} {}",
            text(x, "date"),
            l("Profit", "الربح"),
            decimal(amount(x, "profit")),
            l("Fees", "الرسوم"),
            decimal(amount(x, "fee"))
        );
        history.push(row(&title, &detail, amount(x, "principal")))
    }
    section(
        &mut sections,
        l("Activity · Principal", "الحركة · الأصل"),
        history,
    );
    Ok(
        json!({"sections":sections,"title":l("Term deposits","الودائع لأجل"),"save":l("Save","حفظ"),"cancel":l("Cancel","إلغاء")}),
    )
}
pub(crate) fn field(name: &str, label: &str, value: &str, kind: &str) -> Value {
    json!({"name":name,"label":label,"value":value,"kind":kind,"options":[]})
}
pub(crate) fn choice(name: &str, label: &str, value: &str, options: Vec<Value>) -> Value {
    let mut f = field(name, label, value, "choice");
    f["options"] = Value::Array(options);
    f
}
pub(crate) fn option(id: &str, name: &str) -> Value {
    json!({"id":id,"name":name})
}
fn display(n: Option<i64>) -> String {
    n.map(decimal).unwrap_or_default()
}
pub fn form(b: &Budget, p: &Value) -> Result<Value, String> {
    let on = report::today(p)?;
    let account = text(p, "accountId");
    let mode = text(p, "mode");
    if matches!(mode, "includeBudget" | "excludeBudget") {
        return budgeting::membership_form(b, p);
    }
    let on_budget = budgeting::included(b, account);
    let opening = matches!(mode, "open" | "existing");
    let renewing = matches!(mode, "renewPrincipal" | "renewAll");
    let editing = mode == "edit";
    let rows = terms(b)?;
    let term = rows
        .iter()
        .find(|t| t.account_id == account && t.id == text(p, "id") && t.pending());
    if matches!(mode, "link" | "unlink") {
        return budgeting::link_form(b, term.ok_or(budgeting::STALE)?, p);
    }
    if !opening && mode != "batch" && term.is_none() {
        return Err("This certificate is no longer active.".into());
    }
    let accounts: Vec<_> = b
        .accounts
        .iter()
        .filter(|a| cash(b, &a.id))
        .map(|a| option(&a.id, &a.name))
        .collect();
    let mut destination = term
        .map(|t| {
            if mode == "payout" {
                t.profit_account()
            } else {
                t.destination.as_str()
            }
        })
        .filter(|id| cash(b, id))
        .or_else(|| accounts.first().map(|a| text(a, "id")))
        .unwrap_or("");
    let mut categories = vec![option("", l("Unassigned", "غير معيّن"))];
    categories.extend(
        b.categories
            .iter()
            .filter(|c| c.payment_account().is_none())
            .map(|c| option(&c.id, &c.name)),
    );
    let mut fields = vec![];
    let mut params =
        json!({"mode":mode,"accountId":account,"budgetStatus":if on_budget{"on"}else{"off"}});
    if let Some(t) = term {
        params["id"] = json!(t.id);
        params["revision"] = json!(revision(t))
    }
    let mut date = on.clone();
    let mut principal = String::new();
    let mut reference_hint = String::new();
    let mut profit = display(term.and_then(|t| {
        if mode == "payout" {
            t.projections().first().map(|r| r.1)
        } else if mode == "partial" {
            None
        } else {
            t.outstanding()
        }
    }));
    let mut source = destination;
    let mut income_target = term
        .and_then(|t| t.profit_destination.as_deref())
        .filter(|id| cash(b, id))
        .unwrap_or("");
    let mut income_options = vec![option("", l("Create transaction", "إنشاء معاملة"))];
    if !matches!(mode, "existing" | "edit" | "renewAll") {
        let used: HashSet<_> = rows
            .iter()
            .flat_map(|t| {
                t.funding_id
                    .iter()
                    .chain(t.payments.iter().filter_map(|x| x.transaction_id.as_ref()))
            })
            .collect();
        let mut candidates = vec![];
        for x in &b.transactions {
            if used.contains(&x.id)
                || !cash(b, &x.account_id)
                || x.date > on
                || ledger::starting_balance(x)
                || x.amount == 0
                || opening != (x.amount < 0)
            {
                continue;
            }
            let transfer = x.transfer_account_id.as_deref() == Some(account)
                || x.splits
                    .iter()
                    .any(|s| ledger::transfer(s) == Some(account));
            if x.transfer_account_id.is_some() && !transfer {
                continue;
            }
            let bank =
                x.extra.contains_key("bankImportIds") || x.extra.contains_key("importedPayee");
            if !transfer && !bank {
                continue;
            }
            if matches!(mode, "redeem" | "partial")
                && !transfer
                && term.is_some_and(|t| t.start <= x.date)
                && income_options.len() < 201
            {
                let name = b
                    .accounts
                    .iter()
                    .find(|a| a.id == x.account_id)
                    .map(|a| a.name.as_str())
                    .unwrap_or("");
                let mut o = option(
                    &x.id,
                    &format!(
                        "{} · {} · {} · {}",
                        x.date,
                        name,
                        x.payee,
                        decimal(x.amount)
                    ),
                );
                o["defaults"] =
                    json!({"profitDestination":x.account_id,"profit":decimal(x.amount)});
                income_options.push(o)
            }
            let reference = term.is_some_and(|t| mentions(x, &t.reference));
            let expected = term.is_some_and(|t| {
                x.account_id == t.destination
                    && x.date == t.maturity
                    && t.outstanding()
                        .is_some_and(|profit| x.amount == t.remaining() + profit)
            });
            if let Some(t) = term {
                if x.date < t.start || mode == "redeem" && x.amount < t.remaining() {
                    continue;
                }
            }
            candidates.push((reference, expected, transfer, x));
        }
        candidates.sort_by_key(|(r, e, t, x)| std::cmp::Reverse((*r, *e, *t, &x.date)));
        let mut options = vec![option("", l("Create transaction", "إنشاء معاملة"))];
        let mut chosen = "";
        if let Some((reference, expected, _, x)) = candidates.first() {
            if term.is_some_and(|t| x.account_id == t.destination && t.profit_destination.is_none())
                && (*reference || *expected)
                && candidates
                    .iter()
                    .filter(|(r, e, _, _)| (*r, *e) == (*reference, *expected))
                    .count()
                    == 1
                && mode == "redeem"
            {
                let t = term.unwrap();
                if *reference
                    || rows
                        .iter()
                        .filter(|s| {
                            s.pending()
                                && s.account_id == account
                                && s.maturity == t.maturity
                                && s.remaining() == t.remaining()
                        })
                        .count()
                        == 1
                {
                    chosen = &x.id;
                    date = x.date.clone();
                    profit = decimal(x.amount - t.remaining());
                }
            }
        }
        if let Some(id) = optional(p, "match") {
            let pos = candidates
                .iter()
                .position(|(_, _, _, x)| x.id == id)
                .ok_or(LINK_ERROR)?;
            candidates.swap(0, pos);
            let x = candidates[0].3;
            chosen = &x.id;
            date = x.date.clone();
            if opening {
                principal = decimal(-x.amount);
                source = &x.account_id;
                reference_hint = masked_hint(x).unwrap_or_default()
            } else if let Some(t) = term {
                destination = &x.account_id;
                if mode != "redeem" || x.amount != t.remaining() || income_target.is_empty() {
                    profit = decimal(x.amount - if mode == "redeem" { t.remaining() } else { 0 });
                    income_target = "";
                }
            }
        }
        for (_, _, _, x) in candidates.into_iter().take(200) {
            let name = b
                .accounts
                .iter()
                .find(|a| a.id == x.account_id)
                .map(|a| a.name.as_str())
                .unwrap_or("");
            let mut o = option(
                &x.id,
                &format!(
                    "{} · {} · {} · {}",
                    x.date,
                    name,
                    x.payee,
                    decimal(x.amount)
                ),
            );
            o["defaults"] = json!({"date":x.date});
            if !opening {
                o["defaults"]["destination"] = json!(x.account_id)
            }
            if mode == "batch" {
                o["defaults"]["destination"] = json!(x.account_id);
                o["defaults"]["total"] = json!(decimal(x.amount))
            }
            if opening {
                o["defaults"]["principal"] = json!(decimal(-x.amount));
                o["defaults"]["source"] = json!(x.account_id);
                if let Some(reference) = masked_hint(x) {
                    o["defaults"]["reference"] = json!(reference)
                }
            } else if let Some(t) = term.filter(|_| mode != "partial") {
                if mode != "redeem" || x.amount != t.remaining() || income_target.is_empty() {
                    o["defaults"]["profit"] = json!(decimal(
                        x.amount - if mode == "redeem" { t.remaining() } else { 0 }
                    ));
                    o["defaults"]["profitDestination"] = json!("");
                }
            }
            options.push(o);
        }
        if options.len() > 1 {
            fields.push(choice(
                "transactionId",
                l("Match bank entry", "ربط بمعاملة مصرفية"),
                chosen,
                options,
            ))
        }
    }
    if !editing {
        fields.push(field("date", l("Date", "التاريخ"), &date, "date"))
    }
    if mode == "batch" {
        fields.push(choice(
            "destination",
            l("Pay into", "حساب الاستلام"),
            destination,
            accounts.clone(),
        ));
        fields.push(field(
            "total",
            l("Full bank credit", "مبلغ الإيداع الكامل"),
            "",
            "money",
        ));
        for t in rows
            .iter()
            .filter(|t| t.pending() && t.account_id == account)
        {
            params["revisions"][&t.id] = json!(revision(t));
            let prompt = format!(
                "{} · {} · {}",
                t.reference,
                decimal(t.remaining()),
                l(
                    "Actual profit (leave blank to skip)",
                    "الربح الفعلي (اتركه فارغاً للتخطي)"
                )
            );
            fields.push(field(&format!("profit_{}", t.id), &prompt, "", "money"));
        }
        return Ok(
            json!({"title":label(mode),"params":params,"fields":fields,"save":l("Save","حفظ"),"cancel":l("Cancel","إلغاء")}),
        );
    }
    if opening || mode == "partial" {
        fields.push(field(
            "principal",
            l("Principal", "الأصل"),
            &principal,
            "money",
        ))
    }
    if mode == "open" {
        fields.push(choice(
            "source",
            l("Fund from", "تمويل من"),
            source,
            accounts.clone(),
        ))
    }
    if !opening && !editing {
        fields.push(field(
            "profit",
            l("Actual profit", "الربح الفعلي"),
            &profit,
            "money",
        ));
        fields.push(field(
            "fee",
            l("Fee (optional)", "الرسوم (اختياري)"),
            "",
            "money",
        ));
        if mode != "renewAll" || on_budget {
            fields.push(choice(
                "feeCategoryId",
                l("Fee category", "فئة الرسوم"),
                "",
                categories.clone(),
            ))
        }
    }
    if !on_budget && matches!(mode, "open" | "redeem" | "partial") {
        let default = term
            .and_then(|t| t.category_id.as_deref())
            .filter(|id| categories.iter().any(|c| c["id"] == *id))
            .unwrap_or("");
        fields.push(choice(
            "categoryId",
            l("Principal category", "فئة الأصل"),
            default,
            categories,
        ))
    }
    fields.push(choice(
        "destination",
        l("Pay into", "حساب الاستلام"),
        destination,
        accounts.clone(),
    ));
    if mode != "payout" {
        let mut choices = vec![option(
            "",
            l("Same as receiving account", "نفس حساب الاستلام"),
        )];
        choices.extend(accounts.clone());
        fields.push(choice(
            "profitDestination",
            l("Pay profit into", "حساب استلام الربح"),
            income_target,
            choices,
        ));
        if matches!(mode, "redeem" | "partial") && income_options.len() > 1 {
            fields.push(choice(
                "profitTransactionId",
                l(
                    "Separate profit credit (optional)",
                    "دفعة الربح المنفصلة (اختياري)",
                ),
                "",
                income_options,
            ))
        }
    }
    if opening || renewing || editing {
        let reference = term
            .map(|t| t.reference.as_str())
            .unwrap_or(&reference_hint);
        fields.push(field(
            "reference",
            if renewing {
                l("New reference", "المرجع الجديد")
            } else {
                l("Certificate reference", "مرجع الشهادة")
            },
            reference,
            "text",
        ));
        fields.push(field(
            "maturity",
            l("Maturity date", "تاريخ الاستحقاق"),
            term.filter(|_| editing)
                .map(|t| t.maturity.as_str())
                .unwrap_or(""),
            "date",
        ));
        fields.push(field(
            "rate",
            l(
                "Annual rate % (simple, actual/365)",
                "المعدل السنوي ٪ (بسيط، فعلي/٣٦٥)",
            ),
            &display(term.filter(|_| editing).and_then(|t| t.rate)),
            "money",
        ));
        fields.push(field(
            "quoted",
            l(
                "Total expected profit (overrides rate)",
                "إجمالي الربح المتوقع (بدلاً من المعدل)",
            ),
            &display(term.filter(|_| editing).and_then(|t| t.quoted)),
            "money",
        ));
        fields.push(choice(
            "interval",
            l("Profit payments", "دفعات الربح"),
            &term.map_or(0, |t| t.interval).to_string(),
            vec![
                option("0", l("At maturity", "عند الاستحقاق")),
                option("1", l("Monthly", "شهرياً")),
                option("3", l("Quarterly", "ربع سنوي")),
                option("6", l("Every six months", "نصف سنوي")),
                option("12", l("Yearly", "سنوياً")),
            ],
        ));
        fields.push(choice(
            "plan",
            l("At maturity", "عند الاستحقاق"),
            term.map(|t| t.plan.as_str()).unwrap_or("review"),
            ["review", "redeem", "renewPrincipal", "renewAll"]
                .into_iter()
                .map(|m| option(m, label(m)))
                .collect(),
        ));
    }
    Ok(
        json!({"title":label(mode),"params":params,"fields":fields,"save":l("Save","حفظ"),"cancel":l("Cancel","إلغاء")}),
    )
}

fn investment_view(b: &Budget, p: &Value) -> Result<Value, String> {
    let on = report::today(p)?;
    let filter = crate::reports::Filter {
        from: text(p, "from").into(),
        to: text(p, "to").into(),
        account_ids: p["accountIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        category_ids: vec![],
    };
    let inv = crate::investment_stats::portfolio_on(b, &filter, Some(&on))?;
    let Some(data) = inv.term_deposits else {
        return Ok(json!({"sections":[]}));
    };
    let focus = text(p, "focus");
    let v = &data["totals"];
    let combined = &data["combined"];
    let brokers = amount(combined, "brokerAccounts") > 0;
    let mut rows = vec![];
    if focus == "allocation" || focus == "overview" {
        if brokers {
            rows.push(row(
                l("Brokerage accounts", "حسابات الوساطة"),
                "",
                amount(combined, "brokerBalance"),
            ))
        }
        rows.push(row(
            l("Term deposits", "الودائع لأجل"),
            "",
            amount(v, "balance"),
        ));
        if brokers {
            rows.push(row(
                l("Combined balance", "إجمالي الرصيد"),
                "",
                amount(combined, "balance"),
            ))
        }
        for a in data["allocation"].as_array().unwrap() {
            rows.push(row(
                text(a, "name"),
                l("Register balance", "رصيد الحساب"),
                amount(a, "balance"),
            ));
        }
    } else {
        if focus == "performance" {
            for (k, title) in [
                ("opening", l("Opening value", "القيمة الافتتاحية")),
                ("placed", l("New deposits", "ودائع جديدة")),
                ("returned", l("Principal returned", "الأصل المسترد")),
                ("closing", l("Closing value", "القيمة الختامية")),
            ] {
                rows.push(row(title, "", amount(v, k)));
            }
        }
        for (key, title) in [
            ("distributed", l("Profit paid out", "الأرباح المصروفة")),
            (
                "retained",
                l("Profit reinvested", "الأرباح المعاد استثمارها"),
            ),
            ("fees", l("Fees", "الرسوم")),
            ("gain", l("Net deposit earnings", "صافي أرباح الودائع")),
        ] {
            rows.push(row(title, "", amount(v, key)));
        }
        if brokers && focus != "performance" {
            rows.push(row(
                l(
                    "Reported brokerage income, net",
                    "صافي الدخل المبلّغ عنه من الوساطة",
                ),
                "",
                amount(combined, "brokerNetIncome"),
            ));
            rows.push(row(
                l(
                    "Combined reported income, net",
                    "إجمالي صافي الدخل المبلّغ عنه",
                ),
                "",
                amount(combined, "netIncome"),
            ));
        }
    }
    Ok(
        json!({"sections":[{"title":l("Term deposits","الودائع لأجل"),"rows":rows}],"brokerage":brokers,
        "note":if brokers{l("The remaining figures cover brokerage accounts only.","الأرقام التالية تخص حسابات الوساطة فقط.")}else{""}}),
    )
}

pub fn reclassification(before: &Budget, after: &Budget, id: &str) -> Option<String> {
    let invested = |b: &Budget| crate::investments::invested_accounts(b).contains(id);
    let mut count = 0;
    let mut outgoing = 0;
    let mut incoming = 0;
    for x in ledger::transactions(before) {
        let Some(peer) = x.transfer_account_id.as_deref() else {
            continue;
        };
        let (other, amount) = if peer == id {
            (&x.account_id[..], -x.amount)
        } else if x.account_id == id {
            (peer, x.amount)
        } else {
            continue;
        };
        if !before
            .accounts
            .iter()
            .any(|a| a.id == other && a.on_budget())
        {
            continue;
        }
        count += 1;
        if amount > 0 {
            outgoing += amount
        } else {
            incoming -= amount
        }
    }
    if count == 0 {
        return None;
    }
    let warning = if invested(before) == invested(after) {
        l(
            "Existing transfers keep their investment treatment.",
            "تبقى التحويلات السابقة ضمن الاستثمارات.",
        )
    } else if invested(after) {
        l("Earlier transfers will be reported as investments and excluded from spending and income.","ستُعرض التحويلات السابقة كاستثمارات وستُستثنى من المصروفات والدخل.")
    } else {
        l(
            "Earlier transfers will count toward spending or income according to their categories.",
            "ستدخل التحويلات السابقة في المصروفات أو الدخل حسب فئاتها.",
        )
    };
    Some(format!(
        "{warning} {} · {count} · {} {} {} · {} {} {}",
        l("Transfers", "تحويلات"),
        l("Out", "الصادر"),
        decimal(outgoing),
        before.currency,
        l("In", "الوارد"),
        decimal(incoming),
        before.currency
    ))
}

pub fn alerts(b: &Budget, p: &Value) -> Result<Value, String> {
    let on = report::today(p)?;
    let until = day(&on)?
        .checked_add_days(chrono::Days::new(7))
        .ok_or(LINK_ERROR)?
        .to_string();
    let mut reminders = vec![];
    let mut due = 0;
    for t in terms(b)?
        .iter()
        .filter(|t| t.pending() && report::includes(p, &t.account_id))
    {
        validate_terms(t)?;
        let Some((date, profit, cash)) = t.projections().into_iter().next() else {
            continue;
        };
        if date > until {
            continue;
        }
        if date <= on {
            due += 1
        }
        let kind = if date == t.maturity {
            label(&t.plan)
        } else {
            label("payout")
        };
        let label = if date <= on {
            l("Due now", "مستحقة الآن")
        } else {
            l("Upcoming", "قريباً")
        };
        let mut r = row(
            &format!("{label} · {}", t.reference),
            &format!("{date} · {kind}"),
            if date == t.maturity {
                t.remaining()
            } else {
                profit
            },
        );
        r["cash"] = json!(cash);
        r["date"] = json!(date);
        reminders.push(r);
    }
    reminders.sort_by(|a, b| text(a, "date").cmp(text(b, "date")));
    Ok(json!({"due":due,"reminders":reminders}))
}

fn masked_hint(x: &Transaction) -> Option<String> {
    let s = x.memo.split("CD ••••").nth(1)?.get(..4)?;
    s.chars().all(|c| c.is_ascii_digit()).then(|| s.into())
}
fn mentions(x: &Transaction, reference: &str) -> bool {
    [&x.memo, &x.payee].iter().any(|s| {
        s.split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case(reference))
    })
}

fn review_matches(b: &Budget, account: &str, on: &str) -> Result<Vec<Value>, String> {
    let rows = terms(b)?;
    let used: HashSet<_> = rows
        .iter()
        .flat_map(|t| {
            t.funding_id
                .iter()
                .chain(t.payments.iter().filter_map(|p| p.transaction_id.as_ref()))
        })
        .collect();
    let mut by_reference: HashMap<String, Vec<&Term>> = HashMap::new();
    let mut by_amount: HashMap<(&str, &str, i64), Vec<&Term>> = HashMap::new();
    for t in rows
        .iter()
        .filter(|t| t.pending() && t.account_id == account)
    {
        by_reference
            .entry(t.reference.to_ascii_lowercase())
            .or_default()
            .push(t);
        if let Some(profit) = t.outstanding() {
            by_amount
                .entry((
                    &t.destination,
                    &t.maturity,
                    t.remaining()
                        + if t.profit_destination.is_some() {
                            0
                        } else {
                            profit
                        },
                ))
                .or_default()
                .push(t);
        }
    }
    let mut review = vec![];
    for x in b.transactions.iter().rev() {
        if used.contains(&x.id)
            || x.date.as_str() > on
            || !cash(b, &x.account_id)
            || ledger::starting_balance(x)
            || x.status == Cleared::Reconciled
        {
            continue;
        }
        let transfer = x.transfer_account_id.as_deref() == Some(account)
            || x.splits
                .iter()
                .any(|s| ledger::transfer(s) == Some(account));
        if !transfer
            && (x.transfer_account_id.is_some()
                || !x.extra.contains_key("bankImportIds") && !x.extra.contains_key("importedPayee"))
        {
            continue;
        }
        let mut r = row(&x.payee, &x.date, x.amount);
        let mut actions = vec![];
        if x.amount < 0 && transfer {
            actions.push(action("open", account, ""));
        } else if x.amount > 0 {
            let mut found = BTreeMap::new();
            for word in [&x.memo, &x.payee]
                .into_iter()
                .flat_map(|s| s.split(|c: char| !c.is_alphanumeric()))
            {
                if let Some(terms) = by_reference.get(&word.to_ascii_lowercase()) {
                    for t in terms {
                        if t.start <= x.date {
                            found.insert(&t.id, *t);
                        }
                    }
                }
            }
            if found.is_empty() {
                if let Some(terms) =
                    by_amount.get(&(x.account_id.as_str(), x.date.as_str(), x.amount))
                {
                    for t in terms {
                        found.insert(&t.id, *t);
                    }
                }
            }
            for t in found.values() {
                let mode = if x.amount >= t.remaining() {
                    "redeem"
                } else {
                    "payout"
                };
                let mut a = action(mode, account, &t.id);
                a["label"] = json!(format!("{} · {}", label(mode), t.reference));
                actions.push(a)
            }
        }
        if actions.is_empty() {
            continue;
        }
        for a in &mut actions {
            a["params"]["match"] = json!(x.id)
        }
        r["actions"] = json!(actions);
        review.push(r);
        if review.len() == 50 {
            break;
        }
    }
    Ok(review)
}
