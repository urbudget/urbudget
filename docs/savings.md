# Savings & Deposits

**In 1.1.1**, open Reports → Savings & Deposits to see ordinary savings balances,
monthly changes, account filters and CSV export. The app cannot distinguish
interest from other deposits on these budgets. It leaves earnings and yield out.
The account controls and interest features below describe the following release
and budgets that already use the newer format. See the [release plan](plans/2026-12-26-compatibility-and-features.md).

A savings account shows its rate, next interest, 12 months of interest and goals together. On desktop they're on the account's **Savings** tab, beside Transactions. On a phone they're on the card above the transactions, whose heading opens the whole page. Choose **Reports → Savings & Deposits** to compare accounts, select a month range or export a CSV.

**Record interest** and **Interest settings** are buttons on that page. A goal, a rate and a recorded payment each have a menu of their own with what can be done to it. Every save can be undone from the message that confirms it.

## What changes the budget

Savings is cash on budget. Moving money between checking and savings changes each account balance. Total budget cash, income, spending and net worth stay the same. A [term deposit](term-deposits.md) defaults to off budget. An on-budget deposit can back assigned categories while its principal remains locked. Moving 5,000 from savings to a certificate moves that amount from liquid to locked in the combined report.

**Link goal** displays the available funds in an existing category. Each category can be linked to one savings account. An account can track several categories. Choose a savings target or leave it blank to use the category's monthly target, when available. The link never moves funds, assigns money or changes the category's forecast treatment. Deleting or merging the category moves its goal to the category that replaces it. The linked total can exceed the account balance because categories can be backed by other budget cash.

## Interest settings

Choose an effective date, annual percentage, calculation method, payment frequency, payment day and receiving account. The percentage accepts up to four decimal places. For a rate change, add a new effective date. Saving the same date replaces that rule. A rate of zero stops new accrual. Removing a rule leaves posted credits in place.

- **Daily balance / 365** and **Daily balance / 360** apply the annual rate to each positive end-of-day balance using the selected fixed divisor. Leap days count.
- **Monthly minimum / 365** uses the lowest nonnegative end-of-day balance in each calendar month. A rate change or payout starts a new segment within that month.
- Monthly, quarterly, half-yearly and yearly cycles use calendar periods. Quarterly payments fall in March, June, September and December. Half-yearly payments fall in June and December. A payment day beyond a short month's length falls on its last day.
- The forecast uses dated ledger entries and known future cash movements, including scheduled transfers and expected certificate receipts. It carries fractional amounts until payout and rounds once to cents. Retained interest starts earning the next day. A fresh start carries unfinished accrual into the new budget. The income it expects leaves out past interest paid into an account that has a rate, linked or not, so the same interest isn't counted twice.

## Posting interest

Use **Record interest** after the bank credits the account. If the interest is already in the register, select it from the matches offered. Otherwise enter the bank's amount, posted date, final day covered and destination. For a January payment posted on February 1, use February 1 as the posted date and January 31 as the last day covered. Confirming a new credit adds one inflow. Matching leaves the existing entry and its clearing status intact.

A matched entry must be a positive, single-line, uncategorized cash inflow, with no transfer or prior interest link. Unlink it in Savings before changing its date, destination, category or amount. Unlinking leaves the transaction in the register. The app does not automatically classify prior interest or post forecast payments.

## Reading the report

| Figure | Meaning |
| --- | --- |
| Total balance | Savings plus the term accounts' ledger balances, including any difference from their certificates once |
| Savings | Today's ledger balances for the selected savings accounts |
| Term deposits | Outstanding principal on tracked certificates, with how much of it is on budget and any balance that isn't in a certificate |
| Net earnings | Posted savings interest plus certificate profit less certificate fees |
| Change | Change in savings and term account balances together over the period |
| Average balance | Mean of the savings closing balances for every calendar day in the selected months through today |
| Yield | Posted interest divided by the unrounded average daily balance, expressed as a percentage for the period. Shown as a dash when the average is zero or negative |
| Expected interest | Estimated savings interest for the next 12 months, by payment date. Nothing is recorded until the bank pays |

The report has two views, **Balances** and **Liquidity**. Liquidity is there while a term deposit is on budget. It covers the whole budget from today, so it has no months, account filter or export. [Term deposits](term-deposits.md#linking-categories-and-monitoring-cash) describes it. Balances respects the selected accounts. The account filter follows the source of the interest. A payment into checking counts toward savings earnings and yield. It increases checking and budget income once. It leaves the savings balance unchanged. Only posted payments affect net worth. Monthly totals and earnings use the selected months. Total balance, goal progress, the list of certificates and the next 12 months of estimated savings interest use today's date.

## Assistant and sync

The assistant can check cash and category funding with `get_liquidity`, read `get_savings_report`, include estimated interest in `get_forecast`, and prepare a monthly `savings` worksheet. It uses `propose_savings` for reviewed settings, links and credits. Each proposal checks the account's savings revision before applying. The external read-only interface exposes the report.

The shared engine stores optional `savingsPlans` in the budget. Using this feature requires a version that supports budget schema 5 and SQLite storage protocol 7. Ordinary savings accounts without settings continue to work without a plan.
