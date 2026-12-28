use super::*;
use crate::commands;

const TODAY: &str = "2026-12-28";

fn budget(rows: &[(&str, &str, i64)]) -> Budget {
    let transactions: Vec<Value> = rows.iter().enumerate().map(|(i, (date, payee, amount))| json!({
        "id": format!("t{i}"), "accountId": "card", "date": date, "payee": payee, "memo": "", "amount": -amount,
        "status": "cleared", "splits": [{"amount": -amount, "categoryId": "fun"}]
    })).collect();
    serde_json::from_value(json!({"name": "Home", "currency": "USD", "schemaVersion": 3,
        "accounts": [{"id": "card", "name": "Card", "kind": "cash", "openingBalance": 0, "archived": false},
            {"id": "other", "name": "Other", "kind": "cash", "openingBalance": 0, "archived": false}],
        "categories": [{"id": "fun", "group": "Life", "name": "Fun", "target": 0}],
        "assignments": [], "transactions": transactions})).unwrap()
}
fn found(rows: &[(&str, &str, i64)]) -> Vec<Payment> { find(&budget(rows), TODAY).unwrap() }
fn brief(rows: &[(&str, &str, i64)]) -> Vec<(String, String, String, i64)> {
    found(rows).into_iter().map(|p| (p.payee, p.frequency, p.next_date, p.amount)).collect()
}
fn row(payee: &str, frequency: &str, next: &str, amount: i64) -> (String, String, String, i64) {
    (payee.into(), frequency.into(), next.into(), amount)
}

#[test]
fn a_subscription_is_found_on_its_usual_day_with_its_new_price() {
    let rows = [("2026-08-05", "Netflix", 1549), ("2026-09-05", "Netflix", 1549), ("2026-10-06", "Netflix", 1549), ("2026-11-05", "Netflix", 1799), ("2026-12-05", "Netflix 88213", 1799)];
    let p = &found(&rows)[0];
    assert_eq!((p.count, p.previous_amount, p.monthly, p.last_date.as_str()), (5, Some(1549), 1799, "2026-12-05"));
    assert_eq!((p.category_name.as_deref(), p.account_name.as_str(), p.transaction_id.as_str()), (Some("Fun"), "Card", "t4"));
    assert_eq!(brief(&rows), [row("Netflix 88213", "monthly", "2027-01-05", 1799)]);
    // An older change is no news.
    let old = [("2026-07-05", "Netflix", 1549), ("2026-08-05", "Netflix", 1549), ("2026-09-05", "Netflix", 1799), ("2026-10-05", "Netflix", 1799), ("2026-11-05", "Netflix", 1799), ("2026-12-05", "Netflix", 1799)];
    assert_eq!(found(&old)[0].previous_amount, None);
}
#[test]
fn every_pace_has_its_schedule() {
    assert_eq!(brief(&[("2026-12-04", "Class", 2000), ("2026-12-11", "Class", 2000), ("2026-12-18", "Class", 2000), ("2026-12-25", "Class", 2000)]), [row("Class", "weekly", "2027-01-01", 2000)]);
    assert_eq!(brief(&[("2026-11-13", "Cleaner", 6000), ("2026-11-27", "Cleaner", 6000), ("2026-12-11", "Cleaner", 6000), ("2026-12-25", "Cleaner", 6000)]), [row("Cleaner", "everyOtherWeek", "2027-01-08", 6000)]);
    assert_eq!(brief(&[("2026-05-15", "Water", 9000), ("2026-08-14", "Water", 9000), ("2026-11-15", "Water", 9000)]), [row("Water", "every3Months", "2027-02-15", 9000)]);
    let yearly = found(&[("2025-03-02", "Domain", 1200), ("2026-03-02", "Domain", 1200)]);
    assert_eq!((yearly[0].frequency.as_str(), yearly[0].next_date.as_str(), yearly[0].monthly), ("yearly", "2027-03-02", 100));
    // The last day of each month, whatever its length.
    assert_eq!(brief(&[("2026-08-31", "Rent", 90000), ("2026-09-30", "Rent", 90000), ("2026-10-31", "Rent", 90000), ("2026-11-30", "Rent", 90000)])[0].1, "monthly");
}
#[test]
fn one_paid_a_few_days_early_is_not_expected_again_at_once() {
    let rent = [("2026-10-01", "Rent", 90000), ("2026-11-01", "Rent", 90000), ("2026-12-01", "Rent", 90000), ("2026-12-30", "Rent", 90000)];
    let next = |today: &str| find(&budget(&rent), today).unwrap().into_iter().map(|p| (p.frequency, p.next_date)).collect::<Vec<_>>();
    assert_eq!(next("2026-12-31"), [("monthly".to_owned(), "2027-02-01".to_owned())]);
    // A few days late over the end of a month still belongs to the month before.
    assert_eq!(brief(&[("2026-08-30", "Rent", 90000), ("2026-09-30", "Rent", 90000), ("2026-10-30", "Rent", 90000), ("2026-12-02", "Rent", 90000)]), [row("Rent", "monthly", "2026-12-30", 90000)]);
}
#[test]
fn a_schedule_for_one_on_the_31st_goes_back_to_it_after_a_shorter_month() {
    let mut b = budget(&[("2026-10-31", "Rent", 90000), ("2026-11-30", "Rent", 90000), ("2026-12-31", "Rent", 90000), ("2027-01-31", "Rent", 90000)]);
    let p = find(&b, "2027-02-03").unwrap().remove(0);
    assert_eq!((p.next_date.as_str(), p.anchor_date.as_str()), ("2027-02-28", "2027-01-31"));
    assert_eq!(schedules::next(&p.next_date, &p.anchor_date, &p.frequency).unwrap().as_deref(), Some("2027-03-31"));
    b.transactions.retain(|t| t.date != "2026-10-31");
    let p = find(&b, "2027-03-03").unwrap().remove(0);
    assert_eq!((p.next_date.as_str(), p.anchor_date.as_str()), ("2027-03-31", "2027-03-31"));
}
#[test]
fn every_four_weeks_is_not_every_month() {
    let rows = [("2026-01-05", "Clinic", 4000), ("2026-02-02", "Clinic", 4000), ("2026-03-02", "Clinic", 4000), ("2026-03-30", "Clinic", 4000), ("2026-04-27", "Clinic", 4000)];
    let p = &find(&budget(&rows), "2026-04-28").unwrap()[0];
    assert_eq!((p.frequency.as_str(), p.next_date.as_str()), ("every4Weeks", "2026-05-25"));
    // The same day each month is monthly, whatever February does to its length.
    let rows = [("2026-01-15", "Clinic", 4000), ("2026-02-15", "Clinic", 4000), ("2026-03-15", "Clinic", 4000), ("2026-04-15", "Clinic", 4000)];
    assert_eq!(find(&budget(&rows), "2026-04-28").unwrap()[0].frequency, "monthly");
}
#[test]
fn a_bill_that_varies_is_found_and_everyday_shopping_is_not() {
    let power = [("2026-09-12", "Power Co", 8412), ("2026-10-12", "Power Co", 9120), ("2026-11-13", "Power Co", 7055), ("2026-12-12", "Power Co", 11040)];
    assert_eq!(brief(&power), [row("Power Co", "monthly", "2027-01-12", 11040)]);
    assert_eq!(brief(&power[1..]), [], "three amounts that differ prove nothing");
    // Weekly groceries, and a restaurant now and then.
    assert_eq!(brief(&[("2026-12-04", "Market", 5120), ("2026-12-11", "Market", 4830), ("2026-12-18", "Market", 6011), ("2026-12-25", "Market", 3999)]), []);
    assert_eq!(brief(&[("2026-08-02", "Diner", 2100), ("2026-09-19", "Diner", 2100), ("2026-10-08", "Diner", 2100), ("2026-12-11", "Diner", 2100)]), []);
    // A subscription at a shop, among other purchases there.
    let shop = [("2026-09-03", "Shop", 1499), ("2026-09-20", "Shop", 3250), ("2026-10-03", "Shop", 1499), ("2026-10-11", "Shop", 799), ("2026-11-03", "Shop", 1499), ("2026-11-27", "Shop", 12000), ("2026-12-03", "Shop", 1499), ("2026-12-20", "Shop", 4500)];
    assert_eq!(brief(&shop), [row("Shop", "monthly", "2027-01-03", 1499)]);
}
#[test]
fn what_stopped_is_scheduled_or_was_put_away_is_left_out() {
    let rows = [("2026-07-05", "Gym", 3000), ("2026-08-05", "Gym", 3000), ("2026-09-05", "Gym", 3000)];
    assert_eq!(brief(&rows), [], "nothing since September");
    let rows = [("2026-10-05", "Gym", 3000), ("2026-11-05", "Gym", 3000), ("2026-12-05", "Gym", 3000)];
    let mut b = budget(&rows);
    let read = |b: &Budget, dismissed: Value| commands::read(b, "repeatingPayments", &json!({"today": TODAY, "dismissed": dismissed})).unwrap();
    let all = read(&b, json!([]));
    assert_eq!((&all["found"][0]["frequency"], &all["monthlyTotal"]), (&json!("monthly"), &json!(3000)));
    let key = all["found"][0]["key"].clone();
    assert_eq!(read(&b, json!([key])), json!({"found": [], "monthlyTotal": 0}));
    // By its payee, or by its money and day under another name; from another account it's another payment.
    let schedule = |payee: &str, account: &str| json!([{"id": "s", "nextDate": "2027-01-05", "anchorDate": "2027-01-05", "frequency": "monthly",
        "transaction": {"id": "s-t", "date": "2027-01-05", "accountId": account, "payee": payee, "memo": "", "amount": -3000, "status": "uncleared", "splits": [{"amount": -3000, "categoryId": "fun"}]}}]);
    for (payee, account, left) in [("GYM", "other", 0), ("Fitness membership", "card", 0), ("Fitness membership", "other", 1)] {
        b.extra.insert("schedules".into(), schedule(payee, account));
        assert_eq!(read(&b, json!([]))["found"].as_array().unwrap().len(), left, "{payee} {account}");
    }
    // What a schedule entered was somebody's decision already, deleted since or not.
    let mut b = budget(&rows);
    for t in &mut b.transactions { t.extra.insert("scheduleId".into(), json!("gone")); }
    assert_eq!(find(&b, TODAY).unwrap(), []);
}
#[test]
fn two_from_one_shop_are_told_apart() {
    let rows: Vec<(&str, &str, i64)> = ["2026-10-09", "2026-11-09", "2026-12-09"].into_iter().map(|d| (d, "Apple", 299))
        .chain(["2026-10-21", "2026-11-21", "2026-12-21"].into_iter().map(|d| (d, "Apple", 1099))).collect();
    let both = found(&rows);
    assert_eq!(both.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["card|apple|monthly|1099", "card|apple|monthly"]);
    // One put away stays away when a second starts beside it.
    let first = &found(&rows[..3])[0];
    assert_eq!(first.key, "card|apple|monthly");
}
#[test]
fn a_new_schedule_from_one_is_accepted_and_takes_it_off_the_list() {
    let b = budget(&[("2026-10-05", "Gym", 3000), ("2026-11-05", "Gym", 3000), ("2026-12-05", "Gym", 3000)]);
    let p = &find(&b, TODAY).unwrap()[0];
    let schedule = json!({"id": "s", "nextDate": p.next_date, "anchorDate": p.next_date, "frequency": p.frequency,
        "transaction": {"id": "s-t", "date": p.next_date, "accountId": p.account_id, "payee": p.payee, "memo": "", "amount": -p.amount, "status": "uncleared", "splits": [{"amount": -p.amount, "categoryId": p.category_id}]}});
    let b = commands::apply(b.clone(), "workflow", &json!({"action": {"type": "saveSchedule", "schedule": schedule}})).unwrap().budget;
    assert_eq!(find(&b, TODAY).unwrap(), []);
}
