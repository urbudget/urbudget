//! The day a calculation is made on, and the local-calendar helpers every dated rule shares.
//!
//! A budget month (`viewMonth`) and the day the person is looking from (`asOfDate`) are different
//! things: January's budget can be viewed in December, and an installment due on the 20th is
//! overdue on the 21st whatever month is open. `CalculationContext` carries both, validated once.
//!
//! **How the context is threaded (contract for briefs 07 and 01).**
//! - Month accounting is unchanged: `engine::calculate_at(b, &ctx.view_month, &ctx.as_of_month)`
//!   gives the same summary as before. Day-aware reads (due lists, overdue, funding, Quick assign
//!   previews, Forecast, widgets, loan reads) take `&CalculationContext` and use `as_of_date`.
//!   Brief 07 owns those signatures.
//! - Older month-only callers keep month arithmetic: `CalculationContext::month_only` gives a
//!   context whose `has_day()` is false, and day rules (overdue, due now) must then report
//!   nothing rather than invent a day.
//! - Brief 01 puts `ctx.key()` (`"{viewMonth}|{asOfDate}"`) into cache keys and preview/approval
//!   fingerprints, and refuses to apply a preview when `ensure_current(ctx, device_today)` fails:
//!   the same day must be used on both sides of preview and apply, so crossing local midnight
//!   needs a refresh.
//! - A date is a local calendar day (`YYYY-MM-DD`) chosen by the device, never a UTC instant.
use crate::domain::{valid_date, valid_month};
use crate::t;
use chrono::{Datelike, Duration, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The month being shown and the local day it is shown on.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CalculationContext {
    /// The budget month being calculated or displayed, `YYYY-MM`.
    pub view_month: String,
    /// The month of `as_of_date`, `YYYY-MM`. Kept on the wire for month-only consumers.
    pub as_of_month: String,
    /// The device's local calendar day, `YYYY-MM-DD`. Empty only in a month-only context.
    pub as_of_date: String,
}

impl CalculationContext {
    /// A context for `view_month` seen on the local day `as_of_date`.
    pub fn new(view_month: &str, as_of_date: &str) -> Result<Self, String> {
        let context = Self {
            view_month: view_month.into(),
            as_of_month: as_of_date.get(..7).unwrap_or_default().into(),
            as_of_date: as_of_date.into(),
        };
        context.validate()?;
        Ok(context)
    }

    /// A context for callers that only know a month. Day rules must not fire for it.
    pub fn month_only(view_month: &str, as_of_month: &str) -> Result<Self, String> {
        if !valid_month(view_month) || !valid_month(as_of_month) {
            return Err(t!("Invalid calculation reference month."));
        }
        Ok(Self { view_month: view_month.into(), as_of_month: as_of_month.into(), as_of_date: String::new() })
    }

    /// Today's context on this device, viewing today's month.
    pub fn local_today() -> Self {
        let today = local_today();
        Self { view_month: today[..7].into(), as_of_month: today[..7].into(), as_of_date: today }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !valid_month(&self.view_month) || !valid_month(&self.as_of_month) {
            return Err(t!("Invalid calculation reference month."));
        }
        if self.as_of_date.is_empty() {
            return Ok(());
        }
        if !valid_date(&self.as_of_date) {
            return Err(t!("Choose valid dates."));
        }
        if self.as_of_date[..7] != self.as_of_month {
            return Err(t!("Invalid calculation reference month."));
        }
        Ok(())
    }

    /// Whether the caller supplied a day. Without one, nothing can be overdue or due now.
    pub fn has_day(&self) -> bool {
        !self.as_of_date.is_empty()
    }

    /// The as-of day, for a context that has one.
    pub fn today(&self) -> Result<NaiveDate, String> {
        parse_date(&self.as_of_date)
    }

    /// The first day after the as-of day: where unpaid and overdue outflows are projected.
    pub fn tomorrow(&self) -> Result<String, String> {
        Ok(next_day(self.today()?)?.to_string())
    }

    /// The cache and approval key part for this context.
    pub fn key(&self) -> String {
        format!("{}|{}", self.view_month, if self.has_day() { &self.as_of_date } else { &self.as_of_month })
    }

    /// Reads the context from command parameters: a `context` object, or the older separate
    /// `month` / `asOfMonth` / `asOfDate` (or `today`) fields. Missing pieces default to the
    /// as-of day's month and, only when `default_today` is given, to that day.
    pub fn from_params(params: &Value, default_today: Option<&str>) -> Result<Self, String> {
        if let Some(context) = params.get("context").filter(|v| !v.is_null()) {
            let context: Self = serde_json::from_value(context.clone())
                .map_err(|_| t!("Invalid calculation reference month."))?;
            context.validate()?;
            return Ok(context);
        }
        let text = |key: &str| params.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        let day = text("asOfDate").or_else(|| text("today")).or(default_today);
        match day {
            Some(day) => {
                if !valid_date(day) {
                    return Err(t!("Choose valid dates."));
                }
                let context = Self::new(text("month").or(text("viewMonth")).unwrap_or(&day[..7]), day)?;
                if text("asOfMonth").is_some_and(|m| m != context.as_of_month) {
                    return Err(t!("Invalid calculation reference month."));
                }
                Ok(context)
            }
            None => {
                let as_of = text("asOfMonth").ok_or_else(|| t!("Invalid calculation reference month."))?;
                Self::month_only(text("month").or(text("viewMonth")).unwrap_or(as_of), as_of)
            }
        }
    }
}

/// Refuses a preview made on a different day than the device's today (local midnight passed).
pub fn ensure_current(context: &CalculationContext, device_today: &str) -> Result<(), String> {
    if context.has_day() && context.as_of_date != device_today {
        return Err(t!("The date changed. Refresh the preview before applying it."));
    }
    Ok(())
}

/// The device's local calendar day.
pub fn local_today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// A canonical `YYYY-MM-DD` local day.
pub fn parse_date(value: &str) -> Result<NaiveDate, String> {
    if !valid_date(value) {
        return Err(t!("Choose valid dates."));
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| t!("Choose valid dates."))
}

/// The first day of a canonical `YYYY-MM` month.
pub fn parse_month(value: &str) -> Result<NaiveDate, String> {
    if !valid_month(value) {
        return Err(t!("Invalid calculation reference month."));
    }
    NaiveDate::from_ymd_opt(value[..4].parse().unwrap_or(0), value[5..7].parse().unwrap_or(0), 1)
        .ok_or_else(|| t!("Invalid calculation reference month."))
}

pub fn month_of(date: NaiveDate) -> String {
    date.format("%Y-%m").to_string()
}

/// The month (`YYYY-MM`) `by` months after `month`, or before when negative. None when `month`
/// doesn't read or the result is out of range.
pub fn shift_month(month: &str, by: i32) -> Option<String> {
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()?;
    let months = Months::new(by.unsigned_abs());
    let moved = if by < 0 { first.checked_sub_months(months) } else { first.checked_add_months(months) };
    moved.map(month_of)
}

/// The last day (`YYYY-MM-DD`) of `month`; None when it doesn't read.
pub fn last_day(month: &str) -> Option<String> {
    parse_month(month).ok().map(|first| month_end(first).to_string())
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap_year(year) => 29,
        _ => 28,
    }
}

/// The last day of `date`'s month.
pub fn month_end(date: NaiveDate) -> NaiveDate {
    date.with_day(days_in_month(date.year(), date.month())).unwrap_or(date)
}

pub fn next_day(date: NaiveDate) -> Result<NaiveDate, String> {
    date.checked_add_signed(Duration::days(1)).ok_or_else(|| t!("Date exceeds supported range"))
}

/// Day `day` (1–31) of the month that `first` falls in, clamped to that month's last day, as
/// schedule recurrence does: a 31st becomes February 28 (or 29) and March 31 again.
pub fn clamp_day(first: NaiveDate, day: u32) -> NaiveDate {
    let last = days_in_month(first.year(), first.month());
    first.with_day(day.clamp(1, last)).unwrap_or(first)
}

/// The `index`-th (zero-based) monthly date counted from `anchor`'s month, each clamped to `day`
/// independently. Index 0 is `anchor`'s own month. Restarting from a clamped date never loses
/// the original day: January 31 → February 28 → March 31.
pub fn monthly_date(anchor: NaiveDate, day: u32, index: u32) -> Result<NaiveDate, String> {
    let first = anchor
        .with_day(1)
        .and_then(|d| d.checked_add_months(Months::new(index)))
        .ok_or_else(|| t!("Date exceeds supported range"))?;
    let date = clamp_day(first, day);
    // Keep within the four-digit years every other date check accepts.
    if !valid_date(&date.to_string()) {
        return Err(t!("Date exceeds supported range"));
    }
    Ok(date)
}

/// How many whole months `date`'s month is after `anchor`'s month (negative before it).
pub fn months_between(anchor: NaiveDate, date: NaiveDate) -> i64 {
    (date.year() as i64 - anchor.year() as i64) * 12 + date.month() as i64 - anchor.month() as i64
}

/// Calendar days from `from` to `to` (negative when `to` is earlier).
pub fn days_between(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days()
}

/// Where an unentered occurrence lands in a projection seen on `today`: its own day when that is
/// still ahead, otherwise the first future day (`max(dueDate, tomorrow)`).
pub fn projection_date(due: NaiveDate, today: NaiveDate) -> Result<NaiveDate, String> {
    Ok(due.max(next_day(today)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(s: &str) -> NaiveDate {
        parse_date(s).unwrap()
    }

    #[test]
    fn a_context_carries_the_viewed_month_and_the_local_day_validated_once() {
        let context = CalculationContext::new("2027-01", "2026-12-30").unwrap();
        assert_eq!(context.as_of_month, "2026-12");
        assert_eq!(context.tomorrow().unwrap(), "2026-12-31");
        assert_eq!(context.key(), "2027-01|2026-12-30");
        assert_eq!(serde_json::to_value(&context).unwrap(),
            json!({"viewMonth":"2027-01","asOfMonth":"2026-12","asOfDate":"2026-12-30"}));
        for bad in [
            json!({"viewMonth":"2027-01","asOfMonth":"2027-01","asOfDate":"2026-12-30"}),
            json!({"viewMonth":"2027-1","asOfMonth":"2026-12","asOfDate":"2026-12-30"}),
            json!({"viewMonth":"2027-01","asOfMonth":"2026-12","asOfDate":"2026-12-32"}),
            json!({"viewMonth":"2027-01","asOfMonth":"2026-12","asOfDate":"2026-12-30","extra":1}),
        ] {
            assert!(CalculationContext::from_params(&json!({"context": bad}), None).is_err(), "{bad}");
        }
        // The older separate fields still read, and a month-only caller gets no day.
        let older = CalculationContext::from_params(&json!({"month":"2027-01","asOfMonth":"2027-01","today":"2027-01-20"}), None).unwrap();
        assert_eq!(older, CalculationContext::new("2027-01", "2027-01-20").unwrap());
        let month_only = CalculationContext::from_params(&json!({"month":"2027-02","asOfMonth":"2027-01"}), None).unwrap();
        assert!(!month_only.has_day());
        assert!(month_only.today().is_err());
        assert!(CalculationContext::from_params(&json!({"asOfMonth":"2027-02","today":"2027-01-20"}), None).is_err());
    }

    #[test]
    fn a_preview_from_yesterday_must_be_refreshed_after_local_midnight() {
        let context = CalculationContext::new("2027-01", "2027-01-31").unwrap();
        assert!(ensure_current(&context, "2027-01-31").is_ok());
        assert!(ensure_current(&context, "2027-02-01").unwrap_err().contains("date changed"));
        let month_only = CalculationContext::month_only("2027-01", "2027-01").unwrap();
        assert!(ensure_current(&month_only, "2027-02-01").is_ok());
    }

    #[test]
    fn monthly_dates_keep_the_original_day_through_short_months_and_leap_years() {
        let jan31 = d("2027-01-31");
        let dates: Vec<String> = (0..4).map(|i| monthly_date(jan31, 31, i).unwrap().to_string()).collect();
        assert_eq!(dates, ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"]);
        // Reopening from the clamped February date still gives March 31.
        assert_eq!(monthly_date(d("2027-02-28"), 31, 1).unwrap(), d("2027-03-31"));
        assert_eq!(monthly_date(d("2028-01-30"), 30, 1).unwrap(), d("2028-02-29"));
        assert_eq!(monthly_date(d("2100-01-29"), 29, 1).unwrap(), d("2100-02-28"), "2100 is not a leap year");
        assert_eq!(monthly_date(d("2000-01-29"), 29, 1).unwrap(), d("2000-02-29"), "2000 is");
        assert!(monthly_date(d("9999-12-01"), 1, 1).is_err());
        assert_eq!(month_end(d("2028-02-10")), d("2028-02-29"));
        assert_eq!(months_between(d("2026-12-30"), d("2027-01-01")), 1);
        assert_eq!(days_between(d("2026-12-31"), d("2027-01-01")), 1);
    }

    #[test]
    fn unpaid_outflows_project_to_the_first_future_day() {
        let today = d("2026-12-17");
        assert_eq!(projection_date(d("2026-12-01"), today).unwrap(), d("2026-12-18"));
        assert_eq!(projection_date(d("2026-12-17"), today).unwrap(), d("2026-12-18"));
        assert_eq!(projection_date(d("2026-12-18"), today).unwrap(), d("2026-12-18"));
        assert_eq!(projection_date(d("2027-01-01"), today).unwrap(), d("2027-01-01"));
        // Across a year end and a leap day.
        assert_eq!(projection_date(d("2027-12-01"), d("2027-12-31")).unwrap(), d("2028-01-01"));
        assert_eq!(projection_date(d("2028-02-01"), d("2028-02-28")).unwrap(), d("2028-02-29"));
    }
}
