#!/usr/bin/env node
// Checks the app's String Catalogs: valid JSON, and every string translated into all supported
// languages with matching placeholders, required plural forms, and Arabic bidi isolation.
// Run from anywhere: node ios/scripts/check-translations.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const folder = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'UrBudget');
const catalogs = fs.readdirSync(folder).filter(name => name.endsWith('.xcstrings'));
const LANGUAGES = [
  { code: 'ar', forms: ['zero', 'one', 'two', 'few', 'many', 'other'], rtl: true },
  { code: 'es', forms: ['one', 'other'] },
  { code: 'de', forms: ['one', 'other'] },
  { code: 'fr', forms: ['one', 'other'], zeroUsesOne: true },
  { code: 'pt-BR', forms: ['one', 'other'], zeroUsesOne: true },
  { code: 'ja', forms: ['other'] },
  { code: 'ko', forms: ['other'] },
  { code: 'it', forms: ['one', 'other'] },
  { code: 'tr', forms: ['one', 'other'] },
  { code: 'pl', forms: ['one', 'few', 'many', 'other'] },
  { code: 'ru', forms: ['one', 'few', 'many', 'other'], oneNeedsCount: true },
  { code: 'zh-Hans', forms: ['other'] },
  { code: 'zh-Hant', forms: ['other'] },
];
const problems = [];
let total = 0;
let plurals = 0;

// The arguments a format string takes, by position: "%@", "%lld", "%2$@", "%#@name@".
function argumentsOf(text, substitutions = {}) {
  const found = new Map();
  let next = 1;
  for (const match of text.matchAll(/%(?:(\d+)\$)?(#@(\w+)@|lld|llu|ld|lu|lf|d|u|f|@|%)/g)) {
    if (match[2] === '%') continue;
    const position = match[1] ? Number(match[1]) : next++;
    const substitution = match[3] && substitutions[match[3]];
    const specifier = substitution ? substitution.formatSpecifier : match[2];
    found.set(substitution ? substitution.argNum : position, specifier === '@' ? 'object' : /f$/.test(specifier) ? 'float' : 'integer');
  }
  return found;
}

// Each text of a localization: [label, text, substitutions], plural forms included.
function texts(localization, forms, where) {
  if (!localization) return [];
  if (localization.variations?.plural) {
    const plural = localization.variations.plural;
    for (const form of forms) if (!plural[form]) problems.push(`${where}: missing plural form "${form}"`);
    return Object.entries(plural).map(([form, unit]) => [form, unit.stringUnit, {}]);
  }
  const out = [['', localization.stringUnit, localization.substitutions ?? {}]];
  for (const [name, substitution] of Object.entries(localization.substitutions ?? {})) {
    const plural = substitution.variations?.plural ?? {};
    for (const form of forms) if (!plural[form]) problems.push(`${where}: substitution "${name}" is missing plural form "${form}"`);
  }
  return out;
}

// The arguments a localization varies by count: its plural substitutions' argument numbers, and
// for a whole-string plural, its only counted argument (or every integer one, if it has several).
function countedArguments(localization, expected) {
  const counted = new Set();
  for (const substitution of Object.values(localization?.substitutions ?? {})) {
    if (substitution.variations?.plural) counted.add(substitution.argNum);
  }
  if (localization?.variations?.plural) {
    for (const [position, kind] of expected) if (kind === 'integer') counted.add(position);
  }
  return counted;
}

// A translation must vary by count wherever its English does: a single form, written before the
// English gained plural forms, passes every other check with stale words. Each plural
// substitution's forms must be translated and keep its argument (%arg), as whole-string forms do.
function checkCounts(english, loc, lang, where, expected) {
  const englishCounts = countedArguments(english, expected);
  if (!englishCounts.size) return;
  const given = countedArguments(loc, expected);
  for (const position of englishCounts) {
    if (!given.has(position)) {
      problems.push(`${where} [${lang.code}]: English varies by count (argument ${position}), so this needs plural forms (${lang.forms.join(', ')})`);
    }
  }
  const canDropCount = form => lang.rtl ? ['zero', 'one', 'two'].includes(form) : (!lang.zeroUsesOne && !lang.oneNeedsCount && form === 'one');
  for (const [name, substitution] of Object.entries(loc.substitutions ?? {})) {
    const plural = substitution.variations?.plural;
    if (!plural) continue;
    if (!new RegExp(`%(\\d+\\$)?#@${name}@`).test(loc.stringUnit?.value ?? '')) {
      problems.push(`${where} [${lang.code}]: substitution "${name}" isn't used in the text`);
    }
    for (const [form, unit] of Object.entries(plural)) {
      const at = `${where} [${lang.code}] (${name}, ${form})`;
      if (!unit.stringUnit || unit.stringUnit.state !== 'translated') { problems.push(`${at}: not marked translated`); continue; }
      const value = unit.stringUnit.value ?? '';
      if (!value.trim()) problems.push(`${at}: empty translation`);
      else if (!value.includes('%arg') && !canDropCount(form)) problems.push(`${at}: %arg is missing`);
    }
  }
}

for (const name of catalogs) {
  let catalog;
  try {
    catalog = JSON.parse(fs.readFileSync(path.join(folder, name), 'utf8'));
  } catch (error) {
    problems.push(`${name}: not valid JSON: ${error.message}`);
    continue;
  }
  if (catalog.sourceLanguage !== 'en') problems.push(`${name}: the source language must be English`);
  for (const [key, entry] of Object.entries(catalog.strings ?? {})) {
    total++;
    const where = `${name} ${JSON.stringify(key)}`;
    const english = entry.localizations?.en;
    const source = english?.stringUnit?.value ?? english?.variations?.plural?.other?.stringUnit?.value ?? key;
    const expected = argumentsOf(source, english?.substitutions);
    if (entry.localizations?.ar?.variations?.plural || entry.localizations?.ar?.substitutions) plurals++;

    for (const lang of LANGUAGES) {
      const before = problems.length;
      const loc = entry.localizations?.[lang.code];
      if (!loc) { problems.push(`${where} [${lang.code}]: missing`); continue; }
      checkCounts(english, loc, lang, where, expected);
      for (const [label, unit, substitutions] of texts(loc, lang.forms, `${where} [${lang.code}]`)) {
        const at = label ? `${where} [${lang.code}] (${label})` : `${where} [${lang.code}]`;
        if (!unit || unit.state !== 'translated') { problems.push(`${at}: not marked translated`); continue; }
        const value = unit.value ?? '';
        if (!value.trim()) problems.push(`${at}: empty translation`);
        if (lang.rtl && /[٠-٩]/.test(value)) problems.push(`${at}: Arabic-Indic digits; budgets write 0-9`);
        const given = argumentsOf(value, substitutions);
        for (const [position, kind] of given) {
          if (expected.get(position) !== kind) problems.push(`${at}: argument ${position} (${kind}) doesn't match the English`);
        }
        const canDropCount = lang.rtl ? Boolean(label) : (!lang.zeroUsesOne && !lang.oneNeedsCount && label === 'one');
        for (const [position, kind] of expected) {
          if (!given.has(position) && !(canDropCount && kind !== 'object')) problems.push(`${at}: argument ${position} is missing`);
        }
        if (lang.rtl) {
          for (const match of value.matchAll(/%(\d+\$)?@/g)) {
            if (value[match.index - 1] !== '⁨' || value[match.index + match[0].length] !== '⁩') {
              problems.push(`${at}: wrap ${match[0]} in U+2068 … U+2069`);
              break;
            }
          }
        }
      }
      if (problems.length > before && problems.length - before > 20) problems.length = before + 20;
    }
    if (english) {
      for (const [label, unit] of texts(english, ['one', 'other'], `${where} [en]`)) {
        if (!unit?.value) problems.push(`${where} (${label || 'English'}): empty English`);
      }
    }
  }
}

for (const problem of problems.slice(0, 60)) console.error(problem);
if (problems.length > 60) console.error(`... and ${problems.length - 60} more`);
console.log(`${catalogs.length} catalogs, ${total} strings (${plurals} with plural forms) across ${LANGUAGES.length} languages: ${problems.length ? problems.length + ' problems' : 'every one translated'}`);
process.exit(problems.length ? 1 : 0);
