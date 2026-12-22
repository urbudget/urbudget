/**
 * The Android scenes for visual-android.mjs: the reference captures again (`seed: 'reference'`,
 * docs/plans/2026-12-17-implementation/ui-references.md) and the release's own surfaces on the
 * release seed. A scene: `name`, `route` ({link: 'urbudget://open/<link>'} or {page: '<More page>'}),
 * `steps` (tap, press, scrollTo, swipe, type, key, wait; `optional`, `after`), `conditions`
 * (default: light, dark, ar, large, hidden for a stable surface; light for `stable: false`),
 * `isolate` (fresh seed: the scene changes the budget).
 */
const link = (l) => ({ link: l });
const page = (p) => ({ page: p });
const coffee = link('category?id=cat-coffee');
const roasters = link('transaction?id=tx-cof2-2026-12');
const menu = { tap: 'Category actions' };

const reference = [
  { name: 'account-create', route: link('accounts'), steps: [{ tap: 'Add account', after: 1.5 }] },
  { name: 'accounts-list', route: link('accounts'), conditions: ['light', 'dark', 'ar'] },
  { name: 'budget-overflow-menu', steps: [{ tap: 'More actions', after: 1.2 }] },
  { name: 'budget-page' },
  { name: 'budget-views-menu', steps: [{ tap: 'Views', contains: true, after: 1.2 }] },
  { name: 'budget-underfunded', steps: [{ tap: 'Views', contains: true, after: 1.2 }, { tap: 'Underfunded', after: 1.5 }] },
  { name: 'card-payment', route: link('account?id=acc-card'), steps: [{ tap: 'Make a payment', after: 1.5 }] },
  { name: 'card-register', route: link('account?id=acc-card') },
  { name: 'category-assign', conditions: ['light', 'hidden'], route: link('assign?id=cat-coffee&amount=4500') },
  { name: 'category-delete', route: coffee, steps: [menu, { tap: 'Delete category', after: 1.5 }] },
  { name: 'category-details', route: coffee, steps: [menu, { tap: 'Name, group & note', after: 1.5 }] },
  { name: 'category-menu', route: coffee, steps: [menu] },
  { name: 'category-picker', route: link('new'), steps: [{ tap: 'Choose category', after: 1.5 }] },
  { name: 'category-sheet-loan', route: link('category?id=cat-car-loan') },
  { name: 'category-sheet-needs', route: coffee, conditions: ['light', 'dark', 'ar'] },
  { name: 'category-target-editor', route: coffee, steps: [{ tap: 'Edit target', after: 1.5 }] },
  { name: 'confirm-delete-transaction', route: roasters, steps: [{ scrollTo: 'Delete transaction' }, { tap: 'Delete transaction', after: 1.2 }] },
  { name: 'learn-reminder', route: page('Learn') },
  { name: 'loan-details', route: link('account?id=acc-loan'), steps: [{ tap: 'Edit account', after: 1.5 }, { scrollTo: 'Loan details', optional: true }] },
  { name: 'loan-payment', route: link('account?id=acc-loan'), steps: [{ tap: 'Record payment', after: 1.5 }] },
  { name: 'loan-planner', route: link('account?id=acc-loan'), steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 1.5 }] },
  { name: 'loan-register-header', route: link('account?id=acc-loan') },
  { name: 'payee-editor', route: page('Payees & rules'), steps: [{ tap: 'Greenleaf Grocers', after: 1.5 }] },
  { name: 'payee-rule-editor', route: page('Payees & rules'), steps: [{ scrollTo: 'Add import rule', max: 14 }, { swipe: 'up' }, { tap: 'Add import rule', after: 1.5 }, { tap: 'Bank payee contains', after: 1 }, { type: 'grocers', after: 1 }, { tap: 'Rename to', after: 1 }, { type: 'Greenleaf Grocers', after: 1 }] },
  { name: 'payees-rules-section', route: page('Payees & rules'), steps: [{ scrollTo: 'Import rules' }, { swipe: 'up' }] },
  { name: 'payees', route: page('Payees & rules') },
  { name: 'quick-assign-unassigned', steps: [{ tap: 'Unassigned', after: 1.5 }] },
  { name: 'quick-assign-modes', steps: [{ tap: 'Unassigned', after: 1.5 }, { scrollTo: 'Quick assign' }, { swipe: 'up' }] },
  { name: 'quick-assign-preview', conditions: ['light', 'hidden'], steps: [{ tap: 'Unassigned', after: 1.5 }, { scrollTo: 'Underfunded' }, { tap: 'Underfunded', after: 1.5 }] },
  // A6-F76: the same review after its own eye is tapped, amounts hidden (the last "Show amounts" on screen is the review's).
  { name: 'quick-assign-preview-revealed', conditions: ['hidden'], steps: [{ tap: 'Unassigned', after: 1.5 }, { scrollTo: 'Underfunded' }, { tap: 'Underfunded', after: 1.5 }, { tap: 'Show amounts', index: -1, after: 1.5 }] },
  { name: 'reconcile', conditions: ['light', 'hidden'], route: link('account?id=acc-card'), steps: [{ tap: 'Reconcile', after: 1.5 }] },
  { name: 'register-dates', route: link('account?id=acc-checking'), steps: [{ tap: 'Search', after: 1.2 }, { hideKeyboard: true, after: 0.8 }, { tap: 'Dates', contains: true, after: 1.2 }] },
  { name: 'register-filters', conditions: ['light', 'hidden'], route: link('account?id=acc-checking'), steps: [{ tap: 'Search', after: 1.2 }, { hideKeyboard: true, after: 0.8 }, { tap: 'Filters', contains: true, after: 1.2 }] },
  { name: 'register-search-pills', route: link('account?id=acc-checking'), steps: [{ tap: 'Search', after: 1.2 }, { hideKeyboard: true, after: 0.8 }] },
  // The category link opens that category's sheet on Budget now; the Uncategorized register has its own link.
  { name: 'register-toolbar', route: link('uncategorized') },
  { name: 'reimburse-sheet', route: roasters, steps: [{ scrollTo: 'Reimburse' }, { tap: 'Reimburse', after: 1.5 }] },
  { name: 'report-balance-sheet', route: link('reports'), steps: [{ scrollTo: 'Balance sheet' }, { tap: 'Balance sheet', after: 2 }] },
  { name: 'report-forecast', route: link('reports'), steps: [{ scrollTo: 'Forecast' }, { tap: 'Forecast', after: 2 }] },
  { name: 'report-spending', route: link('reports'), steps: [{ tap: 'Spending', after: 2 }], conditions: ['light', 'dark', 'ar'] },
  { name: 'report-spending-drill', route: link('reports'), steps: [{ tap: 'Spending', after: 2 }, { scrollTo: 'Everyday Spending' }, { tap: 'Everyday Spending', after: 1.5 }, { tap: 'See categories', optional: true, after: 1.5 }, { scrollTo: 'Groceries' }, { tap: 'Groceries', index: -1, after: 1.5 }, { tap: 'See transactions', optional: true, after: 2 }] },
  { name: 'report-spending-group-selected', route: link('reports'), steps: [{ tap: 'Spending', after: 2 }, { scrollTo: 'Everyday Spending' }, { tap: 'Everyday Spending', after: 1.5 }] },
  { name: 'reports-index', route: link('reports') },
  { name: 'schedule-editor', route: link('scheduled'), steps: [{ tap: 'Metro Fiber', after: 1.5 }] },
  { name: 'schedules-list', conditions: ['light', 'hidden'], route: link('scheduled') },
  { name: 'settings', route: page('Settings & data') },
  { name: 'sms-review', route: link('banktexts') },
  { name: 'sms-review-rows', route: link('banktexts'), steps: [{ tap: 'Review', after: 2 }] },
  { name: 'sms-review-editor', route: link('banktexts'), steps: [{ tap: 'Review', after: 2 }, { tap: 'Corner Coffee', after: 1.5 }] },
  { name: 'sync', route: page('Account & sync') },
  { name: 'transaction-editor', route: link('new'), conditions: ['light', 'dark', 'ar'] },
  { name: 'transaction-editor-existing', route: roasters },
  { name: 'transaction-split-lines', conditions: ['light', 'hidden'], route: roasters, steps: [{ scrollTo: 'Split between categories' }, { tap: 'Split between categories', after: 1.5 }] },
  { name: 'widget-settings', route: link('widgets') },
].map((s) => ({ ...s, seed: 'reference', conditions: s.conditions ?? ['light'] }));

const groceries = link('category?id=cat-groceries');
const potluck = link('transaction?id=tx-rel-potluck');
const loan = link('account?id=acc-loan');
const WIDE = ['light', 'dark', 'ar', 'large', 'large2', 'hidden', 'wide'];

const release = [
  // Budget and categories
  { name: 'budget-overview', conditions: WIDE },
  // In Arabic, strings the translation pass hasn't reached show in English, wrapped in isolates: `*Ar` keeps them
  // in English, `contains` looks past the isolates. Bank payee patterns are the Arabic seed's names.
  { name: 'subcategory-manager', route: groceries, steps: [{ scrollTo: 'Subcategories', scrollToAr: 'Subcategories', contains: true }, { tap: 'Subcategories', tapAr: 'Subcategories', contains: true, after: 1.5 }] },
  { name: 'subcategory-archived', route: groceries, steps: [{ scrollTo: 'Subcategories', scrollToAr: 'Subcategories', contains: true }, { tap: 'Subcategories', tapAr: 'Subcategories', contains: true, after: 1.5 }, { scrollTo: 'archived', contains: true }, { tap: 'archived', contains: true, after: 1.2 }], conditions: ['light', 'ar'] },
  { name: 'activity-by-child', route: groceries, conditions: WIDE },
  // Subcategories as rows under their category on Budget (docs/plans/2026-12-17-implementation/subcategory-budget-rows.md,
  // Request 35). A row reads "Produce, spent $… in December 2026, subcategory of Groceries"; in Arabic the words after
  // the name are December text, still English.
  // In Arabic a long swipe carried Pantry staples to the top: aim at Groceries' own row there (المقاضي), above the rows.
  { name: 'budget-subcategory-rows', conditions: ['light', 'dark', 'ar', 'large', 'large2'], steps: [{ scrollTo: 'Pantry staples, spent', scrollToAr: 'المقاضي', contains: true, above: 0.55 }] },
  { name: 'budget-subcategory-closed', conditions: ['light'], isolate: true,
    steps: [{ scrollTo: 'Hide subcategories of Groceries', above: 0.45 }, { tap: 'Hide subcategories of Groceries', after: 1.5 }] },
  // `subrows`: the release plus a Groceries line with no subcategory and one on the archived Warehouse club this month.
  { name: 'budget-subcategory-no-subcategory', seed: 'subrows', conditions: ['light'], steps: [{ scrollTo: 'No subcategory, spent', contains: true, above: 0.6 }] },
  { name: 'budget-subcategory-archived', seed: 'subrows', conditions: ['light'], steps: [{ scrollTo: 'Warehouse club, Archived', contains: true, above: 0.6 }] },
  { name: 'budget-subcategory-menu', conditions: ['light'], steps: [{ scrollTo: 'Produce, spent', contains: true, above: 0.5 }, { press: 'Produce, spent', contains: true, after: 1.5 }] },
  { name: 'budget-category-menu-add-subcategory', conditions: ['light'], steps: [{ scrollTo: 'Groceries', above: 0.45 }, { press: 'Groceries', after: 1.5 }] },
  { name: 'budget-add-subcategory', conditions: ['light'], steps: [{ scrollTo: 'Add a subcategory to Groceries', above: 0.6 }, { tap: 'Add a subcategory to Groceries', after: 1.5 },
    { tap: 'Subcategory name', optional: true, after: 0.8 }, { type: 'Bulk staples', after: 1 }] },
  { name: 'budget-subcategory-register', conditions: ['light'], steps: [{ scrollTo: 'Produce, spent', contains: true, above: 0.6 }, { tap: 'Produce, spent', contains: true, after: 2.5 }] },
  // Dark with amounts hidden (the `masked` condition): the rows' figures read "Spent •••".
  { name: 'budget-subcategory-masked', conditions: ['masked'], steps: [{ scrollTo: 'Pantry staples, spent', contains: true, above: 0.55 }] },
  { name: 'register-child-filter', route: groceries, steps: [{ tap: 'Produce', after: 2 }] },
  { name: 'loan-category-section', route: link('category?id=cat-car-loan'), stable: false },
  { name: 'linked-target', route: link('category?id=cat-car-loan'), steps: [{ swipe: 'up' }], stable: false },
  { name: 'shared-loan-category', route: link('category?id=cat-other-loans'), steps: [{ swipe: 'up' }], stable: false },
  { name: 'target-forecast-treatment', route: link('category?id=cat-fun'), steps: [{ tap: 'Edit target', after: 1.5 }, { swipe: 'up', after: 1 }, { swipe: 'up', after: 1 }] },
  { name: 'quick-assign-limit', route: link('assign?id=cat-coffee&amount=4500') },
  { name: 'category-delete-replacement', route: link('category?id=cat-snacks'), steps: [menu, { tap: 'Delete category', after: 2 }] },
  { name: 'budget-actions-menu', steps: [{ tap: 'More actions', after: 1.2 }] },

  // Transactions
  { name: 'register-paths', route: link('account?id=acc-card'), conditions: WIDE },
  { name: 'category-picker-children', route: link('new'), steps: [{ tap: 'Choose category', after: 1.5 }, { scrollTo: 'Groceries' }, { tap: 'Show subcategories of Groceries', contains: true, after: 1.5 }] },
  { name: 'editor-child', route: roasters },
  { name: 'editor-split-children', route: potluck, conditions: WIDE },
  { name: 'reimburse-by-child', route: potluck, steps: [{ scrollTo: 'Reimburse' }, { tap: 'Reimburse', after: 2 }] },
  { name: 'saved-views', route: link('account?id=acc-checking'), steps: [{ tap: 'Search', after: 1.2 }, { hideKeyboard: true, after: 0.8 }, { tap: 'Views', tapAr: 'Views', contains: true, after: 1.5 }] },
  { name: 'sms-row-subcategory-chips', route: link('banktexts'), steps: [{ tap: 'Review', after: 2 }] },
  { name: 'sms-editor-subcategory-picker', route: link('banktexts'), steps: [{ tap: 'Review', after: 2 }, { scrollTo: 'Corner Coffee' }, { tap: 'Corner Coffee', after: 1.5 }, { scrollTo: 'Subcategory', contains: true, optional: true }] },

  // Payees and rules
  { name: 'payee-default-pair', route: page('Payees & rules'), steps: [{ tap: 'Neighborhood Market', after: 1.5 }] },
  { name: 'payee-needs-updating', route: page('Payees & rules'), steps: [{ scrollTo: 'Warehouse Club' }, { tap: 'Warehouse Club', after: 1.5 }] },
  { name: 'payee-rules-apply', route: page('Payees & rules'), steps: [{ scrollTo: 'Import rules' }, { swipe: 'up' }] },
  { name: 'payee-rule-child', route: page('Payees & rules'), steps: [{ scrollTo: 'corner coffee', scrollToAr: 'مقهى الصباح\u2069»', contains: true, max: 16 }, { tap: 'corner coffee', tapAr: 'مقهى الصباح\u2069»', contains: true, after: 1.5 }] },

  // Reports
  // Groceries selected in the ring, its legend in view: the ring's centre and the legend's amounts at large text.
  { name: 'report-spending-legend', conditions: ['large', 'large2'], route: link('reports'), steps: [{ tap: 'Spending', after: 2 }, { scrollTo: 'Everyday Spending' }, { tap: 'Everyday Spending', after: 1.5 }, { tap: 'See categories', optional: true, after: 1.5 }, { scrollTo: 'Groceries' }, { scrollTo: 'Dining Out', optional: true, max: 4 }, { tap: 'Groceries', index: -1, after: 2 }] },
  // A category row selects it in the ring; See transactions opens its drill. The first Groceries is the Biggest
  // category tile: at font scale 2.0 the ring's rows are further down, so it scrolls on to Dining Out, the row below.
  { name: 'report-subcategory-rows', route: link('reports'), steps: [{ tap: 'Spending', after: 2 }, { scrollTo: 'Everyday Spending' }, { tap: 'Everyday Spending', after: 1.5 }, { tap: 'See categories', optional: true, after: 1.5 }, { scrollTo: 'Groceries' }, { scrollTo: 'Dining Out', optional: true, max: 4 }, { tap: 'Groceries', index: -1, after: 2 }, { tap: 'See transactions', optional: true, after: 2 }], conditions: WIDE },
  // The month rows don't pin; the stepper under the chart does: from Whole range, Previous pins December, then November,
  // then October. The card it fills comes in at the foot of the screen, so one swipe brings it up whole.
  { name: 'pinned-month-categories', conditions: ['light', 'dark', 'ar', 'large', 'large2'], route: link('reports'), steps: [{ tap: 'Spending', after: 2 }, { tap: 'Over time', after: 1.5 }, { scrollTo: 'Previous', scrollToAr: 'السابق' }, { tap: 'Previous', tapAr: 'السابق', after: 1.2 }, { tap: 'Previous', tapAr: 'السابق', after: 1.2 }, { tap: 'Previous', tapAr: 'السابق', after: 2 }, { scrollTo: 'Spending by category', contains: true }, { swipe: 'up', after: 1.2 }] },
  { name: 'forecast-planned-loan-row', route: link('reports'), steps: [{ scrollTo: 'Forecast' }, { tap: 'Forecast', after: 2 }, { scrollTo: 'planned loan payment', contains: true, max: 14 }, { swipe: 'up' }], stable: false },
  { name: 'forecast-due-now', route: link('reports'), steps: [{ scrollTo: 'Forecast' }, { tap: 'Forecast', after: 2 }, { scrollTo: 'Due now' }, { swipe: 'up' }], stable: false },
  { name: 'balance-sheet-loans', route: link('reports'), steps: [{ scrollTo: 'Balance sheet' }, { tap: 'Balance sheet', after: 2 }, { scrollTo: 'Loans' }, { tap: 'Loans', after: 1.5 }, { scrollTo: 'Auto Loan' }], stable: false },
  { name: 'balance-sheet-loan-row', route: link('reports'), steps: [{ scrollTo: 'Balance sheet' }, { tap: 'Balance sheet', after: 2 }, { scrollTo: 'Loans' }, { tap: 'Loans', after: 1.5 }, { scrollTo: 'Auto Loan' }, { tap: 'Auto Loan', after: 1.5 }], stable: false },

  // Loans (06 wave 2 is changing them)
  { name: 'loan-header', route: loan, stable: false, conditions: ['light', 'wide'] },
  { name: 'loan-issues', route: loan, steps: [{ scrollTo: 'Needs a look' }, { swipe: 'up' }], stable: false },
  { name: 'loan-planner-planned', conditions: ['light', 'hidden'], route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }], stable: false },
  { name: 'loan-planner-plan', route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }, { swipe: 'up' }], stable: false },
  { name: 'loan-plan-form', conditions: ['light', 'hidden'], route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }, { scrollTo: 'Edit plan' }, { tap: 'Edit plan', after: 2 }], stable: false },
  // A6-F47: Remove plan now asks first.
  { name: 'loan-plan-form-remove', conditions: ['light', 'ar'], route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }, { scrollTo: 'Edit plan' }, { tap: 'Edit plan', after: 2 }, { scrollTo: 'Remove plan' }, { tap: 'Remove plan', after: 1.5 }], stable: false },
  { name: 'loan-compare', conditions: ['light', 'hidden'], route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }, { scrollTo: 'Compare debts' }, { tap: 'Compare debts', after: 2 }], stable: false },
  { name: 'loan-payment-planned', route: loan, steps: [{ tap: 'Record payment', after: 2 }], stable: false },
  { name: 'loan-details-planned', conditions: ['light', 'hidden'], route: loan, steps: [{ scrollTo: 'Loan details' }, { tap: 'Loan details', after: 2 }, { hideKeyboard: true, after: 1 }], stable: false },
  // Compare debts with a monthly amount; the planner's what-if with Use as my plan.
  { name: 'loan-compare-amount', conditions: ['light', 'hidden'], route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }, { scrollTo: 'Compare debts' }, { tap: 'Compare debts', after: 2 }, { tap: 'Monthly amount for debts', contains: true, after: 1 }, { type: '750' }, { hideKeyboard: true, after: 2 }], stable: false },
  { name: 'loan-planner-whatif', conditions: ['light', 'hidden'], route: loan, steps: [{ scrollTo: 'Payoff planner' }, { tap: 'Payoff planner', after: 2 }, { scrollTo: 'Extra each month', contains: true }, { tap: 'Extra each month', contains: true, after: 1 }, { type: '80' }, { hideKeyboard: true, after: 2 }, { scrollTo: 'Use as my plan', optional: true }], stable: false },
  // Review payment lines: the latest payment (November's, newest first) held, then More in the selection dock.
  { name: 'loan-reshape', route: loan, steps: [{ scrollTo: 'From: Everyday Checking' }, { press: 'From: Everyday Checking', after: 1.5 }, { tap: 'More', after: 1.5 }, { tap: 'Review payment lines…', after: 2.5 }], stable: false },
  // A lender's charge that says no month (the `statement` seed): Needs a look → Split into a statement….
  { name: 'loan-statement', seed: 'statement', route: loan, steps: [{ scrollTo: 'Split into a statement', contains: true, max: 10 }, { tap: 'Split into a statement', contains: true, after: 2 }], stable: false },

  // Accounts and reviews
  { name: 'accounts-list-rules', route: link('accounts'), conditions: WIDE },
  { name: 'account-menu', route: link('accounts'), steps: [{ press: 'Rewards Card', after: 1.5 }] },
  { name: 'account-protection-switch', route: link('account?id=acc-checking'), steps: [{ tap: 'Edit account', after: 1.5 }, { scrollTo: 'Ask before reconciled entries change', scrollToAr: 'Ask before reconciled entries change', contains: true, above: 0.5 }] },
  { name: 'account-impact-confirm', route: link('accounts'), steps: [{ press: 'Everyday Checking', after: 1.5 }, { tap: 'Close account', after: 1.5 }] },
  { name: 'card-payment-sources', route: link('account?id=acc-card'), steps: [{ tap: 'Make a payment', after: 1.5 }] },
  { name: 'edit-review-upgrade', seed: 'reference', isolate: true, route: link('account?id=acc-checking'), steps: [{ tap: 'Edit account', after: 1.5 }, { scrollTo: 'Ask before reconciled entries change' }, { tap: 'Ask before reconciled entries change', after: 1 }, { tap: 'Save', after: 2.5 }], stable: false },

  // Settings, Learn, widgets
  { name: 'settings-privacy', route: page('Settings & data'), steps: [{ scrollTo: 'Hide amounts', contains: true }] },
  { name: 'learn-checkin-reminder', route: page('Learn'), steps: [{ scrollTo: 'Weekly check-in', contains: true }, { swipe: 'up' }], stable: false },
  { name: 'widget-settings-due-within', route: link('widgets'), steps: [{ scrollTo: 'Due within', contains: true, above: 0.6, max: 16 }] },
];

// Re-captures keep the reference's file names; the release's own surfaces use the change list's ids.
export const scenes = [...reference, ...release];
