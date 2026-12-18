#!/usr/bin/env node
/**
 * Seeds for the December 2026 release's visual captures
 * (docs/plans/2026-12-17-implementation/visual/captures.md).
 *
 * Two variants of the showcase "Family Budget" (showcase-data.mjs):
 *
 * - `reference`: the budget the reference captures were taken with
 *   (docs/plans/2026-12-17-implementation/ui-references.md, "Reproducing the captures"): the
 *   showcase seed plus a "Car Payment" category linked to the Auto Loan's terms (5.49%, 320 a
 *   month) with five monthly payments, a hidden "Gym Membership" category, a closed "Old Checking"
 *   account and a 2,000 "Year-end Bonus" on the 1st. Re-capturing an existing screen with it shows
 *   only what the release changed.
 * - `release`: the reference budget plus a record for every new surface: subcategories (an
 *   archived one, a long name), labeled lines and a split receipt, payee defaults (one with an
 *   archived child) and rules with children, two imported rows a rule would change, a
 *   reimbursement split by child, a "Snacks" category to replace on delete, a payoff plan on the
 *   Auto Loan (October's lender charge missing, November's split from a statement, December's
 *   transfer not entered), a Student Loan and a Personal Loan (last month's installment missed)
 *   sharing one funding category with their own plans (Compare, reservations, planned payments in the Forecast), an overdue phone
 *   bill schedule (Forecast "Due now"), Forecast treatments and reconciled-entry protection on
 *   checking. Every existing figure stays as it is. Loan plans, statement charges and the
 *   reimbursement are written by the engine's own methods
 *   (crates/urbudget-core/examples/seed_apply.rs), so they are what the apps would write.
 * - `subrows`: the release plus two Groceries lines this month, one with no subcategory and one
 *   on the archived Warehouse club, for the budget's No subcategory and Archived rows.
 *
 * Saved views, the pinned report month, the Quick assign limit and hidden amounts are device
 * state, not budget records: the capture scripts set them per platform.
 *
 * Usage (from the repository root; needs cargo for the release variant):
 *   node scripts/screenshots/release-seed.mjs json --lang en --variant release --out <dir>
 *       writes <dir>/<variant>-<lang>.json (iOS `-seed`, desktop import) and the bank files
 *       <dir>/statement-<variant>-<lang>.csv (checking; the showcase's file for `reference`) and <dir>/loan-statement-<lang>.csv (Auto Loan)
 *   node scripts/screenshots/release-seed.mjs android --lang en --variant release
 *       --serial emulator-5556 --pkg app.urbudget.visual
 *       seeds a suffixed debug copy on an emulator (seed-android.mjs plus these records)
 *   --today YYYY-MM-DD anchors the dates (default: today, as the showcase seeds do).
 *
 * Synthetic data only: no real people, banks, messages or credentials.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { DatabaseSync } from 'node:sqlite';
import { SHOWCASE } from './showcase-data.mjs';
import { buildLocalizedIosSeed } from './seed-ios.mjs';
import { seedEmulator } from './seed-android.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

function amt(spec, usd) {
  const raw = usd * spec.scale;
  const rounded = spec.roundTo ? Math.round(raw / spec.roundTo) * spec.roundTo : Math.round(raw * 100) / 100;
  return Math.round(rounded * spec.unit);
}
const decStr = (cents) => `${cents < 0 ? '-' : ''}${Math.floor(Math.abs(cents) / 100)}.${String(Math.abs(cents) % 100).padStart(2, '0')}`;
const csvEscape = (v) => (/[",\r\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : String(v));

/** Today and the six months the showcase seeds cover (five past months and the current one). */
export function calendar(today) {
  const now = today ? new Date(`${today}T12:00:00Z`) : new Date();
  const t = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
  const iso = (d) => d.toISOString().slice(0, 10);
  const ym = (offset) => iso(new Date(Date.UTC(t.getUTCFullYear(), t.getUTCMonth() + offset, 1))).slice(0, 7);
  const months = [-5, -4, -3, -2, -1, 0].map(ym);
  const day = (delta) => iso(new Date(Date.UTC(t.getUTCFullYear(), t.getUTCMonth(), t.getUTCDate() + delta)));
  return { today: iso(t), months, current: months[5], next: ym(1), day };
}

// ---------- Reference additions (ui-references.md) ----------

const REFERENCE_NAMES = {
  en: { car: 'Car Payment', old: 'Old Checking', gym: 'Gym Membership', lender: 'Auto Lender', bonus: 'Year-end Bonus' },
  ar: { car: 'قسط السيارة', old: 'الحساب الجاري القديم', gym: 'اشتراك النادي', lender: 'جهة التمويل', bonus: 'مكافأة نهاية العام' },
};
const referenceNames = (lang) => REFERENCE_NAMES[lang] ?? REFERENCE_NAMES.en;
const AUTO_TERMS = { accountId: 'acc-loan', categoryId: 'cat-car-loan', annualRateBasisPoints: 549, monthlyPayment: 32000, monthlyFees: 0, rateHistory: [] };

function loanPayment(month, lender, cur) {
  const st = month < cur ? (month < monthBefore(cur) ? 'reconciled' : 'cleared') : 'cleared';
  return {
    id: `tx-loanpay-${month}`, date: `${month}-05`, accountId: 'acc-checking', payee: lender, memo: '', amount: -32000,
    status: st, splits: [{ categoryId: 'cat-car-loan', amount: -32000 }], transferAccountId: 'acc-loan', transferStatus: st,
  };
}
function monthBefore(ym) {
  const [y, m] = ym.split('-').map(Number);
  return new Date(Date.UTC(y, m - 2, 1)).toISOString().slice(0, 7);
}
const bonus = (name, current) => ({
  id: `tx-bonus-${current}`, date: `${current}-01`, accountId: 'acc-checking', payee: name, memo: '', amount: 200000,
  status: 'cleared', splits: [{ categoryId: null, amount: 200000 }], transferAccountId: null, transferStatus: null,
});

/** The reference additions on a portable budget (the iOS and desktop seeds). */
export function referenceJson(b, lang, cal) {
  const n = referenceNames(lang);
  // As the reference run inserted them: the car category takes the third category's group, the
  // hidden one the group of the third after that insert (Credit Card Payments in the showcase).
  b.categories.unshift({ id: 'cat-car-loan', name: n.car, group: b.categories[2].group, target: 32000 });
  b.categories.splice(1, 0, { id: 'cat-gym', name: n.gym, group: b.categories[2].group, target: 0, hidden: true });
  b.accounts.push({ id: 'acc-old', accountType: 'checking', name: n.old, kind: 'cash', openingBalance: 0, archived: true });
  b.loans = [{ ...AUTO_TERMS }];
  for (const m of cal.months) b.assignments.push({ month: m, categoryId: 'cat-car-loan', amount: 32000 });
  b.transactions = [bonus(n.bonus, cal.current), ...cal.months.slice(0, 5).map((m) => loanPayment(m, n.lender, cal.current)), ...b.transactions];
  return b;
}

/** The same additions on the Android seed's database (seed-android.mjs writes its own showcase). */
export function referenceDb(dbPath, lang, cal) {
  const n = referenceNames(lang);
  const db = new DatabaseSync(dbPath);
  const one = (sql, ...a) => db.prepare(sql).get(...a);
  const run = (sql, ...a) => db.prepare(sql).run(...a);
  const bills = JSON.parse(one("select data from categories where id='cat-rent'").data).group;
  const nc = one('select max(position) as p from categories').p;
  [{ id: 'cat-car-loan', name: n.car, group: bills, target: 32000 }, { id: 'cat-gym', name: n.gym, group: bills, target: 0, hidden: true }]
    .forEach((c, i) => run('insert into categories values (?,?,?)', c.id, nc + 1 + i, JSON.stringify(c)));
  const na = one('select max(position) as p from accounts').p;
  run('insert into accounts values (?,?,?)', 'acc-old', na + 1,
    JSON.stringify({ id: 'acc-old', accountType: 'checking', name: n.old, kind: 'cash', openingBalance: 0, archived: true }));
  const ex = JSON.parse(one('select data from budget_extras where id=1').data);
  ex.loans = [{ ...AUTO_TERMS }];
  run('update budget_extras set data=? where id=1', JSON.stringify(ex));
  const nt = one('select max(position) as p from transactions').p;
  cal.months.slice(0, 5).forEach((m, i) => {
    const t = loanPayment(m, n.lender, cal.current);
    run('insert into transactions values (?,?,?,?,?,?)', t.id, nt + 1 + i, 'acc-checking', 'acc-loan', t.date, JSON.stringify(t));
  });
  for (const m of cal.months) run('insert or replace into assignments values (?,?,?)', m, 'cat-car-loan', 32000);
  const b = bonus(n.bonus, cal.current);
  run('insert into transactions values (?,?,?,?,?,?)', b.id, nt + 10, 'acc-checking', null, b.date, JSON.stringify(b));
  db.close();
}

// ---------- Release additions ----------

const RELEASE_NAMES = {
  en: {
    produce: 'Produce', pantry: 'Pantry staples', household: 'Household supplies', bulk: 'Warehouse club',
    farmers: "Organic fruit and vegetables from the Saturday farmers' market", espresso: 'Espresso bar', bakery: 'Bakery',
    lunch: 'Work lunches', dinners: 'Weekend dinners',
    warehousePayee: 'Warehouse Club', potluckMemo: 'Potluck supplies', potluckBack: 'Potluck share',
    snacks: 'Snacks', vending: 'Vending machine', student: 'Student Loan', personal: 'Personal Loan',
    otherLoans: 'Student & Personal Loans', phone: 'Mobile phone plan', lenderInterest: 'AUTO LENDER INTEREST',
    hardware: 'ACME HARDWARE SUPPLY',
  },
  ar: {
    produce: 'خضار وفواكه', pantry: 'مؤن المطبخ', household: 'مستلزمات المنزل', bulk: 'متجر الجملة',
    farmers: 'فواكه وخضروات عضوية من سوق المزارعين صباح السبت', espresso: 'ركن الإسبريسو', bakery: 'المخبز',
    lunch: 'غداء العمل', dinners: 'عشاء نهاية الأسبوع',
    warehousePayee: 'متجر الجملة الكبير', potluckMemo: 'مستلزمات العزومة', potluckBack: 'حصة العزومة',
    snacks: 'وجبات خفيفة', vending: 'آلة البيع', student: 'قرض الدراسة', personal: 'القرض الشخصي',
    otherLoans: 'قرض الدراسة والقرض الشخصي', phone: 'باقة الجوال', lenderInterest: 'فوائد جهة التمويل',
    hardware: 'متجر العدد والأدوات',
  },
};
const releaseNames = (lang) => RELEASE_NAMES[lang] ?? RELEASE_NAMES.en;

/**
 * The release records on a reference budget, and the engine methods that write the rest. Returns
 * `{ budget, steps }`: `steps` go to seed_apply.rs.
 */
export function releaseJson(b, lang, cal, variant = 'release') {
  const spec = SHOWCASE[lang] ?? SHOWCASE.en;
  const A = (usd) => amt(spec, usd);
  const n = releaseNames(lang);
  const p = spec.payees;
  const g = spec.groups;
  const ref = referenceNames(lang);
  const [m0, , , m3, m4] = cal.months;
  const cur = cal.current;

  // Subcategories: Groceries, Coffee & Cafés and Dining Out get children.
  b.subcategories = [
    { id: 'sc-produce', categoryId: 'cat-groceries', name: n.produce },
    { id: 'sc-pantry', categoryId: 'cat-groceries', name: n.pantry },
    { id: 'sc-household', categoryId: 'cat-groceries', name: n.household },
    { id: 'sc-farmers', categoryId: 'cat-groceries', name: n.farmers },
    // Archived by the `after` step, once lines and a payee default name it (a store refuses new
    // records naming an archived child).
    { id: 'sc-bulk', categoryId: 'cat-groceries', name: n.bulk },
    { id: 'sc-espresso', categoryId: 'cat-coffee', name: n.espresso },
    { id: 'sc-bakery', categoryId: 'cat-coffee', name: n.bakery },
    { id: 'sc-lunch', categoryId: 'cat-dining', name: n.lunch },
    { id: 'sc-dinners', categoryId: 'cat-dining', name: n.dinners },
  ];
  // Existing lines get their child; figures don't change. One old line keeps the archived child,
  // one the long name, and one Groceries line stays without a child.
  const byKind = { groc1: 'sc-produce', groc3: 'sc-produce', groc2: 'sc-pantry', groc4: 'sc-pantry', cof1: 'sc-espresso',
    cof2: 'sc-espresso', cof3: 'sc-bakery', din1: 'sc-dinners', din3: 'sc-dinners', din2: 'sc-lunch' };
  const child = (id) => {
    if (id === `tx-groc1-${m0}`) return 'sc-bulk';
    if (id === `tx-groc3-${m4}`) return 'sc-farmers';
    if (id === `tx-groc4-${cal.months[1]}`) return null;
    const m = /^tx-([a-z]+\d)-\d{4}-\d{2}$/.exec(id);
    return m ? byKind[m[1]] ?? null : null;
  };
  for (const t of b.transactions) {
    const c = child(t.id);
    if (c && t.splits.length === 1) t.splits[0].subcategoryId = c;
  }

  const tx = (id, date, accountId, payee, amount, splits, extra = {}) => ({
    id, date, accountId, payee, memo: '', amount, status: 'cleared', splits, transferAccountId: null, transferStatus: null, ...extra,
  });
  // A split receipt across three children, half of it paid back (the reimbursement step below).
  b.transactions.push(tx('tx-rel-potluck', cal.day(-3), 'acc-card', p.groceries2, -A(96), [
    { categoryId: 'cat-groceries', subcategoryId: 'sc-produce', amount: -A(54) },
    { categoryId: 'cat-groceries', subcategoryId: 'sc-pantry', amount: -A(30) },
    { categoryId: 'cat-groceries', subcategoryId: 'sc-household', amount: -A(12) },
  ], { memo: n.potluckMemo }));
  // Two imported rows a rule would rename and categorize (Apply to N transactions).
  b.transactions.push(tx('tx-rel-import-1', cal.day(-1), 'acc-card', `SQ *${p.coffee1.toUpperCase()} 0412`, -A(5.4),
    [{ categoryId: null, amount: -A(5.4) }], { importedPayee: `SQ *${p.coffee1.toUpperCase()} 0412` }));
  b.transactions.push(tx('tx-rel-import-2', cal.day(-2), 'acc-card', `${p.groceries1.toUpperCase()} #0091`, -A(23.15),
    [{ categoryId: null, amount: -A(23.15) }], { importedPayee: `${p.groceries1.toUpperCase()} #0091` }));

  // Payee defaults: whole pairs, one whose child is archived (Needs updating), one to Unassigned.
  b.payees = [
    { id: 'payee-neighborhood', name: p.groceries1, categoryId: 'cat-groceries', subcategoryId: 'sc-produce' },
    { id: 'payee-bakery', name: p.bakery, categoryId: 'cat-coffee', subcategoryId: 'sc-bakery' },
    { id: 'payee-harbor', name: p.dining2, categoryId: 'cat-dining', subcategoryId: 'sc-lunch' },
    { id: 'payee-warehouse', name: n.warehousePayee, categoryId: 'cat-groceries', subcategoryId: 'sc-bulk' },
    { id: 'payee-payroll', name: p.salary, categoryId: '__rta' },
  ];
  // Rules: the iOS seed's six (the Android seed has none), three of them with a child.
  const rules = b.payeeRules?.length ? b.payeeRules : [
    [p.bakery, 'cat-coffee'], [p.coffee1, 'cat-coffee'], [p.groceries1, 'cat-groceries'], [p.dining2, 'cat-dining'],
    [p.bookshop, 'cat-fun'], [p.transit, 'cat-fun'],
  ].map(([payee, categoryId], i) => ({ id: `rule-ios-${i + 1}`, match: payee.toLowerCase(), payee, categoryId }));
  const ruleChild = { 'rule-ios-1': 'sc-bakery', 'rule-ios-2': 'sc-espresso', 'rule-ios-3': 'sc-produce' };
  b.payeeRules = rules.map((r) => (ruleChild[r.id] ? { ...r, subcategoryId: ruleChild[r.id] } : r));

  // A category to replace on delete ("keep it as a subcategory" offers a new child).
  const everyday = b.categories.find((c) => c.id === 'cat-coffee').group;
  const bills = b.categories.find((c) => c.id === 'cat-rent').group;
  b.categories.push({ id: 'cat-snacks', name: n.snacks, group: everyday, target: 0 });
  b.transactions.push(tx('tx-rel-snack-1', `${m4}-18`, 'acc-wallet', n.vending, -A(3.5), [{ categoryId: 'cat-snacks', amount: -A(3.5) }], { status: 'reconciled' }));
  b.transactions.push(tx('tx-rel-snack-2', cal.day(-4), 'acc-wallet', n.vending, -A(4.25), [{ categoryId: 'cat-snacks', amount: -A(4.25) }]));
  b.assignments.push({ month: cur, categoryId: 'cat-snacks', amount: A(10) });

  // A monthly bill due yesterday and not entered yet (Forecast "Due now", the bank file's
  // schedule option).
  b.schedules = b.schedules ?? [];
  b.schedules.push({
    id: 'sched-rel-phone', nextDate: cal.day(-1), anchorDate: cal.day(-1), frequency: 'monthly', paused: false,
    transaction: { id: 'sched-tx-rel-phone', date: cal.day(-1), accountId: 'acc-checking', payee: n.phone, memo: '', amount: -A(45),
      status: 'uncleared', splits: [{ categoryId: 'cat-utilities', amount: -A(45) }], transferAccountId: null, transferStatus: null },
  });

  // Loans: a Student Loan and a Personal Loan, funded together from one category.
  b.accounts.push(
    { id: 'acc-student', accountType: 'studentLoan', name: n.student, kind: 'tracking', openingBalance: -A(12400), archived: false },
    { id: 'acc-personal', accountType: 'personalLoan', name: n.personal, kind: 'tracking', openingBalance: -A(4200), archived: false },
  );
  b.categories.push({ id: 'cat-other-loans', name: n.otherLoans, group: bills, target: 0 });
  b.assignments.push({ month: cur, categoryId: 'cat-other-loans', amount: A(320) });
  // The lender's interest row for November's installment, made a statement charge below.
  b.transactions.push(tx('tx-rel-lender-stmt', `${m4}-05`, 'acc-loan', ref.lender, -4392, [{ categoryId: null, amount: -4392 }], { status: 'reconciled' }));
  // `statement` (Android's Split into a statement… sheet): a lender's charge on the Auto Loan that says
  // no month, which Needs a look offers to split. Only that variant has it.
  if (variant === 'statement') b.transactions.push(tx('tx-rel-lender-fee', cal.day(-3), 'acc-loan', ref.lender, -1500, [{ categoryId: null, amount: -1500 }]));
  // `subrows` (the budget's subcategory rows): this month, a Groceries line with no subcategory and
  // one on the archived Warehouse club, so Groceries shows No subcategory and an Archived row.
  if (variant === 'subrows') b.transactions.push(
    tx('tx-rel-groc-own', cal.day(-2), 'acc-card', p.groceries1, -A(12.4), [{ categoryId: 'cat-groceries', amount: -A(12.4) }]),
    tx('tx-rel-groc-bulk', cal.day(-5), 'acc-card', n.warehousePayee, -A(48), [{ categoryId: 'cat-groceries', subcategoryId: 'sc-bulk', amount: -A(48) }]),
  );

  const steps = [
    // Auto Loan: a plan from October on the reference terms, funded by Car Payment, with its
    // monthly transfer linked from December (due on the 5th and not entered: due now on the
    // phones; desktop enters it when the budget opens).
    { method: 'loanSavePlan', params: {
      accountId: 'acc-loan',
      plan: { version: 1, effectiveMonth: m3, firstDueDate: `${m3}-05`, dueDay: 5, mode: 'required', acceptedMonthly: 32000,
        fundFromCategory: true, sourceAccountId: 'acc-checking' },
      funding: [{ categoryId: 'cat-car-loan', loanAccountIds: ['acc-loan'] }],
      schedule: { id: 'sched-auto-loan', firstDate: `${cur}-05` },
    } },
    // November's lender row becomes that installment's statement (interest only).
    { method: 'loanRepairCharge', params: { loanAccountId: 'acc-loan', dueDate: `${m4}-05`, action: 'useStatement',
      transactionId: 'tx-rel-lender-stmt', interest: 4392 } },
    // Student Loan: pays more than required, with a linked transfer on the 20th.
    { method: 'loanSavePlan', params: {
      accountId: 'acc-student',
      terms: { categoryId: 'cat-other-loans', annualRateBasisPoints: 425, monthlyPayment: A(185), monthlyFees: 0, rateHistory: [] },
      plan: { version: 1, effectiveMonth: cur, firstDueDate: `${cur}-20`, dueDay: 20, mode: 'monthly', acceptedMonthly: A(250),
        fundFromCategory: true, sourceAccountId: 'acc-checking' },
      funding: [{ categoryId: 'cat-other-loans', loanAccountIds: ['acc-student'] }],
      schedule: { id: 'sched-student-loan', firstDate: `${cur}-20` },
    } },
    // Personal Loan: the required payment on the 28th from last month, no linked transfer and
    // nothing paid yet (last month's installment is missed on every platform: desktop enters due
    // schedules by itself, so a linked transfer would not stay missed there); shares the category.
    { method: 'loanSavePlan', params: {
      accountId: 'acc-personal',
      terms: { categoryId: 'cat-other-loans', annualRateBasisPoints: 790, monthlyPayment: A(150), monthlyFees: 0, rateHistory: [] },
      plan: { version: 1, effectiveMonth: m4, firstDueDate: `${m4}-28`, dueDay: 28, mode: 'required', acceptedMonthly: A(150),
        fundFromCategory: true, sourceAccountId: 'acc-checking' },
      funding: [{ categoryId: 'cat-other-loans', loanAccountIds: ['acc-personal', 'acc-student'] }],
    } },
    // Half the potluck receipt paid back, split by child.
    { method: 'reimburse', params: { expenseId: 'tx-rel-potluck', amount: A(48),
      deposit: { id: 'tx-rel-potluck-back', accountId: 'acc-checking', date: cal.day(-1), payee: n.potluckBack, memo: '', status: 'uncleared' } } },
    { method: 'workflow', params: { action: { type: 'setForecastTreatment', categoryId: 'cat-trip', treatment: 'setAside' } } },
    { method: 'workflow', params: { action: { type: 'setForecastTreatment', categoryId: 'cat-fun', treatment: 'everyday' } } },
    { method: 'workflow', params: { action: { type: 'setReconciledProtection', accountId: 'acc-checking', enabled: true } } },
    // Reads, printed by seed_apply to check what the screens will show.
    ...['acc-loan', 'acc-student', 'acc-personal'].map((accountId) => ({ method: 'loanSummary', params: { accountId, asOfDate: cal.today } })),
    { method: 'fundingReservations', params: { asOfDate: cal.today, through: `${cal.next}-28` } },
    { method: 'payeeRulePreview', params: {} },
  ];
  const after = [{ method: 'workflow', params: { action: { type: 'setSubcategoryArchived', id: 'sc-bulk', archived: true } } }];
  return { budget: b, steps, after };
}

/** The release's bank files: checking (a same-amount row from another payee, a suggested match,
 * the overdue phone bill's schedule and ordinary rows) and the Auto Loan's December interest. */
export function releaseCsv(lang, cal) {
  const spec = SHOWCASE[lang] ?? SHOWCASE.en;
  const A = (usd) => amt(spec, usd);
  const n = releaseNames(lang);
  const p = spec.payees;
  const rows = [
    [cal.day(-6), n.hardware, -A(198)],
    [`${cal.current}-02`, p.rent.toUpperCase(), -A(1650)],
    [cal.day(-1), n.phone.toUpperCase(), -A(45)],
    [cal.day(0), p.bakery, -A(12.5)],
    [cal.day(0), p.coffee1, -A(6.4)],
  ];
  const checking = ['Date,Payee,Amount', ...rows.map(([d, payee, c]) => [d, csvEscape(payee), decStr(c)].join(','))].join('\n') + '\n';
  const loan = ['Date,Payee,Amount', [`${cal.current}-05`, csvEscape(n.lenderInterest), decStr(-4280)].join(',')].join('\n') + '\n';
  return { checking, loan };
}

// ---------- Engine ----------

/** The engine's seed_apply example: `SEED_APPLY=<binary>` when it is built already, else cargo. */
function seedApply(args) {
  if (process.env.SEED_APPLY) {
    execFileSync(process.env.SEED_APPLY, args, { stdio: ['ignore', 'inherit', 'inherit'] });
    return;
  }
  execFileSync('cargo', ['run', '-q', '-p', 'urbudget-core', '--example', 'seed_apply', '--', ...args], {
    cwd: path.join(REPO, 'crates'), stdio: ['ignore', 'inherit', 'inherit'], env: { CARGO_INCREMENTAL: '0', ...process.env },
  });
}

/** The budget for `lang` and `variant` as portable JSON. */
export function buildJson(lang, variant, cal, workDir) {
  const { budget } = buildLocalizedIosSeed(lang, { today: cal.today });
  const b = referenceJson(budget, lang, cal);
  if (variant === 'reference') return b;
  const { budget: rel, steps: first, after } = releaseJson(b, lang, cal, variant);
  const steps = [...first, ...after];
  const input = path.join(workDir, `in-${lang}.json`);
  const stepsFile = path.join(workDir, `steps-${lang}.json`);
  const out = path.join(workDir, `out-${lang}.json`);
  fs.writeFileSync(input, JSON.stringify(rel));
  fs.writeFileSync(stepsFile, JSON.stringify(steps));
  seedApply(['--in', input, '--steps', stepsFile, '--out', out]);
  return JSON.parse(fs.readFileSync(out, 'utf8'));
}

/** English seed names and their Arabic ones ([en, ar], longest first), matched by record, so a
 * capture step written with English names finds its row in the Arabic seed. No engine needed. */
export function seedNamePairs(variant, cal = calendar()) {
  const make = (lang) => {
    const b = referenceJson(buildLocalizedIosSeed(lang, { today: cal.today }).budget, lang, cal);
    return variant === 'reference' ? b : releaseJson(b, lang, cal).budget;
  };
  const en = make('en'), ar = make('ar');
  const pairs = new Map();
  const walk = (a, b) => {
    if (Array.isArray(a) && Array.isArray(b)) a.forEach((x, i) => walk(x, b[i]));
    else if (a && b && typeof a === 'object' && typeof b === 'object') {
      for (const k of ['name', 'payee', 'group']) if (typeof a[k] === 'string' && typeof b[k] === 'string' && a[k] !== b[k] && a[k].length > 2) pairs.set(a[k], b[k]);
      for (const k of Object.keys(a)) if (a[k] && typeof a[k] === 'object') walk(a[k], b[k]);
    }
  };
  walk(en, ar);
  // Names the engine writes (the reimbursement, the loans' lines) are not in the JSON before seed_apply.
  for (const k of Object.keys(RELEASE_NAMES.en)) if (RELEASE_NAMES.en[k] !== RELEASE_NAMES.ar[k]) pairs.set(RELEASE_NAMES.en[k], RELEASE_NAMES.ar[k]);
  return [...pairs].sort((x, y) => y[0].length - x[0].length);
}

/** Adds the variant's records to the Android seed's database in place. */
export function prepareAndroidDb(dbPath, lang, variant, cal) {
  referenceDb(dbPath, lang, cal);
  if (variant === 'reference') return;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-release-'));
  try {
    const ref = path.join(dir, 'reference.json');
    seedApply(['--in', dbPath, '--out', ref]);
    const { budget, steps, after } = releaseJson(JSON.parse(fs.readFileSync(ref, 'utf8')), lang, cal, variant);
    const rel = path.join(dir, 'release.json');
    const stepsFile = path.join(dir, 'steps.json');
    const afterFile = path.join(dir, 'after.json');
    fs.writeFileSync(rel, JSON.stringify(budget));
    fs.writeFileSync(stepsFile, JSON.stringify(steps));
    fs.writeFileSync(afterFile, JSON.stringify(after));
    seedApply(['--in', dbPath, '--budget', rel, '--steps', stepsFile, '--save']);
    seedApply(['--in', dbPath, '--steps', afterFile, '--save']);
    const db = new DatabaseSync(dbPath);
    db.exec('PRAGMA wal_checkpoint(TRUNCATE)');
    db.close();
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

// ---------- CLI ----------

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [mode, ...args] = process.argv.slice(2);
  const arg = (flag, fallback) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : fallback);
  const lang = arg('--lang', 'en');
  const variant = arg('--variant', 'release');
  const cal = calendar(arg('--today'));
  if (!['reference', 'release', 'subrows'].includes(variant)) throw new Error(`--variant reference|release|subrows, not ${variant}`);
  if (mode === 'json') {
    const out = path.resolve(arg('--out', '.'));
    fs.mkdirSync(out, { recursive: true });
    const work = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-release-'));
    const b = buildJson(lang, variant, cal, work);
    fs.rmSync(work, { recursive: true, force: true });
    fs.writeFileSync(path.join(out, `${variant}-${lang}.json`), JSON.stringify(b, null, 1));
    // The reference's bank file is the showcase seed's; the release adds its own rows.
    const { checking, loan } = variant === 'reference'
      ? { checking: buildLocalizedIosSeed(lang, { today: cal.today }).csv, loan: null }
      : releaseCsv(lang, cal);
    fs.writeFileSync(path.join(out, `statement-${variant}-${lang}.csv`), checking);
    if (loan) fs.writeFileSync(path.join(out, `loan-statement-${lang}.csv`), loan);
    console.log(`wrote ${variant}-${lang}.json (schema ${b.schemaVersion}, today ${cal.today}) and the bank files to ${out}`);
  } else if (mode === 'android') {
    const sdk = process.env.ANDROID_HOME || path.join(os.homedir(), 'Library/Android/sdk');
    const adbBin = path.join(sdk, 'platform-tools', 'adb');
    const serial = arg('--serial', 'emulator-5556');
    const pkg = arg('--pkg', 'app.urbudget.visual');
    if (!/\.(visual|uirefs|[a-z]*qa[a-z0-9]*)$/.test(pkg)) throw new Error(`refusing to seed ${pkg}: use a suffixed test copy`);
    seedEmulator({ adbBin, serial, lang, pkg, prepare: ({ budgetPath }) => prepareAndroidDb(budgetPath, lang, variant, cal) });
    console.log(`seeded ${variant} [${lang}] into ${pkg} on ${serial} (today ${cal.today})`);
  } else {
    console.error('usage: release-seed.mjs json|android --lang en|ar --variant reference|release [--out dir] [--serial s --pkg p] [--today YYYY-MM-DD]');
    process.exit(2);
  }
}
