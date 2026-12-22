#!/usr/bin/env node
// Checks that every string the app localizes has an entry in its String Catalog, and that every
// entry is a string the app localizes. A string with no entry shows in English in every language,
// and check-translations.mjs, which reads only the catalogs, can't see it; an entry no code uses is
// still translated into 13 languages for nothing.
//
// The Swift strings are the compiler's own: a build writes a .stringsdata file per Swift file
// (SWIFT_EMIT_LOC_STRINGS, set for the app and the widget extension in project.yml), naming each
// string's table and key, and one for the App Intents metadata (Siri phrases, parameter
// summaries). So build first, then point this at the derived data:
//
//   xcodebuild … -derivedDataPath build build-for-testing    (or build, or test)
//   node ios/scripts/check-catalog-coverage.mjs build
//
// With no folder it reads build/ at the repository's root, as CI builds. The test bundle's strings
// don't ship and aren't checked. The app's Info.plist is read too, for the names and descriptions
// iOS shows from InfoPlist.xcstrings. Localizable.xcstrings is written from shared/strings: give a
// new string its entry there, and for one nothing uses, take the "ios" key off its entry in
// shared/strings/en.json (the whole entry, if no other app shows it); then node scripts/strings.mjs
// write --prune.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ios = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const root = path.join(ios, '..');
const catalogsFolder = path.join(ios, 'UrBudget');
const folders = process.argv.slice(2);
if (!folders.length) folders.push(path.join(root, 'build'));

// Every .stringsdata the compiler wrote under the folders (into Objects-normal), but not the test
// bundle's. An Export Localizations run also leaves its lighter parser's guesses in Localization/.
function stringsdata(folder, found = []) {
  let entries;
  try {
    entries = fs.readdirSync(folder, { withFileTypes: true });
  } catch {
    return found;
  }
  for (const entry of entries) {
    const full = path.join(folder, entry.name);
    if (entry.isDirectory()) {
      if (!['UrBudgetTests.build', 'Localization'].includes(entry.name) && !entry.name.endsWith('.xctest')) stringsdata(full, found);
    } else if (entry.name.endsWith('.stringsdata') && full.split(path.sep).includes('Objects-normal')) {
      found.push(full);
    }
  }
  return found;
}

const files = folders.flatMap(folder => stringsdata(path.resolve(folder)));
if (!files.length) {
  console.error(`No .stringsdata files under ${folders.join(', ')}. Build the app first (see the top of this script).`);
  process.exit(1);
}

// table -> key -> where the code uses it
const used = new Map();
function use(table, key, place) {
  // An empty key has nothing to translate (`Text("")`, an alert with no title yet).
  if (key === '') return;
  if (!used.has(table)) used.set(table, new Map());
  const places = used.get(table).get(key) ?? new Set();
  places.add(place);
  used.get(table).set(key, places);
}

for (const file of files) {
  let data;
  try {
    data = JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch (error) {
    console.error(`${file}: not readable as JSON: ${error.message}`);
    process.exit(1);
  }
  const source = data.source?.startsWith('/') ? path.relative(root, data.source) : (data.source ?? path.relative(root, file));
  for (const [table, strings] of Object.entries(data.tables ?? {})) {
    for (const string of strings) {
      const line = string.location?.startingLine;
      const place = line ? `${source}:${line}` : source;
      use(table, string.key, place);
      // An App Shortcut's other phrases, each its own catalog entry.
      for (const value of string.values ?? []) use(table, value, place);
    }
  }
}

// The app's Info.plist: the keys iOS reads from InfoPlist.strings (the name, the reasons it asks
// for access) and the values it looks up there (document and file type names, quick actions).
const infoPlist = path.join(catalogsFolder, 'Info.plist');
if (fs.existsSync(infoPlist)) {
  const info = JSON.parse(execFileSync('plutil', ['-convert', 'json', '-o', '-', infoPlist], { encoding: 'utf8' }));
  const place = path.relative(root, infoPlist);
  for (const key of Object.keys(info)) {
    if (['CFBundleDisplayName', 'CFBundleName', 'CFBundleSpokenName', 'NSHumanReadableCopyright'].includes(key) || /^NS\w+UsageDescription$/.test(key)) use('InfoPlist', key, place);
  }
  for (const type of info.CFBundleDocumentTypes ?? []) if (type.CFBundleTypeName) use('InfoPlist', type.CFBundleTypeName, place);
  for (const type of [...(info.UTImportedTypeDeclarations ?? []), ...(info.UTExportedTypeDeclarations ?? [])]) {
    if (type.UTTypeDescription) use('InfoPlist', type.UTTypeDescription, place);
  }
  for (const item of info.UIApplicationShortcutItems ?? []) {
    for (const field of ['UIApplicationShortcutItemTitle', 'UIApplicationShortcutItemSubtitle']) if (item[field]) use('InfoPlist', item[field], place);
  }
}

const problems = [];
let total = 0;
for (const [table, keys] of [...used].sort(([a], [b]) => a.localeCompare(b))) {
  const catalogPath = path.join(catalogsFolder, `${table}.xcstrings`);
  if (!fs.existsSync(catalogPath)) {
    problems.push(`${table}: ${keys.size} strings use this table, which has no catalog at ${path.relative(root, catalogPath)}`);
    continue;
  }
  const entries = JSON.parse(fs.readFileSync(catalogPath, 'utf8')).strings ?? {};
  for (const [key, places] of keys) {
    total++;
    if (!Object.hasOwn(entries, key)) problems.push(`${table}.xcstrings has no ${JSON.stringify(key)} (${[...places].sort().join(', ')})`);
  }
  for (const key of Object.keys(entries)) {
    if (!keys.has(key)) problems.push(`${table}.xcstrings ${JSON.stringify(key)}: no code uses it`);
  }
}

for (const problem of problems.slice(0, 80)) console.error(problem);
if (problems.length > 80) console.error(`... and ${problems.length - 80} more`);
const tables = [...used.keys()].sort().join(', ');
console.log(`${total} strings from ${files.length} files and Info.plist, in ${used.size} tables (${tables}): ` +
  (problems.length ? `${problems.length} problems` : 'every one in its catalog, and every entry used'));
process.exit(problems.length ? 1 : 0);
