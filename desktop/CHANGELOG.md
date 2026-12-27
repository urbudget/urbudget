# UrBudget changelog

Notable changes to UrBudget, organized using [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [1.1.2] - 2026-12-28

### Changed

- Microsoft Store downloads show progress when Windows supplies it. When the download is ready you can restart to update. With automatic updates enabled, Windows can also install the update after two safe minutes in the background.
- Learn opens on your next lesson. Practice, the weekly check-in and tours are easier to reach, and the glossary has its own tab.
- The budget list groups saved work and budgets. Device details distinguish recent contact from successful sync when available.

### Fixed

- Manually clearing a transaction is preserved when another device matches the same bank entry to a different transaction.

## [1.1.1] - 2026-12-26

Search UrBudget finds anything in your budget or the app from one field, and answers questions about your money, all on this computer.

### Added

- Reports → Savings & Deposits shows your savings balances and how they changed each month. Filter by account or date range and export the figures as CSV.
- See which devices use sync and remove an old installation from the list without deleting its local data.
- Microsoft Store copies can show that a newer version is available even when Windows hasn't offered it yet. Open the update notice for a direct link to UrBudget and instructions for checking the Store manually.
- Search UrBudget, on every page: click it under the budget switcher at the top of the sidebar (a magnifier when the sidebar is collapsed), or press ⌘K on a Mac or Ctrl+K on Windows and Linux. It finds transactions by payee, memo or amount; payees, categories, accounts, bills, loans, holdings and saved views; pages, settings, reports and forms; and Learn's lessons, words and tours. All, Transactions, Budget, Go to and Learn narrow it, Up and Down move through the results, Enter opens one and Escape closes search. A result's Related lists its other links, and See all matching transactions opens them in the register.
- Questions in plain words: "How much did I spend on groceries last month?", "How much is left in groceries?", "What's due in the next 7 days?", "Did I pay rent?", "When will I finish my mortgage?", "What needs attention?" and more. The answer comes first, with the dates it covers and a link to the transactions behind it, from the same figures as Budget, Reports and the register. A name that fits more than one thing asks which you mean.
- Opening a form or an action from search only opens it, filled in, to check and confirm there: searching never changes your budget. After opening a result, Back (Alt+Left, ⌘[ on a Mac, or the mouse's back button) returns to the search as you left it.
- It stays on this computer: search reads only the open budget, sends nothing over the network or to the assistant, and keeps no history of what you typed. With Hide amounts on, amounts stay hidden in the results (Show amounts in this answer shows one answer's), and a match in a memo says Matched memo without showing it.
- The assistant can use another AI service that works with OpenAI's API: in Settings › Assistant, choose Another AI service (OpenAI-compatible), enter its address and your API key, and choose a model. The key is sent only to that address.
- Search all of UrBudget under the search fields of Payees & rules and Learn's glossary, and Search Learn in each page's help. Settings › Shortcuts lists it.

### Changed

- The transactions search matches words in any order and ignores accents, as saved views do; put words in quotes to find that exact phrase. Searching "Reimbursed" or "Reimbursement" finds money paid back, as before.
- In the transactions search, `>50` now finds amounts over 50, not 50 itself, and `<50` amounts under 50. To include the amount, type `>=50` or `<=50` (or `≥`, `≤`). Saved views keep the bounds they were saved with.
- Needs a category counts the same everywhere: the sidebar, Budget, the register it opens, the weekly check-in and the first-month guide all leave out future-dated entries and transfers between your accounts, so some counts may change. Searching the register with the Needs a category chip still finds future entries.
- A saved view made by a newer version of UrBudget stays in Views and asks you to update to open it.
- You can update one device at a time. Everyday changes to personal budgets keep syncing with the previous release. A backup that already uses newer features can still open as a separate copy on this device.

## [1.0.20] - 2026-12-12

UrBudget now speaks 14 languages, and the Forecast is useful from a budget's first day.

### Added

- Twelve more languages: Spanish, German, French, Portuguese (Brazil), Japanese, Korean, Italian, Turkish, Polish, Russian, Simplified Chinese and Traditional Chinese, beside English and Arabic. Settings › General › Language chooses one; months, dates and the keys in shortcuts follow it.
- A due day for monthly targets: the target editor's Due day picks the last day of the month or the 1st to the 31st, and the form's tour has a stop for it.

### Changed

- The Forecast starts from the budget's plan, so it's useful from the first day: monthly targets become bills on their due day (or spread over the month), and the expected income arrives on a payday. Each month of real spending moves the estimate toward what was spent. The everyday amount, income and payday you type are kept with the budget and sync, and each figure says where it comes from.

### Fixed

- Spending over time's Lowest month counts only finished months, not the month in progress.

## [1.0.19] - 2026-12-02

This update teaches the method as you go: a Learn page of short lessons with your own numbers, a practice budget, tours and a weekly check-in, and tips at the moments that matter. It also adds Reimburse, for money paid back, and widgets on iPhone and Android.

### Added

- Widgets on iPhone and Android: Left to spend (what's left in a category and what that is a day, also on the iPhone Lock Screen), Envelopes, Unassigned, Quick add (the payees you use most, filled in), Coming up (bills due in two weeks and whether each is funded), Month (spending against an even pace), and Needs you. A nudge pops up on Envelopes and Needs you when a category is overspent, a bill due this week is short, transactions need a category, a category is running out early or a new month's money waits, and leaves once it's dealt with; each tap opens the sheet that fixes it, filled in. Widgets never change the budget. Settings › Widgets chooses the nudges, hides amounts on the iPhone Lock Screen (on unless turned off) or everywhere, and on Android picks UrBudget's colours or the wallpaper's.
- The assistant on widgets, each part off until turned on in Settings › Widgets: Ask about a nudge, a widget of the assistant's questions with Read a receipt, changes the assistant proposed that are still waiting, and a weekly note it writes on Sunday evenings (one request a week).
- New transaction from iPhone's Control Center, and from Android's Quick Settings and the app icon's long-press menu. A shopping run, started from a category's menu, keeps what's left in that category on the iPhone Lock Screen and Dynamic Island, or in Android's notifications, with + Add.
- On Android, a Bank messages widget counts the texts waiting for review.
- On the phones, the assistant can read a receipt you photograph: its attach menu, and the Assistant widget's Read a receipt, offer the camera (on iPhone, a scanner that finds and straightens the page), your photos, or a file.
- Reimburse: record money paid back for something you bought, all of it or part, on every app. Friends' shares of a dinner, a work trip your employer pays back: choose Reimburse on the purchase, then Full or Partial, and either add the deposit (who paid it back is picked from your payees or added as a new one, as on a transaction) or pick one already in the register, such as a bank file's (one that matches is pointed out, and a bigger deposit is split so the rest stays as it was). The money goes back into the purchase's category, or its categories in proportion, so the spending there nets out. The purchase shows "Reimbursed" or how much has come back, the deposit shows "Reimbursement", and each can be unlinked again. On a computer, right-click a transaction or use the selection bar's More actions; on a phone, long-press it (iPhone), open it, or select it (Android).
- How budgeting works: the method in five short cards, with one small budget worked through them: budget the money you have, give all of it a job, spend and move money when you need to, get ready for big bills, and do it again when money comes in. It's a link on the first screen (ending on Create my budget) and on a budget with no accounts, and the first thing on the Learn page.
- A tour of the Budget page: five stops that light up Unassigned, a category's Assigned and Available, your accounts and the month, each with a sentence on what it's for. Start it from the welcome tip or the Learn page; Escape or Close ends it at any stop.
- Tips for new budgets: one card at the top of Budget at the moments that matter in a budget's first months, each shown once: a welcome offering the two above, a first overspending (with Move money), a new month with nothing assigned, money that came in and waits for a job, a first card purchase, and the first time all of your money has a job. A budget brought over with history doesn't show them, and Settings › General › Tips for new budgets turns them off.
- Learn, a page of its own in the sidebar: How budgeting works to start, about 30 short lessons in four tracks (the method; cards and debt; money moving; using UrBudget), each a few cards with a small worked example and a question to check yourself, ticked once you've seen them. Practice, the weekly check-in and the page tours are there too, and a glossary explains the app's words, with a search, and links each to its lesson. Tips and pages' help open a lesson right where you are.
- How it adds up: a category's details now say what its figures mean with your own numbers: what overspending does next month, why overspending on a card becomes debt rather than coming out of Unassigned, how much of a card's debt is set aside, and what a target still needs. Unassigned's popover and the month's details open the same for Unassigned: what your accounts hold, less what categories hold, this month's overspending and what later months hold back.
- Tips for the method's surprises, on any budget and only when the thing has just happened: more assigned than you have, a card paid beyond what was set aside, overspending on a card, last month's overspending coming out of this month, transactions waiting for a category, a scheduled bill with too little set aside, a first card payment, a move to savings, a refund, money leaving for an investment account, a big one-off that wants a target, a later month started, an account never checked against the bank, and money left unassigned as the month ends.
- Practice: a budget to try things in, kept on this computer and never synced, with ten tasks that tick themselves when the budget shows you did them (buy on a card, pay the card, overspend in cash and on a card, move money to savings, get a refund, fund next month and more), each saying what to notice. Learn's lessons start them with Try it.
- Your first month: a small card on Budget with five milestones (your money is in, all of it has a job, spending gets in, the plan bent, a second month), the next one's button, and a summary of the first month when they're done. Each ticks as soon as you do what it asks (the plan bent however you move money between categories) and stays ticked. It takes the setup card's place once setup is done, and can be hidden.
- Weekly check-in, from the first-month card and the Learn page: add what you spent, give everything a category, check an account against your bank, fix overspending and assign new money, each with what's left to do. A step's button takes you to it and brings you back to the check-in afterwards.
- A ? on Budget, Transactions and Reports opens that page's help: its tour, its lessons and its words. Transactions, Reports and the accounts in the sidebar have tours of their own.
- The transaction form says that money in with a category is a refund to it, and that a transfer to an investment or loan account needs a category.
- A ? on the transaction, account and target forms walks through their fields one at a time: what a payee is and why its category fills in, what money out and in mean, when it's a transfer, splitting, cleared; budget versus tracking accounts and the starting balance; the four kinds of target, how often and when it's due. It starts by itself once per form when the form is opened from Your first month or the weekly check-in, or in practice (not with tips turned off). Escape or Close ends it and leaves the form as it was. Payee and Memo join the glossary.

### Changed

- The first screen's "How this works" link, which opened urbudget.app, is now "New to budgeting? See how it works", in the app. The website's guide stays in Settings.
- Settings › General keeps only the switch for tips for new budgets; learning, the tours and the check-in moved to the Learn page.
- Budget shows one guide card at a time: a tip when one is due, otherwise the setup or first-month card, and in the practice budget only its bar.
- Assistant: a reply comes in at a steady pace, its newest words fading in, and the conversation glides along after it, rather than jumping a few words and a line at a time.
- Assistant cards: a new card rises into place, and applying, undoing, discarding or opening one eases it to its new size while what it now shows fades in. A move you untick dims, "Apply" turns into "Apply 2 of 3" in place, and a spinner shows only if applying takes a moment. Copy shows a tick, a thumb springs as it fills, and the suggestions under a reply come in one after another.
- Forecast: "Coming up" lines with no category read "Unassigned" or "Needs a category" instead of nothing.

### Fixed

- Forecast: a scheduled bill with no category was counted twice in the estimate of everyday spending.
- Register: spending dated after today, and scheduled spending with no category, read "From Unassigned"; they say "Needs a category", and the filter for it finds them.
- Payee rules replaced Unassigned picked on a new transaction, and a rule's preview counted transactions the rule then left alone.
- Assistant: transactions, splits and schedules it added to Ready to Assign were saved as needing a category; and half-written tables and marks no longer flash as symbols while a reply is written.
- A report's list of transactions behind a figure included money moved to or from investment accounts, which the figure leaves out.
- Smaller: the register's CSV export put a tracking account transfer's category on the wrong row; sync conflicts called spending that needs a category "Ready to Assign"; the offer to categorize what an import brought included income; a payee's "Last used" ignored tracking accounts.
- Budget: two amount fields focused at once could take focus from each other endlessly, using a lot of the processor; and an amount field only clicked into wrote its old amount back after an assistant card was applied, which took the card's Undo away.
- Setup: a card's "What you owe" typed with a minus sign made it a credit balance, and a monthly cost or expected income typed with one was dropped; each is now read as the amount it is.
- Covering an overspent category started from an empty Unassigned, so Move would overdraw it; it now starts with nothing chosen.
- A target due once by a date called its date "First due date"; it's "Due date".

## [1.0.18] - 2026-12-01

This update makes every page steadier: pages open on what they last showed and update in place, stepping through months on Budget and periods on Reports is smooth, and fewer things pop in and out.

### Changed

- Reports: going back to Reports from another page opens on the figures it had, and the overview's cards keep their size while their figures arrive, with a spinner only if they're slow to.
- Reports: stepping through periods is smooth. The report keeps its place while the next period loads, and the periods either side are loaded ahead, so the arrows usually step at once. The ring moves its slices to the new figures, bars and the strip's columns grow and shrink, new figures fade in, and the period's name slides in from the way the arrows point. A computer that asks for less motion gets the new figures as they are.
- Reports › Spending: the ring keeps the budget's order of groups and categories, so each slice stays in its place, and keeps its tint, from one period to the next; the list beside it still ranks them. The strip of months turns a page of twelve at a time, so it holds still while stepping through the months it shows.
- Budget: stepping through months is smooth. The window no longer flashes "Updating totals" between months: the months either side are worked out ahead, so the arrows usually step at once, and a month not ready yet keeps the last one on screen, as that month, until it is. Notices that come and go with the month open and fold rather than making the table jump, Unassigned and the month's totals fade to their new figures, Available pills fade to their new colours, and the month's name slides in from the way the arrows point.
- Reports › Spending: on the ring of every category, each category is a solid tint of its group's colour, alternately lighter and darker down the group, in place of ever fainter ones; none looks washed out, and the slice under the pointer comes nearer its group's own colour.
- Reports › Income and Balance sheet: a group's categories, and a section's accounts and holdings, sit further in under it in quieter, smaller type, on a line that joins them to it, and the group's own name is bolder, so the two read apart at a glance.
- Transactions: approving a transaction shrinks its blue dot away rather than dropping it, and the account's count in the sidebar pops to its new number; once the last is approved, a tick shows there for a moment before it goes.
- Budget: what you change stays put. A category you fund in Underfunded (or any view but All) stays where it is until you choose the view again, and a view's tab stays for the month once it's offered. The columns and the month's figures keep their widths, the target meter fills to its new length, Quick assign keeps its figures while it works out new ones and its dialog opens with them in, and what an assignment brings or takes away beside the plan, and the Uncategorized row, open and fold.
- Transactions: the row you add or edit opens out and the rows below slide, rows glide to their places when a transaction is entered, skipped, added or deleted, a new account's register shows at once, and the selection bar eases wider and narrower, and drops away when the selection ends.
- Every page loads the same way. Coming back to a page shows what it last showed at once and brings it up to date in place: Reports' overview (worked out a moment after the window settles, so it usually opens complete), an investment account's holdings and Sync button, a loan's payoff date and interest, Quick assign, Account & sync's plan and devices, Bank sync, Interactive Brokers, the assistant's settings, conversation and list of conversations, the budget templates, Budgets and the budget switcher. Another budget, month, account or filter never shows the last one's figures, not even for a moment: their room is kept until the new ones are in, and figures being brought up to date can't be clicked until they are. Quick work says nothing; slow work shows one thin line under the page header, or a spinner where the content will go when there's nothing to show yet, in place of the "Updating totals" pill and each page's own spinners and "Loading…". A refresh that fails keeps the last figures, which can't be clicked, and says so beside them with a way to try again. Connections and lists kept outside the budget (bank sync, Interactive Brokers, your account and devices, the assistant's models and conversations, the budget library) are read again each time their page opens, and what's worked out ahead waits until you've stopped typing and everything is saved. Figures fade in only when they change, not when a page first opens.
- Fewer things pop in and out. Messages fade away, the sync button keeps its word through an ordinary save and sync, quick saves and checks don't flash a spinner, and the assistant opens without flashing "Checking" and "Loading". Settings, bank sync, Budgets, Payees & rules, the payoff planner and the sidebar's import open what they've read rather than growing in steps, and a line fixed in a bank file's Need attention stays in view.

### Fixed

- Budget: pressing Enter after typing an amount, which moves to the next category's Assigned, no longer loses the keyboard's place there while the month's totals update, and an amount typed there straight away goes in rather than being dropped.
- Budget: when the details beside the plan are taller than the window, they scroll rather than squeezing Edit target.

## [1.0.17] - 2026-11-30

This update puts a report's months on the page, with a strip of months and a ring of every category over Spending, counts money borrowed from a broker as a debt, and makes sync safer for investment values and recovery codes.

### Changed

- Reports: the months a report covers are on the page, not inside Filters. The period's name opens a year of months to go to, keeping the period's length (a quarter, a year or a run of months around the month chosen), the arrows beside it go to the period before and after, and Month, Quarter, Year and 12 months set how long it is; three or six months, all dates and a custom range are under More. Over Spending's Category, Payee and Calendar views, twelve small columns show each month's spending, or with a group open, that group's: a column goes to its month, and a single month says how it compares with the one before. Those views open on the budget's month.
- Reports › Spending › Category: a Group / Category switch puts every category on one ring, each in a tint of its group's colour, with all of them ranked beside it. The choice is remembered. A list of nine or more shows six, with Show all for the rest, and the ring stays beside the list as it scrolls.
- Reports › Spending › Category for a single month shows its average a day (this month's, over the days so far) in place of a monthly average that repeated the total.

### Fixed

- A value recorded for an earlier day on an investment account is no longer lost when another device recorded a later one for the same account before the two synced.
- Making a new recovery code while the connection drops no longer risks leaving you without a working one: if the code was made after all, the app shows it once it has synced.
- When sync asks which version of a change to keep, amounts are shown in the currency of the budget it asks about, not the one that is open.
- Reports › Balance sheet: in a narrow window, What you own and What you owe stack instead of cutting off their shares.
- Reports: once the assistant had loaded, its printed-report styles indented every ranked list on the Reports page and spaced its rows apart. They now apply only to the assistant's reports.
- Reports: a custom range typed as text (a Mac has no month field) can't be applied until both months read as a month, such as 2026-11.
- Money borrowed from a broker (cash below zero in a margin account) is counted as a liability. The Balance sheet lists it under Lines of credit as "Margin loan at" the account, and Net worth's assets and debts include it; before, it was a negative line among the assets, so both sides read too low. Net worth itself is unchanged.

## [1.0.16] - 2026-11-26

This update gets sync going again on a computer that says "Sync paused" since your account moved to the new sync.

### Fixed

- A computer that already synced when another of your devices moved the account to the new sync showed "Sync paused" on every budget, with no way to resume it. After this update it syncs again by itself, and the changes it was holding upload.

## [1.0.15] - 2026-11-25

This update brings sync without a passphrase, a guided setup for a new budget, and an assistant that can do more.

- Sync without a passphrase: turning sync on makes a recovery code to keep, and a new device is added by scanning or typing a code from one that already syncs. Accounts with a passphrase keep it.
- Account & sync is simpler, and lists the devices that sync with when each last synced.
- Every budget syncs unless you keep it on this computer.
- A new budget is set up in five short steps, from a choice of category templates, and ends with its money assigned.
- The assistant can add and change accounts, delete categories, schedules and payee rules, and take you to what it's talking about.
- On a Mac, the app draws its own title bar, dark in dark mode.

### Added

- Sync without a passphrase. Turning sync on makes a recovery code, shown once and kept on this computer until you say it's saved. To add a device, choose Add a device on one that syncs: a phone scans the code it shows, with UrBudget or its own camera, and a computer has its 24 characters typed in. A computer that doesn't sync yet shows its own code for a phone that syncs to scan and approve. The recovery code unlocks a device when no other is at hand, and New recovery code makes another without a reset. An account that has a sync passphrase keeps it, and gains adding devices by code.
- Account & sync lists the devices that sync with the account and when each last synced. A device a reset cut off leaves the list until it's added again, and says why it asks to unlock.
- Setting up a new budget: after Create my budget, five short screens ask about your accounts, your categories (from a template, with any left out or added), what a month costs, the jobs for your money and how it will be kept up to date, and end with the money assigned. Skip setup leaves a setup card on Budget that picks up where you stopped, and New budget offers Set it up step by step. The first screen starts in this computer's currency and date format, with Look around a sample and I already have a budget (YNAB, a backup file, or sign in and sync).
- Category templates wherever a budget is made: Everyday basics, Keep it simple, Family, Student, Self-employed, or No categories.
- Send feedback in Settings › General › App starts an email to support@urbudget.app.
- The assistant can do more in the budget, each as a card you apply: add an account (a bank account, cash, a card with its limit, or a tracking account), rename one, change its type, close it or open it again, set a card's credit limit, and correct a starting balance; delete a category with its history moved to another; delete a scheduled transaction; and remove a payee rule.
- The assistant can take you to what it's talking about. It opens the page, the month with its categories marked, an account's transactions, or the transactions it found, selected. The window goes there as the reply arrives, and the card's Show in the app goes back to it.
- Bank texts on Android: one text can be a transaction in parts, such as a deposit paid back with its profit: the money back is a transfer from the deposit's account and the profit is income. The reading gives the parts when a text or your note has the figures, and the assistant in chat can list the open review's rows and change one.

### Changed

- Every budget syncs unless it's kept on this computer (New budget's option). A budget made before sync was turned on now uploads too.
- Account & sync is one short page: the account, one line saying how sync is with Sync now, the devices, only the budgets that need something, and the rest under More.
- Resetting sync puts this computer's budgets back into sync by itself. Other devices keep their copies to recover, as before.
- The assistant can propose deleting transactions it found for you, not only ones you attached to your message. The card still lists each one, and nothing goes until you confirm.
- Assign money opens with no amount, and says how much is unassigned. The setup card's Assign your money step is done when nothing is left unassigned.
- Settings and the assistant say Unassigned, as the budget does, instead of Ready to Assign. How this works is a row in Settings › General › App.
- A budget made from New budget, or synced from another device, gets the setup card too while it still needs setting up. Its unused categories can be left out in step 2.
- On a Mac, the app draws its own title bar, as on Windows, so it's dark in dark mode. Settings rows are evened out, and "Install updates by themselves" is "Auto update".

### Fixed

- On a Mac, the Settings tabs jumped sideways when a page started or stopped scrolling.
- The first launch's new budget and sample started in Saudi riyals and ISO dates whatever the computer's region; they start in this computer's currency and formats.

## [1.0.14] - 2026-11-22

This update brings Interactive Brokers holdings and new investment reports, and makes the new sync sturdier.

- New: holdings from Interactive Brokers. Each broker account gets a Holdings page with its value, gain and return, what's held, its income and costs, and its trades and dividends.
- Reports have an overview, and money moved into an investment account counts as investing, not spending.
- An account still on the old sync can move to the new one in Settings › Account & sync. A computer that's already unlocked doesn't need the passphrase.
- Sync fixes: a budget no longer splits in two when a second device moves to the new sync, and a copy restored from a backup can upload again.
- Signing in to ChatGPT for the assistant no longer fails now and then.

### Added

- Interactive Brokers holdings, from a Flex query: a step-by-step guide shows where to find the Query ID. Each broker account's Holdings page shows its value, money put in, gain and return, what's held with its kind of instrument and currency, income and costs, and trades and dividends by holding. Sync keeps the account's month ends from the broker's values, as Starting value, Market change and Money moved lines; transfers the broker counts a few days later show as in transit.
- Move to the new sync: when an account can move, Settings › Account & sync offers it. It says that every device needs desktop 1.0.11, Android 1.0.1 or iPhone 1.0.1 or later before moving, and asks for the passphrase only if this computer is locked. A computer that was unlocked on the old sync stays unlocked when another device moves the account.

### Changed

- Six reports with an overview and one filter line. Money moved into investment accounts counts as investing, not spending, in Spending, Income, the forecast and the assistant. The Balance sheet and Allocation show instruments and their own currencies.

### Fixed

- After another device moved an account to the new sync and uploaded a change, a computer that moved later downloaded the budget beside its own copy: two budgets with one name, and the open one no longer syncing. It now links its copy to the account's budget and merges what it missed. A copy that still can't be linked says so instead of reading "Only on this computer".
- Trashing or restoring a budget while an upload hadn't been answered could stop that computer's uploads for good, with "A lifecycle receipt changed." on every sync.
- Resetting a forgotten sync passphrase failed on an account still on the old sync. It now resets there, and the account moves at its next unlock.
- A data folder restored from a backup, or copied from another computer, could never upload again. It now registers as a new installation and syncs.
- Changes from other devices could wait for good behind a budget left open in a copy of UrBudget that had closed, while the budget read "Synced". They now wait only for budgets open right now, and a budget held back reads "Waiting".
- A deleted or skipped one-time scheduled transaction came back after a sync merge.
- Signing in to ChatGPT for the assistant failed now and then ("didn't finish registering UrBudget", or "didn't match this attempt") when the browser's request arrived in pieces.
- On Linux, a newly installed copy was counted as one already in use in the anonymous usage counts (Settings › Privacy & data), so it never showed as a new copy. A copy is now new until it has a budget library, whatever else is in its data folder.

## [1.0.13] - 2026-11-16

This update adds a Linux version. Nothing else changes on Windows and macOS.

- New: UrBudget for Linux, as an AppImage and as a .deb for Debian and Ubuntu, on 64-bit Intel and AMD computers.
- The Linux version is new. If something doesn't work on your system, write to support@urbudget.app.

### Added

- UrBudget runs on Linux, on 64-bit Intel and AMD computers: an AppImage that runs without installing, and a .deb for Ubuntu 22.04, Debian 12 and later.
- On Linux, sign-ins, YNAB tokens and bank sync connections are sealed under a key kept in the system keyring (GNOME Keyring, KWallet, KeePassXC). Where no keyring is running they aren't remembered: a sign-in lasts until UrBudget closes, a YNAB token is pasted each time, and bank sync isn't offered.
- The AppImage updates itself like the Windows and macOS apps. A copy installed from the .deb downloads its updates and installs them when you choose Restart to update, which asks for your password.

## [1.0.12] - 2026-11-15

This update makes the assistant far more capable, lets it run on a model you host yourself, and makes Microsoft Store updates sturdier.

- The assistant can propose many more kinds of change, each a card you apply and can undo: transfers, splits, another date or account, categories and groups, targets, scheduled transactions, and deleting transactions you selected. Cards keep up with your budget and move with Undo and Redo.
- New: the assistant can use a model you run yourself with Ollama, LM Studio or a similar server. Choose Your own model in Settings › Assistant. Nothing goes to an AI company and no key is needed.
- The assistant keeps notes for each budget, asks with buttons when it needs you to choose, shows figures on cards and suggests what to do next. Conversations can be renamed, searched and continued.
- Before your first message to a service, the assistant says what gets sent and to whom.
- Credit card accounts can carry a credit limit and show the credit left.
- Reports remember what you've hidden and say so, and each bank-import line says what it will do.
- Microsoft Store updates show their progress, and a stalled one says so instead of staying on Downloading.

### Added

- On the desktop, the assistant can use a model you run yourself: choose Your own model in Settings › Assistant and type the address of Ollama, LM Studio, llama.cpp's server or another server that speaks OpenAI's chat completions API. Nothing goes to an AI company, and no key is needed. The model has to be able to use tools, and needs a context of at least 32K tokens. Images are sent to models that can read them; PDFs aren't sent.
- On the phones, the assistant's proposals can be changed before they're applied, as on the desktop: a part is left out with its checkbox, or given another category or amount with its pencil, and Apply makes what's left ("Apply 2 of 3"), still as one undo step. Use the assistant's version puts it back as proposed. An import's fixes work the same way.
- The assistant can propose more kinds of change, each a card you apply and can undo: a transfer between two of your accounts; another date or account for a transaction; a transaction split across categories; adding, renaming, moving or hiding categories and groups, and setting or removing a target; adding, changing, pausing, entering or skipping a scheduled transaction; and deleting transactions, but only ones you selected and sent with your message, on a red card that lists each one. A reconciled transaction keeps its date and account and is never deleted this way. Deleting a category or a schedule stays in the app.
- Ask the assistant to remember something ("the joint account is the one we call House") and it proposes a note. Notes are kept in the budget, so they sync with it, and go to the service with every message. Settings › Assistant › Notes for the assistant lists them, to add and remove your own: up to 30, of 200 characters each.
- When the assistant needs you to choose (which account, which month), it asks with a card whose answers are buttons. It can also answer with a few figures on a card, each with a bar.
- Show in the budget on a card goes to what it's about: the register with those transactions selected, or the Budget page on that month with those categories marked.
- Under the last reply, up to two things waiting in the budget are offered as buttons: overspending to cover, transactions without a category, imports to approve. They're counted from the budget, not by the service, and nothing is sent until you press one.
- Conversations can be renamed and searched, and the open one's name is at the top of the panel. One that has grown long offers Continue in a new conversation, which starts from the last things said and what became of the proposals.
- The conversation list shows how many tokens the open conversation has used.
- A reply has a thumbs up and a thumbs down, kept with the conversation on your device. A report about a reply can include a line of details (which tools the reply used, the service and model, the app's version, the language): it's shown in the form, to change or remove before it's sent.
- Before the first message to a service, and again after you change service, the assistant says what gets sent and to whom, with the switch for sharing memos, on the three apps.
- A line above the message field says what goes with the message (the page and month, an account or category, selected transactions, the file being imported), and each part can be taken off. A sent message shows what went with it.
- A credit card account can carry its credit limit, set in the account form, and then shows the credit left: the limit plus the balance, negative once you're past it.
- On Android, Ask the assistant on a selection in the register and on a category. On the phones, Categorize with the assistant after a bank import and Cover with the assistant on an overspent month, as the desktop has.

### Changed

- An assistant's card says what it offers now and what it has to say in one place. A waiting card is kept up to date with the budget: when a change you made since would alter it, the card is made again and says so, so Apply applies what's shown. A card the assistant corrects is replaced by the new one rather than left beside it.
- A finished card folds to a line that opens to show its rows as they were applied, and when. A discarded card can be restored, and one that couldn't be applied offers Ask for a new version.
- Reports, spreadsheets and converted bank files are things the assistant made, not changes: they keep their own buttons (Preview, Print or save as PDF, Excel, Open, Save, Review import) and have Remove in a menu in place of Apply and Discard.
- Leaving a row out of a card, or changing its category or amount, shows at once; Select all, Select none and Only the ones to check appear on a card with more than five rows.
- On the desktop, Undo and Redo move an applied card with them: undoing its change marks the card undone, and it can be applied again. On the phones, a card's Undo shows only while its change is the one Undo would take back.
- The phones show what the assistant is doing while it works, and format a reply as it's written.
- The conversation follows a reply only while you're at its end; otherwise Jump to latest takes you there.
- Stop keeps what was written so far. A reply cut off at its length limit says so and offers Continue.
- When something goes wrong, the message has the button that helps: sign in again, open the settings, see your usage, try again, or start a new conversation.
- A message can be 20,000 characters, counted as characters whatever the language.
- With a Claude key, a conversation's instructions and tools stay as they began, and its requests are cached, which costs less. Not yet tried against Claude.
- "Save as PDF" reads Print or save as PDF, and the plan notice says UrBudget.
- Reports remember, for each budget on this computer, which accounts and categories you've left out, and a line under the filters names them, each with a way back in. The donut's total fits inside it, and the weekday chart says what its bars count.
- Each bank-import line says what it will do: match a transaction already in the budget, add it as a new one or as a transfer, or skip it. A line that may already be imported, or looks like a transfer, asks you to choose, and a renamed payee shows the bank's name beside yours.
- Microsoft Store updates show their progress, and at 100% say Windows is still finishing. A download that stops moving for two minutes is cancelled with a message, Open Microsoft Store stays available, and your budget is saved and stays locked until Windows has finished installing.
- The title bar shows the UrBudget wordmark beside the logo.
- The page your browser shows after signing in with ChatGPT has UrBudget's look, light or dark.
- Arabic had a reviewed pass over grammar and glossary terms, with one wording across the apps.

### Fixed

- On Android, the chat assistant could search bank texts with a service or model you hadn't allowed in Bank messages. It now reads them only under that permission.
- One-time codes are left out of what a search of bank texts gives the assistant, and the answer says how many were left out.
- A card that adds transactions from bank texts keeps which texts, not their words, and reads them again from the phone when it's applied.
- A photo sent to the assistant goes without its location and camera details (JPEG and PNG).
- A file chosen for a message and taken off again, or never sent, is no longer kept in the budget's folder.
- On the desktop, closing the assistant lost the message being written, and a request made from a page (Ask the assistant about these) could ride along with a later message. The draft, files and selection are now kept, and a request is used once.
- A card naming a transaction deleted since keeps the rest instead of failing whole.
- On the desktop, a card whose change couldn't be made no longer reads Applied.
- A step that failed no longer shows the tool's own message, written for the model.
- On Android, Back with the assistant open over a bank import closes the assistant.
- An import's fix card says which fixes didn't take and keeps saying it, in place of a message that went away.

## [1.0.11] - 2026-10-29

This update improves budget recovery, sync conflict review, and bank-file imports.

- The budget library shows clearer availability, recovery, and sync states.
- Interrupted storage upgrades can resume while preserving budgets, backups, assistant history, and recovery drafts.
- Sync better protects unsaved edits and rejects conflict choices after the reviewed data changes. Monthly assignment conflicts show category changes, totals, and their effect on Ready to Assign.
- Bank-import review supports explicit transfer destinations and calculations in amount fields, using your budget's decimal format. Stale edits cannot partially change an import row.
- Fixes compatibility with existing sign-ins and syncing when no budget is open.

**Upgrade compatibility:** This update changes on-device storage. UrBudget 1.0.10 and earlier cannot open upgraded files; use this version or a newer compatible build.

The new cloud-library sync protocol remains disabled pending a separate rollout.

## [1.0.10] - 2026-10-27

### Added

- UrBudget speaks Arabic, on the desktop and the phones. On the desktop, Settings › General › Language chooses System (the default, following the computer), English or العربية, and switches in place; the phones offer the same choice through the system's per-app language. In Arabic the whole window runs right to left, while amounts, dates and names keep their own direction; digits stay 0–9, and a new budget gets Arabic starter categories. Your budget's names, memos, number and date formats and exports are never translated. On a computer already set to Arabic, UrBudget opens in Arabic after this update; choose English there to keep it in English.
- Updates install themselves. A new version downloads in the background, then installs once UrBudget has sat unused in the background for a quarter of an hour with nothing to lose: no unsaved change, dialog or form open, no import under way (on its page or not) and nothing unsent in the assistant. Your budget is saved first, and UrBudget reopens on the new version. A copy from Microsoft Store also installs a downloaded update when you close it, keeping your budget locked from the save until the window goes. Settings › General › Install updates by themselves turns this off; updates then wait for Restart to update.
- When Windows wants your permission for a Microsoft Store update (the Store's automatic app updates are off, or the connection is metered), the update waits for you, and Install Store update asks. UrBudget never asks by itself while nobody's there.
- An update that installed by itself but left the same version running isn't tried by itself again for three days; installing it by hand still works.
- The first time UrBudget opens after an update, it says which version is now running.
- On the desktop, entering transactions by keyboard takes fewer keys. In a new transaction, Tab goes on to the next field you're likely to need, by the payee's latest transactions. Choosing a payee fills in its default category, else its latest one (Unassigned for pay you leave to it); Tab goes past it when it's the default, or the only category the payee's latest 10 categorized transactions had, and stops there to check it otherwise. Tab stops at the memo only when more than half of the payee's latest 10 transactions you typed in had one (a bank's text on imported ones doesn't count), and goes to Inflow rather than Outflow for a payee money usually comes from. Then come the cleared mark, Save & add another and Save. Shift+Tab still steps back through every field.
- ← and → move to the field beside once the caret reaches the end of the text, in a new transaction or one being edited, and past the Account field in All accounts without changing it. The field you arrive in is selected, so typing replaces it and the next arrow goes on.
- Entering several transactions in a row: once one is saved with Save & add another (Shift+Enter), Enter saves and adds another too, keeping the date, until Esc closes the row. The button Enter presses is the blue one, and the row counts how many were added.
- A payee's last amount is suggested in its amount field until you type one: Tab or → takes it, and Enter fills it in for you to see before the next Enter saves.
- Type + first in Outflow to make it money in, or - first in Inflow to make it money out: the field switches as soon as the sign is typed. A sign put in front of a sum already there (-5+10) leaves it where it is, as it adds up there.
- Alt+C (⌃C on a Mac, where ⌥C types ç) clears or unclears the transaction being entered or edited, from any of its fields. With the cleared mark itself focused, Space or C does it, and the hint below says so.

### Fixed

- Enter on one of the editing row's buttons (Cancel, Save & add another, Split, More options) presses that button. It used to save the transaction and close the row, even on Cancel.
- A payee's last-used category (filled in for a new transaction, and shown on Payees & rules) is its latest transaction's with one category, even when a later one was split. Depending on the order transactions were stored in, it could be an older one or none.

## [1.0.9] - 2026-10-24

### Added

- Importing a bank file no longer stops at a line it can't read. Every line of the file is shown with what became of it: it reads, it needs attention (a date or an amount that doesn't read, and why), or it's left out (pending, declined, another account's, in another currency, a balance or a total, a correction). Lines that need attention stay out of the import until they're fixed; the rest go ahead. On the desktop, importing is a page of its own with every line in a table like the register's: click a line and click it again (or press Enter) to edit its cells, saved with Enter; select several (with Ctrl, Shift or their checkboxes) to include, leave out or put them back together; choose what a column holds; and each line's actions (Fix, Include, Leave out, Use as the header row, Undo) sit at its right end, opening when the line is pointed at. It opens by itself only when something needs it; otherwise the review says what was left out, a click away. On the phones, the lines that need attention, those left out and those changed are listed, to fix a line's date, payee, memo or amount, include it, or undo the change.
- Fix with the assistant: the assistant is told the lines that need attention and proposes fixes from what the file itself says (another of the line's cells, the statement's totals, what you tell it), each with its reason. Applied, each fix goes only to a line that hasn't changed since, and the lines it fixed are marked.
- The assistant's proposals can be changed before they're applied. Each part of one has a checkbox to leave it out, and a pencil to give it another category or amount; Apply makes what's left ("Apply 2 of 3"), still as one undo step, and the assistant is told what you changed. Every part is listed (a long one a few rows at a time), and edits show each value as it was and as it will be ("Uncategorized → Dining out"). Use the assistant's version puts it back as proposed. For now this is on the desktop; the phones list every part too.
- Money back from a shop you bought from in the last 90 days is offered as a refund of that purchase ("Refund of Amazon EU · 23.99 on 7 Oct"), and takes the purchase's category when it comes in without one. When several purchases match and their categories differ, it's only marked as a possible refund. This also applies to transactions downloaded through bank sync.
- A file with several accounts' transactions (RBC, comdirect, an OFX or CAMT.053 with several statements) lets you choose which account's lines to import, and the account you import into remembers it, with the workbook sheet it was read from. comdirect's card and depot sections are read by their own columns, and each account is known by its heading, the same from one month's file to the next.
- When a file's dates don't say whether the day or the month comes first, the import asks once (is 01/02/2026 1 February or 2 January?) before anything goes on to the review. An OFX whose every amount that reads is positive asks whether its transaction types tell money out, rather than guessing, when an amount it can't read could be the one that decides.
- A CAMT.053 batch whose payments don't add up to its entry can be imported as the one entry instead, and a batch imported one way is never imported again the other way.
- Choose which CSV column holds the date, payee and amount when a bank names them differently. Each account remembers its columns, date order and signs for its next file.
- Importing an account's statement offers to pair a row with the uncategorized entry it mirrors in another of your accounts, within five days. Both become one transfer, so money moved between your accounts isn't counted as spending or income. A pair is chosen for you when the bank's text names the other account, matches earlier transfers between them, or recurs the same way throughout the file (a weekly top-up); otherwise it's suggested, and Pair suggested transfers takes them all at once.
- Add them as new and Skip them decide every row still waiting for a choice.
- Statements in Japanese, Chinese, Russian, Ukrainian, Hebrew and Arabic: their column names are known, and a file that isn't UTF-8 is read in the encoding its bytes fit (Shift_JIS, GBK, Windows-1251, -1255, -1256 and the European ones), however the bank saved it.
- Import Excel and OpenDocument statements (.xlsx, .xls, .ods): the sheet that looks like a statement is read like a CSV, with its dates and amounts as the workbook holds them. A ZIP of statements, such as a bank's daily CAMT.053 files, imports in one go.
- Choosing a PDF statement says it needs the assistant, and Read it with the assistant opens it with the PDF attached, on the desktop and the phones, instead of failing to read it.
- Import CAMT.053 (ISO 20022 XML) and MT940 statements, the formats many European banks offer beside CSV. A batch the bank booked as one entry comes in as its payments, the payee is the other party, and the purpose text (SEPA's SVWZ+, Dutch banks' /REMI/) is the memo.
- Once a day, UrBudget counts itself as in use on urbudget.app: only whether this is the copy's first opening, or its first today, this week or this month, with its version, system, whether it came from the Microsoft Store and the week it was first opened. Nothing identifies you, the computer or your budgets. Settings → Privacy & data → Count this copy as in use turns it off.

### Changed

- An account's Import, Export and (for an account linked to its bank) Sync sit in the page header beside undo and redo, leaving the register's toolbar to the list itself. Its search bar stays one line: compact until it's first clicked, it widens as it opens and stays wide, its filters scrolling sideways rather than taking another line. In a narrow window, Scheduled, Filters and then Add transaction show only their icons rather than the toolbar wrapping.
- Exports are saved where you choose: a save panel opens in Downloads with a suggested name, rather than the file going into the budget's folder in the app's data. This applies to the full backup, the recovery draft, transaction and report CSVs, the YNAB export, the bank-file template and the assistant's spreadsheets and converted files.
- CSV imports read more banks' exports as they come: Revolut's (leaving out declined and reverted payments, and taking off fees), column names in German, Dutch, French, Spanish, Italian, Portuguese, Polish, Baltic and Nordic exports, account details above the header row, totals and balances under it, dates with times, dots or month names, debit columns written with a minus, amounts marked CR or DR, and a column saying which way an unsigned amount went.
- A CSV without a header row, or with column names UrBudget doesn't know, has its columns found by what's in them, including money out and money in in columns of their own (as TD and CIBC write them).
- A CSV with every account's rows, each saying whose (as RBC exports), imports the first account's. Where a bank names the other party in a second description (RBC's Description 2, Scotiabank's Sub-description), that's the payee, and the first description is the memo.
- Plain-text statements laid out in columns lined up with spaces (as BBVA México's) are read.
- Pending rows are left out until the bank books them, so they aren't imported twice; you can include one anyway. A file with several accounts' transactions (as comdirect exports) starts with the account you imported last time, else the first in the budget's currency; a file that mixes currencies (PayPal, Wise) imports the rows in the budget's, and shows the others for you to include with their amount in your currency.
- Files already imported are still recognised. A line 1.0.8 read another way (its payee from another column, a reference in the memo, a fee now taken off, spaces tidied) is also known by the ID 1.0.8 gave it, so the transactions it imported aren't offered again. A line fixed by hand is also known by the line as the file writes it, so importing the same broken file again finds it imported.
- A file the assistant converted from a PDF is read the standard way, whatever the account's own files are like, and doesn't change what the account remembers.
- A card's statement that's mostly money in ticks Purchases are positive for you.
- The payee is the other party's name where a statement has a column for it (a merchant, a payee, the side of a transfer that isn't you), rather than the bank's description.
- Statements saved in UTF-16, as Excel writes them, or in an older encoding keep their letters, accented or not.
- Alipay and WeChat Pay statements read which way each amount went from 收/支, and leave out moves between your own balances. Refused (Geweigerd), only authorised (Autorizzato), closed (交易关闭) and held (等待确认收货) rows are left out until they're booked, like other pending ones.
- In a file without a header row, a running balance beside a signed amount (CommBank's) isn't taken for the amount, and a total row under the transactions doesn't hide them.
- Fees in columns of their own (ConversionCharge, Commission, Сума комісій) are taken off the amount, and a dash in a cell counts as empty.
- Dates without a year (FNB's '26 Sep') are the latest such day that isn't more than a month ahead.
- An OFX correction that deletes an earlier line is applied rather than imported, and OFX names in CDATA and files with an empty currency read. A QIF file with an empty first record reads. CAMT.052 account reports read like statements, and a returned direct debit names its creditor.
- When a file's dates fit only one order, they're read that way, whichever order was chosen.
- Files saved with old Mac line endings, and files whose columns come in another order, read the same as any other.
- A statement imported into an account that already holds thousands of the same charge previews in seconds; each row lists the 50 nearest possible matches.
- A statement is read as the format its content says, whatever it was chosen as or however it's named (an MT940 file saved as .txt, an OFX file saved as .csv).
- OFX files with several accounts import the first account's; two transactions with one bank ID are both kept; zero-amount lines are left out; a payee written only in the memo becomes the payee; and a bank that writes every amount as positive has its debits read from the transaction type.
- Quicken's every-account QIF export imports the first account's transactions, skipping its category and class lists. Amounts written only as U, and a last record without its closing ^, are read too.
- Dates with the month as a word in German, Dutch, French, Spanish, Italian, Portuguese, Polish or a Nordic language ("15. Okt. 2026", "15-ene-2026"), with a time after them, or as a spreadsheet's day number (46310), are read.

## [1.0.8] - 2026-10-22

### Changed

- UrBudget is now free and open source, with nothing locked: there's no trial, license or read-only mode any more.
- Sync, the only paid part, is $3 a month.

## 1.0.7 — 2026-10-21

### Added

- Manage multiple saved YNAB access tokens and choose plans by name.
- Review differences before saving a YNAB import, with an option to ask the assistant for help.
- Compare monthly targets with your expected income.
- Check for and install updates in Microsoft Store copies of UrBudget.

### Changed

- Clearer target deadlines and funding progress.
- Easier transaction selection and simpler menus in the register.
- Smoother budget updates without the page shifting while totals refresh.

### Fixed

- More reliable YNAB imports for split transfers, loan interest, hidden categories, and different currency and number formats.
- Upcoming scheduled transactions in YNAB export files no longer count toward imported balances.
- More accurate Ready to Assign, target calculations, Quick Assign suggestions, and Age of Money.
- Uncategorized spending is included consistently in monthly budget totals.
- Clearing or replacing a transaction's category now saves correctly.
- Previously imported bank transactions can be matched when importing from another source.
- YNAB imports preserve your chosen token and budget name, and correctly apply your choices when reviewing changes.

## 1.0.6 — 2026-10-20

- Loan payoff previews discard results when their inputs change. Card and loan payment dialogs preserve the existing payment when retrying a failed save.
- Bank previews reject invalid dates and unsafe draft amounts before matching transactions. Failed or superseded account-deletion attempts preserve cloud copies until the deletion commits.
- Uncategorized-spending filters refresh after midnight, and split transfers mark every affected budget account correctly.
- Calculation errors keep month navigation, undo, reload and recovery export available. Reports and forecasts hide obsolete results after scope changes or failed refreshes and provide retry controls.
- Retained import metadata no longer merges report transaction counts or skips loan interest. Loan inputs are validated before ledger arithmetic, and scheduled imports reject unknown category references.
- Validate credit-card payment links across edits, imports and sync; preserve paired categories and prevent account-kind changes that would reinterpret existing transactions. Loan payments entered from either transfer side post interest once.
- Quick Assign includes scheduled card payments, weekly funding deadlines and intermediate future shortages. Expired targets stop asking for funding, while snoozed targets still show scheduled needs and overspending.
- Calculations refresh at month rollover, discard obsolete queued reads and offer a separate retry after a calculation failure. Quick Assign shows native resulting balances and rejects confirmations queued across a changed month.
- Selected-month calculations build fewer historical summaries, use credit-only reusable buffers and share schedule indexes. Reports sweep the ledger once, and derived reads release the database lock before calculating.
- Age of Money counts original cash outflow transactions consistently across split representations. Loan payoff searches reject invalid or impossible requests; imports, targets, schedules and forecasts reject malformed dates, unsafe totals and excessive expansion before returning a result.
- Credit-card transfers to tracking accounts reserve payment cash correctly, while card-to-card debt transfers leave payment envelopes for manual reassignment. Positive card balances no longer silently drain assigned payment reserves or let later transactions spend the same cash twice.
- Underfunded Quick Assign covers existing card debt without requiring a target. Same-day card funding respects recorded creation order, and future refill targets use the calculation's reference month consistently.
- Split-transfer expansion copies only each leg's own split, reducing allocation work for large split transactions. See the [Rust engine audit](../docs/RUST-ENGINE.md) for benchmark results and YNAB compatibility limits.
- Reports distinguish missing categories from intentional Unassigned income adjustments. Imported YNAB starting balances stay out of period income, and explicit Unassigned choices survive imports and later edits.
- Desktop and phone reports include net refunds, use split payees consistently, and count transactions once. Income stays visible when filtering expenses; uncategorized spending has its own review link. Budget surplus, cash flow and credit-card payment activity now explain what their totals include.
- YNAB imports identify credit-card payment categories by their protected payment group as well as the account name, so an ordinary category with the same name stays ordinary.
- Reordering accounts no longer changes credit-card payment reserves. Funding follows outstanding purchases, including refunds, while cash overspending keeps priority.
- Amount entry respects decimal-comma formats throughout desktop and phone forms. Retrying a money move after a save failure saves the existing move once, and typing "today" uses the current date.
- Target edits clear incompatible timing settings; weekly and annual meters show this month's funding progress. Underfunded Quick Assign uses actual due dates, including biweekly targets, and can retry failed previews.
- Account forecasts use the selected accounts' spending history, and opening report transactions in the register keeps the complete report scope. Payees support keyboard selection and render large lists efficiently.
- Bank imports distinguish split-transfer legs and source totals, recognize more ID-less transaction details, and let you deliberately import an ambiguous duplicate once. Copies and new scheduled occurrences do not inherit previous bank matches.
- Large budget calculations, bank-import previews and YNAB plan exports reuse indexes and history instead of repeating full scans.
- Cloud sync binds transfers to the signed-in account and passphrase generation, preventing stale uploads after a reset. Credential failures leave account and key changes safely locked. The companion API also protects concurrent login codes and storage limits, handles delayed refunds and deletion callbacks, and routes Google subscription management to Play.
- Preserve the selected repeat frequency when opening a transaction's More options form, and choose an open account when adding a schedule from a closed account's register.
- Protect saved credentials when Android cannot read its encryption key. Running app copies observe credential replacements and deletions, and migrating older credentials preserves newer values saved by another copy.
- Use Android's supported file locking so the phone can create and update its encrypted credential vault.
- Handle future transactions with long imported IDs without blocking other scheduled transactions from posting.
- Transactions on the same date are listed in the order they were added, the latest on top, in registers, activity and report lists, the payee page and exports. Bank-synced transactions use the bank's own time, and imported files keep their statement's order. Transactions you already have keep their current order.
- Flagged transactions keep the column divider beside their flag, and unflagged ones show a hollow flag to click.
- Spending with no category says "Needs a category" in the register, instead of looking like money taken from Unassigned on purpose. The Budget page says how many need one and opens them, accounts with any are marked in the sidebar, and `is:uncategorized` finds them. Uncategorized cash spending reduces Unassigned; uncategorized card purchases add debt without reserving payment cash. Spending can now be saved without a category, as in YNAB, and emptying the category field leaves it empty instead of putting the last choice back. As in YNAB, Unassigned is offered in the category picker for income ("To Unassigned"), not for spending.
- The budget table puts each category on one line. A target meter fills the space between the name and its amounts, what's still needed sits beside Assigned, and only overspending is solid red. Group rows read as headings, a checkbox selects several categories, and each row's menu sits at its end.
- Loans live on their accounts. A debt account's interest rate, payment, escrow or fees and payment category are set in its account settings, where terms from a YNAB import are offered to use. Its register shows what's owed, the payoff date and the interest still to pay, with Record payment and a Payoff planner that tries extra or one-off payments, charging the month's interest the way a recorded payment does, without changing anything. The loan's payment category shows the same in the budget inspector. The separate Loan planner page is gone: open "Loan details & payoff…" from the account's menu.
- The sidebar uses one text size, so account names no longer look larger than everything else. The selected item has an accent bar, and unapproved counts are softer.
- Reports are picked from Spending, Income and Wealth in the page header, with that group's reports as tabs, so charts use the full width.
- A new light theme in the style of macOS: a white page, a soft grey sidebar, finer lines and a clearer blue, with every text colour meeting contrast guidelines.

## 1.0.5 — 2026-10-19

- On a Mac, saved sign-ins, keys and tokens no longer ask for your Keychain password one by one. They're kept together in one encrypted file whose key is UrBudget's only Keychain item. On Windows the file is sealed with Windows' own encryption for your account instead of each secret appearing in Credential Manager. What you've already saved moves over the first time it's used.
- Cloud Sync merges independent edits from different devices and lets you resolve conflicting changes by record, while retaining the local-edit safeguards.
- Phone layouts retain touch selection, the transaction keypad, sheet dialogs and Android Back navigation alongside the desktop interface.
- Android Back dismisses the amount keypad before closing a transaction, preserving the draft and calculating the entered amount.
- Android packages no longer advertise TV support.
- Protect local edits when cloud downloads, scheduled posting and background database checks overlap with changes. Sync stops safely if the open budget changes during a transfer.
- Retrying a failed transaction, recurring transaction or card payment keeps the same entry instead of creating a duplicate. Retrying a failed budget switch reopens the file already created.
- Retrying a YNAB file import after the new budget fails to open reuses that budget instead of creating another copy.
- Fresh Start preserves pending and future transactions, uses settled balances instead of a potentially stale summary, keeps the original currency, and remembers imported bank entries and loan interest already charged. Bank accounts need linking again.
- Transfer edits keep each account's notes and flags on the correct side. Closed-account choices match the saved account, and keyboard clearing uses the receiving account's status.
- Invalid dates stay visible and block saving. Dialogs and popovers handle keyboard focus more consistently.
- Large payee reports render fewer rows while keeping every payee reachable. Large selected registers avoid repeated selection scans while scrolling, and filtered lists no longer flash an empty window.
- Scheduled spending handles tracking-account split transfers correctly and rejects invalid dates and oversized amounts before calculation.
- The register's columns are sized by what they hold. Flag and Cleared are compact icon columns that show names when dragged wider, dates and amounts fit their values, and payee, category and memo share the remaining width. The approval dot sits beside the date, and expanded split lines line up with the table again.
- Scheduled transactions are now one system with the rest, and the Scheduled page is gone. A transaction dated after today is a scheduled transaction: it waits in Scheduled (once, or repeating) and is entered on its date, so it no longer counts in account balances early. Transactions already saved with a later date move there on their own; imported and cleared ones stay as they are. Each register lists its schedules above its transactions under a heading that folds them away and shows what's due in the next 30 days, paused ones included; the Scheduled button lists them all and adds new ones. Enter and Skip open into labelled buttons when you point at a scheduled row; its calendar opens Edit, Pause/Resume and Delete. Save becomes Schedule for a transaction dated ahead, Repeat sits in the register's add row, and a schedule moved to today is entered at once. The hint for adding a flag is an outline.

- Keep recurring schedules intact when retrying a transaction moved to a future date. Editing imported transactions, posted occurrences and loan interest keeps them in the ledger. Adding another future transaction respects its scheduled status even when new transactions normally start cleared.
- Concurrent app copies serialize credential writes; unreadable encrypted data is preserved, and removing a credential also clears a legacy copy left behind by a failed migration.

## 1.0.4 — 2026-10-19

Bank sync with SimpleFIN
- Connect supported US and Canadian banks through SimpleFIN Bridge, link them to your budget accounts, and press Sync to review new transactions. A separate SimpleFIN subscription is required.
- Review, match or skip downloaded transactions before importing. Previously imported transactions are recognized, and payee rules apply to new entries.
- See each linked account's last sync, bank balance and connection details from the sidebar. Connection credentials stay in your computer's secure credential store.

Transactions and card payments
- Record a credit-card payment from the card's register or payment category, with the amount owed, money set aside and a suggested paying account shown together. This records a payment in the budget; it does not move money at your bank.
- Transfers show To/From account names and a shortcut to the matching transaction in the other account. Account registers include a starting-balance row, and scheduled rows show how often they repeat.
- Set, clear and name flags from a dedicated Flag column. Names are saved with the budget and work in search, filters and bulk actions.
- Create a category while entering a transaction. New payee names stay as typed instead of being replaced by a partial match.

Faster everyday work
- Quick Assign calculates its previews together, and saving edits copies less transaction data.
- Large YNAB imports send less unused source data to the interface while preserving it in the saved budget and exports.
- Fast saves no longer flash busy indicators. Settings tabs stay aligned, and budget columns fit when the assistant is open.

Imports, backups and the assistant
- After a file import or bank sync, Categorize with the assistant prepares a request with the new uncategorized transactions attached. Nothing is sent until you press Send.
- Backup retention now applies when automatic and manual backups are created. Recovery and import checks reject stale changes before replacing newer budget data.
- Report an assistant reply inside the app, with a chance to edit the included text before submitting. Settings includes a privacy-policy link, and assistant privacy information explains provider processing and retention more clearly.

## 1.0.3 — 2026-10-18

Payees learn your bank's names for them
- Rename a transaction from a bank file and UrBudget offers to use that name whenever the bank's text comes up again, then to update the earlier ones.
- The Payees page lists the bank names each payee goes by, with any bank text on its transactions that no rule covers yet.
- Rules ignore case and punctuation, and when several match, the longest wins. Imported rows get the payee's default category.
- The import preview shows each new name next to the bank's own text.

Bank files
- Amounts with currency signs or codes ($12.34, 12.34 USD, -12,34 €) and decimal commas (1.234,56) are read. An amount that could be read two ways, such as 1.234, is refused rather than guessed.
- Two-digit years (10/17/26) are read as 2026.
- More column names are recognized: Post Date, Posting Date, Trans. Date, Transaction Description and Amount (USD).
- Tick "Purchases are positive" for card files that list purchases as positive amounts.
- "Help with this import" opens the assistant with the file attached when a file doesn't read the way you expect. Nothing is sent until you press Send.

Also
- YNAB exports saved as tab-separated text import.
- Quick Assign's Underfunded now funds "maintain a balance" targets.
- Notifications are easier to read in dark mode.

[Unreleased]: https://github.com/urbudget/urbudget/compare/desktop-v1.0.19...HEAD
[1.0.19]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.19
[1.0.18]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.18
[1.0.17]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.17
[1.0.16]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.16
[1.0.15]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.15
[1.0.14]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.14
[1.0.13]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.13
[1.0.12]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.12
[1.0.11]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.11
[1.0.10]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.10
[1.0.9]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.9
[1.0.8]: https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.8
