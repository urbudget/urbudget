#!/usr/bin/env node
/**
 * Captures live, culturally localized Android screenshots across all 14 languages,
 * 4 Android device form factors, and all 6 Play Store screens in high-converting order:
 *   1-bank-messages.png  (Bank messages Review — top raw bank SMS expanded + balances)
 *   2-budget.png         (Budget tab, light — realistic Unassigned, amber Coffee + Guilt-Free Fun)
 *   3-track-spending.png (Transactions tab, light — Scheduled collapsed + relatable memos)
 *   4-accounts-dark.png  (Accounts tab, dark — 7 accounts + Net worth)
 *   5-reports.png        (Reports tab, light — 6-month downward spending trend & savings)
 *   6-scheduled.png      (Scheduled bills & salary — 6 upcoming local items + summary)
 *
 * Uses ONE cold start per language (`am start -S`), then warm intents (`onNewIntent`) and live
 * `wm size`/`wm density` resizing across all 4 device profiles (~30s per language for 24 screens).
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { LANGUAGES } from './captions.mjs';
import { SHOWCASE } from './showcase-data.mjs';
import { registerBudget, seedEmulator, PKG as DEFAULT_PKG } from './seed-android.mjs';

/** A button's words in this language, from the strings the app itself shows. */
function appWords(lang, key) {
  const strings = JSON.parse(fs.readFileSync(new URL(`../../shared/strings/${lang}.json`, import.meta.url), 'utf8'));
  return lang === 'en' ? strings[key].en : strings[key];
}

const DEVICE_PROFILES = {
  // A large phone, 480 dp wide: long words and amounts fit (Russian, Polish, Turkish), and the
  // category that needs money stands clear of the floating button.
  'android-phone': {
    size: '1080x2400',
    density: 360,
    width: 1080,
    reviewFallback: [540, 640],
    tabs: {
      budget: [140, 2236],
      transactions: [340, 2236],
      accounts: [540, 2236],
      reports: [740, 2236],
    },
  },
  'android-tablet-7': {
    size: '1200x1920',
    density: 240,
    width: 1200,
    reviewFallback: [674, 377],
    tabs: {
      budget: [70, 830],
      transactions: [70, 925],
      accounts: [70, 1020],
      reports: [70, 1115],
    },
  },
  'android-tablet-10': {
    size: '2560x1600',
    density: 320,
    width: 2560,
    // Wide enough for two panes: a category opens beside the budget and a transaction beside the list.
    twoPanes: true,
    reviewFallback: [1378, 506],
    tabs: {
      budget: [92, 625],
      transactions: [92, 745],
      accounts: [92, 865],
      reports: [92, 985],
    },
  },
  'android-fold': {
    size: '1812x2176',
    density: 374,
    width: 1812,
    reviewFallback: [1021, 586],
    tabs: {
      budget: [110, 880],
      transactions: [110, 1030],
      accounts: [110, 1180],
      reports: [110, 1330],
    },
  },
};

function findAdb() {
  const sdk = process.env.ANDROID_HOME || path.join(process.env.LOCALAPPDATA || '', 'Android', 'Sdk');
  const win = path.join(sdk, 'platform-tools', 'adb.exe');
  if (fs.existsSync(win)) return win;
  return 'adb';
}

function adb(adbBin, serial, args, opts = {}) {
  const full = serial ? ['-s', serial, ...args] : args;
  return execFileSync(adbBin, full, { stdio: 'pipe', maxBuffer: 32 * 1024 * 1024, ...opts });
}

function sleep(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

function captureScreen(adbBin, serial, outPath, minBytes = 135000) {
  // A stray Back can leave the app and bring another one forward: never take a picture of that.
  const front = adb(adbBin, serial, ['shell', 'dumpsys activity activities | grep -m1 topResumedActivity']).toString('utf8');
  if (!front.includes(` ${PKG}/`)) throw new Error(`${outPath}: another app is in front: ${front.trim()}`);
  let buf;
  for (let attempt = 0; attempt < 8; attempt++) {
    buf = adb(adbBin, serial, ['exec-out', 'screencap', '-p']);
    if (buf.length >= minBytes) break;
    sleep(1500);
  }
  if (buf.length < minBytes) {
    console.warn(`  [warn] ${outPath} still ${buf.length}B (< ${minBytes}B)`);
  }
  fs.writeFileSync(outPath, buf);
}

function tapTab(adbBin, serial, profile, tabName, rtl) {
  const [x, y] = profile.tabs[tabName];
  const tx = rtl ? profile.width - x : x;
  adb(adbBin, serial, ['shell', 'input', 'tap', String(tx), String(y)]);
}

function findTopmostNodeCenter(adbBin, serial, label) {
  try {
    adb(adbBin, serial, ['shell', 'uiautomator', 'dump', '/sdcard/ui.xml']);
    const xml = adb(adbBin, serial, ['exec-out', 'cat', '/sdcard/ui.xml']).toString('utf8');
    // The dump is XML: an "&" in the words is written out.
    const escaped = label.replace(/&/g, '&amp;').replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const reA = new RegExp(`text="${escaped}"[^>]*bounds="\\[(\\d+),(\\d+)\\]\\[(\\d+),(\\d+)\\]"`, 'g');
    const reB = new RegExp(`bounds="\\[(\\d+),(\\d+)\\]\\[(\\d+),(\\d+)\\]"[^>]*text="${escaped}"`, 'g');
    const matches = [...xml.matchAll(reA), ...xml.matchAll(reB)];
    if (matches.length === 0) return null;
    matches.sort((a, b) => Number(a[2]) - Number(b[2]));
    const best = matches[0];
    return [
      Math.round((Number(best[1]) + Number(best[3])) / 2),
      Math.round((Number(best[2]) + Number(best[4])) / 2),
    ];
  } catch {
    return null;
  }
}

function waitAndTapNode(adbBin, serial, label, maxAttempts = 8, delayMs = 1000) {
  for (let i = 0; i < maxAttempts; i++) {
    const pt = findTopmostNodeCenter(adbBin, serial, label);
    if (pt) {
      adb(adbBin, serial, ['shell', 'input', 'tap', String(pt[0]), String(pt[1])]);
      return true;
    }
    sleep(delayMs);
  }
  return false;
}

const args = process.argv.slice(2);
const getArg = (flag, fallback) => {
  const i = args.indexOf(flag);
  return i >= 0 ? args[i + 1] : fallback;
};

const PKG = getArg('--pkg', DEFAULT_PKG);
const deviceArg = getArg('--device', 'android-phone');
const langsArg = getArg('--langs', 'all');
const serial = getArg('--serial', '');
const outRoot = getArg('--out', 'scripts/screenshots/raw');
const skipResize = args.includes('--no-resize');
const skipSeed = args.includes('--no-seed');

const devices = deviceArg === 'all' ? Object.keys(DEVICE_PROFILES) : deviceArg.split(',');
for (const d of devices) {
  if (!DEVICE_PROFILES[d]) {
    console.error(`Unknown device: ${d}. Choose one of: ${Object.keys(DEVICE_PROFILES).join(', ')}`);
    process.exit(2);
  }
}

const langs = langsArg === 'all' ? LANGUAGES : langsArg.split(',');
const adbBin = findAdb();

if (serial) {
  adb(adbBin, serial, ['wait-for-device']);
}
const devicesOut = adb(adbBin, '', ['devices']).toString('utf8');
if (!/\tdevice\b/.test(devicesOut)) {
  console.error('No online Android emulator/device found.\n', devicesOut);
  process.exit(1);
}

try {
  // Ensure SMS permissions are granted on the emulator so Bank messages Review opens cleanly
  try {
    adb(adbBin, serial, ['shell', 'pm', 'grant', PKG, 'android.permission.READ_SMS']);
    adb(adbBin, serial, ['shell', 'pm', 'grant', PKG, 'android.permission.RECEIVE_SMS']);
  } catch {
    // ignore if already granted
  }

  for (const lang of langs) {
    const rtl = lang === 'ar';
    if (!skipSeed) {
      console.log(`Seeding localized showcase data [${lang}]...`);
      seedEmulator({ adbBin, serial, lang, pkg: PKG });
      if (lang === langs[0]) registerBudget({ adbBin, serial, pkg: PKG });
    }
    adb(adbBin, serial, ['shell', 'cmd', 'locale', 'set-app-locales', PKG, '--locales', lang]);
    adb(adbBin, serial, ['shell', 'cmd', 'uimode', 'night', 'no']);

    // Set initial display profile BEFORE the single cold start for this language
    const firstProfile = DEVICE_PROFILES[devices[0]];
    if (!skipResize) {
      adb(adbBin, serial, ['shell', 'wm', 'size', firstProfile.size]);
      adb(adbBin, serial, ['shell', 'wm', 'density', String(firstProfile.density)]);
      sleep(700);
    }

    // Single cold start per language (liburbudget_android.so + Rust engine loads once!)
    adb(adbBin, serial, ['shell', `am start -W -S -n ${PKG}/app.urbudget.nativeapp.MainActivity`]);
    sleep(8500);

    for (let di = 0; di < devices.length; di++) {
      const device = devices[di];
      const profile = DEVICE_PROFILES[device];
      console.log(`Capturing ${lang} on ${device} (6 screens)...`);

      if (di > 0) {
        // Exit Bank messages Review -> return cleanly to Budget tab before resizing
        adb(adbBin, serial, ['shell', 'input', 'keyevent', '4']);
        sleep(400);
        adb(adbBin, serial, ['shell', 'input', 'keyevent', '4']);
        sleep(400);
        if (!skipResize) {
          adb(adbBin, serial, ['shell', 'wm', 'size', profile.size]);
          adb(adbBin, serial, ['shell', 'wm', 'density', String(profile.density)]);
          sleep(1100);
        }
        tapTab(adbBin, serial, profile, 'budget', rtl);
        sleep(900);
      }

      const dir = path.join(outRoot, device, lang);
      fs.mkdirSync(dir, { recursive: true });

      // 2. Budget (light)
      adb(adbBin, serial, ['shell', 'cmd', 'uimode', 'night', 'no']);
      const budgetPath = path.join(dir, '2-budget.png');
      if (profile.twoPanes) {
        waitAndTapNode(adbBin, serial, SHOWCASE[lang].categories.utilities, 6, 700);
        sleep(1300);
      }
      captureScreen(adbBin, serial, budgetPath, 155000);

      // 3. Transactions (light — Scheduled band starts collapsed via native-preferences.xml)
      tapTab(adbBin, serial, profile, 'transactions', rtl);
      sleep(900);
      if (profile.twoPanes) {
        waitAndTapNode(adbBin, serial, SHOWCASE[lang].payees.coffee2, 6, 700);
        sleep(1300);
      }
      captureScreen(adbBin, serial, path.join(dir, '3-track-spending.png'), 140000);

      // 5. Reports (light — downward spending trend)
      tapTab(adbBin, serial, profile, 'reports', rtl);
      sleep(1000);
      captureScreen(adbBin, serial, path.join(dir, '5-reports.png'), 130000);

      // 4. Accounts (dark — visual contrast break)
      tapTab(adbBin, serial, profile, 'accounts', rtl);
      adb(adbBin, serial, ['shell', 'cmd', 'uimode', 'night', 'yes']);
      sleep(1000);
      captureScreen(adbBin, serial, path.join(dir, '4-accounts-dark.png'), 125000);
      adb(adbBin, serial, ['shell', 'cmd', 'uimode', 'night', 'no']);
      sleep(500);
      // Return to Budget tab so lastTab = Budget when exiting Bank messages before the next device profile
      tapTab(adbBin, serial, profile, 'budget', rtl);
      sleep(700);
      // If the initial cold-start Budget capture was undersized, recapture it now while the app is warm!
      if (fs.statSync(budgetPath).size < 155000) {
        captureScreen(adbBin, serial, budgetPath, 155000);
      }

      // 6. Scheduled (light — warm intent via onNewIntent, zero cold start!)
      adb(adbBin, serial, ['shell', `am start -n ${PKG}/app.urbudget.nativeapp.MainActivity --es app.urbudget.page 'Scheduled'`]);
      sleep(1200);
      captureScreen(adbBin, serial, path.join(dir, '6-scheduled.png'), 135000);

      // 1. Bank messages Review (light — warm intent, wait for Review chip, then expand topmost raw bank SMS!)
      adb(adbBin, serial, ['shell', `am start -n ${PKG}/app.urbudget.nativeapp.MainActivity --es app.urbudget.page 'Bank messages'`]);
      sleep(1400);
      const reviewLabel = appWords(lang, 'common_review');
      const foundReview = waitAndTapNode(adbBin, serial, reviewLabel, 8, 900);
      if (!foundReview) {
        const [fx, fy] = profile.reviewFallback;
        const tx = rtl && profile.width > 1100 ? profile.width - fx : fx;
        adb(adbBin, serial, ['shell', 'input', 'tap', String(tx), String(fy)]);
      }
      sleep(1100);
      const showLabel = appWords(lang, 'sms_show_message');
      const foundShow = waitAndTapNode(adbBin, serial, showLabel, 5, 700);
      if (!foundShow) {
        console.warn(`  [warn] Could not find "${showLabel}" chip for [${lang}] on ${device}`);
      }
      sleep(650);
      captureScreen(adbBin, serial, path.join(dir, '1-bank-messages.png'), 135000);
    }
    console.log(`Finished [${lang}] across ${devices.length} device profile(s).`);
  }
} finally {
  if (!skipResize) {
    try {
      adb(adbBin, serial, ['shell', 'cmd', 'uimode', 'night', 'no']);
      adb(adbBin, serial, ['shell', 'wm', 'size', 'reset']);
      adb(adbBin, serial, ['shell', 'wm', 'density', 'reset']);
    } catch {
      // ignore cleanup
    }
  }
}
