//! "How it adds up": a number on Budget, worked out with the budget's own figures, then what
//! it means and what to do (docs/plans/learn-the-method-2.md, part 1). The lines always add up
//! to the number the page shows, to the cent.
use serde::{Deserialize, Serialize};

use super::{action, Phrase, TipAction};
use crate::calendar::CalculationContext;
use crate::domain::{AccountKind, Budget, Category, Summary};
use crate::engine;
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
/// loans and occurrences use, so the sum matches the page.
pub fn explain(budget: &Budget, context: &CalculationContext, subject: &Subject) -> Result<Explanation, String> {
    let month = context.view_month.as_str();
    let summary = engine::calculate_in(budget, month, context)?;
    match subject {
        Subject::Unassigned => Ok(unassigned(&summary)),
        Subject::Category { id } => {
            let category = budget.categories.iter().find(|c| &c.id == id).ok_or_else(|| t!("Category not found."))?;
            let row = summary.categories.iter().find(|c| &c.id == id).ok_or_else(|| t!("Category not found."))?;
            Ok(match category.payment_account() {
                Some(card) => payment(budget, month, &summary, category, row, card),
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
    } else {
        says.push(Phrase::new(t!("{amount} left to spend. What's left at the end of the month stays here for next month.", amount = "{amount}")).amounts(vec![row.available]));
    }
    if row.needed > 0 && row.available >= 0 {
        says.push(if row.upcoming > 0 {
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

/// What was paid to `card` in `month` from the budget's other accounts, by the engine's payment
/// rules: each transfer and each split transfer leg (`ledger::transactions`) between two budget
/// accounts that moves money into the card. Card-to-card transfers move debt, not money, so they
/// aren't payments (engine.rs).
fn paid(budget: &Budget, month: &str, card: &str) -> i64 {
    let account = |id: &str| budget.accounts.iter().find(|a| a.id == id);
    let on_card = account(card).is_some_and(|a| a.on_budget());
    crate::ledger::transactions(budget)
        .iter()
        .filter(|t| on_card && t.date.starts_with(month))
        .filter_map(|t| {
            let other = t.transfer_account_id.as_deref()?;
            let (into, from) = if t.account_id == card { (t.amount, other) } else if other == card { (-t.amount, t.account_id.as_str()) } else { return None };
            let from = account(from)?;
            (into > 0 && from.on_budget() && from.kind != AccountKind::Credit).then_some(into)
        })
        .sum()
}

fn payment(budget: &Budget, month: &str, summary: &Summary, category: &Category, row: &crate::domain::CategorySummary, card: &str) -> Explanation {
    let paid = paid(budget, month, card);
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
