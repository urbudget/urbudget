// One catalog for every word the desktop, Android and iOS apps show: shared/strings/.
//
//   node scripts/strings.mjs check      lists every place an app's files disagree with the source; exits 1 if any
//   node scripts/strings.mjs write      writes the source into the Android and iOS files, changing only what differs
//   node scripts/strings.mjs write --prune   also takes out the strings those files hold that the source doesn't
//
// The source is shared/strings/en.json, one line per string: its id, the English and the key each
// app that shows it uses ({"en": …, "desktop": …, "android": …, "ios": …}; a string one app shows
// names only that app), and shared/strings/<language>.json, the same ids with that language's text.
// Placeholders are {name}, as on desktop; a count's English and translations are its plural forms
// ({"one": …, "other": …}). An iOS string with plural substitutions ("%lld of %lld payees") is
// {"text": "{arg1} of {payees}", "plurals": {"payees": {"one": "{count} payee", …}}}: each
// substitution's forms, with {count} for its number. Each app's English decides which argument a
// name is there (by order of appearance), so Android's %2$s and iOS's %lld stay as they are; in an
// App Intents parameter summary, {name} is iOS's ${name}.
//
// The desktop reads shared/strings itself (desktop/src/i18n/index.ts), by each string's desktop key.
// `write` writes Android's res/values*/strings.xml and iOS's Localizable.xcstrings in place: it
// changes the values that differ and adds the strings a file lacks. A string a file holds that the
// source doesn't (added straight to strings.xml, or just extracted by Xcode) stops it before it
// writes anything, so no work is lost; `write --prune` takes those out. Everything else stays byte
// for byte: comments, order, iOS's translator comments, Android's translatable="false" strings and
// language_code, and the plural forms Android keeps beyond a language's own (Spanish "many",
// "1 millón de …"). Each file is read again just before it is written. `write` also puts the
// source's own files in order (one line per string, sorted by id), which `check` requires.
// docs/LOCALIZATION.md says how to add, change and remove a string.
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const repo = join(dirname(fileURLToPath(import.meta.url)), "..");
// STRINGS_APPS lets a test point the apps' files at a copy.
const APPS_ROOT = process.env.STRINGS_APPS ?? repo;
const SOURCE = join(repo, "shared/strings");
const ANDROID = join(APPS_ROOT, "android/app/src/main/res");
const IOS = join(APPS_ROOT, "ios/UrBudget/Localizable.xcstrings");

// The plural forms each language needs, as the apps' own tests require them. A form listed in
// canDropCount may leave the count out ("one category", «فئة واحدة»).
export const LANGUAGES = [
  { code: "ar", android: "values-ar", forms: ["zero", "one", "two", "few", "many", "other"], rtl: true },
  { code: "de", android: "values-de", forms: ["one", "other"] },
  { code: "es", android: "values-es", forms: ["one", "other"] },
  { code: "fr", android: "values-fr", forms: ["one", "other"], zeroUsesOne: true },
  { code: "it", android: "values-it", forms: ["one", "other"] },
  { code: "ja", android: "values-ja", forms: ["other"] },
  { code: "ko", android: "values-ko", forms: ["other"] },
  { code: "pl", android: "values-pl", forms: ["one", "few", "many", "other"] },
  { code: "pt-BR", android: "values-pt-rBR", forms: ["one", "other"], zeroUsesOne: true },
  { code: "ru", android: "values-ru", forms: ["one", "few", "many", "other"], oneNeedsCount: true },
  { code: "tr", android: "values-tr", forms: ["one", "other"] },
  { code: "zh-Hans", android: "values-b+zh+Hans", forms: ["other"] },
  { code: "zh-Hant", android: "values-b+zh+Hant", forms: ["other"] },
];
const ENGLISH = { code: "en", android: "values", forms: ["one", "other"] };
const FORM_ORDER = ["zero", "one", "two", "few", "many", "other"];
// Android strings that aren't words to translate: the language's own code, sent to the engine.
const ANDROID_OWN = new Set(["language_code"]);

const canDropCount = (lang, form) =>
  lang.rtl ? ["zero", "one", "two"].includes(form) : !lang.zeroUsesOne && !lang.oneNeedsCount && form === "one";
const isObject = (value) => value !== null && typeof value === "object";
/** Text with plural substitutions: {text, plurals} in the source, {text, substitutions} in iOS's syntax. */
const isSubst = (value) => isObject(value) && typeof value.text === "string";
const isPlural = (value) => isObject(value) && !isSubst(value);
const kindOf = (value) => (isSubst(value) ? "subst" : isPlural(value) ? "plural" : "string");
const KIND_NAMES = { string: "plain text", plural: "plural forms", subst: "text with plural substitutions" };
const orderForms = (forms) => Object.fromEntries(FORM_ORDER.filter((f) => f in forms).map((f) => [f, forms[f]]));
const mapForms = (forms, fn) => orderForms(Object.fromEntries(Object.entries(forms).map(([f, t]) => [f, fn(t)])));

// Isolates: Arabic keeps names and amounts in their own direction. Android and iOS write
// U+2068 … U+2069 around arguments in the text; desktop adds them when it fills a placeholder.
const FSI = "\u2068";
const PDI = "\u2069";
const INVISIBLE = /[\u061c\u200b-\u200f\u202a-\u202e\u2060\u2066-\u2069\ufeff\u2028\u2029]/g;
const INVISIBLE_CHAR = new RegExp(INVISIBLE.source);
const hex = (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0");

// ---------------------------------------------------------------------------------------------
// Placeholders. A text is parsed into parts: literal strings and {arg, spec} placeholders, where
// arg is a desktop or source name, or an Android or iOS argument number.

function pushText(parts, text) {
  if (!text) return;
  if (typeof parts[parts.length - 1] === "string") parts[parts.length - 1] += text;
  else parts.push(text);
}

/** Desktop and source text: `{name}`. */
export function namedParts(text) {
  const parts = [];
  let last = 0;
  for (const m of text.matchAll(/\{(\w+)\}/g)) {
    pushText(parts, text.slice(last, m.index));
    parts.push({ arg: m[1] });
    last = m.index + m[0].length;
  }
  pushText(parts, text.slice(last));
  return parts;
}

const ANDROID_ARG = /%(?:(\d+)\$)?([-#+0,(]*\d*(?:\.\d+)?)([a-zA-Z%])/g;
// iOS: %@, %lld, %2$@ and %#@name@ (a plural substitution); and ${name}, an App Intents parameter
// in a parameter summary ("${show} ${categories}"), which the source writes {name}.
const IOS_ARG = /%(?:(\d+)\$)?(#@(\w+)@|lld|llu|ld|lu|lf|d|u|f|@|%)|\$\{(\w+)\}/g;

/** Android or iOS format text. Unformatted text (no arguments in its English) is all literal. */
function formatParts(text, formatted, pattern, platform) {
  if (!formatted) return [text];
  const parts = [];
  let last = 0;
  let next = 1;
  for (const m of text.matchAll(pattern)) {
    pushText(parts, text.slice(last, m.index));
    last = m.index + m[0].length;
    if (platform === "ios" && m[4]) {
      parts.push({ arg: "$" + m[4], spec: "token" });
      continue;
    }
    const spec = platform === "android" ? m[2] + m[3] : m[2];
    if (spec === "%") pushText(parts, "%");
    else if (platform === "ios" && m[3]) parts.push({ arg: m[1] ? Number(m[1]) : next++, spec, substitution: m[3] });
    else parts.push({ arg: m[1] ? Number(m[1]) : next++, spec, positional: Boolean(m[1]) });
  }
  pushText(parts, text.slice(last));
  return parts;
}
const androidParts = (text, formatted) => formatParts(text, formatted, ANDROID_ARG, "android");
const iosParts = (text, formatted) => formatParts(text, formatted, IOS_ARG, "ios");
const partsOf = (platform, text, formatted) =>
  platform === "desktop" ? namedParts(text) : platform === "android" ? androidParts(text, formatted) : iosParts(text, formatted);

const argsIn = (parts) => parts.filter((p) => typeof p !== "string");
const iosKind = (spec) => (spec === "@" ? "object" : spec === "token" ? "token" : /f$/.test(spec) ? "float" : "integer");

/**
 * Which app argument each source name is, from the app's English: the names of the source's
 * English and the arguments of the app's, paired in order of appearance. Null when they don't pair.
 */
function bindArgs(sourceEnglish, appParts) {
  const names = argsIn(namedParts(sourceEnglish));
  const args = argsIn(appParts);
  if (names.length !== args.length || args.some((a) => a.substitution)) return null;
  const byName = new Map();
  const byArg = new Map();
  for (let i = 0; i < names.length; i++) {
    const name = names[i].arg;
    const arg = args[i];
    if (byName.has(name) && byName.get(name).arg !== arg.arg) return null;
    if (byArg.has(arg.arg) && byArg.get(arg.arg) !== name) return null;
    byName.set(name, { arg: arg.arg, spec: arg.spec });
    byArg.set(arg.arg, name);
  }
  return { byName, byArg, count: byArg.size };
}

/** Arguments for an app that has no English for the string yet: numbered in order of appearance. */
function newBinding(platform, sourceEnglish, plural) {
  const byName = new Map();
  const byArg = new Map();
  for (const { arg: name } of argsIn(namedParts(sourceEnglish))) {
    if (byName.has(name)) continue;
    const arg = platform === "desktop" ? name : byName.size + 1;
    const spec = platform === "android" ? "s" : plural && name === "count" ? "lld" : "@";
    byName.set(name, { arg, spec });
    byArg.set(arg, name);
  }
  return { byName, byArg, count: byArg.size };
}

const desktopBinding = (sourceEnglish) => newBinding("desktop", sourceEnglish, false);

/**
 * iOS arguments for text with plural substitutions: the source's names paired in order of appearance
 * with the English localization's arguments (%1$lld, %2$#@payees@), or, before the file has one,
 * with the key's (%lld of %lld payees). A substitution keeps its name. Null when they don't pair.
 */
function substBinding(sourceEnglish, fileEnglish, key) {
  const names = argsIn(namedParts(sourceEnglish.text)).map((p) => p.arg);
  const fromFile = fileEnglish?.kind === "subst";
  const args = argsIn(iosParts(fromFile ? fileEnglish.value.text : key, true));
  if (names.length !== args.length) return null;
  const byName = new Map();
  const byArg = new Map();
  for (let i = 0; i < names.length; i++) {
    const name = names[i];
    const arg = args[i];
    const subst = Object.hasOwn(sourceEnglish.plurals, name);
    if (arg.substitution ? arg.substitution !== name : fromFile && subst) return null;
    const spec = arg.substitution ? fileEnglish.value.substitutions[name]?.formatSpecifier : arg.spec;
    if (!spec || (byName.has(name) && byName.get(name).arg !== arg.arg) || (byArg.has(arg.arg) && byArg.get(arg.arg) !== name)) return null;
    byName.set(name, subst ? { arg: arg.arg, spec: `#@${name}@`, subst: true, formatSpecifier: spec } : { arg: arg.arg, spec });
    byArg.set(arg.arg, name);
  }
  return { byName, byArg, count: byArg.size, subst: true };
}

class Mismatch extends Error {}

/** App text to source text: arguments become names; isolates around them go. */
function toSource(platform, text, binding, formatted) {
  let out = "";
  for (const part of partsOf(platform, text, formatted)) {
    if (typeof part === "string") out += part;
    else if (part.substitution) {
      if (!binding.subst || binding.byArg.get(part.arg) !== part.substitution) throw new Mismatch(`uses a substitution (%#@${part.substitution}@)`);
      out += `{${part.substitution}}`;
    } else if (!binding.byArg.has(part.arg)) throw new Mismatch(`has ${platform === "desktop" ? `{${part.arg}}` : `argument ${part.arg}`}, which the English doesn't`);
    else {
      const name = binding.byArg.get(part.arg);
      const expected = binding.byName.get(name).spec;
      if (platform === "android" && part.spec !== expected) throw new Mismatch(`writes argument ${part.arg} as %${part.spec}, the English as %${expected}`);
      if (platform === "ios" && iosKind(part.spec) !== iosKind(expected)) throw new Mismatch(`writes argument ${part.arg} as %${part.spec}, the English as %${expected}`);
      out += `{${name}}`;
    }
  }
  return out.replace(/\u2068(\{\w+\})\u2069/g, "$1");
}

/** Source text to app text. */
function fromSource(platform, text, binding, { formatted, lang, positional = false }) {
  const parts = namedParts(text);
  const ids = argsIn(parts).map((p) => binding.byName.get(p.arg)?.arg);
  // iOS numbers arguments when they aren't simply 1, 2, 3… in order (a translation may reorder or drop one).
  const inOrder = ids.length === binding.count && ids.every((id, i) => id === i + 1);
  let out = "";
  parts.forEach((part, i) => {
    if (typeof part === "string") {
      out += formatted && platform !== "desktop" ? part.replaceAll("%", "%%") : part;
      return;
    }
    const bound = binding.byName.get(part.arg);
    if (!bound) throw new Mismatch(`has {${part.arg}}, which the English doesn't`);
    let arg;
    if (platform === "desktop") arg = `{${part.arg}}`;
    else if (platform === "android") arg = `%${bound.arg}$${bound.spec}`;
    else if (bound.spec === "token") arg = `\${${bound.arg.slice(1)}}`;
    else arg = positional || !inOrder ? `%${bound.arg}$${bound.spec}` : `%${bound.spec}`;
    const before = typeof parts[i - 1] === "string" ? parts[i - 1] : "";
    const after = typeof parts[i + 1] === "string" ? parts[i + 1] : "";
    const isolated = /[\u2066-\u2068]$/.test(before) && after.startsWith(PDI);
    const isolate = lang?.rtl && !isolated && (platform === "android" || (platform === "ios" && bound.spec === "@"));
    out += isolate ? FSI + arg + PDI : arg;
  });
  return out;
}

/** A substitution's plural form, iOS to source: %arg is {count}. */
function formToSource(text) {
  return text.replace(/%arg|%%|%/g, (m) => {
    if (m === "%arg") return "{count}";
    if (m === "%%") return "%";
    throw new Mismatch("has an argument other than %arg in a plural substitution");
  });
}
/** A substitution's plural form, source to iOS. */
function formFromSource(text) {
  return text.replaceAll("%", "%%").replace(/\{(\w+)\}/g, (m, name) => {
    if (name === "count") return "%arg";
    throw new Mismatch(`has {${name}} in a plural substitution, where only {count} is its number`);
  });
}

/** A value (text, plural forms, or text with substitutions) through toSource. */
function valueToSource(platform, value, binding, formatted) {
  if (isSubst(value)) {
    const text = toSource(platform, value.text, binding, true);
    const plurals = Object.fromEntries(Object.entries(value.substitutions).map(([name, s]) => [name, mapForms(s.forms, formToSource)]));
    return { text, plurals };
  }
  if (!isPlural(value)) return toSource(platform, value, binding, formatted);
  return mapForms(value, (t) => toSource(platform, t, binding, formatted));
}

function renderValue(platform, value, binding, formatted, lang, positional) {
  if (isSubst(value)) {
    if (!binding.subst) throw new Mismatch(`has plural substitutions, which only iOS writes`);
    const text = fromSource(platform, value.text, binding, { formatted: true, lang, positional: true });
    const substitutions = {};
    for (const [name, forms] of Object.entries(value.plurals)) {
      const bound = binding.byName.get(name);
      if (!bound?.subst) throw new Mismatch(`has a ${name} substitution, which the English doesn't`);
      substitutions[name] = { argNum: bound.arg, formatSpecifier: bound.formatSpecifier, forms: mapForms(forms, formFromSource) };
    }
    return { text, substitutions };
  }
  if (!isPlural(value)) return fromSource(platform, value, binding, { formatted, lang, positional });
  return mapForms(value, (t) => fromSource(platform, t, binding, { formatted, lang, positional }));
}

// ---------------------------------------------------------------------------------------------
// Each platform's own rules, as its tests check them (desktop catalog.test.ts, Android
// StringResourcesTest, ios/scripts/check-translations.mjs), applied to a value in that app's syntax.

/** Problems with `value` (app syntax) as the `lang` translation of `english` (app syntax); `key` is the app's. */
function platformRules(platform, lang, english, value, key) {
  const problems = [];
  if (kindOf(english) !== kindOf(value)) return [`is ${KIND_NAMES[kindOf(value)]}, the English ${KIND_NAMES[kindOf(english)]}`];
  const iosArgs = (t) => {
    const found = new Map();
    let next = 1;
    for (const m of t.matchAll(IOS_ARG)) {
      if (m[4]) found.set("$" + m[4], "token");
      if (m[4] || m[2] === "%") continue;
      found.set(m[1] ? Number(m[1]) : next++, iosKind(m[2]));
    }
    return found;
  };
  if (isSubst(english)) {
    // iOS only (check-translations.mjs): the text's arguments, then each substitution's forms.
    if (!value.text.trim()) problems.push("empty");
    const expected = iosArgs(english.text);
    const given = iosArgs(value.text);
    for (const [position, kind] of given) if (expected.get(position) !== kind) problems.push(`argument ${position} doesn't match the English`);
    for (const position of expected.keys()) if (!given.has(position)) problems.push(`argument ${position} is missing`);
    for (const name of Object.keys(value.substitutions)) if (!(name in english.substitutions)) problems.push(`has a ${name} substitution, which the English doesn't`);
    for (const name of Object.keys(english.substitutions)) {
      const forms = value.substitutions[name]?.forms;
      if (!forms) {
        problems.push(`has no ${name} substitution`);
        continue;
      }
      for (const form of lang.forms) {
        const text = forms[form];
        if (text === undefined || !text.trim()) problems.push(`empty (${name}, ${form})`);
        else if (!text.includes("%arg") && !canDropCount(lang, form)) problems.push(`%arg is missing (${name}, ${form})`);
      }
    }
    if (lang.rtl && /[٠-٩]/.test(JSON.stringify(value))) problems.push("Arabic-Indic digits");
    return problems;
  }
  const plural = isPlural(english);
  const forms = plural ? lang.forms : [""];
  const textOf = (form) => (plural ? value[form] : value);
  for (const form of forms) {
    const text = textOf(form);
    const at = form ? ` (${form})` : "";
    if (text === undefined || !text.trim()) {
      problems.push(`empty${at}`);
      continue;
    }
    if (platform === "desktop") {
      const names = (t) => new Set([...t.matchAll(/\{(\w+)\}/g)].map((m) => m[1]));
      const want = names(plural ? english.other : english);
      const got = names(text);
      const drop = plural && canDropCount(lang, form);
      const extra = [...got].filter((n) => !want.has(n));
      const missing = [...want].filter((n) => !got.has(n) && !(drop && n === "count"));
      if (extra.length || missing.length) problems.push(`placeholders${at}: ${[...got].join(",")} for ${[...want].join(",")}`);
      if (lang.rtl && /[؀-ۿ] ?[,;?]|[,;?] ?[؀-ۿ]/.test(text)) problems.push(`English punctuation in Arabic${at}`);
    } else if (platform === "android") {
      const args = (t) => new Set([...t.matchAll(ANDROID_ARG)].filter((m) => m[3] !== "%").map((m) => m[0]));
      const all = new Set((plural ? Object.values(english) : [english]).flatMap((t) => [...args(t)]));
      const got = args(text);
      const needed = [...all].filter((a) => !(plural && canDropCount(lang, form) && a === "%1$s"));
      if ([...got].some((a) => !all.has(a)) || needed.some((a) => !got.has(a))) problems.push(`arguments${at}: ${[...got].join(",")} for ${[...all].join(",")}`);
      // As StringResourcesTest: a date pattern ("EEEE، d MMMM yyyy") is a code, not a sentence.
      if (lang.rtl && !key?.startsWith("date_pattern_")) {
        const outside = text.replace(/[\u2066\u2067\u2068][^\u2069]*\u2069/g, "");
        if (text.includes("→")) problems.push(`points right${at}`);
        if (/\d[\d,.]*\s?[-%+]|[-+]\d/.test(outside.replace(/%\d+\$s/g, ""))) problems.push(`has a figure to isolate${at}`);
        const first = [...outside].find((c) => /\p{L}/u.test(c));
        if (first && !/[\u0600-\u06ff\u0750-\u077f\u08a0-\u08ff\ufb50-\ufdff\ufe70-\ufefc]/.test(first)) problems.push(`starts left to right${at}`);
      }
    } else {
      const expected = iosArgs(plural ? english.other : english);
      const given = iosArgs(text);
      for (const [position, kind] of given) if (expected.get(position) !== kind) problems.push(`argument ${position}${at} doesn't match the English`);
      for (const [position, kind] of expected) {
        if (!given.has(position) && !(plural && canDropCount(lang, form) && kind !== "object")) problems.push(`argument ${position} is missing${at}`);
      }
      if (lang.rtl && /[٠-٩]/.test(text)) problems.push(`Arabic-Indic digits${at}`);
    }
  }
  return problems;
}

// ---------------------------------------------------------------------------------------------
// Android: res/values*/strings.xml, <string name> and <plurals name><item quantity>.

const JAVA_SPACE = /[\t\n\u000b\f\r\u001c-\u001f \u1680\u2000-\u2006\u2008-\u200a\u2028\u2029\u205f\u3000]/;

/** The text Android reads from an element's content: entities, then its escapes, quotes and spaces. */
export function androidDecode(raw) {
  const xml = raw.replace(/&(amp|lt|gt|quot|apos|#\d+|#x[0-9a-fA-F]+);/g, (_, e) =>
    ({ amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" })[e] ?? String.fromCodePoint(e[1] === "x" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10)),
  );
  // As StringFile.unescape in the Android unit tests (EnglishWords.kt).
  let out = "";
  let quoted = false;
  let space = false;
  let firstQuoted = -1;
  let lastQuoted = -1;
  for (let i = 0; i < xml.length; i++) {
    const c = xml[i];
    if (c === "\\" && i + 1 < xml.length) {
      space = false;
      const n = xml[i + 1];
      if (n === "n") out += "\n";
      else if (n === "t") out += "\t";
      else if (n === "u") {
        out += String.fromCharCode(parseInt(xml.slice(i + 2, i + 6), 16));
        i += 4;
      } else out += n;
      i++;
    } else if (c === '"') quoted = !quoted;
    else if (!quoted && JAVA_SPACE.test(c)) {
      if (!space) out += " ";
      space = true;
    } else {
      if (quoted) {
        if (firstQuoted < 0) firstQuoted = out.length;
        lastQuoted = out.length;
      }
      out += c;
      space = false;
    }
  }
  let from = 0;
  while (from < out.length && JAVA_SPACE.test(out[from])) from++;
  if (firstQuoted >= 0) from = Math.min(from, firstQuoted);
  let to = out.length - 1;
  while (to >= 0 && JAVA_SPACE.test(out[to])) to--;
  to = Math.max(to, lastQuoted);
  return to < from ? "" : out.slice(from, to + 1);
}

/** Text as an element's content, in the files' own style (\' and \u2068 escapes). */
export function androidEncode(text) {
  let out = "";
  for (const c of text) {
    if (c === "\\") out += "\\\\";
    else if (c === "'") out += "\\'";
    else if (c === '"') out += '\\"';
    else if (c === "\n") out += "\\n";
    else if (c === "\t") out += "\\t";
    else if (c === "&") out += "&amp;";
    else if (c === "<") out += "&lt;";
    else if (INVISIBLE_CHAR.test(c)) out += hex(c);
    else out += c;
  }
  if (/^[@?]/.test(out)) out = "\\" + out;
  // Spaces at either end, or several together, would be dropped without quotes.
  if (/^\s|\s$|\s\s/.test(text)) out = `"${out}"`;
  return out;
}

const attrs = (text) => Object.fromEntries([...text.matchAll(/([\w:]+)="([^"]*)"/g)].map((m) => [m[1], m[2]]));

function readAndroid(file, text) {
  // Comments keep their length, so positions in the masked text are positions in the file.
  const masked = text.replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, " "));
  const strings = new Map();
  const plurals = new Map();
  const duplicates = [];
  for (const m of masked.matchAll(/<string(\s[^>]*)?>([\s\S]*?)<\/string>|<plurals(\s[^>]*)>([\s\S]*?)<\/plurals>/g)) {
    const open = m.index + m[0].indexOf(">") + 1;
    if (m[2] !== undefined) {
      const a = attrs(m[1] ?? "");
      const raw = text.slice(open, open + m[2].length);
      if (strings.has(a.name) || plurals.has(a.name)) duplicates.push(a.name);
      strings.set(a.name, { start: m.index, end: m.index + m[0].length, contentStart: open, contentEnd: open + m[2].length, raw, value: androidDecode(raw), fixed: a.translatable === "false" });
    } else {
      const a = attrs(m[3]);
      const items = new Map();
      for (const item of m[4].matchAll(/<item(\s[^>]*)>([\s\S]*?)<\/item>/g)) {
        const start = open + item.index + item[0].indexOf(">") + 1;
        const raw = text.slice(start, start + item[2].length);
        items.set(attrs(item[1]).quantity, { contentStart: start, contentEnd: start + item[2].length, raw, value: androidDecode(raw) });
      }
      if (strings.has(a.name) || plurals.has(a.name)) duplicates.push(a.name);
      plurals.set(a.name, { start: m.index, end: m.index + m[0].length, items });
    }
  }
  const close = text.lastIndexOf("</resources>");
  if (close < 0) throw new Error(`${file}: no </resources>`);
  return { file, text, strings, plurals, close, duplicates };
}

function androidValue(doc, name) {
  if (doc.strings.has(name)) return { kind: "string", value: doc.strings.get(name).value };
  if (doc.plurals.has(name)) return { kind: "plural", value: orderForms(Object.fromEntries([...doc.plurals.get(name).items].map(([q, item]) => [q, item.value]))) };
  return null;
}

/** The names `write` and `check` look after: all but translatable="false" strings and ANDROID_OWN. */
const androidWords = (doc) => [...doc.strings.keys(), ...doc.plurals.keys()].filter((name) => !doc.strings.get(name)?.fixed && !ANDROID_OWN.has(name));

function androidPluralElement(name, forms, indent) {
  const items = Object.entries(forms).map(([q, t]) => `${indent}    <item quantity="${q}">${androidEncode(t)}</item>`);
  return `<plurals name="${name}">\n${items.join("\n")}\n${indent}</plurals>`;
}

function androidEdits(doc, name, value) {
  const indentAt = (pos) => /^[ \t]*/.exec(doc.text.slice(doc.text.lastIndexOf("\n", pos - 1) + 1))[0];
  if (!doc.strings.has(name) && !doc.plurals.has(name)) {
    const lineStart = doc.text.lastIndexOf("\n", doc.close - 1) + 1;
    const element = isPlural(value) ? androidPluralElement(name, value, "    ") : `<string name="${name}">${androidEncode(value)}</string>`;
    return [{ start: lineStart, end: lineStart, text: `    ${element}\n` }];
  }
  const s = doc.strings.get(name);
  const p = doc.plurals.get(name);
  if (!isPlural(value)) {
    if (s) return [{ start: s.contentStart, end: s.contentEnd, text: androidEncode(value) }];
    return [{ start: p.start, end: p.end, text: `<string name="${name}">${androidEncode(value)}</string>` }];
  }
  if (!p) return [{ start: s.start, end: s.end, text: androidPluralElement(name, value, indentAt(s.start)) }];
  if (p.items.size === Object.keys(value).length && Object.keys(value).every((q) => p.items.has(q))) {
    return Object.entries(value)
      .filter(([q, t]) => p.items.get(q).value !== t)
      .map(([q, t]) => ({ start: p.items.get(q).contentStart, end: p.items.get(q).contentEnd, text: androidEncode(t) }));
  }
  return [{ start: p.start, end: p.end, text: androidPluralElement(name, value, indentAt(p.start)) }];
}

/** Takes the element `start`…`end` out of `text`: its lines, when nothing else is on them. */
function lineRemoval(text, start, end) {
  const lineStart = text.lastIndexOf("\n", start - 1) + 1;
  const lineEnd = text.indexOf("\n", end);
  if (!text.slice(lineStart, start).trim() && lineEnd >= 0 && !text.slice(end, lineEnd).trim()) return [{ start: lineStart, end: lineEnd + 1, text: "" }];
  return [{ start, end, text: "" }];
}

function androidRemoval(doc, name) {
  const element = doc.strings.get(name) ?? doc.plurals.get(name);
  return element ? lineRemoval(doc.text, element.start, element.end) : [];
}

// ---------------------------------------------------------------------------------------------
// iOS: Localizable.xcstrings, a JSON string catalog. Read with each value's position, so a write
// replaces only the values it changes.

export function parseJson(text, file = "JSON") {
  let i = 0;
  const fail = (what) => {
    throw new Error(`${file}:${text.slice(0, i).split("\n").length}: ${what}`);
  };
  const ws = () => {
    for (;;) {
      const c = text.charCodeAt(i);
      if (c === 32 || c === 10 || c === 13 || c === 9) i++;
      else return;
    }
  };
  const str = () => {
    const start = i++;
    for (;;) {
      const c = text.charCodeAt(i);
      if (c === 34) break;
      if (Number.isNaN(c)) fail("unterminated string");
      i += c === 92 ? 2 : 1;
    }
    i++;
    return { type: "string", start, end: i, value: JSON.parse(text.slice(start, i)) };
  };
  const value = () => {
    ws();
    const start = i;
    const c = text[i];
    if (c === "{") {
      i++;
      const props = new Map();
      const duplicates = [];
      ws();
      if (text[i] === "}") return (i++, { type: "object", start, end: i, props, last: null, duplicates });
      let last = null;
      for (;;) {
        ws();
        if (text[i] !== '"') fail("expected a key");
        const key = str();
        ws();
        if (text[i] !== ":") fail("expected :");
        i++;
        const v = value();
        last = { key, value: v };
        if (props.has(key.value)) duplicates.push(key.value);
        props.set(key.value, last);
        ws();
        if (text[i] === ",") i++;
        else if (text[i] === "}") return (i++, { type: "object", start, end: i, props, last, duplicates });
        else fail("expected , or }");
      }
    }
    if (c === "[") {
      i++;
      const items = [];
      ws();
      if (text[i] === "]") return (i++, { type: "array", start, end: i, items });
      for (;;) {
        items.push(value());
        ws();
        if (text[i] === ",") i++;
        else if (text[i] === "]") return (i++, { type: "array", start, end: i, items });
        else fail("expected , or ]");
      }
    }
    if (c === '"') return str();
    const m = /-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null/y;
    m.lastIndex = i;
    const r = m.exec(text) ?? fail("unexpected character");
    i = m.lastIndex;
    return { type: "literal", start, end: i, value: JSON.parse(r[0]) };
  };
  const root = value();
  ws();
  if (i !== text.length) fail("text after the end");
  return root;
}

const prop = (node, ...path) => {
  for (const key of path) node = node?.type === "object" ? node.props.get(key)?.value : undefined;
  return node;
};
const plain = (node) =>
  node.type === "object" ? Object.fromEntries([...node.props].map(([k, p]) => [k, plain(p.value)])) : node.type === "array" ? node.items.map(plain) : node.value;

function readIos(file, text) {
  const root = parseJson(text, file);
  const strings = prop(root, "strings");
  if (!strings) throw new Error(`${file}: no "strings"`);
  return { file, text, root, strings };
}

/**
 * One localization: { kind: "string" | "plural" | "subst" | "device", value, node }. A "subst"
 * value is { text, substitutions: { name: { argNum, formatSpecifier, forms } } }.
 */
function iosLocalization(doc, key, lang) {
  const node = prop(doc.strings, key, "localizations", lang);
  if (!node) return null;
  if (prop(node, "variations", "device")) return { kind: "device", node };
  const unitValue = (unit) => prop(unit, "stringUnit", "value")?.value ?? "";
  const pluralForms = (plural) => orderForms(Object.fromEntries([...plural.props].map(([form, p]) => [form, unitValue(p.value)])));
  const substitutions = prop(node, "substitutions");
  if (substitutions) {
    const value = { text: unitValue(node), substitutions: {} };
    for (const [name, p] of substitutions.props) {
      const s = p.value;
      value.substitutions[name] = { argNum: prop(s, "argNum")?.value, formatSpecifier: prop(s, "formatSpecifier")?.value, forms: pluralForms(prop(s, "variations", "plural") ?? { props: new Map() }) };
    }
    return { kind: "subst", value, node };
  }
  const plural = prop(node, "variations", "plural");
  if (plural) return { kind: "plural", value: pluralForms(plural), node };
  const unit = prop(node, "stringUnit", "value");
  return unit ? { kind: "string", value: unit.value, node } : null;
}

const stringUnit = (value) => ({ stringUnit: { state: "translated", value } });
function iosLocalizationJson(value) {
  if (isSubst(value)) {
    const substitutions = Object.fromEntries(
      Object.entries(value.substitutions).map(([name, s]) => [
        name,
        { argNum: s.argNum, formatSpecifier: s.formatSpecifier, variations: { plural: Object.fromEntries(Object.entries(s.forms).map(([f, t]) => [f, stringUnit(t)])) } },
      ]),
    );
    return { ...stringUnit(value.text), substitutions };
  }
  return isPlural(value) ? { variations: { plural: Object.fromEntries(Object.entries(value).map(([f, t]) => [f, stringUnit(t)])) } } : stringUnit(value);
}

/** JSON for a value nested at the indentation of the line `at` starts on, as the file writes it. */
function nestedJson(text, at, value) {
  const indent = /^[ ]*/.exec(text.slice(text.lastIndexOf("\n", at - 1) + 1))[0];
  return JSON.stringify(value, null, 2).replaceAll("\n", "\n" + indent);
}

/** Edits that add `key: value` as the object's last property. */
function jsonInsert(doc, object, key, value) {
  if (!object.last) {
    const indent = /^[ ]*/.exec(doc.text.slice(doc.text.lastIndexOf("\n", object.start - 1) + 1))[0] + "  ";
    const body = JSON.stringify(value, null, 2).replaceAll("\n", "\n" + indent);
    return [{ start: object.start, end: object.end, text: `{\n${indent}${JSON.stringify(key)}: ${body}\n${indent.slice(2)}}` }];
  }
  const at = object.last.key.start;
  const indent = /^[ ]*/.exec(doc.text.slice(doc.text.lastIndexOf("\n", at - 1) + 1))[0];
  return [{ start: object.last.value.end, end: object.last.value.end, text: `,\n${indent}${JSON.stringify(key)}: ${nestedJson(doc.text, at, value)}` }];
}

/** Edits that take `keys` out of the object, each with the comma before it (or, before any kept, after it). */
function jsonRemove(object, keys) {
  const props = [...object.props.values()];
  if (props.every((p) => keys.has(p.key.value))) return props.length ? [{ start: object.start + 1, end: object.end - 1, text: "" }] : [];
  const firstKept = props.findIndex((p) => !keys.has(p.key.value));
  return props.flatMap((p, i) => {
    if (!keys.has(p.key.value)) return [];
    return i < firstKept ? [{ start: p.key.start, end: props[i + 1].key.start, text: "" }] : [{ start: props[i - 1].value.end, end: p.value.end, text: "" }];
  });
}

/** Edits for one key: `values` maps a language ("en" too) to its text or plural forms. */
function iosKeyEdits(doc, key, values) {
  const entry = prop(doc.strings, key);
  const ordered = (codes) => ["en", ...LANGUAGES.map((l) => l.code)].filter((c) => codes.includes(c));
  if (!entry) {
    const localizations = Object.fromEntries(ordered(Object.keys(values)).map((c) => [c, iosLocalizationJson(values[c])]));
    return jsonInsert(doc, doc.strings, key, { localizations });
  }
  if (!prop(entry, "localizations")) {
    const localizations = Object.fromEntries(ordered(Object.keys(values)).map((c) => [c, iosLocalizationJson(values[c])]));
    return jsonInsert(doc, entry, "localizations", localizations);
  }
  return ordered(Object.keys(values)).flatMap((code) => iosEdits(doc, key, code, values[code]));
}

function iosEdits(doc, key, lang, value) {
  const localizations = prop(doc.strings, key, "localizations");
  const current = iosLocalization(doc, key, lang);
  if (!current) {
    const node = localizations.props.get(lang);
    if (node) return [{ start: node.value.start, end: node.value.end, text: nestedJson(doc.text, node.key.start, iosLocalizationJson(value)) }];
    return jsonInsert(doc, localizations, lang, iosLocalizationJson(value));
  }
  const translated = (unit) => prop(unit, "stringUnit", "state")?.value === "translated";
  if (kindOf(value) === "string" && current.kind === "string" && translated(current.node)) {
    const node = prop(current.node, "stringUnit", "value");
    return [{ start: node.start, end: node.end, text: JSON.stringify(value) }];
  }
  if (kindOf(value) === "plural" && current.kind === "plural") {
    const plural = prop(current.node, "variations", "plural");
    const same = plural.props.size === Object.keys(value).length && Object.keys(value).every((f) => plural.props.has(f) && translated(plural.props.get(f).value));
    if (same) {
      return Object.entries(value)
        .filter(([f, t]) => current.value[f] !== t)
        .map(([f, t]) => {
          const node = prop(plural.props.get(f).value, "stringUnit", "value");
          return { start: node.start, end: node.end, text: JSON.stringify(t) };
        });
    }
  }
  // Another shape, substitutions, or a unit not marked translated: the whole localization, written afresh.
  const keep = Object.fromEntries([...current.node.props].filter(([k]) => !["stringUnit", "variations", "substitutions"].includes(k)).map(([k, p]) => [k, plain(p.value)]));
  return [{ start: current.node.start, end: current.node.end, text: nestedJson(doc.text, localizations.props.get(lang).key.start, { ...keep, ...iosLocalizationJson(value) }) }];
}

// ---------------------------------------------------------------------------------------------
// Files: read, and written only when unchanged since they were read.

const read = (file) => readFileSync(file, "utf8");
/** An app's file as messages name it: from the apps' root. */
const appPath = (file) => relative(APPS_ROOT, file);
const androidFile = (lang) => join(ANDROID, lang.android, "strings.xml");

function applyEdits(text, edits) {
  const sorted = edits.map((e, n) => ({ ...e, n })).sort((a, b) => a.start - b.start || a.n - b.n);
  const out = [];
  let at = 0;
  for (const e of sorted) {
    if (e.start < at) throw new Error("two edits overlap");
    out.push(text.slice(at, e.start), e.text);
    at = e.end;
  }
  out.push(text.slice(at));
  return out.join("");
}

/** Plans edits from the file's current text and writes them, reading the file again first. */
function updateFile(file, plan) {
  for (let attempt = 0; attempt < 5; attempt++) {
    const before = read(file);
    const edits = plan(before);
    if (!edits.length) return 0;
    const after = applyEdits(before, edits);
    if (after === before) return 0;
    if (read(file) !== before) continue; // Changed meanwhile: plan again from the new text.
    writeFileSync(file, after);
    return edits.length;
  }
  throw new Error(`${appPath(file)} kept changing while being written; run write again`);
}

// ---------------------------------------------------------------------------------------------
// The source: shared/strings/en.json and shared/strings/<language>.json.

export function loadSource(dir = SOURCE) {
  const en = JSON.parse(read(join(dir, "en.json")));
  const translations = {};
  for (const lang of LANGUAGES) {
    const file = join(dir, `${lang.code}.json`);
    translations[lang.code] = existsSync(file) ? JSON.parse(read(file)) : {};
  }
  return { en, translations };
}

/** One entry per line, sorted by id: easy to read, edit by hand and review as a diff. */
function sourceJson(entries) {
  const ids = Object.keys(entries).sort();
  const line = (id) => `  ${JSON.stringify(id)}: ${JSON.stringify(entries[id]).replace(INVISIBLE, hex)}`;
  return `{\n${ids.map(line).join(",\n")}\n}\n`;
}

/**
 * The source's files that aren't in sourceJson's format, each with its text in that format (null
 * when an id appears twice there, which only a person can settle), and the problem to report.
 */
function sourceFormat(dir) {
  const out = [];
  for (const code of ["en", ...LANGUAGES.map((l) => l.code)]) {
    const file = join(dir, `${code}.json`);
    if (!existsSync(file)) continue;
    const text = read(file);
    const twice = [...new Set(parseJson(text, file).duplicates ?? [])];
    const where = `shared/strings/${code}.json`;
    if (twice.length) out.push({ file, text: null, problem: `${where}: ${twice.map(show).join(", ")} appear${twice.length === 1 ? "s" : ""} twice` });
    else {
      const formatted = sourceJson(JSON.parse(text));
      if (formatted !== text) out.push({ file, text: formatted, problem: `${where}: isn't one line per string, sorted by id` });
    }
  }
  return out;
}

const androidNames = (meta) => (meta.android === undefined ? [] : [].concat(meta.android));

// ---------------------------------------------------------------------------------------------
// Check and write: what each app's files should hold for every string in the source.

function loadApps() {
  const apps = { android: { en: readAndroid(androidFile(ENGLISH), read(androidFile(ENGLISH))) }, ios: readIos(IOS, read(IOS)) };
  for (const lang of LANGUAGES) apps.android[lang.code] = readAndroid(androidFile(lang), read(androidFile(lang)));
  return apps;
}

const show = (value) => JSON.stringify(value).replace(INVISIBLE, hex);
const englishOther = (en) => (isSubst(en) ? en.text : isPlural(en) ? en.other : en);

/** Whether `en` is an English the source can hold: text, {"one", "other"}, or text with substitutions. */
function englishShape(en) {
  const forms = (v) => isPlural(v) && typeof v.one === "string" && typeof v.other === "string" && Object.keys(v).length === 2;
  if (typeof en === "string" || forms(en)) return true;
  return isSubst(en) && isObject(en.plurals) && Object.keys(en).length === 2 && Object.keys(en.plurals).length > 0 && Object.values(en.plurals).every(forms);
}

/** The source's own problems: shape, languages, and each app's rules for the apps it reaches. */
function sourceProblems(source, plans) {
  const problems = [];
  for (const [id, meta] of Object.entries(source.en)) {
    if (!englishShape(meta.en)) {
      problems.push(`${id}: "en" must be text, {"one", "other"}, or {"text", "plurals"}`);
      continue;
    }
    const unknown = Object.keys(meta).filter((k) => !["en", "desktop", "android", "ios"].includes(k));
    if (unknown.length) problems.push(`${id}: unknown ${unknown.join(", ")}`);
    if (meta.desktop === undefined && !androidNames(meta).length && meta.ios === undefined) problems.push(`${id}: names no app; take it out, or give it the key of each app that shows it`);
    for (const lang of LANGUAGES) {
      const value = source.translations[lang.code][id];
      if (value === undefined) {
        problems.push(`${id} [${lang.code}]: missing in shared/strings/${lang.code}.json`);
        continue;
      }
      const plan = plans.get(id);
      if (!plan) continue;
      for (const target of plan.targets) {
        try {
          const english = target.render(meta.en, ENGLISH);
          const rendered = target.render(value, lang);
          for (const p of platformRules(target.platform, lang, english, rendered, target.key)) problems.push(`${id} [${lang.code}]: for ${target.platform}, ${p}: ${show(value)}`);
        } catch (error) {
          if (!(error instanceof Mismatch)) throw error;
          problems.push(`${id} [${lang.code}]: ${error.message}: ${show(value)}`);
        }
      }
    }
  }
  for (const lang of LANGUAGES) {
    for (const id of Object.keys(source.translations[lang.code])) if (!(id in source.en)) problems.push(`${id} [${lang.code}]: not in shared/strings/en.json`);
  }
  return problems;
}

/**
 * Every place the source reaches: { platform, key, render(value, lang) } per app key, with what
 * the app's English must be. Bindings come from each app's current English.
 */
function planEntries(source, apps) {
  const plans = new Map();
  const problems = [];
  const keys = { desktop: new Map(), android: new Map(), ios: new Map() };
  // One key is one string: the desktop and iOS find a string by its key, Android by its name.
  const claim = (platform, key, id) => {
    if (keys[platform].has(key)) problems.push(`${id}: ${platform} key ${show(key)} is ${keys[platform].get(key)}'s already`);
    else keys[platform].set(key, id);
  };
  for (const [id, meta] of Object.entries(source.en)) {
    if (!englishShape(meta.en)) continue;
    const kind = kindOf(meta.en);
    const plural = kind === "plural";
    const english = englishOther(meta.en);
    const formatted = kind === "subst" || argsIn(namedParts(english)).length > 0 || (plural && argsIn(namedParts(meta.en.one)).length > 0);
    const targets = [];
    if (kind === "subst" && (meta.desktop !== undefined || androidNames(meta).length)) problems.push(`${id}: plural substitutions are iOS's; the desktop and Android count with plural forms`);
    if (meta.desktop !== undefined && kind !== "subst") {
      const key = meta.desktop;
      if (key !== english && !(key.startsWith(english + " (") && key.endsWith(")"))) problems.push(`${id}: desktop key ${show(key)} isn't the English ${show(english)} (or it with a " (context)")`);
      claim("desktop", key, id);
      const binding = desktopBinding(english);
      targets.push({ platform: "desktop", key, binding, formatted, render: (v, lang) => renderValue("desktop", v, binding, formatted, lang) });
    }
    for (const name of kind === "subst" ? [] : androidNames(meta)) {
      claim("android", name, id);
      const current = androidValue(apps.android.en, name);
      let binding = null;
      if (current && (current.kind === "plural") === plural) binding = bindArgs(english, androidParts(isPlural(current.value) ? current.value.other ?? "" : current.value, true));
      binding ??= newBinding("android", english, plural);
      targets.push({ platform: "android", key: name, binding, formatted, render: (v, lang) => renderValue("android", v, binding, formatted, lang) });
    }
    if (meta.ios !== undefined) {
      const key = meta.ios;
      claim("ios", key, id);
      const en = iosLocalization(apps.ios, key, "en");
      let binding;
      if (kind === "subst") {
        binding = substBinding(meta.en, en, key);
        if (!binding) problems.push(`${id} ios ${show(key)}: the English's arguments and substitutions don't pair with the source's {names}`);
      } else {
        const iosEnglish = en?.kind === "plural" ? en.value.other : en?.kind === "string" ? en.value : key;
        binding = bindArgs(english, iosParts(iosEnglish ?? "", true)) ?? newBinding("ios", english, plural);
      }
      // Without an English localization the key is the English, which only the code can change.
      const keyIsEnglish = kind !== "subst" && !en && prop(apps.ios.strings, key) !== undefined;
      if (binding) targets.push({ platform: "ios", key, binding, formatted, keyIsEnglish, render: (v, lang, positional) => renderValue("ios", v, binding, formatted, lang, positional) });
    }
    plans.set(id, { id, meta, kind, plural, english, formatted, targets });
  }
  return { plans, problems, keys };
}

/** What Android or iOS holds for a key: { kind, value } in the app's syntax, or null. */
function appValue(apps, platform, key, langCode) {
  if (platform === "android") return androidValue(apps.android[langCode], key);
  return iosLocalization(apps.ios, key, langCode);
}

/**
 * Compares one app value with the source: null when they agree, else why not. Plural forms the
 * language doesn't need (Android's Spanish "many", "1 millón de …") are the app's own: not compared.
 */
function compare(target, have, want) {
  if (!have) return "missing";
  if (have.kind === "device") return "varies by device, which the source can't write";
  if (have.kind !== kindOf(want)) return `is ${KIND_NAMES[have.kind]}, the source has ${KIND_NAMES[kindOf(want)]}`;
  let source;
  try {
    source = valueToSource(target.platform, have.value, target.binding, target.formatted);
  } catch (error) {
    if (!(error instanceof Mismatch)) throw error;
    return error.message;
  }
  if (have.kind === "subst") {
    const argsDiffer = Object.entries(have.value.substitutions).some(([name, s]) => {
      const bound = target.binding.byName.get(name);
      return !bound || s.argNum !== bound.arg || s.formatSpecifier !== bound.formatSpecifier;
    });
    if (argsDiffer) return "has a substitution whose argNum or formatSpecifier isn't the English's";
    return sameValue(source, want) ? null : `${show(source)}, the source has ${show(want)}`;
  }
  if (!isPlural(want)) return source === want ? null : `${show(source)}, the source has ${show(want)}`;
  const missing = Object.keys(want).filter((f) => !(f in source));
  if (missing.length) return `has no ${missing.join(", ")} form`;
  const mine = Object.fromEntries(Object.keys(want).map((f) => [f, source[f]]));
  return sameValue(mine, want) ? null : `${show(mine)}, the source has ${show(want)}`;
}

/**
 * The value written for `want`: the source's forms, and any extra form the app has kept as it is,
 * unless it only repeated "other", when it follows the new "other".
 */
function wanted(target, have, want) {
  if (!isPlural(want) || have?.kind !== "plural") return want;
  const out = { ...want };
  for (const [form, text] of Object.entries(have.value)) {
    if (form in out) continue;
    try {
      out[form] = text === have.value.other ? want.other : toSource(target.platform, text, target.binding, target.formatted);
    } catch (error) {
      if (!(error instanceof Mismatch)) throw error;
      out[form] = want.other;
    }
  }
  return orderForms(out);
}

function positionalHint(have) {
  const texts = !have || !["string", "plural"].includes(have.kind) ? [] : isPlural(have.value) ? Object.values(have.value) : [have.value];
  return texts.some((t) => /%\d+\$/.test(t));
}

/** Runs the comparison over every string; in write mode, returns each file's edits as well. */
function reconcile(source, apps) {
  const { plans, problems, keys } = planEntries(source, apps);
  problems.push(...sourceProblems(source, plans));
  const writes = new Map(); // file → [{ key, lang, value }], or { key, remove: true }
  const queue = (file, item) => (writes.has(file) ? writes.get(file) : writes.set(file, []).get(file)).push(item);
  const strays = []; // what the apps' files hold that the source doesn't: { platform, key, file }

  for (const plan of plans.values()) {
    const { id, meta } = plan;
    for (const target of plan.targets) {
      // The desktop reads the source itself: sourceProblems has applied its rules.
      if (target.platform === "desktop") continue;
      const where = `${id} ${target.platform} ${show(target.key)}`;
      // English: Android's values/strings.xml and iOS's English localization are written; iOS's is
      // its key when it has no English localization.
      if (target.platform === "android") {
        const have = androidValue(apps.android.en, target.key);
        const issue = compare(target, have, meta.en);
        if (issue) {
          problems.push(`${where} [en]: ${issue}`);
          if (!have || have.kind === (plan.plural ? "plural" : "string")) queue(androidFile(ENGLISH), { key: target.key, lang: ENGLISH, value: target.render(meta.en, ENGLISH) });
        }
      } else if (target.platform === "ios") {
        const have = iosLocalization(apps.ios, target.key, "en");
        if (target.keyIsEnglish) {
          const english = englishOther(meta.en);
          let keyText;
          try {
            keyText = toSource("ios", target.key, target.binding, target.formatted);
          } catch (error) {
            if (!(error instanceof Mismatch)) throw error;
            keyText = error.message;
          }
          if (keyText !== english) problems.push(`${where} [en]: the key reads ${show(keyText)}, the source's English is ${show(english)}`);
          if (plan.plural) {
            problems.push(`${where} [en]: missing (the English plural forms)`);
            queue(IOS, { key: target.key, lang: ENGLISH, value: target.render(meta.en, ENGLISH) });
          }
        } else {
          const issue = compare(target, have, meta.en);
          const needsEnglish = have || plan.kind !== "string" || fromSource("ios", meta.en, target.binding, { formatted: target.formatted }) !== target.key;
          if (issue && needsEnglish) {
            problems.push(`${where} [en]: ${issue}`);
            if (!have || have.kind === plan.kind) queue(IOS, { key: target.key, lang: ENGLISH, value: target.render(meta.en, ENGLISH, positionalHint(have)) });
          }
        }
      }
      for (const lang of LANGUAGES) {
        const want = source.translations[lang.code][id];
        if (want === undefined || kindOf(want) !== plan.kind) continue;
        const have = appValue(apps, target.platform, target.key, lang.code);
        const issue = compare(target, have, want);
        if (!issue) continue;
        problems.push(`${where} [${lang.code}]: ${issue}`);
        if (have && have.kind !== plan.kind) continue;
        let value;
        try {
          value = target.render(wanted(target, have, want), lang, positionalHint(have));
        } catch (error) {
          if (!(error instanceof Mismatch)) throw error;
          continue;
        }
        queue(target.platform === "android" ? androidFile(lang) : IOS, { key: target.key, lang, value });
      }
    }
  }

  // What the apps' files hold that the source doesn't: `write --prune` takes it out.
  for (const lang of [ENGLISH, ...LANGUAGES]) {
    const doc = apps.android[lang.code];
    const where = appPath(androidFile(lang));
    for (const name of doc.duplicates) problems.push(`${where}: ${show(name)} appears twice`);
    for (const name of androidWords(doc)) {
      if (keys.android.has(name)) continue;
      problems.push(`${where}: ${show(name)} isn't in shared/strings`);
      strays.push({ platform: "android", key: name, file: androidFile(lang) });
      queue(androidFile(lang), { key: name, remove: true });
    }
  }
  for (const key of apps.ios.strings.props.keys()) {
    if (keys.ios.has(key)) continue;
    problems.push(`${appPath(IOS)}: ${show(key)} isn't in shared/strings`);
    strays.push({ platform: "ios", key, file: IOS });
    queue(IOS, { key, remove: true });
  }
  return { problems, writes, strays };
}

export function check(dir = SOURCE) {
  return [...sourceFormat(dir).map((f) => f.problem), ...reconcile(loadSource(dir), loadApps()).problems];
}

/** Each string an app's files hold that the source doesn't, once: `android "name" (14 files)`. */
function strayLines(strays) {
  const files = new Map();
  for (const { platform, key, file } of strays) {
    const id = `${platform} ${show(key)}`;
    files.set(id, [...(files.get(id) ?? []), appPath(file)]);
  }
  return [...files].map(([id, list]) => `${id} (${list.length === 1 ? list[0] : `${list.length} files`})`);
}

/**
 * Writes the source into the Android and iOS files: adds and changes strings, and formats the
 * source's own files. A string an app's file holds that the source lacks may be work not yet in
 * the source (one added straight to strings.xml, a key Xcode has just extracted): without `prune`
 * nothing is written and `refused` lists them; with it they're taken out, and `removed` lists them.
 */
export function write(dir = SOURCE, { prune = false } = {}) {
  const changed = [];
  const strays = reconcile(loadSource(dir), loadApps()).strays;
  if (strays.length && !prune) return { changed, removed: [], refused: strayLines(strays), remaining: check(dir) };
  for (const { file, text } of sourceFormat(dir)) {
    if (text === null) continue;
    writeFileSync(file, text);
    changed.push(`shared/strings/${basename(file)}: formatted`);
  }
  const source = loadSource(dir);
  const { writes, problems } = reconcile(source, loadApps());
  for (const [file, items] of writes) {
    // Each plan reads the file as it is now and edits only what still differs there.
    const count = updateFile(file, (text) => {
      if (file === IOS) {
        const doc = readIos(file, text);
        const byKey = new Map();
        const edits = jsonRemove(doc.strings, new Set(items.filter((item) => item.remove).map((item) => item.key)));
        for (const item of items) {
          if (item.remove) continue;
          if (sameValue(iosLocalization(doc, item.key, item.lang.code)?.value, item.value)) continue;
          if (!byKey.has(item.key)) byKey.set(item.key, {});
          byKey.get(item.key)[item.lang.code] = item.value;
        }
        return [...edits, ...[...byKey].flatMap(([key, values]) => iosKeyEdits(doc, key, values))];
      }
      const doc = readAndroid(file, text);
      return items.flatMap((item) => {
        if (item.remove) return androidRemoval(doc, item.key);
        return sameValue(androidValue(doc, item.key)?.value, item.value) ? [] : androidEdits(doc, item.key, item.value);
      });
    });
    if (count) changed.push(`${appPath(file)}: ${count} change${count === 1 ? "" : "s"}`);
  }
  // What write can't fix: the code or the source has to change (a key, or a string made a count).
  const after = check(dir);
  return { changed, removed: strayLines(strays), refused: [], remaining: after, before: problems.length };
}

/** Canonical JSON (keys sorted): the same value however its keys are ordered. */
const canonical = (v) =>
  !isObject(v) ? JSON.stringify(v) : Array.isArray(v) ? `[${v.map(canonical).join(",")}]` : `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${canonical(v[k])}`).join(",")}}`;
const sameValue = (a, b) => canonical(a) === canonical(b);

// ---------------------------------------------------------------------------------------------

function main(argv) {
  const [command, ...rest] = argv;
  const all = rest.includes("--all");
  const list = (lines, limit = all ? Infinity : 80) => {
    for (const line of lines.slice(0, limit)) console.error(line);
    if (lines.length > limit) console.error(`… and ${lines.length - limit} more (--all lists them all)`);
  };
  if (command === "check") {
    const problems = check();
    list(problems);
    const { en } = loadSource();
    console.log(`${Object.keys(en).length} strings in ${LANGUAGES.length} languages: ${problems.length ? `${problems.length} problems; node scripts/strings.mjs write fixes what it can` : "every app agrees with shared/strings"}`);
    return problems.length ? 1 : 0;
  }
  if (command === "write") {
    const { changed, removed, refused, remaining } = write(undefined, { prune: rest.includes("--prune") });
    if (refused.length) {
      console.error("Nothing written: the apps' files hold strings shared/strings doesn't have.");
      list(refused);
      console.error("\nAdd each one to shared/strings (docs/LOCALIZATION.md), or run write --prune to take them out of the apps' files.");
      return 1;
    }
    for (const line of removed) console.log(`removed ${line}`);
    for (const line of changed) console.log(line);
    if (!changed.length) console.log("Nothing to write: every app already agrees with shared/strings.");
    if (remaining.length) {
      console.error(`\nStill to fix by hand (the code or the source must change):`);
      list(remaining);
      return 1;
    }
    return 0;
  }
  console.error("Usage: node scripts/strings.mjs check | write [--prune] [--all]");
  return 2;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) process.exitCode = main(process.argv.slice(2));
