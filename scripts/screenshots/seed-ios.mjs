#!/usr/bin/env node
/**
 * Generates culturally localized, mathematically consistent UrBudget portable JSON backups
 * (`schemaVersion: 2`) AND matching bank-statement CSV files for all 14 languages, anchored
 * dynamically to today's date (or `--today YYYY-MM-DD`) so iOS Simulator screenshots always
 * open on the current month with zero future cleared transactions and exact 30-day schedules.
 *
 * Uses the exact same showcase dataset as Android (`showcase-data.mjs`) so Android & iOS
 * store listings stay 100% consistent in numbers, witty memos, amber Coffee envelope,
 * Guilt-Free Fun category, downward 6-month spending trend, and 7 dark-mode accounts.
 */
import fs from 'node:fs';
import path from 'node:path';
import { SHOWCASE } from './showcase-data.mjs';
import { LANGUAGES } from './captions.mjs';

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

function isoDate(d) {
  const y = d.getUTCFullYear();
  const m = String(d.getUTCMonth() + 1).padStart(2, '0');
  const day = String(d.getUTCDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

function addDays(baseDate, delta) {
  const d = new Date(Date.UTC(baseDate.getUTCFullYear(), baseDate.getUTCMonth(), baseDate.getUTCDate() + delta));
  return isoDate(d);
}

function ymString(year, monthIndex0) {
  const d = new Date(Date.UTC(year, monthIndex0, 1));
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, '0')}`;
}

function dayInMonth(ym, day) {
  const [y, m] = ym.split('-').map(Number);
  const last = new Date(Date.UTC(y, m, 0)).getUTCDate();
  const clamped = Math.max(1, Math.min(last, day));
  return `${ym}-${String(clamped).padStart(2, '0')}`;
}

function csvEscape(v) {
  const s = String(v ?? '');
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/**
 * Builds both the portable UrBudget JSON backup (`budget`) and a 6-row localized bank CSV
 * (`csv`) that imports straight into iOS BankFileImportView's Review stage with auto-categories.
 */
export function buildLocalizedIosSeed(lang, { today } = {}) {
  const spec = SHOWCASE[lang] ?? SHOWCASE.en;
  // Today where the simulator is, not in UTC: they differ around midnight.
  const local = new Date();
  const now = today ? new Date(`${today}T12:00:00Z`) : new Date(Date.UTC(local.getFullYear(), local.getMonth(), local.getDate(), 12));
  const todayUtc = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
  const todayIso = isoDate(todayUtc);
  const curYear = todayUtc.getUTCFullYear();
  const curMonth0 = todayUtc.getUTCMonth();
  const curDay = todayUtc.getUTCDate();

  // Build 6 consecutive months ending in the current month (5 past full months + current month)
  const months = [];
  for (let offset = -5; offset <= 0; offset++) {
    months.push(ymString(curYear, curMonth0 + offset));
  }
  const firstYm = months[0];
  const currentYm = months[5];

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

  const p = spec.payees;
  const m = spec.memos;
  const transactions = [];
  const pushTx = ({ id, date, accountId, payee, memo = '', amount, categoryId = null, status, transferAccountId = null }) => {
    const resolvedStatus = status ?? (date.startsWith(currentYm) ? 'cleared' : 'reconciled');
    transactions.push({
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
    });
  };

  // Same improving 6-month spending story as Android (Month 2 peak -> steady decline through current month!)
  const pastProfiles = [
    { util: 220, groc: [185, 175, 190, 170], cof: [22, 18, 16], fun: [145, 115], din: [130, 155, 140], subs: 55, cardPay: 1450 },
    { util: 245, groc: [195, 190, 205, 185], cof: [24, 21, 19], fun: [215, 175], din: [175, 195, 180], subs: 55, cardPay: 1750 },
    { util: 205, groc: [170, 165, 165, 155], cof: [18, 15, 14], fun: [120, 85],  din: [115, 130, 110], subs: 55, cardPay: 1280 },
    { util: 198, groc: [160, 150, 155, 140], cof: [15, 13, 12], fun: [95, 65],   din: [95, 105, 85],   subs: 55, cardPay: 1120 },
    { util: 195, groc: [145, 140, 145, 130], cof: [14, 11, 10], fun: [80, 55],   din: [82, 88, 70],    subs: 55, cardPay: 990 },
  ];

  const salaryCents = amt(spec, 5400);
  const rentCents = amt(spec, 1650);
  const assignments = [];
  const addAssign = (month, categoryId, amount) => {
    assignments.push({ month, categoryId, amount });
  };

  // Helper so current-month cleared dates never exceed todayIso (even on the 1st-5th of a month!)
  const recentDay = (daysAgo) => {
    const candidate = addDays(todayUtc, -daysAgo);
    return candidate.startsWith(currentYm) ? candidate : `${currentYm}-01`;
  };

  months.forEach((ym, idx) => {
    const isCur = idx === 5;

    // Salary on the 1st of every month
    pushTx({
      id: `tx-sal-${ym}`,
      date: `${ym}-01`,
      accountId: 'acc-checking',
      payee: p.salary,
      memo: m.salary,
      amount: salaryCents,
      categoryId: null,
    });

    // Monthly rent on the 1st/2nd
    pushTx({
      id: `tx-rent-${ym}`,
      date: isCur ? dayInMonth(ym, Math.min(2, curDay)) : `${ym}-02`,
      accountId: 'acc-checking',
      payee: p.rent,
      memo: isCur ? m.rent : '',
      amount: -rentCents,
      categoryId: 'cat-rent',
    });

    if (isCur) {
      // Current month's transactions (chronological up to today, tasteful relatable memos at top!)
      pushTx({
        id: `tx-util-${ym}`,
        date: recentDay(7),
        accountId: 'acc-checking',
        payee: p.utilities,
        memo: m.utilities,
        amount: -amt(spec, 198),
        categoryId: 'cat-utilities',
      });
      pushTx({
        id: `tx-groc1-${ym}`,
        date: recentDay(6),
        accountId: 'acc-card',
        payee: p.groceries1,
        memo: m.groceriesRegular,
        amount: -amt(spec, 168),
        categoryId: 'cat-groceries',
      });
      pushTx({
        id: `tx-cof1-${ym}`,
        date: recentDay(4),
        accountId: 'acc-card',
        payee: p.coffee1,
        memo: m.coffeeRegular,
        amount: -amt(spec, 14.5),
        categoryId: 'cat-coffee',
      });
      pushTx({
        id: `tx-din1-${ym}`,
        date: recentDay(3),
        accountId: 'acc-card',
        payee: p.dining1,
        memo: m.diningFun,
        amount: -amt(spec, 84),
        categoryId: 'cat-dining',
      });
      pushTx({
        id: `tx-fun1-${ym}`,
        date: recentDay(2),
        accountId: 'acc-card',
        payee: p.bookshop,
        memo: m.funBuy,
        amount: -amt(spec, 34),
        categoryId: 'cat-fun',
      });
      pushTx({
        id: `tx-groc2-${ym}`,
        date: recentDay(1),
        accountId: 'acc-card',
        payee: p.groceries2,
        memo: m.groceriesFun,
        amount: -amt(spec, 142),
        categoryId: 'cat-groceries',
      });
      pushTx({
        id: `tx-cof2-${ym}`,
        date: todayIso,
        accountId: 'acc-card',
        payee: p.coffee2,
        memo: m.coffeeFun,
        amount: -amt(spec, 11.8),
        categoryId: 'cat-coffee',
      });

      // Current month assignments: all green except Coffee & Cafés (amber: $75 assigned vs $120 target!)
      addAssign(ym, 'cat-card-pay', amt(spec, 320));
      addAssign(ym, 'cat-rent', rentCents);
      addAssign(ym, 'cat-utilities', amt(spec, 210));
      addAssign(ym, 'cat-internet', amt(spec, 85));
      addAssign(ym, 'cat-insurance', amt(spec, 135));
      addAssign(ym, 'cat-groceries', amt(spec, 620));
      addAssign(ym, 'cat-coffee', amt(spec, 75));
      addAssign(ym, 'cat-fun', amt(spec, 180));
      addAssign(ym, 'cat-dining', amt(spec, 280));
      addAssign(ym, 'cat-subs', amt(spec, 55));
      addAssign(ym, 'cat-emergency', amt(spec, 500));
      addAssign(ym, 'cat-trip', amt(spec, 350));
    } else {
      const mp = pastProfiles[idx];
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

      pushTx({
        id: `tx-cardpay-${ym}`,
        date: dayInMonth(ym, 27),
        accountId: 'acc-checking',
        transferAccountId: 'acc-card',
        payee: '',
        amount: -amt(spec, mp.cardPay),
      });
      pushTx({
        id: `tx-savxfer-${ym}`,
        date: dayInMonth(ym, 28),
        accountId: 'acc-checking',
        transferAccountId: 'acc-savings',
        payee: '',
        amount: -amt(spec, 900),
      });
      pushTx({
        id: `tx-inv-${ym}`,
        date: dayInMonth(ym, 28),
        accountId: 'acc-invest',
        payee: spec.accounts.invest,
        amount: amt(spec, 600),
        categoryId: null,
      });

      addAssign(ym, 'cat-rent', rentCents);
      addAssign(ym, 'cat-utilities', Math.max(amt(spec, 210), spend['cat-utilities']));
      addAssign(ym, 'cat-internet', spend['cat-internet']);
      addAssign(ym, 'cat-insurance', spend['cat-insurance']);
      addAssign(ym, 'cat-groceries', Math.max(amt(spec, 620), spend['cat-groceries']));
      addAssign(ym, 'cat-coffee', spend['cat-coffee']);
      addAssign(ym, 'cat-fun', spend['cat-fun']);
      addAssign(ym, 'cat-dining', spend['cat-dining']);
      addAssign(ym, 'cat-subs', spend['cat-subs']);

      if (idx === 0) {
        addAssign(ym, 'cat-card2-pay', amt(spec, 480));
        addAssign(ym, 'cat-trip', amt(spec, 3200));
      } else {
        addAssign(ym, 'cat-emergency', amt(spec, 650));
        addAssign(ym, 'cat-trip', amt(spec, 350));
      }
    }
  });

  // Compute exact first-month emergency reserve so current month Unassigned == amt(spec, 1450)!
  const totalCashPool = openChecking + openSavings + openWallet + salaryCents * 6;
  const assignedSoFar = assignments.reduce((acc, r) => acc + r.amount, 0);
  const targetUnassigned = amt(spec, 1450);
  const firstEmergency = totalCashPool - assignedSoFar - targetUnassigned;
  if (firstEmergency <= 0) {
    throw new Error(`Computed non-positive firstEmergency (${firstEmergency}) for ${lang}`);
  }
  addAssign(firstYm, 'cat-emergency', firstEmergency);

  // 6 upcoming Scheduled bills & salary: each on the day of the month its past payments were made,
  // the next one after today (so always within the coming month).
  const nextOn = (day) => {
    const thisMonth = dayInMonth(currentYm, day);
    return thisMonth > todayIso ? thisMonth : dayInMonth(ymString(curYear, curMonth0 + 1), day);
  };
  const schedDates = [16, 15, 5, 1, 2, 4].map(nextOn);
  const schedules = [
    {
      id: 'sched-streaming',
      nextDate: schedDates[0],
      anchorDate: schedDates[0],
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-streaming',
        date: schedDates[0],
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
      nextDate: schedDates[1],
      anchorDate: schedDates[1],
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-insurance',
        date: schedDates[1],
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
      nextDate: schedDates[2],
      anchorDate: schedDates[2],
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-internet',
        date: schedDates[2],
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
      nextDate: schedDates[3],
      anchorDate: schedDates[3],
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-salary',
        date: schedDates[3],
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
      nextDate: schedDates[4],
      anchorDate: schedDates[4],
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-rent',
        date: schedDates[4],
        accountId: 'acc-checking',
        payee: p.rent,
        memo: '',
        amount: -rentCents,
        status: 'uncleared',
        splits: [{ categoryId: 'cat-rent', amount: -rentCents }],
        transferAccountId: null,
        transferStatus: null,
      },
    },
    {
      id: 'sched-utilities',
      nextDate: schedDates[5],
      anchorDate: schedDates[5],
      frequency: 'monthly',
      paused: false,
      transaction: {
        id: 'sched-tx-utilities',
        date: schedDates[5],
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

  // Payee rules so importing the localized bank CSV auto-categorizes every single row in Review import!
  const csvSpecs = [
    { daysAgo: 0, payee: p.bakery, categoryId: 'cat-coffee', usd: 12.5 },
    { daysAgo: 0, payee: p.coffee1, categoryId: 'cat-coffee', usd: 6.4 },
    { daysAgo: 1, payee: p.groceries1, categoryId: 'cat-groceries', usd: 64.8 },
    { daysAgo: 1, payee: p.dining2, categoryId: 'cat-dining', usd: 46.0 },
    { daysAgo: 2, payee: p.bookshop, categoryId: 'cat-fun', usd: 28.5 },
    { daysAgo: 2, payee: p.transit, categoryId: 'cat-fun', usd: 24.0 },
  ];

  const payeeRules = csvSpecs.map((row, idx) => ({
    id: `rule-ios-${idx + 1}`,
    match: row.payee.toLowerCase(),
    payee: row.payee,
    categoryId: row.categoryId,
  }));

  const budget = {
    schemaVersion: 2,
    name: spec.budgetName,
    currency: spec.currency,
    dateFormat: spec.dateFormat,
    numberFormat: spec.numberFormat,
    expectedIncome: salaryCents,
    payday: 1,
    accounts,
    categories,
    transactions,
    assignments,
    schedules,
    payeeRules,
  };

  // Unambiguous ISO-date CSV statement -> BankFileImportView jumps straight to Review import!
  const csvLines = ['Date,Payee,Amount'];
  for (const row of csvSpecs) {
    const d = addDays(todayUtc, -row.daysAgo);
    const cents = -amt(spec, row.usd);
    csvLines.push([csvEscape(d), csvEscape(row.payee), csvEscape(decStr(cents))].join(','));
  }
  const csv = `${csvLines.join('\n')}\n`;

  return { budget, csv, todayIso, currentYm };
}

// CLI entrypoint to generate JSON + CSV files for one or all languages
if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'))) {
  const args = process.argv.slice(2);
  const getArg = (flag, fallback) => {
    const i = args.indexOf(flag);
    return i >= 0 ? args[i + 1] : fallback;
  };
  const langsArg = getArg('--langs', 'all');
  const outDir = getArg('--out', 'scripts/screenshots/raw/ios-seeds');
  const today = getArg('--today', undefined);

  const langs = langsArg === 'all' ? LANGUAGES : langsArg.split(',');
  fs.mkdirSync(outDir, { recursive: true });
  for (const lang of langs) {
    const { budget, csv, todayIso } = buildLocalizedIosSeed(lang, { today });
    fs.writeFileSync(path.join(outDir, `showcase-${lang}.json`), JSON.stringify(budget, null, 2), 'utf8');
    fs.writeFileSync(path.join(outDir, `statement-${lang}.csv`), csv, 'utf8');
    console.log(`Generated iOS seed [${lang}] (${budget.currency}, today=${todayIso})`);
  }
}
