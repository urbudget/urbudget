#!/usr/bin/env node
/**
 * Seeds a culturally localized, mathematically consistent showcase budget + 6 pending Bank Messages
 * + clean UI preferences directly into the debug UrBudget Android app on an emulator.
 *
 * Uses Node 22 built-in `node:sqlite` (zero external dependencies) and `adb run-as`.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { DatabaseSync } from 'node:sqlite';
import { SHOWCASE } from './showcase-data.mjs';

export const PKG = 'app.urbudget.nativeapp';
export const BUDGET_ID = 'b18f007a14d7fb3b45911eca1';
export const BUDGET_REL = `files/native/v2/budgets/${BUDGET_ID}/budget.sqlite3`;
/** Where the app keeps the seeded budget: the SMS inbox and review are keyed by it. */
export const budgetIdentity = (pkg = PKG) => `/data/user/0/${pkg}/${BUDGET_REL}`;
export const BUDGET_IDENTITY = budgetIdentity();

function amt(spec, usd) {
  const raw = usd * spec.scale;
  const rounded = spec.roundTo
    ? Math.round(raw / spec.roundTo) * spec.roundTo
    : Math.round(raw * 100) / 100;
  return Math.round(rounded * spec.unit);
}

function decStr(cents) {
  const neg = cents < 0;
  const abs = Math.abs(cents);
  const whole = Math.floor(abs / 100);
  const frac = String(abs % 100).padStart(2, '0');
  return `${neg ? '-' : ''}${whole}.${frac}`;
}

function formatSmsAmount(spec, cents) {
  const abs = Math.abs(cents);
  const whole = Math.floor(abs / 100);
  const frac = abs % 100;
  const nf = spec.numberFormat || { decimal: '.', group: ',' };
  const grouped = String(whole).replace(/\B(?=(\d{3})+(?!\d))/g, nf.group);
  if ((spec.currency === 'JPY' || spec.currency === 'KRW' || spec.currency === 'TWD') && frac === 0) {
    return grouped;
  }
  return `${grouped}${nf.decimal}${String(frac).padStart(2, '0')}`;
}

function formatShortDate(spec, isoDate) {
  const [, mm, dd] = isoDate.split('-');
  if (spec.dateFormat === 'mdy') return `${mm}/${dd}`;
  if (spec.dateFormat === 'iso') return `${mm}/${dd}`;
  return `${dd}/${mm}`;
}

export function buildLocalizedDb(lang, outDir, { pkg = PKG } = {}) {
  const spec = SHOWCASE[lang] ?? SHOWCASE.en;
  const identity = budgetIdentity(pkg);
  fs.mkdirSync(outDir, { recursive: true });
  const budgetPath = path.join(outDir, 'budget.sqlite3');
  const inboxPath = path.join(outDir, 'sms-inbox.sqlite3');
  const reviewPath = path.join(outDir, 'review.json');
  const prefsPath = path.join(outDir, 'native-preferences.xml');

  for (const p of [budgetPath, inboxPath]) {
    if (fs.existsSync(p)) fs.unlinkSync(p);
  }

  // --- 1. Build budget.sqlite3 ---
  const db = new DatabaseSync(budgetPath);
  db.exec(`
    CREATE TABLE metadata (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, saved_at TEXT NOT NULL, name TEXT NOT NULL, currency TEXT NOT NULL);
    CREATE TABLE accounts (id TEXT PRIMARY KEY, position INTEGER NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
    CREATE TABLE categories (id TEXT PRIMARY KEY, position INTEGER NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
    CREATE TABLE transactions (id TEXT PRIMARY KEY, position INTEGER NOT NULL, account_id TEXT NOT NULL REFERENCES accounts(id), transfer_account_id TEXT REFERENCES accounts(id), date TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
    CREATE TABLE assignments (month TEXT NOT NULL, category_id TEXT NOT NULL REFERENCES categories(id), amount INTEGER NOT NULL, PRIMARY KEY(month, category_id));
    CREATE TABLE assignment_extras (month TEXT NOT NULL, category_id TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)), PRIMARY KEY(month,category_id), FOREIGN KEY(month,category_id) REFERENCES assignments(month,category_id) ON DELETE CASCADE);
    CREATE TABLE budget_extras (id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL CHECK(json_valid(data)));
    CREATE TABLE sync_base (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, data BLOB NOT NULL);
    CREATE TABLE sync_binding_v2(id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL CHECK(json_valid(data)));
    CREATE TABLE sync_upload_v2(operation_id TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(data)), state TEXT NOT NULL CHECK(state IN ('prepared','terminal')), receipt TEXT CHECK(receipt IS NULL OR json_valid(receipt)));
    CREATE TABLE sync_local_state(id INTEGER PRIMARY KEY CHECK(id=1), dirty INTEGER NOT NULL DEFAULT 1, blocked INTEGER NOT NULL DEFAULT 0, retired INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE editor_checkpoints(editor_id TEXT PRIMARY KEY, epoch TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
  `);

  db.prepare('INSERT INTO metadata (id, revision, saved_at, name, currency) VALUES (1, 10, ?, ?, ?)')
    .run('2026-12-11T09:30:00+00:00', spec.budgetName, spec.currency);

  const openChecking = amt(spec, 3200);
  const openSavings = amt(spec, 11500);
  const openWallet = amt(spec, 220);
  const openCard = -amt(spec, 320);
  const openCard2 = -amt(spec, 480);

  const accounts = [
    { id: 'acc-checking', accountType: 'checking', name: spec.accounts.checking, kind: 'cash', openingBalance: openChecking, archived: false },
    { id: 'acc-savings', accountType: 'savings', name: spec.accounts.savings, kind: 'cash', openingBalance: openSavings, archived: false },
    { id: 'acc-wallet', accountType: 'cash', name: spec.accounts.wallet, kind: 'cash', openingBalance: openWallet, archived: false },
    { id: 'acc-card', accountType: 'creditCard', name: spec.accounts.card, kind: 'credit', openingBalance: openCard, archived: false },
    { id: 'acc-card2', accountType: 'creditCard', name: spec.accounts.card2, kind: 'credit', openingBalance: openCard2, archived: false },
    { id: 'acc-loan', accountType: 'autoLoan', name: spec.accounts.loan, kind: 'tracking', openingBalance: -amt(spec, 9600), archived: false },
    { id: 'acc-invest', accountType: 'investment', name: spec.accounts.invest, kind: 'tracking', openingBalance: amt(spec, 18500), archived: false },
  ];
  const insAcc = db.prepare('INSERT INTO accounts (id, position, data) VALUES (?, ?, ?)');
  accounts.forEach((a, i) => insAcc.run(a.id, i, JSON.stringify(a)));

  const g = spec.groups;
  const c = spec.categories;
  const categories = [
    { id: 'cat-card-pay', paymentAccountId: 'acc-card', name: spec.accounts.card, group: g.cards, target: 0 },
    { id: 'cat-card2-pay', paymentAccountId: 'acc-card2', name: spec.accounts.card2, group: g.cards, target: 0 },
    { id: 'cat-rent', name: c.rent, group: g.bills, target: amt(spec, 1650) },
    { id: 'cat-utilities', name: c.utilities, group: g.bills, target: amt(spec, 210) },
    { id: 'cat-internet', name: c.internet, group: g.bills, target: amt(spec, 85) },
    { id: 'cat-insurance', name: c.insurance, group: g.bills, target: amt(spec, 135) },
    { id: 'cat-coffee', name: c.coffee, group: g.everyday, target: amt(spec, 120) },
    { id: 'cat-fun', name: c.fun, group: g.everyday, target: amt(spec, 180) },
    { id: 'cat-groceries', name: c.groceries, group: g.everyday, target: amt(spec, 620) },
    { id: 'cat-dining', name: c.dining, group: g.everyday, target: amt(spec, 280) },
    { id: 'cat-subs', name: c.subscriptions, group: g.everyday, target: amt(spec, 55) },
    { id: 'cat-emergency', name: c.emergency, group: g.savings, target: amt(spec, 500) },
    { id: 'cat-trip', name: c.trip, group: g.savings, target: amt(spec, 350) },
  ];
  const insCat = db.prepare('INSERT INTO categories (id, position, data) VALUES (?, ?, ?)');
  categories.forEach((cat, i) => insCat.run(cat.id, i, JSON.stringify(cat)));

  // 6 months of realistic income & genuinely improving spending (2026-07 through 2026-12):
  // Summer peak in Aug, then steady downward spending trend Sep -> Oct -> Nov -> Dec!
  const p = spec.payees;
  const m = spec.memos;
  const txs = [];
  let txPos = 0;
  const pushTx = ({ id, date, accountId, payee, memo = '', amount, categoryId = null, status, transferAccountId = null }) => {
    const resolvedStatus = status ?? (date.startsWith('2026-12') ? 'cleared' : 'reconciled');
    const data = {
      id,
      date,
      accountId,
      payee,
      memo,
      amount,
      status: resolvedStatus,
      splits: transferAccountId ? [] : [{ categoryId, amount }],
      transferAccountId,
      transferStatus: transferAccountId ? resolvedStatus : null,
    };
    txs.push({ id, pos: txPos++, accountId, transferAccountId, date, data });
  };

  // Monthly discretionary multipliers (Jul high -> Aug summer peak -> Sep/Oct/Nov visibly declining!)
  const monthProfiles = [
    { ym: '2026-07', util: 220, groc: [185, 175, 190, 170], cof: [22, 18, 16], fun: [145, 115], din: [130, 155, 140], subs: 55, cardPay: 1450 },
    { ym: '2026-08', util: 245, groc: [195, 190, 205, 185], cof: [24, 21, 19], fun: [215, 175], din: [175, 195, 180], subs: 55, cardPay: 1750 },
    { ym: '2026-09', util: 205, groc: [170, 165, 165, 155], cof: [18, 15, 14], fun: [120, 85],  din: [115, 130, 110], subs: 55, cardPay: 1280 },
    { ym: '2026-10', util: 198, groc: [160, 150, 155, 140], cof: [15, 13, 12], fun: [95, 65],   din: [95, 105, 85],   subs: 55, cardPay: 1120 },
    { ym: '2026-11', util: 195, groc: [145, 140, 145, 130], cof: [14, 11, 10], fun: [80, 55],   din: [82, 88, 70],    subs: 55, cardPay: 990 },
    { ym: '2026-12', isDec: true },
  ];

  const salaryCents = amt(spec, 5400);
  const assignRows = []; // { month, categoryId, amount }
  const addAssign = (month, categoryId, amount) => {
    assignRows.push({ month, categoryId, amount });
  };

  for (const mp of monthProfiles) {
    const { ym, isDec } = mp;

    // Monthly net salary on the 1st (+$5,400 baseline)
    pushTx({
      id: `tx-sal-${ym}`,
      date: `${ym}-01`,
      accountId: 'acc-checking',
      payee: p.salary,
      memo: m.salary,
      amount: salaryCents,
      categoryId: null,
    });

    // Monthly rent on the 2nd
    const rentCents = amt(spec, 1650);
    pushTx({
      id: `tx-rent-${ym}`,
      date: `${ym}-02`,
      accountId: 'acc-checking',
      payee: p.rent,
      memo: isDec ? m.rent : '',
      amount: -rentCents,
      categoryId: 'cat-rent',
    });

    if (isDec) {
      // December 1–11 transactions with tasteful, universally relatable human memos
      pushTx({
        id: 'tx-util-2026-12',
        date: '2026-12-04',
        accountId: 'acc-checking',
        payee: p.utilities,
        memo: m.utilities,
        amount: -amt(spec, 198),
        categoryId: 'cat-utilities',
      });
      pushTx({
        id: 'tx-groc1-2026-12',
        date: '2026-12-05',
        accountId: 'acc-card',
        payee: p.groceries1,
        memo: m.groceriesRegular,
        amount: -amt(spec, 168),
        categoryId: 'cat-groceries',
      });
      pushTx({
        id: 'tx-cof1-2026-12',
        date: '2026-12-07',
        accountId: 'acc-card',
        payee: p.coffee1,
        memo: m.coffeeRegular,
        amount: -amt(spec, 14.5),
        categoryId: 'cat-coffee',
      });
      pushTx({
        id: 'tx-din1-2026-12',
        date: '2026-12-08',
        accountId: 'acc-card',
        payee: p.dining1,
        memo: m.diningFun,
        amount: -amt(spec, 84),
        categoryId: 'cat-dining',
      });
      pushTx({
        id: 'tx-fun1-2026-12',
        date: '2026-12-09',
        accountId: 'acc-card',
        payee: p.bookshop,
        memo: m.funBuy,
        amount: -amt(spec, 34),
        categoryId: 'cat-fun',
      });
      pushTx({
        id: 'tx-groc2-2026-12',
        date: '2026-12-10',
        accountId: 'acc-card',
        payee: p.groceries2,
        memo: m.groceriesFun,
        amount: -amt(spec, 142),
        categoryId: 'cat-groceries',
      });
      pushTx({
        id: 'tx-cof2-2026-12',
        date: '2026-12-11',
        accountId: 'acc-card',
        payee: p.coffee2,
        memo: m.coffeeFun,
        amount: -amt(spec, 11.8),
        categoryId: 'cat-coffee',
      });

      // December assignments:
      // All bills & categories funded in green EXCEPT Coffee & Cafés (assigned $75 vs $120 target -> crisp amber pill!)
      addAssign(ym, 'cat-card-pay', amt(spec, 320));
      addAssign(ym, 'cat-rent', rentCents);
      addAssign(ym, 'cat-utilities', amt(spec, 210));
      addAssign(ym, 'cat-internet', amt(spec, 85));
      addAssign(ym, 'cat-insurance', amt(spec, 135));
      addAssign(ym, 'cat-groceries', amt(spec, 620));
      addAssign(ym, 'cat-coffee', amt(spec, 75)); // underfunded ($45 more needed -> amber progress + pill, zero warning banner!)
      addAssign(ym, 'cat-fun', amt(spec, 180));
      addAssign(ym, 'cat-dining', amt(spec, 280));
      addAssign(ym, 'cat-subs', amt(spec, 55));
      addAssign(ym, 'cat-emergency', amt(spec, 500));
      addAssign(ym, 'cat-trip', amt(spec, 350));
    } else {
      // Past months (Jul–Nov): track exact spend per category so every past month is cleanly funded with zero overspend rollover
      const spend = {};
      const recordSpend = (catId, usdVal, txObj) => {
        const cAmt = amt(spec, usdVal);
        spend[catId] = (spend[catId] || 0) + cAmt;
        pushTx({ ...txObj, amount: -cAmt, categoryId: catId });
      };

      recordSpend('cat-utilities', mp.util, { id: `tx-util-${ym}`, date: `${ym}-04`, accountId: 'acc-checking', payee: p.utilities });
      recordSpend('cat-internet', 85, { id: `tx-net-${ym}`, date: `${ym}-05`, accountId: 'acc-card', payee: p.internet });
      recordSpend('cat-insurance', 135, { id: `tx-ins-${ym}`, date: `${ym}-15`, accountId: 'acc-checking', payee: p.insurance });
      recordSpend('cat-subs', mp.subs, { id: `tx-sub-${ym}`, date: `${ym}-16`, accountId: 'acc-card', payee: p.streaming });

      recordSpend('cat-groceries', mp.groc[0], { id: `tx-groc1-${ym}`, date: `${ym}-05`, accountId: 'acc-card', payee: p.groceries1 });
      recordSpend('cat-groceries', mp.groc[1], { id: `tx-groc2-${ym}`, date: `${ym}-12`, accountId: 'acc-card', payee: p.groceries2 });
      recordSpend('cat-groceries', mp.groc[2], { id: `tx-groc3-${ym}`, date: `${ym}-19`, accountId: 'acc-card', payee: p.groceries1 });
      recordSpend('cat-groceries', mp.groc[3], { id: `tx-groc4-${ym}`, date: `${ym}-26`, accountId: 'acc-card', payee: p.groceries2 });

      recordSpend('cat-coffee', mp.cof[0], { id: `tx-cof1-${ym}`, date: `${ym}-07`, accountId: 'acc-card', payee: p.coffee1 });
      recordSpend('cat-coffee', mp.cof[1], { id: `tx-cof2-${ym}`, date: `${ym}-14`, accountId: 'acc-card', payee: p.coffee2 });
      recordSpend('cat-coffee', mp.cof[2], { id: `tx-cof3-${ym}`, date: `${ym}-22`, accountId: 'acc-card', payee: p.bakery });

      recordSpend('cat-fun', mp.fun[0], { id: `tx-fun1-${ym}`, date: `${ym}-09`, accountId: 'acc-card', payee: p.bookshop });
      recordSpend('cat-fun', mp.fun[1], { id: `tx-fun2-${ym}`, date: `${ym}-20`, accountId: 'acc-card', payee: p.transit });

      recordSpend('cat-dining', mp.din[0], { id: `tx-din1-${ym}`, date: `${ym}-08`, accountId: 'acc-card', payee: p.dining1 });
      recordSpend('cat-dining', mp.din[1], { id: `tx-din2-${ym}`, date: `${ym}-17`, accountId: 'acc-card', payee: p.dining2 });
      recordSpend('cat-dining', mp.din[2], { id: `tx-din3-${ym}`, date: `${ym}-24`, accountId: 'acc-card', payee: p.dining1 });

      // Monthly card payment transfer from checking -> card so checking & card balances stay realistic
      pushTx({
        id: `tx-cardpay-${ym}`,
        date: `${ym}-27`,
        accountId: 'acc-checking',
        transferAccountId: 'acc-card',
        payee: '',
        amount: -amt(spec, mp.cardPay),
      });

      // Monthly savings transfer from checking -> high-yield savings so checking stays realistic (~$6k) and savings grows!
      pushTx({
        id: `tx-savxfer-${ym}`,
        date: `${ym}-28`,
        accountId: 'acc-checking',
        transferAccountId: 'acc-savings',
        payee: '',
        amount: -amt(spec, 900),
      });

      // Monthly investment contribution (adds to tracking net worth)
      pushTx({
        id: `tx-inv-${ym}`,
        date: `${ym}-28`,
        accountId: 'acc-invest',
        payee: spec.accounts.invest,
        amount: amt(spec, 600),
        categoryId: null,
      });

      // Fund every past month's categories cleanly to exact spend (or target) so zero overspend rolls over
      addAssign(ym, 'cat-rent', rentCents);
      addAssign(ym, 'cat-utilities', Math.max(amt(spec, 210), spend['cat-utilities']));
      addAssign(ym, 'cat-internet', spend['cat-internet']);
      addAssign(ym, 'cat-insurance', spend['cat-insurance']);
      addAssign(ym, 'cat-groceries', Math.max(amt(spec, 620), spend['cat-groceries']));
      addAssign(ym, 'cat-coffee', spend['cat-coffee']);
      addAssign(ym, 'cat-fun', spend['cat-fun']);
      addAssign(ym, 'cat-dining', spend['cat-dining']);
      addAssign(ym, 'cat-subs', spend['cat-subs']);

      if (ym === '2026-07') {
        // Fund Cashback Card's opening balance so Credit Card Payments stays cleanly green on Budget & Feature Graphic
        addAssign(ym, 'cat-card2-pay', amt(spec, 480));
        // Reserve Jul savings; exact Jul emergency amount is computed below to nail Dec Unassigned = $1,450!
        addAssign(ym, 'cat-trip', amt(spec, 3200));
      } else {
        addAssign(ym, 'cat-emergency', amt(spec, 650));
        addAssign(ym, 'cat-trip', amt(spec, 350));
      }
    }
  }

  // Compute exact Jul cat-emergency opening reserve so Dec 2026 Unassigned equals EXACTLY amt(spec, 1450)!
  const totalCashPool = openChecking + openSavings + openWallet + salaryCents * 6;
  const assignedSoFar = assignRows.reduce((acc, r) => acc + r.amount, 0);
  const targetDecUnassigned = amt(spec, 1450);
  const julEmergency = totalCashPool - assignedSoFar - targetDecUnassigned;
  if (julEmergency <= 0) {
    throw new Error(`Computed non-positive julEmergency (${julEmergency}) for ${lang}`);
  }
  addAssign('2026-07', 'cat-emergency', julEmergency);

  const insAssign = db.prepare('INSERT INTO assignments (month, category_id, amount) VALUES (?, ?, ?)');
  for (const r of assignRows) {
    insAssign.run(r.month, r.categoryId, r.amount);
  }

  const insTx = db.prepare('INSERT INTO transactions (id, position, account_id, transfer_account_id, date, data) VALUES (?, ?, ?, ?, ?, ?)');
  for (const t of txs) {
    insTx.run(t.id, t.pos, t.accountId, t.transferAccountId, t.date, JSON.stringify(t.data));
  }

  // 6 upcoming Scheduled bills & salary (all within 30 days of 2026-12-11, all matching real Budget categories!)
  const schedules = [
    {
      id: 'sched-streaming',
      nextDate: '2026-12-16',
      anchorDate: '2026-12-16',
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-streaming',
        date: '2026-12-16',
        accountId: 'acc-card',
        payee: p.streaming,
        memo: '',
        amount: -amt(spec, 22),
        status: 'uncleared',
        splits: [{ categoryId: 'cat-subs', amount: -amt(spec, 22) }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
    {
      id: 'sched-insurance',
      nextDate: '2026-12-15',
      anchorDate: '2026-12-15',
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-insurance',
        date: '2026-12-15',
        accountId: 'acc-checking',
        payee: p.insurance,
        memo: '',
        amount: -amt(spec, 135),
        status: 'uncleared',
        splits: [{ categoryId: 'cat-insurance', amount: -amt(spec, 135) }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
    {
      id: 'sched-internet',
      nextDate: '2027-01-05',
      anchorDate: '2027-01-05',
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-internet',
        date: '2027-01-05',
        accountId: 'acc-card',
        payee: p.internet,
        memo: '',
        amount: -amt(spec, 85),
        status: 'uncleared',
        splits: [{ categoryId: 'cat-internet', amount: -amt(spec, 85) }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
    {
      id: 'sched-salary',
      nextDate: '2027-01-01',
      anchorDate: '2027-01-01',
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-salary',
        date: '2027-01-01',
        accountId: 'acc-checking',
        payee: p.salary,
        memo: m.salary,
        amount: salaryCents,
        status: 'uncleared',
        splits: [{ categoryId: null, amount: salaryCents }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
    {
      id: 'sched-rent',
      nextDate: '2027-01-02',
      anchorDate: '2027-01-02',
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-rent',
        date: '2027-01-02',
        accountId: 'acc-checking',
        payee: p.rent,
        memo: '',
        amount: -amt(spec, 1650),
        status: 'uncleared',
        splits: [{ categoryId: 'cat-rent', amount: -amt(spec, 1650) }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
    {
      id: 'sched-utilities',
      nextDate: '2027-01-04',
      anchorDate: '2027-01-04',
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-utilities',
        date: '2027-01-04',
        accountId: 'acc-checking',
        payee: p.utilities,
        memo: '',
        amount: -amt(spec, 210),
        status: 'uncleared',
        splits: [{ categoryId: 'cat-utilities', amount: -amt(spec, 210) }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
  ];

  const extras = {
    dateFormat: spec.dateFormat,
    numberFormat: spec.numberFormat,
    expectedIncome: salaryCents,
    payday: 1,
    schedules,
  };
  db.prepare('INSERT INTO budget_extras (id, data) VALUES (1, ?)').run(JSON.stringify(extras));
  db.prepare('INSERT INTO sync_local_state (id, dirty, blocked, retired) VALUES (1, 0, 0, 0)').run();
  db.close();

  // --- 2. Build sms-inbox.sqlite3 + review.json (6 authentic localized Bank Messages!) ---
  const inbox = new DatabaseSync(inboxPath);
  inbox.exec(`
    PRAGMA user_version = 6;
    CREATE TABLE sources (budget TEXT NOT NULL, sender TEXT NOT NULL, sender_key TEXT NOT NULL, since INTEGER NOT NULL, PRIMARY KEY(budget,sender_key));
    CREATE TABLE messages (budget TEXT NOT NULL, id TEXT NOT NULL, sender TEXT NOT NULL, received INTEGER NOT NULL, body TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0, outcome TEXT, PRIMARY KEY(budget,id));
    CREATE INDEX inbox_pending ON messages(budget,done,received);
    CREATE TABLE sms_state (budget TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(budget,name));
    CREATE TABLE sms_templates (budget TEXT NOT NULL, id TEXT NOT NULL, sender_key TEXT NOT NULL, body TEXT NOT NULL, example TEXT NOT NULL, state TEXT NOT NULL, stats TEXT NOT NULL, first_seen INTEGER NOT NULL, last_seen INTEGER NOT NULL, PRIMARY KEY(budget,id));
    CREATE TABLE sms_payees (budget TEXT NOT NULL, sender_key TEXT NOT NULL, raw_key TEXT NOT NULL, raw TEXT NOT NULL, payee TEXT NOT NULL, category_id TEXT, seen INTEGER NOT NULL, mine INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(budget,sender_key,raw_key));
  `);

  const sinceMs = Date.parse('2026-12-01T00:00:00Z');
  inbox.prepare('INSERT INTO sources (budget, sender, sender_key, since) VALUES (?, ?, ?, ?)')
    .run(identity, spec.smsSender, spec.smsSender.toLowerCase(), sinceMs);

  // Corner Coffee has the newest timestamp so it appears at the very top of Review when expanded!
  // Rounded to a currency's coarse steps, the bakery's amount can equal a coffee already in the budget,
  // and Review would ask about a duplicate: it is dearer there.
  const bakery = [14.5, 11.8].some((usd) => amt(spec, usd) === amt(spec, 12.5)) ? 17.5 : 12.5;
  const pendingSpecs = [
    { id: 'sms:demo01', date: '2026-12-11', ts: '2026-12-11T12:18:00Z', payee: p.coffee1, accountId: 'acc-card', categoryId: 'cat-coffee', usd: 6.4 },
    { id: 'sms:demo02', date: '2026-12-11', ts: '2026-12-11T08:42:00Z', payee: p.bakery, accountId: 'acc-card', categoryId: 'cat-coffee', usd: bakery },
    { id: 'sms:demo03', date: '2026-12-10', ts: '2026-12-10T20:35:00Z', payee: p.dining2, accountId: 'acc-card', categoryId: 'cat-dining', usd: 46.0 },
    { id: 'sms:demo04', date: '2026-12-10', ts: '2026-12-10T18:15:00Z', payee: p.groceries1, accountId: 'acc-card', categoryId: 'cat-groceries', usd: 64.8 },
    { id: 'sms:demo05', date: '2026-12-09', ts: '2026-12-09T16:40:00Z', payee: p.bookshop, accountId: 'acc-card', categoryId: 'cat-fun', usd: 28.5 },
    { id: 'sms:demo06', date: '2026-12-09', ts: '2026-12-09T09:10:00Z', payee: p.transit, accountId: 'acc-checking', categoryId: 'cat-fun', usd: 24.0 },
  ];

  const insMsg = inbox.prepare('INSERT INTO messages (budget, id, sender, received, body, done) VALUES (?, ?, ?, ?, ?, 0)');
  const items = [];
  const ticked = {};
  pendingSpecs.forEach((s, i) => {
    const cents = -amt(spec, s.usd);
    const tpl = spec.smsTemplate || '{sender}: Card ••4821 purchase of {amount} {currency} at {payee} on {shortDate}.';
    const body = tpl
      .replace('{sender}', spec.smsSender)
      .replace('{amount}', formatSmsAmount(spec, cents))
      .replace('{currency}', spec.currency)
      .replace('{payee}', s.payee)
      .replace('{shortDate}', formatShortDate(spec, s.date));
    insMsg.run(identity, s.id, spec.smsSender, Date.parse(s.ts), body);
    items.push({
      sourceIds: [s.id],
      disposition: 'transaction',
      skip: null,
      note: s.payee,
      evidence: [{ sourceId: s.id, quote: body }],
      unsure: [],
      transaction: {
        date: s.date,
        amount: decStr(cents),
        currency: spec.currency,
        writtenAmount: decStr(Math.abs(cents)),
        payee: s.payee,
        memo: '',
        kind: 'expense',
        accountRef: null,
        otherRef: null,
        categoryId: s.categoryId,
        accountId: s.accountId,
        transferAccountId: null,
      },
    });
    ticked[String(i)] = true;
  });
  inbox.close();

  const reviewDraft = {
    v: 2,
    ids: pendingSpecs.map((s) => s.id),
    analysis: { items },
    ticked,
    dismissed: [],
    fresh: [],
    setup: {},
    decisions: {},
    mine: {},
  };
  fs.writeFileSync(reviewPath, JSON.stringify(reviewDraft), 'utf8');

  // Clean preferences: collapse Scheduled band atop Transactions & disable new-budget guide popups
  const prefsXml = [
    "<?xml version='1.0' encoding='utf-8' standalone='yes' ?>",
    '<map>',
    '    <boolean name="showUpcoming" value="false" />',
    '    <string name="guide.tips">off</string>',
    '</map>',
    '',
  ].join('\n');
  fs.writeFileSync(prefsPath, prefsXml, 'utf8');

  const reviewHash = crypto.createHash('sha256').update(identity).digest('hex').slice(0, 32);
  return { budgetPath, inboxPath, reviewPath, prefsPath, reviewHash };
}

/**
 * Seeds `pkg` (a suffixed test copy such as `app.urbudget.visual` when given). `prepare` may change
 * the built files before they are pushed (release-seed.mjs adds its records there).
 */
export function seedEmulator({ adbBin, serial, lang, pkg = PKG, prepare }) {
  const adb = (args, opts = {}) =>
    execFileSync(adbBin, serial ? ['-s', serial, ...args] : args, { stdio: 'pipe', ...opts });

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), `urbudget-seed-${lang}-`));
  try {
    const built = buildLocalizedDb(lang, tmpDir, { pkg });
    if (prepare) prepare(built);
    const { budgetPath, inboxPath, reviewPath, prefsPath, reviewHash } = built;

    adb(['shell', 'am', 'force-stop', pkg]);
    adb(['push', budgetPath, '/data/local/tmp/urbudget_budget.sqlite3']);
    adb(['push', inboxPath, '/data/local/tmp/urbudget_sms.sqlite3']);
    adb(['push', reviewPath, '/data/local/tmp/urbudget_review.json']);
    adb(['push', prefsPath, '/data/local/tmp/urbudget_prefs.xml']);

    const installCmd = [
      `rm -f ${BUDGET_REL}-wal ${BUDGET_REL}-shm databases/sms-inbox.sqlite3-journal databases/sms-inbox.sqlite3-wal databases/sms-inbox.sqlite3-shm`,
      `mkdir -p files/native/v2/budgets/${BUDGET_ID} databases no_backup/sms-reviews shared_prefs`,
      `cp /data/local/tmp/urbudget_budget.sqlite3 ${BUDGET_REL}`,
      `cp /data/local/tmp/urbudget_sms.sqlite3 databases/sms-inbox.sqlite3`,
      `cp /data/local/tmp/urbudget_review.json no_backup/sms-reviews/${reviewHash}.json`,
      `cp /data/local/tmp/urbudget_prefs.xml shared_prefs/native-preferences.xml`,
    ].join(' && ');
    adb(['shell', `run-as ${pkg} sh -c '${installCmd}'`]);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

/**
 * Lists the seeded budget as the open one. A budget file the app's library has never seen is offered
 * as recovered work, not opened, so the first seed on an install opens the app once and marks the
 * entry active. Later languages replace the file behind the same entry.
 */
export function registerBudget({ adbBin, serial, pkg = PKG }) {
  const adb = (args) => execFileSync(adbBin, serial ? ['-s', serial, ...args] : args, { stdio: 'pipe', maxBuffer: 32 * 1024 * 1024 });
  const wait = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
  adb(['shell', `am start -W -S -n ${pkg}/app.urbudget.nativeapp.MainActivity`]);
  wait(5000);
  adb(['shell', 'am', 'force-stop', pkg]);
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-library-'));
  try {
    const local = path.join(tmpDir, 'library.sqlite3');
    for (const ext of ['', '-wal']) {
      fs.writeFileSync(local + ext, adb(['exec-out', `run-as ${pkg} cat files/native/library.sqlite3${ext} 2>/dev/null`]));
    }
    const db = new DatabaseSync(local);
    db.exec("UPDATE local_budgets SET lifecycle='active', status=NULL, last_opened='2026-12-11T06:00:00Z'");
    db.exec('DELETE FROM sync_hints');
    db.prepare('UPDATE app_state SET current_id=?').run(BUDGET_ID);
    db.exec('PRAGMA wal_checkpoint(TRUNCATE)');
    db.close();
    adb(['push', local, '/data/local/tmp/urbudget_library.sqlite3']);
    adb(['shell', `run-as ${pkg} sh -c 'rm -f files/native/library.sqlite3-wal files/native/library.sqlite3-shm && cp /data/local/tmp/urbudget_library.sqlite3 files/native/library.sqlite3'`]);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

// CLI entrypoint for testing a single locale
if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'))) {
  const args = process.argv.slice(2);
  const getArg = (flag, fallback) => {
    const i = args.indexOf(flag);
    return i >= 0 ? args[i + 1] : fallback;
  };
  const lang = getArg('--lang', 'en');
  const serial = getArg('--serial', 'emulator-5554');
  const sdk = process.env.ANDROID_HOME || path.join(process.env.LOCALAPPDATA || '', 'Android', 'Sdk');
  const adbBin = fs.existsSync(path.join(sdk, 'platform-tools', 'adb.exe')) ? path.join(sdk, 'platform-tools', 'adb.exe') : 'adb';
  seedEmulator({ adbBin, serial, lang });
  console.log(`Seeded localized showcase budget + 6 pending Bank Messages for [${lang}] on ${serial}.`);
}
