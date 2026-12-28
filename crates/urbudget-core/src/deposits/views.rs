//! What a certificate form asks for, with its defaults and choices, and the bank entries that
//! look like a certificate's. The apps draw them with their own fields, dates and amounts: `role`
//! says what a choice lists, `more` marks a field few need, and a bank entry comes with its parts.
use super::*;
fn label(mode: &str) -> &'static str {
    match mode {
        "includeBudget" => tr("Include in budget"),
        "excludeBudget" => tr("Exclude from budget"),
        "link" => tr("Link category"),
        "unlink" => tr("Unlink category"),
        "batch" => tr("One payment for several"),
        "open" => tr("Open certificate"),
        "existing" => tr("Add one already in this balance"),
        "edit" => tr("Edit terms"),
        "payout" => tr("Record profit"),
        "partial" => tr("Partial withdrawal"),
        "redeem" => tr("Cash out"),
        "renewPrincipal" => tr("Renew principal"),
        "renewAll" => tr("Renew all"),
        _ => tr("Certificate"),
    }
}
pub(crate) fn amount(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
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
/// A field the apps keep under More options until it has something in it.
pub(crate) fn more(mut f: Value) -> Value {
    f["more"] = json!(true);
    f
}
/// What a choice lists: an `account`, a `category` or a bank `entry`.
pub(crate) fn role(kind: &str, mut f: Value) -> Value {
    f["role"] = json!(kind);
    f
}
/// A category as a choice. `name` reads on its own; `label` goes under its `group`.
pub(crate) fn category_option(c: &Category) -> Value {
    json!({"id":c.id,"name":format!("{} · {}", c.group, c.name),"label":c.name,"group":c.group})
}
/// The category among these choices with the most available this month, the first of equals:
/// money that's saved or locked away most likely belongs to it.
pub(crate) fn fullest(b: &Budget, on: &str, options: &[Value]) -> Result<Option<String>, String> {
    if options.len() < 2 {
        return Ok(options.first().map(|o| text(o, "id").to_owned()));
    }
    let context = crate::calendar::CalculationContext::new(&on[..7], on)?;
    let month = crate::engine::calculate_in(b, &on[..7], &context)?;
    let available = |o: &Value| {
        let status = month.categories.iter().find(|c| c.id == text(o, "id"));
        status.map_or(0, |c| c.available)
    };
    let most = options.iter().rev().max_by_key(|o| available(o));
    Ok(most.map(|o| text(o, "id").to_owned()))
}
/// A register entry as a choice, in one line and in parts.
pub(crate) fn entry_option(b: &Budget, x: &Transaction) -> Value {
    let account = b
        .accounts
        .iter()
        .find(|a| a.id == x.account_id)
        .map_or("", |a| a.name.as_str());
    let mut o = option(
        &x.id,
        &format!("{} · {account} · {} · {}", x.date, x.payee, decimal(x.amount)),
    );
    o["entry"] = json!({"date":x.date,"account":account,"payee":x.payee,"amount":x.amount});
    o
}
/// Notes on a form whether the fields few need already say something of their own, so it opens with
/// them in sight: a choice other than the first, a day other than the form's own, anything typed.
pub(crate) fn expand(mut form: Value) -> Value {
    let fields = form["fields"].as_array();
    let day = fields
        .and_then(|f| f.iter().find(|f| f["name"] == "date"))
        .map(|f| &f["value"]);
    let expanded = fields.is_some_and(|fields| {
        fields.iter().filter(|f| f["more"] == true).any(|f| {
            let value = &f["value"];
            match f["kind"].as_str() {
                Some("choice") => value != &f["options"][0]["id"],
                Some("date") => day.is_none_or(|day| value != day),
                _ => value != "",
            }
        })
    });
    form["expanded"] = json!(expanded);
    form
}
/// What a certificate is called where nothing around it says what it is: its reference, and that
/// it's a certificate when the reference is only a number.
pub(super) fn name(t: &Term) -> String {
    let reference = &t.reference;
    if reference.chars().any(char::is_alphabetic) {
        reference.clone()
    } else {
        t!("Certificate {reference}", reference)
    }
}
/// What a step comes to, as its figures are typed: `base` with the `add` fields and without the
/// `less` ones. The apps keep the sum; saving does its own (`settle`).
fn total(t: &Term, mode: &str) -> Value {
    let (label, base) = match mode {
        "renewAll" => (tr("New certificate"), t.remaining()),
        "redeem" => (tr("Total paid out"), t.remaining()),
        "partial" | "payout" | "renewPrincipal" => (tr("Total paid out"), 0),
        _ => return Value::Null,
    };
    json!({"label":label,"base":base,"add":["principal","profit"],"less":["fee"]})
}
fn display(n: Option<i64>) -> String {
    n.map(decimal).unwrap_or_default()
}
/// The rate as the form holds it: two decimals, or up to four where the bank quotes them.
fn rate_text(t: &Term) -> Option<String> {
    let ppm = t.rate_ppm()?;
    Some(if ppm % 100 == 0 { decimal(ppm / 100) } else { crate::savings::percent(ppm) })
}
pub fn form(b: &Budget, p: &Value) -> Result<Value, String> {
    build(b, p).map(expand)
}
fn build(b: &Budget, p: &Value) -> Result<Value, String> {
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
        return budgeting::link_form(b, term.ok_or_else(budgeting::stale)?, p);
    }
    if !opening && mode != "batch" && term.is_none() {
        return Err(t!("This certificate is no longer active."));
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
    let mut categories = vec![option("", tr("Unassigned"))];
    categories.extend(
        b.categories
            .iter()
            .filter(|c| c.payment_account().is_none())
            .map(|c| {
                let mut o = category_option(c);
                o["name"] = json!(c.name);
                o
            }),
    );
    let mut fields = vec![];
    let mut params =
        json!({"mode":mode,"accountId":account,"budgetStatus":if on_budget{"on"}else{"off"}});
    if let Some(t) = term {
        params["id"] = json!(t.id);
        params["revision"] = json!(revision(t))
    }
    // Ended before its day, a certificate rarely pays what it would have by then: the bank says.
    let early = term.filter(|t| (renewing || mode == "redeem") && on < t.maturity);
    // What the bank did on a day that has come is recorded on that day unless they say otherwise.
    let mut date = term
        .filter(|_| renewing || matches!(mode, "redeem" | "payout"))
        .and_then(|t| if mode == "payout" { t.projections().first().map(|r| r.0.clone()) } else { Some(t.maturity.clone()) })
        .filter(|day| *day <= on)
        .unwrap_or_else(|| on.clone());
    let mut principal = String::new();
    let mut reference_hint = String::new();
    let mut profit = display(term.and_then(|t| {
        if mode == "payout" {
            t.projections().first().map(|r| r.1)
        } else if mode == "partial" || early.is_some() {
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
    let mut income_options = vec![option("", tr("Create transaction"))];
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
                let mut o = entry_option(b, x);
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
        let mut options = vec![option("", tr("Create transaction"))];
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
                .ok_or_else(link_error)?;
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
            let mut o = entry_option(b, x);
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
            fields.push(role("entry", choice(
                "transactionId",
                tr("Match bank entry"),
                chosen,
                options,
            )))
        }
    }
    if !editing {
        fields.push(field("date", tr("Date"), &date, "date"))
    }
    if mode == "batch" {
        fields.push(role("account", choice(
            "destination",
            tr("Pay into"),
            destination,
            accounts.clone(),
        )));
        fields.push(field(
            "total",
            tr("Full bank credit"),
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
                tr("Actual profit (leave blank to skip)")
            );
            let mut f = field(&format!("profit_{}", t.id), &prompt, "", "money");
            f["term"] = json!({"reference":t.reference,"name":name(t),"principal":t.remaining()});
            fields.push(f);
        }
        return Ok(
            json!({"title":label(mode),"params":params,"fields":fields,"save":tr("Save"),"cancel":tr("Cancel")}),
        );
    }
    if opening || mode == "partial" {
        fields.push(field(
            "principal",
            if opening { tr("Amount deposited") } else { tr("Amount withdrawn") },
            &principal,
            "money",
        ))
    }
    if mode == "open" {
        fields.push(role("account", choice(
            "source",
            tr("Fund from"),
            source,
            accounts.clone(),
        )))
    }
    if !opening && !editing {
        fields.push(field(
            "profit",
            tr("Actual profit"),
            &profit,
            "money",
        ));
        fields.push(more(field(
            "fee",
            tr("Fee (optional)"),
            "",
            "money",
        )));
        if mode != "renewAll" || on_budget {
            fields.push(more(role("category", choice(
                "feeCategoryId",
                tr("Fee category"),
                "",
                categories.clone(),
            ))))
        }
    }
    if !on_budget && matches!(mode, "open" | "redeem" | "partial") {
        let default = term
            .and_then(|t| t.category_id.as_deref())
            .filter(|id| categories.iter().any(|c| c["id"] == *id))
            .unwrap_or("");
        fields.push(role("category", choice(
            "categoryId",
            tr("Principal category"),
            default,
            categories,
        )))
    }
    let pays = role("account", choice(
        "destination",
        tr("Pay into"),
        destination,
        accounts.clone(),
    ));
    // Where nothing is paid until it matures, the account goes with what happens then.
    let later = opening || editing || mode == "renewAll";
    if !later {
        fields.push(pays.clone())
    }
    if mode != "payout" {
        let mut choices = vec![option(
            "",
            tr("Same as receiving account"),
        )];
        choices.extend(accounts.clone());
        fields.push(more(role("account", choice(
            "profitDestination",
            tr("Pay profit into"),
            income_target,
            choices,
        ))));
        if matches!(mode, "redeem" | "partial") && income_options.len() > 1 {
            fields.push(more(role("entry", choice(
                "profitTransactionId",
                tr("Separate profit credit (optional)"),
                "",
                income_options,
            ))))
        }
    }
    if opening || renewing || editing {
        let reference = term
            .map(|t| t.reference.as_str())
            .unwrap_or(&reference_hint);
        fields.push(field(
            "reference",
            if renewing {
                tr("New reference")
            } else {
                tr("Certificate reference")
            },
            reference,
            "text",
        ));
        fields.push(field(
            "maturity",
            tr("Maturity date"),
            &term
                .and_then(|t| if editing { Some(t.maturity.clone()) } else { t.matures_from(&date) })
                .unwrap_or_default(),
            "date",
        ));
        fields.push(field(
            "rate",
            tr("Annual rate (%)"),
            &term.filter(|_| editing).and_then(rate_text).unwrap_or_default(),
            "percent",
        ));
        fields.push(more(field(
            "quoted",
            tr("Total expected profit (overrides rate)"),
            &display(term.filter(|_| editing).and_then(|t| t.quoted)),
            "money",
        )));
        fields.push(choice(
            "interval",
            tr("Profit payments"),
            &term.map_or(0, |t| t.interval).to_string(),
            vec![
                option("0", tr("At maturity")),
                option("1", tr("Monthly")),
                option("3", tr("Quarterly")),
                option("6", tr("Every six months")),
                option("12", tr("Yearly")),
            ],
        ));
        fields.push(choice(
            "plan",
            tr("When it matures"),
            term.map(|t| t.plan.as_str()).unwrap_or("review"),
            vec![
                option("review", tr("Decide then")),
                option("redeem", tr("Cash out")),
                option("renewPrincipal", tr("Renew, and pay the profit out")),
                option("renewAll", tr("Renew with the profit")),
            ],
        ));
    }
    if later {
        fields.push(pays)
    }
    let mut form = json!({"title":label(mode),"params":params,"fields":fields,"save":tr("Save"),"cancel":tr("Cancel")});
    if let Some(t) = term {
        form["term"] = json!({"reference":t.reference,"name":name(t),"principal":t.remaining()});
        form["total"] = total(t, mode);
    }
    if early.is_some() {
        form["message"] = json!(tr("This certificate hasn't matured yet. Enter the profit the bank actually paid: ending it early often costs part of it."));
    }
    Ok(form)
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
        tr("Existing transfers keep their investment treatment.")
    } else if invested(after) {
        tr("Earlier transfers will be reported as investments and excluded from spending and income.")
    } else {
        tr("Earlier transfers will count toward spending or income according to their categories.")
    };
    Some(format!(
        "{warning} {} · {count} · {} {} {} · {} {} {}",
        tr("Transfers"),
        tr("Out"),
        decimal(outgoing),
        before.currency,
        tr("In"),
        decimal(incoming),
        before.currency
    ))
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

/// Bank entries that look like a certificate's: a transfer out to the account can open one, and
/// money in names one, or is exactly what one was to pay on its day.
pub(super) fn review_matches(b: &Budget, account: &str, on: &str) -> Result<Vec<Value>, String> {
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
        let mut actions = vec![];
        if x.amount < 0 && transfer {
            actions.push(json!({"mode":"open"}));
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
                actions.push(json!({"mode":mode,"id":t.id,"reference":t.reference}))
            }
        }
        if actions.is_empty() {
            continue;
        }
        review.push(json!({"transactionId":x.id,"accountId":x.account_id,"payee":x.payee,"date":x.date,"amount":x.amount,"actions":actions}));
        if review.len() == 50 {
            break;
        }
    }
    Ok(review)
}
