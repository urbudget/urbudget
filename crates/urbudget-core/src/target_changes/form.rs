//! The target editors' form, and the goal it saves: built once here for the three apps.
//!
//! Each app's target editor (the desktop's `TargetFields.tsx` and `targetChanges.ts`, the iPhone's
//! `TargetTiming`, Android's `TargetGoal.kt`) used to build the YNAB-style goal itself. An editor
//! now sends its [`Form`]: its fields as they opened and as they are now, the amount, the month
//! shown, the change's month and the snooze switch. [`goal`] turns it, over the stored version it
//! edits ([`stored`]), into the goal to save, or none: a plain amount each month stays one.
//!
//! The form goes wherever an app sent a goal ([`expand`], [`draft`]):
//! - `setTarget` and `setTargetChange` take `form` in place of `target` and `goal` (and a change's
//!   `from`, which the form carries). `goal` still works as before.
//! - The `forecastTreatment` read takes `form` in place of `draft`.
//!
//! `shared/fixtures/target-form.json` holds cases (a category, a form, the goal or the error) that
//! the engine replays here and each app can run its wiring against.
//!
//! The version a form edits is read here, not taken from the app ([`stored`]): the category's own
//! target (`from` null), the change from `from` as `changes` reads it (none once it's gone), or for
//! a new change the version in effect in the month shown, which is what every editor copies into a
//! new change, less its snooze (that month's, not the change's). The fields as the editor opened
//! (`opened`) are the app's, since it showed them; left out, they're the ones [`Fields::opening`]
//! reads from that stored version, as the iPhone's editor does.
use super::{changes, for_month};

/// What a target editor shows around its fields: month limits, refusals, words, changes ahead.
mod editor;
pub use editor::{kind_words, words};
use crate::domain::{valid_date, valid_month, Budget, Category, MAX_AMOUNT};
use crate::forecast_treatment::Draft;
use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The behaviours an editor offers: "set" (set aside) and "refill" are a NEED; "MF" and "DEBT" an
/// imported or loan-made target keeps.
const BEHAVIOURS: [&str; 6] = ["set", "refill", "TB", "TBD", "MF", "DEBT"];

/// A target editor's fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fields {
    /// "set" or "refill" (a NEED), "TB" (a balance), "TBD" (a balance by a date), or an imported
    /// "MF" or "DEBT".
    pub behaviour: String,
    /// `goal_cadence`: 0 once by a date, 1 monthly, 2 weekly, 3–12 every 2–11 months, 13 yearly,
    /// 14 every two years.
    #[serde(default = "one")]
    pub cadence: i64,
    /// Every how many months, weeks or years (`goal_cadence_frequency`), for the cadences that show
    /// it (1, 2 and 13). Absent or null: 1, as a field left blank.
    #[serde(default)]
    pub interval: Option<i64>,
    /// A weekly target's day, 0 Sunday to 6 Saturday.
    #[serde(default)]
    pub weekday: i64,
    /// A plain monthly target's day of the month, 1–31; 0 for none, when it's due on the last day.
    #[serde(default)]
    pub month_day: i64,
    /// The date it's due by (once, or first), `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// The month the category's own target starts, `YYYY-MM`. A change starts in its own month, and
    /// a balance (TB) has no Start field, so neither reads it. Absent: as it opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

fn one() -> i64 {
    1
}

/// What a target editor sends when it saves or previews.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Form {
    /// The fields as they are now.
    pub fields: Fields,
    /// The fields as the editor opened. Absent: [`Fields::opening`] of the stored version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened: Option<Fields>,
    /// The amount, in cents as every amount (`goal_target`, in YNAB's thousandths, is ten times it).
    pub amount: i64,
    /// The month shown, `YYYY-MM`: a new target starts in it, a snooze is for it, and a new change
    /// copies the version in effect in it.
    pub month: String,
    /// The change's month, `YYYY-MM`; null for the category's own target.
    #[serde(default)]
    pub from: Option<String>,
    /// A new change from `from` (Change from a later month…), not one already there.
    #[serde(default)]
    pub new_change: bool,
    /// The snooze switch ("Snooze this month"); absent where the form has none.
    #[serde(default)]
    pub snoozed: Option<bool>,
}

/// The version a form edits, as stored: its goal (none for a plain amount each month) and amount.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stored {
    pub goal: Option<Map<String, Value>>,
    pub target: i64,
}

/// Why a form can't be saved. [`FormError::code`] is the shared fixture's name for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormError {
    /// The month shown, the change's month or the start isn't a month.
    Month,
    /// The amount is below zero.
    Amount,
    /// The amount is more than an amount can be.
    AmountTooLarge,
    /// A repeating target's interval isn't 1 to 100.
    Interval,
    /// A need due by a date has none, or not a real one.
    DueDate,
    /// A balance by a date has none, or not a real one.
    ReachBy,
    /// A target due once falls due before the month it starts, so it would never ask for anything.
    DueBeforeStart,
    /// The goal would have a field the calculator can't read (a weekday past Saturday, a day past
    /// the 31st, a cadence past 14, an unknown behaviour).
    Field(&'static str),
}

impl FormError {
    pub fn code(self) -> String {
        match self {
            FormError::Month => "month".into(),
            FormError::Amount => "amount".into(),
            FormError::AmountTooLarge => "amountTooLarge".into(),
            FormError::Interval => "interval".into(),
            FormError::DueDate => "dueDate".into(),
            FormError::ReachBy => "reachBy".into(),
            FormError::DueBeforeStart => "dueBeforeStart".into(),
            FormError::Field(field) => format!("field:{field}"),
        }
    }

    /// In words, for the category `c` the form edits.
    pub fn message(self, c: &Category) -> String {
        match self {
            FormError::Month => t!("Choose a valid month."),
            FormError::Amount => t!("Enter a positive amount."),
            FormError::AmountTooLarge => t!("Amount too large"),
            FormError::Interval => t!("Choose an interval from 1 to 100."),
            FormError::DueDate => t!("Choose a due date."),
            FormError::ReachBy => t!("Choose a date to reach it by."),
            FormError::DueBeforeStart => t!("A target due once can't be due before the month it starts."),
            FormError::Field(field) => t!("Category “{name}” ({id}) has invalid target field {field}.", name = c.name, id = c.id, field),
        }
    }
}

/// A goal's text field, when it has one that isn't empty.
fn text<'a>(goal: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    goal.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A goal's due date as the engine reads it (targets.rs `Goal::due`): `goal_target_date`, else the
/// older `goal_target_month` YNAB's imports carry, a month read as its 1st.
fn due_of(goal: &Map<String, Value>) -> Option<String> {
    let due = text(goal, "goal_target_date").or_else(|| text(goal, "goal_target_month"))?;
    Some(if valid_month(due) { format!("{due}-01") } else { due.chars().take(10).collect() })
}

/// The month a goal says it starts in (its `goal_creation_month`), when it says one.
fn start_of(goal: &Map<String, Value>) -> Option<&str> {
    text(goal, "goal_creation_month").and_then(|s| s.get(..7)).filter(|m| valid_month(m))
}

/// A goal's kind: without one, a Monthly savings builder, as the engine reads it.
fn kind_of(goal: &Map<String, Value>) -> &str {
    text(goal, "goal_type").unwrap_or("MF")
}

impl Fields {
    /// The goal kind they save: set aside and refill are both a NEED.
    pub fn kind(&self) -> &str {
        match self.behaviour.as_str() {
            "set" | "refill" => "NEED",
            other => other,
        }
    }

    fn every(&self) -> i64 {
        self.interval.unwrap_or(1)
    }

    /// They need a date: a balance by a date, or a need due once or not every month.
    pub fn dated(&self) -> bool {
        match self.kind() {
            "TBD" => true,
            "NEED" => self.cadence != 2 && (self.cadence != 1 || self.every() != 1),
            _ => false,
        }
    }

    /// An empty date or start is none.
    fn cleaned(mut self) -> Self {
        self.due = self.due.filter(|d| !d.is_empty());
        self.start = self.start.filter(|s| !s.is_empty());
        self
    }

    /// The fields as an editor opens on `goal` (none for a plain amount each month) in `month`, the
    /// month shown, for the category's own target (`from` null) or a change from `from`: as the
    /// engine reads the goal. A target without a start starts in the month shown; without a date,
    /// it's due on the 28th of the later of the month shown and the month it starts in.
    pub fn opening(goal: Option<&Map<String, Value>>, month: &str, from: Option<&str>) -> Fields {
        let start = goal.and_then(start_of).unwrap_or(month).to_owned();
        let due = goal.and_then(due_of)
            .unwrap_or_else(|| format!("{}-28", std::cmp::max(month, from.unwrap_or(start.as_str()))));
        let Some(g) = goal else {
            return Fields { behaviour: "set".into(), cadence: 1, interval: Some(1), weekday: 0, month_day: 0, due: Some(due), start: Some(start) };
        };
        let kind = kind_of(g);
        let behaviour = match kind {
            "NEED" if g.get("goal_needs_whole_amount").and_then(Value::as_bool) == Some(false) => "refill",
            "NEED" => "set",
            other => other,
        };
        let cadence = g.get("goal_cadence").and_then(Value::as_i64).unwrap_or(1);
        let day = g.get("goal_day").filter(|d| !d.is_null());
        Fields {
            behaviour: behaviour.into(),
            cadence,
            // As targets.rs reads it: none or 0 is every one.
            interval: Some(g.get("goal_cadence_frequency").and_then(Value::as_i64).unwrap_or(1).clamp(1, 100)),
            // A weekly target's day is a weekday, Sunday when it has none; a monthly one's is a day of
            // the month (a day 0 is read as the 1st, as targets.rs `due_date` reads it).
            weekday: if cadence == 2 { day.and_then(Value::as_i64).unwrap_or(0).clamp(0, 6) } else { 0 },
            month_day: if cadence == 1 { day.map_or(0, |d| d.as_i64().unwrap_or(1).clamp(1, 31)) } else { 0 },
            due: Some(due),
            start: Some(start),
        }
    }

    /// Whether they keep `opened`'s timing: the same kind, the same start (the category's own
    /// target's, `base`; a balance has none), and whatever of cadence, interval, day and date the
    /// kind and cadence show.
    fn keeps_timing(&self, opened: &Fields, base: bool) -> bool {
        let kind = self.kind();
        if kind != opened.kind() || (base && kind != "TB" && self.start != opened.start) {
            return false;
        }
        match kind {
            "NEED" => {
                if self.cadence != opened.cadence || ([1, 2, 13].contains(&self.cadence) && self.every() != opened.every()) {
                    return false;
                }
                if self.cadence == 2 {
                    self.weekday == opened.weekday
                } else if self.cadence == 1 && self.every() == 1 {
                    self.month_day == opened.month_day
                } else {
                    self.due == opened.due
                }
            }
            "TBD" => self.due == opened.due,
            _ => true,
        }
    }
}

/// The version `form` edits in `c`, as stored: the category's own target (`from` null), the change
/// from `from` as [`changes`] reads it (none and 0 once it's gone, as a new one), or for a new change
/// the version in effect in the month shown, less its snooze, which was that month's.
pub fn stored(c: &Category, form: &Form) -> Stored {
    let object = |goal: Option<&Value>| goal.and_then(Value::as_object).cloned();
    match form.from.as_deref() {
        None => Stored { goal: object(c.extra.get("goal")), target: c.target },
        Some(from) if !form.new_change => changes(c).into_iter().find(|change| change.from == from)
            .map_or_else(Stored::default, |change| Stored { goal: object(change.goal.as_ref()), target: change.target }),
        Some(_) => {
            let version = for_month(c, &form.month);
            let mut goal = object(version.extra.get("goal"));
            if let Some(goal) = goal.as_mut() {
                goal.remove("goal_snoozed_at");
            }
            Stored { goal, target: version.target }
        }
    }
}

/// The goal a target editor saves from `form` over `stored`, the version it edits; `None` when a
/// plain amount each month stays one.
///
/// What the person didn't change stays as stored: with the kind and its timing as they opened (how
/// often, the weekday, the day or date, the category's own start), the goal is the stored one with
/// the new amount (a weekly target's creation day and anchor, which set its weeks, an imported
/// first due month, provider fields). A changed timing is written from the fields, and a changed
/// kind starts a goal afresh (`setTarget` keeps the provider fields of the one it replaces).
///
/// Where the apps differed, one behaviour each (Android and the iPhone agreed on the rest, and the
/// desktop's per-field edits come to the same):
/// - A plain amount each month stays plain (no goal) while the behaviour, timing and start are as
///   they opened and it isn't snoozed: Android and iPhone. The desktop made a goal once any field
///   was touched, even back to what it was.
/// - A goal without `goal_type` is a Monthly savings builder ("MF"), as the engine reads it:
///   Android's. The iPhone opened it as Set aside, so an amount-only edit turned it into a NEED.
/// - Timing is kept only when the stored goal has the date the fields need: iPhone's. Android kept
///   an undated "by a date" goal undated though its field showed a date.
/// - The interval counts only for the cadences that show it (monthly, weekly, yearly): iPhone's.
///   Out of 1–100 there it's refused ("Choose an interval from 1 to 100.", Android's words; the
///   iPhone's stepper couldn't leave it); for the other cadences it's written as the engine reads it.
/// - `goal_needs_whole_amount` is written only when it changes in meaning (a null stored one reads as
///   set aside): iPhone's. Android wrote it on every save.
/// - Snooze switch off: a snooze the goal had becomes null, and none stays none: iPhone's. Android
///   and the desktop wrote null either way.
/// - A new date for a balance by a date drops an imported `goal_target_month`: Android's. The iPhone
///   left it behind the new `goal_target_date`, which the engine reads first.
/// - A balance (TB) has no Start field, so its start is the stored one (or the month shown for a new
///   one), never a Starts moved before switching to it: Android's (H-19). The iPhone and the desktop
///   saved that hidden start.
/// - A new change's every-so-many weeks go on from where the version it copies counted them
///   (`goal_target_date` the 1st of that version's start) only when it has no real date there:
///   iPhone's, as targets.rs `weekly_anchor` reads one. Android skipped a stored month there.
/// - A missing or invalid date is refused in words ("Choose a due date.", "Choose a date to reach it
///   by."): iPhone's. Android threw a parse error.
/// - Read from the stored goal as the engine reads it ([`Fields::opening`]): an interval of 0 is 1
///   and a monthly day 0 is the 1st (iPhone's; Android kept 0, the last day), and the default date
///   is the 28th of the later of the month shown and the change's month (iPhone's; Android's was the
///   change's month).
pub fn goal(stored: &Stored, form: &Form) -> Result<Option<Value>, FormError> {
    let month = form.month.as_str();
    let from = form.from.as_deref();
    if !valid_month(month) || from.is_some_and(|from| !valid_month(from)) {
        return Err(FormError::Month);
    }
    if form.amount < 0 {
        return Err(FormError::Amount);
    }
    if form.amount > MAX_AMOUNT {
        return Err(FormError::AmountTooLarge);
    }
    let fields = form.fields.clone().cleaned();
    if !BEHAVIOURS.contains(&fields.behaviour.as_str()) {
        return Err(FormError::Field("goal_type"));
    }
    let existing = stored.goal.as_ref();
    let read = Fields::opening(existing, month, from);
    let mut opened = form.opened.clone().map(Fields::cleaned).unwrap_or_else(|| read.clone());
    if opened.start.is_none() {
        opened.start = read.start;
    }
    let fields = Fields { start: fields.start.or_else(|| opened.start.clone()), ..fields };
    let base = from.is_none();
    let keeps = fields.keeps_timing(&opened, base);
    // The fields a plain amount opens with are a new target's: saved as they are (its amount may
    // change), it stays a plain amount, without a goal.
    if existing.is_none() && stored.target > 0 && form.snoozed != Some(true) && fields.behaviour == opened.behaviour && keeps {
        return Ok(None);
    }
    let kind = fields.kind();
    let same_kind = existing.is_some_and(|g| kind_of(g) == kind);
    // The goal's own timing stays while the fields keep it, and it has the date they show.
    let kept = same_kind && keeps && (!fields.dated() || existing.and_then(due_of).is_some());
    let mut goal = match existing {
        Some(g) if same_kind => g.clone(),
        _ => Map::new(),
    };
    goal.insert("goal_type".into(), json!(kind));
    goal.insert("goal_target".into(), json!(form.amount * 10));
    let stored_start = existing.and_then(|g| text(g, "goal_creation_month"));
    match from {
        // A change counts from its own month, as `set` sets it too.
        Some(from) => {
            goal.insert("goal_creation_month".into(), json!(format!("{from}-01")));
        }
        // A balance has no Start field: one from another kind keeps that one's start, and a new
        // one starts in the month shown.
        None if kind == "TB" => {
            if !same_kind {
                goal.insert("goal_creation_month".into(), json!(stored_start.map_or_else(|| format!("{month}-01"), str::to_owned)));
            }
        }
        // Another kind, or another start month: a start that's kept keeps its stored date, day and
        // all (a weekly target counts from its creation day in its first month); a moved one is the
        // 1st of its month, and a new target starts in the month shown (its Start opens on it).
        None => {
            let moved = fields.start != opened.start;
            if !same_kind || moved {
                let start = fields.start.as_deref().unwrap_or(month);
                if !valid_month(start) {
                    return Err(FormError::Month);
                }
                let created = match stored_start {
                    Some(created) if !moved && created.starts_with(start) => created.to_owned(),
                    _ => format!("{start}-01"),
                };
                goal.insert("goal_creation_month".into(), json!(created));
            }
        }
    }
    if kind == "NEED" {
        let whole = fields.behaviour == "set";
        if !kept || goal.get("goal_needs_whole_amount").and_then(Value::as_bool).unwrap_or(true) != whole {
            goal.insert("goal_needs_whole_amount".into(), json!(whole));
        }
        if !kept {
            let cadence = fields.cadence;
            let every = if [1, 2, 13].contains(&cadence) {
                if !(1..=100).contains(&fields.every()) {
                    return Err(FormError::Interval);
                }
                fields.every()
            } else {
                fields.every().clamp(1, 100)
            };
            goal.insert("goal_cadence".into(), json!(cadence));
            goal.insert("goal_cadence_frequency".into(), json!(every));
            if cadence == 2 {
                if !(0..=6).contains(&fields.weekday) {
                    return Err(FormError::Field("goal_day"));
                }
                goal.insert("goal_day".into(), json!(fields.weekday));
                goal.remove("goal_target_date");
                goal.remove("goal_target_month");
            } else if fields.dated() {
                let due = fields.due.as_deref().filter(|d| valid_date(d)).ok_or(FormError::DueDate)?;
                goal.insert("goal_target_date".into(), json!(due));
                goal.remove("goal_target_month");
                goal.remove("goal_day");
            } else {
                // A plain monthly target has no date field. One that already was keeps the first due
                // date a YNAB import gave it (the engine spreads its first amount up to then); one
                // that becomes one loses the date it had, which would spread it.
                let was_monthly = existing.is_some_and(|g| {
                    kind_of(g) == "NEED"
                        && g.get("goal_cadence").and_then(Value::as_i64).unwrap_or(1) == 1
                        && g.get("goal_cadence_frequency").and_then(Value::as_i64).unwrap_or(1).clamp(1, 100) == 1
                });
                if !was_monthly {
                    goal.remove("goal_target_date");
                    goal.remove("goal_target_month");
                }
                if fields.month_day == 0 {
                    goal.remove("goal_day");
                } else {
                    goal.insert("goal_day".into(), json!(fields.month_day));
                }
            }
        } else if from.is_some() && form.new_change && fields.cadence == 2 && fields.every() > 1
            && !text(&goal, "goal_target_date").is_some_and(valid_date)
        {
            // Every second week (or third…) counts from the first of the month it started
            // (targets.rs `weekly_anchor`). A new change starts in its own month, so it says where
            // the weeks of the version it copies counted from, and they go on.
            if let Some(started) = existing.and_then(start_of) {
                goal.insert("goal_target_date".into(), json!(format!("{started}-01")));
            }
        }
    } else if kind == "TBD" && !kept {
        let due = fields.due.as_deref().filter(|d| valid_date(d)).ok_or(FormError::ReachBy)?;
        goal.insert("goal_target_date".into(), json!(due));
        goal.remove("goal_target_month");
    }
    match form.snoozed {
        Some(true) => {
            goal.insert("goal_snoozed_at".into(), json!(format!("{month}-01")));
        }
        Some(false) if goal.contains_key("goal_snoozed_at") => {
            goal.insert("goal_snoozed_at".into(), Value::Null);
        }
        _ => {}
    }
    // Due once (a balance by a date, or a need once by a date), it can't be due before the month it
    // starts: it would never ask for anything. Due in that month is fine, whatever the day.
    let once = kind == "TBD" || (kind == "NEED" && goal.get("goal_cadence").and_then(Value::as_i64) == Some(0));
    if once {
        let due = due_of(&goal);
        let due_month = due.as_deref().and_then(|d| d.get(..7)).filter(|m| valid_month(m));
        if let (Some(due), Some(starts)) = (due_month, from.or_else(|| start_of(&goal))) {
            if due < starts {
                return Err(FormError::DueBeforeStart);
            }
        }
    }
    crate::targets::check_goal(&goal).map_err(|(field, _)| FormError::Field(field))?;
    Ok(Some(Value::Object(goal)))
}

/// [`goal`] for the version `form` edits in `c`, refused in words.
pub fn goal_for(c: &Category, form: &Form) -> Result<Option<Value>, String> {
    goal(&stored(c, form), form).map_err(|e| e.message(c))
}

fn parse(form: &Value) -> Result<Form, String> {
    serde_json::from_value(form.clone()).map_err(|error| format!("Invalid form: {error}"))
}

fn category<'a>(b: &'a Budget, id: &str) -> Result<&'a Category, String> {
    b.categories.iter().find(|c| c.id == id).ok_or_else(|| t!("Category not found."))
}

/// The `targetFields` read (`{categoryId?, month, from?, newChange?, newCategory?}`): the fields and
/// amount a target editor opens on for the version it edits ([`stored`]), as the engine reads its
/// goal ([`Fields::opening`]), and `snoozed`, the snooze switch as it opens (the version's goal is
/// snoozed in `month`, as targets.rs reads a snooze), so the apps fill their editors without a
/// reading of their own: `{fields, amount, snoozed}`, with the months the editor's Starts and From
/// can take, the target in words and the changes ahead (editor.rs `extras`).
///
/// A new category's dialog has no category yet: with no `categoryId` (or null), or `newCategory`
/// true, the editor opens on a new target, `Fields::opening(None, month, from)`, amount 0, not
/// snoozed. A `categoryId` that isn't in the budget is still "Category not found.".
pub fn opening_read(b: &Budget, params: &Value) -> Result<Value, String> {
    let month = params["month"].as_str().filter(|m| valid_month(m)).ok_or_else(|| t!("Choose a valid month."))?;
    let from = params["from"].as_str();
    if from.is_some_and(|from| !valid_month(from)) {
        return Err(t!("Choose a valid month."));
    }
    let id = params.get("categoryId").filter(|id| !id.is_null());
    let new_change = params["newChange"].as_bool().unwrap_or(false);
    let with_extras = |mut out: Value, c: Option<&Category>, goal: Option<&Map<String, Value>>| {
        if let Some(fields) = out.as_object_mut() {
            fields.extend(editor::extras(b, c, month, from, new_change, goal));
        }
        out
    };
    if id.is_none() || params["newCategory"].as_bool() == Some(true) {
        return Ok(with_extras(json!({ "fields": Fields::opening(None, month, from), "amount": 0, "snoozed": false }), None, None));
    }
    let c = category(b, id.and_then(Value::as_str).unwrap_or_default())?;
    let probe = Form {
        fields: Fields::opening(None, month, from),
        opened: None,
        amount: 0,
        month: month.into(),
        from: from.map(str::to_owned),
        new_change,
        snoozed: None,
    };
    let version = stored(c, &probe);
    let snoozed = version.goal.as_ref().and_then(|g| g.get("goal_snoozed_at")).and_then(Value::as_str)
        .is_some_and(|at| at.starts_with(month));
    let out = json!({ "fields": Fields::opening(version.goal.as_ref(), month, from), "amount": version.target, "snoozed": snoozed });
    Ok(with_extras(out, Some(c), version.goal.as_ref()))
}

/// The `forecastTreatment` read's draft from a target editor's `form`: the target it saves. A form
/// with no amount yet, or one it can't save yet (no due date chosen, say), has none, so the read is
/// of the saved target, as the apps' editors previewed it.
pub fn draft(b: &Budget, category_id: &str, form: &Value) -> Result<Option<Draft>, String> {
    let c = category(b, category_id)?;
    let form = parse(form)?;
    if form.amount <= 0 {
        return Ok(None);
    }
    Ok(goal(&stored(c, &form), &form).ok().map(|goal| Draft { target: form.amount, goal }))
}

/// `action` (`setTarget`'s, or `setTargetChange`'s for a `change`) with what its `form` saves in
/// place of its `target`, `goal` and, for a change, `from`; `None` when it has no form, and its
/// `goal` is the one to save. A `target` or `from` it also says must be the form's.
pub(crate) fn expand(c: &Category, action: &Value, change: bool) -> Result<Option<Value>, String> {
    let Some(raw) = action.get("form").filter(|f| !f.is_null()) else { return Ok(None) };
    let mut form = parse(raw)?;
    let mut out = action.clone();
    let named = action.get("from").and_then(Value::as_str);
    if change {
        match (named, form.from.as_deref()) {
            (Some(named), Some(from)) if named != from => return Err(format!("Invalid form: it's for the change from {from}, not {named}.")),
            (None, None) => return Err(t!("Choose a valid month.")),
            _ => {}
        }
        if form.from.is_none() {
            form.from = named.map(str::to_owned);
        }
        out["from"] = json!(form.from);
    } else if form.from.is_some() {
        return Err("Invalid form: a change's form goes with setTargetChange.".into());
    }
    if action.get("target").is_some_and(|target| !target.is_null() && target.as_i64() != Some(form.amount)) {
        return Err("Invalid form: its amount isn't the action's target.".into());
    }
    out["target"] = json!(form.amount);
    out["goal"] = goal_for(c, &form)?.unwrap_or(Value::Null);
    if let Some(fields) = out.as_object_mut() {
        fields.remove("form");
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests;
