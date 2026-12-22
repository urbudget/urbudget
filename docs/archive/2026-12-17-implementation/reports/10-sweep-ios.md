# 10 · Amount privacy sweep on iOS

F16 "Hide amounts", tracker check X07 (Requests 35, 36). Brief: [10-privacy.md](../10-privacy.md). Wave 1: [10-wave1.md](10-wave1.md).

## 1. Branch and commits

- **Branch:** `worktree-agent-a83c3605ce81f2f67`. It starts at df2b237d (`lead/merge`, which includes the I-ios-catalog merge 07f682ed).
- Nothing was pushed, and `main` was not touched.

| Commit | What |
| --- | --- |
| 2d4bdabb | Shared pieces: `Text(amounts:)`, `Button(amounts:)`, `AmountPrivacy.spoken`, `spokenMoney`, `privateAmount()`, the keypad's spoken figure, and components and toasts |
| e8485ede | Budget, the category sheet, Quick assign and the guide |
| 722134d7 | Register, editors, schedules, reimbursement and card payment |
| 9c9f118f | Loans: planner, payoff plan, compare, statement and reservations |
| c783081a | Reports, accounts, holdings and bank imports |
| 9fce02b2 | Edit review reveal, conflict text, and assistant shares that ask first |
| eeb3cded | Tests: `AmountPrivacySweepTests`, 10 tests (below) |
| (this report) | This report |

## 2. How it's done

The fixes are in the shared pieces first, so most surfaces pick them up without their own code.

- **What VoiceOver reads.** `Text(amounts:)` (for a `String` or an `AttributedString`) draws the text as it is. When the text holds the mask, its accessibility label says "Amount hidden" in place of each mask. A sentence keeps its words: "••• set aside · ••• still needed" reads "Amount hidden set aside · Amount hidden still needed". `Button(amounts:)`, `AmountPrivacy.spoken(_:)` (for labels and values built as strings) and `spokenMoney(_:_:revealed:)` do the same.
  - The mask token is what gets replaced. Digits are never filtered, so dates, counts and percentages stay.
  - `AvailablePill`, `Figure`, `ValueRow` (value and subtitle), `Notice`, `TagChip` and toasts (shown and announced) use these. So does every figure text found by the source scan in section 4.
- **Amount fields.** `.privateAmount(text, title:)` is on `AmountField` (account form, reconcile, register filters, saved views, holdings setup) and on the loan planner's own fields.
  - While amounts are hidden, a field that opens on a figure shows the mask until it's tapped or focused (keyboard focus counts). VoiceOver reads the field's title with the value "Amount hidden".
  - An empty field is never masked. What the person types shows.
  - `PrivateAmount.prompt` gives a plain zero placeholder in place of a real figure.
- **Keypads.** `PadState.spoken` reads the seeded figure as "Amount hidden" and a typed one as typed, matching `PadAmount`. Four keypad buttons used it: transaction editor, schedule editor, reimbursement and Record payment. Each used to read `money()`: bullets, even for what was typed.
- **No sign before the mask.** `Money.plus` already returns the bare mask while hidden. Rows that built "+" themselves, or chose `money()` with a sign, now call `Money.plus`. Those are register money-in rows, schedules, the scheduled band, move rows, Quick assign outcomes and rows, and the category sheet's chips.
- **Guide sentences.** The engine sends templates with `{amount}` placeholders, and they are filled on the device with `money()`. Each figure is masked on its own and the words stay readable. Nothing of a figure ever reaches the text (see section 6 for why this isn't a `MaskedBlock`).
- **No new text.** Every key used already exists in `Localizable.xcstrings` at df2b237d. The catalog is untouched, so there is no inventory file for this sweep.

## 3. Inventory

Status: **fixed** (it leaked a figure, or read bullets to VoiceOver), **correct** (already right, checked), or **visible** (intentionally shown, with the reason).

Numbers follow [ui-references.md](../../../plans/2026-12-17-implementation/ui-references.md), "Surfaces". Surface 11 (SMS review) is Android only.

| # | Surface | Status | What was wrong / why |
| --- | --- | --- | --- |
| 1 | Account list, section headers and totals | fixed | Section totals and row balances read bullets; the section's own label now says "Amount hidden" |
| 1 | Close / reopen account toast ("still has a balance of …") | fixed | Masked when drawn; announced with bullets before |
| 1 | Account update impact lines | correct | Names and counts only. Unknown future fields show plainly (section 6) |
| 2 | Account creation, opening balance, reconcile | fixed | `AmountField` opened on the saved figure while hidden |
| 3 | Card payment sheet | fixed | Pay button read "Pay •••". The other-amount line masked what was typed: it now shows typed figures and masks only the seeded one |
| 4 | Transaction editor: paid expense, split status, "Use the … left", keypad | fixed | Bullets to VoiceOver; the keypad read typed figures as bullets |
| 5 | Schedule editor: split status, waive button, keypad | fixed | Same |
| 5 | Schedules list rows | fixed | "+•••" on money in |
| 6 | Category sheet: assigned being typed, target funded "… of …", forecast treatment help, chips, move rows, linked target held | fixed | Over-masking of the typed figure; "+•••" chips and move rows; bullets to VoiceOver |
| 6 | Subcategory pickers and management | correct | Picker rows already read "Amount hidden" (wave 1); management lists show names only |
| 7 | Category delete / replacement preview | fixed | Figures masked with no way to see them: the section gets its own reveal |
| 8 | Payee settings usage line | fixed | Bullets to VoiceOver |
| 8 | Rule previews and payee defaults | correct | Counts and names only |
| 9 | Reimbursement sheet: dialog, candidates, money in, keypad | fixed | Bullets to VoiceOver |
| 10 | Bank review rows, refund and statement-charge lines | fixed | Bullets to VoiceOver |
| 10 | Bank connections: balance row, bank balance figure | fixed | Bullets to VoiceOver |
| 10 | Bank line editor (`LineFixSheet`) | visible | The file's own cells, as wave 1 decided |
| 10 | Import parse errors that quote a malformed amount from the file (`bank_import.rs`, `ynab_files.rs`) | visible | The error is about that text and is useless without it. It shows only when an import fails |
| 12 | Register amount filter line ("At least …", "… to …") from filters or a saved view | fixed | Showed the typed or saved figures while hidden |
| 12 | Register min/max fields, saved views | fixed | Via `AmountField` |
| 12 | Register rows, split chips, reimbursed chip, scheduled band, 30-day line, loan card | fixed | "+•••" on money in; bullets to VoiceOver |
| 12 | Register selection total in the navigation title | visible to VoiceOver as bullets | Masked on screen. A navigation title takes no accessibility label; left for the real VoiceOver pass |
| 13 | Spending drill and lines dialog | fixed | Figure texts read bullets; charts already concealed (wave 1) |
| 14 | Balance Sheet | fixed | Figures read bullets; ratios and percentages stay (policy) |
| 15 | Forecast (report and category treatment help) | fixed | Bullets to VoiceOver; chart concealed (wave 1) |
| 16 | Quick assign / Underfunded | fixed | "+•••" outcomes and rows; held/safe footer read bullets |
| 17 | Loan payoff plan: monthly field and its placeholder | fixed | Placeholder was the required payment; the field opened on the saved plan |
| 17 | Loan compare field placeholder | fixed | Was the required payment |
| 17 | Loan planner fields: payment, escrow / fees, extra, one-off, of which interest | fixed | Opened on saved figures |
| 17 | Installment, funding, reservation, repair, previews, compare summary and grid, cost-lines sentence | fixed | Bullets to VoiceOver |
| 17 | Reshape and statement fields | correct | Start empty |
| 17 | Payoff chart | correct | Concealed (wave 1) |
| 18 | Settings rows (Privacy & data, reminders, widget settings) | correct | No figures |
| 19 | Sync conflict viewer | fixed | Masked with a reveal (wave 1), but read bullets |
| 20 | Edit review (reconciled entries): entries, balance, cleared balance | fixed | Masked with no reveal, read bullets: its own reveal, exact under it |
| 20 | Account close dialog, schedule and payee delete dialogs | correct | Names only |
| 21 | Widgets and widget snapshots | visible | They follow their own "Hide amounts while locked" setting, as wave 1 decided; `Text(amounts:)` isn't in the widget target |
| 21 | Live Activity | visible | Exact by design (wave 1): it follows the widgets' setting |
| – | Guide: journey summary | fixed | Phrased once with exact figures, it stayed exact if amounts were hidden later; it's phrased when drawn now |
| – | Guide: check-in steps, tips, Explain this number | fixed | Bullets to VoiceOver |
| – | Holdings page figures, rows, subtotal, holdings setup | fixed | Bullets to VoiceOver |
| – | Investments | fixed | Bullets to VoiceOver |
| – | Assistant: conversation file, a card's spreadsheet or CSV | fixed | Shared at once with real figures: they ask first |
| – | Assistant card before/after label | fixed | Read bullets |
| – | Assistant replies, steps, cards, reports, copy and share | correct | `MaskedBlock` and asking first (wave 1) |
| – | File exports (`.fileExporter`), backups, report print / save / share | correct | Ask first (wave 1; its source test still passes) |
| – | iPad layouts | correct | The same views and components; no iPad-only amount views |

## 4. Tests

The new class `AmountPrivacySweepTests` is in `ios/UrBudgetTests/AmountPrivacyTests.swift`, so no project-file entries were needed. It uses the synthetic figures 7,341.29 and 86.17 and looks for their digits with everything else dropped, so no number format can hide one.

| Test | What it proves |
| --- | --- |
| `testASentencesFiguresAreEachReadAsAmountHidden` | Each mask reads "Amount hidden" and the words stay. A reveal reads the figure. With amounts shown nothing changes, including a bullet in the person's own words |
| `testLoanSentencesShowNoFigure` | Installment (next, late, part paid), funding, reservations (funded, short, unknown), repair and interest: no figure, no sign before the mask |
| `testBankReviewLinesShowNoFigure` | Refund and statement-charge lines; the payee stays |
| `testBudgetRowsShowNoFigure` | Assigned, available, target detail and the column width strings; the figures themselves are unchanged |
| `testAGuideSentenceMasksEachFigureWhenItsPhrased` | Both `{amount}`s masked, words kept, shown again once amounts are shown |
| `testAnAmountFieldOpensMaskedAndWhatsTypedShows` | Masked until revealed, empty never masked, placeholder never the figure |
| `testTheKeypadReadsItsSeededFigureAsAmountHidden` | Seeded figure read as hidden, typed one as typed |
| `testAToastIsAnnouncedWithItsFigureHidden` | The close-account toast |
| `testNoFigureIsDrawnOrReadOutsideTheMaskedForms` | Source scan of the app (not widgets): no `Text(money(…))`, no `Text("…\(money(…))…")`, no `LabeledContent(…, value: money(…))`, no accessibility label or value with an unspoken figure |
| `testTheAssistantsFilesAreSharedOnlyOnceAsked` | Every assistant file share goes through `RealValuesRequest.ask(.share…)` |

**Runs.** These ran on my own simulator, an iPhone 17 on iOS 27.0, created for this and deleted after.
- Command: `CARGO_INCREMENTAL=0 xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<mine> -derivedDataPath <scratch> CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test`
- Result: **538 tests, 0 failures** (TEST SUCCEEDED), including the 10 new ones. The baseline at df2b237d is 528.
- An earlier run had 1 failure, in my own new keypad test. It expected "8" to be 8.00, but the keypad enters cents. The expectation was fixed, not the app.
- `node ios/scripts/check-catalog-coverage.mjs <derived data>`: passes: 3,235 strings from 115 files, every one in its catalog.
- `node ios/scripts/check-translations.mjs` reports 5,161 missing translations. It reads only the catalogs, which this branch doesn't change (`git diff df2b237d -- '*.xcstrings'` is empty), so these are the base's English-only keys waiting for the translation pass

## 5. Left for the final audit (brief step 5)

- **Real VoiceOver pass** on a device:
  - every `Text(amounts:)` site reads "Amount hidden";
  - the masked fields read their title and "Amount hidden", and a double-tap reveals;
  - the register's selection total in the navigation title (expected to read bullets);
  - chart descriptions.
- **App switcher:** the cover (wave 1) on a real device, with a sheet open (edit review, conflict viewer, loan planner).
- **iPad resumption:** a scene restored with amounts hidden. This includes split view with the sidebar's account totals, and a revealed field that should be masked again after the app is backgrounded.
- **After translation:** sentences built with `String(localized:)` around masked figures, checked in languages that reorder them (Arabic, Hebrew, German).

## 6. Decided against, with reasons

- **Guide and Explain this number masked per figure, not with `MaskedBlock`.** The brief says engine prose uses a masked block. That rule is for prose with figures already in it. The guide's templates carry `{amount}` placeholders filled on the device, so each figure is masked exactly and nothing of it reaches the sentence. Hiding the whole sentence would also hide the advice for no gain.
- **Navigation title total.** SwiftUI has no accessibility label for a navigation title. Moving the total out of the title would change the register's design, so it is left for the VoiceOver pass to judge.
- **Fields this build doesn't know in an impact or review** (`EditReview.genericLine`) are shown plainly, as before. Nothing says which unknown number is an amount, and none of today's engine fields are amounts.
- **Import parse errors** quoting the file's own malformed amount stay visible (see the table).
- **Stale toasts:** a toast built just before hiding keeps its figure until it closes (a few seconds), as wave 1 noted for the desktop.
- **Search** still matches digits while hidden (wave 1).
