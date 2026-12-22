#!/usr/bin/env node
/**
 * The release's visual captures on an Android emulator (docs/plans/2026-12-17-implementation/visual/).
 *
 * Drives a suffixed debug copy (`-PdebugSuffix=.visual`, app.urbudget.visual) seeded by
 * release-seed.mjs: per scene it writes the app's preferences, sets night mode, font scale, the
 * app's locale and the display size, opens a deep link or a More page, taps by text through
 * `uiautomator dump`, checks the test copy is in front and saves `screencap`. Arabic labels come
 * from android/app/src/main/res/values-ar/strings.xml (text not translated yet stays English).
 *
 *   node scripts/screenshots/visual-android.mjs --serial emulator-5556 --pkg app.urbudget.visual \
 *     --out <dir> [--scenes visual-scenes-android.mjs] [--only a,b] [--set reference|release]
 *     [--conditions light,dark,ar,large,large2,hidden,wide] [--explore <route json>]
 *
 * Conditions: light, dark (night mode), ar (Arabic seed and app locale), large (font scale 1.3),
 * large2 (2.0), hidden (amounts hidden), wide (2208×1840 at 420 dpi, the expanded layout).
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { DatabaseSync } from 'node:sqlite';
import { seedEmulator } from './seed-android.mjs';
import { calendar, prepareAndroidDb, seedNamePairs } from './release-seed.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '../..');
const args = process.argv.slice(2);
const arg = (flag, fallback) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : fallback);
const serial = arg('--serial', 'emulator-5556');
const pkg = arg('--pkg', 'app.urbudget.visual');
if (!/\.(visual|uirefs)$/.test(pkg)) throw new Error(`refusing to drive ${pkg}: use a suffixed test copy`);
const out = path.resolve(arg('--out', '.'));
const only = arg('--only') ? new Set(arg('--only').split(',')) : null;
const set = arg('--set');
const conditions = arg('--conditions', 'light').split(',');
const sdk = process.env.ANDROID_HOME || path.join(os.homedir(), 'Library/Android/sdk');
const adbBin = path.join(sdk, 'platform-tools', 'adb');
const ACTIVITY = `${pkg}/app.urbudget.nativeapp.MainActivity`;

const adb = (...a) => execFileSync(adbBin, ['-s', serial, ...a], { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
const shell = (cmd) => adb('shell', cmd);
const sleep = (s) => execFileSync('sleep', [String(s)]);
const log = (line) => { fs.appendFileSync(path.join(out, '.android.log'), `${new Date().toISOString()} ${line}\n`); console.log(line); };

// Arabic labels from the string resources: English text → Arabic text.
function arabicLabels() {
  const read = (file) => {
    const map = new Map();
    const xml = fs.readFileSync(file, 'utf8');
    for (const m of xml.matchAll(/<string name="([^"]+)"[^>]*>([\s\S]*?)<\/string>/g)) {
      map.set(m[1], m[2].replace(/\\'/g, "'").replace(/\\"/g, '"').replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>'));
    }
    return map;
  };
  const res = path.join(REPO, 'android/app/src/main/res');
  const en = read(path.join(res, 'values/strings.xml'));
  const ar = read(path.join(res, 'values-ar/strings.xml'));
  const byText = new Map();
  for (const [name, text] of en) if (ar.has(name) && !byText.has(text)) byText.set(text, ar.get(name));
  return byText;
}
const AR = arabicLabels();

// ---------- Screen ----------

function nodes() {
  let xml = '';
  for (let i = 0; i < 4 && !xml.includes('<hierarchy'); i++) {
    // An animating screen can refuse a dump ("could not get idle state"): try again.
    shell('rm -f /data/local/tmp/visual-ui.xml; uiautomator dump /data/local/tmp/visual-ui.xml >/dev/null 2>&1; true');
    xml = shell('cat /data/local/tmp/visual-ui.xml 2>/dev/null; true');
    if (!xml.includes('<hierarchy')) sleep(0.7);
  }
  const list = [];
  for (const m of xml.matchAll(/<node ([^>]*?)\/?>/g)) {
    const attr = (name) => (m[1].match(new RegExp(`${name}="([^"]*)"`)) || [])[1] ?? '';
    const b = attr('bounds').match(/\[(\d+),(\d+)\]\[(\d+),(\d+)\]/);
    if (!b) continue;
    const decode = (s) => s.replace(/&amp;/g, '&').replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&#10;/g, '\n').replace(/&apos;/g, "'");
    list.push({ text: decode(attr('text')), desc: decode(attr('content-desc')), pkg: attr('package'),
      clickable: attr('clickable') === 'true', x: (+b[1] + +b[3]) / 2, y: (+b[2] + +b[4]) / 2, w: +b[3] - +b[1], h: +b[4] - +b[2] });
  }
  return list;
}
function find(label, { contains = false, index = 0 } = {}) {
  const match = (s) => (contains ? s.includes(label) : s === label);
  const all = nodes().filter((n) => n.w > 0 && n.h > 0 && (match(n.text) || match(n.desc)));
  return all[index < 0 ? all.length + index : index]; // a negative index counts from the last match
}
/** On a loaded machine a cold start can outlast Android's 5 s focus limit: the system then asks
 * whether to close the test copy. "Wait" leaves it running; the count goes in the log. */
let anrs = 0;
function waitOutAnr() {
  for (let i = 0; i < 6; i++) {
    const list = nodes();
    if (!list.some((n) => /isn't responding|isn’t responding|لا يستجيب/.test(n.text))) return;
    const wait = list.find((n) => n.text === 'Wait' || n.text === 'انتظار');
    if (!wait) return;
    anrs++;
    shell(`input tap ${Math.round(wait.x)} ${Math.round(wait.y)}`);
    sleep(2);
  }
}
function foreground() {
  waitOutAnr();
  const top = shell('dumpsys activity activities | grep -m1 topResumedActivity');
  return top.includes(`${pkg}/`);
}
function size() {
  const m = shell('wm size').match(/(Override|Physical) size: (\d+)x(\d+)/g).pop().match(/(\d+)x(\d+)/);
  return { w: +m[1], h: +m[2] };
}
function swipe(direction) {
  const { w, h } = size();
  const [x, y1, y2] = [Math.round(w / 2), Math.round(h * 0.7), Math.round(h * 0.3)];
  if (direction === 'up') shell(`input swipe ${x} ${y1} ${x} ${y2} 400`);
  else if (direction === 'down') shell(`input swipe ${x} ${y2} ${x} ${y1} 400`);
}

function step(s) {
  if (!foreground()) throw new Error('the test copy is not in front');
  const opts = { contains: !!s.contains, index: s.index ?? 0 };
  if (s.tap !== undefined) {
    let n;
    for (let i = 0; i < (s.timeout ?? 6) / 0.8 && !n; i++) { n = find(s.tap, opts); if (!n) sleep(0.8); }
    if (!n) throw new Error(`no '${s.tap}'`);
    // `fx`/`fy`: a point inside the node as fractions of its width and height (a chart's bar).
    const x = s.fx !== undefined ? n.x - n.w / 2 + s.fx * n.w : n.x;
    const y = s.fy !== undefined ? n.y - n.h / 2 + s.fy * n.h : n.y;
    shell(`input tap ${Math.round(x)} ${Math.round(y)}`);
  } else if (s.press !== undefined) {
    const n = find(s.press, opts);
    if (!n) throw new Error(`no '${s.press}'`);
    shell(`input swipe ${Math.round(n.x)} ${Math.round(n.y)} ${Math.round(n.x)} ${Math.round(n.y)} 900`);
  } else if (s.tapAt) {
    shell(`input tap ${s.tapAt[0]} ${s.tapAt[1]}`);
  } else if (s.swipe) {
    swipe(s.swipe);
  } else if (s.scrollTo !== undefined) {
    // `above`: found isn't enough until the node's centre is above that fraction of the screen
    // (a row under the bottom bar is in the tree but hidden); short scrolls bring it up.
    const { w, h } = size();
    let last;
    for (let i = 0; i < (s.max ?? 8); i++) {
      const n = find(s.scrollTo, opts);
      // Found and high enough, or found where the list can't scroll it any higher.
      if (n && (s.above === undefined || n.y <= s.above * h || (last !== undefined && Math.abs(n.y - last) < 8))) return;
      last = n?.y;
      if (n) shell(`input swipe ${Math.round(w / 2)} ${Math.round(h * 0.6)} ${Math.round(h * 0.45)} 800`);
      else swipe(s.direction === 'down' ? 'down' : 'up');
      sleep(0.6);
    }
    throw new Error(`'${s.scrollTo}' never came on screen`);
  } else if (s.type !== undefined) {
    shell(`input text '${s.type.replace(/ /g, '%s')}'`);
  } else if (s.hideKeyboard) {
    // Back closes the keyboard when it is up; when it isn't, Back would leave the page.
    if (/mInputShown=true|isInputViewShown=true/.test(shell('dumpsys input_method; true'))) shell('input keyevent 4');
  } else if (s.key !== undefined) {
    shell(`input keyevent ${s.key}`);
  } else if (s.wait !== undefined) {
    sleep(s.wait);
  } else throw new Error(`unknown step ${JSON.stringify(s)}`);
}

// ---------- Seeding ----------

function prefsXml({ release, hidden }) {
  return `<?xml version='1.0' encoding='utf-8' standalone='yes' ?>
<map>
    <boolean name="showUpcoming" value="false" />
    <string name="guide.tips">off</string>
${release ? '    <boolean name="automaticSchedules" value="false" />\n' : ''}${hidden ? '    <boolean name="hideAmounts" value="true" />\n' : ''}</map>
`;
}
function writePrefs(options) {
  const local = path.join(os.tmpdir(), 'visual-prefs.xml');
  fs.writeFileSync(local, prefsXml(options));
  adb('push', local, '/data/local/tmp/visual-prefs.xml');
  shell(`run-as ${pkg} sh -c 'mkdir -p shared_prefs && cp /data/local/tmp/visual-prefs.xml shared_prefs/native-preferences.xml'`);
}

/** Seeds `variant`/`lang`, opens the app once so it lists the budget, then marks the entry active. */
function seed(variant, lang, today) {
  const cal = calendar(today);
  // The emulator keeps no network time: set its clock (needs `adb root`).
  const now = new Date();
  const two = (n) => String(n).padStart(2, '0');
  const [y, m, d] = today ? today.split('-') : [now.getFullYear(), two(now.getMonth() + 1), two(now.getDate())];
  shell(`date ${m}${d}${two(now.getHours())}${two(now.getMinutes())}${y}.00`);
  shell(`pm clear ${pkg}`);
  seedEmulator({ adbBin, serial, lang, pkg, prepare: ({ budgetPath }) => prepareAndroidDb(budgetPath, lang, variant, cal) });
  // `pm clear` takes SMS access back: without it Bank messages shows its onboarding, not the seeded review.
  for (const p of ['READ_SMS', 'RECEIVE_SMS']) shell(`pm grant ${pkg} android.permission.${p}`);
  writePrefs({ release: variant !== 'reference' });
  shell(`am start -W -n ${ACTIVITY}`);
  sleep(6);
  shell(`am force-stop ${pkg}`);
  const local = path.join(os.tmpdir(), 'visual-library.sqlite3');
  for (const ext of ['', '-wal']) {
    const data = execFileSync(adbBin, ['-s', serial, 'exec-out', `run-as ${pkg} cat files/native/library.sqlite3${ext}`]);
    fs.writeFileSync(local + ext, data);
  }
  const db = new DatabaseSync(local);
  db.exec("update local_budgets set lifecycle='active', status=NULL, last_opened='2026-12-17T12:00:00Z'");
  db.exec('update app_state set current_id=(select id from local_budgets limit 1)');
  db.exec('PRAGMA wal_checkpoint(TRUNCATE)');
  db.close();
  fs.rmSync(`${local}-wal`, { force: true });
  adb('push', local, '/data/local/tmp/visual-library.sqlite3');
  shell(`run-as ${pkg} sh -c 'rm -f files/native/library.sqlite3-wal files/native/library.sqlite3-shm && cp /data/local/tmp/visual-library.sqlite3 files/native/library.sqlite3'`);
}

// ---------- Conditions ----------

const CONDITION = {
  light: { suffix: '', lang: 'en' },
  dark: { suffix: '-dark', lang: 'en', night: true },
  ar: { suffix: '-ar', lang: 'ar' },
  large: { suffix: '-large', lang: 'en', font: 1.3 },
  large2: { suffix: '-large2', lang: 'en', font: 2.0 },
  hidden: { suffix: '-hidden', lang: 'en', hidden: true },
  // Dark with amounts hidden, for a scene named for it (budget-subcategory-masked): no suffix of its own.
  masked: { suffix: '', lang: 'en', night: true, hidden: true },
  wide: { suffix: '-wide', lang: 'en', wide: true },
};
function setCondition(c) {
  shell(`cmd uimode night ${c.night ? 'yes' : 'no'}`);
  shell(`settings put system font_scale ${c.font ?? 1.0}`);
  shell(`cmd locale set-app-locales ${pkg} --locales ${c.lang === 'ar' ? 'ar' : 'en-US'}`);
  if (c.wide) { shell('wm size 2208x1840'); shell('wm density 420'); } else { shell('wm size reset'); shell('wm density reset'); }
}
function resetDevice() {
  shell('cmd uimode night no');
  shell('settings put system font_scale 1.0');
  shell('wm size reset');
  shell('wm density reset');
}

function open(route) {
  if (route?.link) shell(`am start -W -a android.intent.action.VIEW -d '${`urbudget://open/${route.link}`.replace(/'/g, "'\\''")}' -n ${ACTIVITY}`);
  else if (route?.page) shell(`am start -W -n ${ACTIVITY} --es app.urbudget.page '${route.page.replace(/'/g, "'\\''")}'`);
  else shell(`am start -W -n ${ACTIVITY}`);
}

// ---------- Run ----------

// Seed names (payees, categories, accounts) in the Arabic seed, for labels that hold them.
const namePairs = {};
const swapNames = (label, seed) => {
  namePairs[seed] ??= seedNamePairs(seed);
  for (const [en, arName] of namePairs[seed]) label = label.split(en).join(arName);
  return label;
};
const localize = (s, lang, seed = 'release') => {
  if (lang !== 'ar') return s;
  const r = { ...s };
  for (const k of ['tap', 'press', 'scrollTo']) if (typeof r[k] === 'string') r[k] = r[`${k}Ar`] ?? AR.get(r[k]) ?? swapNames(r[k], seed);
  if (r.fx !== undefined) r.fx = 1 - r.fx; // right to left: the chart runs the other way
  return r;
};

fs.mkdirSync(out, { recursive: true });
if (args.includes('--explore')) {
  const route = JSON.parse(arg('--explore'));
  shell(`am force-stop ${pkg}`);
  open(route);
  sleep(route.settle ?? 8);
  waitOutAnr();
  for (const s of route.steps ?? []) { step(s); sleep(s.after ?? 1); }
  for (const n of nodes()) if (n.text || n.desc) console.log(`${n.clickable ? '*' : ' '} ${JSON.stringify(n.text || '')} ${n.desc ? `[${n.desc}]` : ''} @${Math.round(n.x)},${Math.round(n.y)}`);
  fs.writeFileSync(path.join(out, 'explore.png'), execFileSync(adbBin, ['-s', serial, 'exec-out', 'screencap', '-p']));
  process.exit(0);
}

const { scenes } = await import(path.resolve(HERE, arg('--scenes', 'visual-scenes-android.mjs')));
const chosen = scenes.filter((s) => (!only || only.has(s.name)) && (!set || (s.seed ?? 'release') === set));
const groups = new Map();
for (const condition of conditions) {
  const c = CONDITION[condition];
  for (const s of chosen) {
    const wanted = s.conditions ?? (s.stable === false ? ['light'] : ['light', 'dark', 'ar', 'large', 'large2', 'hidden']);
    if (!wanted.includes(condition)) continue;
    // reimburse-sheet-*.png belong to the Reimburse sheet work: never written from here.
    if (`${s.file ?? s.name}${c.suffix}`.startsWith('reimburse-sheet-')) continue;
    const seedName = s.seed ?? 'release';
    const key = s.isolate ? `${seedName}-${c.lang}-${s.name}${c.suffix}` : `${seedName}-${c.lang}`;
    if (!groups.has(key)) groups.set(key, { seed: seedName, lang: c.lang, list: [] });
    groups.get(key).list.push({ s, c, condition });
  }
}
let ok = 0;
const failed = [];
try {
  for (const [key, { seed: seedName, lang, list }] of groups) {
    // The reference captures were taken with the emulator's clock on 15 December.
    seed(seedName, lang, seedName === 'reference' ? '2026-12-15' : arg('--today'));
    log(`${key}: ${list.length} scenes`);
    for (const { s, c } of list) {
      const name = `${s.file ?? s.name}${c.suffix}`;
      try {
        shell(`am force-stop ${pkg}`);
        setCondition(c);
        writePrefs({ release: seedName !== 'reference', hidden: !!c.hidden });
        open(s.route);
        sleep(s.settle ?? 8);
        waitOutAnr();
        for (const st of s.steps ?? []) {
          try { step(localize(st, c.lang, s.seed ?? 'release')); } catch (e) { if (!st.optional) throw e; }
          sleep(st.after ?? 1);
        }
        if (!foreground()) throw new Error('the test copy is not in front');
        fs.writeFileSync(path.join(out, `${name}.png`), execFileSync(adbBin, ['-s', serial, 'exec-out', 'screencap', '-p']));
        ok++;
        log(`ok ${name}`);
      } catch (e) {
        failed.push(`${name}: ${e.message}`);
        log(`FAIL ${name}: ${e.message}`);
        try { fs.writeFileSync(path.join(out, `.fail-${name}.txt`), nodes().filter((n) => n.text || n.desc).map((n) => `${n.text} [${n.desc}]`).join('\n')); } catch {}
      }
    }
  }
} finally {
  resetDevice();
}
console.log(`${ok} ok, ${failed.length} failed, ${anrs} "not responding" dialogs answered Wait`);
for (const f of failed) console.log(f);
