# Savings & Deposits

Open a savings account and choose **Savings**. Desktop opens the account on its Transactions tab. On iOS and Android, the Savings button is above the transactions. Choose **Reports → Savings & Deposits** to compare accounts, select a month range or export a CSV.

## What changes the budget

Savings is cash on budget. Moving money between checking and savings changes each account balance. Total budget cash, income, spending and net worth stay the same. A [term deposit](term-deposits.md) defaults to off budget. An on-budget deposit can back assigned categories while its principal remains locked. Moving 5,000 from savings to a certificate moves that amount from liquid to locked in the combined report.

**Link goal** displays the available funds in an existing category. Each category can be linked to one savings account. An account can track several categories. Choose a savings target or leave it blank to use the category's monthly target, when available. The link never moves funds, assigns money or changes the category's forecast treatment. The linked total can exceed the account balance because categories can be backed by other budget cash.

## Interest settings

Choose an effective date, annual percentage, calculation method, payment frequency, payment day and receiving account. The percentage accepts up to four decimal places. For a rate change, add a new effective date. Saving the same date replaces that rule. A rate of zero stops new accrual. Removing a rule leaves posted credits in place.

- **Daily balance / 365** and **Daily balance / 360** apply the annual rate to each positive end-of-day balance using the selected fixed divisor. Leap days count.
- **Monthly minimum / 365** uses the lowest nonnegative end-of-day balance in each calendar month. A rate change or payout starts a new segment within that month.
- Monthly, quarterly, half-yearly and yearly cycles use calendar periods. Quarterly payments fall in March, June, September and December. Half-yearly payments fall in June and December. A payment day beyond a short month's length falls on its last day.
- The forecast uses dated ledger entries and known future cash movements, including scheduled transfers and expected certificate receipts. It carries fractional amounts until payout and rounds once to cents. Retained interest starts earning the next day. A fresh start carries unfinished accrual into the new budget.

## Posting interest

Use **Record interest** after the bank credits the account. Select an existing matching inflow or enter the bank's amount, posted date, final day covered and destination. For a January payment posted on February 1, use February 1 as the posted date and January 31 as the last day covered. Confirming a new credit adds one inflow. Matching leaves the existing entry and its clearing status intact.

A matched entry must be a positive, single-line, uncategorized cash inflow, with no transfer or prior interest link. Unlink it in Savings before changing its date, destination, category or amount. Unlinking leaves the transaction in the register. The app does not automatically classify prior interest or post forecast payments.

## Reading the report

| Figure | Meaning |
| --- | --- |
| Liquid savings | Today's ledger balances for the selected savings accounts |
| Locked principal | Outstanding principal on tracked certificates, split into on-budget and off-budget amounts |
| Unallocated deposit balance | Difference between the term accounts' ledger balances and their tracked principal |
| Total balance | Liquid savings plus the term accounts' ledger balances, including any difference once |
| Average daily balance | Mean of the savings closing balances for every calendar day in the selected months through today |
| Effective period yield | Posted interest divided by the unrounded average daily balance, expressed as a percentage for the period. Shown as a dash when the average is zero or negative |
| Savings growth | Closing savings balance less opening savings balance |
| Net contributions | Savings growth less interest retained in the source account |
| Net earnings | Posted savings interest plus certificate profit less certificate fees |
| Combined growth | Change in savings and term account balances together |

When a term deposit is on budget, **Liquidity · All accounts** shows the whole budget's accessible cash, category links and 90-day shortfalls. The other sections respect the selected accounts. The account filter follows the source of the interest. A payment into checking counts toward savings earnings and yield. It increases checking and budget income once. It leaves the savings balance unchanged. Only posted payments affect net worth. Monthly totals and earnings use the selected months. The balance snapshot, goal progress, maturity schedule and next 12 months of estimated savings interest use today's date.

## Assistant and sync

The assistant can check cash and category funding with `get_liquidity`, read `get_savings_report`, include estimated interest in `get_forecast`, and prepare a monthly `savings` worksheet. It uses `propose_savings` for reviewed settings, links and credits. Each proposal checks the account's savings revision before applying. The external read-only interface exposes the report.

The shared engine stores optional `savingsPlans` in the budget. Using this feature requires a version that supports budget schema 5 and SQLite storage protocol 7. Ordinary savings accounts without settings continue to work without a plan.
