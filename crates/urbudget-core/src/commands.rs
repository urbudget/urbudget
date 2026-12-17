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
#[derive(Clone, Debug, Deserialize)]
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

pub(crate) fn apply_workflow(
    mut budget: Budget,
    params: &Value,
    current_month: &str,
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
    let mut changed = workflows::apply(budget, &action)?;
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

/// Whether `method` returns a changed budget. `apply` runs those, `read` the rest.
pub fn changes_budget(method: &str) -> bool {
    matches!(
        method,
        "workflow"
            | "saveTransaction"
            | "reconcile"
            | "applyPatch"
            | "applySchedules"
            | "scheduleFuture"
            | "loanRecord"
            | "applyLoanPayments"
            | "bankApply"
            | "holdingsRecord"
            | "smsBatchApply"
            | "reimburse"
            | "unreimburse"
            | "cardPayment"
            | "accountCreate"
            | "accountUpdate"
            | "loanSavePlan"
            | "loanRecordPayment"
            | "loanAllocate"
            | "loanRematch"
            | "loanWaive"
            | "loanRestoreWaiver"
            | "loanRepairCharge"
            | "loanConfirmPayoff"
            | "loanPause"
            | "loanResume"
            | "loanPostResidual"
            | "loanReshapePayment"
            | "loanKeepCoverage"
    )
}

/// Runs a changing method. What it returns has been validated, whatever the method checked itself.
pub fn apply(mut budget: Budget, method: &str, p: &Value) -> Result<Outcome, String> {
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
            let (changed, month) = apply_workflow(budget, p, &engine::current_month())?;
            budget = changed;
            reference = Some(month);
        }
        "saveTransaction" => {
            // Whether a future payment becomes a schedule is decided before any loan charge.
            let through = optional::<String>(p, "through")?;
            budget = workflows::upsert_transaction_through(budget, required(p, "transaction")?, through.as_deref())?;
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
        "applyPatch" => required::<Patch>(p, "patch")?.apply(&mut budget),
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
        "scheduleFuture" => {
            count = Some(schedules::schedule_future(
                &mut budget,
                &required::<String>(p, "through")?,
            )?);
        }
        // `through`, the caller's today (the local day when absent): a payment for a later day
        // becomes a one-time schedule and posts its charge when it is entered.
        "loanRecord" => {
            loans::record_through(
                &mut budget,
                &required(p, "terms")?,
                &required::<String>(p, "from")?,
                required(p, "amount")?,
                &required::<String>(p, "date")?,
                &required::<String>(p, "id")?,
                &optional::<String>(p, "through")?.unwrap_or_else(crate::calendar::local_today),
            )?;
        }
        "applyLoanPayments" => {
            loans::apply_new_payments_through(
                &mut budget,
                &required::<std::collections::HashSet<String>>(p, "ids")?,
                &optional::<String>(p, "through")?.unwrap_or_else(crate::calendar::local_today),
            )?;
        }
        // With `remember`, the account keeps how this file read for its next one.
        "bankApply" => {
            let account = required::<String>(p, "accountId")?;
            budget = bank_import::apply(budget, &account, required(p, "choices")?)?;
            if let Some(settings) = optional(p, "remember")? {
                bank_csv::remember(&mut budget, &account, settings)?;
            }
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
        "accountCreate" => {
            budget = accounts::create(budget, serde_json::from_value(p.clone()).map_err(|error| format!("Invalid account: {error}"))?)?;
        }
        "accountUpdate" => {
            budget = accounts::update(budget, serde_json::from_value(p.clone()).map_err(|error| format!("Invalid account edit: {error}"))?)?;
        }
        // Typed loan writes (`loan_writes`): each changes a copy and ends in
        // `loan_records::validate_write`; the wire shapes are in reports/05-wave2.md.
        "loanSavePlan" => budget = crate::loan_writes::save_plan(budget, p)?,
        "loanRecordPayment" => budget = crate::loan_writes::record_payment(budget, p)?,
        "loanAllocate" => budget = crate::loan_writes::allocate(budget, p)?,
        "loanRematch" => budget = crate::loan_writes::rematch(budget, p)?,
        "loanWaive" => budget = crate::loan_writes::waive(budget, p)?,
        "loanRestoreWaiver" => budget = crate::loan_writes::restore_waiver(budget, p)?,
        "loanRepairCharge" => budget = crate::loan_writes::repair_charge(budget, p)?,
        "loanConfirmPayoff" => budget = crate::loan_writes::confirm_payoff(budget, p)?,
        "loanKeepCoverage" => budget = crate::loan_writes::keep_coverage(budget, p)?,
        "loanPause" => budget = crate::loan_writes::pause_schedule(budget, p)?,
        "loanResume" => budget = crate::loan_writes::resume_schedule(budget, p)?,
        "loanPostResidual" => budget = crate::loan_writes::post_residual(budget, p)?,
        "loanReshapePayment" => budget = crate::loan_writes::reshape(budget, p)?,
        _ => return Err(format!("Unknown engine method: {method}")),
    }
    if let Some(before) = before {
        crate::subcategories::settle(&before, &mut budget, &touched)?;
    }
    domain::validate(&budget)?;
    if let Some(loans) = loans {
        loans.check(&budget)?;
    }
    Ok(Outcome { budget, count, reference })
}

/// Answers a method that leaves the budget as it is.
pub fn read(budget: &Budget, method: &str, p: &Value) -> Result<Value, String> {
    match method {
        "validate" => Ok(Value::Null),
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
        "editPreview" => encode(crate::edit_review::preview(budget, p)?),
        "reportDetails" => encode(reports::details_of(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?,
            &required::<String>(p, "dimension")?,
            &required::<String>(p, "key")?,
            crate::spending::LineSelector::read(p, &required::<String>(p, "key")?)?.as_ref(),
        )?),
        // A parent's spending by subcategory and its CSV (spending/breakdown.rs).
        "subcategoryBreakdown" => encode(crate::spending::breakdown(budget, &crate::spending::Request::read(p)?)?),
        "subcategoryCsv" => encode(crate::spending::csv(budget, &crate::spending::Request::read(p)?)?),
        "reportCsv" => encode(reports::csv(budget, &reports::calculate(budget, &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid report filter: {error}"))?)?)?),
        "reports" => encode(reports::calculate(
            budget,
            &serde_json::from_value(p.clone())
                .map_err(|error| format!("Invalid report filter: {error}"))?,
        )?),
        "forecast" => encode(reports::forecast_for_accounts(
            budget,
            &required::<String>(p, "today")?,
            &required::<String>(p, "through")?,
            &optional::<Vec<String>>(p, "accountIds")?.unwrap_or_default(),
        )?),
        "autoAssignPreview" => encode(workflows::auto_assign_preview(
            budget,
            &required::<String>(p, "month")?,
            &required::<Vec<String>>(p, "categories")?,
            optional(p, "limitToAvailable")?.unwrap_or(true),
        )?),
        // Selected Underfunded with or without the limit to free money, in figures (quick_assign.rs).
        "underfundedPreview" => encode(crate::quick_assign::underfunded_preview(
            budget,
            &required::<String>(p, "month")?,
            &required::<Vec<String>>(p, "categories")?,
            required(p, "limitToAvailable")?,
            optional::<String>(p, "asOfMonth")?.as_deref(),
        )?),
        // How the Forecast counts a category's target, for the target editors (forecast_treatment.rs).
        "forecastTreatment" => encode(crate::forecast_treatment::read(
            budget,
            &required::<String>(p, "categoryId")?,
            &required::<String>(p, "today")?,
            optional::<crate::forecast_treatment::Draft>(p, "draft")?.as_ref(),
        )?),
        // Each outflow's funding through `through`: funded, short or unknown, with its evidence (funding.rs).
        "fundingReservations" => encode(crate::funding::reservations(
            budget,
            &crate::calendar::CalculationContext::from_params(p, None)?,
            &required::<String>(p, "through")?,
        )?),
        "schedules" => encode(schedules::read(budget)?),
        // Which category each editor fills in for a payee (B01, B04).
        "payeeChoices" => encode(crate::payee_choice::projection(budget)),
        // What a payee rule edit and running the rules again would change (payee_rules.rs).
        "payeeRulePreview" => crate::payee_rules::preview(budget, p),
        // What deleting a category into a replacement would do (category_replace.rs).
        "categoryReplacementPreview" => crate::category_replace::preview(budget, p),
        // What the phones' home-screen widgets show on `today` (widgets.rs).
        "widgetSnapshot" => encode(crate::widgets::snapshot_request(budget, p)?),
        // Whether The usual's subcategory still holds when its widget button is tapped (widgets.rs).
        "widgetUsualChild" => crate::widgets::usual_child_request(budget, p),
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
        "loanSummary" => encode(crate::loan_reads::summary(budget, p)?),
        "loanPlanPreview" => encode(crate::loan_reads::plan_preview(budget, p)?),
        "loanPaymentPreview" => encode(crate::loan_reads::payment_preview(budget, p)?),
        "loanSchedule" | "loanPlanSetup" | "loanCompare" | "loanUncharged" | "loanReshapeSetup" | "loanStatementSetup" | "loanRepairChoices" => crate::loan_views::read(budget, method, p),
        "loanTerms" => encode(loans::source_terms(
            budget,
            &required::<String>(p, "accountId")?,
        )?),
        "bankPreview" => encode(bank_import::preview_compact(
            budget,
            &required::<String>(p, "accountId")?,
            &required::<String>(p, "content")?,
            &required::<String>(p, "format")?,
            &optional::<String>(p, "dateFormat")?.unwrap_or_else(|| "ymd".into()),
            optional(p, "flipSigns")?.unwrap_or(false),
            optional::<bank_csv::Columns>(p, "columns")?.as_ref(),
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
        "auditYnab" => ynab::audit(budget),
        // An expense's reimbursements, what's left to come back, and money in that could be it.
        "reimbursement" => encode(reimburse::details(budget, &required::<String>(p, "expenseId")?)?),
        // What `reimburse` would write for the same request (reimburse.rs, plan 3.4).
        "reimbursementPreview" => encode(reimburse::preview(budget, &serde_json::from_value(p.clone()).map_err(|e| format!("Invalid reimbursement: {e}"))?)?),
        // Accounts' sections, membership and eligibility (`accounts::view`); what an account edit
        // touches; a card payment's sources and figures; where an ordinary purchase starts.
        "accountView" => encode(accounts::view(budget)?),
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
        "purchaseAccount" => encode(accounts::purchase_account(
            budget,
            &serde_json::from_value(p.clone()).map_err(|error| format!("Invalid purchase context: {error}"))?,
        )),
        _ => Err(format!("Unknown engine method: {method}")),
    }
}

/// Runs `steps` in order on one budget. Each leaves it valid, so a later one starts from sound data.
pub fn apply_steps(mut budget: Budget, steps: Vec<Step>) -> Result<Budget, String> {
    for step in steps {
        budget = match step {
            Step::Patch { patch } => {
                let touched = crate::subcategories::Touched::patch(&patch);
                let before = crate::subcategories::Before::capture(&budget, &touched);
                let loans = crate::loan_records::Baseline::of(&budget);
                patch.apply(&mut budget);
                crate::subcategories::settle(&before, &mut budget, &touched)?;
                domain::validate(&budget)?;
                loans.check(&budget)?;
                budget
            }
            Step::Command { method, params } => apply(budget, &method, &params)?.budget,
        };
    }
    Ok(budget)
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

    #[test]
    fn every_method_has_one_home_and_unknown_ones_are_refused() {
        let typed_loan_writes = crate::loan_writes::METHODS;
        for method in ["workflow", "saveTransaction", "reconcile", "applyPatch", "applySchedules", "scheduleFuture", "loanRecord", "applyLoanPayments", "bankApply", "smsBatchApply", "reimburse", "unreimburse", "cardPayment", "accountCreate", "accountUpdate"].into_iter().chain(typed_loan_writes) {
            assert!(changes_budget(method), "{method}");
            assert_eq!(read(&sample(), method, &json!({})).unwrap_err(), format!("Unknown engine method: {method}"));
        }
        for method in ["validate", "calculate", "ledger", "reports", "schedules", "exportPlan", "reimbursement", "accountView", "accountUpdatePreview", "cardPaymentPreview", "purchaseAccount", "loanSummary", "loanPlanPreview", "loanPaymentPreview", "reportDetails", "subcategoryBreakdown", "subcategoryCsv", "reimbursementPreview", "payeeRulePreview", "categoryReplacementPreview", "widgetUsualChild"].into_iter().chain(crate::loan_views::METHODS.iter().copied()) {
            assert!(!changes_budget(method), "{method}");
            assert_eq!(apply(sample(), method, &json!({})).err().unwrap(), format!("Unknown engine method: {method}"));
            // Every read has an arm here, so mobile and the desktop's loan_read reach it.
            if let Err(e) = read(&sample(), method, &json!({})) {
                assert_ne!(e, format!("Unknown engine method: {method}"));
            }
        }
    }

    #[test]
    fn apply_ends_by_validating_what_a_method_left() {
        let params = json!({"patch":{"assignments":{"upsert":[{"month":"2026-99","categoryId":"food","amount":1}]}}});
        assert!(apply(sample(), "applyPatch", &params).is_err());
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
