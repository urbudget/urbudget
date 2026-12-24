# Term deposits

Use **Term deposits** for certificates of deposit and other fixed-term bank deposits. Create one tracking account per bank or statement. Open the account and choose **Open certificate** for each agreement. Use a short reference you can recognize, such as the last four digits plus a nickname. Leading zeros are preserved. References must be distinct among the active certificates in an account.

## Funding and receiving accounts

- **Fund from** selects the cash account the bank debits. Choose the principal category or Unassigned.
- **Pay into** selects the account that will receive the principal. It can differ from the funding account.
- **Pay profit into** defaults to the same account. Choose another checking account if the bank distributes profit separately.
- **Edit terms** changes the plan for future receipts. When recording a payment, check the actual destination and amount against the statement.
- A partial withdrawal can go to one account and the remaining principal to another. Record one payment per bank movement.

For example, a 2,500 deposit funded from Checking A matures with 83.25 in profit. With principal going to Checking B and profit to Checking C, the app records two credits in one save. The Income report for B shows zero from the deposit. The report for C shows 83.25. If B receives both amounts, its single 2,583.25 credit has a principal transfer and a profit line.

## Existing balances and imports

If the principal already appears in a term deposit account's opening balance, use **Use existing balance** to allocate it. When the bank debit is already in the register, match it while opening the certificate. Moving money from budgeted savings requires a dated transfer. Retyping an eligible tracking account can change how older transfers appear in reports. Review the impact before saving.

Review bank entries in the deposit account. A matching reference or a unique expected amount and maturity date helps identify a receipt. Verify the receiving account, particularly when it differs from the plan. A maturity date or SMS alone never settles a certificate. For a credit covering several certificates in one deposit account, use **Combined credit**. Enter each included certificate's actual profit, including zero. Leave the others blank. The principal and profit allocations must add up to the credit.

## Settlement

| Bank action | What to record |
| --- | --- |
| Periodic profit | Record profit on the posting date. Principal stays locked. |
| Cash out, including an early exit | Return the remaining principal. Enter actual profit and any fee. Choose a fee category when the bank charges budget cash. |
| Renew principal | Enter only the distributed profit and new terms. The invested principal carries forward. |
| Renew all | Record credited profit and any fee in the tracking account. The net credit increases the successor's principal. |
| Bank credits checking and debits it again | Record the cash-out and the new placement separately to preserve both bank movements. |

A partial withdrawal clears the old return estimate. Enter the revised terms when the bank provides them. Undo reverses a saved action together with its ledger entries. Linked amounts, dates and accounts are protected against independent register changes.

## Reports and forecasts

**Reports → Investments** includes allocation, earnings and performance. The Term deposits view shows the maturity ladder, posted activity and differences between register balances and outstanding principal. On mobile, the Term deposits button in Reports opens the cross-bank list. The account register has the controls for managing individual certificates.

The bank balance counts once toward net worth when included. Locked principal stays outside liquid cash. Principal movements affect available cash and the selected category without counting as spending or earnings. Only distributions entering the budget appear as budget income. Deposit earnings include distributed and retained profit by posting date, with fees deducted for net earnings. Brokerage performance rates cover brokerage holdings.

The forecast uses planned cash destinations. An exact quote overrides a simple annual rate calculated using actual days and a 365-day year. Periodic estimates spread total profit over the payment dates. Actual receipts reduce the remaining estimate. The app shows reminders for the next seven days and overdue receipts. Review uncertain terms before relying on projections. Estimated profit stays out of posted income.

The in-app assistant can read certificates, expected receipts and posted results through `get_term_deposits`, and prepare a `propose_term_deposit` card for approval. The external read-only assistant interface exposes the report. Investment CSV exports and the assistant's investments worksheet include separate deposit figures.

## Compatibility

Update each device before saving term deposits. The first save with the new account type requires budget schema 5 and storage protocol 7. Older writers cannot edit that budget. Existing budgets without the feature retain their previous format. Fresh Start carries open certificates forward against starting balances.
