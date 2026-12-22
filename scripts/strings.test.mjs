// node --test scripts/strings.test.mjs
// `check` and `write` on copies of the source and of the Android and iOS files.
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

const repo = join(fileURLToPath(import.meta.url), "../..");
const root = mkdtempSync(join(tmpdir(), "urbudget-strings-"));
const source = join(root, "shared/strings");
const res = join(root, "android/app/src/main/res");
const xcstrings = join(root, "ios/UrBudget/Localizable.xcstrings");
// The script reads the apps' files from STRINGS_APPS, set before it loads.
process.env.STRINGS_APPS = root;
const { check, write, LANGUAGES, androidDecode } = await import("./strings.mjs");

const folders = ["values", ...LANGUAGES.map((l) => l.android)];
beforeEach(() => {
  cpSync(join(repo, "shared/strings"), source, { recursive: true });
  for (const folder of folders) cpSync(join(repo, "android/app/src/main/res", folder, "strings.xml"), join(res, folder, "strings.xml"));
  cpSync(join(repo, "ios/UrBudget/Localizable.xcstrings"), xcstrings);
});
after(() => rmSync(root, { recursive: true, force: true }));

const readJson = (file) => JSON.parse(readFileSync(file, "utf8"));
const editSource = (code, edit) => {
  const file = join(source, `${code}.json`);
  const entries = readJson(file);
  edit(entries);
  writeFileSync(file, JSON.stringify(entries));
};
const androidText = (folder, name) => {
  const text = readFileSync(join(res, folder, "strings.xml"), "utf8");
  const m = new RegExp(`<string name="${name}">([^<]*)</string>`).exec(text);
  return m && androidDecode(m[1]);
};
const iosEntry = (key) => readJson(xcstrings).strings[key];

test("the apps' files agree with the source", () => {
  assert.deepEqual(check(source), []);
});

test("write adds a new string to every language of each app it names, and formats the source", () => {
  editSource("en", (e) => (e.test_greeting = { en: "Hello {name}", android: "test_greeting", ios: "Hello %@" }));
  for (const lang of LANGUAGES) editSource(lang.code, (e) => (e.test_greeting = lang.rtl ? "مرحبًا {name}" : `${lang.code} {name}`));
  assert.ok(check(source).some((p) => p.includes("isn't one line per string")));
  assert.ok(check(source).some((p) => p.startsWith('test_greeting android "test_greeting" [en]: missing')));
  write(source);
  assert.deepEqual(check(source), []);
  assert.equal(androidText("values", "test_greeting"), "Hello %1$s");
  assert.equal(androidText("values-de", "test_greeting"), "de %1$s");
  assert.equal(androidText("values-ar", "test_greeting"), "مرحبًا \u2068%1$s\u2069");
  const entry = iosEntry("Hello %@");
  assert.equal(entry.localizations.de.stringUnit.value, "de %@");
  assert.equal(entry.localizations.ar.stringUnit.value, "مرحبًا \u2068%@\u2069");
  assert.match(readFileSync(join(source, "en.json"), "utf8"), /^ {2}"test_greeting": \{"en":"Hello \{name\}","android":"test_greeting","ios":"Hello %@"\},$/m);
});

test("write changes only the translation that changed", () => {
  const before = readFileSync(join(res, "values-de/strings.xml"), "utf8");
  editSource("de", (e) => (e.account_add = "Konto anlegen"));
  write(source);
  const now = readFileSync(join(res, "values-de/strings.xml"), "utf8");
  assert.equal(androidText("values-de", "account_add"), "Konto anlegen");
  assert.equal(now.replace("Konto anlegen", ""), before.replace(/(<string name="account_add">)[^<]*/, "$1"));
  assert.equal(iosEntry("Add account").localizations.de.stringUnit.value, "Konto anlegen");
  assert.deepEqual(check(source), []);
});

test("a string the source no longer has goes from every app's files with write --prune", () => {
  const { account_add: meta } = readJson(join(source, "en.json"));
  editSource("en", (e) => delete e.account_add);
  for (const lang of LANGUAGES) editSource(lang.code, (e) => delete e.account_add);
  assert.ok(check(source).includes(`android/app/src/main/res/values-de/strings.xml: "account_add" isn't in shared/strings`));
  assert.ok(check(source).includes(`ios/UrBudget/Localizable.xcstrings: ${JSON.stringify(meta.ios)} isn't in shared/strings`));
  const { removed } = write(source, { prune: true });
  assert.deepEqual(removed, ['android "account_add" (14 files)', `ios ${JSON.stringify(meta.ios)} (ios/UrBudget/Localizable.xcstrings)`]);
  assert.deepEqual(check(source), []);
  for (const folder of folders) assert.equal(androidText(folder, "account_add"), null);
  assert.equal(iosEntry(meta.ios), undefined);
  readJson(xcstrings);
});

test("plain write writes nothing while an app's file has a string the source doesn't", () => {
  // As if added straight to strings.xml, and extracted by Xcode before it's in the source.
  const file = join(res, "values/strings.xml");
  const stray = '    <string name="test_stray">Stray</string>\n';
  writeFileSync(file, readFileSync(file, "utf8").replace("</resources>", `${stray}</resources>`));
  const catalog = readJson(xcstrings);
  catalog.strings["Just extracted"] = { extractionState: "manual" };
  writeFileSync(xcstrings, JSON.stringify(catalog, null, 2));
  editSource("de", (e) => (e.account_add = "Konto anlegen"));
  const files = [file, xcstrings, join(res, "values-de/strings.xml"), join(source, "de.json")];
  const before = files.map((f) => readFileSync(f, "utf8"));
  assert.deepEqual(check(source).filter((p) => p.includes("isn't in shared/strings")), [
    `android/app/src/main/res/values/strings.xml: "test_stray" isn't in shared/strings`,
    `ios/UrBudget/Localizable.xcstrings: "Just extracted" isn't in shared/strings`,
  ]);
  const { refused, changed } = write(source);
  assert.deepEqual(refused, ['android "test_stray" (android/app/src/main/res/values/strings.xml)', 'ios "Just extracted" (ios/UrBudget/Localizable.xcstrings)']);
  assert.deepEqual(changed, []);
  assert.deepEqual(files.map((f) => readFileSync(f, "utf8")), before, "nothing written, the source included");
});

test("Android's own resources stay as they are: fixed strings, language_code and arrays", () => {
  const file = join(res, "values-de/strings.xml");
  const own = '    <string name="test_fixed" translatable="false">UrBudget</string>\n' +
    '    <string-array name="test_array">\n        <item>Eins</item>\n    </string-array>\n';
  writeFileSync(file, readFileSync(file, "utf8").replace("</resources>", `${own}</resources>`));
  editSource("de", (e) => (e.account_add = "Konto hinzufügen!"));
  assert.deepEqual(check(source).filter((p) => /test_|language_code/.test(p)), []);
  write(source);
  assert.deepEqual(check(source), []);
  const text = readFileSync(file, "utf8");
  assert.ok(text.includes(own), "the app's own resources are still there");
  assert.match(text, /<string name="language_code">de<\/string>/);
});

test("write puts back iOS plural substitutions and Android plurals as they were", () => {
  const en = readJson(join(source, "en.json"));
  const [id, meta] = Object.entries(en).find(([, m]) => typeof m.en === "object" && m.en.plurals);
  const [, android] = Object.entries(en).find(([, m]) => typeof m.en === "object" && m.en.one && typeof m.android === "string");
  const original = { ios: iosEntry(meta.ios), ru: readFileSync(join(res, "values-ru/strings.xml"), "utf8") };
  const catalog = readJson(xcstrings);
  delete catalog.strings[meta.ios].localizations.ar;
  delete catalog.strings[meta.ios].localizations.en;
  writeFileSync(xcstrings, JSON.stringify(catalog, null, 2));
  const ru = join(res, "values-ru/strings.xml");
  writeFileSync(ru, original.ru.replace(new RegExp(`\\s*<plurals name="${android.android}">[\\s\\S]*?</plurals>`), ""));
  assert.ok(check(source).some((p) => p.startsWith(`${id} ios`)));
  write(source);
  assert.deepEqual(check(source), []);
  assert.deepEqual(iosEntry(meta.ios).localizations.ar, original.ios.localizations.ar);
  assert.deepEqual(iosEntry(meta.ios).localizations.en, original.ios.localizations.en);
  const forms = (text) => new RegExp(`<plurals name="${android.android}">([\\s\\S]*?)</plurals>`).exec(text)[1].match(/<item[^>]*>[^<]*<\/item>/g);
  assert.deepEqual(forms(readFileSync(ru, "utf8")), forms(original.ru));
});

test("the source keeps each app's rules, and one key is one string", () => {
  editSource("ar", (e) => (e.account_balance_starts = "يبدأ عند"));
  editSource("en", (e) => (e.account_close.ios = e.account_add.ios));
  const problems = check(source);
  assert.ok(problems.some((p) => p.startsWith("account_balance_starts [ar]: for desktop, placeholders")));
  assert.ok(problems.some((p) => p.startsWith("account_balance_starts [ar]: for android, arguments")));
  assert.ok(problems.some((p) => p.startsWith("account_balance_starts [ar]: for ios, argument 1 is missing")));
  assert.ok(problems.includes(`account_close: ios key "Add account" is account_add's already`));
});
