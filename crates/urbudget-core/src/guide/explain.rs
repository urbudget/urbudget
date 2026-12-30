//! "How it adds up": a number on Budget, worked out with the budget's own figures, then what
//! it means and what to do (docs/plans/learn-the-method-2.md, part 1). The lines always add up
//! to the number the page shows, to the cent.
use serde::{Deserialize, Serialize};

use super::{action, Phrase, TipAction};
use crate::calendar::CalculationContext;
use crate::domain::{Budget, Category, Summary};
use crate::engine;
use crate::funding::{EffectiveTarget, Review};
use crate::i18n::tr;
use crate::t;

/// What to explain: Unassigned, or one category's Available.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Subject {
    Unassigned,
    Category { id: String },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explanation {
    pub title: String,
    /// The terms of the sum, in order, each signed as it counts.
    pub lines: Vec<Line>,
    /// What they add up to: the number the page shows.
    pub total: Line,
    /// What it means, a sentence each, with `{amount}`-style placeholders (see `Phrase`).
    pub says: Vec<Phrase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<TipAction>,
    /// The lesson that explains it.
    pub lesson: &'static str,
    /// The category the action is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub label: String,
    pub amount: i64,
}

fn line(label: impl Into<String>, amount: i64) -> Line {
    Line { label: label.into(), amount }
}

/// Explains `subject` in the context's viewed month, seen on its as-of day: the same day funding,
/// loans and occurrences use, so the sum matches the page (search plan 4.1).
pub fn explain(budget: &Budget, context: &CalculationContext, subject: &Subject) -> Result<Explanation, String> {
    context.validate()?;
    let month = context.view_month.as_str();
    let summary = engine::calculate_in(budget, month, context)?;
    explained(budget, &summary, subject)
}

fn explained(budget: &Budget, summary: &Summary, subject: &Subject) -> Result<Explanation, String> {
    match subject {
        Subject::Unassigned => Ok(unassigned(summary)),
        Subject::Category { id } => {
            let category = budget.categories.iter().find(|c| &c.id == id).ok_or_else(|| t!("Category not found."))?;
            let row = summary.categories.iter().find(|c| &c.id == id).ok_or_else(|| t!("Category not found."))?;
            Ok(match category.payment_account() {
                Some(card) => payment(budget, summary, category, row, card),
                None => spending(category, row),
            })
        }
    }
}

/// Unassigned as the money in budget accounts less what categories hold. This month's cash
/// overspending isn't taken yet (it is next month), and what later months assign is held back.
fn unassigned(s: &Summary) -> Explanation {
    // Before what later months hold: `future_ready_to_assign + future_assigned` (engine.rs).
    let ready = s.future_ready_to_assign + s.future_assigned;
    let credit_over: i64 = s.categories.iter().map(|c| c.credit_overspending).sum();
    let in_accounts = ready + s.available + s.uncategorized + s.uncategorized_credit + credit_over;
    let held: i64 = s.categories.iter().map(|c| c.available.max(0)).sum();
    let overspent = ready - in_accounts + held;
    let later = ready - s.ready_to_assign;
    let mut lines = vec![line(tr("In your budget accounts"), in_accounts), line(tr("Held in categories"), -held)];
    if overspent != 0 {
        lines.push(line(tr("Overspent this month, taken next month"), overspent));
    }
    if later != 0 {
        lines.push(line(tr("Held for later months"), -later));
    }
    let shown = s.ready_to_assign;
    let mut says = vec![match shown {
        n if n > 0 => Phrase::new(t!("{amount} has no job yet. Give it one, or put it toward next month.", amount = "{amount}")).amounts(vec![n]),
        0 => Phrase::new(t!("Every unit has a job.")),
        n => Phrase::new(t!("You've assigned {amount} more than you have. Take it back from a category, or wait until the money arrives.", amount = "{amount}")).amounts(vec![-n]),
    }];
    if s.card_category_credit {
        says.push(Phrase::new(t!("A card credit went back to its category this month. That money is already assigned.")));
    } else if s.card_cash {
        says.push(Phrase::new(t!("Positive card balances count as money in your budget.")));
    }
    if overspent > 0 {
        says.push(Phrase::new(t!("Overspending isn't taken from Unassigned in the month it happens: if it isn't covered, it comes out of next month's.")));
    }
    if later > 0 {
        says.push(Phrase::new(t!("What later months have assigned is held back, so it can't be given a job twice.")));
    }
    Explanation {
        title: t!("How Unassigned adds up"),
        lines,
        total: line(tr("Unassigned"), shown),
        says,
        action: match shown {
            n if n > 0 => Some(action("assign", tr("Assign"))),
            n if n < 0 => Some(action("assign", tr("Take it back"))),
            _ => None,
        },
        lesson: "unassigned",
        category_id: None,
    }
}

fn base_lines(row: &crate::domain::CategorySummary) -> Vec<Line> {
    vec![line(tr("Carried over from last month"), row.carried), line(tr("Assigned this month"), row.assigned)]
}

fn spending(category: &Category, row: &crate::domain::CategorySummary) -> Explanation {
    let mut lines = base_lines(row);
    lines.push(line(if row.activity > 0 { tr("Refunds, less spending") } else { tr("Spent this month") }, row.activity));
    let name = category.name.as_str();
    let mut says = vec![];
    let mut lesson = "numbers";
    let mut act = None;
    if row.available < 0 {
        let card = row.credit_overspending;
        let cash = -row.available - card;
        if cash > 0 {
            says.push(Phrase::new(t!("{category} is {amount} over. If the month ends like this, it starts next month at 0 and the {amount} comes out of next month's Unassigned.", category = name, amount = "{amount}")).amounts(vec![cash]));
            lesson = "overspend";
        }
        if card > 0 {
            says.push(Phrase::new(if cash > 0 {
                t!("Another {amount} was on a card. That isn't taken from Unassigned: it's new card debt, with nothing set aside to pay it.", amount = "{amount}")
            } else {
                t!("{category} is {amount} over on a card. That isn't taken from Unassigned: it's new card debt, with nothing set aside to pay it.", category = name, amount = "{amount}")
            }).amounts(vec![card]));
            if cash == 0 {
                lesson = "cardOver";
            }
        }
        act = Some(action("cover", tr("Move money")));
        // A past-due minimum matters most, overspent or not.
        if let Some(e) = linked(row).filter(|e| e.overdue) {
            says.push(past_due(e));
        }
    } else if let Some(e) = linked(row) {
        // A linked loan goal asks for its plans' payments, not a stored amount (funding.rs).
        says.extend(loan_plan(e, row.available));
        lesson = "payoff";
        if e.unmet_required > 0 || (e.unmet_optional > 0 && !e.snoozed) {
            act = Some(action("fund", tr("Assign")));
        }
    } else {
        says.push(Phrase::new(t!("{amount} left to spend. What's left at the end of the month stays here for next month.", amount = "{amount}")).amounts(vec![row.available]));
    }
    if linked(row).is_some() {
        // Said above, in the plan's own terms.
    } else if row.needed > 0 && row.available >= 0 {
        says.push(if row.snoozed {
            // A snoozed target asks for nothing: what's left to need is what's scheduled.
            Phrase::new(t!("{amount} more is needed for the {amount2} scheduled. The target itself is snoozed.", amount = "{amount}", amount2 = "{amount2}")).amounts(vec![row.needed, row.upcoming + row.earlier_scheduled])
        } else if row.upcoming > 0 {
            Phrase::new(t!("{amount} more is needed this month, for its target and the {amount2} scheduled.", amount = "{amount}", amount2 = "{amount2}")).amounts(vec![row.needed, row.upcoming])
        } else {
            Phrase::new(t!("Its target still needs {amount} this month.", amount = "{amount}")).amounts(vec![row.needed])
        });
        if lesson == "numbers" {
            lesson = "bills";
        }
        act = act.or(Some(action("fund", tr("Assign"))));
    } else if row.target_funding_required > 0 && row.available >= 0 {
        // Overspent, covering is what's needed; the target's word would only confuse it.
        says.push(Phrase::new(t!("Its target is funded for this month.")));
    }
    Explanation {
        title: t!("How {category} adds up", category = name),
        lines,
        total: line(tr("Available"), row.available),
        says,
        action: act,
        lesson,
        category_id: Some(category.id.clone()),
    }
}

/// A linked loan goal with something to say this month: a plan that asks for something, or a
/// later month's money held for an earlier one.
fn linked(row: &crate::domain::CategorySummary) -> Option<&EffectiveTarget> {
    row.effective_target.as_ref().filter(|e| e.active || e.held_for_earlier > 0 || e.review.is_some())
}

fn past_due(e: &EffectiveTarget) -> Phrase {
    Phrase::new(if e.unmet_required > 0 {
        t!("A minimum payment is past due. If you've paid it, enter the payment; until then, Forecast lists it under Due now.")
    } else {
        t!("A minimum payment is past due. The money for it is here: if you've paid it, enter the payment; until then, Forecast lists it under Due now.")
    })
}

/// What a linked category's money does for its loans: what earlier months hold, what is unpaid
/// from them, what the minimums and scheduled payments still need, and the optional extra, which
/// is never past due and isn't carried into the next month (plan section 9.7).
fn loan_plan(e: &EffectiveTarget, available: i64) -> Vec<Phrase> {
    if e.review == Some(Review::Membership) {
        return vec![Phrase::new(t!("The loans funded from this category don't match its target. Open the planner to review them."))];
    }
    let mut says = vec![Phrase::new(t!("{amount} is set aside here for its loan payments.", amount = "{amount}")).amounts(vec![available])];
    if e.held_for_earlier > 0 {
        if let Some(month) = e.held_until.as_deref().and_then(|d| d.get(..7)) {
            says.push(
                Phrase::new(t!("{amount} of it is held for what's due in {month}, which comes first; {amount2} is free for this month.", amount = "{amount}", amount2 = "{amount2}", month = "{month}"))
                    .amounts(vec![e.held_for_earlier, e.free.max(0)])
                    .months(vec![month.to_string()]),
            );
        }
    }
    if e.arrears > 0 {
        says.push(Phrase::new(t!("{amount} of minimum payments is unpaid from earlier months. It's asked for first.", amount = "{amount}")).amounts(vec![e.arrears]));
    }
    if e.overdue {
        says.push(past_due(e));
    }
    if e.unmet_required > 0 {
        says.push(Phrase::new(t!("{amount} more is needed for the minimums and scheduled payments.", amount = "{amount}")).amounts(vec![e.unmet_required]));
    }
    if e.snoozed && e.unscheduled_extra > 0 {
        says.push(Phrase::new(t!("The extra payment is snoozed this month, so only the minimums and scheduled payments are asked for.")));
    } else if e.unmet_optional > 0 {
        says.push(Phrase::new(t!("The plan's extra payment needs {amount} more. It's optional: it's never past due, and an extra with no scheduled transfer isn't carried into next month.", amount = "{amount}")).amounts(vec![e.unmet_optional]));
    }
    if e.active && e.unmet_required == 0 && (e.unmet_optional == 0 || e.snoozed) && !e.overdue {
        says.push(Phrase::new(t!("This month's loan payments are covered.")));
    }
    if e.review.is_some() || e.incomplete {
        says.push(Phrase::new(t!("Part of this plan couldn't be worked out, so what it asks for may be missing here.")));
    }
    says
}

fn payment(budget: &Budget, summary: &Summary, category: &Category, row: &crate::domain::CategorySummary, card: &str) -> Explanation {
    // What the engine took out of the category for payments: each up to what the card owed then,
    // so a payment past the debt, which leaves the card holding cash, isn't counted as one.
    let paid = row.paid;
    let card_name = budget.accounts.iter().find(|a| a.id == card).map_or(category.name.as_str(), |a| a.name.as_str());
    let owed = summary.accounts.iter().find(|a| a.id == card).map_or(0, |a| (-a.balance).max(0));
    let mut lines = base_lines(row);
    lines.push(line(tr("Card purchases set aside"), row.activity + paid));
    if paid != 0 {
        lines.push(line(t!("Paid to {card}", card = card_name), -paid));
    }
    let set = row.available;
    let says = if set < 0 {
        vec![Phrase::new(t!("You paid {card} {amount} more than was set aside. Unless you cover it, it comes out of next month's Unassigned.", card = card_name, amount = "{amount}")).amounts(vec![-set])]
    } else if owed == 0 {
        vec![Phrase::new(t!("Nothing is owed on {card} right now.", card = card_name))]
    } else if set >= owed {
        vec![Phrase::new(t!("{amount} is set aside for {card}: enough for all you owe.", card = card_name, amount = "{amount}")).amounts(vec![set])]
    } else {
        vec![Phrase::new(t!("{amount} is set aside for {card}, which is owed {amount2}. The other {amount3} isn't covered yet: put some toward it each month.", card = card_name, amount = "{amount}", amount2 = "{amount2}", amount3 = "{amount3}")).amounts(vec![set, owed, owed - set])]
    };
    Explanation {
        title: t!("How {category} adds up", category = category.name),
        lines,
        total: line(tr("Available"), set),
        says,
        action: if set < 0 { Some(action("cover", tr("Move money"))) } else if owed > set { Some(action("fund", tr("Assign"))) } else { None },
        lesson: if set < 0 { "cardShort" } else if owed > set && row.activity + paid == 0 { "cardDebt" } else { "cardPay" },
        category_id: Some(category.id.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Assignment, Cleared, Split, Transaction};
    use crate::test_support::{purchase, sample};

    const MONTH: &str = "2026-10";

    fn sums(e: &Explanation) {
        assert_eq!(e.lines.iter().map(|l| l.amount).sum::<i64>(), e.total.amount, "{e:#?}");
    }
    fn at(month: &str) -> CalculationContext {
        CalculationContext::new(month, &format!("{month}-20")).unwrap()
    }
    fn of(b: &Budget, subject: Subject) -> Explanation {
        let e = explain(b, &at(MONTH), &subject).unwrap();
        sums(&e);
        e
    }
    fn category(id: &str) -> Subject {
        Subject::Category { id: id.into() }
    }
    fn spend(b: &mut Budget, account: &str, amount: i64) {
        let mut p = purchase();
        p.id = format!("spend-{}", b.transactions.len());
        p.account_id = account.into();
        p.amount = -amount;
        p.splits[0].amount = -amount;
        b.transactions.push(p);
    }
    fn transfer(b: &mut Budget, from: &str, to: &str, amount: i64) {
        b.transactions.push(Transaction {
            extra: Default::default(),
            id: format!("move-{}", b.transactions.len()),
            date: "2026-10-16".into(),
            account_id: from.into(),
            payee: String::new(),
            memo: String::new(),
            amount: -amount,
            status: Cleared::Cleared,
            splits: vec![Split { extra: Default::default(), category_id: None, amount: -amount }],
            transfer_account_id: Some(to.into()),
            transfer_status: Some(Cleared::Cleared),
        });
    }

    #[test]
    fn explains_only_observed_card_cash_in_the_selected_month() {
        let mut b = sample();
        transfer(&mut b,"cash","card",12_500);
        let paid=of(&b,Subject::Unassigned);
        assert!(paid.says.iter().any(|s|s.text.contains("Positive card balances")));
        spend(&mut b,"card",-2_500);
        b.transactions.last_mut().unwrap().date="2026-10-19".into();
        let refund=of(&b,Subject::Unassigned);
        assert_eq!(refund.total.amount,paid.total.amount);
        assert!(refund.says.iter().any(|s|s.text.contains("already assigned")));
        let next=explain(&b,&at("2026-11"),&Subject::Unassigned).unwrap();
        assert!(!next.says.iter().any(|s|s.text.contains("already assigned")));
    }

    #[test]
    fn unassigned_is_accounts_less_categories() {
        let b = sample();
        let e = of(&b, Subject::Unassigned);
        // Cash 1,000.00 (the card's debt isn't money); Food holds 200.00.
        assert_eq!(e.lines[0].amount, 100_000);
        assert_eq!(e.lines[1].amount, -20_000);
        assert_eq!(e.total.amount, 80_000);
        assert_eq!(e.lines.len(), 2);
        assert_eq!(e.action.map(|a| a.kind), Some("assign"));
    }

    #[test]
    fn this_months_cash_overspending_is_added_back_and_later_months_held() {
        let mut b = sample();
        spend(&mut b, "cash", 25_000); // Food has 200.00: 50.00 over, from cash.
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "food".into(), amount: 10_000 });
        let e = of(&b, Subject::Unassigned);
        assert!(e.lines.iter().any(|l| l.amount == 5_000), "{e:#?}");
        assert!(e.lines.iter().any(|l| l.amount == -10_000), "{e:#?}");
        assert_eq!(e.says.len(), 3);
        // Next month it's taken: Unassigned is 50.00 lower, and nothing is added back.
        let next = explain(&b, &at("2026-11"), &Subject::Unassigned).unwrap();
        sums(&next);
        assert_eq!(next.total.amount, e.total.amount + 10_000 - 5_000 - 10_000);
    }

    #[test]
    fn below_zero_says_by_how_much() {
        let mut b = sample();
        b.assignments[0].amount = 130_000;
        let e = of(&b, Subject::Unassigned);
        assert_eq!(e.total.amount, -30_000);
        assert_eq!(e.says[0].amounts, vec![30_000]);
        assert_eq!(e.action.map(|a| a.label), Some("Take it back"));
    }

    #[test]
    fn a_category_adds_up_and_says_what_overspending_does() {
        let mut b = sample();
        let fine = of(&b, category("food"));
        assert_eq!(fine.total.amount, 20_000);
        assert_eq!(fine.lesson, "numbers");
        spend(&mut b, "cash", 25_000);
        let over = of(&b, category("food"));
        assert_eq!(over.total.amount, -5_000);
        assert_eq!(over.lesson, "overspend");
        assert_eq!(over.says[0].amounts, vec![5_000]);
        assert_eq!(over.action.as_ref().map(|a| a.kind), Some("cover"));
        // Food has a target; overspent, only the overspending is spoken of.
        assert_eq!(over.says.len(), 1, "{:#?}", over.says);
    }

    #[test]
    fn card_overspending_is_debt_not_next_months_unassigned() {
        let mut b = sample();
        spend(&mut b, "card", 25_000); // On the card, and Food has 200.00.
        let e = of(&b, category("food"));
        assert_eq!(e.total.amount, -5_000);
        assert_eq!(e.lesson, "cardOver");
        assert!(e.says[0].text.contains("on a card"), "{}", e.says[0].text);
    }

    #[test]
    fn a_payment_category_shows_purchases_set_aside_and_what_was_paid() {
        let mut b = sample();
        spend(&mut b, "card", 5_000); // 50.00 of Food on the card: set aside.
        transfer(&mut b, "cash", "card", 3_000);
        let e = of(&b, category("payment"));
        assert_eq!(e.lines[2].amount, 5_000, "{e:#?}");
        assert_eq!(e.lines[3].amount, -3_000);
        assert_eq!(e.total.amount, 2_000);
        // Owed: 100.00 before, + 50.00, − 30.00 = 120.00; 20.00 is set aside.
        assert_eq!(e.says[0].amounts, vec![2_000, 12_000, 10_000]);
        assert_eq!(e.lesson, "cardPay");
        // Paying 300.00 on a card that owes 100.00 pays 100.00 from the category; the rest is
        // cash on the card, and there are no purchases to show.
        let mut b = sample();
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-10".into(), category_id: "payment".into(), amount: 10_000 });
        transfer(&mut b, "cash", "card", 30_000);
        let e = of(&b, category("payment"));
        let purchases = e.lines.iter().find(|l| l.label == tr("Card purchases set aside")).map_or(0, |l| l.amount);
        assert_eq!(purchases, 0, "{e:#?}");
        assert!(e.lines.iter().any(|l| l.amount == -10_000), "{e:#?}");
    }

    /// The plan's car loan (loan_records::tests): 12,000.00 at 6%, a 350.00 minimum due on the
    /// 20th from January 2027, and a 450.00 plan funded from Auto.
    fn car(assigned_in_january: i64) -> Budget {
        let mut b = crate::loan_records::tests::planned(crate::loan_records::tests::plan());
        b.categories.retain(|c| c.id != "food");
        b.assignments = vec![Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "auto".into(), amount: assigned_in_january }];
        b
    }
    /// `month` seen on the local day `today` when it's given, as Budget's figures are: day rules
    /// apply too, such as a loan minimum past due. Without one, month rules alone.
    fn auto_on(b: &Budget, month: &str, today: Option<&str>) -> Explanation {
        let e = match today {
            Some(day) => explain(b, &CalculationContext::new(month, day).unwrap(), &category("auto")),
            None => explained(b, &engine::calculate(b, month).unwrap(), &category("auto")),
        }.unwrap();
        sums(&e);
        e
    }
    fn said(e: &Explanation, start: &str) -> Option<Vec<i64>> {
        e.says.iter().find(|p| p.text.starts_with(start)).map(|p| p.amounts.clone())
    }

    #[test]
    fn a_missed_minimum_is_unpaid_past_due_and_asked_for_first_while_the_extra_stays_optional() {
        // X14: January's 450 missed with 200 assigned; February needs 150 + 350 + 100 = 600.
        let b = car(20_000);
        let e = auto_on(&b, "2027-02", Some("2027-02-05"));
        assert_eq!(e.total.amount, 20_000);
        assert_eq!((e.lesson, e.action.as_ref().map(|a| a.kind)), ("payoff", Some("fund")));
        assert_eq!(said(&e, "{amount} is set aside here"), Some(vec![20_000]));
        assert_eq!(said(&e, "{amount} of minimum payments is unpaid"), Some(vec![35_000]));
        assert!(said(&e, "A minimum payment is past due. If you've paid it").is_some(), "{:#?}", e.says);
        assert_eq!(said(&e, "{amount} more is needed for the minimums"), Some(vec![50_000]));
        assert_eq!(said(&e, "The plan's extra payment needs"), Some(vec![10_000]));
        let row = engine::calculate_in(&b, "2027-02", &CalculationContext::new("2027-02", "2027-02-05").unwrap()).unwrap();
        assert_eq!(row.categories.iter().find(|c| c.id == "auto").unwrap().needed, 50_000 + 10_000);
        assert!(said(&e, "This month's loan payments are covered").is_none());
        // Month rules alone, seen from February, say the same of an earlier month's minimum.
        let mut month_only = b.clone();
        month_only.extra.insert("calculationAsOfMonth".into(), serde_json::json!("2027-02"));
        assert!(said(&auto_on(&month_only, "2027-02", None), "A minimum payment is past due").is_some());
    }

    #[test]
    fn a_later_month_says_what_its_money_holds_for_an_earlier_payment() {
        let b = car(50_000);
        let e = auto_on(&b, "2027-02", Some("2027-01-10"));
        let held = e.says.iter().find(|p| p.text.contains("{month}")).expect("held for January");
        assert_eq!((held.amounts.clone(), held.months.clone()), (vec![45_000, 5_000], vec!["2027-01".to_string()]));
        // January itself is covered, and nothing is past due before the 20th.
        let jan = auto_on(&b, "2027-01", Some("2027-01-10"));
        assert!(said(&jan, "This month's loan payments are covered").is_some(), "{:#?}", jan.says);
        assert!(said(&jan, "A minimum payment is past due").is_none());
        assert_eq!(jan.action, None);
    }

    #[test]
    fn a_snoozed_extra_is_left_out_and_the_minimum_alone_is_asked_for() {
        let mut b = car(35_000);
        let auto = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
        auto.extra.get_mut("goal").unwrap()["goal_snoozed_at"] = serde_json::json!("2027-01-05");
        let e = auto_on(&b, "2027-01", Some("2027-01-10"));
        assert!(said(&e, "The extra payment is snoozed").is_some(), "{:#?}", e.says);
        assert!(said(&e, "The plan's extra payment needs").is_none());
        assert!(said(&e, "This month's loan payments are covered").is_some());
        assert_eq!(e.action, None);
        // An ordinary category still says what's left to spend.
        let plain = of(&sample(), category("food"));
        assert_eq!(plain.lesson, "numbers");
    }

    #[test]
    fn a_snoozed_target_leaves_only_what_is_scheduled_to_need() {
        let mut b = sample();
        b.categories.iter_mut().find(|c| c.id == "food").unwrap().target = 90_000;
        let food = b.categories.iter().find(|c| c.id == "food").unwrap();
        let mut row = engine::calculate_in(&b, MONTH, &at(MONTH)).unwrap().categories.into_iter().find(|c| c.id == "food").unwrap();
        (row.available, row.needed, row.upcoming, row.earlier_scheduled) = (0, 7_000, 5_000, 2_000);
        row.snoozed = false;
        assert!(said(&spending(food, &row), "{amount} more is needed this month, for its target").is_some());
        row.snoozed = true;
        let e = spending(food, &row);
        assert_eq!(said(&e, "{amount} more is needed for the {amount2} scheduled."), Some(vec![7_000, 7_000]), "{:#?}", e.says);
        assert!(said(&e, "{amount} more is needed this month, for its target").is_none());
    }

    #[test]
    fn paying_more_than_is_set_aside_comes_out_of_next_month() {
        let mut b = sample();
        transfer(&mut b, "cash", "card", 10_000); // Pays the old 100.00, with nothing set aside.
        let e = of(&b, category("payment"));
        assert_eq!(e.total.amount, -10_000);
        assert_eq!(e.lesson, "cardShort");
        // As the lesson says: next month's Unassigned is 100.00 lower than it would be.
        let now = engine::calculate(&b, MONTH).unwrap().ready_to_assign;
        let next = engine::calculate(&b, "2026-11").unwrap();
        assert_eq!(next.ready_to_assign, now - 10_000);
        assert_eq!(next.categories.iter().find(|c| c.id == "payment").unwrap().available, 0);
    }
}
