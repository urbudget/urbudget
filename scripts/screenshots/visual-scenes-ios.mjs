/**
 * The iPhone and iPad scenes for visual-ios.mjs: the reference captures again (`seed: 'reference'`,
 * the same routes and conditions as docs/plans/2026-12-17-implementation/ui-references.md) and the
 * release's own surfaces on the release seed.
 *
 * A scene: `name` (the file name), `launch` (arguments after the seed and condition), `steps` (the
 * driver's steps, ios-driver/Driver/DriverTests.swift), `conditions` (default: all five for a
 * stable surface, light only for `stable: false`), `ipad: false` / `ipadOnly`, `isolate` (a fresh
 * install: the scene changes the budget).
 */
const tabs = ['Budget', 'Transactions', 'Accounts', 'Reports', 'More'];
const up = { swipe: 'up', after: 1 };
// In Arabic "Available" also heads every group on Budget, and a swipe there folds the group: use a row only the sheet has.
const sheetUp = { swipe: 'up', on: 'Available', onAr: 'المُرحَّل من الشهر الماضي', contains: true, optional: true, after: 1 };
// Budget-page rows. An earlier scene's tap can land on the pinned group header and fold Daily Spending, and
// the fold is kept: open it again first. `center` brings the row out from under that header.
const unfold = { tap: 'Expand Daily Spending', tapAr: 'توسيع', contains: true, optional: true, after: 1 };
const budgetRow = (name) => [unfold, { scrollTo: name, center: true }, { tap: name, kind: 'text', after: 1.5 }];
const groceries = budgetRow('Groceries');

// Reference captures again (identical routes, reference seed).
const reference = [
  { name: 'account-create', launch: ['-tab', 'accounts', '-open', 'addAccount'], ipad: true },
  { name: 'accounts-list', launch: ['-tab', 'accounts'], conditions: ['light', 'dark', 'ar'], ipad: true },
  { name: 'bank-import-review', launch: ['-openFile', 'statement.csv'], settle: 6, ipad: true },
  { name: 'budget-page', ipad: true },
  { name: 'card-payment', launch: ['-tab', 'accounts', '-open', 'pay'], ipad: true },
  { name: 'card-register', launch: ['-open', 'cardRegister'] },
  { name: 'category-arrange', launch: ['-open', 'arrange'] },
  { name: 'category-assign', launch: ['-open', 'assign'] },
  { name: 'category-delete', launch: ['-open', 'category'], steps: [{ swipe: 'up', after: 1 }, { tap: 'Category actions', contains: true }, { tap: 'Delete category', contains: true }] },
  { name: 'category-details', launch: ['-open', 'categoryDetails'] },
  { name: 'category-menu', launch: ['-open', 'category'], steps: [{ swipe: 'up', after: 1 }, { tap: 'Category actions', contains: true }] },
  { name: 'category-picker', launch: ['-open', 'categoryPicker'] },
  { name: 'category-sheet-loan-section', launch: ['-open', 'category'], steps: [{ swipe: 'up', after: 1.2 }] },
  { name: 'category-sheet-loan', launch: ['-open', 'category'], ipad: true },
  { name: 'category-sheet-needs', launch: ['-open', 'needs'], conditions: ['light', 'dark', 'ar'] },
  { name: 'category-target-editor', launch: ['-open', 'target'], ipad: true },
  // A6-F52 (iPad): the budget's toolbar with the inspector opened by a tap on a row, and by a launch route.
  { name: 'budget-inspector-tapped', conditions: ['light', 'dark', 'ar'], steps: [...groceries], ipadOnly: true },
  { name: 'budget-inspector-route', conditions: ['light', 'dark', 'ar'], launch: ['-open', 'category'], ipadOnly: true },
  { name: 'confirm-delete-transaction', launch: ['-open', 'edit'], steps: [{ tap: 'Split between categories' }, { scrollTo: 'Delete transaction' }, { tap: 'Delete transaction' }] },
  { name: 'learn-reminder', launch: ['-open', 'learn'] },
  { name: 'loan-details', launch: ['-tab', 'accounts', '-open', 'loanDetails'] },
  { name: 'loan-payment', launch: ['-open', 'loanRegister'], steps: [{ tap: 'Record payment', after: 1.5 }] },
  { name: 'loan-planner', launch: ['-open', 'loans'], ipad: true },
  { name: 'loan-register-header', launch: ['-open', 'loanRegister'], ipad: true },
  { name: 'payee-rule-editor', launch: ['-open', 'payees'], steps: [{ tap: 'Import rules', contains: true }, { tap: 'Contains “artisan bakery”', contains: true, after: 1.5 }] },
  { name: 'payees-rules', launch: ['-open', 'payees'], steps: [{ tap: 'Import rules', contains: true }] },
  { name: 'payees', launch: ['-open', 'payees'], ipad: true },
  { name: 'quick-assign-modes', launch: ['-open', 'unassigned'], steps: [{ swipe: 'up', after: 1 }] },
  { name: 'quick-assign-preview', launch: ['-open', 'unassigned'], steps: [{ scrollTo: 'Underfunded', contains: true }, { tap: 'Underfunded', contains: true, after: 1.5 }] },
  { name: 'quick-assign-unassigned', launch: ['-open', 'unassigned'], ipad: true },
  { name: 'reconcile', conditions: ['light', 'hidden'], launch: ['-tab', 'accounts', '-open', 'reconcile'] },
  { name: 'register-filters', conditions: ['light', 'hidden'], launch: ['-tab', 'transactions', '-open', 'filters'], ipad: true },
  { name: 'register-toolbar', launch: ['-tab', 'transactions'], ipad: true },
  { name: 'reimburse-sheet', launch: ['-tab', 'transactions', '-open', 'reimbursePartial'], steps: [{ tap: 'Full', optional: true }], ipad: true },
  { name: 'report-balance-sheet', launch: ['-tab', 'reports', '-open', 'report:balance'], conditions: ['light', 'dark', 'ar'], ipad: true },
  { name: 'report-forecast', launch: ['-tab', 'reports', '-open', 'report:forecast'], ipad: true },
  { name: 'report-spending', launch: ['-tab', 'reports', '-open', 'report:categories'], conditions: ['light', 'dark', 'ar'], ipad: true },
  { name: 'report-spending-drill', launch: ['-tab', 'reports', '-open', 'report:categories'], steps: [{ wait: 4 }, { scrollTo: 'Spending by group', contains: true, optional: true, max: 4 }, { waitFor: 'Category', timeout: 10, optional: true }, { tap: 'Category', index: 1, optional: true, after: 1 }, { scrollTo: 'Groceries', direction: 'down', optional: true, max: 4 }, { scrollTo: 'Groceries' }, { tap: 'Groceries', after: 1.5 }] },
  { name: 'report-spending-group', isolate: true, launch: ['-tab', 'reports', '-open', 'report:categories'], steps: [{ scrollTo: 'Everyday Spending' }, { tap: 'Everyday Spending', after: 1.5 }] },
  { name: 'schedule-editor', launch: ['-open', 'schedules'], steps: [{ tap: 'Movie Streaming', contains: true, after: 1.5 }] },
  { name: 'schedules-list', conditions: ['light', 'hidden'], launch: ['-open', 'schedules'], ipad: true },
  { name: 'settings', launch: ['-open', 'settings'], ipad: true },
  { name: 'sync', launch: ['-open', 'sync'] },
  { name: 'transaction-editor', launch: ['-open', 'transaction'], conditions: ['light', 'dark', 'ar'], ipad: true },
  { name: 'transaction-editor-existing', launch: ['-open', 'edit'] },
  { name: 'transaction-split-lines', launch: ['-open', 'edit'], steps: [{ tap: 'Split between categories', after: 1.2 }] },
  { name: 'widget-settings', launch: ['-open', 'widgets'] },
].map((s) => ({ ...s, seed: 'reference', conditions: s.conditions ?? ['light'], ref: true }));

// The release's surfaces (release seed). `stable: false` marks the surfaces other work is still
// changing (captures.md says whose).
const release = [
  // Budget and categories
  { name: 'budget-overview', ipad: true },
  // On iPad the category opens in the right-hand inspector, which scrollTo's whole-app swipe doesn't move: swipe on the inspector first.
  { name: 'subcategory-manager', steps: [...groceries, sheetUp, { swipe: 'up', on: 'Edit target', optional: true, after: 1 }, { swipe: 'up', on: 'Add a note', contains: true, optional: true, after: 1 }, { scrollTo: 'Subcategories' }, { tap: 'Subcategories', after: 1.5 }], ipad: true },
  { name: 'subcategory-archived', steps: [...groceries, sheetUp, { scrollTo: 'Subcategories' }, { tap: 'Subcategories', after: 1.5 }, { tap: 'archived', contains: true, after: 1 }], conditions: ['light', 'ar'] },
  { name: 'activity-by-child', steps: [...groceries, sheetUp, { scrollTo: 'Spending by subcategory' }], ipad: true },
  // Subcategories as rows under their category on Budget (docs/plans/2026-12-17-implementation/subcategory-budget-rows.md,
  // Request 35). A row reads "Produce, spent $… in December 2026, subcategory of Groceries"; its name stays the
  // seed's in Arabic, as the words after it are December text.
  { name: 'budget-subcategory-rows', conditions: ['light', 'dark', 'ar', 'large'], ipad: true,
    steps: [unfold, { scrollTo: 'Pantry staples, spent', scrollToAr: 'Pantry staples, spent', contains: true, center: true }] },
  { name: 'budget-subcategory-closed', conditions: ['light'], isolate: true, ipad: true,
    steps: [unfold, { scrollTo: 'Hide subcategories of Groceries', contains: true, center: true }, { tap: 'Hide subcategories of Groceries', contains: true, after: 1.5 }] },
  // `subrows`: the release plus a Groceries line with no subcategory and one on the archived Warehouse club this month.
  { name: 'budget-subcategory-no-subcategory', seed: 'subrows', conditions: ['light'], ipad: true, launch: ['-automaticSchedules', '<false/>'],
    steps: [unfold, { scrollTo: 'No subcategory, spent', contains: true, center: true }] },
  { name: 'budget-subcategory-archived', seed: 'subrows', conditions: ['light'], ipad: true, launch: ['-automaticSchedules', '<false/>'],
    steps: [unfold, { scrollTo: 'Warehouse club, Archived', contains: true, center: true }] },
  { name: 'budget-subcategory-menu', conditions: ['light'], ipad: true,
    steps: [unfold, { scrollTo: 'Produce, spent', contains: true, center: true }, { press: 'Produce, spent', contains: true, duration: 1.2, after: 1.5 }] },
  { name: 'budget-category-menu-add-subcategory', conditions: ['light'], ipad: true,
    steps: [unfold, { scrollTo: 'Groceries', kind: 'text', center: true }, { press: 'Groceries', kind: 'text', duration: 1.2, after: 1.5 }] },
  { name: 'budget-add-subcategory', conditions: ['light'], ipad: true,
    steps: [unfold, { scrollTo: 'Add a subcategory to Groceries', contains: true, center: true }, { tap: 'Add a subcategory to Groceries', contains: true, after: 1.5 },
      // The name field isn't focused when the sheet opens: tap it by its identifier, or typing waits for a keyboard.
      { tap: 'budget-subcategory-new', after: 0.8 }, { type: 'Bulk staples', after: 1 }] },
  { name: 'budget-subcategory-register', conditions: ['light'], ipad: true,
    steps: [unfold, { scrollTo: 'Produce, spent', contains: true, center: true }, { tap: 'Produce, spent', contains: true, after: 2.5 }] },
  // Dark with amounts hidden (the `masked` condition): the rows' figures read "Spent •••".
  { name: 'budget-subcategory-masked', conditions: ['masked'], ipad: true,
    steps: [unfold, { scrollTo: 'Pantry staples, spent', contains: true, center: true }] },
  // iPad: Groceries tapped, so the inspector is docked beside the budget and its rows.
  { name: 'budget-subcategory-rows-inspector', conditions: ['light'], ipadOnly: true, steps: [...groceries] },
  { name: 'register-child-filter', steps: [...groceries, sheetUp, { scrollTo: 'Spending by subcategory' }, { scrollTo: 'Produce', contains: true, optional: true }, { tap: 'Produce', contains: true, after: 1.5 }] },
  { name: 'loan-category-section', launch: ['-open', 'category'], stable: false, ipad: true },
  { name: 'linked-target', launch: ['-open', 'category'], steps: [{ swipe: 'up', after: 1.2 }], stable: false },
  { name: 'shared-loan-category', steps: [{ tap: 'Student & Personal Loans', kind: 'text', after: 1.5 }, { swipe: 'up', after: 1.2 }], stable: false },
  { name: 'target-forecast-treatment', steps: [...budgetRow('Guilt-Free Fun'), sheetUp, { scrollTo: 'Target, Set aside', contains: true, optional: true }, { tap: 'Target, Set aside', contains: true, after: 1.5 }, { tap: 'Edit target', optional: true, after: 1.5 }, { scrollTo: 'Forecast treatment', contains: true, optional: true }], ipad: true,
    // On the iPhone the Target row sits at the half-height sheet's bottom edge, where a tap at its middle
    // closes the sheet: tap its top part, inside the sheet.
    phoneSteps: [...budgetRow('Guilt-Free Fun'), { scrollTo: 'Target, Set aside', contains: true, optional: true }, { tap: 'Target, Set aside', contains: true, dx: 0.5, dy: 0.2, after: 1.5 }, { tap: 'Edit target', optional: true, after: 1.5 }, { scrollTo: 'Forecast treatment', contains: true, optional: true }] },
  { name: 'quick-assign-limit', launch: ['-open', 'assign'] },
  { name: 'quick-assign-limit-unassigned', launch: ['-open', 'unassigned'], steps: [{ scrollTo: 'Underfunded', contains: true }, { tap: 'Underfunded', contains: true, after: 2 }, { scrollTo: 'Only use available money', optional: true }] },
  { name: 'category-delete-replacement', steps: [...budgetRow('Snacks'), { tap: 'Category actions', contains: true }, { tap: 'Delete category', contains: true, after: 1.5 }], ipad: true },
  { name: 'category-delete-keep', steps: [...budgetRow('Snacks'), { tap: 'Category actions', contains: true }, { tap: 'Delete category', contains: true, after: 1.5 }, { tap: 'Move its history into', contains: true, after: 1.5 }, { tap: 'Groceries', after: 1.5 }, { scrollTo: 'subcategory', contains: true, optional: true }], conditions: ['light', 'ar', 'hidden'] },
  { name: 'budget-actions-menu', steps: [{ tap: 'More actions', after: 1.2 }] },

  // Transactions
  // On iPad the potluck row sits under the add button at large text: brought up to the middle.
  { name: 'register-paths', launch: ['-tab', 'transactions'], ipadSteps: [
    // At large text Potluck share is below the fold, and the driver's own scroll swipes the window's middle,
    // the detail pane: swipe the list itself on a day's header first.
    { swipe: 'up', on: ', 2026', contains: true, kind: 'text', when: ['large'], after: 1.5 },
    { scrollTo: 'Potluck share', contains: true, center: true }], ipad: true },
  { name: 'category-picker-children', launch: ['-open', 'categoryPicker'], steps: [{ scrollTo: 'Groceries' }, { tap: 'Show subcategories of Groceries', contains: true, after: 1.2 }], ipad: true },
  { name: 'editor-child', launch: ['-tab', 'transactions'], steps: [{ scrollTo: 'Morning Roasters, -$11.80', contains: true, scrollToAr: 'Morning Roasters', optional: true }, { tap: 'Morning Roasters, -$11.80', contains: true, tapAr: 'Morning Roasters', after: 1.5 }] },
  { name: 'editor-split-children', launch: ['-tab', 'transactions'], steps: [{ scrollTo: 'Potluck share', contains: true, optional: true }, { tap: 'Potluck share', contains: true, after: 1.5 }], ipad: true },
  { name: 'bulk-categorize-children', launch: ['-tab', 'transactions', '-open', 'select'], steps: [{ tap: 'Category', kind: 'button', after: 1.2 }, { scrollTo: 'Groceries' }, { tap: 'Show subcategories of Groceries', contains: true, after: 1.2, optional: true }] },
  { name: 'reimburse-by-child', launch: ['-tab', 'transactions'], steps: [{ wait: 4 }, { scrollTo: 'Greenleaf Grocers, -$96.00', contains: true, max: 16 }, { tap: 'Greenleaf Grocers, -$96.00', contains: true, after: 1.5 }, { scrollTo: 'Reimburse' }, { tap: 'Reimburse', after: 1.5 }], conditions: ['light', 'dark', 'large'], ipad: true },
  { name: 'saved-views-menu', launch: ['-tab', 'transactions'], steps: [{ tap: 'Filters and actions', after: 1 }, { tap: 'Views', after: 1 }],
    // On iPad the list's toolbar folds Filters and actions into its "•••" overflow (as in the reference),
    // where the item's label is "filter"; in Arabic the button stays in the toolbar.
    ipadSteps: [{ tapAt: [400, 118], after: 1 }, { tap: 'filter', optional: true, timeout: 2, after: 1 },
      { tap: 'Filters and actions', optional: true, timeout: 2, after: 1 }, { tap: 'Views', after: 1 }] },
  // The iPad list's "•••" overflow itself, to show what its items read.
  { name: 'list-overflow-menu', launch: ['-tab', 'transactions'], conditions: ['light'], ipadOnly: true,
    steps: [{ tapAt: [400, 118], after: 1 }] },
  { name: 'saved-views-save', launch: ['-tab', 'transactions'], steps: [{ tap: 'Filters and actions', after: 1 }, { tap: 'Views', after: 1 }, { tap: 'Save view', contains: true, after: 1.2 }, { tap: 'Continue', optional: true, after: 0.8 }], conditions: ['light', 'ar'] },
  { name: 'bank-review-suggestion', launch: ['-openFile', 'statement-release-{lang}.csv'], settle: 6, ipad: true },
  { name: 'bank-review-schedule-option', launch: ['-openFile', 'statement-release-{lang}.csv'], settle: 6, steps: [up, up, { tap: 'Add as a new transaction', contains: true, after: 1.2 }], conditions: ['light', 'ar'] },

  // Payees and rules
  { name: 'payee-default-pair', launch: ['-open', 'payees'], steps: [{ tap: 'Neighborhood Market', contains: true, after: 1.5 }], ipad: true },
  { name: 'payee-needs-updating', launch: ['-open', 'payees'], steps: [{ scrollTo: 'Warehouse Club', contains: true }, { tap: 'Warehouse Club', contains: true, after: 1.5 }] },
  { name: 'payee-rules-apply', launch: ['-open', 'payees'], steps: [{ tap: 'Import rules', contains: true, after: 1.5 }], ipad: true },
  { name: 'payee-rule-child', launch: ['-open', 'payees'], steps: [{ tap: 'Import rules', contains: true, after: 1.2 }, { tap: 'Contains “corner coffee”', tapAr: 'مقهى الصباح', contains: true, after: 1.5 }] },

  // Reports
  // At large text the segment is the only "Category" (index 1 is missing), so the button is tapped as well;
  // tapping the selected segment again changes nothing.
  { name: 'report-subcategory-rows', launch: ['-tab', 'reports', '-open', 'report:categories'], steps: [{ wait: 4 }, { scrollTo: 'Spending by group', contains: true, optional: true, max: 4 }, { waitFor: 'Category', timeout: 10, optional: true }, { tap: 'Category', index: 1, optional: true, after: 1 }, { tap: 'Category', kind: 'button', optional: true, timeout: 2, after: 1 }, { scrollTo: 'Groceries', direction: 'down', optional: true, max: 4 }, { scrollTo: 'Groceries' }, { tap: 'Groceries', after: 1.5 }, { scrollTo: 'Subcategories', optional: true },
    // At large text the rows sit below the header: bring the last one up.
    { scrollTo: 'Household supplies', contains: true, optional: true, when: ['large'] },], ipad: true },
  // The ring's legend at large text (as Android's A6-F10): Spending by group, scrolled to the legend.
  { name: 'report-spending-legend', launch: ['-tab', 'reports', '-open', 'report:categories'], steps: [{ wait: 4 }, { scrollTo: 'Spending by group', contains: true, optional: true, max: 4 }, { waitFor: 'Category', timeout: 10, optional: true }, { scrollTo: 'Select a group to see its', contains: true, after: 1 }], conditions: ['large'] },
  { name: 'pinned-month-categories', launch: ['-tab', 'reports', '-open', 'report:trends'], steps: [{ scrollTo: '2026-10', optional: true, max: 4 }, { tap: '2026-10', after: 1.5 }, { scrollTo: 'Spending by category', contains: true, optional: true }], conditions: ['light', 'dark', 'ar', 'large'] },
  { name: 'forecast-planned-loan-row', launch: ['-tab', 'reports', '-open', 'report:forecast'], steps: [{ scrollTo: 'Coming up', contains: true, optional: true, max: 10 }, { swipe: 'up', optional: true, after: 1 }], stable: false, ipad: true },
  { name: 'forecast-due-now', launch: ['-tab', 'reports', '-open', 'report:forecast'], steps: [{ scrollTo: 'Due now' }, up], stable: false },
  { name: 'balance-sheet-loans', launch: ['-tab', 'reports', '-open', 'report:balance'], stable: false, ipad: true },
  { name: 'balance-sheet-loan-row', launch: ['-tab', 'reports', '-open', 'report:balance'], steps: [{ scrollTo: 'Loans, From', contains: true }, { tap: 'Loans, From', contains: true, after: 1.2 }, { scrollTo: 'Auto Loan', contains: true }, { press: 'Auto Loan', contains: true, after: 1.2 }], stable: false },

  // Loans (06 wave 2 is changing them)
  { name: 'loan-header', launch: ['-open', 'loanRegister'], stable: false, ipad: true },
  { name: 'loan-details-planner', conditions: ['light', 'hidden'], launch: ['-tab', 'accounts', '-open', 'loanDetails'], stable: false, ipad: true },
  { name: 'loan-issues', launch: ['-tab', 'accounts', '-open', 'loanDetails'], steps: [{ scrollTo: 'Payoff plan' }], stable: false },
  { name: 'loan-plan-section', launch: ['-tab', 'accounts', '-open', 'loanDetails'], steps: [{ scrollTo: 'Edit plan' }, up], stable: false },
  { name: 'loan-plan-form', conditions: ['light', 'hidden'], launch: ['-tab', 'accounts', '-open', 'loanDetails'], steps: [{ scrollTo: 'Edit plan' }, { tap: 'Edit plan', after: 1.5 }], stable: false, ipad: true },
  { name: 'loan-list-planner', launch: ['-open', 'loans'], stable: false, ipad: true },
  { name: 'loan-compare', conditions: ['light', 'hidden'], launch: ['-open', 'loans'], steps: [{ tap: 'Compare debts', after: 1.5 }], stable: false, ipad: true },
  // Compare debts with a monthly amount: the field's prompt is the minimums' total ("655.00"; "0.00" when hidden).
  { name: 'loan-compare-amount', conditions: ['light', 'hidden'], launch: ['-open', 'loans'], steps: [{ tap: 'Compare debts', after: 1.5 }, { tap: '.00', kind: 'field', contains: true, after: 1 }, { type: '750' }, { tap: 'Hide keyboard', optional: true, timeout: 2, after: 1.5 }],
    // On iPad the field holds only its placeholder (the minimums, or 0.00 with amounts hidden), so
    // there's no figure to find: tap it where the iPad sheet draws it.
    ipadSteps: [{ tap: 'Compare debts', after: 1.5 }, { tapAt: [917, 176], after: 1 }, { type: '750' }, { tap: 'Hide keyboard', optional: true, timeout: 2, after: 1.5 }], stable: false, ipad: true },
  { name: 'loan-payment-planned', launch: ['-open', 'loanRegister'], steps: [{ tap: 'Record payment', after: 1.5 }], stable: false },
  { name: 'loan-payment-lines', launch: ['-open', 'loanRegister'], steps: [{ tap: 'Record payment', after: 1.5 }, up], stable: false },
  { name: 'loan-reshape', launch: ['-open', 'loanRegister'], steps: [{ scrollTo: 'Everyday Checking', contains: true }, { press: 'Everyday Checking', contains: true, after: 1.2 }, { tap: 'Review payment lines', contains: true, after: 1.5 }], stable: false },

  // Accounts and reviews
  { name: 'accounts-list-rules', launch: ['-tab', 'accounts'], ipad: true },
  { name: 'account-menu', launch: ['-tab', 'accounts'], steps: [{ scrollTo: 'Rewards Card', contains: true, optional: true }, { press: 'Rewards Card', contains: true, after: 1.2 }] },
  // A cash account's menu beside the card's (the review asked for both on iPad).
  { name: 'account-menu-cash', launch: ['-tab', 'accounts'], steps: [{ press: 'Everyday Checking', contains: true, after: 1.2 }], ipadOnly: true },
  { name: 'account-balance-mode', launch: ['-tab', 'accounts', '-open', 'addAccount'], steps: [{ tap: 'Account type', contains: true, after: 1 }, { tap: 'Credit card', after: 1.2 }], ipad: true },
  { name: 'account-protection-switch', launch: ['-tab', 'accounts', '-open', 'editAccount'], steps: [{ scrollTo: 'Ask before reconciled entries change' }] },
  { name: 'account-impact-confirm', launch: ['-tab', 'accounts'], steps: [{ press: 'Everyday Checking', contains: true, after: 1.2 }, { tap: 'Close account', contains: true, after: 1.2 }], ipad: true },
  { name: 'card-payment-sources', launch: ['-tab', 'accounts', '-open', 'pay'] },
  { name: 'edit-review-upgrade', seed: 'reference', isolate: true, launch: ['-tab', 'accounts', '-open', 'editAccount'], steps: [{ scrollTo: 'Ask before reconciled entries change' }, { tap: 'Ask before reconciled entries change', kind: 'switch', dx: 0.92, after: 0.8 }, { tap: 'Save', after: 2 }], stable: false, ipad: true },
  { name: 'review-declined', seed: 'reference', isolate: true, launch: ['-tab', 'accounts', '-open', 'editAccount'], steps: [{ scrollTo: 'Ask before reconciled entries change' }, { tap: 'Ask before reconciled entries change', kind: 'switch', dx: 0.92, after: 0.8 }, { tap: 'Save', after: 2 }, { tap: 'Later', after: 1.5 }], stable: false },
  { name: 'edit-review-reconciled', conditions: ['light', 'hidden'], isolate: true, launch: ['-open', 'register'], steps: [{ scrollTo: 'Shield Auto Insurance, -$135.00, Reconciled', contains: true, max: 14 }, { tap: 'Shield Auto Insurance, -$135.00, Reconciled', contains: true, after: 1.5 }, { scrollTo: 'Delete transaction' }, { tap: 'Delete transaction', after: 1.2 }, { tap: 'Delete', after: 2.5 }], stable: false },

  // Settings, Learn, widgets, privacy
  // iPad: on to the row below, so the Hide amounts switch isn't left under the fold.
  { name: 'settings-privacy', launch: ['-open', 'settings'], steps: [{ scrollTo: 'Hide amounts', contains: true, max: 16 }], ipadSteps: [{ scrollTo: 'Hide amounts', contains: true, max: 16 }, { scrollTo: 'Count this copy as in use', scrollToAr: 'إحصاء استخدام هذه النسخة', contains: true, max: 3 }], ipad: true },
  { name: 'learn-checkin-reminder', launch: ['-open', 'learn'], steps: [{ scrollTo: 'Weekly check-in reminder', contains: true }], stable: false },
  { name: 'widget-settings-due-within', launch: ['-open', 'widgets'], steps: [{ scrollTo: 'Due within', contains: true }] },
  { name: 'real-amounts-prompt', launch: ['-open', 'settings', '-hideAmounts', 'YES'], steps: [{ scrollTo: 'Export', contains: true }, { tap: 'Export', contains: true, after: 1.5 }], conditions: ['light'] },
];

// Re-captures keep the reference's file names; the release's own surfaces use the change list's ids.
export const scenes = [...reference, ...release];
export { tabs };
