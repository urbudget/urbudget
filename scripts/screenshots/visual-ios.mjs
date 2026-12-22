#!/usr/bin/env node
/**
 * The release's visual captures on the iOS simulator (docs/plans/2026-12-17-implementation/visual/).
 *
 * Seeds come from release-seed.mjs (`json` mode). Each scene launches the Debug build with `-seed`,
 * a route and the condition's arguments, then the driver in ios-driver/ taps its way to the
 * surface and saves a screenshot. Taps are by accessibility label; for Arabic the label is looked
 * up in ios/UrBudget/Localizable.xcstrings (strings not translated yet stay English, as on screen).
 *
 *   node scripts/screenshots/visual-ios.mjs --device <udid> --seeds <dir> --out <dir>
 *       [--scenes visual-scenes-ios.mjs] [--only a,b] [--conditions light,dark,ar,large,hidden]
 *       [--set reference|release] [--ipad] [--xctestrun <path>] [--every-condition]
 *   --every-condition takes each listed condition for every chosen scene, past the scene's own list
 *   (a whole set with amounts hidden). On iPad a scene's `ipadSteps` replace its `steps`, on the
 *   iPhone its `phoneSteps`.
 *
 * Needs the app installed on the device (app.urbudget.native, Debug) and the driver built:
 *   xcodegen generate --spec scripts/screenshots/ios-driver/project.yml --project build/ios-driver
 *   xcodebuild build-for-testing -project build/ios-driver/VisualDriver.xcodeproj -scheme VisualDriver \
 *     -destination id=<udid> -derivedDataPath build/dd-driver
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { seedNamePairs } from './release-seed.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const args = process.argv.slice(2);
const arg = (flag, fallback) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : fallback);
const device = arg('--device');
const seeds = path.resolve(arg('--seeds', '.'));
const out = path.resolve(arg('--out', '.'));
const only = arg('--only') ? new Set(arg('--only').split(',')) : null;
const set = arg('--set');
const ipad = args.includes('--ipad');
const everyCondition = args.includes('--every-condition');
const conditions = (arg('--conditions', 'light') || 'light').split(',');
const scenesFile = path.resolve(path.dirname(fileURLToPath(import.meta.url)), arg('--scenes', 'visual-scenes-ios.mjs'));
const xctestrun = arg('--xctestrun') ?? (() => {
  const dir = path.join(REPO, 'build/dd-driver/Build/Products');
  const f = fs.readdirSync(dir).find((n) => n.endsWith('.xctestrun'));
  return path.join(dir, f);
})();
if (!device) throw new Error('--device <udid>');

// Arabic labels: the catalog's translation where there is one.
const catalog = JSON.parse(fs.readFileSync(path.join(REPO, 'ios/UrBudget/Localizable.xcstrings'), 'utf8')).strings;
const ar = (label) => catalog[label]?.localizations?.ar?.stringUnit?.value ?? label;
const LABEL_KEYS = ['tap', 'press', 'scrollTo', 'waitFor', 'on'];
// Seed names (payees, categories, accounts) in the Arabic seed, for labels that hold them.
const namePairs = {};
const swapNames = (label, seed) => {
  namePairs[seed] ??= seedNamePairs(seed);
  for (const [en, arName] of namePairs[seed]) label = label.split(en).join(arName);
  return label;
};
// A label in Arabic: the catalog's translation; else a key that starts with it and goes on with a
// placeholder ("Import rules (%lld)"), cut at the placeholder; else each part of a combined
// accessibility label ("Target, Set aside"); then the seed's names.
const arLabel = (label, seed) => {
  if (ar(label) !== label) return ar(label);
  const key = Object.keys(catalog).find((k) => k.startsWith(label) && k.length > label.length && /^\s*\(?%/.test(k.slice(label.length)));
  if (key && ar(key) !== key) { const v = ar(key); const cut = v.search(/\s*\(?%/); if (cut > 0) return v.slice(0, cut); }
  // A label SwiftUI joins from parts reads "part\u200f، part" in Arabic (a right-to-left mark and an Arabic comma).
  if (label.includes(', ')) {
    const parts = label.split(', ');
    if (parts.some((p) => ar(p) !== p)) return swapNames(parts.map((p) => ar(p)).join('\u200f، '), seed);
  }
  // An interpolated name is wrapped in a first-strong isolate: "Show subcategories of \u2068name\u2069".
  const iso = label.match(/^((?:Show|Hide) subcategories of )(.+)$/);
  if (iso) return iso[1] + '\u2068' + swapNames(iso[2], seed);
  return swapNames(label, seed);
};
const localize = (step, lang, seed) => {
  if (lang !== 'ar') return step;
  const s = { ...step };
  for (const k of LABEL_KEYS) if (typeof s[k] === 'string' && !s.raw) s[k] = s[`${k}Ar`] !== undefined ? swapNames(s[`${k}Ar`], seed) : arLabel(s[k], seed);
  // The Arabic budget's rows are taller and a scroll coasts on: let it stop before the next tap,
  // or the tap lands on the group header that slid under it and folds the group.
  if (s.scrollTo !== undefined) s.after = Math.max(s.after ?? 0, 2.5);
  return s;
};

// With amounts hidden, a row's label carries "•••" where its amount was.
const masked = (step, c) => {
  if (c.suffix !== '-hidden' && !c.hides) return step;
  const s = { ...step };
  for (const k of LABEL_KEYS) if (typeof s[k] === 'string') s[k] = s[k].replace(/[-+]?\$[\d,]+\.\d\d/g, 'Amount hidden');
  return s;
};

const CONDITION = {
  light: { suffix: '', lang: 'en', args: ['-theme', 'light'] },
  dark: { suffix: '-dark', lang: 'en', args: ['-theme', 'dark'] },
  ar: { suffix: '-ar', lang: 'ar', args: ['-theme', 'light', '-AppleLanguages', '(ar)', '-AppleLocale', 'ar_SA'] },
  large: { suffix: '-large', lang: 'en', args: ['-theme', 'light', '-UIPreferredContentSizeCategoryName', 'UICTContentSizeCategoryAccessibilityXL'] },
  hidden: { suffix: '-hidden', lang: 'en', args: ['-theme', 'light', '-hideAmounts', 'YES'] },
  // Dark with amounts hidden, for a scene named for it (budget-subcategory-masked): no suffix of its own.
  masked: { suffix: '', lang: 'en', hides: true, args: ['-theme', 'dark', '-hideAmounts', 'YES'] },
};

const { scenes } = await import(scenesFile);
const app = path.resolve(arg('--app', path.join(REPO, 'build/dd/Build/Products/Debug-iphonesimulator/UrBudget.app')));
const sim = (...a) => execFileSync('xcrun', ['simctl', ...a], { encoding: 'utf8' }).trim();
fs.mkdirSync(out, { recursive: true });

// The Debug build's `-seed` only fills an empty library, so every seed and language (and every
// scene that changes the budget, `isolate`) starts from a fresh install.
const chosen = scenes.filter((s) => (!only || only.has(s.name)) && (!set || (s.seed ?? 'release') === set)
  && (ipad ? s.ipad !== false : !s.ipadOnly));
const groups = new Map();
for (const condition of conditions) {
  const c = CONDITION[condition];
  for (const s of chosen) {
    const wanted = everyCondition ? conditions : s.conditions ?? (s.stable === false ? ['light'] : ['light', 'dark', 'ar', 'large', 'hidden']);
    if (!wanted.includes(condition)) continue;
    // reimburse-sheet-*.png belong to the Reimburse sheet work: never written from here.
    if (`${s.file ?? s.name}${c.suffix}`.startsWith('reimburse-sheet-')) continue;
    const seed = s.seed ?? 'release';
    const launch = ['-seed', `${seed}-${c.lang}.json`, ...c.args, '-guide.tips', 'off', '-usageCounts', 'NO',
      ...(seed === 'release' ? ['-automaticSchedules', '<false/>'] : []), ...(s.launch ?? [])]
      .map((a) => a.replace('{lang}', c.lang));
    const key = s.isolate ? `${seed}-${c.lang}-${s.name}${c.suffix}` : `${seed}-${c.lang}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push({
      name: `${s.name}${c.suffix}`, launch, settle: s.settle ?? (c.lang === 'ar' ? 8 : 4),
      // A step with `when` runs only in those conditions (a list that needs scrolling only at large text).
      steps: ((ipad && s.ipadSteps) || (!ipad && s.phoneSteps) || s.steps || [])
        .filter((step) => !step.when || step.when.includes(condition)).map(({ when, ...step }) => masked(localize(step, c.lang, seed), c)),
      shot: path.join(out, `${s.file ?? s.name}${c.suffix}.png`),
      dumpOnFail: path.join(out, `.fail-${s.name}${c.suffix}.txt`),
    });
  }
}
let ok = 0;
const failed = [];
for (const [key, all] of groups) {
  let list = all;
  // A scene that hangs the app ("main thread busy") ends the whole test run: start again from
  // the scene after it, at most three times.
  for (let attempt = 0; attempt < 3 && list.length; attempt++) {
    try { sim('terminate', device, 'app.urbudget.native'); } catch {}
    try { sim('uninstall', device, 'app.urbudget.native'); } catch {}
    sim('install', device, app);
    const documents = path.join(sim('get_app_container', device, 'app.urbudget.native', 'data'), 'Documents');
    fs.mkdirSync(documents, { recursive: true });
    for (const f of fs.readdirSync(seeds)) if (/\.(json|csv)$/.test(f)) fs.copyFileSync(path.join(seeds, f), path.join(documents, f));
    const plan = { bundleId: 'app.urbudget.native', log: path.join(out, `.driver-${key}-${attempt}.log`), scenes: list };
    const planFile = path.join(out, `.plan-${key}-${attempt}.json`);
    fs.writeFileSync(planFile, JSON.stringify(plan, null, 1));
    console.log(`${key}: ${list.length} scenes${attempt ? ` (again, attempt ${attempt + 1})` : ''}`);
    const run = spawnSync('xcodebuild', ['test-without-building', '-xctestrun', xctestrun, '-destination', `id=${device}`], {
      env: { ...process.env, TEST_RUNNER_VISUAL_PLAN: planFile }, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024,
    });
    const log = fs.existsSync(plan.log) ? fs.readFileSync(plan.log, 'utf8') : '';
    const done = new Set();
    for (const line of log.split('\n')) {
      const m = / (ok|FAIL) ([^:\s]+)/.exec(line);
      if (!m) continue;
      done.add(m[2]);
      if (m[1] === 'ok') ok++; else failed.push(line.replace(/^\S+ FAIL /, ''));
    }
    const rest = list.filter((s) => !done.has(s.name));
    if (rest.length) {
      failed.push(`${rest[0].name}: the test run ended here (${/error: [^\n]*/.exec(run.stdout)?.[0] ?? `exit ${run.status}`})`);
      list = rest.slice(1);
    } else list = [];
  }
}
console.log(`${ok} ok, ${failed.length} failed`);
for (const f of failed) console.log(f);
