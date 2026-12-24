use super::*;
use crate::deposits::views::{amount, choice, field, l, option, row, section};

fn label(mode: &str) -> &'static str {
    match mode {
        "configure" => l("Interest settings", "إعدادات الأرباح"),
        "credit" => l("Record interest", "تسجيل الأرباح"),
        "goal" => l("Link goal", "ربط هدف"),
        "removeRate" => l("Remove rate", "حذف المعدل"),
        "unlinkCredit" => l("Unlink credit", "إلغاء ربط الدفعة"),
        _ => l("Unlink goal", "إلغاء ربط الهدف"),
    }
}
fn method(key: &str) -> &'static str {
    match key {
        "daily360" => l("Daily balance / 360", "الرصيد اليومي / ٣٦٠"),
        "minimum365" => l("Monthly minimum / 365", "أدنى رصيد شهري / ٣٦٥"),
        _ => l("Daily balance / 365", "الرصيد اليومي / ٣٦٥"),
    }
}
fn freq(months: u32) -> &'static str {
    match months {
        3 => l("Quarterly", "ربع سنوي"),
        6 => l("Twice a year", "نصف سنوي"),
        12 => l("Yearly", "سنوي"),
        _ => l("Monthly", "شهري"),
    }
}
fn action(mode: &str, account: &str, id: &str) -> Value {
    json!({"label":label(mode),"params":{"mode":mode,"accountId":account,"id":id}})
}
fn name<'a>(b: &'a Budget, id: &str) -> &'a str {
    b.accounts
        .iter()
        .find(|a| a.id == id)
        .map_or(l("Choose an account", "اختر حسابًا"), |a| &a.name)
}
fn pay_day(n: u32) -> String {
    if n == 0 {
        l("Month end", "آخر الشهر").into()
    } else {
        format!("{} {n}", l("Day", "اليوم"))
    }
}
fn terms(b: &Budget, t: &Terms) -> String {
    let to = if cash(b, &t.destination) {
        name(b, &t.destination)
    } else {
        l("Choose an open account", "اختر حسابًا مفتوحًا")
    };
    format!(
        "{}% · {} · {} · {} → {to}",
        percent(t.rate_ppm),
        method(&t.method),
        freq(t.frequency),
        pay_day(t.pay_day)
    )
}
fn yield_label(v: &Value) -> String {
    let value = v["yieldPercent"]
        .as_f64()
        .map(|x| format!("{x:.3}%"))
        .unwrap_or_else(|| "—".into());
    format!(
        "{} {value}",
        l("Effective period yield", "العائد الفعلي للفترة")
    )
}
pub fn page(b: &Budget, p: &Value) -> Result<Value, String> {
    let r = report(b, p)?;
    let id = text(p, "accountId");
    let edit = !id.is_empty();
    let cd = &r["deposits"];
    let totals = &r["savings"];
    let combined = &r["combined"];
    let mut sections = vec![];
    let plan = read(b)?
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_default();
    let open = edit && cash(b, id);
    let on = text(&r, "today");
    let period = format!("{} – {}", text(&r, "from"), text(&r, "to"));
    let mut balances = vec![];
    if edit {
        let detail = plan.terms_on(on).map(|t| terms(b, t)).unwrap_or_else(|| {
            l(
                "On budget · Interest tracking is optional",
                "ضمن الميزانية · تتبع الأرباح اختياري",
            )
            .into()
        });
        let mut a = row(name(b, id), &detail, amount(totals, "balance"));
        if open {
            a["actions"] = json!([
                action("configure", id, ""),
                action("credit", id, ""),
                action("goal", id, "")
            ])
        }
        balances.push(a);
    } else {
        balances.push(row(
            l("Liquid savings", "المدخرات المتاحة"),
            l("On budget", "ضمن الميزانية"),
            amount(combined, "liquid"),
        ));
        balances.push(row(
            l("Locked principal", "أصل الودائع المربوط"),
            &format!(
                "{} {} · {} {}",
                l("On budget", "ضمن الميزانية"),
                decimal(amount(combined, "onBudgetPrincipal")),
                l("Off budget", "خارج الميزانية"),
                decimal(amount(combined, "offBudgetPrincipal"))
            ),
            amount(&cd["totals"], "principal"),
        ));
        if amount(&cd["totals"], "difference") != 0 {
            balances.push(row(
                l("Unallocated deposit balance", "رصيد ودائع غير موزع"),
                l("Review the deposit accounts", "راجع حسابات الودائع"),
                amount(&cd["totals"], "difference"),
            ));
        }
        balances.push(row(
            l("Total balance", "إجمالي الرصيد"),
            on,
            amount(combined, "balance"),
        ));
    }
    section(&mut sections, l("Balances today", "أرصدة اليوم"), balances);
    if !edit
        && b.accounts
            .iter()
            .any(|a| crate::deposits::is_account(a) && a.on_budget())
    {
        let snapshot = crate::deposits::liquidity::report(b, &json!({"today":on}))?;
        crate::deposits::liquidity::sections(&snapshot, &mut sections);
    }
    let mut result = vec![
        row(
            l("Average daily balance", "متوسط الرصيد اليومي"),
            &yield_label(totals),
            amount(totals, "average"),
        ),
        row(
            l("Savings growth", "نمو المدخرات"),
            &format!(
                "{} {}",
                l("Net contributions", "صافي المساهمات"),
                decimal(amount(totals, "netContributions"))
            ),
            amount(totals, "growth"),
        ),
        row(
            l("Savings interest", "أرباح الادخار"),
            &format!(
                "{} {} · {} {}",
                l("Retained", "المحتفظ به"),
                decimal(amount(totals, "retained")),
                l("Paid out", "الموزع"),
                decimal(amount(totals, "distributed"))
            ),
            amount(totals, "earned"),
        ),
    ];
    if !edit {
        result.push(row(
            l("Deposit gain", "ربح الودائع"),
            l("After fees", "بعد الرسوم"),
            amount(&cd["totals"], "gain"),
        ));
        result.push(row(
            l("Net earnings", "صافي الأرباح"),
            l(
                "Posted interest and deposit gain",
                "أرباح الادخار والودائع المسجّلة",
            ),
            amount(combined, "netEarnings"),
        ));
        result.push(row(
            l("Combined growth", "النمو الإجمالي"),
            &period,
            amount(combined, "growth"),
        ));
    }
    section(&mut sections, &period, result);
    if !edit {
        let mut accounts = vec![];
        for a in r["accounts"].as_array().into_iter().flatten() {
            let detail = format!(
                "{} · {} {} · {} {} · {} {}",
                yield_label(a),
                l("Average", "المتوسط"),
                decimal(amount(a, "average")),
                l("Interest", "الأرباح"),
                decimal(amount(a, "earned")),
                l("Growth", "النمو"),
                decimal(amount(a, "growth"))
            );
            accounts.push(row(text(a, "name"), &detail, amount(a, "balance")));
        }
        section(
            &mut sections,
            l("Savings accounts", "حسابات الادخار"),
            accounts,
        );
        let banks = cd["allocation"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| {
                row(
                    text(a, "name"),
                    if a["onBudget"] == true {
                        l("On budget", "ضمن الميزانية")
                    } else {
                        l("Off budget", "خارج الميزانية")
                    },
                    amount(a, "balance"),
                )
            })
            .collect();
        section(
            &mut sections,
            l("Deposit accounts", "حسابات الودائع"),
            banks,
        );
    }
    let mut goals = vec![];
    for g in r["goals"].as_array().into_iter().flatten() {
        let detail = match g["target"].as_i64() {
            Some(target) => format!(
                "{} · {}% · {} {} · {} {}",
                text(g, "account"),
                amount(g, "progress"),
                l("Target", "الهدف"),
                decimal(target),
                l("Remaining", "المتبقي"),
                decimal(amount(g, "remaining"))
            ),
            None => text(g, "account").into(),
        };
        let mut line = row(text(g, "category"), &detail, amount(g, "available"));
        if !g["progress"].is_null() {
            line["barPercent"] = g["progress"].clone();
        }
        let cat = text(g, "categoryId");
        if open {
            line["actions"] = json!([action("goal", id, cat)])
        }
        if edit {
            line["actions"]
                .as_array_mut()
                .unwrap()
                .push(action("unlinkGoal", id, cat))
        }
        goals.push(line)
    }
    if !goals.is_empty() {
        goals.push(row(
            l(
                "Available in linked categories",
                "المتاح في الفئات المرتبطة",
            ),
            l(
                "Already budgeted · Links do not move money",
                "ضمن الميزانية بالفعل · الربط لا ينقل المال",
            ),
            amount(totals, "linked"),
        ));
    }
    section(&mut sections, l("Savings goals", "أهداف الادخار"), goals);
    if edit {
        let mut rates = vec![];
        for t in plan.terms.iter().rev() {
            let mut line = row(&t.id, &terms(b, t), 0);
            line["hideAmount"] = json!(true);
            if open {
                line["actions"] = json!([action("configure", id, &t.id)])
            }
            line["actions"]
                .as_array_mut()
                .unwrap()
                .push(action("removeRate", id, &t.id));
            rates.push(line);
        }
        section(&mut sections, l("Rate history", "سجل المعدلات"), rates);
    }
    let mut history = vec![];
    if edit {
        for c in plan.credits.iter().rev() {
            let mut line = row(
                &c.date,
                &format!(
                    "{} {} → {}",
                    l("Through", "حتى"),
                    c.id,
                    name(b, &c.destination)
                ),
                c.amount,
            );
            line["actions"] = json!([action("unlinkCredit", id, &c.id)]);
            history.push(line);
        }
    } else {
        for c in r["credits"].as_array().into_iter().flatten() {
            history.push(row(
                text(c, "date"),
                &format!("{} → {}", text(c, "name"), name(b, text(c, "destination"))),
                amount(c, "amount"),
            ));
        }
    }
    section(
        &mut sections,
        l("Posted interest", "الأرباح المسجّلة"),
        history,
    );
    let mut future = vec![];
    if !edit || !plan.terms.is_empty() {
        let detail = if r["incomplete"] == true {
            l("Forecast incomplete", "التوقعات غير مكتملة")
        } else {
            l(
                "Estimates only · No automatic credits",
                "تقديرات فقط · لا تُسجل تلقائيًا",
            )
        };
        future.push(row(
            l("Next 12 months", "الأشهر الـ١٢ القادمة"),
            detail,
            amount(combined, "projectedInterest"),
        ));
    }
    for e in r["estimates"].as_array().into_iter().flatten() {
        future.push(row(
            text(e, "date"),
            &format!(
                "{} → {}",
                name(b, text(e, "accountId")),
                name(b, text(e, "destination"))
            ),
            amount(e, "amount"),
        ));
    }
    section(
        &mut sections,
        l("Estimated savings interest", "أرباح الادخار المتوقعة"),
        future,
    );
    let mut due = vec![];
    for e in cd["upcoming"].as_array().into_iter().flatten() {
        let status = if e["unknown"] == true {
            l("Review", "مراجعة")
        } else {
            l("Estimated cash", "النقد المتوقع")
        };
        let detail = format!(
            "{} · {} · {} {} · {} {}",
            text(e, "bank"),
            text(e, "reference"),
            l("Principal", "الأصل"),
            decimal(amount(e, "principal")),
            status,
            decimal(amount(e, "cash"))
        );
        due.push(row(text(e, "date"), &detail, amount(e, "profit")));
    }
    section(
        &mut sections,
        l(
            "Deposit maturities and expected profit",
            "استحقاقات الودائع والأرباح المتوقعة",
        ),
        due,
    );
    if !edit {
        let mut months = vec![];
        let peak = r["months"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| amount(m, "combined"))
            .max()
            .unwrap_or(0);
        for m in r["months"].as_array().into_iter().flatten() {
            let detail = format!(
                "{} {} · {} {} · {} {}",
                l("Savings", "ادخار"),
                decimal(amount(m, "liquid")),
                l("Term deposits", "الودائع لأجل"),
                decimal(amount(m, "locked")),
                l("Net earnings", "صافي الأرباح"),
                decimal(amount(m, "netEarnings"))
            );
            let balance = amount(m, "combined");
            let mut line = row(text(m, "month"), &detail, balance);
            if peak > 0 && balance >= 0 {
                line["barPercent"] = json!(balance * 100 / peak);
            }
            months.push(line);
        }
        section(
            &mut sections,
            l(
                "Monthly balances · Relative to the highest balance",
                "الأرصدة الشهرية · نسبة إلى أعلى رصيد",
            ),
            months,
        );
    }
    Ok(json!({"sections":sections,"title":l("Savings & Deposits","المدخرات والودائع")}))
}

pub fn form(b: &Budget, p: &Value) -> Result<Value, String> {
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
                l("Effective date", "تاريخ السريان"),
                date,
                "date",
            ));
            fields.push(field(
                "rate",
                l("Annual rate (%)", "المعدل السنوي (%)"),
                &t.map(|v| percent(v.rate_ppm)).unwrap_or_default(),
                "text",
            ));
            fields.push(choice(
                "method",
                l("Calculation", "طريقة الحساب"),
                t.map_or("daily365", |v| &v.method),
                choices,
            ));
            fields.push(choice(
                "frequency",
                l("Calendar frequency", "دورية الدفع بالتقويم"),
                &t.map_or(1, |v| v.frequency).to_string(),
                [1, 3, 6, 12]
                    .into_iter()
                    .map(|n| option(&n.to_string(), freq(n)))
                    .collect(),
            ));
            fields.push(choice(
                "payDay",
                l("Payment day", "يوم الدفع"),
                &t.map_or(0, |v| v.pay_day).to_string(),
                (0..=31)
                    .map(|n| option(&n.to_string(), &pay_day(n)))
                    .collect(),
            ));
            fields.push(choice(
                "destination",
                l("Pay interest to", "إيداع الأرباح في"),
                t.map_or(id, |v| &v.destination),
                destinations(),
            ));
            message=l("Use a new effective date for a rate change. The same date replaces its settings. A zero rate stops new accrual.","استخدم تاريخًا جديدًا لتغيير المعدل. التاريخ نفسه يستبدل الإعدادات. المعدل الصفري يوقف تراكم الأرباح الجديدة.");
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
                .map(|c| option(&c.id, &format!("{} · {}", c.group, c.name)))
                .collect();
            let current = text(
                opts.first().ok_or(l(
                    "No unlinked budget categories available.",
                    "لا توجد فئات متاحة للربط.",
                ))?,
                "id",
            )
            .to_string();
            fields.push(choice(
                "categoryId",
                l("Budget category", "فئة الميزانية"),
                &current,
                opts,
            ));
            let target = plan
                .goals
                .iter()
                .find(|g| g.id == key)
                .and_then(|g| g.target)
                .map(decimal)
                .unwrap_or_default();
            fields.push(field(
                "target",
                l("Savings target (optional)", "هدف الادخار (اختياري)"),
                &target,
                "money",
            ));
            message=l("Tracks the category’s available balance. Leave the target blank to use its monthly target.","يتتبع رصيد الفئة المتاح. اترك الهدف فارغًا لاستخدام هدفها الشهري.");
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
            let mut opts = vec![option("", l("New credit", "دفعة جديدة"))];
            for x in txs {
                let value = decimal(x.amount);
                let mut opt = option(
                    &x.id,
                    &format!(
                        "{} · {} · {} · {value}",
                        x.date,
                        name(b, &x.account_id),
                        x.payee
                    ),
                );
                opt["defaults"] = json!({"destination":x.account_id,"amount":value,"date":x.date,"through":x.date});
                opts.push(opt);
            }
            fields.push(choice(
                "transactionId",
                l("Match existing credit", "مطابقة دفعة مسجّلة"),
                "",
                opts,
            ));
            fields.push(field("date", l("Posted date", "تاريخ الإيداع"), &on, "date"));
            fields.push(field(
                "through",
                l("Interest through", "الأرباح حتى"),
                &on,
                "date",
            ));
            fields.push(choice(
                "destination",
                l("Received in", "حساب الاستلام"),
                plan.terms_on(&on).map_or(id, |v| &v.destination),
                destinations(),
            ));
            fields.push(field(
                "amount",
                l("Actual interest", "الأرباح الفعلية"),
                "",
                "money",
            ));
            message = l(
                "Use the bank’s posted amount. Match an existing transaction to keep it unchanged.",
                "أدخل المبلغ الذي أودعه البنك. طابق معاملة موجودة للاحتفاظ بها دون تغيير.",
            );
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
                "unlinkCredit"=>l("The transaction stays in the register and will no longer count as savings interest.","تبقى المعاملة في السجل ولن تُحسب ضمن أرباح الادخار."),
                "unlinkGoal"=>l("The category and its funds stay in the budget.","ستبقى الفئة وأموالها في الميزانية."),
                _=>l("This changes estimates only. Posted transactions stay in the register.","سيؤثر ذلك على التقديرات فقط. تبقى المعاملات في السجل.")
            };
        }
        _ => return Err(STALE.into()),
    }
    if key.is_empty() {
        params.as_object_mut().unwrap().remove("id");
    }
    Ok(
        json!({"title":title,"message":message,"params":params,"fields":fields,
        "save":if mode.starts_with("unlink")||mode=="removeRate"{label(mode)}else{l("Save","حفظ")},"cancel":l("Cancel","إلغاء")}),
    )
}
