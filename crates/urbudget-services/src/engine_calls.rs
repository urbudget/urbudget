//! The engine's calls that keep no state: of a budget the app sends, or of none. Both phones send
//! them as `{version, method, budget, params}` (urbudget-android `invoke_json`). The ones that need
//! no budget (`BUDGETLESS`) are the runtime's too (`Runtime::dispatch`), as every app asks for
//! them; a read of a budget the store holds is `query_budget`'s, and a change is `edit_budget`'s.
//! All financial decisions live in `urbudget-core`.
use serde_json::{json, Value};
use urbudget_core::commands::{self, encode, optional, required};
use urbudget_core::{bank_csv, budget_templates, domain, guide, loans, schedules, setup, ynab, ynab_files};

/// The calls that need no budget.
pub const BUDGETLESS: &[&str] = &[
    "defaultBudget", "budgetTemplates", "guideLesson", "guideLearn", "practiceBudget", "sampleBudget", "importYnab",
    "decodeStatement", "importYnabFiles", "loanProjection", "loanPaymentByDate", "setupBudget", "setupDraft", "scheduleDates",
];

/// A budget an app sends, checked before the engine reads it.
fn sent(budget: Option<&Value>) -> Result<domain::Budget, String> {
    let budget: domain::Budget = serde_json::from_value(budget.cloned().ok_or("Missing budget")?)
        .map_err(|error| format!("Invalid budget: {error}"))?;
    domain::validate(&budget)?;
    Ok(budget)
}

/// A budget the engine made, checked before it goes back.
fn made(budget: domain::Budget) -> Result<Value, String> {
    domain::validate(&budget)?;
    encode(budget)
}

/// Answers `method` with `p` (a JSON object), of `budget` when it needs one: a read of it. A
/// changing method is refused: it's an edit's step.
pub fn call(method: &str, budget: Option<&Value>, p: &Value) -> Result<Value, String> {
    match method {
        // A new budget, at schema 3 from its first save (Request 35).
        "defaultBudget" => {
            let mut budget = domain::Budget::brand_new();
            if let Some(name) = optional(p, "name")? {
                budget.name = name;
            }
            if let Some(currency) = optional(p, "currency")? {
                budget.currency = currency;
            }
            // With a template's id, its categories in the language in use; without, none.
            if let Some(template) = optional::<String>(p, "template")? {
                budget_templates::apply(&mut budget, &template)?;
            }
            made(budget)
        }
        // The category templates a new budget can start with, for the apps' pickers.
        "budgetTemplates" => Ok(json!({"templates": budget_templates::list(), "default": budget_templates::DEFAULT})),
        // The method in five cards, for How it works (guide.rs). Needs no budget.
        "guideLesson" => Ok(json!({"cards": guide::lesson()})),
        // Learn's lessons, glossary, tours and practice tasks (guide/content.rs), for "ios",
        // "android" or "desktop". Needs no budget.
        "guideLearn" => encode(guide::content::learn(guide::content::Platform::parse(&required::<String>(p, "platform")?))),
        // The practice budget: the sample, named Practice (guide/practice.rs).
        "practiceBudget" => guide::practice::practice_budget(
            &required::<String>(p, "month")?,
            &required::<String>(p, "today")?,
            optional::<String>(p, "currency")?,
        )
        .and_then(made),
        // A new budget to look around in, the engine's sample (`guide::practice::sample_budget`):
        // its names in the language in use, nothing dated after `today` when it's in `month`.
        "sampleBudget" => guide::practice::sample_budget(
            &required::<String>(p, "month")?,
            optional::<String>(p, "today")?.as_deref(),
            optional::<String>(p, "name")?,
            optional::<String>(p, "currency")?,
        )
        .and_then(made),
        "importYnab" => encode(ynab::import_export(&required::<Value>(p, "export")?)?),
        // A statement that isn't UTF-8, sent as ISO-8859-1 so its bytes cross unchanged.
        // With `sheet`, a workbook's sheet of that name.
        "decodeStatement" => encode(bank_csv::decode_latin1(&required::<String>(p, "latin1")?, optional::<String>(p, "sheet")?.as_deref())?),
        "importYnabFiles" => encode(ynab_files::import_files(
            &required::<Vec<ynab_files::ExportFile>>(p, "files")?,
            optional::<String>(p, "dateOrder")?.as_deref(),
            &optional::<String>(p, "currency")?.unwrap_or_else(|| "SAR".into()),
        )?),
        "loanProjection" => encode(loans::project_with(
            required(p, "balance")?,
            &required(p, "terms")?,
            &required::<String>(p, "start")?,
            optional(p, "extra")?.unwrap_or(0),
            optional(p, "lump")?.unwrap_or(0),
        )?),
        "loanPaymentByDate" => encode(loans::payment_by_date_with(
            required(p, "balance")?,
            &required(p, "terms")?,
            &required::<String>(p, "start")?,
            &required::<String>(p, "due")?,
            optional(p, "lump")?.unwrap_or(0),
        )?),
        // The budget a setup walkthrough's answers describe, in the engine's language. Nothing is
        // saved or assigned: the app creates it when the walkthrough gets there.
        "setupBudget" => encode(setup::build(&required(p, "answers")?)?),
        // That budget with what giving its money jobs in `month` would do (setup/open.rs), for the
        // walkthrough's fourth step, before there is a budget to read.
        "setupDraft" => {
            let budget = setup::build(&required(p, "answers")?)?;
            let plan = setup::open::plan(&budget, &required::<String>(p, "month")?)?;
            Ok(json!({"budget": budget, "plan": plan}))
        }
        // The schedule editor's "Then … and on.": the dates after `nextDate` (`count`, 3 when left
        // out, at most 24) by the engine's rule, from `anchorDate` (`nextDate` when left out).
        "scheduleDates" => {
            let next = required::<String>(p, "nextDate")?;
            let anchor = optional::<String>(p, "anchorDate")?.filter(|a| !a.is_empty()).unwrap_or_else(|| next.clone());
            let count = optional::<usize>(p, "count")?.unwrap_or(3).min(24);
            Ok(json!({"following": schedules::following(&next, &anchor, &required::<String>(p, "frequency")?, count)}))
        }
        // A read of the budget sent. A change is an edit's step (`edit_budget`), saved by the store.
        _ => {
            let budget = sent(budget)?;
            if commands::changes_budget(method) {
                return Err(format!("{method} changes the budget: send it as a step of edit_budget."));
            }
            commands::read(&budget, method, p)
        }
    }
}

/// Whether a reading of bank texts (`{messages, analysis}`, as `smsBatchPreview` takes it) has the
/// texts' own money (`sms_import::validate_amounts`): each item's written amount, and its amount in
/// `currency` (the budget's), are numbers one of its texts gives, written any way the engine reads
/// them ("1 249,00", Arabic-Indic digits…). An error names the item, in quotes: its payee, or its
/// texts' ids when it has none.
pub fn check_amounts(p: &Value, currency: &str) -> Result<(), String> {
    let messages: Vec<urbudget_core::sms_import::Message> = required(p, "messages")?;
    let analysis: urbudget_core::sms_import::Analysis = required(p, "analysis")?;
    let budget = domain::Budget { currency: currency.to_owned(), ..Default::default() };
    urbudget_core::sms_import::validate_amounts(&budget, &messages, &analysis).map_err(|(at, error)| {
        let Some(item) = at.and_then(|at| analysis.items.get(at)) else { return error };
        let name = item.transaction.as_ref().map(|t| t.payee.trim().to_owned()).filter(|p| !p.is_empty())
            .unwrap_or_else(|| item.source_ids.join(", "));
        format!("\"{name}\": {error}")
    })
}
