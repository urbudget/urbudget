# V-record-wait · text inventory

No user-visible text changed.

Record payment now opens the loan payment dialog at once, in its existing busy state. The payoff
planner and Reconcile, asked for while the month's totals are worked out, open once they're in.
Posting scheduled transactions no longer takes the budget back when it entered nothing. Each reuses
existing dialogs, labels and progress lines. No `t`/`tn` key was added, changed or removed. The new
dialog state `loanWaiting` is an internal identifier that is never shown.
