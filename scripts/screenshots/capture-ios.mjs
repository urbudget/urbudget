#!/usr/bin/env node
/**
 * Full 6-slide, 14-language iOS Simulator screenshot orchestrator for macOS.
 *
 * Captures live, culturally localized App Store screenshots across:
 *   - ios-iphone-69                  (iPhone 6.9" — iPhone 16/17 Pro Max)
 *   - ios-iphone-duo-outer           (iPhone Duo — Folded outer cover display)
 *   - ios-iphone-duo-inner           (iPhone Duo — Unfolded inner portrait, dual-pane Budget)
 *   - ios-iphone-duo-inner-landscape (iPhone Duo — Unfolded inner landscape, dual-pane Budget)
 *   - ios-ipad-13                    (iPad Pro 13" — Portrait)
 *   - ios-ipad-13-landscape          (iPad Pro 13" — Landscape, dual-pane Budget)
 *
 * Captures all 6 App Store slides per device & language:
 *   1-budget.png          (Envelope Budget — realistic Unassigned, amber Coffee + Guilt-Free Fun)
 *   2-bank-import.png     (Live CSV Bank Statement Review — 6 rows auto-categorized, zero bank login)
 *   3-track-spending.png  (Transactions — Scheduled collapsed + tasteful relatable memos)
 *   4-accounts-dark.png   (Dark Mode Accounts & Net Worth — 7 accounts, carousel contrast break)
 *   5-reports.png         (Reports — 6-month downward spending trend & growing Net Worth)
 *   6-scheduled.png       (Scheduled — 6 upcoming bills & salary within 30 days)
 *
 * Usage (on macOS with Xcode installed):
 *   node scripts/screenshots/capture-ios.mjs --device all --langs all
 *   node scripts/screenshots/capture-ios.mjs --device ios-iphone-69 --langs en,ar,ko --skip-build
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { LANGUAGES } from './captions.mjs';
import { SHOWCASE } from './showcase-data.mjs';
import { buildLocalizedIosSeed } from './seed-ios.mjs';

// The bundle identifier is read from the built app: a Debug build is app.urbudget.native.
let APP_BUNDLE = 'app.urbudget';

const APPLE_LOCALES = {
  en: 'en_US',
  ar: 'ar_SA',
  es: 'es_ES',
  de: 'de_DE',
  fr: 'fr_FR',
  'pt-BR': 'pt_BR',
  ja: 'ja_JP',
  ko: 'ko_KR',
  it: 'it_IT',
  tr: 'tr_TR',
  pl: 'pl_PL',
  ru: 'ru_RU',
  'zh-Hant': 'zh_Hant_TW',
  'zh-Hans': 'zh_Hans_CN',
};

const TARGET_SPECS = {
  'ios-iphone-69': {
    patterns: ['iPhone 17 Pro Max', 'iPhone 16 Pro Max', 'iPhone 15 Pro Max', 'Pro Max'],
    orientation: 'portrait',
    fold: null,
    wideDualPane: false,
  },
  'ios-iphone-duo-outer': {
    patterns: ['iPhone Duo', 'iPhone Fold', 'Duo'],
    orientation: 'portrait',
    fold: 'closed',
    wideDualPane: false,
  },
  'ios-iphone-duo-inner': {
    patterns: ['iPhone Duo', 'iPhone Fold', 'Duo'],
    orientation: 'portrait',
    fold: 'open',
    // The Duo shows a category's details as a sheet over the budget, not beside it.
    wideDualPane: false,
  },
  'ios-iphone-duo-inner-landscape': {
    patterns: ['iPhone Duo', 'iPhone Fold', 'Duo'],
    orientation: 'landscape',
    fold: 'open',
    // The Duo shows a category's details as a sheet over the budget, not beside it.
    wideDualPane: false,
    transactionPane: true,
  },
  'ios-ipad-13': {
    patterns: ['iPad Pro 13-inch (M5)', 'iPad Pro 13-inch (M4)', 'iPad Pro 13-inch', 'iPad Pro (12.9-inch)'],
    orientation: 'portrait',
    fold: null,
    wideDualPane: true,
    transactionPane: true,
    // Seven accounts fill a third of an iPad: the net worth page, one tap away, fills it all.
    accountsPage: 'networth',
  },
  'ios-ipad-13-landscape': {
    patterns: ['iPad Pro 13-inch (M5)', 'iPad Pro 13-inch (M4)', 'iPad Pro 13-inch', 'iPad Pro (12.9-inch)'],
    orientation: 'landscape',
    fold: null,
    wideDualPane: true,
    transactionPane: true,
    // Seven accounts fill a third of an iPad: the net worth page, one tap away, fills it all.
    accountsPage: 'networth',
  },
};

function run(bin, args, opts = {}) {
  return execFileSync(bin, args, { stdio: 'pipe', maxBuffer: 32 * 1024 * 1024, ...opts });
}

function simctl(args, opts = {}) {
  return run('xcrun', ['simctl', ...args], opts);
}

function sleep(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

function listAvailableSimulators() {
  const raw = simctl(['list', 'devices', 'available', '-j']).toString('utf8');
  const parsed = JSON.parse(raw);
  const all = [];
  for (const [runtime, devs] of Object.entries(parsed.devices || {})) {
    if (!runtime.includes('iOS')) continue;
    for (const d of devs) {
      if (d.isAvailable) all.push({ ...d, runtime });
    }
  }
  return all;
}

function findSimulator(sims, patterns, explicitName = '') {
  const checks = explicitName ? [explicitName, ...patterns] : patterns;
  for (const pat of checks) {
    const exact = sims.find((s) => s.name === pat);
    if (exact) return exact;
    const partial = sims.find((s) => s.name.toLowerCase().includes(pat.toLowerCase()));
    if (partial) return partial;
  }
  return null;
}

function setSimulatorOrientation(orientation) {
  // Uses Simulator.app menu via AppleScript (best-effort; requires macOS Simulator GUI open)
  const menuItem = orientation === 'landscape' ? 'Landscape Left' : 'Portrait';
  try {
    run('open', ['-a', 'Simulator']);
    sleep(600);
    run('osascript', [
      '-e', 'tell application "Simulator" to activate',
      '-e', `tell application "System Events" to tell process "Simulator" to click menu item "${menuItem}" of menu 1 of menu item "Orientation" of menu 1 of menu bar item "Device" of menu bar 1`,
    ]);
    sleep(900);
  } catch {
    console.warn(`  [note] Could not set Simulator orientation to ${menuItem} automatically (check macOS Automation permission if needed).`);
  }
}

function setDuoPosture(udid, posture) {
  // Supports Xcode 27.1+ simctl posture control (falls back gracefully to Simulator Device menu)
  const simctlPosture = posture === 'closed' ? 'folded' : 'unfolded';
  try {
    simctl(['ui', udid, 'posture', simctlPosture]);
    sleep(800);
    return;
  } catch {
    // Fallback to Simulator menu item on Xcode builds that expose Fold/Unfold via menu
  }
  const menuLabel = posture === 'closed' ? 'Fold' : 'Unfold';
  try {
    run('open', ['-a', 'Simulator']);
    sleep(500);
    run('osascript', [
      '-e', 'tell application "Simulator" to activate',
      '-e', `tell application "System Events" to tell process "Simulator" to click menu item "${menuLabel}" of menu 1 of menu bar item "Device" of menu bar 1`,
    ]);
    sleep(900);
  } catch {
    console.warn(`  [note] Could not toggle Duo posture (${posture}) via simctl or menu; ensure Simulator is ${simctlPosture}.`);
  }
}

function readPngDimensions(filePath) {
  const buf = fs.readFileSync(filePath);
  if (buf.length < 24) return { width: 0, height: 0, size: buf.length };
  return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20), size: buf.length };
}

/**
 * The screen to capture. An iPhone Duo has two built-in (class 0) displays, the smaller lit when it
 * is folded and the larger when it is open, and `simctl io screenshot` takes whichever the simulator
 * started with: name the one in use. Null, for every other device, leaves simctl's own choice.
 */
function displayFor(udid, fold) {
  if (!fold) return null;
  const text = simctl(['io', udid, 'enumerate']).toString('utf8');
  const screens = text.split(/\n(?=Port:)/).map((port) => ({
    uuid: (port.match(/UUID: ([0-9A-F-]{36})/) || [])[1],
    builtIn: /Display class: 0/.test(port),
    width: Number((port.match(/Default width: (\d+)/) || [])[1] || 0),
    height: Number((port.match(/Default height: (\d+)/) || [])[1] || 0),
  })).filter((s) => s.uuid && s.builtIn && s.width);
  if (screens.length < 2) return null;
  screens.sort((a, b) => a.width * a.height - b.width * b.height);
  return (fold === 'closed' ? screens[0] : screens[screens.length - 1]).uuid;
}

let captureDisplay = null;

function captureShot(udid, outPath, minBytes = 80000) {
  // Two pictures the same in a row: nothing is loading or sliding any more.
  let before = null;
  for (let attempt = 0; attempt < 12; attempt++) {
    simctl(['io', udid, 'screenshot', '--type=png', ...(captureDisplay ? [`--display=${captureDisplay}`] : []), outPath]);
    const now = fs.readFileSync(outPath);
    if (now.length >= minBytes && before?.equals(now)) break;
    before = now;
    sleep(400);
  }
  return readPngDimensions(outPath);
}

function launchApp(udid, args) {
  try {
    simctl(['terminate', udid, APP_BUNDLE]);
  } catch {
    // app wasn't running
  }
  sleep(350);
  simctl(['launch', udid, APP_BUNDLE, ...args]);
}

/** Taps in the running app and takes the picture, through the XCUITest runner (ios-driver/Driver/DriverTests.swift). */
function tapInApp(udid, steps, shot, landscape, minBytes) {
  const plan = path.join(os.tmpdir(), `urbudget-taps-${udid}.json`);
  fs.writeFileSync(plan, JSON.stringify({ bundleId: APP_BUNDLE, attach: true, log: `${plan}.log`, scenes: [{ name: 'taps', settle: 0.2, steps, shot: path.resolve(shot) }] }));
  try {
    execFileSync('xcodebuild', ['test-without-building', '-xctestrun', driver, '-destination', `id=${udid}`], { stdio: 'pipe', maxBuffer: 64 * 1024 * 1024, env: { ...process.env, TEST_RUNNER_VISUAL_PLAN: plan } });
  } catch { /* the log says what happened */ }
  if (!/ ok taps/.test(fs.existsSync(`${plan}.log`) ? fs.readFileSync(`${plan}.log`, 'utf8') : '')) console.warn('  [warn] the tap helper did not finish its steps');
  // On a foldable XCUITest photographs the unlit screen; the app is still open, so take the lit one.
  if (captureDisplay) return captureShot(udid, shot, minBytes);
  // XCUITest hands over a turned iPad's screen unturned (a quarter turn left, as the README asks for).
  const { width, height } = readPngDimensions(shot);
  if (landscape && height > width) run('sips', ['-r', '270', path.resolve(shot)]);
  return readPngDimensions(shot);
}

function buildApp(derivedPath) {
  console.log('Building UrBudget (Debug) for iOS Simulator...');
  execFileSync(
    'xcodebuild',
    [
      '-project', 'ios/UrBudget.xcodeproj',
      '-scheme', 'UrBudget',
      '-configuration', 'Debug',
      '-destination', 'generic/platform=iOS Simulator',
      '-derivedDataPath', derivedPath,
      'build',
    ],
    { stdio: 'inherit' }
  );
  const appPath = path.join(derivedPath, 'Build', 'Products', 'Debug-iphonesimulator', 'UrBudget.app');
  if (!fs.existsSync(appPath)) {
    throw new Error(`Built app not found at ${appPath}`);
  }
  return appPath;
}

if (process.platform !== 'darwin') {
  console.error('capture-ios.mjs must be run on macOS with Xcode Simulator installed.');
  process.exit(1);
}

const args = process.argv.slice(2);
const getArg = (flag, fallback) => {
  const i = args.lastIndexOf(flag);
  return i >= 0 ? args[i + 1] : fallback;
};

const deviceArg = getArg('--device', 'ios-iphone-69,ios-iphone-duo-outer,ios-iphone-duo-inner,ios-ipad-13');
const langsArg = getArg('--langs', 'all');
const outRoot = getArg('--out', 'scripts/screenshots/raw');
const today = getArg('--today', undefined);
const skipBuild = args.includes('--skip-build');
// Leaves the Simulator's fold posture and orientation as they are, for when they're set by hand
// (Simulator's Device menu) or another tool: simctl can't set either.
const keepPosture = args.includes('--keep-posture');
const derivedPath = getArg('--derived', path.join(os.tmpdir(), 'urbudget-ios-screenshots-dd'));
const explicitApp = getArg('--app', '');
const simIphone = getArg('--sim-iphone', '');
const simDuo = getArg('--sim-duo', '');
const simIpad = getArg('--sim-ipad', '');
// The tap helper built from ios-driver/ (its .xctestrun): on iPad it opens a transaction beside the
// list, which no launch argument does. Without it that half of the screen says none is open.
const driver = getArg('--driver', '');
/** `--slides 3-track-spending,5-reports` takes only those again. */
const slides = getArg('--slides', '');
const wanted = (slide) => !slides || slides.split(',').includes(slide);

const devices = deviceArg === 'all' ? Object.keys(TARGET_SPECS) : deviceArg.split(',');
for (const d of devices) {
  if (!TARGET_SPECS[d]) {
    console.error(`Unknown iOS device target: ${d}. Available: ${Object.keys(TARGET_SPECS).join(', ')}`);
    process.exit(2);
  }
}

const langs = langsArg === 'all' ? LANGUAGES : langsArg.split(',');
const appPath = explicitApp || (skipBuild
  ? path.join(derivedPath, 'Build', 'Products', 'Debug-iphonesimulator', 'UrBudget.app')
  : buildApp(derivedPath));

if (!fs.existsSync(appPath)) {
  console.error(`UrBudget.app not found at ${appPath}. Omit --skip-build to build it first.`);
  process.exit(1);
}
APP_BUNDLE = run('/usr/libexec/PlistBuddy', ['-c', 'Print :CFBundleIdentifier', path.join(appPath, 'Info.plist')]).toString('utf8').trim();
console.log(`App: ${appPath} (${APP_BUNDLE})`);

const sims = listAvailableSimulators();

for (const device of devices) {
  const spec = TARGET_SPECS[device];
  const explicitName = device.includes('duo') ? simDuo : device.includes('ipad') ? simIpad : simIphone;
  const sim = findSimulator(sims, spec.patterns, explicitName);
  if (!sim) {
    console.warn(`Skipping ${device}: no matching Simulator found (tried: ${spec.patterns.join(', ')}).`);
    continue;
  }

  const udid = sim.udid;
  console.log(`\n=== ${device} -> ${sim.name} (${udid}) ===`);
  try { simctl(['boot', udid]); } catch { /* already booted */ }
  simctl(['bootstatus', udid, '-b']);
  simctl([
    'status_bar', udid, 'override',
    '--time', '9:41',
    '--dataNetwork', 'wifi',
    '--wifiMode', 'active',
    '--wifiBars', '3',
    '--cellularMode', 'active',
    '--cellularBars', '4',
    '--batteryState', 'discharging',
    '--batteryLevel', '100',
  ]);
  simctl(['install', udid, appPath]);

  if (!keepPosture) {
    if (spec.fold) setDuoPosture(udid, spec.fold);
    if (spec.orientation === 'landscape') {
      setSimulatorOrientation('landscape');
    } else if (device.includes('ipad') || device.includes('duo')) {
      setSimulatorOrientation('portrait');
    }
  }

  captureDisplay = displayFor(udid, spec.fold);
  if (captureDisplay) console.log(`  Capturing the ${spec.fold === 'closed' ? 'outer' : 'inner'} screen (display ${captureDisplay}).`);

  const dataContainer = simctl(['get_app_container', udid, APP_BUNDLE, 'data']).toString('utf8').trim();
  const docsDir = path.join(dataContainer, 'Documents');
  const appSupportUrBudget = path.join(dataContainer, 'Library', 'Application Support', 'UrBudget');
  fs.mkdirSync(docsDir, { recursive: true });

  for (const lang of langs) {
    const outDir = path.join(outRoot, device, lang);
    fs.mkdirSync(outDir, { recursive: true });
    console.log(`Capturing ${device} [${lang}] (6 slides)...`);

    // 1. Seed fresh localized budget JSON + CSV bank statement into the Simulator container
    try { simctl(['terminate', udid, APP_BUNDLE]); } catch {}
    if (fs.existsSync(appSupportUrBudget)) {
      fs.rmSync(appSupportUrBudget, { recursive: true, force: true });
    }
    const { budget, csv } = buildLocalizedIosSeed(lang, { today });
    const seedFile = `showcase-${lang}.json`;
    const csvFile = 'statement.csv';
    fs.writeFileSync(path.join(docsDir, seedFile), JSON.stringify(budget), 'utf8');
    fs.writeFileSync(path.join(docsDir, csvFile), csv, 'utf8');

    const locale = APPLE_LOCALES[lang] ?? 'en_US';
    const baseArgs = [
      '-AppleLanguages', `(${lang})`,
      '-AppleLocale', locale,
      '-showUpcoming', 'NO',
      '-guide.tips', 'off',
      '-usageCounts', 'NO',
    ];
    if (spec.fold === 'closed') baseArgs.push('-fold', 'closed');
    else if (spec.fold === 'open') baseArgs.push('-fold', 'flat');

    // Slide 1: Budget (Light) — first launch seeds the JSON backup into SQLite
    simctl(['ui', udid, 'appearance', 'light']);
    launchApp(udid, [...baseArgs, '-seed', seedFile, '-tab', 'budget', '-theme', 'light']);
    sleep(4800);

    if (wanted('1-budget')) {
      // On wide Duo Inner / iPad Landscape, relaunch with `-open needs` so amber Coffee & Cafés docks side-by-side!
      if (spec.wideDualPane) {
        launchApp(udid, [...baseArgs, '-tab', 'budget', '-open', 'needs', '-theme', 'light']);
        sleep(3000);
      }
      const d1 = captureShot(udid, path.join(outDir, '1-budget.png'), 95000);
      console.log(`  1-budget.png (${d1.width}x${d1.height}, ${d1.size}B)`);
    }

    // Slide 2: Bank File Import Review (Light) — opens CSV straight into auto-categorized Review!
    if (wanted('2-bank-import')) {
      launchApp(udid, [...baseArgs, '-openFile', csvFile, '-theme', 'light']);
      sleep(4200);
      const d2 = captureShot(udid, path.join(outDir, '2-bank-import.png'), 85000);
      console.log(`  2-bank-import.png (${d2.width}x${d2.height}, ${d2.size}B)`);
    }

    // Slide 3: Transactions (Light) — Scheduled collapsed + witty localized memos
    if (wanted('3-track-spending')) {
      launchApp(udid, [...baseArgs, '-tab', 'transactions', '-theme', 'light']);
      sleep(2800);
      const d3Path = path.join(outDir, '3-track-spending.png');
      const d3 = spec.transactionPane && driver
        ? tapInApp(udid, [{ tap: SHOWCASE[lang].payees.coffee2, contains: true, after: 1.4 }], d3Path, spec.orientation === 'landscape', 85000)
        : captureShot(udid, path.join(outDir, '3-track-spending.png'), 85000);
      console.log(`  3-track-spending.png (${d3.width}x${d3.height}, ${d3.size}B)`);
    }

    // Slide 4: Accounts (Dark) — 7 accounts + Net Worth, dark visual contrast break
    if (wanted('4-accounts-dark')) {
      simctl(['ui', udid, 'appearance', 'dark']);
      launchApp(udid, [...baseArgs, '-tab', 'accounts', '-theme', 'dark', ...(spec.accountsPage ? ['-open', spec.accountsPage] : [])]);
      sleep(2800);
      const d4 = captureShot(udid, path.join(outDir, '4-accounts-dark.png'), 80000);
      console.log(`  4-accounts-dark.png (${d4.width}x${d4.height}, ${d4.size}B)`);
      simctl(['ui', udid, 'appearance', 'light']);
    }

    // Slide 5: Reports (Light) — 6-month downward spending trend & growing Net Worth
    if (wanted('5-reports')) {
      launchApp(udid, [...baseArgs, '-tab', 'reports', '-theme', 'light']);
      sleep(3200);
      const d5 = captureShot(udid, path.join(outDir, '5-reports.png'), 80000);
      console.log(`  5-reports.png (${d5.width}x${d5.height}, ${d5.size}B)`);
    }

    // Slide 6: Scheduled (Light) — 6 upcoming bills & salary within 30 days
    if (wanted('6-scheduled')) {
      launchApp(udid, [...baseArgs, '-open', 'schedules', '-theme', 'light']);
      sleep(2800);
      const d6 = captureShot(udid, path.join(outDir, '6-scheduled.png'), 80000);
      console.log(`  6-scheduled.png (${d6.width}x${d6.height}, ${d6.size}B)`);
    }
  }

  // Restore clean Simulator state
  try {
    simctl(['ui', udid, 'appearance', 'light']);
    simctl(['status_bar', udid, 'clear']);
    if (spec.orientation === 'landscape' && !keepPosture) setSimulatorOrientation('portrait');
  } catch {}
}

console.log('\nAll iOS captures complete! Frame screenshots & App Store banners with:');
console.log('  node scripts/screenshots/compose.mjs --device ios-iphone-69,ios-iphone-duo-outer,ios-iphone-duo-inner,ios-iphone-duo-inner-landscape,ios-ipad-13,ios-ipad-13-landscape,appstore-event-card,appstore-event-detail,appstore-promo-wide --langs all');
