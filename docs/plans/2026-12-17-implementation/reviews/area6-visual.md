# Review area 6 · Visual review of every new or changed surface

Independent visual review of the December 2026 release candidate (Requests 35, 36). The reviewer
did not build these screens or take the captures, took no captures, and ran no simulator,
emulator, device or desktop app. No product code was changed. Code locations were read at
`lead/merge` `2ee226f7`.

## Scope and method

**Read first:** `visual/change-list.md` and `visual/captures.md` (from the capture branch
`worktree-agent-aacca473d2c791a5f`, not yet merged), `ui-references.md`, the plan's section 10,
the implementation prompt's sections 4 and 6, `tracker.md` (the `V-` and `U-` rows) and
`reviews/area5-cross-platform-a11y.md`. Closed items (V-loan-crash, U-reimburse,
U-reimburse-phones, V-record-wait, V-ios-plural, V-ios-month, V-payoff-month, I-ios-catalog,
A5-01 to A5-09) and the capture record's own items 1–14 are not re-reported; where a capture
confirms one, the coverage table says so.

**Images:** every capture under `reports/release-2026-12/after/` (desktop 216, iPad 93, iPhone
254, Android 251, 14 of them re-taken while this review ran) was looked at, as a downscaled sheet beside its
reference and its other conditions, and every suspected defect was cropped at full resolution.
`reimburse-sheet-*` and the desktop `reimburse-dialog*` were skipped (the owner reviewed that
redesign). The work was split into 15 slices (desktop 5, iPad 2, iPhone 3, Android 3, the phones'
Amounts hidden 2); every major finding was re-checked by the lead on the full-resolution image.
Arabic path order was measured by pixels (word extents, the side the "…" falls on, and the
column of the separator's point), not judged by eye: rendered Arabic is easy to misread, and two
slices did misread it (see A6-F1).

**Order:** desktop (every condition), iPad, iPhone and Android (all but hidden), then the phones'
Amounts hidden captures, after re-reading `captures.md` (saved 23:41:54).

**Paths:** images are relative to `reports/release-2026-12/` (`after/<platform>/…`,
`reference/<platform>/…`). Code: desktop `desktop/src/`, iOS `ios/UrBudget/`, Android
`android/app/src/main/java/app/urbudget/nativeapp/`, engine `crates/urbudget-core/src/`.
"Pre-existing" means the code is unchanged since the release base `6d88dc5d` (or `a58384ea`)
and the release only made it visible.

### What each set was taken at

From the capture record's Counts table (`captures.md`, re-read before the hidden pass) and the
files' times:

| Set | Commit | Notes |
|---|---|---|
| desktop | `6c7e21a6` 112 images, `ebdc3d75` 56, `86e575a4` 48 | Every `-hidden` image, the category delete set and the sweep's fixed surfaces at `ebdc3d75` (files 21:57–22:31). |
| iPad | `07624262` 83, `ebdc3d75` 10 | The 10: category-delete-replacement ×4, loan-details-planner, loan-plan-form, loan-compare, quick-assign-unassigned, register-filters, schedules-list. **No `-hidden` captures exist.** |
| iPhone | `07624262` 131, `ebdc3d75` 114 | Every `-hidden` image at `ebdc3d75` (22:07–22:58). |
| Android | `6c7e21a6` 132, `ebdc3d75` 110 | Every `-hidden` image at `ebdc3d75` (22:18–23:47). 14 files were re-taken between 23:35 and 00:06 (some twice), after the record was last saved (23:41), so their commit isn't recorded yet: report-subcategory-rows ×7 (incl. hidden), pinned-month-categories ×5, payee-rule-child-ar, account-protection-switch-ar. The lead reviewed the latest take of each directly. |

Code changes between a capture's commit and `2ee226f7` that touch a reviewed surface are noted
in the finding. None of the findings below is fixed at `2ee226f7`.

## Summary

**10 major, 67 minor, 24 cosmetic.** No figure or sign leaks in any Amounts hidden capture on desktop, iPhone or
Android (iPad has none to check).

| ID | Sev. | Platforms | Surface | In one line |
|---|---|---|---|---|
| A6-F1 | major | desktop, iPhone, iPad | every subcategory path, Arabic | Paths drawn left to right: parent on the left, "›", so they read child-first. Android is right. |
| A6-F2 | major | desktop | activity popover with subcategories | The last subcategory row draws over the first transaction. |
| A6-F3 | major | desktop | bank review, statement note | The note never shows: only "…"; it would be green. |
| A6-F4 | major (desktop), minor (phones) | all but iPad | Forecast, Coming up, planned loan row | Desktop cuts "planned loan payment", **Open plan** and the due warning; phones cut the title. |
| A6-F5 | major | iPad, iPhone, Android | Delete category, Before and after | At large text amounts break inside the number (iOS) or labels shrink to slivers (Android). |
| A6-F6 | major | iPad | Close account question, large text | The popover clips its only action. |
| A6-F7 | major | Android | Edit account, Ask before reconciled entries change | Help cut at 3 lines; two sentences never show. |
| A6-F8 | major | all | loan "Owed" | One loan, two "Owed" figures; Pay's "Owed after" doesn't follow from its "Owed". |
| A6-F9 | major (Android), minor (iPhone) | Android, iPhone | Unassigned banner, largest text | Android cuts the figure to "$1,196.5"; iPhone hyphenates "Unas- / signed". Pre-existing. |
| A6-F10 | major | Android | Spending ring and legend, font scale 2.0 | Amount cut, amount and share run together. Pre-existing. |
| A6-F11 | minor | all | Delete category table | "Ready to Assign" where the sheet says Unassigned. |
| A6-F12 | minor | desktop, iPhone, iPad | linked loan target | "$230.00 more needed by November 28th" on 17 December. |
| A6-F13 | minor | all | Close account question | "Loans: 3" is built from a JSON key and can't be translated. |
| A6-F14 | minor | all | Close account question, Arabic | Names joined with a Latin ", ". |
| A6-F15 | minor | all | amounts in wrapping text, Arabic | "107.06 / SAR": the code wraps away from its amount. |
| A6-F16 | minor | desktop | category picker, Arabic | The expand chevron is mirrored twice and points right. |
| A6-F17 | minor | all | category field holding a subcategory | The child is cut (desktop mid-letter at default size; phones at large text). |
| A6-F18 | minor | all | category picker, parent rows | Chevron after the pill/amount: the column zig-zags; iPhone "Gro- / ceries". |
| A6-F19 | minor | iPad, iPhone, Android | register split chips | "Gro…" "Gro…" "+1"; at large text slivers (iOS) or gone and overlapped (Android). |
| A6-F20 | minor | Android | register filtered to a subcategory | The title cuts the child: "Groceries › Pro…". |
| A6-F21 | minor | Android | register date range, Arabic | Month and year reversed, last number clipped. Pre-existing code. |
| A6-F22 | minor | desktop | rule editor with a subcategory | Grid not widened: field in the actions column, Save/Cancel wrap. |
| A6-F23 | minor | desktop | rule editor | Label "Rule subcategory"; phones say "Subcategory". |
| A6-F24 | minor | desktop | payee, Needs updating | Shows "No subcategory" selected; phones show the archived name. |
| A6-F25 | minor | desktop | bank review, waiting row | The reason lives only in the closed dropdown's label and gets cut. |
| A6-F26 | minor | iPhone | bank review, scheduled option | "Add as the scheduled … due 12…": the date is cut. |
| A6-F27 | minor | desktop | Settings, Hide amounts help | Mentions an eye that ordinary desktop masks don't have. |
| A6-F28 | minor | desktop | real-amounts prompt | Opens with focus on Export. |
| A6-F29 | minor | desktop | review declined | Two messages for one decline, one in error red. |
| A6-F30 | minor | desktop | edit review, reconciled | The account row's name is styled as a column heading. |
| A6-F31 | minor | iPhone | edit review sheets | Bar buttons black, not the app's accent. |
| A6-F32 | minor | desktop | Delete category table | Row labels styled as uppercase headers, no container. |
| A6-F33 | minor | desktop | Keep as subcategory box | The browser's default fieldset. |
| A6-F34 | minor | desktop | Delete category | Opens with focus on ×, not the picker (regression). |
| A6-F35 | minor | desktop, Android | long subcategory names | Cut with no way to read them. |
| A6-F36 | minor | all | Compare debts | Opens with nothing compared. |
| A6-F37 | minor | desktop | Compare debts | Debt names look like column headings. |
| A6-F38 | minor | desktop | inspector and Forecast warnings | `.notice.warning` has no style (blue), sentence repeated. |
| A6-F39 | minor | all | Car Payment category | Two "Edit plan" controls that go to different places. |
| A6-F40 | minor | desktop | Student Loan header | Record payment and Payoff planner sit mid-header. |
| A6-F41 | minor | desktop, Android | loan "Next:" line | Set aside + still needed = the transfer, not the installment named. |
| A6-F42 | minor | desktop | planner | "due on the 5" (no ordinal). |
| A6-F43 | minor | desktop, iPhone, iPad | plan form | "The $320.00 transfer on the 12/05/2026". |
| A6-F44 | minor | desktop, Android | planner set-aside list | One line orange with no reason; the late installment missing. |
| A6-F45 | minor | all | Pay a loan | "Late: …" line not in the warning colour. |
| A6-F46 | minor | desktop | matched-amount refusal | Squeezes "More options" in a fixed 48 px row. |
| A6-F47 | minor | desktop, Android | Remove plan | Desktop solid red; Android neutral and unconfirmed. |
| A6-F48 | minor | iPhone | loan forms | "Each month for all of…", "Of which interest an…" cut in English. |
| A6-F49 | minor | iPad, iPhone, Android | Needs a look | "Enter the transfer" and "Skip it" side by side; Skip wraps. |
| A6-F50 | minor | iPad, iPhone | loan register | Scheduled transfer titled "Transfer: Auto Loan" inside the Auto Loan. |
| A6-F51 | minor | all | Forecast and register | One payment, three names. |
| A6-F52 | minor | iPad | budget toolbar | Collapses to "•••" when the inspector opens by a tap. |
| A6-F53 | minor | iPad, iPhone, Android | rows at large text | Dates and buttons break inside words. Mostly pre-existing. |
| A6-F54 | minor | iPad, iPhone | Uncategorized row | Off the column grid; no accessibility layout. Pre-existing. |
| A6-F55 | minor | iPad | Spending by subcategory, large | "Spend- / ing". |
| A6-F56 | minor | iPad | Privacy footer, check-in reminder | "on this phone" on an iPad. Pre-existing wording. |
| A6-F57 | minor | iPhone, Android | Notice at accessibility sizes | The action stays beside the text and squeezes it. Pre-existing component. |
| A6-F58 | minor | desktop, iPhone | rules Apply banner | Doesn't look like the platform's notice. |
| A6-F59 | minor | iPhone | payee header, large | "total - / $1,883.00". Pre-existing. |
| A6-F60 | minor | iPhone, Android | Delete transaction? | Mentions both sides of a transfer for a plain purchase. Pre-existing. |
| A6-F61 | minor | iPhone | category sheet title | "Student & P…", full name nowhere. Pre-existing. |
| A6-F62 | minor | iPhone | spending chart readout, large | "Everyday Sp…". Pre-existing. |
| A6-F63 | minor | desktop | sidebar "Importing into" | Wraps and is clipped. Pre-existing. |
| A6-F64 | minor | desktop | rules table at 125% | Delete is off screen. Pre-existing. |
| A6-F65 | minor | desktop | dark filled buttons | 2.5–3:1 contrast. Pre-existing. |
| A6-F66 | minor | Android | month switcher, font scale 2.0 | "‹" over "?", "›" gone. Pre-existing. |
| A6-F67 | minor | Android | accounts list, font scale 2.0 | Names break mid-word. Pre-existing. |
| A6-F68 | minor | Android | other font scale 2.0 cuts | Tab labels, sheet title, budget rows, "?" into Save, top-bar subtitle. Pre-existing. |
| A6-F69 | minor | Android | Reimburse header | "Split" where iPhone and desktop say "Groceries". |
| A6-F70 | minor | Android | widget settings, Due within | The value doesn't look tappable. |
| A6-F71 | minor | all | payee, recent transactions | Only the parent category, not the path. |
| A6-F72 | minor | Android | balance sheet loan row | "Loan details & payoff" opens the planner. |
| A6-F73 | minor | Android | loan register header | Needs a look inline pushes the actions off screen. |
| A6-F74 | minor | iPhone, Android | shared loan category | Breakdown rows don't add up to the plan. |
| A6-F75 | minor | iPhone | split lines, hidden | The masked amount field loses its border. |
| A6-F76 | minor | iPhone, Android | Quick assign review, hidden | No eye; desktop has one. |
| A6-F77 | minor | iPhone, Android | register Scheduled band, hidden | "30 days: ••• •••": no in/out labels. |
| A6-F78–F101 | cosmetic | | | See the cosmetic list. |

## Major findings

### A6-F1 · major · Arabic subcategory paths read child-first (desktop, iPhone, iPad)
- **Where:** every path shown on its own, in Arabic: register cells, chips and the filtered
  register's title; editor Category fields and split lines; picker, bulk and saved-views rows.
  Desktop, iPhone and iPad. **Android is correct.**
- **Images:** desktop `after/desktop/register-paths-ar.png`, `register-child-filter-ar.png`
  (cells and the "الفئة: …" chip), `editor-child-ar.png`, `editor-split-children-ar.png`,
  `category-picker-children-ar.png`, `bulk-categorize-children-ar.png`, `saved-views-ar.png`;
  iPhone `after/ios/register-paths-ar.png`, `register-child-filter-ar.png`, `editor-child-ar.png`,
  `editor-split-children-ar.png`, `saved-views-menu-ar.png`; iPad `after/ipad/register-paths-ar.png`,
  `editor-split-children-ar.png`.
- **Compared with:** `after/android/register-paths-ar.png`, `editor-split-children-ar.png`,
  `register-child-filter-ar.png` (parent on the right, "‹", child or its "…" on the left), and on
  iOS itself the rule subtitles and the payee's bank-name pair (`after/ios/payee-rules-apply-ar.png`,
  `payee-default-pair-ar.png`), which are drawn right to left.
- **What's wrong:** the path is laid out left to right: the parent on the left, a "›" pointing
  right, the child (or the cut child's "…") on the right. Read right to left, the child comes first
  ("ركن الإسبريسو … القهوة والمقاهي": Espresso bar, then Coffee & Cafés). Measured:

  | Image (full resolution) | Parent run | Separator | Child / "…" | Read as |
  |---|---|---|---|---|
  | desktop `register-child-filter-ar.png` chip, and `editor-child-ar.png` cell (x 1246–1251) | left | › (point on the right) | right | wrong |
  | iPhone `register-paths-ar.png` potluck split chip, y 2125–2195 | x 920–1059 | x 1079–1089, point on the right | "…" dots at x 1107–1130 | wrong |
  | iPhone `register-paths-ar.png` Morning Roasters chip; `editor-child-ar.png` field; `editor-split-children-ar.png` lines 1–3; `register-child-filter-ar.png` title | left | › | right | wrong (slice I2) |
  | iPad `register-paths-ar.png` split chip, y 1550–1600 | x 1874–1966 | x 1979–1986, point on the right | "…" at x 1998–2013 | wrong |
  | iPad `editor-split-children-ar.png` line 1, y 1230–1285 | x 808–913 (one word) | x 928–936, point on the right | x 948–1113 (two words) | wrong |
  | Android `register-child-filter-ar.png` title, chips; `editor-*-ar.png`; `saved-views-ar.png`; `payee-rules-apply-ar.png` | right | ‹ (point on the left) | left | right (slice A2) |
  | Android `report-subcategory-rows-ar.png` drill detail line, y 2160–2205 (23:49 take) | right | ‹ at x 506–511 | left | right (lead) |

  Paths inside an Arabic sentence (the report drill's detail lines on iPhone and Android) read
  correctly, because the sentence supplies a right-to-left direction. The iPad slice reported the
  iPad paths as correct, and the lead's first look at the iPhone split chip read it as correct too;
  the pixel measurements above show both were misread.
- **Should be:** "child ‹ parent" on screen, parent on the right, as Android and iOS's own pair
  names draw it.
- **Code:** all three clients build `FSI parent PDI › FSI child PDI` with nothing strong outside
  the isolates, so a view whose base direction comes from its text falls back to left to right:
  desktop `categories.ts:208-212` (`subcategoryPath`), shown with `unicode-bidi: plaintext`
  (`styles.css:1449-1485`) and wrapped again by `t()` (`i18n/index.ts:125-150`); iOS
  `Core/SubcategoryPath.swift:11` (the `"%@ › %@"` key has no Arabic value), shown by `TagChip`
  (`UI/Components.swift:112`), `TransactionEditor.formRow` and the navigation title. A
  translation can't fix it (the template has no letters). Start the path with U+200F in
  right-to-left languages, in code. Widgets use the same function. Watch item: Android's rule
  rows use `pairName` (`ui/PayeeScreen.kt:51-57`) with a literal " › " and no isolates; it is
  right here because both names are Arabic, but a Latin-named category in an Arabic budget isn't
  protected.

### A6-F2 · major · desktop · Activity popover: subcategory rows draw over the transactions
- **Where:** budget, a category's activity popover with subcategories · light, dark, Arabic, large,
  hidden, wide.
- **Images:** `after/desktop/activity-by-child.png`, `-dark`, `-ar`, `-large`, `-hidden`, `-wide`.
- **Compared with:** `reference/desktop/activity-popover.png` (no subcategories, so it can't show this).
- **What's wrong:** the 4th row, "Household supplies $6.00", is drawn on top of the first
  transaction ("12/16/2026 Potluck share … $6.00"); names and amounts overlap (in Arabic
  "مستلزمات المنزل" over "حصة العزومة"). It happens with as few as 2 subcategories and about 8
  transactions.
- **Should be:** the subcategory block fully visible above the list; only the transaction list scrolls.
- **Code:** the popover is capped at `max-height: min(420px, …)` (`ui/ui.css:5`); `.activity-spending`
  (`budget.css:1640-1645`) may shrink to 36 px with visible overflow inside the flex column
  (`budget.css:1429-1446`, `ActivityPopover.tsx:110-121`). Fix: `.activity-spending { flex: none }`,
  `.activity-list { flex: 1 1 auto; min-height: 0 }`.

### A6-F3 · major · desktop · Bank review: the lender's statement note never shows
- **Where:** Import a statement → review, a row with a lender charge · light.
- **Image:** `after/desktop/bank-review-statement-note.png` (crop 580,520–2620,680).
- **Compared with:** `reference/desktop/bank-import-review.png`; iPhone and Android show the note as
  a line under the payee (`BankReview.swift:368`).
- **What's wrong:** the payee cell reads "AUTO LENDER INTEREST  …": the whole note is replaced by
  the ellipsis, and the cell's tooltip leaves it out, so it can't be read at all. The note also
  reuses `.refund-note`, coloured `--positive`, so a lender's *charge* would show green in the
  money-in style. The refund note, now longer with "› Child", has the same cause (not captured).
- **Should be:** a readable line under the payee in muted neutral text, as on the phones; at the
  least, in the cell's tooltip.
- **Code:** `BankImport.tsx:393-410` (inline-flex `<small className="refund-note">` in the payee
  cell); `import/import-editor.css:712-719`; 41 px nowrap rows (`styles.css:1334-1341`,
  `import.css:204-207`).

### A6-F4 · major (desktop) / minor (phones) · Forecast, Coming up: the planned loan row is cut
- **Where:** Reports → Forecast, Coming up · light.
- **Images:** `after/desktop/forecast-due-now.png` (crop 560,1380–2660,1800);
  `after/ios/forecast-planned-loan-row.png`, `forecast-due-now.png`;
  `after/android/forecast-planned-loan-row.png`.
- **Compared with:** `reference/desktop/report-forecast.png`, `reference/ios/report-forecast.png`.
- **What's wrong:** desktop: the Payee column is 112 px, so rows read "Personal Lo…" and
  "No payee · d…": "· planned loan payment", the **Open plan** link and the orange
  "· due 12/05/2026" warning can't be seen, and Open plan can't be clicked without widening the
  column, while about 330 px sits empty right of Balance. iPhone and Android cut the title to
  "Personal Loan · planned loan p…" / "…payme…", and nothing shows that the row opens the plan
  (iPhone report rows that open something have a chevron; desktop has a link).
- **Should be:** desktop: the annotation and the action visible at default widths (let Payee
  take the spare width, or a second line in the cell). Phones: wrap the title to two lines like
  the detail line, or move "planned loan payment" to the detail line; add the chevron.
- **Code:** desktop `reports/Forecast.tsx:528-536`, widths from `useReportColumns("forecast", 5, 130)`
  at `:333` (`reports/shared.tsx:170`). iOS `ReportModels.swift:2946`, `ReportBodies.swift:1714`
  (`lineLimit(1)`), `:1686-1690` (plain button). Android `ui/ReportViews.kt:1269`.

### A6-F5 · major · iPad, iPhone, Android · Delete category, Before and after at large text
- **Where:** Delete category → Before and after · large text (all three), Arabic (iOS).
- **Images:** `after/ipad/category-delete-replacement-large.png` (crop 1300,1010),
  `after/ipad/category-delete-replacement-ar.png`; `after/ios/category-delete-replacement-large.png`,
  `category-delete-keep-ar.png`, `category-delete-replacement-ar.png`;
  `after/android/category-delete-replacement-large.png`, `-large2.png` (crop 0,1300).
- **Compared with:** `reference/ios/category-delete.png`, `reference/android/category-delete.png`,
  and the budget rows' accessibility layout.
- **What's wrong:** iPad at Accessibility XL: amounts break inside the number ("$1,19 / 6.50 →
  $1,20 / 2.25", "$2,02 / 2.30") and labels mid-word ("Over- / spend- / ing", "Set / aside / for /
  card / pay- / ments"). iPhone shows the same label breaks ("Unas- / signed"); its table is below
  the fold at XL, so the amounts weren't seen. Android at 1.3 cuts "card payme…"; at 2.0 the labels
  shrink to slivers ("Re / a…", "Overspendi / ng", "Se / t …"), so you can't tell which figure is
  which. Arabic (iOS) wraps "4,266.87 / SAR" and "7,583.63 / SAR" at default size (cause in A6-F15).
- **Should be:** amounts never wrap; at accessibility sizes the label on its own line with
  "before → after" under it, as the budget rows do (`BudgetView.swift` `CategoryLine`, the
  `isAccessibilitySize` branch near line 1199).
- **Code:** iOS `Screens/Budget/CategorySheet.swift:1314` (`DeleteCategoryView.figureRow`, a plain
  HStack, no line limit or priority). Android `ui/CategoryReplacement.kt:190-205` (`Figures` uses
  `ListRow(label, value=…)`; in `ListRow`, `ui/Design.kt:518-520`, the value is one unweighted line
  and the title is cut at 2 lines).

### A6-F6 · major · iPad · Close account question clips its action at large text
- **Where:** Accounts → long-press → Close account (impact question) · large text.
- **Image:** `after/ipad/account-impact-confirm-large.png` (crop 740,1500).
- **Compared with:** `after/ipad/account-impact-confirm.png`; iPhone's large capture shows the whole
  action (`after/ios/account-impact-confirm-large.png`).
- **What's wrong:** the message lists all five scheduled payees, the popover fills the screen
  height, and the only action reads "Close / accou…", cut at the popover's bottom edge; the arrow
  no longer points at the account's row.
- **Should be:** the action always visible: a count plus the first few names, or a sheet when the
  list is long.
- **Code:** `Screens/Accounts/AccountsView.swift:230` (`.confirmationDialog`); lines from
  `Core/EditReview.swift:106-121`.

### A6-F7 · major · Android · "Ask before reconciled entries change": the help is cut
- **Where:** Edit account → the new switch · light, dark, Arabic (English text, expected).
- **Images:** `after/android/account-protection-switch.png` (crop 0,1820), `-dark.png`, `-ar.png`
  (23:36 take).
- **Compared with:** `after/ios/account-protection-switch.png` (whole text); Android's own privacy
  card shows every line.
- **What's wrong:** the help stops at "…cleared balance before and aft…". "Older UrBudget apps
  don't ask first." never shows, and on a budget that needs the upgrade, "Turning this on needs a
  newer budget format…" would be hidden too.
- **Should be:** every line, as `MoreScreen.kt:350,353` does with `subtitleLines = Int.MAX_VALUE`.
- **Code:** `ui/AccountsReports.kt:421-423` keeps `SwitchRow`'s default `subtitleLines = 3`
  (`ui/Design.kt:531-532`).

### A6-F8 · major · all clients · One loan, two "Owed" figures
- **Where:** loan surfaces on the same day, same loan (Auto Loan) · light.
- **Images:** `after/ios/loan-list-planner.png`, `loan-payment-planned.png`, `loan-payment-lines.png`
  (Owed $8,043.92) against `after/ios/loan-header.png`, `loan-details-planner.png`, `loan-compare.png`
  (Owed $8,083.45); `after/ios/loan-plan-section.png`; `after/android/loan-payment-planned.png`
  against `after/android/loan-header.png` (Working balance −$8,043.92 directly above Owed $8,083.45);
  iPad `after/ipad/loan-list-planner.png`.
- **Compared with:** `reference/ios/loan-planner.png`, `reference/ios/loan-payment.png` (both
  $8,000.00).
- **What's wrong:** the planner list and Pay show the register balance ($8,043.92); the card,
  details and Compare show it plus the $39.53 interest estimate that Needs a look still asks about
  ($8,083.45). Inside Pay the figures contradict each other: Owed $8,043.92, pay $320.00, "Owed
  after: $7,800.43" (which is $8,083.45 + December interest − $320). Total cost then differs by
  client ($8,570.17 on iPhone, $8,609.70 on Android and desktop).
- **Should be:** one "Owed" everywhere, or the difference named ("includes $39.53 estimated
  interest").
- **Code:** iOS `LoanPlannerView.swift:31` (`LoanLine.owed = max(0, -balance)`) and `:1130` against
  `:601`, `TransactionsList.swift:1683` (`quote.long("owed")`), `LoanPayoffViews.swift:871`.
  Android `ui/LoanHeader.kt:300` (register balance).

### A6-F9 · major (Android) / minor (iPhone) · Unassigned banner at the largest text · pre-existing
- **Images:** `after/android/budget-overview-large2.png` (crop 0,150), also behind
  `subcategory-manager-large2.png`, `quick-assign-limit-large2.png`, `budget-actions-menu-large2.png`;
  `after/ios/budget-overview-large.png`.
- **What's wrong:** Android at font scale 2.0 cuts the figure to "$1,196.5" (last digit lost)
  while "Unassigned ›" keeps its width. iPhone at Accessibility XL hyphenates "Unas- / signed"
  beside the figure.
- **Should be:** the figure whole; at accessibility sizes the label under the figure.
- **Code:** Android `ui/BudgetScreen.kt` `UnassignedBanner` (~727: `Text(figure, 28.sp, maxLines = 1)`
  in a `weight(1f)` column); iOS `Screens/Budget/BudgetView.swift:1016` (`UnassignedBanner`, one
  HStack). Unchanged since `a58384ea`; no large-text reference exists.

### A6-F10 · major · Android · Spending ring and legend at font scale 2.0 · pre-existing
- **Images:** seen by the Android reports slice on `after/android/report-subcategory-rows-large2.png`
  as taken at 23:17 (Groceries selected); that file was replaced at 23:45 (the group page, ring centre "$506.55 /
  Every…" fitting, legend under the tab bar) and again at 23:58 (the drill sheet, no ring).
  **Not re-verified by the lead on a current file.**
- **What's wrong (23:17 take):** the ring centre showed "$358." with ".00" cut, and every legend
  row ran amount into share: "$358.0070.7%", "$84.0016.6%". At 1.3 "See transactions" was cut to "See".
- **Should be:** the amount whole, the share apart from it.
- **Code:** `ui/Charts.kt` `DonutMiddle` (~1163, one line that shrinks to 9 sp then clips),
  `BarRowView` ~1222 (share `widthIn(min = 52.dp)`, no start padding). Same at `6d88dc5d`.
- **Re-take:** the group page at 2.0 with Groceries selected, scrolled to the legend.

## Minor findings

### A6-F11 · minor · all clients · Delete category: "Ready to Assign" where the app says Unassigned
- **Images:** `after/desktop/category-delete.png`, `category-delete-keep.png`,
  `category-delete-replacement*.png`; `after/ipad/category-delete-replacement*.png`;
  `after/ios/category-delete.png`, `category-delete-keep*.png`, `category-delete-replacement*.png`;
  `after/android/category-delete.png`, `category-delete-replacement*.png`.
- **What's wrong:** the table's first row says "Ready to Assign" while the same sheet says "Move its
  history into: Unassigned" and the budget card says Unassigned. In German the row becomes "Bereit
  zur Zuweisung" against the app's "Nicht zugewiesen"; Arabic only matches by accident.
- **Should be:** "Unassigned".
- **Code:** desktop `CategoryReplacement.tsx:236`; iOS `Screens/Budget/CategorySheet.swift:1297`;
  Android `res/values/strings.xml:3880` (`category_delete_ready_to_assign`).

### A6-F12 · minor · desktop, iPhone, iPad · Overdue loan target worded as a deadline ahead
- **Images:** `after/desktop/budget-overview-wide.png` ("…by Novem…"), `shared-loan-category.png`;
  `after/ipad/budget-overview*.png`; `after/ios/budget-overview.png`, `-dark`,
  `budget-actions-menu.png`, `shared-loan-category.png`.
- **What's wrong:** Student & Personal Loans reads "$230.00 more needed by November 28th" on 17
  December. The engine's linked-target due date is the earliest queued installment, including the
  missed one (`funding.rs:587-588`); the clients word it as a future deadline, while the category
  sheet says "A minimum payment is past due." Android's budget row wasn't seen with this date
  (re-take `shared-loan-category` scrolled to the top).
- **Should be:** an overdue wording, like the loan header's "Late: {amount} was due {date}."
- **Code:** desktop `CategoryRow.tsx:127` (`targetText`, ignores `effectiveTarget.overdue`); iOS
  `Core/CategoryStatus.swift:92`.

### A6-F13 · minor · all clients · "Loans: 3" can't be translated (adds to capture item 3)
- **Images:** `after/desktop/account-impact-confirm*.png`, `after/ipad/account-impact-confirm*.png`,
  `after/ios/account-impact-confirm*.png`, `after/android/account-impact-confirm*.png`.
- **What's wrong:** besides being a bare line (item 3), "Loans" is built from the engine's JSON key
  by `genericLine` and never goes through translation, so it stays English in every language after
  the translation pass.
- **Should be:** a translated sentence like the schedules line above it.
- **Code:** desktop `EditReview.tsx:102-112`, `IMPACT_KNOWN` at `:247` has no `loans`; iOS
  `Core/EditReview.swift:93`; Android `EditReview.kt:97` (`genericLine`, from `impactLines` :136).

### A6-F14 · minor · all clients · Arabic lists joined with a Latin comma
- **Images:** `after/desktop/account-impact-confirm-ar.png`, `after/ipad/account-impact-confirm-ar.png`,
  `after/ios/account-impact-confirm-ar.png`, `after/android/account-impact-confirm-ar.png`.
- **What's wrong:** "التأمين الشامل, الراتب الشهري, …": Latin ", " instead of "،".
- **Should be:** the platform's list formatter, as December code already uses elsewhere (desktop
  i18n `list()`, `i18n/index.ts:229`; iOS `.formatted(.list(type: .and))`,
  `LoanPayoffViews.swift:710`).
- **Code:** desktop `EditReview.tsx:260` (`names.join(", ")`) and `:151` (`reasons.join`); iOS
  `Core/EditReview.swift:114`; Android `EditReview.kt:126`.

### A6-F15 · minor · all clients · Arabic amount and its currency code split across lines
- **Images:** `after/ios/budget-overview-ar.png` ("…يُحتسب 107.06 / SAR إنفاقًا…"),
  `category-delete-keep-ar.png`, `category-delete-replacement-ar.png`;
  `after/ipad/category-delete-replacement-ar.png`; `after/android/budget-overview-ar.png`;
  `after/desktop/quick-assign-limit-ar.png` ("1,200.00 ⃁ → 2,062.50 / ⃁", 2 of 4 rows).
- **What's wrong:** the line breaks between the number and its code or sign, so a figure reads as
  two pieces. Longer German or Russian sentences will hit it more often.
- **Should be:** a no-break space (U+00A0 or U+202F) between number and code; desktop's fixed
  150 px column `white-space: nowrap` and wider.
- **Code:** iOS `Core/CurrencyText.swift:26-27` (ordinary space); Android `Money.kt` formatter (same
  join); desktop `budget.css:1330-1336` (`.qa-tr`), `QuickAssign.tsx:490-492` (pre-existing column).

### A6-F16 · minor · desktop · Arabic picker: the expand chevron points right
- **Image:** `after/desktop/category-picker-children-ar.png` (chevron at x 770–805, y 745–780).
- **Compared with:** the same capture's collapsed sidebar chevron and the Split toggle (point left).
- **What's wrong:** the collapsed chevron on القهوة والمقاهي points right, the English way, and
  contradicts the keyboard (ArrowLeft opens it in right to left, `Combobox.tsx:207-208`).
- **Code:** `ui/Combobox.tsx:262-263` already picks `ChevronLeft` in RTL, then
  `styles.css:1421-1441` flips `.lucide-chevron-left` again. Always render `ChevronRight`.

### A6-F17 · minor · all clients · The Category field cuts the subcategory
- **Images:** desktop `after/desktop/editor-child.png`, `-dark`, `-hidden` ("Coffee & Cafés › Espres"),
  `editor-child-large.png` (child gone), `editor-split-children.png`, `-dark`, `-hidden`, `-large`
  ("Groceries › Pantry stapl", "› Hou"); iPhone `after/ios/editor-child-large.png` ("Coffee &
  Cafés…"); Android `after/android/editor-split-children-large.png` ("Groceries › / Household sup…"),
  `editor-child-large2.png` ("Coffee & Cafés › Espr…").
- **Compared with:** desktop register cells (ellipsis plus full path on hover, `Register.tsx:1922`);
  iPhone's split lines, which wrap in full; Android's own light capture.
- **What's wrong:** the child, the only thing telling split lines apart, is lost. On desktop it is
  cut mid-letter against the caret at the default window size with no ellipsis or tooltip, so
  German or Russian names will lose it routinely.
- **Should be:** desktop: ellipsis and the full path as the field's title; phones: two lines.
- **Code:** desktop `ui/Combobox.tsx:275` (title only with a description), `ui/ui.css:70-76`;
  iOS `Screens/Transactions/TransactionEditor.swift:709` (`formRow`, `lineLimit(1)`); Android
  `ui/TransactionsScreen.kt:1559` (`FormRow` `maxLines = 1`), `:1601-1602` (split card `maxLines = 2`).

### A6-F18 · minor · all clients · Category picker: parent rows break the figure column
- **Images:** `after/desktop/category-picker-children.png`, `-dark`, `-ar`, `-hidden` (crop
  1880,570–2180,900); `after/ipad/category-picker-children*.png`;
  `after/ios/category-picker-children*.png`, `-large.png` ("Gro- / ceries");
  `after/android/category-picker-children*.png`.
- **Compared with:** `reference/desktop/category-picker.png`, `reference/ios/category-picker.png`
  (one aligned column).
- **What's wrong:** rows that can expand put a 28–44 pt chevron after the amount pill, so their
  pills sit about 28–30 pt left of the others and the column zig-zags; desktop's focus highlight
  also stops short. On iPhone at Accessibility XL the chevron column pushes "Groceries" into
  "Gro- / ceries" (it fits in the bulk picker, which has no chevron).
- **Should be:** reserve the chevron slot on every row when any row can expand.
- **Code:** desktop `ui/Combobox.tsx:363-386`, `ui/ui.css:653-677`; iOS `UI/Pickers.swift:172-205`
  (`.frame(width: 44, height: 44)`).

### A6-F19 · minor · iPad, iPhone, Android · Register split chips unreadable (extends capture item 4)
- **Images:** `after/ipad/register-paths*.png`; `after/ios/register-paths*.png`,
  `register-child-filter*.png`, `saved-views-menu*.png`; `after/android/register-child-filter-large.png`,
  `-large2.png`, `register-paths-large2.png`, `saved-views-large.png`.
- **What's wrong:** the potluck split's chips read "Gro…" "Gro…" "+1", so the new path never shows
  and the two chips can't be told apart. At large text iOS clips them to slivers ("G", "G", half a
  "+1") while "Reimbursement" keeps full width. Android at 1.3 and 2.0 shrinks them to zero width
  (only "+1" remains, shifted by the leftover gaps) and the green "$48.00 reimbursed" chip covers
  the right end of "+1".
- **Should be:** each chip readable to at least "Groceries ›…"; the account name gives way first.
- **Code:** iOS `Screens/Transactions/TransactionsList.swift:59-64`, `:1405-1409` (Reimbursement
  `layoutPriority(1)`), `UI/Components.swift:112-127` (`TagChip`); Android
  `ui/TransactionsScreen.kt:838-846` (`weight(1f, fill=false)` chips, unweighted account,
  `ChipBack` `widthIn(max=180.dp)`).

### A6-F20 · minor · Android · Filtered register title cuts the child
- **Images:** `after/android/register-child-filter.png`, `-dark` ("Groceries › Pro…"), `-large`
  ("Groceries › …"), `-large2` ("Groceri…"), `-ar`; subtitle "1 Dec 2026 – 31 Dec …".
- **Compared with:** `after/ios/register-child-filter.png` (full title; range on its own row with Clear).
- **What's wrong:** the title is the only place that names the child being filtered.
- **Code:** `ui/TransactionsScreen.kt:522-533` (title), `:557` (`PhoneTopBar` with four round buttons).

### A6-F21 · minor · Android · Arabic date range reversed and clipped (code pre-existing)
- **Image:** `after/android/register-child-filter-ar.png` (subtitle, y 228–278).
- **Compared with:** `after/ios/register-child-filter-ar.png` ("1 ديسمبر 2026 – 31 ديسمبر 2026").
- **What's wrong:** the first date's runs are ordered 1 | 2026 | ديسمبر left to right, so month and
  year swap; "31" sits outside the ellipsis with its "3" clipped.
- **Code:** `ui/TransactionsScreen.kt:763-764` (`dateRangeLabel` wraps a "d MMM yyyy" date with an
  Arabic month in `Money.ltr`). Unchanged since `6d88dc5d`; "View in register" from a child row now
  reaches it.

### A6-F22 · minor · desktop · Rule editor with a subcategory: grid not widened
- **Images:** `after/desktop/payee-rule-child.png`, `-dark`, `-ar`, `-hidden`, `-large` (crop
  1700,820–2720,1700).
- **Compared with:** `reference/desktop/payee-rule-editor.png` (fields in one row, actions at the end).
- **What's wrong:** "Rule subcategory" lands in the narrow `auto` column meant for the buttons
  (~130 px); Cancel and Save rule drop to a second row at the start; the Category × now sits
  between Category and the subcategory and reads as belonging to it; at large text the select runs
  past the panel edge. The New rule form has the same grid (not captured).
- **Code:** `pages.css:154-167` (`repeat(3, minmax(0,1fr)) auto`), `PayeesPage.tsx:614`.

### A6-F23 · minor · desktop · "Rule subcategory" label
- **Images:** `after/desktop/payee-rule-child*.png`.
- **What's wrong:** the visible label is "Rule subcategory" beside "Category"; iPhone and Android say
  "Subcategory" (`PayeesView.swift:687`; Android `rule_subcategory`).
- **Code:** `PayeesPage.tsx:614`; `ChildSelect.tsx` uses `label` for both visible text and accessible name.

### A6-F24 · minor · desktop · Payee "Needs updating" shows "No subcategory" as chosen
- **Images:** `after/desktop/payee-needs-updating.png`, `-dark`, `-ar`, `-hidden`, `-large`.
- **Compared with:** `after/ios/payee-needs-updating.png`, `after/android/payee-needs-updating.png`
  (the archived "Warehouse club" shown selected with the note).
- **What's wrong:** the select says "No subcategory" while the note says "Warehouse club can't be
  chosen any more"; choosing "No subcategory" fires no change, so the note can't be settled that way.
- **Code:** `ChildSelect.tsx:41` (`value={unavailable ? "" : …}`), `:47-51` (no option for the stale one).

### A6-F25 · minor · desktop · Bank review: the waiting reason only lives in the closed dropdown
- **Image:** `after/desktop/bank-review-suggestion-large.png` (crop 1940,720–2580,1360).
- **Compared with:** `after/ios/bank-review-suggestion.png` (the reason on its own line).
- **What's wrong:** the reason is the "review" option's label, cut to "Same amount, another payee
  ...". "1 row needs a choice" doesn't say which row; narrower windows and translations will cut it
  at normal size.
- **Code:** `BankImport.tsx:422-428`, `import.css:208`.

### A6-F26 · minor · iPhone · Bank review: "Add as the scheduled …" cut before its date
- **Images:** `after/ios/bank-review-schedule-option.png`, `-ar.png`.
- **What's wrong:** the menu item stops at three lines: "Add as the scheduled Mobile phone plan due
  12…" (Arabic "…16/12/2…"): the date that identifies the occurrence is lost.
- **Should be:** a title ("Add as the scheduled transaction") with a subtitle ("Mobile phone plan ·
  due 12/16/2026").
- **Code:** `Screens/Imports/ImportsSupport.swift:208` (`BankStatementText.scheduleLink`), used at
  `BankReview.swift:254`, menu at `:396`.

### A6-F27 · minor · desktop · Hide amounts help promises an eye that isn't there
- **Images:** `after/desktop/settings-privacy*.png`, `settings-general-privacy.png`; masks without
  an eye in `budget-overview-hidden.png`, `sidebar-account-sections-hidden.png`,
  `card-payment-sources-hidden.png`.
- **What's wrong:** "Use the eye beside a hidden amount to see it for a moment." Ordinary desktop
  masks have no eye (only reviews do; amount fields reveal on click).
- **Code:** `PrivacySettings.tsx:18`; iOS uses the same sentence (`SettingsView.swift:335`), not checked there.

### A6-F28 · minor · desktop · Real-amounts prompt focuses Export
- **Image:** `after/desktop/real-amounts-prompt-hidden.png` (focus ring on Export).
- **What's wrong:** Enter exports the real figures at once. The app's other risky confirms focus the
  safe choice (`QuickAssign.tsx:522`, `CloudSettings.tsx:489`; the generic confirm focuses ×).
- **Code:** `PrivacyPrompt.tsx:26` (`data-autofocus` on Export). Focus Cancel.

### A6-F29 · minor · desktop · A declined change shows two messages
- **Image:** `after/desktop/review-declined.png` (surface still changing).
- **Compared with:** `reference/desktop/account-create.png`; iPhone `after/ios/review-declined.png`
  (one inline message).
- **What's wrong:** a red inline "Not saved." and a toast "Not saved. Your change is still here to try
  again." for one decline; the class comment calls it "Not an error to show".
- **Code:** `EditReview.tsx:60` (`ReviewDeclined`), `:70-77` (`useNotSavedMessage`).

### A6-F30 · minor · desktop · Reconciled-entries review: account name styled as a column heading
- **Images:** `after/desktop/edit-review-reconciled.png`, `-hidden.png` (surface still changing).
- **What's wrong:** "EVERYDAY CHECKING" is uppercase, 11 px, grey on grey: the global `th` rule on a
  `<th scope="row">`.
- **Should be:** the reset `loans.css:195-203` gives loan-compare's row labels.
- **Code:** `EditReview.tsx:214`, `cloud.css:362-377` (styles only `thead th`).

### A6-F31 · minor · iPhone · Edit review sheets don't take the app's accent
- **Images:** `after/ios/edit-review-reconciled.png`, `edit-review-upgrade.png`.
- **Compared with:** `reference/ios/account-create.png`, `after/ios/review-declined.png` (accent Cancel/Save).
- **What's wrong:** Cancel/Later and "Save the change"/"Upgrade this budget" are black, so the confirm
  action doesn't stand out and the sheet doesn't look like the app's other forms. (The cut titles
  "Upgrad…" and "Change re…" are capture item 9.)
- **Code:** `Core/EditReview.swift:299` hosts the sheet in a bare `UIHostingController` without
  `.tint(.urAccent)` (the root has it, `App/UrBudgetApp.swift:51`; sync gets it at `:199`).

### A6-F32 · minor · desktop · Delete category table: labels styled as headers, no container
- **Images:** `after/desktop/category-delete.png`, `category-delete-keep*.png`,
  `category-delete-replacement*.png`.
- **Compared with:** `reference/desktop/quick-assign-dialog.png` (`.qa-table`).
- **What's wrong:** row labels are `<th scope="row">`, so they read as uppercase column headings
  ("READY TO ASSIGN"); no rounded container; the last label keeps a bottom border; header cells
  don't wrap, so labels ~35% longer (German, Russian) push the table past the dialog.
- **Code:** `CategoryReplacement.tsx:227-241, 281`; no `.replace-figures` CSS exists. The fix
  pattern is `.loan-compare tbody th` (`loans.css:195-207`).

### A6-F33 · minor · desktop · "Keep as subcategory" box is the browser's default fieldset
- **Images:** `after/desktop/category-delete-keep.png`, `-ar`, `-hidden`.
- **What's wrong:** 2 px groove border, square corners, the table against its bottom edge. The loan
  plan fieldset (not captured) has the same look. (The checkbox on its own line is capture item 8.)
- **Should be:** the app's panel style (1 px `var(--border)`, `--radius`) with a gap.
- **Code:** `CategoryReplacement.tsx:165, 194`; no `fieldset` rule in `styles.css`.

### A6-F34 · minor · desktop · Delete category opens with focus on × (regression)
- **Images:** `after/desktop/category-delete.png`, `category-delete-replacement.png`, `-dark`, `-ar`,
  `-hidden`, `-large`.
- **Compared with:** `reference/desktop/category-delete.png` (focus on the picker).
- **Code:** `Modal` (`forms.tsx`) picks focus once on open, while the body is still a
  `<Placeholder>` (`CategoryReplacement.tsx:136-137`). Focus the picker when it mounts.

### A6-F35 · minor · desktop, Android · Long subcategory names can't be read
- **Images:** `after/desktop/subcategory-manager*.png` (incl. `-wide`), `subcategory-archived.png`
  ("Organic fruit and vegetables fr…"); `after/android/subcategory-manager-large.png`,
  `-large2.png` (cut at 2 lines).
- **Compared with:** `after/ios/subcategory-manager-large.png` (wraps in full).
- **What's wrong:** desktop cuts with no tooltip even when maximized (the inspector doesn't widen);
  Android cuts at 2 lines at large text, and German names will be cut at normal size.
- **Code:** desktop `SubcategoryManager.tsx:126`, `subcategories.css:38-45`; Android
  `ui/SubcategoryViews.kt:287` (`maxLines = 2`).

### A6-F36 · minor · all clients · Compare debts opens with nothing compared
- **Images:** `after/desktop/loan-compare.png`, `after/ios/loan-compare.png`,
  `after/ipad/loan-compare.png`, `after/android/loan-compare.png`.
- **What's wrong:** every Paid off and Interest cell is "—" and the sheet says "Enter at least that";
  the minimum is only a placeholder.
- **Should be:** compare at the minimums when the field is empty (desktop's own comment says so).
- **Code:** desktop `LoanCompare.tsx:38-40` (`limit: 0`); iOS `LoanPayoffViews.swift:834`; Android
  `LoanPayoff.kt:716`; engine `loan_views.rs:680`.

### A6-F37 · minor · desktop · Compare debts: debt names look like column headings
- **Images:** `after/desktop/loan-compare.png`, `-hidden.png`.
- **Code:** `LoanCompare.tsx:79` lacks the `loan-compare` class that `LoanPlanner.tsx:305` uses
  (`loans.css:191-204`).

### A6-F38 · minor · desktop · Warning notices show blue, and the sentence repeats
- **Image:** `after/desktop/shared-loan-category.png` (crop 2130,520–2700,1800).
- **Compared with:** the loan card's orange "Late:" line (`loan-category-section.png`).
- **What's wrong:** "A minimum payment is past due." is a blue info box and repeats in the
  explanation below.
- **Code:** no `.notice.warning` rule (`styles.css:1376-1383`); used at `BudgetInspector.tsx:579`,
  `:540`, `reports/Forecast.tsx:491`.

### A6-F39 · minor · all clients · Two "Edit plan" controls that go to different places
- **Images:** `after/desktop/loan-category-section.png`, `after/ios/linked-target.png`,
  `after/android/linked-target.png`.
- **Compared with:** `reference/desktop/category-inspector.png` (one Edit target).
- **What's wrong:** the loan card's "Edit plan" opens the plan form; the target's "Edit plan" a few
  rows below opens a page with only "Open planner", which is already the button above it.
- **Code:** desktop `LoanHeader.tsx:428-434`, `TargetEditor.tsx:121-127`; iOS `CategorySheet.swift:215`,
  `:409`; Android `ui/LoanHeader.kt:210`, `ui/BudgetSheets.kt:277`, `:1274`.

### A6-F40 · minor · desktop · Student Loan header: buttons mid-header
- **Image:** `after/desktop/loan-student-register.png`.
- **Compared with:** `reference/desktop/loan-register-header.png`, `after/desktop/loan-header.png`
  (buttons at the right edge).
- **Code:** with a status line and no issues `.loan-actions` lands in grid column 1
  (`loans.css:52-56`, order in `LoanHeader.tsx:296-330`).

### A6-F41 · minor · desktop, Android · "Next:" line figures don't add up
- **Images:** `after/desktop/loan-student-register.png`, `shared-loan-category.png`;
  `after/android/shared-loan-category.png`.
- **What's wrong:** "Next: $185.00 due 12/20/2026. $170.00 set aside · $80.00 still needed": 170 + 80
  is the $250 transfer (with the $65 extra), not the $185 installment in the same sentence.
- **Code:** desktop `LoanHeader.tsx:216-219` with `loanQuote.ts:256-265`; engine `loan_reads.rs:89-91`.

### A6-F42 · minor · desktop · "due on the 5"
- **Image:** `after/desktop/loan-planner-planned.png`.
- **What's wrong:** no ordinal; iOS says "5th", Android "day 5".
- **Code:** `LoanPlanner.tsx:211-215` (`String(saved.dueDay)`; use `ordinal()`).

### A6-F43 · minor · desktop, iPhone, iPad · "The $320.00 transfer on the 12/05/2026"
- **Images:** `after/desktop/loan-plan-form.png`, `after/ios/loan-plan-form.png`,
  `after/ipad/loan-plan-form.png`.
- **What's wrong:** "on the" before a full date. Android says "transfer on 12/05/2026".
- **Code:** desktop `LoanPlanForm.tsx:268`; iOS `LoanPayoffViews.swift:635`.

### A6-F44 · minor · desktop, Android · Planner: an orange line with no reason, the late installment missing
- **Images:** `after/desktop/loan-planner-planned.png`, `after/android/loan-planner-planned.png`.
- **What's wrong:** "01/05/2027: $320.00, not known yet" is grey, "02/05/2027: …" with the same words
  is orange; the late 12/05/2026 installment (which the header calls late) isn't listed.
- **Code:** desktop `LoanPlanner.tsx:222-230` (`short || overdue`), `loanQuote.ts:183-214`;
  Android `LoanPlanner.kt:188`.

### A6-F45 · minor · all clients · Pay: "Late:" line not in the warning colour
- **Images:** `after/desktop/loan-payment-planned.png` (crop 820,680–1900,1180),
  `after/ios/loan-payment-planned.png`, `loan-payment-lines.png`, `after/android/loan-payment-planned.png`.
- **Compared with:** the orange line on the loan card (`loan-header.png` on each).
- **Code:** desktop `LoanPayment.tsx:167` (no `warning-text`; also jammed against Amount,
  `loans.css:225`); iOS `LoanPlannerView.swift:1205`; Android `ui/LoanHeader.kt:346`.

### A6-F46 · minor · desktop · Matched-amount refusal squeezes "More options"
- **Image:** `after/desktop/loan-matched-amount-refused.png` (crop 546,980–2672,1200).
- **What's wrong:** the two-line error pushes "More options" onto two lines in a fixed 48 px row; a
  30–40% longer message (three lines) would spill out.
- **Code:** `TransactionRow.tsx:918-926`, `register.css:1001-1010`.

### A6-F47 · minor · desktop, Android · Remove plan doesn't follow the platform's destructive pattern
- **Images:** `after/desktop/loan-plan-form.png`, `after/android/loan-plan-form.png`.
- **Compared with:** desktop's secondary destructive style (Delete account, `CloudSettings.tsx:74`);
  iPhone `after/ios/loan-plan-form.png` (red, and asks "Remove the payoff plan?").
- **What's wrong:** desktop draws a solid red button as heavy as Save plan; Android a neutral
  outlined button that removes the plan at once, unconfirmed.
- **Code:** desktop `LoanPlanForm.tsx:310` (`secondary danger` → full red via `styles.css:378`; use
  `secondary danger-text`); Android `LoanPayoff.kt:701`, `:618`.

### A6-F48 · minor · iPhone · Loan labels cut in English
- **Images:** `after/ios/loan-compare.png` ("Each month for all of…"), `loan-payment-planned.png`,
  `loan-payment-lines.png` ("Of which interest an…").
- **Code:** `LoanPayoffViews.swift:848`, `LoanPlannerView.swift:1219` (`LabeledContent`); put the label
  above the field, as desktop does.

### A6-F49 · minor · iPad, iPhone, Android · Needs a look: two answers side by side
- **Images:** `after/ipad/loan-details-planner.png`, `after/ios/loan-details-planner.png`,
  `loan-issues.png`, `after/android/loan-header.png`, `loan-issues.png`.
- **What's wrong:** "Enter the transfer" and "Skip it: a payment stood in for it" share a row (~372 of
  516 pt on iPad); on the phones Skip already wraps to two centred lines in English, while the
  interest answers above are stacked.
- **Code:** iOS `LoanPayoffViews.swift:395-405`; Android `LoanPayoff.kt:407`.

### A6-F50 · minor · iPad, iPhone · Scheduled transfer named after the account you're in
- **Images:** `after/ipad/loan-header.png`, `after/ios/loan-header.png`.
- **What's wrong:** in the Auto Loan's register the plan's transfer reads "Transfer: Auto Loan";
  entered rows read "From: Everyday Checking".
- **Code:** `TransactionsList.swift:1538-1541` (`title(_:)` ignores the account; pre-existing logic,
  newly visible).

### A6-F51 · minor · all clients · One payment, three names
- **Images:** `after/ios/forecast-due-now.png`, `after/ipad/forecast-planned-loan-row.png`,
  `after/android/forecast-due-now.png`, `after/desktop/forecast-due-now.png`, and the loan registers.
- **What's wrong:** Due now titles the Auto Loan transfer "Car Payment" (its category), Coming up
  "No payee" (capture item 10), the register "Transfer: Auto Loan".
- **Should be:** one name everywhere, e.g. "To Auto Loan".
- **Code:** iOS `ReportModels.swift:2965` (falls back to the category name).

### A6-F52 · minor · iPad · Budget toolbar collapses into overflow
- **Images:** `after/ipad/target-forecast-treatment.png`, `-dark`, `-ar`, `subcategory-manager.png`,
  `-dark`, `-ar`.
- **Compared with:** `after/ipad/category-target-editor.png`, `loan-category-section.png`,
  `category-sheet-loan.png` (same width and seed, full toolbar).
- **What's wrong:** when the inspector opens by tapping a row, Help, Assistant, ⋯ and Search fold into
  the system "•••" and the month moves to its own row; opened by a launch route they stay inline.
- **Code:** `BudgetView.swift:337-351`; cause not confirmed (iOS 27 toolbar overflow after the width
  change, likely). Needs a check by whoever owns the budget page.

### A6-F53 · minor · iPad, iPhone, Android · Rows break inside words at large text (mostly pre-existing)
- **Images:** `after/ipad/register-paths-large.png`, `editor-split-children-large.png`;
  `after/ios/register-paths-large.png` ("Due / 12/05/2 / 026", "En- / ter", "Ski / p", "Sched- / uled");
  `after/android/editor-split-children-large2.png` ("Amoun / t"), `register-paths-large2.png`,
  `saved-views-large2.png` ("Reconcil / e"), `reimburse-by-child-large2.png` ("12/16/202 / 6").
- **Should be:** dates and buttons on one line; rows stack at accessibility sizes.
- **Code:** iOS `TransactionsList.swift:1497-1515` (October); Android `ui/TransactionsScreen.kt:1604`
  (fixed 124 dp; new), `:949`, `ui/Reimburse.kt:225-232`.

### A6-F54 · minor · iPad, iPhone · Uncategorized row off the grid (pre-existing)
- **Images:** `after/ipad/budget-overview*.png` (x 1431 vs 1409; 1658 vs 1679), `after/ios/budget-overview.png`,
  `-ar.png` ("0.00 SAR" beside the pill, no المخصّص label).
- **What's wrong:** "$0.00" and the pill sit ~11 pt off the Assigned/Available columns; at accessibility
  sizes every category row stacks but Uncategorized keeps one line with an unlabelled $0.00.
- **Code:** `Screens/Budget/BudgetView.swift:1297` (`UncategorizedLine`); compare `CategoryLine`
  `:1199-1230`. First visible because the reference seed has no uncategorized spending.

### A6-F55 · minor · iPad · "Spend- / ing" in Spending by subcategory at large text
- **Image:** `after/ipad/activity-by-child-large.png` (crop 1290,1840). iPhone's large capture stops
  above these rows.
- **Code:** `Screens/Budget/CategorySheet.swift:1495` (`ActivitySpendingSection.row`).

### A6-F56 · minor · iPad · "this phone" on an iPad (pre-existing wording)
- **Images:** `after/ipad/settings-privacy*.png` ("What stays on this phone…", Arabic الهاتف);
  `after/ios/learn-checkin-reminder.png` (the same "…, on this phone." string is used on iPad).
- **Code:** `Screens/Library/SettingsView.swift:329`; `Screens/Budget/GuideLearn.swift:185`. Say "this device".

### A6-F57 · minor · iPhone, Android · Notices keep their action beside the text at accessibility sizes
- **Images:** `after/ios/budget-overview-large.png` ("2 / transactions / need a / category…" beside
  Review), `after/ios/payee-rules-apply-large.png`; `after/android/budget-overview-large2.png`,
  `payee-rules-apply-large2.png`.
- **What's wrong:** the sentence is squeezed into about a third of the width, one or two words a line.
- **Code:** iOS `UI/Components.swift:161` (`Notice` puts the action below only for long actions);
  pre-existing component.

### A6-F58 · minor · desktop, iPhone · The rules Apply banner doesn't look like a notice
- **Images:** `after/desktop/payee-rules-apply*.png`, `payee-rule-child*.png`;
  `after/ios/payee-rules-apply.png`, `-dark`, `-ar`, `-large`.
- **What's wrong:** desktop: a bordered box with no fill or icon (the CSS predates the release; the
  banner shows now because the count is non-zero). iPhone: 12 pt narrower on each side than the cards
  below (x 34–449 vs 20–463 on the sheet).
- **Should be:** desktop `.notice` (`styles.css:1357-1377`); iPhone `listRowInsets(EdgeInsets())` as
  `BankReview.swift:500-510` does. Android's is right.
- **Code:** desktop `PayeesPage.tsx:659-672`, `pages.css:168-177`; iOS `PayeesView.swift:169-172`.

### A6-F59 · minor · iPhone · Minus sign left behind at a line break (pre-existing)
- **Image:** `after/ios/payee-default-pair-large.png` ("11 transactions · total - / $1,883.00").
- **Code:** `PayeesView.swift:396` with `Core/Money.swift:69-88` (ASCII hyphen). Use U+2212 or a joiner.
  Android keeps the sign with the figure.

### A6-F60 · minor · iPhone, Android · "Delete transaction?" talks about transfers for a purchase (pre-existing)
- **Images:** `after/ios/confirm-delete-transaction.png`, `after/android/confirm-delete-transaction.png`
  (same in both references).
- **Code:** iOS `TransactionEditor.swift:482` (message not conditional on a transfer).

### A6-F61 · minor · iPhone · Category sheet title cut, full name nowhere (pre-existing)
- **Image:** `after/ios/shared-loan-category.png` ("Student & P…").
- **Code:** `CategorySheet.swift:443` (inline title crowded by three toolbar buttons).

### A6-F62 · minor · iPhone · Spending chart readout cut at large text (pre-existing)
- **Image:** `after/ios/pinned-month-categories-large.png` ("$1,145.00 Everyday Sp…").
- **Code:** `ReportCharts.swift:211` (`lineLimit(1)`).

### A6-F63 · minor · desktop · Sidebar "Importing into …" wraps and is clipped (pre-existing)
- **Images:** `after/desktop/bank-review-suggestion.png`, `-dark`, `-hidden`, `-large` (crop 0,430–500,580).
- **Code:** `Sidebar.tsx:444-447`, `shell.css:64-71` (30 px item), `:94-96`.

### A6-F64 · minor · desktop · Rules table: Delete off screen at 125% (pre-existing)
- **Images:** `after/desktop/payee-rules-apply-large.png`, `payee-rule-child-large.png` (crop 1900,1060).
- **Code:** `PayeesPage.tsx:647`, `:674-675` (`minWidth` in `.table-scroll`, actions last).

### A6-F65 · minor · desktop · Dark filled buttons below 4.5:1 (pre-existing)
- **Images:** `after/desktop/category-delete-replacement-dark.png` (2.5:1), `budget-overview-dark.png`,
  `quick-assign-limit-dark.png`, `target-forecast-treatment-dark.png` (3.0:1); also in
  `reference/desktop/category-inspector-dark.png`.
- **Code:** dark `--negative`, `--accent` (`styles.css:118, 172`) with white text.

### A6-F66 · minor · Android · Month switcher at font scale 2.0 (pre-existing)
- **Images:** `after/android/budget-overview-large2.png` and the other budget-page large2 captures.
- **What's wrong:** "‹" draws over the help "?"; "›" isn't visible.
- **Code:** `ui/BudgetScreen.kt:700-706` (`MonthSwitcher`).

### A6-F67 · minor · Android · Account names break mid-word at font scale 2.0 (extends capture item 12)
- **Images:** `after/android/accounts-list-rules-large2.png`, `account-menu-large2.png`
  ("High-Yiel / d Savin…", "Reward / s Card").
- **Code:** `ui/AccountsReports.kt:232-243` (balance unweighted, title 2 lines).

### A6-F68 · minor · Android · Other cuts at font scale 2.0 (pre-existing)
- **Images:** every `-large2` capture (tab labels "Transacti…", "Accou…"); `card-payment-sources-large2.png`
  (sheet title "Pay Rewards …" with the right side empty); `budget-overview-large.png` ("Credit /
  Card …", "needed this mo…"); `editor-child-large2.png`, `editor-split-children-large2.png` (help "?"
  runs into Save); `register-paths-large2.png`, `register-child-filter-large2.png`,
  `payee-rules-apply-large2.png` (top-bar subtitle clipped); `report-subcategory-rows-large2.png` (23:58
  take: the drill's figure header reads "Transactio", clipped with no ellipsis; crop 0,560–1080,820).
- **Code:** `ui/Design.kt:335` (header keeps 96 dp both sides), `:349-360` (`TitleWithHelp`), `:409`
  (`PhoneTopBar` fixed 64 dp); `ui/ReportsScreen.kt:1278-1281` (three equal-weight `Figure`s, from
  October).

### A6-F69 · minor · Android · Reimburse header says "Split" for a one-category split
- **Images:** `after/android/reimburse-by-child*.png` ("Split", Arabic "مقسمة").
- **Compared with:** `after/ios/reimburse-by-child.png` ("Groceries").
- **Code:** `ui/Reimburse.kt:368-371` (`lines.size > 1`); iOS `ReimburseSheet.swift:236-238`, desktop
  `Reimburse.tsx:73,218` count categories.

### A6-F70 · minor · Android · "Due within" doesn't look changeable
- **Images:** `after/android/widget-settings-due-within.png`, `-dark`, `-ar`, `-large`.
- **Compared with:** `after/ios/widget-settings-due-within.png` (accent value with ⌃⌄); Android's own
  Learn reminder rows (chevron, `ui/LearnViews.kt:250,261`).
- **Code:** `ui/WidgetSettings.kt:140-142` (`chevron = false`, plain bold value).

### A6-F71 · minor · all clients · A payee's recent transactions name only the parent
- **Image:** `after/android/payee-default-pair.png` ("12/05/2026 · Rewards Card · Groceries · -$168.00";
  the register shows the same entry as "Groceries › Produce").
- **Code:** Android `ui/PayeeScreen.kt:162-171`; iOS `PayeesView.swift:409-411`; desktop
  `PayeesPage.tsx:385-386`.

### A6-F72 · minor · Android · Balance sheet: "Loan details & payoff" opens the planner
- **Image:** `after/android/balance-sheet-loan-row.png`.
- **What's wrong:** the item opens "Payoff planner · Auto Loan" (`ui/ReportViews.kt:1414`); elsewhere
  Android calls that "Payoff planner"/"Open planner", and "Loan details" is Edit account. The label and
  icon come from iPhone, where one sheet holds both.

### A6-F73 · minor · Android · Loan header: Needs a look pushes the actions off screen
- **Images:** `after/android/loan-header.png`, `loan-issues.png`.
- **Compared with:** `after/ios/loan-header.png` (one line "Needs a look: open Loan details & payoff.").
- **Code:** `ui/LoanHeader.kt:122` (`LoanIssues` before the buttons).

### A6-F74 · minor · iPhone, Android · Shared loan category breakdown doesn't add up
- **Images:** `after/android/shared-loan-category.png`, `after/ios/shared-loan-category.png`.
- **What's wrong:** under "Loan plan $400.00": Unpaid from earlier months $150.00, Minimum $335.00,
  Extra $65.00 = $550.00; nothing says the $150 is on top.
- **Code:** Android `ui/BudgetSheets.kt:1253-1266`.

### A6-F75 · minor · iPhone · Masked split amount loses its field border
- **Image:** `after/ios/editor-split-children-hidden.png` (`ebdc3d75`).
- **Compared with:** `after/ios/editor-split-children.png`, `after/desktop/editor-split-children-hidden.png`,
  `after/android/editor-split-children-hidden.png` (box kept).
- **What's wrong:** "•••" sits bare ~10 pt left of where the figure was; it no longer looks tappable.
- **Code:** `UI/AmountPrivacyViews.swift:147` (`.opacity(masked ? 0 : 1)` on the whole styled field)
  with `TransactionEditor.swift:782-785` (`.roundedBorder`).

### A6-F76 · minor · iPhone, Android · Quick assign's review has no eye of its own
- **Images:** `after/ios/quick-assign-limit-unassigned-hidden.png`; Android has no hidden capture of it.
- **Compared with:** `after/desktop/quick-assign-limit-hidden.png` (eye); the phones' own reconciled
  review and (iPhone) delete preview have one.
- **What's wrong:** to check the change before applying it, the person must turn Hide amounts off
  everywhere. Same question as capture item 14, on a second review.
- **Code:** iOS `Screens/Budget/UnassignedSheet.swift:379` (`QuickAssignPreview`); Android
  `ui/BudgetSheets.kt:1052` (`QuickAssignDialog`); desktop `QuickAssign.tsx:317-321`.

### A6-F77 · minor · iPhone, Android · Scheduled band hidden as bare masks
- **Images:** `after/ios/register-paths-hidden.png` ("30 days: ••• •••"; also behind
  `register-filters-hidden.png`, `saved-views-menu-hidden.png`); `after/android/register-paths-hidden.png`
  ("30 days: •••").
- **Compared with:** desktop "Next 30 days ••• out"; iPhone Schedules ("Going out", "Coming in").
- **What's wrong:** the signs were the only labels; masked, the line means nothing (VoiceOver: "Amount
  hidden Amount hidden").
- **Code:** iOS `TransactionsList.swift:721-731` (`scheduledBand`).

## Cosmetic findings

| ID | Platform · surface · condition | Image (compared with) | What's wrong → should be | Code |
|---|---|---|---|---|
| A6-F78 | desktop · Settings privacy · all | `after/desktop/settings-privacy*.png`, `settings-general-privacy.png` (`reference/desktop/settings-budget-transactions.png`) | No divider between the two rows → wrap in `setting-list` like every other panel | `PrivacySettings.tsx:15-28`, `settings.css:25-28` |
| A6-F79 | desktop · Add account, balance mode · all | `after/desktop/account-balance-mode*.png` (`after/ipad/account-balance-mode.png`) | Money owed / Positive balance sits under Credit limit and reads as part of it → right after Opening balance | `forms.tsx:362-403` |
| A6-F80 | desktop · inspector "Subcategories" heading · all | `after/desktop/subcategory-manager*.png`, `subcategory-archived*.png` | Sentence case; other inspector headings are uppercase, tracked → join the shared rule | `subcategories.css:5-10`, `budget.css:1005-1018` |
| A6-F81 | desktop · subcategory rename · code only, not captured | — | Save has no class (bare 26 px button) beside a `.secondary` Cancel → primary Save | `SubcategoryManager.tsx:115-120` |
| A6-F82 | desktop · menus' danger item · pre-existing | `after/desktop/category-context-menu.png` (same in reference) | "Delete…" centred → start-aligned | `styles.css:334-347`; `.menu-item { justify-content: flex-start }` |
| A6-F83 | desktop · payee Default category / subcategory · all | `after/desktop/payee-default-pair*.png`, `payee-needs-updating*.png` (crop 1180,440–2140,920) | The two stacked selects end at different edges → same width | `ChildSelect.tsx:38-51`, `PayeesPage.tsx:284` |
| A6-F84 | desktop · loan header answers · light, dark | `after/desktop/loan-header.png`, `-dark`, `loan-matched-amount-refused.png` (`loan-header-wide.png` fits) | "Waive the interest ($39.53)" and "Skip it: …" wrap alone, indented → keep each answer group together | `loans.css:228-230` |
| A6-F85 | desktop · planner spacing | `after/desktop/loan-planner.png`, `loan-planner-planned.png` (`reference/desktop/loan-planner.png`) | "What if" heading on the labels; Compare debts ~4 px from the footnote | `LoanPlanner.tsx:326-340` |
| A6-F86 | desktop · Review payment lines legend | `after/desktop/loan-reshape.png` | Browser-default legend → styled like Edit account's "Loan details" | `LoanReshape.tsx:105-106`, `loans.css:15, 236` |
| A6-F87 | desktop · Pay, charge type select | `after/desktop/loan-payment-planned.png` | "Interest" touches its chevron; longer labels will clip | `LoanPayment.tsx:222-226` (`.inline-fields > * { min-width: 0 }`) |
| A6-F88 | iPad, iPhone · split line path wrapped · large | `after/ipad/editor-split-children-large.png` (crop 900,1500) | Second line "supplies" centred → leading-aligned (Android is) | `TransactionEditor.swift:767-773` (`.multilineTextAlignment(.leading)`) |
| A6-F89 | iPad, iPhone · menu-picker value drops under its label | `after/ipad/category-target-editor.png` ("Automatic: Everyday spending"), `after/ios/loan-plan-form.png` (Monthly transfer), `after/ios/target-forecast-treatment-large.png`, `payee-*-large.png` | Value on its own indented line; German/Russian will do it for short values → shorter value or label above | `CategorySheet.swift:874-878`, `LoanPayoffViews.swift:630-636` |
| A6-F90 | iPad, iPhone · plan form | `after/ipad/loan-plan-form.png`, `after/ios/loan-plan-form.png` | "Edit plan" title repeated as the first section header → name the section ("Payments") | `LoanPayoffViews.swift:602-603, 670` |
| A6-F91 | iPad, iPhone, Android · loan category rows | `after/ipad/category-sheet-loan.png` (`reference/ipad/category-sheet-loan.png`), `after/ios/loan-details.png`, `linked-target.png`, `after/android/category-sheet-loan.png` | "Set up payoff plan" uses the same target symbol as the target rows → a distinct symbol | iOS `CategorySheet.swift:215-217, 236`; Android `ui/LoanHeader.kt:210-212` |
| A6-F92 | iPad, iPhone · "Suggested: same payee" | `after/ipad/bank-review-suggestion.png`, `-dark`, `-ar`; `after/ios/bank-review-suggestion.png`, `-dark`, `-ar` | ~20 pt icon gap and the row separator inset to the label's text (x 213 vs 97) → compact HStack, full separator | `Screens/Imports/BankReview.swift:383` |
| A6-F93 | iPhone · reconciled review rows | `after/ios/edit-review-reconciled.png` | "Before" value drops under its label and wraps at "· Reconciled"; "After" stays trailing → same layout for both | `Core/EditReview.swift:246, 260` |
| A6-F94 | iPhone · Add account, balance mode · all | `after/ios/account-balance-mode*.png` (`reference/ios/account-create.png`) | ~34 pt empty footer before Credit limit → omit the empty footer | `Screens/Accounts/AccountsView.swift:505, 579` |
| A6-F95 | iPhone · Quick assign preview · Arabic · pre-existing | `after/ios/quick-assign-limit-unassigned-ar.png` (`category-delete-keep-ar.png`) | Literal "→" left to right while the delete table mirrors it (A5-09 fixed this on Android) | `Screens/Budget/UnassignedSheet.swift:517, 543` |
| A6-F96 | iPhone, Android · new rows with no icon under rows with icons | `after/ios/payee-default-pair*.png`, `payee-needs-updating*.png`, `payee-rule-child*.png`, `learn-checkin-reminder.png`; `after/android/learn-checkin-reminder.png` | Label at the card edge under an icon column; separators step → icon in the icon column | iOS `PayeesView.swift:324, 687`, `GuideLearn.swift:139` |
| A6-F97 | iPhone · report drill figures stacked · large · pre-existing | `after/ios/report-subcategory-rows-large.png` | "Average" indented from its value while the others line up | `ReportsView.swift:2226, 2367` |
| A6-F98 | Android · Spending by subcategory total | `after/android/activity-by-child*.png` (`after/ios/activity-by-child.png`, bold) | Total row looks like its children → bold | `ui/BudgetSheets.kt:1309` |
| A6-F99 | Android · Compare debts wording | `after/android/loan-compare.png` | "Monthly amount for debts (USD)", "$4,200.00 owed ·" vs "Each month for all of them", "Owed $4,200.00 ·" | `strings.xml` `payoff_compare_limit` (4066), `payoff_compare_debt` (4076) |
| A6-F100 | Android · Needs a look actions | `after/android/loan-header.png`, `loan-issues.png` | Actions indented ~12 dp from their sentence, 54 dp apart → flush like the planner's Edit plan | `LoanPayoff.kt:317` |
| A6-F101 | Android · "••• → •••" · hidden | `after/android/category-delete-replacement-hidden.png` (`after/ios/…-hidden.png`) | The arrow sits ~3 dp below the masks | `ui/CategoryReplacement.kt:212` (`change_from_to`) |

## Known items these captures confirm (not re-reported)

- **Capture item 1** (untranslated Arabic): seen on every platform as expected; not flagged.
- **Item 2** (delete month): fixed; every re-take reads "Before and after, December 2026". The iPad
  and iPhone rows in captures.md that still say "January" describe older images.
- **Item 3** ("Loans: 3"): on all four platforms; A6-F13 adds that it can't be translated.
- **Item 4** (split chips): iPad, iPhone and Android; A6-F19 adds the large-text failures.
- **Item 5** (Mar 2029): `loan-register-header`, `loan-planner` on every platform (closed).
- **Item 8** (checkbox on its own line): `after/desktop/category-delete-keep*.png`. The cause is
  `label.check`, which has no CSS (the app's class is `checkbox-label`, `styles.css:627`); the loan
  radios in `.replace-loans` will stack the same way.
- **Item 9** (iPhone edit review titles cut): `edit-review-upgrade.png` "Upgrad…",
  `edit-review-reconciled*.png` "Change re…".
- **Item 10** ("No payee"): desktop, iPhone, iPad and Android (`after/android/forecast-planned-loan-row.png`).
- **Item 11** (future transfer listed as not recorded): every platform's Needs a look.
- **Item 12** (iPhone names cut at Accessibility XL): `accounts-list-rules-large`, `account-menu-large`
  (preview "R / … / …"), `card-payment-sources-large` ("What' / s set / aside"); Android: A6-F67.
- **Item 13** (iPhone editable amounts while hidden): fixed at `ebdc3d75`.
- **Item 14** (Android delete preview has no eye): confirmed; A6-F76 is the same question for Quick assign.
- **Change list, UI changes item 4** (phones' Close account form path says Save): desktop and iPad
  name the action; the phones still say Save.
- **A5-09** (Android delete arrow): fixed; `after/android/category-delete-replacement-ar.png` reads
  "4,288.43 SAR ← 4,266.87 SAR".
- **Masks:** every Amounts hidden capture on desktop (31), iPhone (37) and Android (33) was compared
  region by region with its light capture: no figure, no "+•••"/"−•••", masks the same glyph and
  colour as the platform's own, pills keep their shape, eyes alike.

## Coverage: every surface and condition looked at

One row per surface; conditions are the after-captures looked at (`l` light, `d` dark, `ar`
Arabic, `lg` large text, `lg2` Android font scale 2.0, `w` wide, `h` Amounts hidden). Every row
was compared with the reference named in the finding, or with the surface's own `reference/`
capture where one exists. "ok" means looked at and nothing to report beyond the known items.
"n/r" means not reviewable: the image doesn't show the state the surface needs.

### Desktop (216 captures; `reimburse-dialog*` skipped)

| Surface | Conditions | Verdict | Reason |
|---|---|---|---|
| account-balance-mode | l d ar lg h | A6-F79 | placement; masks fine |
| account-create | l | ok | matches reference |
| account-impact-confirm | l d ar lg h | A6-F13; ar A6-F14 | matches the generic confirm |
| account-protection-switch | l d ar lg h | ok | opening balance masked |
| activity-by-child | l d ar lg h w | A6-F2 | overlap in all six |
| activity-popover | l | ok | identical to reference |
| balance-sheet-loans | l | n/r | Loans collapsed |
| bank-import-page, bank-import-review | l | ok | identical |
| bank-review-statement-note | l | A6-F3 | |
| bank-review-suggestion | l d h | A6-F63; Suggested n/r | dropdowns closed |
| bank-review-suggestion | lg | A6-F25, A6-F63 | |
| bank-review-suggestion | ar | ok; Suggested n/r | |
| budget-overview | l w h | A6-F12 | hidden: overspending tip not shown |
| budget-overview | d | A6-F12, A6-F65 | |
| budget-overview | ar | ok | mirrored |
| budget-overview | lg | ok | CSS-zoom capture, not representative |
| budget-page, budget-underfunded-tab | l | ok | |
| bulk-categorize-children | l d ar lg h | n/r (ar rows A6-F1) | list not opened |
| card-payment | l | ok | identical |
| card-payment-sources | l d ar lg h | n/r | From list closed, empty state not shown |
| category-context-menu | l | A6-F82 | as reference |
| category-delete | l | A6-F11, A6-F32, A6-F34 | |
| category-delete-keep | l h | A6-F11, A6-F32, A6-F33 | item 8 |
| category-delete-keep | ar | A6-F32, A6-F33 | |
| category-delete-replacement | l ar lg h | A6-F11, A6-F32, A6-F34 | |
| category-delete-replacement | d | + A6-F65 | |
| category-inspector | l d ar | ok | |
| category-picker | l | ok | |
| category-picker-children | l d h | A6-F18 | |
| category-picker-children | ar | A6-F1, A6-F16, A6-F18 | |
| category-picker-children | lg | n/r | CSS zoom misplaces the popover |
| category-target-editor | l | ok | identical |
| edit-review-reconciled | l h | A6-F30 | surface still changing |
| edit-review-upgrade | l | ok | surface still changing |
| editor-child, editor-split-children | l d lg h | A6-F17 | |
| editor-child, editor-split-children | ar | A6-F1 | |
| forecast-due-now | l | A6-F4, A6-F51 | item 10 |
| forecast-planned-loan-row | l | n/r | top of Forecast only |
| learn-exact-examples | h | n/r | Learn index only |
| loan-category-section | l | A6-F39 | selected row scrolled out |
| loan-compare | l | A6-F36, A6-F37 | |
| loan-compare | h | A6-F37 | masks fine |
| loan-details, loan-payment, loan-register-header | l | ok | item 5 on the header |
| loan-header | l d | A6-F84 | item 11 |
| loan-header | w | ok | |
| loan-matched-amount-refused | l | A6-F46 | row under the sticky header |
| loan-payment-planned | l | A6-F45, A6-F87 | |
| loan-plan-form | l | A6-F43, A6-F47 | |
| loan-planner | l | A6-F85 | item 5 |
| loan-planner-planned | l | A6-F42, A6-F44, A6-F85 | |
| loan-reshape | l | A6-F86 | |
| loan-student-register | l | A6-F40, A6-F41 | |
| payee-default-pair | l d ar lg h | A6-F83 | |
| payee-needs-updating | l d ar | A6-F24, A6-F83 | |
| payee-needs-updating | lg h | A6-F24 | |
| payee-rule-child | l d ar h | A6-F22, A6-F23, A6-F58 | |
| payee-rule-child | lg | A6-F22, A6-F64 | |
| payee-rule-editor, payees-page, payees-rules | l | ok | |
| payee-rules-apply | l d ar h | A6-F58 | |
| payee-rules-apply | lg | A6-F58, A6-F64 | |
| quick-assign-dialog | l | ok | "Still needed" card as intended |
| quick-assign-limit | l lg h | n/r (limit control) | no selection, so no limit choices |
| quick-assign-limit | d | n/r; A6-F65 | |
| quick-assign-limit | ar | n/r; A6-F15 | |
| real-amounts-prompt | h | A6-F28 | |
| reconcile, register-card, register-date-presets, register-filters, register-row-context-menu | l | ok | |
| register-child-filter | l d h | ok | |
| register-child-filter | ar | A6-F1 | |
| register-child-filter | lg | n/r | CSS zoom scrolls the page |
| register-paths | l d lg h w | ok | |
| register-paths | ar | A6-F1 | |
| reimburse-by-child | l d ar lg h | ok | "Less detail" not seeded |
| report-balance-sheet | l d | ok | |
| report-forecast, report-spending-group, report-transactions-dialog, reports-overview | l | ok | |
| report-spending | l d ar | ok | |
| report-subcategory-rows | l d ar h w | ok | Arabic path inside the sentence reads correctly |
| report-subcategory-rows | lg | ok (rows) | title and footer cut by CSS zoom |
| review-declined | l | A6-F29 | |
| saved-views | l d h | ok | empty state only |
| saved-views | ar | A6-F1 (rows) | |
| saved-views | lg | n/r | popover misplaced by CSS zoom |
| schedule-editor, schedules-modal | l | ok | reference seed |
| settings-account-sync, settings-backup, settings-budget-transactions | l | ok | identical |
| settings-general-privacy | l | A6-F27, A6-F78 | |
| settings-privacy | l d ar lg h | A6-F27, A6-F78 | |
| shared-loan-category | l | A6-F12, A6-F38, A6-F41 | second loan card off screen |
| sidebar-account-menu | l | ok | |
| sidebar-account-sections | l d ar lg h | ok | chevrons mirrored |
| subcategory-archived | l | A6-F35, A6-F80 | |
| subcategory-archived | ar | A6-F80 | |
| subcategory-manager | l d ar lg h w | A6-F35, A6-F80 | |
| target-forecast-treatment | l ar lg h | A6-F80 | |
| target-forecast-treatment | d | A6-F80, A6-F65 | |
| transaction-full-form, -split, transaction-inline-editor (l d ar), transaction-inline-split | l | ok | |
| undo-toast | l | ok | |

### iPad (93 captures; `reimburse-sheet` skipped; no `-hidden` captures exist)

| Surface | Conditions | Verdict | Reason |
|---|---|---|---|
| account-balance-mode | l d ar lg | ok | |
| account-create, accounts-list, bank-import-review, budget-page, card-payment, settings | l | ok | identical to reference |
| account-impact-confirm | l d | A6-F13 | |
| account-impact-confirm | ar | A6-F13, A6-F14 | |
| account-impact-confirm | lg | A6-F6, A6-F13 | |
| accounts-list-rules | l d ar lg | ok (sections only) | long-press menu not shown |
| activity-by-child | l d ar | ok | |
| activity-by-child | lg | A6-F55 | |
| balance-sheet-loans | l | n/r | loan rows and menu not shown |
| bank-review-suggestion | l d ar | A6-F92 | |
| bank-review-suggestion | lg | ok | Suggested row off screen |
| budget-overview | l d ar | A6-F12, A6-F54 | |
| budget-overview | lg | A6-F54 | |
| category-delete-replacement | l d | A6-F11 | |
| category-delete-replacement | ar | A6-F5, A6-F11, A6-F15 | |
| category-delete-replacement | lg | A6-F5, A6-F11 | |
| category-picker-children | l d ar lg | A6-F18 | lg shows only Produce |
| category-sheet-loan | l | A6-F91 | |
| category-target-editor | l | A6-F89 | |
| editor-split-children | l d | ok | A6-F19 behind |
| editor-split-children | ar | A6-F1 | measured; the slice's "correct" was a misread |
| editor-split-children | lg | A6-F88 | A6-F53 behind |
| forecast-planned-loan-row | l | A6-F51 | item 10 |
| loan-category-section | l | ok (partly) | rows below cut off |
| loan-compare | l | A6-F36 | no amount entered |
| loan-details-planner | l | A6-F49 | planner below the fold |
| loan-header | l | A6-F50 | |
| loan-list-planner | l | A6-F8 | Owed $8,043.92 |
| loan-plan-form | l | A6-F43, A6-F90 | |
| loan-planner, loan-register-header | l | ok | item 5 |
| payee-default-pair | l d ar lg | ok | pair name right to left |
| payee-rules-apply | l d ar lg | ok | |
| payees, quick-assign-unassigned, register-filters, register-toolbar, report-balance-sheet, report-forecast, report-spending, schedules-list, transaction-editor | l | ok | identical to reference |
| register-paths | l d | A6-F19 | |
| register-paths | ar | A6-F1, A6-F19 | |
| register-paths | lg | A6-F19, A6-F53 | FAB covers the potluck row |
| reimburse-by-child | l d | ok | "Less detail" not seeded |
| report-subcategory-rows | l d ar lg | ok | |
| settings-privacy | d ar lg | A6-F56 | |
| settings-privacy | l | A6-F56; switch n/r | switch below the fold |
| subcategory-manager | l d ar | ok | A6-F52 behind |
| target-forecast-treatment | l d ar | ok | A6-F52 behind |
| target-forecast-treatment | lg | n/r | row off screen |

### iPhone (254 captures; `reimburse-sheet-*` and the 10 widget references skipped)

| Surface | Conditions | Verdict | Reason |
|---|---|---|---|
| account-balance-mode | l d ar lg | A6-F94 | |
| account-balance-mode | h | ok | |
| account-create, budget-page, card-payment, card-register, category-arrange, category-assign, category-details, category-menu, category-target-editor, payee-rule-editor, payees, payees-rules, reconcile, register-filters, register-toolbar, schedule-editor, schedules-list, settings, sync, transaction-editor-existing, transaction-split-lines, widget-settings, learn-reminder, category-picker, loan-payment, loan-planner, loan-register-header, category-sheet-loan, report-forecast, report-spending-drill, report-spending-group, quick-assign-modes, quick-assign-preview, quick-assign-unassigned | l | ok | each against its reference |
| account-impact-confirm | l d lg h | A6-F13 | the large popover isn't clipped on iPhone |
| account-impact-confirm | ar | A6-F13, A6-F14 | |
| account-menu | l d ar h | ok | |
| account-menu | lg | item 12 | |
| account-protection-switch | l d ar lg h | ok | |
| accounts-list | l d ar | ok | |
| accounts-list-rules | l d ar h | ok | |
| accounts-list-rules | lg | item 12 | |
| activity-by-child | l d ar h | ok | ar now rendered (record says not) |
| activity-by-child | lg | ok | child rows below the fold |
| balance-sheet-loan-row | l | ok | |
| balance-sheet-loans | l | n/r | Liabilities off screen |
| bank-import-review | l | n/r | shows "could not be opened" |
| bank-review-schedule-option | l ar | A6-F26 | menu open now |
| bank-review-suggestion | l d ar | A6-F92 | |
| bank-review-suggestion | lg h | ok | |
| budget-actions-menu | l d ar lg h | ok | A6-F12 / A6-F57 behind |
| budget-overview | l d | A6-F12, A6-F54 | |
| budget-overview | ar | A6-F15, A6-F54 | |
| budget-overview | lg | A6-F9, A6-F57 | |
| budget-overview | h | ok | |
| bulk-categorize-children | l d ar lg h | n/r | entries can't take a child |
| card-payment-sources | l d ar h | n/r | picker not open, no empty state |
| card-payment-sources | lg | n/r; item 12 | |
| category-delete | l | A6-F11 | "1 loan", December fixes visible |
| category-delete-keep | l h | A6-F11 | |
| category-delete-keep | ar | A6-F5, A6-F11, A6-F15 | |
| category-delete-replacement | l d h | A6-F11 | |
| category-delete-replacement | ar | A6-F5, A6-F11, A6-F15 | |
| category-delete-replacement | lg | A6-F5, A6-F11 | table below the fold |
| category-picker-children | l d ar h | A6-F18 | |
| category-picker-children | lg | A6-F18 ("Gro- / ceries") | |
| category-sheet-loan-section | l | n/r | not scrolled to Pays Auto Loan |
| category-sheet-needs | l d ar | ok | |
| confirm-delete-transaction | l | A6-F60 | |
| edit-review-reconciled | l | A6-F31, A6-F93 | item 9 |
| edit-review-reconciled | h | ok | own eye; item 9 |
| edit-review-upgrade | l | A6-F31 | item 9 |
| editor-child | l d h | ok | |
| editor-child | ar | A6-F1 | |
| editor-child | lg | A6-F17 | |
| editor-split-children | l d | ok | |
| editor-split-children | ar | A6-F1 | |
| editor-split-children | lg | A6-F88 | |
| editor-split-children | h | A6-F75 | |
| forecast-due-now | l | A6-F4, A6-F51 | item 10 |
| forecast-planned-loan-row | l | A6-F4 | item 10 |
| learn-checkin-reminder | l | A6-F56, A6-F96 | reminder off |
| linked-target | l | A6-F39, A6-F91 | |
| loan-category-section | l | n/r | half-height sheet ends at Upcoming |
| loan-compare | l | A6-F8, A6-F36, A6-F48 | |
| loan-compare | h | ok | |
| loan-details | l | A6-F91 | item 5 |
| loan-details-planner | l | A6-F8, A6-F49 | item 11 |
| loan-details-planner | h | ok (planner fields n/r) | |
| loan-header | l | A6-F8, A6-F50 | |
| loan-issues | l | A6-F49 | item 11 |
| loan-list-planner | l | A6-F8 | |
| loan-payment-lines, loan-payment-planned | l | A6-F8, A6-F45, A6-F48 | |
| loan-plan-form | l | A6-F43, A6-F89, A6-F90 | |
| loan-plan-form | h | ok | |
| loan-plan-section | l | A6-F8 | |
| loan-reshape | l | ok | |
| payee-default-pair | l d ar | A6-F96 | |
| payee-default-pair | lg | A6-F59, A6-F89 | |
| payee-default-pair | h | ok | |
| payee-needs-updating | l d ar | A6-F96 | |
| payee-needs-updating | lg h | ok | |
| payee-rule-child | l d ar | A6-F96 | |
| payee-rule-child | lg | A6-F57 | |
| payee-rule-child | h | ok | |
| payee-rules-apply | l d ar | A6-F58 | |
| payee-rules-apply | lg | A6-F57, A6-F58 | |
| payee-rules-apply | h | ok | |
| pinned-month-categories | l d ar | ok | October pinned |
| pinned-month-categories | lg | A6-F62 | category rows under the tab bar |
| quick-assign-limit | l d ar lg | n/r | Unassigned covers the need |
| quick-assign-limit | h | ok | |
| quick-assign-limit-unassigned | l d lg | n/r (toggle) | |
| quick-assign-limit-unassigned | ar | A6-F95 | |
| quick-assign-limit-unassigned | h | A6-F76 | |
| real-amounts-prompt | l | ok | system alert |
| reconcile | h | ok | the No path not shown |
| register-child-filter | l d lg | A6-F19 | |
| register-child-filter | ar | A6-F1, A6-F19 | |
| register-child-filter | h | ok | |
| register-filters | h | ok (bounds n/r) | bounds empty |
| register-paths | l d | A6-F19 | |
| register-paths | ar | A6-F1, A6-F19 | |
| register-paths | lg | A6-F19, A6-F53 | |
| register-paths | h | A6-F77 | |
| reimburse-by-child | l d lg | ok | split by subcategory not visible |
| report-balance-sheet | l d ar | ok | |
| report-spending | l d ar | ok | |
| report-subcategory-rows | l ar | ok | Arabic path in the sentence reads correctly |
| report-subcategory-rows | d | n/r | Spending list, not the drill |
| report-subcategory-rows | lg | A6-F97 | rendered now (record says not) |
| report-subcategory-rows | h | ok | |
| review-declined | l | ok | |
| saved-views-menu | l d lg h | ok | A6-F19 behind |
| saved-views-menu | ar | A6-F1 | chips behind the menu |
| saved-views-save | l ar | ok | the keyboard tip is gone |
| schedules-list | h | ok | no "+" before masks |
| settings-privacy | l d ar lg h | ok | |
| shared-loan-category | l | A6-F12, A6-F61, A6-F74 | |
| subcategory-archived | l ar | ok | |
| subcategory-manager | l d ar lg h | ok | ar now rendered (record says not) |
| target-forecast-treatment | l d ar h | ok | |
| target-forecast-treatment | lg | A6-F89 | |
| transaction-editor | l d ar | ok | |
| widget-settings-due-within | l d ar lg h | ok | |

### Android (251 captures, 14 of them re-taken 23:35–00:06 and looked at by the lead; `reimburse-sheet*` skipped)

| Surface | Conditions | Verdict | Reason |
|---|---|---|---|
| account-create, budget-overflow-menu, budget-page, budget-underfunded, budget-views-menu, card-payment, card-register, category-assign, category-details, category-menu, category-target-editor, edit-review-upgrade, payee-editor, payee-rule-editor, payees, payees-rules-section, reconcile, register-dates, register-filters, register-search-pills, report-balance-sheet, report-forecast, report-spending-drill, report-spending-group-selected, reports-index, schedule-editor, schedules-list, settings, sync, transaction-editor-existing, transaction-split-lines, widget-settings, learn-reminder, loan-details, loan-payment, loan-planner, loan-register-header, category-picker, quick-assign-modes, quick-assign-preview, quick-assign-unassigned | l | ok | each against its reference |
| account-impact-confirm | l d lg lg2 h | A6-F13 | |
| account-impact-confirm | ar | A6-F13, A6-F14 | |
| account-menu | l d ar lg h | ok | |
| account-menu | lg2 | A6-F67, A6-F68 | |
| account-protection-switch | l d ar | A6-F7 | ar is the 23:36 take |
| account-protection-switch | lg lg2 | n/r | switch at the screen's bottom edge |
| account-protection-switch | h | ok | |
| accounts-list | l d ar | ok | |
| accounts-list-rules | l d ar lg h | ok | |
| accounts-list-rules | lg2 | A6-F67, A6-F68 | |
| activity-by-child | l d ar lg | A6-F98 | |
| activity-by-child | lg2 h | ok | |
| balance-sheet-loan-row | l | A6-F72 | |
| balance-sheet-loans | l | ok | |
| budget-actions-menu | l d ar lg h | ok | |
| budget-actions-menu | lg2 | A6-F66 | |
| budget-overview | l d h | ok | |
| budget-overview | ar | A6-F15 | |
| budget-overview | lg | A6-F68 | |
| budget-overview | lg2 | A6-F9, A6-F57, A6-F66 | |
| card-payment-sources | l d ar lg h | n/r | picker closed, no empty state |
| card-payment-sources | lg2 | n/r; A6-F68 | |
| category-delete | l | A6-F11 | December month (item 2 fixed) |
| category-delete-replacement | l d | A6-F11 | |
| category-delete-replacement | ar | ok | A5-09 fixed |
| category-delete-replacement | lg | A6-F5, A6-F11 | |
| category-delete-replacement | lg2 | A6-F5, A6-F11, A6-F66 | |
| category-delete-replacement | h | A6-F101 | no eye: item 14 |
| category-picker-children | l d ar lg | A6-F18 | |
| category-picker-children | lg2 | A6-F18, A6-F68 | |
| category-picker-children | h | ok | scrolled higher than light |
| category-sheet-loan | l | A6-F91 | item 5 |
| category-sheet-needs | l d ar | ok | |
| confirm-delete-transaction | l | A6-F60 | |
| editor-child | l d ar lg h | ok | ar path correct |
| editor-child | lg2 | A6-F17, A6-F68 | |
| editor-split-children | l d ar w h | ok | ar paths correct |
| editor-split-children | lg | A6-F17 | |
| editor-split-children | lg2 | A6-F53, A6-F68 | |
| forecast-due-now | l | A6-F51 | |
| forecast-planned-loan-row | l | A6-F4 | item 10 |
| learn-checkin-reminder | l | A6-F96 | reminder off |
| linked-target | l | A6-F39 | |
| loan-category-section | l | ok | |
| loan-compare | l | A6-F36, A6-F99 | |
| loan-compare | h | ok | |
| loan-details-planned | l h | n/r | keyboard covers the fields |
| loan-header | l | A6-F8, A6-F49, A6-F73, A6-F100 | item 11 |
| loan-issues | l | A6-F49, A6-F100 | item 11 |
| loan-payment-planned | l | A6-F8, A6-F45 | |
| loan-plan-form | l | A6-F47 | |
| loan-plan-form | h | ok | |
| loan-planner-planned | l | A6-F44 | |
| loan-planner-planned | h | ok | |
| payee-default-pair | l | A6-F71 | |
| payee-default-pair | d ar lg lg2 h | ok | |
| payee-needs-updating | l d ar lg lg2 h | ok | archived name shown with the note |
| payee-rule-child | l d lg h | ok | |
| payee-rule-child | ar | ok | 23:56 take: rule editor mirrored; "Subcategory" in English (expected) |
| payee-rules-apply | l d ar lg h | ok | notice as wide as the cards; ar paths correct |
| payee-rules-apply | lg2 | A6-F57, A6-F68 | |
| pinned-month-categories | l d lg | ok | 00:01–00:03 takes: October 2026 pinned, category rows |
| pinned-month-categories | lg2 | A6-F68 | 00:04 take; tab labels cut, rows wrap cleanly |
| pinned-month-categories | ar | ok | 00:05 take: October 2026 pinned, mirrored, chevrons point left |
| quick-assign-limit | l d ar lg lg2 | n/r (control) | the chip is on the category keypad |
| quick-assign-limit | h | ok | |
| register-child-filter | l d | A6-F19, A6-F20 | item 4 |
| register-child-filter | ar | A6-F20, A6-F21 | paths correct |
| register-child-filter | lg lg2 | A6-F19, A6-F20 (lg2 also A6-F68) | |
| register-child-filter | h | ok | |
| register-paths | l d ar lg | ok | item 4; ar chips correct |
| register-paths | lg2 | A6-F19, A6-F53, A6-F68 | |
| register-paths | h | A6-F77 | |
| register-toolbar | l | n/r | shows the Budget page |
| reimburse-by-child | l d ar lg | A6-F69 | |
| reimburse-by-child | lg2 | A6-F53, A6-F69 | |
| reimburse-by-child | h | ok | |
| report-spending | l d ar | ok | |
| report-subcategory-rows | l d ar lg w | ok | 23:40–23:57 takes; drill shown; ar path measured correct |
| report-subcategory-rows | lg2 | A6-F68 | 23:58 take: drill shown, "Transactio" clipped; A6-F10 was seen on the 23:17 take |
| report-subcategory-rows | h | ok | 23:47 take |
| saved-views | l d ar h | ok | empty state only |
| saved-views | lg | A6-F19 | |
| saved-views | lg2 | A6-F53 | |
| settings-privacy | l ar | ok | |
| settings-privacy | d h | ok | card partly under the bottom bar |
| settings-privacy | lg | n/r | only the section header shows |
| shared-loan-category | l | A6-F41, A6-F74 | scrolled past the title |
| sms-review | l | n/r | SMS-access onboarding, not the review |
| subcategory-archived | l ar | ok | |
| subcategory-manager | l d ar h | ok | |
| subcategory-manager | lg lg2 | A6-F35 | |
| target-forecast-treatment | l d ar lg lg2 h | ok | |
| transaction-editor | l d ar | ok | |
| transaction-split-lines | h | ok | the new empty line shows 0.00, as intended |
| widget-settings-due-within | l d ar lg | A6-F70 | |
| widget-settings-due-within | h | ok | |

## Re-takes needed

**Desktop**
- `card-payment-sources` ×5: From list open; and the empty state with **Add account** (no open
  on-budget cash account).
- `quick-assign-limit` ×5: Quick assign on 2+ selected categories → Underfunded; one with Remember
  set so Reset shows.
- `bulk-categorize-children` ×5: open the list and expand Groceries.
- `bank-review-suggestion` ×5: the dropdown open on the Oakwood row and on the waiting row.
- `bank-review-statement-note`, `activity-by-child*`, `category-delete*`, `account-impact-confirm*`:
  after their fixes (A6-F3, A6-F2, A6-F11/F32–F34, A6-F13/F14).
- `learn-exact-examples-hidden`: a lesson with example figures (after the help agent).
- `budget-overview-hidden`: with the "Last month's overspending" tip showing.
- `balance-sheet-loans`: Loans expanded to the loan rows. `forecast-planned-loan-row`: scrolled to
  Coming up. `loan-category-section`, `shared-loan-category`: the selected row and the whole
  inspector in view. `loan-matched-amount-refused`: the row clear of the sticky header.
- Not captured: picker search ("Available in …"); the editor's "Subcategory unavailable" + Clear;
  the full form with a child and with split children; the schedule editor with a child;
  `schedules-modal` on the release seed; a saved view, its name on the button, Update/Rename/Delete,
  the name popover and the repair dialog; an expanded split row; reimburse "Less detail" and
  "Confirm and record" (needs a ~97-line deposit).
- Every loan surface in dark, Arabic, large and hidden (only light, `loan-compare-hidden`, header
  dark and wide exist).
- Every `-large` capture: the CSS zoom on `<html>` misplaces popovers, scrolls the page and scales
  `.modal`'s max height; take large text with webview zoom, or treat these as not representative.
- `edit-review-*`, `review-declined`: after storage and sync integration.

**iPad**
- **Every Amounts hidden capture**: none exist; take them at or after `ebdc3d75`.
- `settings-privacy` (light): scroll to the Hide amounts switch.
- `accounts-list-rules` ×4: the long-press menu on a card and on a cash account.
- `category-delete-replacement`: with a category destination (keep-as-subcategory, loan section).
- `balance-sheet-loans`: expand Loans, long-press a loan row. `loan-details-planner`,
  `loan-category-section`, `target-forecast-treatment-large`: scroll to the rows. `loan-compare`:
  enter an amount. `register-paths-large`: scroll the potluck row out from under the FAB.
  `category-picker-children-large` (optional): scroll to the children.
- Not rendered per the record: `subcategory-manager-large`, `reimburse-by-child-large`.
- All Arabic captures after the translation pass and the A6-F1 fix.

**iPhone**
- `quick-assign-limit` ×4, `quick-assign-limit-unassigned` ×4: a month where Unassigned can't cover
  the need.
- `card-payment-sources` ×4: From picker open; the empty state.
- `bank-import-review`: shows "The selected file could not be opened" (file probably not staged;
  if it was, it's an app defect).
- `bulk-categorize-children` ×4: entries that can take a subcategory.
- `balance-sheet-loans`: scroll to Liabilities. `category-sheet-loan-section`: scroll to Pays Auto
  Loan. `loan-category-section` (optional): full height.
- `report-subcategory-rows-dark`: wrong screen (should be the Groceries drill).
- `activity-by-child-large`, `category-delete-replacement-large`, `pinned-month-categories-large`:
  scroll to the rows the surface is about.
- `learn-checkin-reminder`: with the reminder on. `reimburse-by-child`: the split by subcategory and
  "Less detail"; no Arabic capture exists. `schedule-editor` with a subcategory: not captured.
- Hidden: `loan-details-planner-hidden` (scroll to the planner fields), `register-filters-hidden`
  (set a bound), `saved-views-menu-hidden` (a saved view with an amount bound), `reconcile-hidden`
  (the No path, optional); `real-amounts-prompt-hidden` doesn't exist on iPhone.
- `edit-review-*`, `review-declined`: after storage and sync integration.
- The 10 widget references were not re-captured (outstanding in the record).

**Android**
- `card-payment-sources` ×5: as iPhone. `quick-assign-limit` ×5: the category sheet's Assigned
  keypad (`BudgetSheets.kt:305-307`) on a seed where Unassigned is less than the need.
- `account-protection-switch-large`, `-large2`, `settings-privacy-large`, `-dark`: scroll so the row
  and its help show.
- The Spending group page at font scale 2.0 with Groceries selected, scrolled to the legend (A6-F10).
- `payee-rule-child`: no `-large2` exists.
- `register-toolbar`: shows the Budget page. `register-paths`: the single-path row is under the FAB.
- `loan-details-planned` (and `-hidden`): without the keyboard. `shared-loan-category`: also from the
  top (to check A6-F12 and A6-F61 on Android).
- `category-delete-replacement`: with a category destination. `subcategory-manager`: wide (the
  change list marks it for the wide layout).
- `learn-checkin-reminder`: reminder on, plus dark, Arabic, large. `saved-views`: a saved view,
  Update/Rename/Delete, the repair prompt. `schedule-editor`, `schedules-list`: on the release seed
  with a child.
- Hidden: `reconcile-hidden` (the No step), `category-picker-children-hidden` (the light scroll),
  `settings-privacy-hidden` (one row further).

## Missing or not reviewable captures

- **iPad, Amounts hidden:** no captures at all, so the privacy sweep is unchecked on iPad.
- **Android, not rendered or missing:** `sms-review-rows`, `sms-review-editor`,
  `sms-row-subcategory-chips`, `sms-editor-subcategory-picker` (need SMS access and a real
  self-sent text; `sms-review` shows onboarding); `loan-planner-plan`; Review payment lines
  (`loan-reshape`, payment lines); `loan-statement`; Compare with an amount; the planner's what-if
  and "Use as my plan"; the Set up payoff plan form and its shared-funding notes; Confirm paid off;
  Needs-a-look types other than the missing charge and the open transfer; `schedules-list-hidden`,
  `register-filters-hidden` and a Quick assign review hidden capture (the record says they were
  added "on the phones"; only iPhone has them); `settings-privacy` and `widget-settings-due-within`
  at font scale 2.0 (record).
- **iOS, not rendered per the record:** `activity-by-child-ar`, `report-subcategory-rows-large` and
  `subcategory-manager-ar` exist now; the record should be updated. iPhone `pinned-month-categories`
  and `reimburse-by-child` have no hidden capture by design.
- **Widgets (iPhone and Android):** not re-captured; nothing in this review covers them.
- **Not reachable offline (out of scope for captures):** assistant surfaces, sync device approval
  beyond the Sync page, library.
- **Commit not recorded:** the 14 Android files re-taken at 23:35–00:06 (listed under "What each set
  was taken at").
