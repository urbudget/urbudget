//! The engine's methods on a budget, for every caller. The stateless JSON bridge and the store's
//! `edit_budget` both run these, so one command can't behave differently on the two paths.
use crate::domain::{self, Budget, Summary};
use crate::patch::Patch;
use crate::{accounts, bank_csv, bank_import, bank_statement, engine, ledger, loans, reimburse, reports, schedules, sms_import, t, workflows, ynab};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};

/// A changing method's result.
pub struct Outcome {
    pub budget: Budget,
    /// `applySchedules` and `scheduleFuture`: how many transactions moved.
    pub count: Option<usize>,
    /// `workflow`: the month its calculations were referred to.
    pub reference: Option<String>,
}

/// A step of an edit: a plain patch, or a command. Never both: a step's fields decide which it is,
/// and an unknown field would otherwise drop the other half without a word.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
pub enum Step {
    Patch {
        patch: Patch,
    },
    Command {
        method: String,
        #[serde(default = "empty_object")]
        params: Value,
    },
}

fn empty_object() -> Value {
    json!({})
}
pub fn encode(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}
pub fn required<T: DeserializeOwned>(params: &Value, key: &str) -> Result<T, String> {
    let value = params
        .get(key)
        .ok_or_else(|| format!("Missing parameter: {key}"))?;
    serde_json::from_value(value.clone()).map_err(|error| format!("Invalid {key}: {error}"))
}
pub fn optional<T: DeserializeOwned>(params: &Value, key: &str) -> Result<Option<T>, String> {
    params
        .get(key)
        .filter(|value| !value.is_null())
        .map(|value| {
            serde_json::from_value(value.clone()).map_err(|error| format!("Invalid {key}: {error}"))
        })
        .transpose()
}

#[cfg(test)]
pub(crate) fn apply_workflow(budget: Budget, params: &Value, current_month: &str) -> Result<(Budget, String), String> {
    record_workflow(budget, params, current_month, &mut CommandWrites::default())
}

fn record_workflow(
    mut budget: Budget,
    params: &Value,
    current_month: &str,
    writes: &mut CommandWrites,
) -> Result<(Budget, String), String> {
    let action: Value = required(params, "action")?;
    let reference =
        optional::<String>(params, "asOfMonth")?.unwrap_or_else(|| current_month.to_owned());
    if !domain::valid_month(&reference) {
        return Err(t!("Invalid calculation reference month."));
    }
    // Never let a saved/imported reference or an old preview bypass the calendar
    // guard. Android supplies the instant at which it prepared this request.
    if reference != current_month
        || action
            .get("expectedAsOfMonth")
            .is_some_and(|expected| expected.as_str() != Some(current_month))
    {
        return Err(t!(
            "The calendar month changed. Refresh the Quick assign preview before applying it."
        ));
    }
    let previous = budget
        .extra
        .insert("calculationAsOfMonth".into(), json!(reference));
    let mut changed = workflows::record(budget, &action, writes)?;
    match previous {
        Some(value) => {
            changed.extra.insert("calculationAsOfMonth".into(), value);
        }
        None => {
            changed.extra.remove("calculationAsOfMonth");
        }
    }
    Ok((changed, reference))
}

/// All hosts enter the same registry. The workflow also owns explicit status
/// decisions. Adoption and history restore already saved facts through the store.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writer { Workflow, Transaction, Account, Posting, Schedule, Import, Reconciliation, Loan }

const WRITERS: &[(&str, Writer)] = &[
    ("workflow", Writer::Workflow),
    ("saveTransaction", Writer::Transaction),
    ("termDeposit", Writer::Posting),
    ("savings", Writer::Posting),
    ("holdingsRecord", Writer::Posting),
    ("reimburse", Writer::Posting),
    ("unreimburse", Writer::Posting),
    ("cardPayment", Writer::Posting),
    ("accountCreate", Writer::Account),
    ("accountUpdate", Writer::Account),
    ("bankApply", Writer::Import),
    ("investmentImport", Writer::Import),
    ("smsBatchApply", Writer::Import),
    ("reconcile", Writer::Reconciliation),
    ("applySchedules", Writer::Schedule),
    ("applyLoanPayments", Writer::Loan),
];

fn writer(method: &str) -> Option<Writer> {
    WRITERS.iter().find(|(name, _)| *name == method).map(|(_, owner)| *owner)
        .or_else(|| crate::loan_writes::METHODS.contains(&method).then_some(Writer::Loan))
}

pub fn changes_budget(method: &str) -> bool {
    writer(method).is_some()
}

/// An editor sends touched values and explicit removals. Read the other
/// properties from the token-guarded store, including unknown extensions.
/// A missing edit target is never interpreted as a request to create it.
fn transaction_input(b: &Budget, p: &Value, writes: &mut CommandWrites) -> Result<domain::Transaction, String> {
    let Some(remove) = optional::<Vec<String>>(p, "removeFields")? else {
        return required(p, "transaction");
    };
    let fields = required::<serde_json::Map<String, Value>>(p, "transaction")?;
    let id = fields
        .get("id")
        .and_then(Value::as_str)
        .ok_or("Missing transaction ID")?;
    let saved =
        b.transactions.iter().find(|t| t.id == id).ok_or_else(|| {
            t!("CONFLICT: The budget changed. Reload it before saving your edit.")
        })?;
    let mut value = encode(saved)?;
    let row = value.as_object_mut().ok_or("Expected a transaction")?;
    // Bind explicit field decisions at the editor boundary. The executor
    // supplies companion facts and structural changes for the posting.
    let mut properties = Vec::new();
    for (name, value) in &fields {
        match name.as_str() {
            "memo" => properties.push(TransactionProperty::Memo(required(&p["transaction"], name)?)),
            "payee" => properties.push(TransactionProperty::Payee(required(&p["transaction"], name)?)),
            "status" => properties.push(TransactionProperty::Status(required(&p["transaction"], name)?)),
            "date" => properties.push(TransactionProperty::Date(required(&p["transaction"], name)?)),
            // Structured fields have their own identities and guards.
            _ => if let Value::Bool(flag) = value {
                properties.push(TransactionProperty::Flag(name.clone(), *flag));
            },
        }
    }
    for key in remove {
        if key == "id" || fields.contains_key(&key) {
            return Err("Invalid transaction property removal".into());
        }
        if row.get(&key).is_some_and(Value::is_boolean) {
            properties.push(TransactionProperty::RemoveFlag(key.clone()));
        }
        row.remove(&key);
    }
    *writes = CommandWrites::EditTransaction { id: saved.id.clone(), properties };
    row.extend(fields);
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// Runs a changing method. What it returns has been validated, whatever the method checked itself.
pub fn apply(budget: Budget, method: &str, p: &Value) -> Result<Outcome, String> {
    record(budget, method, p, &mut CommandWrites::default())
}

fn record(mut budget: Budget, method: &str, p: &Value, writes: &mut CommandWrites) -> Result<Outcome, String> {
    let owner = writer(method).ok_or_else(|| format!("Unknown engine method: {method}"))?;
    *writes = match owner {
        Writer::Schedule | Writer::Import => CommandWrites::Advance,
        Writer::Loan if method == "loanPostResidual" => CommandWrites::Advance,
        Writer::Transaction => CommandWrites::Posting,
        Writer::Workflow => CommandWrites::Unclassified,
        Writer::Account => CommandWrites::Account,
        Writer::Posting => CommandWrites::LinkedPosting,
        Writer::Reconciliation => CommandWrites::Reconciliation,
        Writer::Loan => CommandWrites::Loan,
    };
    #[cfg(test)]
    let original = budget.clone();
    let mut count = None;
    let mut reference = None;
    // Subcategory choices are checked against the ones before (`workflows::apply` does its own).
    let touched = crate::subcategories::Touched::all();
    let before = (method != "workflow").then(|| crate::subcategories::Before::capture(&budget, &touched));
    // Loan records are checked against the ones before, whichever method wrote them (A3-3). The
    // typed loan writes and a transaction save check their own.
    let loans = (method != "saveTransaction" && !crate::loan_writes::METHODS.contains(&method))
        .then(|| crate::loan_records::Baseline::of(&budget));
    match method {
        "workflow" => {
            let (changed, month) = record_workflow(budget, p, &engine::current_month(), writes)?;
            budget = changed;
            reference = Some(month);
        }
        "saveTransaction" => {
            // Whether a future payment becomes a schedule is decided before any loan charge.
            let through = optional::<String>(p, "through")?;
            let transaction = transaction_input(&budget,p,writes)?;
            budget = workflows::upsert_transaction_through(budget, transaction, through.as_deref())?;
            if let Some(through) = through {
                schedules::schedule_future(&mut budget, &through)?;
            }
        }
        "reconcile" => {
            budget = domain::reconcile(
                budget,
                &required::<String>(p, "accountId")?,
                required(p, "balance")?,
                &required::<String>(p, "date")?,
                &required::<String>(p, "adjustmentId")?,
            )?;
        }
        // Every schedule due up to `through`; with `only`, that schedule's due occurrences alone;
        // with `selected`, that schedule's next occurrence, dated `through` (`schedules::apply`).
        "applySchedules" => {
            count = Some(schedules::apply(
                &mut budget,
                &required::<String>(p, "through")?,
                optional::<String>(p, "selected")?.as_deref(),
                optional::<String>(p, "only")?.as_deref(),
                optional(p, "skip")?.unwrap_or(false),
            )?);
        }
        "applyLoanPayments" => {
            loans::apply_new_payments_through(
                &mut budget,
                &required::<std::collections::HashSet<String>>(p, "ids")?,
                &optional::<String>(p, "through")?.unwrap_or_else(crate::calendar::local_today),
            )?;
        }
        // With `remember`, the account keeps how this file read for its next one; with `through`, a
        // bank connection's account is synced through that day (`bank_import::synced_through`).
        "bankApply" => {
            let account = required::<String>(p, "accountId")?;
            budget = bank_import::apply(budget, &account, required(p, "choices")?)?;
            if let Some(settings) = optional(p, "remember")? {
                bank_csv::remember(&mut budget, &account, settings)?;
            }
            if let Some(through) = optional::<String>(p, "through")? {
                budget = bank_import::synced_through(budget, &account, &through)?;
            }
        }
        // A broker account's reviewed deposits and withdrawals (`investments::import`).
        "investmentImport" => {
            budget = crate::investments::import(budget, &required::<String>(p, "accountId")?, required(p, "choices")?)?;
        }
        // What an investment account holds on a day, from a file, a bank connection or a value
        // typed in (`investments::record`).
        "holdingsRecord" => {
            budget = crate::investments::record(budget, &required::<String>(p, "accountId")?, required(p, "snapshot")?)?;
        }
        "smsBatchApply" => {
            budget = sms_import::apply_batch(budget, &required::<Vec<_>>(p, "messages")?, &required(p, "analysis")?, required(p, "decisions")?)?;
        }
        // Money back for an expense, as a new deposit or out of one recorded already
        // (`reimburse::Request`), and taking a deposit's lines off an expense again.
        "reimburse" => {
            let request = serde_json::from_value(p.clone()).map_err(|error| format!("Invalid reimbursement: {error}"))?;
            budget = reimburse::reimburse(budget, request)?;
        }
        "unreimburse" => {
            budget = reimburse::reverse(budget, &required::<String>(p, "transactionId")?, &required::<String>(p, "expenseId")?,
                optional::<bool>(p, "deleteTransaction")?)?;
        }
        // A card paid from a budget cash account, as one transfer (`accounts::card_payment`).
        "cardPayment" => {
            let payment = serde_json::from_value(p.clone()).map_err(|error| format!("Invalid card payment: {error}"))?;
            budget = accounts::card_payment(budget, payment)?;
        }
        // An account with its payment category, and an edit to one with it (`accounts::create`, `update`).
        "savings" => crate::savings::apply(&mut budget, p)?,
        "termDeposit" => crate::deposits::apply(&mut budget, p)?,
        "accountCreate" => {
            budget = accounts::create(budget, serde_json::from_value(p.clone()).map_err(|error| format!("Invalid account: {error}"))?)?;
        }
        "accountUpdate" => {
            budget = accounts::update(budget, serde_json::from_value(p.clone()).map_err(|error| format!("Invalid account edit: {error}"))?)?;
        }
        // Typed loan writes (`loan_writes`): each changes a copy and ends in
        // `loan_records::validate_write`; the wire shapes are in reports/05-wave2.md.
        m if crate::loan_writes::METHODS.contains(&m) => budget = crate::loan_writes::apply(budget, m, p)?,
        _ => return Err(format!("Unknown engine method: {method}")),
    }
    if let Some(before) = before {
        crate::subcategories::settle(&before, &mut budget, &touched)?;
    }
    crate::financial::local(&mut budget, loans.as_ref())?;
    // A stateless command returning a new kind of evidence reports the
    // same floor as a committed edit. No adoption for a no-op.
    if (matches!(owner, Writer::Import | Writer::Reconciliation)
        || method == "workflow" && p["action"]["operation"] == "status")
        && budget.schema_version < 4
        && budget.transactions.iter().any(|t| t.extra.contains_key(crate::posting_facts::KEY)) {
        budget.schema_version = 4;
    }
    if matches!(method, "termDeposit" | "savings") || matches!(method,"accountCreate"|"accountUpdate") && p["accountType"]=="termDeposit" {
        budget.schema_version=budget.schema_version.max(5);
    }
    if matches!(owner, Writer::Workflow | Writer::Account) {
        writes.capture_controls(&budget,method,p)?;
    }
    #[cfg(test)]
    tests::round_trip(method, original, &budget);
    Ok(Outcome { budget, count, reference })
}

/// Answers a method that leaves the budget as it is.
pub fn read(budget: &Budget, method: &str, p: &Value) -> Result<Value, String> {
    match method {
        "validate" => Ok(Value::Null),
        "categoryReview" => Ok(crate::filing::pending(budget)),
        "calculate" => {
            let month: String = required(p, "month")?;
            // With a day (`asOfDate` or `context`), day rules apply too (funding.rs).
            if p.get("asOfDate").is_some_and(|v| !v.is_null()) || p.get("context").is_some_and(|v| !v.is_null()) {
                let context = crate::calendar::CalculationContext::from_params(p, None)?;
                return encode(engine::calculate_in(budget, &month, &context)?);
            }
            match optional::<String>(p, "asOfMonth")? {
                Some(as_of) => encode(engine::calculate_at(budget, &month, &as_of)?),
                None => encode(engine::calculate(budget, &month)?),
            }
        }
        "ledger" => encode(ledger::transactions(budget)),
        "reportDetails" => encode(reports::details_of(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?,
            &required::<String>(p, "dimension")?,
            &required::<String>(p, "key")?,
            crate::spending::LineSelector::read(p, &required::<String>(p, "key")?)?.as_ref(),
        )?),
        // `reportDetails` with its total, transaction count and average (reports.rs `drill`).
        "reportDrill" => encode(reports::drill(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?,
            &required::<String>(p, "dimension")?,
            &required::<String>(p, "key")?,
            crate::spending::LineSelector::read(p, &required::<String>(p, "key")?)?.as_ref(),
        )?),
        // A parent's spending by subcategory and its CSV (spending/breakdown.rs).
        "subcategoryBreakdown" => encode(crate::spending::breakdown(budget, &crate::spending::Request::read(p)?)?),
        // Every category's spending by subcategory in a budget month, beside its Activity.
        "subcategoryActivity" => encode(crate::spending::activity(budget, &required::<String>(p, "month")?)?),
        "subcategoryCsv" => encode(crate::spending::csv(budget, &crate::spending::Request::read(p)?)?),
        // A category's moves in a month and the "Earlier changes" line (search/moves.rs).
        "categoryMoves" => encode(crate::search::moves::category_moves_read(budget, &required::<String>(p, "categoryId")?, &required::<String>(p, "month")?)?),
        // The lines behind a category's Activity in a month (category_activity.rs).
        "categoryActivity" => encode(crate::category_activity::read(budget, &required::<String>(p, "categoryId")?, &required::<String>(p, "month")?)?),
        "reportCsv" => encode(reports::csv(budget, &reports::calculate(budget, &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?)?)?),
        // With `today`, the calendar ends on it and its month, still going, isn't compared (reports/figures.rs).
        "reports" => encode(reports::calculate_on(
            budget,
            &serde_json::from_value(p.clone())
                .map_err(|error| format!("Invalid report filter: {error}"))?,
            optional::<String>(p, "today")?.as_deref(),
        )?),
        // What is owned and owed at the range's start and end, by what the money is in, from the
        // reports' filter (reports/balance_sheet.rs).
        "balanceSheet" => encode(reports::balance_sheet::read(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?,
            optional::<String>(p, "today")?.as_deref(),
        )?),
        // With `from`, also each day's money in and out from it through today (forecast_past.rs);
        // `through` may then be before today, with no events.
        "forecast" => {
            let (today, through) = (required::<String>(p, "today")?, required::<String>(p, "through")?);
            let accounts = optional::<Vec<String>>(p, "accountIds")?.unwrap_or_default();
            let Some(from) = optional::<String>(p, "from")? else {
                return encode(reports::forecast_for_accounts(budget, &today, &through, &accounts)?);
            };
            let past = crate::forecast_past::past_days(budget, &from, &today, &through, &accounts)?;
            let mut forecast = encode(reports::forecast_for_accounts(budget, &today, through.as_str().max(today.as_str()), &accounts)?)?;
            forecast["pastDays"] = encode(past)?;
            Ok(forecast)
        }
        // Selected Underfunded with or without the limit to free money, in figures (quick_assign.rs).
        "underfundedPreview" => encode(crate::quick_assign::underfunded_preview(
            budget,
            &required::<String>(p, "month")?,
            &required::<Vec<String>>(p, "categories")?,
            required(p, "limitToAvailable")?,
            optional::<String>(p, "asOfMonth")?.as_deref(),
        )?),
        // One Quick assign option in figures, as `autoAssign` with the same parameters would do it,
        // and every option's effect at once (quick_assign.rs).
        "autoAssignPreview" => encode(crate::quick_assign::auto_assign_preview(budget, p)?),
        "autoAssignOptions" => encode(crate::quick_assign::auto_assign_options(budget, p)?),
        // How the Forecast counts a category's target, for the target editors (forecast_treatment.rs):
        // the saved target, a `draft` of it, or the one a target editor's `form` saves
        // (target_changes/form.rs; a form it can't save yet previews the saved target).
        "forecastTreatment" => {
            let category = required::<String>(p, "categoryId")?;
            let draft = match p.get("form").filter(|form| !form.is_null()) {
                Some(form) => crate::target_changes::form::draft(budget, &category, form)?,
                None => optional::<crate::forecast_treatment::Draft>(p, "draft")?,
            };
            encode(crate::forecast_treatment::read(budget, &category, &required::<String>(p, "today")?, draft.as_ref())?)
        }
        "targetFields" => crate::target_changes::form::opening_read(budget, p),
        "targetGoal" => crate::target_changes::form::goal_read(budget, p),
        // Each outflow's funding through `through`: funded, short or unknown, with its evidence (funding.rs).
        "fundingReservations" => encode(crate::funding::reservations(
            budget,
            &crate::calendar::CalculationContext::from_params(p, None)?,
            &required::<String>(p, "through")?,
        )?),
        "schedules" => encode(schedules::read(budget)?),
        // What the schedules bring in and take out over the next `days` (30) from `today`, in all
        // and by account (schedules.rs).
        "schedulesSummary" => encode(schedules::summary(budget, &required::<String>(p, "today")?, optional::<u32>(p, "days")?)?),
        // Which category each editor fills in for a payee (B01, B04).
        "payeeChoices" => encode(crate::payee_choice::projection(budget)),
        // What a payee rule edit and running the rules again would change (payee_rules.rs).
        "payeeRulePreview" => crate::payee_rules::preview(budget, p),
        // Every payee with its use, and one payee's detail (payee_list.rs).
        "payees" => {
            let payee = optional::<String>(p, "payee")?;
            let recent = optional::<usize>(p, "recent")?.unwrap_or(crate::payee_list::RECENT);
            match payee.as_deref() {
                // One payee's detail alone, for a page that has the list.
                Some(name) if optional::<bool>(p, "list")? == Some(false) => encode(crate::payee_list::Payees {
                    payees: vec![],
                    detail: Some(crate::payee_list::detail(budget, name, recent)),
                }),
                payee => encode(crate::payee_list::read(budget, payee, recent)),
            }
        }
        // The rule text a payee's bank text could be remembered by (payee_rules/suggestion.rs).
        "payeeRuleSuggestion" => encode(crate::payee_rules::suggestion(
            budget,
            &required::<String>(p, "payee")?,
            optional::<String>(p, "text")?.as_deref(),
            optional::<usize>(p, "limit")?.unwrap_or(crate::payee_rules::SEEN),
        )),
        // What deleting a category into a replacement would do (category_replace.rs).
        "categoryReplacementPreview" => crate::category_replace::preview(budget, p),
        // What the phones' home-screen widgets show on `today` (widgets.rs).
        "widgetSnapshot" => encode(crate::widgets::snapshot_request(budget, p)?),
        // Whether The usual's subcategory still holds when its widget button is tapped (widgets.rs).
        "widgetUsualChild" => crate::widgets::usual_child_request(budget, p),
        // The bill reminders a phone plans (widgets.rs), and the payments that repeat in the register
        // without a schedule (repeating.rs).
        "billReminders" => crate::widgets::reminders_request(budget, p),
        "repeatingPayments" => crate::repeating::request(budget, p),
        // What needs a category through the local day, and what needs attention (attention.rs).
        "needsCategory" => encode(crate::attention::needs_category_request(budget, p)?),
        "attention" => encode(crate::attention::attention_request(budget, p)?),
        // The tip a new budget is at today, for the card on Budget (guide.rs).
        "guideTip" => encode(crate::guide::tip(
            budget,
            &required::<String>(p, "month")?,
            &required::<String>(p, "today")?,
            &optional::<Vec<String>>(p, "seen")?.unwrap_or_default(),
        )?),
        // The setup walkthrough on a budget that exists: the steps left, what its steps show, what
        // giving the money jobs would do, and a step's answers as edits (setup/open.rs).
        "setupStatus" => encode(crate::setup::open::status(budget, serde_json::from_value(p.clone()).map_err(|error| format!("Invalid setup request: {error}"))?)),
        "setupPage" => encode(crate::setup::open::page(budget)?),
        "setupPlan" => encode(crate::setup::open::plan(budget, &required::<String>(p, "month")?)?),
        "setupEdits" => encode(crate::setup::open::edits(budget, &required(p, "answers")?)?),
        // How a number on Budget adds up: Unassigned, or a category's Available (guide/explain.rs).
        // `month` is the one shown, seen on `today` (or `asOfDate`, or a `context`); without a day,
        // the device's local day.
        "guideExplain" => encode(crate::guide::explain::explain(
            budget,
            &crate::calendar::CalculationContext::from_params(
                &json!({"month": required::<String>(p, "month")?, "today": p.get("today"), "asOfDate": p.get("asOfDate"), "context": p.get("context")}),
                Some(&crate::calendar::local_today()),
            )?,
            &required::<crate::guide::explain::Subject>(p, "subject")?,
        )?),
        // Which practice tasks the budget shows done (guide/practice.rs). `month` is today's.
        "guideTasks" => encode(crate::guide::practice::tasks(budget, &required::<String>(p, "month")?)?),
        // The first month's milestones, or null on a budget that isn't new (guide/journey.rs).
        "guideJourney" => encode(crate::guide::journey::journey(
            budget,
            &required::<String>(p, "today")?,
            &optional::<Vec<String>>(p, "ticks")?.unwrap_or_default(),
        )?),
        // The weekly check-in's steps (guide/journey.rs).
        "guideCheckin" => encode(crate::guide::journey::checkin(budget, &required::<String>(p, "today")?)?),
        // An investment account's page (see `investment_stats`); null for an account no broker fills.
        // A positions file as a snapshot to look over before it's recorded (`positions_file`).
        "holdingsFile" => encode(crate::positions_file::read(&required::<String>(p, "content")?)?),
        "investmentPage" => encode(crate::investment_stats::page(budget, &required::<String>(p, "accountId")?)),
        // The investment accounts together over a range of months, for Reports (`investment_stats::portfolio`),
        // and the same as a CSV file. The filter is the reports' own.
        "investmentsReport" => encode(crate::investment_stats::portfolio_on(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?,
            optional::<String>(p, "today")?.as_deref(),
        )?),
        "investmentsCsv" => {
            let filter = serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?;
            encode(crate::investment_stats::csv(budget, &crate::investment_stats::portfolio_on(budget, &filter, optional::<String>(p, "today")?.as_deref())?)?)
        }
        "loanSummary" => encode(crate::loan_reads::summary_read(budget, p)?),
        // Every loan with what's owed on it, and on them together (loan_reads.rs).
        "loansOverview" => encode(crate::loan_reads::overview(budget, p)?),
        "loanPaymentPreview" => encode(crate::loan_reads::payment_preview(budget, p)?),
        m if crate::loan_views::METHODS.contains(&m) => crate::loan_views::read(budget, m, p),
        "loanTerms" => encode(loans::source_terms(
            budget,
            &required::<String>(p, "accountId")?,
        )?),
        // An import of a file into an account, as its last file read (see
        // `bank_statement::start`); its statement, every line or with `problemsOnly` those
        // that don't read; its review; and changes to it.
        // With `prepared`, a file the assistant wrote the standard way.
        "bankSession" => {
            let (account, content) = (required::<String>(p, "accountId")?, required::<String>(p, "content")?);
            let (id, budget_id) = (required::<String>(p, "sessionId")?, optional::<String>(p, "budgetId")?.unwrap_or_default());
            if optional(p, "prepared")?.unwrap_or(false) {
                encode(bank_statement::start_prepared(&content, &account, &id, &budget_id))
            } else {
                encode(bank_statement::start(budget, &account, &content, &id, &budget_id, optional(p, "sheet")?)?)
            }
        }
        "bankStatement" => {
            let read = bank_statement::statement(
                budget,
                &required::<String>(p, "accountId")?,
                &required::<String>(p, "content")?,
                &required(p, "session")?,
            )?;
            encode(if optional(p, "problemsOnly")?.unwrap_or(false) { read.problems() } else { read })
        }
        "bankImportPreview" => {
            let mut preview = bank_statement::preview_statement(
                budget,
                &required::<String>(p, "accountId")?,
                &required::<String>(p, "content")?,
                &required(p, "session")?,
            )?;
            if optional(p, "problemsOnly")?.unwrap_or(false) {
                preview.statement = preview.statement.problems();
            }
            encode(preview)
        }
        "bankApplyFixes" => encode(bank_statement::apply_fixes(
            budget,
            &required::<String>(p, "accountId")?,
            &required::<String>(p, "content")?,
            &required(p, "session")?,
            &required(p, "fixes")?,
        )?),
        "smsBatchPreview" => encode(sms_import::preview(budget, &required::<Vec<_>>(p, "messages")?, &required(p, "analysis")?)?),
        // With `ids` or `accountId`, only those transactions (one account's side of a transfer),
        // newest first as the register lists them; without, the whole register.
        "exportRegister" => {
            let ids = optional::<std::collections::HashSet<String>>(p, "ids")?;
            let account = optional::<String>(p, "accountId")?;
            if ids.is_none() && account.is_none() {
                encode(ynab::export_register(budget)?)
            } else {
                encode(ynab::export_register_for(
                    budget,
                    |record_account, id| {
                        account.as_deref().is_none_or(|a| a == record_account)
                            && ids.as_ref().is_none_or(|ids| ids.contains(id))
                    },
                    true,
                )?)
            }
        }
        "exportPlan" => encode(ynab::export_plan(budget)?),
        // An expense's reimbursements, what's left to come back, and money in that could be it.
        "reimbursement" => encode(reimburse::details(budget, &required::<String>(p, "expenseId")?)?),
        // Every expense with money back (spent, reimbursed, state) and every deposit that pays
        // something back; with `ids`, those expenses too (reimburse.rs).
        "reimbursements" => encode(reimburse::overview(budget, optional::<std::collections::HashSet<String>>(p, "ids")?.as_ref())),
        // What `reimburse` would write for the same request (reimburse.rs, plan 3.4).
        "reimbursementPreview" => encode(reimburse::preview(budget, &serde_json::from_value(p.clone()).map_err(|e| format!("Invalid reimbursement: {e}"))?)?),
        // The accounts as every client lists and uses them, with where a purchase in `purchase`'s
        // context starts (accounts.rs `view_with`).
        "savingsForm" => crate::savings::form(budget, p),
        "savingsReport" => crate::savings::report(budget, p),
        "savingsCsv" => encode(crate::savings::csv(budget, p)?),
        "liquidityReport" => crate::deposits::liquidity::report(budget,p),
        "termDepositForm" => crate::deposits::form(budget, p),
        "termDepositReport" => crate::deposits::report(budget, p),
        "accountView" => encode(accounts::view_with(budget, &optional::<accounts::PurchaseContext>(p, "purchase")?.unwrap_or_default())?),
        // What an account edit touches; a card payment's sources and figures.
        "accountUpdatePreview" => encode(accounts::update_impact(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid account edit: {error}"))?,
        )?),
        "cardPaymentPreview" => encode(accounts::card_payment_preview(
            budget,
            &required::<String>(p, "cardId")?,
            optional::<String>(p, "fromId")?.as_deref(),
            optional::<String>(p, "month")?.as_deref(),
        )?),
        _ => Err(format!("Unknown engine method: {method}")),
    }
}

/// Runs `steps` in order on one budget. Each leaves it valid, so a later one starts from sound data.
pub fn apply_steps(budget: Budget, steps: Vec<Step>) -> Result<Budget, String> {
    steps.into_iter().try_fold(budget, |prior,step| run_step(prior,step,&mut CommandWrites::default()))
}

/// Resolved, ordered funding commands. The destination and amount come from
/// the validated command, never from a balance difference or the history log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Funding {
    Move {
        month: String,
        from: String,
        to: String,
        amount: i64,
    },
    Set {
        month: String,
        category: String,
        amount: i64,
    },
}
impl Funding {
    pub(crate) fn targets(&self) -> Vec<(&str, &str)> {
        match self {
            Self::Set {
                month, category, ..
            } => vec![(month.as_str(), category.as_str())],
            Self::Move {
                month, from, to, ..
            } => [from, to]
                .into_iter()
                .filter(|id| id.as_str() != "__rta")
                .map(|id| (month.as_str(), id.as_str()))
                .collect(),
        }
    }

    /// One atomic group. Stage both legs before exposing either result.
    pub(crate) fn apply_all(b: &mut Budget, operations: &[Self]) -> Result<bool, String> {
        if operations.is_empty() {
            return Ok(true);
        }
        let mut staged = std::collections::BTreeMap::new();
        for op in operations {
            if let Self::Move {
                from, to, amount, ..
            } = op
            {
                if from == to || *amount <= 0 || !domain::valid_money(*amount) {
                    return Err("Invalid funding movement".into());
                }
            }
            for (month, id) in op.targets() {
                if !domain::valid_month(month) {
                    return Err("Invalid funding month".into());
                }
                if !b.categories.iter().any(|c| c.id == id) {
                    return Ok(false);
                }
                let current = staged.entry((month, id)).or_insert_with(|| {
                    b.assignments
                        .iter()
                        .find(|a| a.month == month && a.category_id == id)
                        .map_or(0, |a| a.amount)
                });
                *current = match op {
                    Self::Move { from, amount, .. } => current
                        .checked_add(if from == id { -*amount } else { *amount })
                        .ok_or("Funding overflow")?,
                    Self::Set { amount, .. } => *amount,
                };
                if !domain::valid_money(*current) {
                    return Err("Invalid funding amount".into());
                }
            }
        }
        for ((month, id), amount) in staged {
            workflows::assign(b, month, id, amount);
        }
        Ok(true)
    }
}

/// A Save is the local commit and history boundary. Commands own their
/// independent preconditions. The transport never sees an unsealed prefix.
pub(crate) struct Save {
    pub budget: Budget,
    pub patch: Patch,
    pub action: Option<crate::ordered_edits::Action>,
    pub inverse: Patch,
}

// Declare the transaction keys at dispatch, while the command still has its
// inputs. A collector for generated rows is needed for imports, schedules,
// structural workflows, bank claims and holdings revaluation.
impl Step {
    /// The `deleteCategory` a step carries.
    fn deleting_category(&self) -> Option<&Value> {
        match self {
            Step::Command { method, params } if method == "workflow" => Some(&params["action"]).filter(|a| a["type"] == "deleteCategory"),
            _ => None,
        }
    }
    fn ledger_targets(&self, before: &Budget) -> Result<Option<Vec<String>>, String> {
        if before.extra.contains_key(crate::savings::KEY) || before.extra.contains_key(crate::deposits::KEY)
            || before.extra.contains_key(crate::investments::KEY)
            || before.extra.contains_key(crate::posting_facts::WAITING)
        {
            return Ok(None);
        }
        Ok(match self {
            Step::Patch { patch }
                if patch.categories.is_none()
                    && patch.accounts.is_none()
                    && patch.extras.is_none() =>
            {
                Some(
                    patch
                        .transactions
                        .iter()
                        .flat_map(|rows| rows.upsert.iter().map(|row| row.id.clone()))
                        .collect(),
                )
            }
            Step::Patch { .. } => None,
            Step::Command { method, params: p } => match writer(method)
                .ok_or_else(|| format!("Unknown engine method: {method}"))?
            {
                Writer::Transaction if p["through"].is_null() && p["removeFields"].is_array() => {
                    Some(vec![required(&p["transaction"], "id")?])
                }
                Writer::Workflow => match p["action"]["type"].as_str() {
                    Some(
                        "assignAmount" | "moveMoney" | "autoAssign" | "setTarget" | "removeTarget"
                        | "setTargetChange" | "removeTargetChange" | "snoozeTarget",
                    ) => Some(vec![]),
                    Some("bulk") if p["action"]["operation"] == "status" => {
                        Some(required(&p["action"], "ids")?)
                    }
                    _ => None,
                },
                Writer::Account
                | Writer::Transaction
                | Writer::Posting
                | Writer::Schedule
                | Writer::Import
                | Writer::Reconciliation
                | Writer::Loan => None,
            },
        })
    }
}

// Intent is selected by the validated command, never inferred from equal
// amounts, date differences, or the order of rows in an SQLite patch.
pub(crate) enum TransactionProperty {
    Memo(String),
    Payee(String),
    Status(domain::Cleared),
    Date(String),
    Flag(String, bool),
    RemoveFlag(String),
}

#[derive(Default)]
pub(crate) enum CommandWrites {
    #[default]
    Unclassified,
    Categories,
    Planning,
    Schedule,
    Payees,
    Settings,
    Keyed {
        owner: FieldOwner,
        collection: &'static str,
        id: String,
        field: Option<&'static str>,
        value: Option<Value>,
        income: Option<Value>,
    },
    Header {
        name: Option<String>,
        currency: Option<String>,
        date_format: Option<Value>,
        // Named controls are explicit even when normalization was a no-op.
        settings: Vec<(String, Vec<(String, Option<Value>)>)>,
    },
    Account,
    Loan,
    Reconciliation,
    LinkedPosting,
    Replacement,
    Controls {
        owner: FieldOwner,
        values: Vec<(String, Option<Value>)>,
    },
    BankLink(Value),
    Bulk {
        account: String,
        ids: Vec<String>,
        field: String,
        value: Value,
    },
    Posting,
    EditTransaction {
        id: String,
        properties: Vec<TransactionProperty>,
    },
    Funding(Vec<Funding>),
    ReplaceCategory(crate::category_replace::Request),
    Advance,
    Patch(Vec<Funding>),
}

pub(crate) enum FieldOwner {
    Account(String),
    Category(String),
    Budget,
}

impl CommandWrites {
    // Input presence establishes ownership. Record the normalized value
    // from the domain writer, including explicit removal and equal values.
    fn capture_controls(&mut self, after: &Budget, method: &str, p: &Value) -> Result<(), String> {
        let input = if method == "workflow" {
            &p["action"]
        } else {
            p
        };
        let choice = if method == "workflow" {
            input["type"].as_str().unwrap_or_default()
        } else {
            method
        };
        let id = input["id"].as_str().unwrap_or_default();
        let cat = input["categoryId"].as_str().unwrap_or(id);
        let mut keys = Vec::new();
        let (owner, row) = match choice {
            "bulk"
                if matches!(
                    input["operation"].as_str(),
                    Some("memo" | "payee" | "status")
                ) =>
            {
                let account = input["accountId"].as_str().unwrap_or("all");
                let operation = input["operation"].as_str().unwrap();
                let selected: std::collections::BTreeSet<_> = input["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                let ids = after
                    .transactions
                    .iter()
                    .filter(|t| {
                        selected.contains(t.id.as_str())
                    })
                    .map(|t| t.id.clone())
                    .collect();
                *self = Self::Bulk {
                    account:account.to_owned(),ids,
                    field: operation.into(),
                    value: input["value"].clone(),
                };
                return Ok(());
            }
            "bulk" => {
                *self = Self::Posting;
                return Ok(());
            }
            "setBankLink" | "unlinkBank" => {
                *self=Self::BankLink(input.clone());
                return Ok(());
            }
            "setBudgetSettings" => {
                let given = |k: &str| input.get(k).is_some_and(|v| !v.is_null());
                *self = Self::Header {
                    settings:["numberFormat","flagNames"].into_iter().filter_map(|key| {
                        let selected=input[key].as_object()?;
                        Some((key.to_owned(),selected.keys().map(|field|(
                            field.clone(),after.extra.get(key).and_then(|v|v.get(field)).cloned()
                        )).collect()))
                    }).collect(),
                    name: given("name").then(|| after.name.clone()),
                    currency: given("currency").then(|| after.currency.clone()),
                    date_format: after
                        .extra
                        .get("dateFormat")
                        .filter(|_| given("dateFormat"))
                        .cloned(),
                };
                return Ok(());
            }
            "setReconciledProtection" => {
                let id = input["accountId"].as_str().ok_or("Missing account")?;
                let row = after
                    .accounts
                    .iter()
                    .find(|a| a.id == id)
                    .ok_or("Unknown account")?;
                keys.push(crate::reconciled::SETTING);
                (FieldOwner::Account(id.into()), json!(row))
            }
            "setForecastTreatment" | "organizeCategory" => {
                let row = after
                    .categories
                    .iter()
                    .find(|c| c.id == cat)
                    .ok_or_else(|| t!("Unknown category"))?;
                keys.push(if choice == "organizeCategory" {
                    "group"
                } else {
                    crate::forecast_treatment::KEY
                });
                (FieldOwner::Category(cat.into()), json!(row))
            }
            "setTargetChange" | "removeTargetChange" | "setExpectedIncome"
                if choice != "setExpectedIncome" || !input["from"].is_null() =>
            {
                let from = input["from"]
                    .as_str()
                    .or_else(|| input["form"]["from"].as_str())
                    .ok_or("Missing effective month")?;
                let (owner, collection, rows) = if choice == "setExpectedIncome" {
                    (
                        FieldOwner::Budget,
                        crate::ahead::INCOME_CHANGES,
                        &after.extra,
                    )
                } else {
                    let row = after
                        .categories
                        .iter()
                        .find(|c| c.id == cat)
                        .ok_or_else(|| t!("Unknown category"))?;
                    (
                        FieldOwner::Category(cat.into()),
                        crate::target_changes::KEY,
                        &row.extra,
                    )
                };
                let value = rows
                    .get(collection)
                    .and_then(Value::as_array)
                    .and_then(|v| v.iter().find(|r| r["from"] == from))
                    .cloned();
                *self = Self::Keyed {
                    owner,
                    collection,
                    id: from.into(),
                    field: None,
                    value,
                    income: None,
                };
                return Ok(());
            }
            "setSchedulePaused"
            | "renameSubcategory"
            | "setSubcategoryArchived"
            | "setBudgetPlanning" => {
                let (collection, field) = match choice {
                    "setSchedulePaused" => ("schedules", "paused"),
                    "renameSubcategory" => ("subcategories", "name"),
                    "setSubcategoryArchived" => ("subcategories", "archived"),
                    _ => ("ynabMonths", "note"),
                };
                let key = crate::sync_changes::row_key(collection);
                let month = input["month"].as_str().unwrap_or_default();
                let row = after
                    .extra
                    .get(collection)
                    .and_then(Value::as_array)
                    .and_then(|v| {
                        v.iter().find(|r| {
                            if key == "month" {
                                r[key].as_str().is_some_and(|v| v.starts_with(month))
                            } else {
                                r[key] == id
                            }
                        })
                    })
                    .ok_or("Missing control target")?;
                *self = Self::Keyed {
                    owner: FieldOwner::Budget,
                    collection,
                    id: row[key].as_str().ok_or("Missing record key")?.into(),
                    field: Some(field),
                    value: row.get(field).cloned(),
                    income: input.get("expectedIncome").cloned(),
                };
                return Ok(());
            }
            "accountUpdate" => {
                keys.extend(
                    [
                        "name",
                        "archived",
                        "accountType",
                        "note",
                        "netWorth",
                        "openingBalance",
                    ]
                    .into_iter()
                    .filter(|key| input.get(*key).is_some_and(|v| !v.is_null())),
                );
                let row = after
                    .accounts
                    .iter()
                    .find(|a| a.id == id)
                    .ok_or("Unknown account")?;
                if row.kind == domain::AccountKind::Credit && input.get("creditLimit").is_some() {
                    keys.push("creditLimit");
                }
                (FieldOwner::Account(id.into()), json!(row))
            }
            "saveCategory" | "setTarget" | "removeTarget" => {
                if choice == "saveCategory" {
                    keys.extend(
                        ["name", "group", "note", "hidden"]
                            .into_iter()
                            .filter(|key| input.get(*key).is_some_and(|v| !v.is_null())),
                    );
                } else {
                    keys.push("target");
                    if choice == "removeTarget"
                        || ["form", "loanPayment", "goal"]
                            .iter()
                            .any(|k| input.get(k).is_some())
                    {
                        keys.push("goal")
                    }
                }
                let Some(row) = after.categories.iter().find(|a| a.id == cat) else {
                    return Ok(());
                };
                (FieldOwner::Category(cat.into()), json!(row))
            }
            "setForecast" | "setExpectedIncome" => {
                if choice == "setForecast" {
                    for (control, key) in [
                        ("everyday", "forecastEveryday"),
                        ("expectedIncome", "expectedIncome"),
                        ("payday", "payday"),
                    ] {
                        if input.get(control).is_some() {
                            keys.push(key)
                        }
                    }
                } else if (choice == "setExpectedIncome" && input["from"].is_null())
                    || input.get("expectedIncome").is_some()
                {
                    keys.push("expectedIncome")
                }
                *self = Self::Controls {
                    owner: FieldOwner::Budget,
                    values: keys
                        .into_iter()
                        .map(|k| (k.into(), after.extra.get(k).cloned()))
                        .collect(),
                };
                return Ok(());
            }
            _ => return Ok(()),
        };
        *self = Self::Controls {
            owner,
            values: keys
                .into_iter()
                .map(|k| (k.into(), row.get(k).cloned()))
                .collect(),
        };
        Ok(())
    }

    pub(crate) fn fund(&mut self, write: Funding) -> Result<(), String> {
        match self {
            Self::Unclassified => *self = Self::Funding(vec![write]),
            Self::Funding(group) => group.push(write),
            _ => return Err("Cannot combine funding and a different command".into()),
        }
        Ok(())
    }
}

pub(crate) fn execute_save(
    before: &Budget,
    steps: Vec<Step>,
    linked: bool,
) -> Result<Save, String> {
    use crate::ordered_edits::Action;
    let mut result = None;
    let mut actions = Vec::new();
    let mut patch = Patch::default();
    let mut inverse = Patch::default();
    for step in steps {
        if let Some(action) = step.deleting_category() {
            let prior = result.as_ref().unwrap_or(before);
            let mut after = prior.clone();
            if crate::category_replace::move_plans(&mut after, action)? {
                crate::store::finalize_local(prior, &mut after, true)?;
                patch = Patch::capture(prior, &after, None);
                inverse = patch.inverse(prior, &after);
                actions.push(Action::command(prior, patch.clone(), &inverse, CommandWrites::Planning)?);
                result = Some(after);
            }
        }
        let prior = result.as_ref().unwrap_or(before);
        let targets = if linked {
            step.ledger_targets(prior)?
        } else {
            None
        };
        let mut writes = CommandWrites::default();
        let mut after = run_step(prior.clone(), step, &mut writes)?;
        if let CommandWrites::ReplaceCategory(request) = &writes {
            request.settle(&mut after);
        }
        crate::store::finalize_local(prior, &mut after, true)?;
        patch = Patch::capture(prior, &after, targets.as_deref());
        // Relabeling never adds split lines. Preserve their existing identities.
        if let Some(rows) = patch.transactions.as_mut().filter(|_| !matches!(writes, CommandWrites::ReplaceCategory(_))) {
            crate::split_identity::identify_new_splits(
                &prior.transactions,
                &mut after.transactions,
                &mut rows.upsert,
                linked,
            );
        }
        inverse = patch.inverse(prior, &after);
        // An explicit set is a decision even when its current representation
        // needs no SQL update. Only the command writer knows if it is empty.
        actions.push(Action::command(prior, patch.clone(), &inverse, writes)?);
        result = Some(after);
    }
    let budget = result.unwrap_or_else(|| before.clone());
    // SQLite and the UI expose one atomic save and one inverse. They never
    // reconstruct the command sequence from this coalesced view.
    if actions.len() > 1 {
        patch = Patch::diff(before, &budget);
        inverse = patch.inverse(before, &budget);
    }
    Ok(Save {
        budget,
        patch,
        inverse,
        action: Action::compose(actions),
    })
}

fn run_step(mut budget: Budget, step: Step, writes: &mut CommandWrites) -> Result<Budget, String> {
    Ok(match step {
        Step::Patch { mut patch } => {
            let mut cells = Vec::new();
            // Preserve command order if a batch mixes relative moves and
            // ordinary cell writes. An absolute edit is always a set.
            if let Some(rows) = &patch.assignments {
                for row in &rows.upsert {
                    cells.push(Funding::Set {
                        month: row.month.clone(),
                        category: row.category_id.clone(),
                        amount: row.amount,
                    });
                }
            }
            *writes = CommandWrites::Patch(cells);
            if let Some(rows) = &mut patch.transactions {
                crate::posting_facts::local(&budget.transactions, &mut rows.upsert, true)?;
            }
            let touched = crate::subcategories::Touched::patch(&patch);
            let before = crate::subcategories::Before::capture(&budget, &touched);
            let loans = crate::loan_records::Baseline::of(&budget);
            patch.apply(&mut budget);
            crate::subcategories::settle(&before, &mut budget, &touched)?;
            crate::financial::local(&mut budget, Some(&loans))?;
            budget
        }
        Step::Command { method, params } => record(budget, &method, &params, writes)?.budget,
    })
}

impl Outcome {
    /// `previewMonth`'s totals, on a `workflow`.
    pub fn preview(&self, params: &Value) -> Result<Option<Summary>, String> {
        let Some(reference) = &self.reference else { return Ok(None); };
        let Some(month) = optional::<String>(params, "previewMonth")? else { return Ok(None); };
        engine::calculate_at(&self.budget, &month, reference).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::sample;

    #[test]
    fn workflow_reference_is_ephemeral_and_cannot_use_stale_imported_context() {
        let mut budget = sample();
        budget
            .extra
            .insert("calculationAsOfMonth".into(), json!("2025-01"));
        let params = json!({"asOfMonth":"2026-10","action":{"type":"autoAssign","month":"2026-10","mode":"underfunded","categories":["food"],"limitToAvailable":true,"expectedAsOfMonth":"2026-10"}});
        let (changed, reference) = apply_workflow(budget.clone(), &params, "2026-10").unwrap();
        assert_eq!(reference, "2026-10");
        assert_eq!(
            changed.extra["calculationAsOfMonth"], "2025-01",
            "ephemeral context never becomes a saved edit"
        );
        let mut expected = budget.clone();
        expected
            .extra
            .insert("calculationAsOfMonth".into(), json!("2026-10"));
        let direct = workflows::apply(expected, &params["action"]).unwrap();
        assert_eq!(changed.assignments, direct.assignments);
        assert!(apply_workflow(budget.clone(), &params, "2026-11")
            .unwrap_err()
            .contains("calendar month changed"));
        let mut stale = params.clone();
        stale["asOfMonth"] = json!("2026-11");
        assert!(apply_workflow(budget, &stale, "2026-11")
            .unwrap_err()
            .contains("calendar month changed"));
    }

    // Each successful command fixture also exercises its forward and
    // inverse patch on the exact budget used by that test.
    pub(super) fn round_trip(method: &str, mut original: Budget, after: &Budget) {
        use crate::patch::Patch;
        // Assignments are keyed by month/category and have no display
        // order. Preserve order for transactions, splits and other rows.
        fn canonical(b: &mut Budget) {
            b.assignments.sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
        }
        let mut expected = after.clone();
        let mut copy = original.clone();
        Patch::diff(&original, after).apply(&mut copy);
        canonical(&mut copy);
        canonical(&mut expected);
        assert_eq!(copy, expected, "{method} forward patch");
        Patch::diff(after, &original).apply(&mut copy);
        original.schema_version = after.schema_version;
        canonical(&mut original);
        canonical(&mut copy);
        assert_eq!(copy, original, "{method} inverse patch");
    }

    #[test]
    fn every_method_has_one_home_and_unknown_ones_are_refused() {
        // Independent inventory of the native edit, account, card, import
        // and loan fixtures. New writers must extend the tested contract.
        let covered = [
            "workflow", "saveTransaction", "reconcile", "applySchedules", "applyLoanPayments", "bankApply",
            "investmentImport", "holdingsRecord", "termDeposit", "savings", "smsBatchApply", "reimburse", "unreimburse", "cardPayment", "accountCreate", "accountUpdate",
            "loanSavePlan", "loanRemoveTerms", "loanRecordPayment", "loanAllocate", "loanRematch", "loanWaive",
            "loanRestoreWaiver", "loanRepairCharge", "loanConfirmPayoff", "loanPause", "loanResume", "loanPostResidual",
            "loanReshapePayment", "loanKeepCoverage",
        ];
        let mut registered: Vec<_> = WRITERS.iter().map(|(name, _)| *name).chain(crate::loan_writes::METHODS).collect();
        registered.sort_unstable();
        let mut expected = covered;
        expected.sort_unstable();
        assert_eq!(registered, expected, "add a round-trip fixture for each writer");
        for method in covered {
            assert!(changes_budget(method), "{method}");
            assert_eq!(read(&sample(), method, &json!({})).unwrap_err(), format!("Unknown engine method: {method}"));
        }
        for method in ["validate", "calculate", "ledger", "reports", "schedules", "exportPlan", "reimbursement", "accountUpdatePreview", "cardPaymentPreview", "loanSummary", "loanPaymentPreview", "reportDetails", "subcategoryBreakdown", "subcategoryCsv", "reimbursementPreview", "payeeRulePreview", "categoryReplacementPreview", "widgetUsualChild", "targetFields", "targetGoal", "categoryActivity", "accountView", "billReminders", "repeatingPayments"].into_iter().chain(crate::loan_views::METHODS.iter().copied()) {
            assert!(!changes_budget(method), "{method}");
            assert_eq!(apply(sample(), method, &json!({})).err().unwrap(), format!("Unknown engine method: {method}"));
            // Every read has an arm here, so mobile and the desktop's loan_read reach it.
            if let Err(e) = read(&sample(), method, &json!({})) {
                assert_ne!(e, format!("Unknown engine method: {method}"));
            }
        }
    }

    #[test]
    fn apply_schedules_reads_only_as_the_one_schedule_to_enter() {
        let schedule = |id: &str| json!({"id": id, "nextDate": "2026-10-01", "anchorDate": "2026-10-01", "frequency": "weekly",
            "paused": false, "transaction": crate::test_support::purchase()});
        let mut budget = sample();
        budget.extra.insert("schedules".into(), json!([schedule("rent"), schedule("gym")]));
        let only = apply(budget.clone(), "applySchedules", &json!({"through": "2026-10-08", "only": "gym"})).unwrap();
        assert_eq!(only.count, Some(2));
        let entered: Vec<_> = only.budget.transactions.iter().map(|t| (t.id.as_str(), t.date.as_str())).collect();
        assert_eq!(entered, [("scheduled:gym:2026-10-01", "2026-10-01"), ("scheduled:gym:2026-10-08", "2026-10-08")]);
        // Without it, everything due is entered.
        assert_eq!(apply(budget, "applySchedules", &json!({"through": "2026-10-08"})).unwrap().count, Some(4));
    }

    #[test]
    fn steps_run_in_order_and_a_bad_one_stops_them() {
        let steps: Vec<Step> = serde_json::from_value(json!([
            {"patch":{"name":"Renamed"}},
            {"method":"workflow","params":{"action":{"type":"assignAmount","month":"2026-10","categoryId":"food","amount":123}}}
        ])).unwrap();
        let after = apply_steps(sample(), steps).unwrap();
        assert_eq!(after.name, "Renamed");
        assert_eq!(after.assignments[0].amount, 123);

        let bad: Vec<Step> = serde_json::from_value(json!([
            {"patch":{"name":"Renamed"}},
            {"patch":{"assignments":{"upsert":[{"month":"2026-99","categoryId":"food","amount":1}]}}}
        ])).unwrap();
        assert!(apply_steps(sample(), bad).is_err());
        assert_eq!(apply_steps(sample(), vec![]).unwrap(), sample());
    }

    #[test]
    fn a_step_is_a_patch_or_a_command_and_never_both() {
        let step = |value: Value| serde_json::from_value::<Step>(value);
        assert!(matches!(step(json!({"patch":{}})).unwrap(), Step::Patch { .. }));
        assert!(matches!(step(json!({"method":"workflow"})).unwrap(), Step::Command { params, .. } if params == json!({})));
        assert!(step(json!({"patch":{},"method":"workflow"})).is_err());
        assert!(step(json!({"method":"workflow","params":{},"patch":{}})).is_err());
        assert!(step(json!({})).is_err());
    }
}
