# Term deposits

**Availability.** The 1.1.1 compatibility patch keeps new term deposit accounts
off for ordinary budgets. These instructions cover budgets already using the
newer format and the [following feature release](plans/2026-12-26-compatibility-and-features.md).

Use **Term deposits** for certificates of deposit and other fixed-term bank deposits. Create one tracking account per bank or statement. Open the account and choose **Open certificate** for each agreement (on a phone, tap **Certificates** on the card above the transactions first). Use a short reference you can recognize, such as the last four digits plus a nickname. Leading zeros are preserved. References must be distinct among the active certificates in an account.

## Following a certificate

Each certificate shows its rate, how far through its term it is, the days left, what happens when it matures and the profit expected. On a phone, the card above the transactions lists the first few. When the bank should have done something, the certificate asks what it did, with the actions that settle it: **Cash out** and **Renew** at maturity, **Record profit** for a payment. A bank entry that looks like one of these is offered for review above the certificates. Everything else is in the certificate's own menu. **Coming up** lists the next payments and maturities while a certificate pays along the way, and closed certificates move to **Past certificates**.

Forms ask for what a statement shows first, and add up what you enter: the total paid out, or the size of the new certificate. Settings few people need are under **More options**, which opens by itself when one of them is already set.

## Choosing which deposits back the budget

New term deposit accounts default to off budget. Select **Include term deposit in budget** when creating an account to keep its balance available for assignments. The choice covers every certificate in that account. Use separate accounts for different treatment. The net worth setting is independent.

For an existing account, open its certificates and choose **Include in budget** or **Exclude from budget** from the menu at the top. Review the changes to Unassigned, available category amounts and income before saving. This recalculates the account's entire history, including prior principal transfers and retained profit. Turning the option off reactivates earlier principal categories where present. Transfers without a category use Unassigned. Category links become inactive until the account rejoins the budget.

| Event | Off budget | On budget |
| --- | --- | --- |
| Place principal | Reduces the chosen category or Unassigned | Keeps existing assignments intact |
| Return principal | Restores funds to a category or Unassigned | Releases cash and leaves assignments intact |
| Receive profit in checking or savings | Budget income once | Budget income once |
| Reinvest profit inside the CD | Deposit earnings only | Gross budget income once, still locked |
| Pay a fee inside the CD | Reduces deposit earnings | Reduces deposit earnings and counts once as budget spending |

Both options keep locked principal out of the cash you can spend now. Principal transfers change cash flow without creating income or spending. A fee charged to checking or savings needs a spending category in either case.

## Linking categories and monitoring cash

Choose **Link category** on an active on-budget certificate and enter the amount backing that category. Repeat for other categories up to the outstanding principal. A link describes an existing assignment. It never assigns money or creates a transaction. Edit or remove links independently. When you delete a category, its links move to the replacement category and combine with any existing links on the same certificate. Moving its history to Unassigned removes those links. A partial withdrawal releases unlinked principal first, then reduces links proportionally. A renewal carries links forward and leaves newly retained profit unlinked. Cashing out releases the links.

While a term deposit is on budget, the top of the budget shows what's **Locked in certificates**. Select it to open **Liquidity**, which is also a view of the **Savings & Deposits** report. A warning appears under it only when cash could run short. Liquidity covers the whole budget. It shows the cash you can spend now in open cash accounts, locked on-budget deposit balances, the lowest balance ahead and the next certificate to mature. Its chart draws cash day by day, as Forecast does: one line with usual spending and income, one with only what's scheduled. Each linked category shows its available amount less the amount locked across certificates, floored at zero. A funding gap flags a category whose links exceed its funding. Unlinked locked balances can still limit what the budget can pay.

The default forecast covers the next 90 days. The scheduled shortfall uses dated cash movements, including expected receipts and card payments. The projected shortfall also includes the forecast's income and spending assumptions. One warning covers both, with the first day either goes below zero and the largest gap. For example, with 10,000 to spend now and a 15,000 bill due before a planned redemption, the scheduled gap is 5,000 even if the certificate fully backs the bill's category.

## Funding and receiving accounts

- **Fund from** selects the cash account the bank debits. For an off-budget CD, choose the principal category or Unassigned.
- **Pay into** selects the account that will receive the principal. It can differ from the funding account.
- **Pay profit into** defaults to the same account. Choose another checking account if the bank distributes profit separately.
- **Edit terms** changes the plan for future receipts. When recording a payment, check the actual destination and amount against the statement.
- A partial withdrawal can go to one account and the remaining principal to another. Record one payment per bank movement.

For example, a 2,500 deposit funded from Checking A matures with 83.25 in profit. With principal going to Checking B and profit to Checking C, the app records two credits in one save. The Income report for B shows zero from the deposit. The report for C shows 83.25. If B receives both amounts, its single 2,583.25 credit has a principal transfer and a profit line.

## Existing balances and imports

If the principal already appears in a term deposit account's opening balance, use **Add one already in this balance** to allocate it. When the bank debit is already in the register, match it while opening the certificate. Moving money from budgeted savings requires a dated transfer. Retyping an eligible tracking account can change how older transfers appear in reports. Review the impact before saving.

Review bank entries in the deposit account. A matching reference or a unique expected amount and maturity date helps identify a receipt. Verify the receiving account, particularly when it differs from the plan. An account an active certificate pays into can't be closed until the certificate pays into another; if it was closed on an older version, the forecast says which money it leaves out. A maturity date or SMS alone never settles a certificate. For a credit covering several certificates in one deposit account, use **One payment for several**. Enter each included certificate's actual profit, including zero. Leave the others blank. The principal and profit allocations must add up to the credit.

## Settlement

Cashing out before the certificate matures leaves the profit blank and asks for it: the estimate covers the whole term, and a bank pays less for an early exit. Enter 0 if the bank paid none. Each payment recorded settles its own date and never one still to come, and a payment smaller or larger than expected moves the difference to the ones still to come. After a partial withdrawal, profit is worked out on the principal held in each stretch.

| Bank action | What to record |
| --- | --- |
| Periodic profit | Record profit on the posting date. Principal stays locked. |
| Cash out, including an early exit | Return the remaining principal. Enter actual profit and any fee. Choose a fee category when the bank charges budget cash. |
| Renew, **Pay the profit out** | Enter only the distributed profit and new terms. The invested principal carries forward. |
| Renew, **Keep the profit in** | Record credited profit and any fee in the tracking account. The net credit increases the successor's principal. Choose a fee category for an on-budget renewal. |
| Bank credits checking and debits it again | Record the cash-out and the new placement separately to preserve both bank movements. |

A partial withdrawal clears the old return estimate. Enter the revised terms when the bank provides them. Undo reverses a saved action together with its ledger entries. Linked amounts, dates and accounts are protected against independent register changes.

## Reports and forecasts

[**Savings & Deposits**](savings.md) combines certificate principal, upcoming maturities and posted profit with liquid savings and its interest. Transfers between these accounts leave combined growth unchanged.

**Reports → Investments** includes allocation, earnings and performance. Its Term deposits view shows every bank's certificates, posted activity and any balance that isn't in a certificate. Performance, Allocation and Income & Fees end with a Term deposits section: each bank's balance and, except in Allocation, its net earnings over the selected months. On a phone that section is where the Investments report covers certificates. The account has the controls for managing individual certificates.

The bank balance counts once toward net worth when included. Locked principal stays outside liquid cash. Deposit earnings include distributed and retained profit by posting date, with fees deducted for net earnings. Brokerage performance rates cover brokerage holdings.

The forecast uses planned cash destinations. An exact quote overrides a simple annual rate calculated using actual days and a 365-day year. Periodic estimates spread total profit over the payment dates. Actual receipts reduce the remaining estimate. The app shows reminders for the next seven days and overdue receipts. Review uncertain terms before relying on projections. Estimated profit stays out of posted income.

The in-app assistant reads certificates through `get_term_deposits` and checks liquidity through `get_liquidity`. It can propose a new account with `onBudget` through `propose_account_changes`. It uses `propose_term_deposit` for membership changes, category links and certificate actions. Review each proposal before applying it. The external read-only assistant interface exposes both reports. Investment CSV exports and the assistant's investments worksheet include separate deposit figures.

## Compatibility

A device still on a 1.0 release needs an update to use a budget after it adds term deposits. Its other ordinary budgets can keep syncing. The first save with the new account type requires budget schema 5 and storage protocol 7. Older writers cannot edit that budget. Existing budgets without the feature retain their previous format. Fresh Start carries open certificates forward against starting balances.
