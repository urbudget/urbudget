/**
 * The desktop scenes for visual-desktop.mjs: the reference captures again (`seed: 'reference'`,
 * docs/plans/2026-12-17-implementation/ui-references.md) and the release's own surfaces on the
 * release seed. Steps are snippets run in the page with the helpers in visual-desktop.mjs (nav,
 * click, clickC, clickLabel, clickLabelC, context, key, wait, until, setValue, scrollTo, dropFile);
 * a snippet without `return` returns its value. `{ js, optional: true }` may fail.
 */
const card = 'nav("Rewards Card")';
const budget = 'nav("Budget")';
const reports = (tab) => [`nav("Reports")`, `click(${JSON.stringify(tab)})`];
const settings = (tab) => ['nav("Settings & data")', `click(${JSON.stringify(tab)})`];
const select = (name) => `click(${JSON.stringify(name)})`;
const menuOf = (name) => `clickLabel("Actions for ${name}")`;
const addTx = 'press("Add transaction")';

const reference = [
  { name: 'account-create', steps: [card, 'clickLabelC("Add account")'] },
  { name: 'activity-popover', steps: [budget, 'activity("Coffee & Cafés")'] },
  { name: 'bank-import-page', steps: [card, 'clickLabel("Bring in a file your bank exported")'] },
  { name: 'bank-import-review', steps: [card, 'clickLabel("Bring in a file your bank exported")', { js: 'await dropFile("statement.csv", __CSV__)', after: 3 }] },
  { name: 'budget-page', steps: [budget] },
  { name: 'budget-underfunded-tab', steps: [budget, 'clickC("Underfunded")'] },
  { name: 'card-payment', steps: [card, 'click("Make payment")'] },
  { name: 'category-context-menu', steps: [budget, 'context("Coffee & Cafés")'] },
  { name: 'category-delete', steps: [budget, 'context("Coffee & Cafés")', 'clickC("Delete")'] },
  { name: 'category-inspector', steps: [budget, select('Coffee & Cafés')], conditions: ['light', 'dark', 'ar'] },
  { name: 'category-picker', steps: [card, addTx, { js: 'const i = [...document.querySelectorAll("input")].filter(vis).find((e) => /ategor/.test(e.placeholder || e.getAttribute("aria-label") || "")); i.focus(); i.click(); return "ok";' }] },
  { name: 'category-target-editor', steps: [budget, select('Coffee & Cafés'), 'click("Edit target")'] },
  { name: 'loan-details', steps: ['nav("Auto Loan")', { js: 'clickC("Edit loan details")', optional: true }] },
  { name: 'loan-payment', steps: ['nav("Auto Loan")', { js: 'clickC("Record payment")', optional: true }] },
  { name: 'loan-planner', steps: ['nav("Auto Loan")', { js: 'clickC("Payoff planner")', optional: true }] },
  { name: 'loan-register-header', steps: ['nav("Auto Loan")'] },
  { name: 'payee-rule-editor', steps: ['nav("Payees & rules")', 'clickC("Import rules")', { js: 'clickLabelC("Edit", 0)', optional: true }] },
  { name: 'payees-page', steps: ['nav("Payees & rules")', 'click("Greenleaf Grocers")'] },
  { name: 'payees-rules', steps: ['nav("Payees & rules")', 'clickC("Import rules")'] },
  { name: 'quick-assign-dialog', steps: [budget, 'clickLabel("Assign what targets still need and cover overspending.")'] },
  { name: 'reconcile', steps: [card, 'click("Reconcile")'] },
  { name: 'register-card', steps: [card] },
  { name: 'register-date-presets', steps: [card, 'clickLabelC("Dates:")'] },
  { name: 'register-filters', steps: [card, 'click("Filters")'] },
  { name: 'register-row-context-menu', steps: [card, 'context("Morning Roasters")'] },
  { name: 'reimburse-dialog', steps: [card, 'context("Morning Roasters")', 'click("Reimburse…")'], conditions: ['light', 'dark', 'ar'] },
  { name: 'report-balance-sheet', steps: reports('Balance sheet'), conditions: ['light', 'dark'] },
  { name: 'report-forecast', steps: reports('Forecast') },
  { name: 'report-spending', steps: reports('Spending'), conditions: ['light', 'dark', 'ar'] },
  { name: 'report-spending-group', steps: [...reports('Spending'), 'clickC("Everyday Spending")'] },
  { name: 'report-transactions-dialog', steps: [...reports('Spending'), 'clickC("Everyday Spending")', 'click("Groceries", 0, document.querySelector(".bar-list") || document.querySelector("main"))'] },
  { name: 'reports-overview', steps: reports('Overview') },
  { name: 'schedule-editor', steps: [card, 'clickLabelC("Transactions dated ahead")', 'clickC("New scheduled transaction")'] },
  { name: 'schedules-modal', steps: [card, 'clickLabelC("Transactions dated ahead")'] },
  { name: 'settings-account-sync', steps: settings('Account & sync') },
  { name: 'settings-backup', steps: settings('Backup & export') },
  { name: 'settings-budget-transactions', steps: settings('Budget & transactions') },
  { name: 'settings-general-privacy', steps: settings('General') },
  { name: 'sidebar-account-menu', steps: [card, 'actions("Rewards Card")'] },
  { name: 'transaction-full-form', steps: [card, addTx, 'clickC("More options")'] },
  { name: 'transaction-full-form-split', steps: [card, addTx, 'clickC("More options")', 'clickC("Split")'] },
  { name: 'transaction-inline-editor', steps: [card, addTx], conditions: ['light', 'dark', 'ar'] },
  { name: 'transaction-inline-split', steps: [card, addTx, 'clickC("Split")'] },
  { name: 'undo-toast', steps: [card, 'context("Corner Coffee")', { js: 'click("Delete")', after: 0.6 }], settle: 0.2 },
].map((s) => ({ ...s, seed: 'reference', conditions: s.conditions ?? ['light'] }));

const groceries = [budget, select('Groceries')];
// Groceries' row in the middle of the budget, its subcategory rows under it. Menus open by right-click,
// as the row's "⋯" sits past the table's right edge with the inspector open and scrolls it sideways.
const groceriesRow = { js: `const r = rowOf("Groceries"); r.scrollIntoView({ block: "center" });
  // The row is wider than the pane: put every scroller back at its start edge, as the budget opens.
  for (let e = r.parentElement; e; e = e.parentElement) e.scrollLeft = 0;
  return "ok";` };
// The loan header fills in once the engine's quote arrives (slow on a freshly imported budget).
// Budget first: Record payment does nothing until the budget's totals are worked out (App.tsx `record`).
const loan = { js: 'nav("Budget"); await wait(3000); nav("Auto Loan"); await until(() => { const l = find("Paid off")[0]; return l && l.nextElementSibling && l.nextElementSibling.textContent.trim(); }, 40000); return "loaded";', after: 1 };
const checking = 'nav("Everyday Checking")';
// The loan actions (Record payment, Payoff planner) are ignored while the budget's totals are
// worked out (V-record-wait): ask until the dialog opens.
const loanAction = (label) => ({ js: `for (let i = 0; i < 20; i++) { click(${JSON.stringify(label)}); await wait(1500); if (document.querySelector(".modal, [role=dialog]")) return "open"; } throw new Error("the ${label} dialog never opened");`, after: 1 });
const recordPayment = loanAction('Record payment');
const planner = loanAction('Payoff planner');
const payees = 'nav("Payees & rules")';
const categoryInput = { js: 'const names = [tr("Choose a category"), tr("Category")]; const i = [...document.querySelectorAll("input")].filter(vis).find((e) => /ategor/.test(e.placeholder || e.getAttribute("aria-label") || "") || names.includes(e.placeholder) || names.includes(e.getAttribute("aria-label"))); if (!i) throw new Error("NOTFOUND category input"); i.focus(); i.click(); return "ok";' };
const openArchived = { js: 'const d = [...document.querySelectorAll("details")].find((x) => vis(x) && x.querySelector("summary")); d.open = true; d.scrollIntoView({ block: "center" }); return "open";' };
const WIDE = ['light', 'dark', 'ar', 'large', 'hidden', 'wide'];
const release = [
  // Budget, sidebar and categories
  { name: 'budget-overview', steps: [budget], conditions: WIDE },
  { name: 'sidebar-account-sections', steps: [budget, { js: 'const n = document.querySelector("nav, aside"); n.scrollTop = 1e4; return "ok";' }] },
  { name: 'subcategory-manager', steps: [...groceries, 'scrollTo("Subcategories")'], conditions: WIDE },
  { name: 'subcategory-archived', steps: [...groceries, 'scrollTo("Subcategories")', openArchived], conditions: ['light', 'ar'] },
  { name: 'activity-by-child', steps: [budget, 'activity("Groceries")'], conditions: WIDE },
  // Subcategories as rows under their category on Budget (docs/plans/2026-12-17-implementation/subcategory-budget-rows.md).
  { name: 'budget-subcategory-rows', steps: [budget, groceriesRow], conditions: WIDE },
  // Closed on its own copy of the budget: the closed state is kept per budget on this device.
  { name: 'budget-subcategory-closed', budget: 'subclosed', fresh: true, conditions: ['light', 'ar'],
    steps: [budget, 'clickLabel(trf("Hide subcategories of {name}", { name: "Groceries" }))', 'scrollTo("Groceries")'] },
  // The "+ Add subcategory" link under Groceries' rows, turned into its field with a name typed (not added).
  { name: 'budget-subcategory-add', conditions: ['light', 'ar', 'large'], steps: [budget, groceriesRow, { js: `
    const after = "Household supplies";
    const rows = [...document.querySelectorAll("[role=row]")].filter(vis);
    const i = rows.findIndex((r) => r.innerText.includes(after));
    const add = rows.slice(i + 1).map((r) => [...r.querySelectorAll("button")].find((b) => b.textContent.trim() === tr("Add subcategory"))).find(Boolean);
    if (!add) throw new Error("NOTFOUND Add subcategory under " + after);
    add.scrollIntoView({ block: "nearest" }); add.click(); await wait(500);
    const field = document.activeElement;
    if (!field || field.tagName !== "INPUT") throw new Error("no field after Add subcategory");
    for (const ch of (document.documentElement.dir === "rtl" ? "مواد بالجملة" : "Bulk staples")) { document.execCommand("insertText", false, ch); await wait(60); }
    return field.value;` }] },
  { name: 'budget-subcategory-menu', stable: false, steps: [budget, groceriesRow, 'context("Produce")'] },
  { name: 'budget-subcategory-category-menu', stable: false, steps: [budget, groceriesRow, 'context("Groceries")'] },
  { name: 'register-child-filter', steps: [budget, 'activity("Groceries")', 'clickC("Produce")', 'click("View in register")'] },
  { name: 'loan-category-section', steps: [budget, select('Car Payment')], stable: false },
  { name: 'shared-loan-category', steps: [budget, select('Student & Personal Loans')], stable: false },
  { name: 'target-forecast-treatment', steps: [budget, select('Guilt-Free Fun'), 'click("Edit target")', 'scrollTo("Forecast treatment")'] },
  { name: 'quick-assign-limit', steps: [budget, 'clickLabel("Assign what targets still need and cover overspending.")'],
    // Below 1004 px the month's inspector is hidden; Quick assign shows for a selection, here every category.
    narrowSteps: [budget, 'clickLabel("Select all categories")', 'clickLabel("Assign what targets still need and cover overspending.")'] },
  { name: 'category-delete-replacement', steps: [budget, 'context("Snacks")', 'click("Delete…")'] },
  // The destination is a combobox: type the category, pick its option, then turn on "Keep Snacks as a subcategory".
  { name: 'category-delete-keep', steps: [budget, 'context("Snacks")', 'click("Delete…")', { js: 'const i = byLabel("Move history to")[0] || [...document.querySelectorAll("input[role=combobox]")].filter(vis).pop(); i.focus(); i.click(); await wait(500); setValue(i, tr("Groceries")); await wait(800); const o = [...document.querySelectorAll("[role=option]")].filter(vis)[0]; if (!o) throw new Error("NOTFOUND option Groceries"); hit(o); return o.innerText;', after: 1 }, { js: 'const d = [...document.querySelectorAll("[role=dialog], .modal, dialog")].filter(vis).pop(); const c = [...d.querySelectorAll("input[type=checkbox], [role=switch]")].filter(vis)[0]; if (!c) throw new Error("NOTFOUND keep switch"); c.click(); return c.closest("label")?.innerText || "kept";', after: 0.8 }], conditions: ['light', 'ar', 'hidden'] },

  // Registers and transactions
  { name: 'register-paths', steps: [card], conditions: WIDE },
  { name: 'category-picker-children', steps: [card, addTx, categoryInput, 'clickLabelC(trf("Show subcategories of {category}", { category: "Groceries" }))'] },
  { name: 'editor-child', steps: [card, 'editTx("tx-cof2-2026-12")'] },
  { name: 'editor-split-children', steps: [card, 'editTx("tx-rel-potluck")'] },
  { name: 'bulk-categorize-children', steps: [card, 'selectTx("tx-cof2-2026-12")', 'selectTx("tx-rel-import-1")', 'clickLabel("Categorize")', { js: 'clickLabelC(trf("Show subcategories of {category}", { category: "Groceries" }))', optional: true }] },
  { name: 'reimburse-by-child', steps: [card, 'contextTx("tx-rel-potluck")', 'click("Reimburse…")'] },
  { name: 'saved-views', steps: [card, 'clickLabelC("Saved views")'] },
  { name: 'bank-review-suggestion', steps: [checking, 'clickLabel("Bring in a file your bank exported")', { js: 'await dropFile("bank-statement.csv", __CSV_RELEASE__)', after: 3 }] },
  { name: 'bank-review-statement-note', steps: [loan, 'clickLabel("Bring in a file your bank exported")', { js: 'await dropFile("lender.csv", __CSV_LOAN__)', after: 3 }], stable: false },

  // Payees and rules
  { name: 'payee-default-pair', steps: [payees, 'click("Neighborhood Market")'] },
  // The payee list draws only the rows in view, and a payee with no transactions sorts last: search for it first.
  { name: 'payee-needs-updating', steps: [payees, 'const box = byLabel("Search payees")[0] || [...document.querySelectorAll("input")].find((e) => e.placeholder === tr("Search payees")); if (!box) throw new Error("NOTFOUND Search payees"); setValue(box, "Warehouse Club"); await wait(800); return "searched";', 'click("Warehouse Club")'] },
  { name: 'payee-rules-apply', steps: [payees, 'clickC("Import rules")'] },
  { name: 'payee-rule-child', steps: [payees, 'clickC("Import rules")', 'clickLabel(trf("Edit rule {number}", { number: 1 }))'] },

  // Reports
  { name: 'report-subcategory-rows', steps: [...reports('Spending'), '// The report keeps its drill across a reload, and in Category mode the group cell on the Groceries row opens Groceries itself: stop once its breakdown is open.\nif (find("Pantry staples").length && find("Household supplies").length) return "open"; clickC("Everyday Spending"); await wait(1000); if (find("Pantry staples").length) return "opened from its group cell"; click("Groceries", 0, document.querySelector(".bar-list") || document.querySelector("main")); return "drilled";'], conditions: WIDE },
  { name: 'forecast-planned-loan-row', steps: reports('Forecast'), stable: false },
  { name: 'forecast-due-now', steps: [...reports('Forecast'), { js: 'scrollTo("Due now")', optional: true }], stable: false },
  { name: 'balance-sheet-loans', steps: [...reports('Balance sheet'), { js: 'scrollTo("Auto Loan")', optional: true }], stable: false },

  // Loans (06 wave 2 merged at 86e575a4, the build these were taken on)
  { name: 'loan-header', steps: [loan], stable: false, conditions: ['light', 'dark', 'wide'] },
  { name: 'loan-student-register', steps: ['nav("Student Loan")'], stable: false },
  { name: 'loan-planner-planned', steps: [loan, planner], stable: false },
  { name: 'loan-plan-form', steps: [loan, planner, { js: 'await until(() => find("Edit plan").length, 30000); click("Edit plan"); return "edit";', after: 1.5 }], stable: false },
  { name: 'loan-compare', conditions: ['light', 'hidden'], steps: [loan, planner, { js: 'await until(() => find("Compare debts").length, 30000); click("Compare debts"); return "compare";', after: 1.5 }], stable: false },
  { name: 'loan-payment-planned', steps: [loan, recordPayment], stable: false },
  { name: 'loan-reshape', steps: [loan, 'contextTx("tx-loanpay-2026-11")', 'click("Review payment lines…")'], stable: false },
  // A payment counted toward the next installment carries a loan allocation (it is matched); changing
  // its amount alone is refused (review 3, A3-3).
  { name: 'loan-matched-amount-refused', fresh: true, budget: 'matched', stable: false, steps: [loan,
    // The first payment pays the late installment (no choice is offered); the second can be counted toward the next one.
    recordPayment, { js: 'clickC("Pay $")', after: 3.5 },
    recordPayment,
    { js: 'const s = [...document.querySelectorAll("select")].filter(vis).find((x) => x.getAttribute("aria-label") === tr("Counts toward")); const o = s && [...s.options].find((x) => x.value !== "principal" && x.text.startsWith(tr("The next installment").split(",")[0])); if (o) { Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, o.value); s.dispatchEvent(new Event("change", { bubbles: true })); } return o ? o.text : "no choice";', after: 0.6 },
    { js: 'clickC("Pay $")', after: 3.5 },
    { js: 'const { api } = await import("/src/bridge.ts"); const snap = await api.load(); const b = snap.budget || snap; const t = b.transactions.find((x) => x.loanAllocations && x.loanAllocations.length && x.transferAccountId === "acc-loan"); if (!t) throw new Error("no matched payment was recorded"); await wait(1500); await editTx(t.id); const i = [...document.querySelectorAll("input")].filter(vis).find((e) => e.getAttribute("aria-label") === tr("Inflow")); if (!i) throw new Error("NOTFOUND Inflow"); i.focus(); setValue(i, "300.00"); i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); return t.id;', after: 3.5 }] },

  // Accounts and reviews
  { name: 'account-balance-mode', steps: [card, 'clickLabelC("Add account")', { js: 'const s = [...document.querySelectorAll("select")].find(vis); s.value = "creditCard"; s.dispatchEvent(new Event("change", { bubbles: true })); return "ok";' }] },
  { name: 'account-protection-switch', steps: [checking, 'press("Edit account")', 'scrollTo("Ask before reconciled entries change")'] },
  { name: 'account-impact-confirm', steps: [budget, 'actions("Everyday Checking")', 'click("Close account")'] },
  { name: 'card-payment-sources', steps: [card, 'press("Make payment")'] },
  { name: 'edit-review-upgrade', seed: 'reference', budget: 'upgrade', fresh: true, steps: [checking, 'press("Edit account")', 'clickC("Ask before reconciled entries change")', { js: 'press("Update account")', after: 2.5 }], stable: false },
  // The format review after adding a category's first subcategory from Budget, on an old-format budget.
  // The table in its narrow layout (budget column under 700 px) with the month's inspector still docked
  // (page over 1004 px). The window can't be resized from the page, so the sidebar is widened in the page
  // until the column is 696 px, as dragging its edge would. A row's ⋯ shows on hover or keyboard focus; the
  // pointer can't be moved from here, so Produce's ⋯ gets keyboard-visible focus, to show it inside the edge.
  { name: 'budget-narrow-inspector', stable: false, steps: [budget, { js: `
    const shell = document.querySelector('[style*="--sidebar-width"]');
    const main = document.querySelector('.budget-main');
    const content = () => { const cs = getComputedStyle(main); return main.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight); };
    const sidebar = parseFloat(getComputedStyle(shell).getPropertyValue('--sidebar-width'));
    shell.style.setProperty('--sidebar-width', Math.min(360, sidebar + content() - 696) + 'px');
    await wait(800);
    const r = rowOf("Groceries"); r.scrollIntoView({ block: "center" });
    for (let e = r.parentElement; e; e = e.parentElement) e.scrollLeft = 0;
    await wait(400);
    rowOf("Produce").querySelector('button[aria-label^="Actions for"]').focus({ focusVisible: true });
    return content();` }] },
  { name: 'edit-review-upgrade-subcategory', seed: 'reference', budget: 'upgradesub', fresh: true, stable: false, steps: [budget, 'scrollTo("Groceries")', 'actions("Groceries")', 'click("Add subcategory…")', { js: `
    await wait(400); const field = document.activeElement;
    if (!field || field.tagName !== "INPUT") throw new Error("no subcategory field");
    for (const ch of "Bulk staples") { document.execCommand("insertText", false, ch); await wait(60); }
    key("Enter"); return field.value;`, after: 2.5 }] },
  { name: 'review-declined', seed: 'reference', budget: 'upgrade', fresh: true, steps: [checking, 'press("Edit account")', 'clickC("Ask before reconciled entries change")', { js: 'press("Update account")', after: 2.5 }, { js: 'press("Later")', after: 1.5 }], stable: false },
  { name: 'edit-review-reconciled', conditions: ['light', 'hidden'], budget: 'reconciled', fresh: true, steps: [checking, 'contextTx("tx-ins-2026-11")', { js: 'click("Delete")', after: 2.5 }], stable: false },

  // Settings, Learn, privacy
  { name: 'settings-privacy', steps: settings('General') },
  { name: 'real-amounts-prompt', steps: [...settings('Backup & export'), { js: 'const b = [...document.querySelectorAll("button")].find((e) => e.textContent.trim() === tr("Export")); if (!b) throw new Error("NOTFOUND Export button"); b.click(); return "export";', after: 1.5 }], conditions: ['hidden'] },
  { name: 'learn-exact-examples', steps: ['nav("Learn")'], conditions: ['hidden'], stable: false },
];

export const scenes = [...reference, ...release];
