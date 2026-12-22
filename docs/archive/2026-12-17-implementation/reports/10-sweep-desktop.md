# 10 · Hide amounts: the desktop sweep of December's surfaces

F16 and tracker check X07 (Requests 35, 36). Brief: [10-privacy.md](../10-privacy.md), steps 2 and 3, on the desktop app. Wave 1's contracts are in [10-wave1.md](10-wave1.md), sections 3 and 8. Text: [inventory/privacy-sweep-desktop.md](../inventory/privacy-sweep-desktop.md), which adds no new strings.

## 1. Branch and commits

- **Branch:** `worktree-agent-af5fc7d6ba32fef5f`, from `lead/merge` at 853438bb (fast-forwarded before starting).
- Nothing was pushed or merged. `main` was not touched.

| Commit | What |
| --- | --- |
| 21deae54 | Loan screens: compare's suggested total; the shared fixture and the loans test |
| a1c5a1e9 | Quick assign's sign and review eye; the category delete preview's eye; the budget test |
| 11b4b60a | Register and bank imports: the payee's suggested amount, the amount filter's bounds, the line editor; the register test |
| 50c9ad66 | The review of reconciled entries gets an eye; the review test |
| e5ef0eed | The reports and exports tests |
| (this report) | This report and the text inventory |

## 2. What was found and fixed

Seven surfaces leaked while amounts were hidden. Three reviews of money had no way to see their figures short of turning the setting off.

| Surface | What leaked | Now |
| --- | --- | --- |
| Compare debts (`LoanCompare.tsx`) | The minimums' total, as the placeholder of the empty "Monthly amount for debts" field | No placeholder while hidden |
| Quick assign options and review (`QuickAssign.tsx`) | The sign before the mask ("+•••", "−•••") said which way each option moves money | The mask alone, as wave 1's `plusMoney` does |
| New transaction (`TransactionRow.tsx`) | The payee's last amount, as the Outflow or Inflow placeholder | The placeholder is the mask. Taken with Tab or →, the amount is masked until the field is chosen. |
| Register filters and saved views (`RegisterToolbar.tsx`) | The Min and Max fields showed the bounds that the chips mask; saved views fill them in | Masked fields (`PrivateAmountInput`, re-masked on blur). A bound being typed shows. |
| Bank file line list (`import/LineTable.tsx`) | The Fix button's tooltip was the line's reason, which can quote the file's amount ("Invalid amount: …") | "Reason hidden while amounts are hidden" |
| Bank file line editor (`import/LineTable.tsx`) | The amount, outflow and inflow cells; their "In the file: …" tooltips; the engine's reason in the editor's status | Amount cells are masked fields with the tooltip only once shown. The engine's reason is `Masked`. The person's own error text and other columns (date, payee, memo) stay. |
| Quick assign's review, the category delete and replace preview, the review of reconciled entries (`QuickAssign.tsx`, `CategoryReplacement.tsx`, `EditReview.tsx`) | Not a leak: no reveal | Each gets wave 1's review eye ("Show amounts", pressed state). It shows that review's figures only, and ends when the review closes or the window is left. |

## 3. Surface inventory

Status: **fixed** (a leak fixed here), **eye added**, **correct** (already masked through `money()` or a wave 1 component), **visible** (intentionally shown, with the reason). "Test" names the sweep file that renders it with amounts hidden. "Read" means checked in the code only.

| Area | Surface | Status | Test |
| --- | --- | --- | --- |
| Loans | Payoff header on a loan's register: owed, payment, interest, next installment, set aside and still needed, what needs a look | correct | loans |
| Loans | Category inspector's loans ("Pays Car loan") | correct | loans |
| Loans | Payoff planner: figures, what-ifs, reservations, payoff chart (concealed) | correct | loans |
| Loans | Payoff plan form: required payment option, monthly amount field, funding and transfers it names, estimate | correct | loans |
| Loans | Compare debts | fixed | loans |
| Loans | Review payment lines (reshape): what changes, estimates replaced | correct | loans |
| Loans | Split the lender's charge (statement) | correct | loans |
| Loans | Remove an estimate | correct | read |
| Loans | Record payment: amount field, where it goes, owed after | correct | loans |
| Loans | Loan details: payment and fees fields (rates are not amounts) | correct | read |
| Loans | Waivers, coverage and late extras in "Needs a look" | correct | loans (repairs), read |
| Budget | Quick assign options | fixed | budget |
| Budget | Quick assign review | fixed, eye added | budget |
| Budget | Category delete and replace preview | eye added | budget |
| Budget | Category picker's available amounts (also in subcategory pickers) | correct | budget |
| Budget | Subcategory manager and child pickers | visible: no amounts, names are the person's | read |
| Budget | Reimburse: spent, so far, left, matches, record button | correct | budget |
| Budget | Card payment: owed, set aside, sources, pay button | correct | budget |
| Budget | Inspector: linked loan goal's parts, held for earlier months; percent funded stays (wave 1: ratios stay) | correct | budget |
| Budget | Target editor: Forecast treatment | visible: no amounts | read |
| Budget | Activity popover with subcategories | correct | read |
| Budget | Explain this number (inspector) and the guide's phrases (check-in, journey) | correct | reports (ExplainView; `PhraseText` is shared) |
| Register | Payee's suggested amount | fixed | register |
| Register | Amount filter bounds, saved views' bounds | fixed | register |
| Register | Search chips with amounts | correct | register (chips) |
| Register | Saved view names | visible: the person's names | read |
| Imports | Bank file line list | fixed (Fix tooltip; cells masked since wave 1) | register |
| Imports | Line editor | fixed | register |
| Imports | Review before import: amounts, refunds, a lender's charge, a match's own figure | correct | register |
| Imports | Bank payee and memo text | visible: the file's words (wave 1) | register |
| Payees | Payee total and transactions | correct | register |
| Payees | Rule previews and payee defaults | visible: counts and names, no amounts | read |
| Reports | Subcategory breakdown rows and tiles | correct | reports |
| Reports | Subcategory CSV, register, report and investments exports | correct: ask first | exports (real bridge) |
| Reports | Forecast: due now, the everyday field, the chart (concealed) | correct | reports |
| Reports | Balance sheet with holdings, net worth over time | correct | reports |
| Reports | Investing: performance, allocation, earnings | correct | reports |
| Reports | A holding's details | correct | read |
| Reviews | Review of reconciled entries | eye added | review |
| Reviews | Account type change impact lines | visible: no amounts (counts and names only) | review |
| Reviews | Sync conflicts: December's loan payment with its lines and subcategory, coverage, payoff plan | correct (wave 1 eye) | review |
| Toasts | Done messages with an amount ("Counted the {amount} toward…", budget moves) | correct when made; see section 6 | read |

42 surfaces checked:
- 7 had a leak, now fixed.
- 3 reviews were given an eye. Quick assign's review is also among the fixed.
- 27 were already correct.
- 6 are intentionally visible or show no amounts.

Of the 42, 33 are rendered by the new tests and 9 were read.

## 4. Tests

Six new files, 32 tests, sharing `src/privacySweep.fixture.tsx`.

- **The figures.** 7,341.29 and 86.17. These were chosen because no fixture, date or count uses them by chance.
- **What's checked.** `exposed()` collects everything a person can see or a screen reader can say. That covers:
  - the text, sr-only labels included
  - every `aria-label`, `title`, `aria-description`, `placeholder`, `aria-valuetext` and `alt`
  - each field's value

  It leaves out only what no one can see or hear. The one such thing is the probe that measures text widths, which is `visibility: hidden` and `aria-hidden`.
- **How it's checked.** `expectNoFigures()` fails on either figure in any format ("7,341.29", "7341.29", "7 341,29", "86,17"), and names where it was found. `expectFigure()` checks a reveal or the setting brings a figure back.
- **The wrapper.** `Window` draws the surface again when the setting changes, as App does.

| File | Tests | Covers |
| --- | --- | --- |
| `privacySweep.loans.test.tsx` | 6 | Header and inspector, planner, plan form (field reveal), compare (placeholder), payment lines and lender's charge (typed lines stay), Record payment (field reveal) |
| `privacySweep.budget.test.tsx` | 5 | Quick assign (no sign, review eye, options stay masked), delete preview (picker, eye on and off), Reimburse (typed part stays), card payment, linked loan goal |
| `privacySweep.register.test.tsx` | 5 | Suggested amount (mask, taken, field reveal), filter bounds (field reveal, the other bound and chips stay masked), bank file list and line editor (reason, cell reveal), import review, payee page |
| `privacySweep.review.test.tsx` | 3 | Reconciled review (eye on and off), impact lines, December's sync conflicts (eye) |
| `privacySweep.reports.test.tsx` | 8 | Subcategory breakdown, Forecast due now and concealed chart, Explain this number. The balance sheet, net worth, performance, allocation and earnings reports are also checked for any figure written with its currency ("$1,234.56", "1,234.56 EUR"), since their fixtures are the shared engine fixtures. |
| `privacySweep.exports.test.tsx` | 5 | The real bridge with Tauri's `invoke` stubbed: subcategory, report, investments and register exports ask "Export real amounts?" while hidden and write nothing on Cancel; they don't ask while amounts show |

The register, loans and budget tests were checked against the code before the fixes:
- The register test fails on the suggested placeholder, the filter bound and the line's reason.
- The loans test fails on compare's placeholder.
- The budget test fails on "+•••".

One test settles the page (`await act(async () => {})`) before typing. Reimburse's details arrive outside an event, and a keystroke before React runs the field's effects would be masked. That gap is far shorter than a person can type, so it is a test artifact, not a change to the field.

## 5. Suite counts

`cd desktop && npx tsc --noEmit -p tsconfig.json && npx vitest run`, on the final code (after e5ef0eed):

- `tsc`: clean.
- `vitest`: **125 files (124 passed, 1 failed), 1,436 tests (1,423 passed, 13 failed).**
  - The 13 failures are the expected `src/i18n/catalog.test.ts` ones, one per language ("translates every string the code uses and has nothing unused").
  - The sweep added no strings, so these are wave 1's untranslated keys, unchanged.
  - Nothing timed out, so there was no rerun.

Earlier, before the new tests, the existing files for the changed components were run once: QuickAssign, EditReview, CategoryReplacement, LoanPlan, TransactionRow, ImportPage, privacy and Register. That run was 8 files, 155 tests, all passed.

## 6. Left for the final audit (brief step 5)

- **Screen readers.** Check with VoiceOver and Narrator:
  - The new eyes on the three reviews (name, pressed state, focus after toggling).
  - The masked amount cells in the line editor, read as "{column} of line {n}, amount hidden".
  - The Fix button's tooltip.
- **Multi-window and focus.** The reveals end on blur and on visibility change (wave 1). Check them with a second app window, the assistant beside the budget, and a dialog left open while the window is in the background.
- **Stale toasts.** A done message is formatted when it is made. One made while amounts show keeps its figure if the person hides amounts before it fades. Examples: "Counted the {amount} toward the installment due {date}." (loan header) and the budget's "Moved {amount} from … to …" and "assigned {amount}" undo toasts. One made while hidden stays masked after showing.
- **Engine messages that quote a file's amount.** These are shown as error text, not filtered (wave 1: prose is never filtered by digits). Examples:
  - bank import: "The amount '…' is in …" and "Cannot tell whether the dot in '…'"
  - YNAB files: "amount '…' exceeds …"
  - the assistant's "add up to {total}, not {amount}"

  The bank file's line reasons are masked. These whole-file errors are not, and they change in the translation pass anyway.
- **Column widths in the bank file view.** They are measured from the raw cell text (pre-December). The width of the amount column can hint at the longest amount's length.
- **Cosmetic, pre-existing.**
  - The register filter's help example ("e.g. {amount}", a synthetic 25.00) is masked, though wave 1 lets synthetic examples stay exact.
  - Typing a signed amount that moves between Outflow and Inflow shows the mask in the other field, because that field didn't see the typing.

## 7. Decided against

- **An eye on the loan forms' previews** (Record payment's "Where this payment goes", the payment lines' "What changes", the plan form's estimate). These are forms, not reviews: each amount field has its own reveal, and the previews follow the setting. More eyes would add controls and text without making anything safer.
- **Filtering digits out of the engine's error text and the bank's words.** Wave 1's rule is never to filter prose with a digit expression. Bank memos and payees are the file's words and stay visible, as wave 1 decided. The line's reason is withheld whole instead.
- **Masking names, memos, saved view names or subcategory names.** They are the person's own text (brief and wave 1).
- **Changing `PrivateAmountInput`** for the effect timing noted in section 4. The gap can't be reached by typing.

## 8. Clean-up

`desktop/node_modules` (an APFS clone for the run) was deleted after the suite ran.
