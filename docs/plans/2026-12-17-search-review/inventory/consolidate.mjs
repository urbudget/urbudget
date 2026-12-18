#!/usr/bin/env node
// The consolidated English inventory for Search UrBudget (Request 57), for Gemini's localization
// pass (../gemini-handoff.md). A Search variant of December's script
// (../../2026-12-17-implementation/inventory/consolidate.mjs), with its rules unchanged.
//
// Reads every user-visible English string of the surfaces at two revisions, lists what was added,
// changed and removed between them, matches each one to the Search agents' own inventories, and
// writes consolidated.json and consolidated.md with the reconciliation December's handoff asks for.
// It reads the revisions through git, so the working tree can be anywhere.
//
//   node docs/plans/2026-12-17-search-review/inventory/consolidate.mjs \
//     [--base lead/merge] [--head HEAD] [--no-merge-base] [--inventories <dir>[,<dir>…]] [--out <dir>] \
//     [--notes <file>|none] [--december <rev>[,<rev>…]] [--typescript <path to the typescript package>]
//
// --base         what Search is compared with; default lead/merge (December's branch). By default
//                the comparison starts where head left base (`git diff base...head`), so only what
//                Search adds is listed; --no-merge-base compares with base itself (a December
//                candidate that head contains).
// --inventories  folders of agent inventories (*.md); default: this script's folder. A folder that
//                isn't on disk can be read from git as <rev>:<folder>.
// --out          where consolidated.json and consolidated.md go; default: the first inventories
//                folder (required when that folder is read from git).
// --notes        the lead's notes (meanings for strings no agent listed, intents, periods, verdicts,
//                English decisions); default: consolidate-notes.json in the first inventories folder.
// --december     revisions whose committed December inventory
//                (docs/plans/2026-12-17-implementation/inventory/consolidated.json) covers the
//                untranslated keys Search didn't add; default: base, the merge-base and lead/merge.
// --typescript   the desktop's own TypeScript, used to read t() keys the way catalog.test.ts does;
//                default: desktop/node_modules/typescript in this checkout or another worktree.
//
// Surfaces and what counts as their English (December's five, plus Search's two):
// - Rust: the English passed to t!( and tr( in the engine crates and desktop/src-tauri (the rules
//   of i18n::tests::every_message_in_the_code_is_translated…). Messages in guide/ are Help.
// - Desktop: literal keys of t, tc, msg, msgc, tn and tnc in desktop/src (catalog.test.ts's rules).
// - Android: <string> and <plurals> of every default-locale values*/ folder (no language qualifier).
// - iOS: the English of Localizable, InfoPlist and AppShortcuts .xcstrings (parsed, never written).
// - Help: the getting-started page web/scripts/app-guide.mjs turns into the apps' guide, plus the
//   engine's guide/ messages (Learn, Explain this number, the check-in).
// - Phrases: Search's phrase catalog, crates/urbudget-core/src/search/catalog/<lang>.json: the words
//   people type to reach a destination or ask a question. Matched after folding, never shown. One
//   row per destination's aliases, per intent's patterns and examples, per period rule, and per
//   list (period prefixes, months, month templates, fillers, slots, cues). A language's file counts
//   as translated for a row when it has a non-empty value there
//   (search::intents::tests::every_locale_has_phrases_for_every_intent's rule, per row).
// - Registry: the English fallback title of each destination in search/registry.rs (the last
//   argument of spec(…)). Not translated: every client sends its own title for what it opens.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const LANGS = ["ar", "es", "de", "fr", "pt-BR", "ja", "ko", "it", "tr", "pl", "ru", "zh-Hant", "zh-Hans"];
const RUST_DIRS = ["crates/urbudget-core/src", "crates/urbudget-services/src", "crates/urbudget-android/src", "crates/urbudget-ios/src", "desktop/src-tauri/src"];
const RUST_CATALOG_DIR = "crates/urbudget-core/src/i18n";
const RUST_LANG_FILES = { ar: "arabic", es: "spanish", de: "german", fr: "french", "pt-BR": "portuguese_br", ja: "japanese", ko: "korean", it: "italian", tr: "turkish", pl: "polish", ru: "russian", "zh-Hant": "chinese_hant", "zh-Hans": "chinese_hans" };
const HELP_GUIDE_DIR = "crates/urbudget-core/src/guide/";
const DESKTOP_SRC = "desktop/src";
const DESKTOP_CATALOG_DIR = "desktop/src/i18n";
const ANDROID_FOLDERS = { ar: "values-ar", es: "values-es", de: "values-de", fr: "values-fr", "pt-BR": "values-pt-rBR", ja: "values-ja", ko: "values-ko", it: "values-it", tr: "values-tr", pl: "values-pl", ru: "values-ru", "zh-Hant": "values-b+zh+Hant", "zh-Hans": "values-b+zh+Hans" };
const IOS_CATALOG_DIR = "ios/UrBudget";
const IOS_FORMS = { ar: ["zero", "one", "two", "few", "many", "other"], es: ["one", "other"], de: ["one", "other"], fr: ["one", "other"], "pt-BR": ["one", "other"], ja: ["other"], ko: ["other"], it: ["one", "other"], tr: ["one", "other"], pl: ["one", "few", "many", "other"], ru: ["one", "few", "many", "other"], "zh-Hans": ["other"], "zh-Hant": ["other"] };
const HELP_SOURCE = "web/public/getting-started/index.html";
const PHRASE_DIR = "crates/urbudget-core/src/search/catalog";
const REGISTRY_SOURCE = "crates/urbudget-core/src/search/registry.rs";
const DECEMBER_INVENTORY = "docs/plans/2026-12-17-implementation/inventory/consolidated.json";
const PLATFORMS = ["rust", "help", "desktop", "android", "ios", "phrases", "registry"];
const PLATFORM_NAMES = { rust: "Rust engine (crates, desktop/src-tauri)", help: "Help (guide sources and the engine's guide/ messages)", desktop: "Desktop (desktop/src, t/tn)", android: "Android and Glance (default values*/)", ios: "iOS, WidgetKit and shortcuts (.xcstrings)", phrases: "Search phrase catalog (search/catalog/<lang>.json)", registry: "Search registry fallback titles (search/registry.rs, not translated)" };
// Search's areas, one per inventory file (the file names the area; see briefOf).
const BRIEFS = {
  desktop: "Desktop search", ios: "iPhone and iPad search", android: "Android search", engine: "Search engine and phrase catalog",
  matcher: "Matcher, register search and saved views", reimbursed: "Money back in the register search", "shared-reads": "Shared reads and attention",
  help: "Help", lead: "Lead integration",
};

// ---------------------------------------------------------------- arguments and git

function die(message) {
  console.error(`consolidate: ${message}`);
  process.exit(2);
}

function parseArgs(argv) {
  const opts = { base: "lead/merge", head: "HEAD", mergeBase: true, inventories: [], out: null, notes: undefined, typescript: null, december: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const value = () => (i + 1 < argv.length ? argv[++i] : die(`${a} needs a value`));
    if (a === "--base") opts.base = value();
    else if (a === "--head") opts.head = value();
    else if (a === "--merge-base") opts.mergeBase = true;
    else if (a === "--no-merge-base") opts.mergeBase = false;
    else if (a === "--december") opts.december = value().split(",").filter(Boolean);
    else if (a === "--inventories") opts.inventories.push(...value().split(",").filter(Boolean));
    else if (a === "--out") opts.out = value();
    else if (a === "--notes") opts.notes = value();
    else if (a === "--typescript") opts.typescript = value();
    else if (a === "--help" || a === "-h") {
      console.log(readFileSync(fileURLToPath(import.meta.url), "utf8").split("\nimport ")[0]);
      process.exit(0);
    } else die(`unknown option ${a}`);
  }
  if (!opts.inventories.length) opts.inventories = [HERE];
  if (opts.out) opts.out = resolve(process.cwd(), opts.out);
  if (opts.notes === "none") opts.notes = null;
  else if (opts.notes) opts.notes = resolve(process.cwd(), opts.notes);
  return opts;
}

const OPTS = parseArgs(process.argv.slice(2));
const REPO = (() => {
  const r = spawnSync("git", ["rev-parse", "--show-toplevel"], { cwd: process.cwd(), encoding: "utf8" });
  if (r.status === 0) return r.stdout.trim();
  const s = spawnSync("git", ["rev-parse", "--show-toplevel"], { cwd: HERE, encoding: "utf8" });
  if (s.status === 0) return s.stdout.trim();
  return die("run inside the UrBudget repository");
})();

function git(args, input) {
  const r = spawnSync("git", args, { cwd: REPO, encoding: "utf8", input, maxBuffer: 1 << 30 });
  if (r.status !== 0) die(`git ${args.join(" ")} failed: ${r.stderr.trim()}`);
  return r.stdout;
}

function lsTree(rev, dirs) {
  return git(["ls-tree", "-r", "--name-only", rev, "--", ...dirs]).split("\n").filter(Boolean);
}

/** The text of each path at a revision, read in one `git cat-file --batch`. */
function readBlobs(rev, paths) {
  const out = new Map();
  if (!paths.length) return out;
  const r = spawnSync("git", ["cat-file", "--batch"], { cwd: REPO, input: paths.map((p) => `${rev}:${p}`).join("\n") + "\n", maxBuffer: 2 ** 31 - 1 });
  if (r.status !== 0) die(`git cat-file failed: ${r.stderr}`);
  const buf = r.stdout;
  let pos = 0;
  for (const p of paths) {
    const nl = buf.indexOf(10, pos);
    const header = buf.toString("utf8", pos, nl);
    pos = nl + 1;
    if (header.endsWith(" missing")) continue;
    const size = Number(header.split(" ")[2]);
    out.set(p, buf.toString("utf8", pos, pos + size));
    pos += size + 1;
  }
  return out;
}

const HEAD = git(["rev-parse", "--verify", `${OPTS.head}^{commit}`]).trim();
const BASE = (() => {
  const given = git(["rev-parse", "--verify", `${OPTS.base}^{commit}`]).trim();
  if (OPTS.mergeBase) return git(["merge-base", given, HEAD]).trim();
  const ancestor = spawnSync("git", ["merge-base", "--is-ancestor", given, HEAD], { cwd: REPO }).status === 0;
  if (!ancestor) console.error(`consolidate: warning: ${OPTS.base} is not an ancestor of ${OPTS.head}; its own later changes show as removed. --merge-base compares from where they parted.`);
  return given;
})();
const short = (sha) => sha.slice(0, 8);

// Inventory folders: on disk, or <rev>:<folder> read from git.
const relToRepo = (p) => (p.startsWith(REPO + "/") ? p.slice(REPO.length + 1) : p);
const INV_SOURCES = OPTS.inventories.map((spec) => {
  const onDisk = resolve(process.cwd(), spec);
  if (existsSync(onDisk)) {
    const names = readdirSync(onDisk).filter((n) => n.endsWith(".md") && !/^consolidated/.test(n)).sort();
    const notes = join(onDisk, "consolidate-notes.json");
    return { label: relToRepo(onDisk), dir: onDisk, files: names.map((n) => ({ rel: relToRepo(join(onDisk, n)), text: readFileSync(join(onDisk, n), "utf8") })), notes: existsSync(notes) ? { path: notes, text: readFileSync(notes, "utf8") } : null };
  }
  const m = /^([^:]+):(.+)$/.exec(spec);
  if (!m) die(`no inventories folder ${spec}`);
  const rev = git(["rev-parse", "--verify", `${m[1]}^{commit}`]).trim();
  const dir = m[2].replace(/\/+$/, "");
  const paths = lsTree(rev, [dir]).filter((p) => dirname(p) === dir);
  const blobs = readBlobs(rev, paths);
  const md = paths.filter((p) => p.endsWith(".md") && !/^consolidated/.test(basename(p))).sort();
  if (!md.length) die(`no inventories in ${spec}`);
  const notes = paths.find((p) => basename(p) === "consolidate-notes.json");
  return { label: spec, dir: null, files: md.map((p) => ({ rel: p, text: blobs.get(p) })), notes: notes ? { path: `${m[1]}:${notes}`, text: blobs.get(notes) } : null };
});
if (!OPTS.out) OPTS.out = INV_SOURCES[0].dir ?? die("--out is needed when the first inventories folder is read from git");
const NOTES_SOURCE = OPTS.notes === null ? null : OPTS.notes ? { path: OPTS.notes, text: readFileSync(OPTS.notes, "utf8") } : INV_SOURCES[0].notes;

function loadTypeScript() {
  const tries = [];
  if (OPTS.typescript) tries.push(OPTS.typescript);
  tries.push(join(REPO, "desktop", "node_modules", "typescript"));
  const worktrees = spawnSync("git", ["worktree", "list", "--porcelain"], { cwd: REPO, encoding: "utf8" }).stdout ?? "";
  for (const line of worktrees.split("\n")) if (line.startsWith("worktree ")) tries.push(join(line.slice(9), "desktop", "node_modules", "typescript"));
  for (const path of tries) {
    try {
      return createRequire(join(REPO, "package.json"))(path);
    } catch {
      // next
    }
  }
  return die(`the desktop's TypeScript wasn't found (tried ${tries.join(", ")}); run npm ci in desktop/ or pass --typescript`);
}
const ts = loadTypeScript();

// ---------------------------------------------------------------- small helpers

function lineStarts(text) {
  const starts = [0];
  for (let i = 0; i < text.length; i++) if (text.charCodeAt(i) === 10) starts.push(i + 1);
  return starts;
}
function lineAt(starts, index) {
  let lo = 0;
  let hi = starts.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (starts[mid] <= index) lo = mid;
    else hi = mid - 1;
  }
  return lo + 1;
}
const PH = "⟨⟩";
/** Quotes, apostrophes, ellipses and spaces written one way, so prose and code compare. */
function norm(s) {
  return s
    .replace(/[‘’ʼ]/g, "'")
    .replace(/[“”]/g, '"')
    .replace(/\.\.\./g, "…")
    .replace(/[  ]/g, " ")
    .replace(/[⁦-⁩]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}
/** A placeholder of any surface as one mark: {name}, {count|…}, %1$s, %@, %lld, \(…), #. */
function skeleton(s) {
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "\\" && s[i + 1] === "(") {
      let depth = 0;
      let j = i + 1;
      for (; j < s.length; j++) {
        if (s[j] === "(") depth++;
        else if (s[j] === ")" && --depth === 0) break;
      }
      out += PH;
      i = j;
      continue;
    }
    if (c === "{") {
      const m = /^\{(\w+)(\|[^{}]*)?\}/.exec(s.slice(i));
      if (m) {
        if (m[2]) {
          const forms = m[2].slice(1).split("|");
          out += forms[forms.length - 1].replace(/#/g, PH);
        } else out += PH;
        i += m[0].length - 1;
        continue;
      }
    }
    if (c === "$" && s[i + 1] === "{") {
      const m = /^\$\{\w+\}/.exec(s.slice(i));
      if (m) {
        out += PH;
        i += m[0].length - 1;
        continue;
      }
    }
    if (c === "%") {
      const m = /^%(?:%|(?:\d+\$)?(?:#@\w+@|[-+ #0]*\d*(?:\.\d+)?(?:hh|h|ll|l|q|L|z|t|j)?[@dDiuUxXoOfFeEgGcCsSpaA]))/.exec(s.slice(i));
      if (m) {
        out += m[0] === "%%" ? "%" : PH;
        i += m[0].length - 1;
        continue;
      }
    }
    out += c;
  }
  return out;
}
/** The words of a phrase without its placeholders: what lets two surfaces' versions be compared. */
function stripped(s) {
  return norm(skeleton(s))
    .split(PH)
    .join(" ")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}' ]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
}
function placeholderCount(s) {
  return skeleton(s).split(PH).length - 1;
}
function words(s) {
  return new Set(stripped(s).split(" ").filter(Boolean));
}
function similarity(a, b) {
  const x = words(a);
  const y = words(b);
  if (!x.size || !y.size) return 0;
  let both = 0;
  for (const w of x) if (y.has(w)) both++;
  // One shared word ("Category: %@" and "Any category") is a new string, not a rewording.
  if (both < 2) return 0;
  return (2 * both) / (x.size + y.size);
}
function site(s) {
  return s ? `${s.file}:${s.line}` : "";
}
function uniqBy(list, key) {
  const seen = new Set();
  return list.filter((x) => {
    const k = key(x);
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

// ---------------------------------------------------------------- Rust

/** A Rust string literal after its opening quote, as i18n/tests.rs `literal` reads it. */
function rustLiteral(text, start) {
  let out = "";
  let i = start;
  while (i < text.length) {
    const c = text[i++];
    if (c === '"') return { value: out, end: i };
    if (c !== "\\") {
      out += c;
      continue;
    }
    const n = text[i++];
    if (n === undefined) return null;
    if (n === "n") out += "\n";
    else if (n === "t") out += "\t";
    else if (n === "r") out += "\r";
    else if (n === "0") out += "\0";
    else if (n === "\\") out += "\\";
    else if (n === '"') out += '"';
    else if (n === "'") out += "'";
    else if (n === "u") {
      let hex = "";
      while (i < text.length && text[i] !== "}") hex += text[i++];
      i++;
      const cp = parseInt(hex.replace(/^\{+/, ""), 16);
      if (Number.isNaN(cp)) return null;
      out += String.fromCodePoint(cp);
    } else if (n === "\n" || n === "\r") {
      while (i < text.length && /\s/.test(text[i])) i++;
    } else out += "\\" + n;
  }
  return null;
}

/** Every message the code passes to t!( and tr(, with the rules of messages_in_code(). */
function rustMessages(blobs) {
  const found = [];
  for (const [file, text] of blobs) {
    if (file.endsWith("i18n/tests.rs")) continue;
    const starts = lineStarts(text);
    for (const marker of ["t!(", "tr("]) {
      let from = 0;
      for (;;) {
        const i = text.indexOf(marker, from);
        if (i < 0) break;
        from = i + marker.length;
        const before = i > 0 ? text[i - 1] : "";
        const lineText = text.slice(text.lastIndexOf("\n", i - 1) + 1, i);
        if ((before && /[\p{L}\p{N}_!]/u.test(before)) || lineText.trimStart().startsWith("//")) continue;
        let j = from;
        while (j < text.length && /\s/.test(text[j])) j++;
        if (text[j] !== '"') continue;
        const lit = rustLiteral(text, j + 1);
        if (lit) found.push({ key: lit.value, file, line: lineAt(starts, i) });
      }
    }
  }
  return found;
}

/** The (English, translation) pairs of a language module's MESSAGES and SERVER tables. */
function rustCatalog(text) {
  const tables = {};
  for (const name of ["MESSAGES", "SERVER"]) {
    const at = text.indexOf(`const ${name}`);
    if (at < 0) {
      tables[name] = new Map();
      continue;
    }
    let i = text.indexOf("= &[", at) + 4;
    const literals = [];
    let depth = 1;
    while (i < text.length && depth > 0) {
      const c = text[i];
      if (c === "/" && text[i + 1] === "/") {
        i = text.indexOf("\n", i);
        if (i < 0) break;
        continue;
      }
      if (c === "r" && /^r#*"/.test(text.slice(i, i + 8)) && !/[\w]/.test(text[i - 1])) {
        const hashes = /^r(#*)"/.exec(text.slice(i))[1];
        const open = i + 2 + hashes.length;
        const close = text.indexOf('"' + hashes, open);
        literals.push(text.slice(open, close));
        i = close + 1 + hashes.length;
        continue;
      }
      if (c === '"') {
        const lit = rustLiteral(text, i + 1);
        literals.push(lit.value);
        i = lit.end;
        continue;
      }
      if (c === "[") depth++;
      if (c === "]") depth--;
      i++;
    }
    if (literals.length % 2) die(`odd number of strings in ${name}`);
    const map = new Map();
    for (let k = 0; k < literals.length; k += 2) map.set(literals[k], literals[k + 1]);
    tables[name] = map;
  }
  return tables;
}

function rustSurface(rev) {
  const files = lsTree(rev, RUST_DIRS).filter((p) => p.endsWith(".rs"));
  const blobs = readBlobs(rev, files);
  const occurrences = rustMessages(blobs);
  const keys = new Map();
  for (const o of occurrences) {
    if (!keys.has(o.key)) keys.set(o.key, []);
    keys.get(o.key).push({ file: o.file, line: o.line });
  }
  const catalogs = {};
  for (const lang of LANGS) {
    const text = blobs.get(`${RUST_CATALOG_DIR}/${RUST_LANG_FILES[lang]}.rs`);
    catalogs[lang] = text ? rustCatalog(text) : { MESSAGES: new Map(), SERVER: new Map() };
  }
  return { keys, occurrences, catalogs, blobs };
}

// ---------------------------------------------------------------- desktop

function desktopSources(files) {
  return files.filter((p) => {
    if (!p.startsWith(DESKTOP_SRC + "/")) return false;
    const parts = p.slice(DESKTOP_SRC.length + 1).split("/");
    const name = parts.pop();
    if (parts.includes("i18n")) return false;
    return /\.tsx?$/.test(name) && !/\.test\.|\.d\.ts$/.test(name);
  });
}

/** Every literal key passed to t, tc, msg, msgc (strings) and tn, tnc (plurals), as catalog.test.ts finds them. */
function desktopUses(blobs) {
  const found = [];
  for (const [file, text] of blobs) {
    const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
    const literal = (n) => (n && (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) ? n.text : null);
    const visit = (node) => {
      if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
        const name = node.expression.text;
        const args = node.arguments;
        const line = sf.getLineAndCharacterOfPosition(node.getStart()).line + 1;
        const context = name === "tc" || name === "msgc" || name === "tnc" ? literal(args[0]) : null;
        const withContext = (key) => (key === null ? null : context === null ? key : `${key} (${context})`);
        if (name === "t" || name === "msg" || name === "tc" || name === "msgc") {
          const key = withContext(literal(args[context === null ? 0 : 1]));
          if (key !== null) found.push({ key, plural: false, file, line });
        }
        if (name === "tn" || name === "tnc") {
          const key = withContext(literal(args[name === "tn" ? 2 : 3]));
          const one = literal(args[name === "tn" ? 1 : 2]);
          if (key !== null) found.push({ key, plural: true, one, file, line });
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
  }
  return found;
}

function desktopCatalog(text, file) {
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const out = new Map();
  const unwrap = (e) => {
    while (e && (ts.isAsExpression(e) || ts.isParenthesizedExpression(e) || (ts.isSatisfiesExpression && ts.isSatisfiesExpression(e)))) e = e.expression;
    return e;
  };
  const visit = (node) => {
    if (ts.isVariableDeclaration(node)) {
      const init = unwrap(node.initializer);
      if (init && ts.isObjectLiteralExpression(init)) {
        for (const prop of init.properties) {
          if (!ts.isPropertyAssignment(prop)) continue;
          const name = ts.isStringLiteral(prop.name) || ts.isNoSubstitutionTemplateLiteral(prop.name) || ts.isIdentifier(prop.name) || ts.isNumericLiteral(prop.name) ? prop.name.text : null;
          if (name === null) continue;
          const v = unwrap(prop.initializer);
          if (ts.isStringLiteral(v) || ts.isNoSubstitutionTemplateLiteral(v)) out.set(name, v.text);
          else if (ts.isObjectLiteralExpression(v)) {
            const forms = {};
            for (const p of v.properties) if (ts.isPropertyAssignment(p)) forms[p.name.text] = unwrap(p.initializer).text;
            out.set(name, forms);
          }
        }
        return;
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return out;
}

function desktopSurface(rev) {
  const files = lsTree(rev, [DESKTOP_SRC]);
  const sources = desktopSources(files);
  const blobs = readBlobs(rev, sources);
  const uses = desktopUses(blobs);
  const keys = new Map();
  for (const u of uses) {
    if (!keys.has(u.key)) keys.set(u.key, { plural: false, ones: new Set(), sites: [] });
    const k = keys.get(u.key);
    if (u.plural) {
      k.plural = true;
      if (u.one !== null && u.one !== undefined) k.ones.add(u.one);
    }
    k.sites.push({ file: u.file, line: u.line, plural: u.plural });
  }
  const catalogBlobs = readBlobs(rev, LANGS.map((l) => `${DESKTOP_CATALOG_DIR}/${l}.ts`));
  const catalogs = {};
  for (const lang of LANGS) {
    const path = `${DESKTOP_CATALOG_DIR}/${lang}.ts`;
    catalogs[lang] = catalogBlobs.has(path) ? desktopCatalog(catalogBlobs.get(path), path) : new Map();
  }
  return { keys, uses, catalogs, blobs };
}

// ---------------------------------------------------------------- Android

function xmlDecode(s) {
  return s
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(/<[^>]+>/g, "")
    .replace(/&#x([0-9a-f]+);/gi, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(Number(d)))
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, "&");
}
/** Android's string escapes, as StringResourcesTest's StringFile reads them. */
function androidUnescape(raw) {
  let out = "";
  let quoted = false;
  let space = false;
  let firstQuoted = -1;
  let lastQuoted = -1;
  for (let i = 0; i < raw.length; i++) {
    const c = raw[i];
    if (c === "\\" && i + 1 < raw.length) {
      space = false;
      const n = raw[i + 1];
      if (n === "n") out += "\n";
      else if (n === "t") out += "\t";
      else if (n === "u") {
        out += String.fromCharCode(parseInt(raw.slice(i + 2, i + 6), 16));
        i += 4;
      } else out += n;
      i++;
      continue;
    }
    if (c === '"') quoted = !quoted;
    else if (!quoted && /\s/.test(c)) {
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
  // White space at either end goes unless it was quoted.
  let start = 0;
  let end = out.length;
  while (start < end && out[start] === " " && !(firstQuoted >= 0 && start >= firstQuoted)) start++;
  while (end > start && out[end - 1] === " " && !(lastQuoted >= 0 && end - 1 <= lastQuoted)) end--;
  return out.slice(start, end);
}
function attrs(s) {
  const out = {};
  for (const m of s.matchAll(/([\w:]+)\s*=\s*"([^"]*)"/g)) out[m[1]] = m[2];
  return out;
}
function androidStrings(text, file) {
  const out = new Map();
  const starts = lineStarts(text);
  let block = null;
  let note = null;
  let noteLeft = 0;
  const re = /<!--([\s\S]*?)-->|<string\b([^>]*?)\/>|<string\b([^>]*)>([\s\S]*?)<\/string>|<plurals\b([^>]*)>([\s\S]*?)<\/plurals>/g;
  for (const m of text.matchAll(re)) {
    if (m[1] !== undefined) {
      const c = m[1].trim().replace(/\s+/g, " ");
      // "Brief 09" and short titles name a block; a sentence describes the strings after it.
      if (/^Brief \d/.test(c)) block = c.replace(/[:.].*$/, "");
      else if (c.split(" ").length <= 10 && !/%\d/.test(c) && !/\.$/.test(c)) block = c;
      // A comment describes the few strings right after it, not the rest of the file.
      note = c.split(" ").length >= 5 && !/^Brief \d+$/.test(c) ? c : null;
      noteLeft = 4;
      continue;
    }
    const line = lineAt(starts, m.index);
    if (noteLeft-- <= 0) note = null;
    if (m[2] !== undefined) {
      const a = attrs(m[2]);
      out.set(a.name, { kind: "string", text: "", fixed: a.translatable === "false", file, line, block, note });
    } else if (m[3] !== undefined) {
      const a = attrs(m[3]);
      out.set(a.name, { kind: "string", text: androidUnescape(xmlDecode(m[4])), fixed: a.translatable === "false", file, line, block, note });
    } else {
      const a = attrs(m[5]);
      const forms = {};
      for (const item of m[6].matchAll(/<item\b([^>]*)>([\s\S]*?)<\/item>/g)) forms[attrs(item[1]).quantity] = androidUnescape(xmlDecode(item[2]));
      out.set(a.name, { kind: "plurals", forms, text: forms.other ?? Object.values(forms).pop() ?? "", fixed: false, file, line, block, note });
    }
  }
  return out;
}
function isLanguageQualified(folder) {
  const q = folder.replace(/^values-?/, "");
  if (!q) return false;
  const first = q.split("-")[0];
  return /^[a-z]{2,3}$/.test(first) || first.startsWith("b+");
}

function androidSurface(rev) {
  const files = lsTree(rev, ["android"]).filter((p) => !p.includes("/build/"));
  const res = files.filter((p) => /\/res\/values[^/]*\/[^/]+\.xml$/.test(p));
  const defaults = res.filter((p) => !isLanguageQualified(p.split("/").slice(-2, -1)[0]));
  const code = files.filter((p) => /\.(kt|java)$/.test(p) || (/\.xml$/.test(p) && !/\/res\/values/.test(p)));
  const translatedPaths = LANGS.map((l) => res.find((p) => p.endsWith(`/res/${ANDROID_FOLDERS[l]}/strings.xml`) && p.includes("/src/main/"))).filter(Boolean);
  const blobs = readBlobs(rev, [...defaults, ...translatedPaths, ...code]);
  const strings = new Map();
  for (const p of defaults) for (const [name, s] of androidStrings(blobs.get(p) ?? "", p)) strings.set(name, s);
  const translations = {};
  for (const lang of LANGS) {
    const p = translatedPaths.find((x) => x.endsWith(`/res/${ANDROID_FOLDERS[lang]}/strings.xml`));
    translations[lang] = p ? androidStrings(blobs.get(p), p) : new Map();
  }
  const refs = new Map();
  for (const p of code) {
    const text = blobs.get(p) ?? "";
    const starts = lineStarts(text);
    for (const m of text.matchAll(/\bR\.(?:string|plurals)\.([A-Za-z0-9_]+)|@(?:string|plurals)\/([A-Za-z0-9_]+)/g)) {
      const name = m[1] ?? m[2];
      if (!refs.has(name)) refs.set(name, []);
      refs.get(name).push({ file: p, line: lineAt(starts, m.index) });
    }
  }
  return { strings, translations, refs, blobs, code };
}

// ---------------------------------------------------------------- iOS

function iosEnglish(key, entry) {
  const en = entry?.localizations?.en;
  const unit = (u) => u?.stringUnit?.value;
  if (!en) return { text: key, forms: null, subs: null };
  if (en.variations?.plural) {
    const forms = {};
    for (const [f, u] of Object.entries(en.variations.plural)) forms[f] = unit(u);
    return { text: forms.other ?? key, forms, subs: null };
  }
  let subs = null;
  if (en.substitutions) {
    subs = {};
    for (const [name, s] of Object.entries(en.substitutions)) {
      const forms = {};
      for (const [f, u] of Object.entries(s.variations?.plural ?? {})) forms[f] = unit(u);
      subs[name] = { arg: s.argNum, spec: s.formatSpecifier, forms };
    }
  }
  return { text: unit(en) ?? key, forms: null, subs };
}
function iosEnglishText(e) {
  if (e.forms) return Object.entries(e.forms).map(([f, v]) => `${f}: ${v}`).join("; ");
  if (e.subs) {
    let text = e.text;
    const parts = [text];
    for (const [name, s] of Object.entries(e.subs)) parts.push(`${name} (argument ${s.arg}): ${Object.entries(s.forms).map(([f, v]) => `${f} “${v}”`).join(", ")}`);
    return parts.join("; ");
  }
  return e.text;
}
/** The English as the person reads it, plurals as their "other" form. */
function iosOther(e) {
  if (e.forms) return e.forms.other ?? e.text;
  if (e.subs) {
    let text = e.text;
    for (const [name, s] of Object.entries(e.subs)) text = text.replace(new RegExp(`%(\\d+\\$)?#@${name}@`), (s.forms.other ?? "%lld").replace(/%arg/g, "%lld"));
    return text;
  }
  return e.text;
}
function iosIsPlural(e) {
  return Boolean(e.forms || (e.subs && Object.values(e.subs).some((s) => Object.keys(s.forms).length)));
}

/** The problems check-translations.mjs reports for one key, by language. */
function iosProblems(catalogName, key, entry) {
  const problems = {};
  const english = entry.localizations?.en;
  const source = english?.stringUnit?.value ?? english?.variations?.plural?.other?.stringUnit?.value ?? key;
  const argumentsOf = (text, substitutions = {}) => {
    const found = new Map();
    let next = 1;
    for (const match of text.matchAll(/%(?:(\d+)\$)?(#@(\w+)@|lld|llu|ld|lu|lf|d|u|f|@|%)/g)) {
      if (match[2] === "%") continue;
      const position = match[1] ? Number(match[1]) : next++;
      const substitution = match[3] && substitutions[match[3]];
      const specifier = substitution ? substitution.formatSpecifier : match[2];
      found.set(substitution ? substitution.argNum : position, specifier === "@" ? "object" : /f$/.test(specifier) ? "float" : "integer");
    }
    return found;
  };
  const expected = argumentsOf(source, english?.substitutions);
  for (const lang of LANGS) {
    const list = [];
    const forms = IOS_FORMS[lang];
    const loc = entry.localizations?.[lang];
    if (!loc) {
      problems[lang] = ["missing"];
      continue;
    }
    // As the check's checkCounts: a translation varies by count wherever its English does, and a
    // plural substitution's forms are translated and keep %arg.
    const counted = (l) => {
      const set = new Set();
      for (const s of Object.values(l?.substitutions ?? {})) if (s.variations?.plural) set.add(s.argNum);
      if (l?.variations?.plural) for (const [position, kind] of expected) if (kind === "integer") set.add(position);
      return set;
    };
    const englishCounts = counted(english);
    if (englishCounts.size) {
      const givenCounts = counted(loc);
      for (const position of englishCounts) if (!givenCounts.has(position)) list.push(`English varies by count (argument ${position}), so this needs plural forms (${forms.join(", ")})`);
      const dropsCount = (form) => (lang === "ar" ? ["zero", "one", "two"].includes(form) : !["fr", "pt-BR", "ru"].includes(lang) && form === "one");
      for (const [name, s] of Object.entries(loc.substitutions ?? {})) {
        const plural = s.variations?.plural;
        if (!plural) continue;
        if (!new RegExp(`%(\\d+\\$)?#@${name}@`).test(loc.stringUnit?.value ?? "")) list.push(`substitution "${name}" isn't used in the text`);
        for (const [form, unit] of Object.entries(plural)) {
          if (!unit.stringUnit || unit.stringUnit.state !== "translated") {
            list.push(`(${name}, ${form}) not marked translated`);
            continue;
          }
          const value = unit.stringUnit.value ?? "";
          if (!value.trim()) list.push(`(${name}, ${form}) empty translation`);
          else if (!value.includes("%arg") && !dropsCount(form)) list.push(`(${name}, ${form}) %arg is missing`);
        }
      }
    }
    const texts = [];
    if (loc.variations?.plural) {
      for (const form of forms) if (!loc.variations.plural[form]) list.push(`missing plural form "${form}"`);
      for (const [form, unit] of Object.entries(loc.variations.plural)) texts.push([form, unit.stringUnit, {}]);
    } else {
      texts.push(["", loc.stringUnit, loc.substitutions ?? {}]);
      for (const [name, substitution] of Object.entries(loc.substitutions ?? {})) {
        const plural = substitution.variations?.plural ?? {};
        for (const form of forms) if (!plural[form]) list.push(`substitution "${name}" is missing plural form "${form}"`);
      }
    }
    for (const [label, unit, substitutions] of texts) {
      if (!unit || unit.state !== "translated") {
        list.push(`${label ? `(${label}) ` : ""}not marked translated`);
        continue;
      }
      const value = unit.value ?? "";
      if (!value.trim()) list.push("empty translation");
      if (lang === "ar" && /[٠-٩]/.test(value)) list.push("Arabic-Indic digits");
      const given = argumentsOf(value, substitutions);
      for (const [position, kind] of given) if (expected.get(position) !== kind) list.push(`argument ${position} (${kind}) doesn't match the English`);
      const canDropCount = lang === "ar" ? Boolean(label) : !["fr", "pt-BR", "ru"].includes(lang) && label === "one";
      for (const [position, kind] of expected) if (!given.has(position) && !(canDropCount && kind !== "object")) list.push(`argument ${position} is missing`);
      if (lang === "ar") {
        for (const match of value.matchAll(/%(\d+\$)?@/g)) {
          if (value[match.index - 1] !== "⁨" || value[match.index + match[0].length] !== "⁩") {
            list.push(`wrap ${match[0]} in U+2068 … U+2069`);
            break;
          }
        }
      }
    }
    if (list.length) problems[lang] = list.slice(0, 20);
  }
  return problems;
}

/** Swift string literals, interpolations as placeholders: what the compiler would make keys of. */
function swiftLiterals(text) {
  const out = [];
  const starts = lineStarts(text);
  let i = 0;
  const parseString = (at) => {
    // at points at the first '#' or '"'
    let j = at;
    let hashes = 0;
    while (text[j] === "#") {
      hashes++;
      j++;
    }
    if (text[j] !== '"') return null;
    const multi = text.startsWith('"""', j);
    j += multi ? 3 : 1;
    const close = (multi ? '"""' : '"') + "#".repeat(hashes);
    const escape = "\\" + "#".repeat(hashes);
    let value = "";
    while (j < text.length) {
      if (text.startsWith(close, j)) return { value, end: j + close.length };
      if (!multi && text[j] === "\n") return { value, end: j };
      if (text.startsWith(escape, j)) {
        const n = text[j + escape.length];
        j += escape.length + 1;
        if (n === "(") {
          let depth = 1;
          while (j < text.length && depth > 0) {
            if (text[j] === '"' || (text[j] === "#" && /^#+"/.test(text.slice(j, j + 8)))) {
              const inner = parseString(j);
              if (inner) {
                j = inner.end;
                continue;
              }
            }
            if (text[j] === "(") depth++;
            else if (text[j] === ")") depth--;
            j++;
          }
          value += "\u0001";
        } else if (n === "n") value += "\n";
        else if (n === "t") value += "\t";
        else if (n === "0") value += "\0";
        else if (n === "u" && text[j] === "{") {
          const end = text.indexOf("}", j);
          value += String.fromCodePoint(parseInt(text.slice(j + 1, end), 16));
          j = end + 1;
        } else if (n === "\n") {
          // line continuation in a multi-line string
        } else value += n;
        continue;
      }
      value += text[j++];
    }
    return { value, end: j };
  };
  while (i < text.length) {
    const c = text[i];
    if (c === "/" && text[i + 1] === "/") {
      const nl = text.indexOf("\n", i);
      i = nl < 0 ? text.length : nl;
      continue;
    }
    if (c === "/" && text[i + 1] === "*") {
      let depth = 1;
      i += 2;
      while (i < text.length && depth > 0) {
        if (text[i] === "/" && text[i + 1] === "*") {
          depth++;
          i += 2;
        } else if (text[i] === "*" && text[i + 1] === "/") {
          depth--;
          i += 2;
        } else i++;
      }
      continue;
    }
    if (c === '"' || (c === "#" && /^#+"/.test(text.slice(i, i + 8)))) {
      const s = parseString(i);
      if (s) {
        // A literal the code uses as data (a JSON key, a symbol name, a comparison) rather than as text to show.
        const before = text.slice(Math.max(0, i - 40), i);
        const after = text.slice(s.end, s.end + 4);
        const data = /(?:\[\s*|systemImage:\s*|Image\(\s*|named:\s*|==\s*|!=\s*|\bcase\s+(?:"[^"]*",\s*)*|\.(?:text|flag|long|int|double|bool|object|array|string)\(\s*|forKey:\s*|separator:\s*|optionalAmount\([^)]*,\s*|"\s*,\s*|\b(?:dimension|kind|status|type|id|key|method|mode|tag):\s*)$/.test(before) || /^\s*[:\]]/.test(after);
        out.push({ value: s.value, line: lineAt(starts, i), data, defaultValue: /defaultValue:\s*$/.test(before) });
        i = Math.max(s.end, i + 1);
        continue;
      }
    }
    i++;
  }
  return out;
}

function iosSurface(rev) {
  const files = lsTree(rev, ["ios"]);
  const catalogPaths = files.filter((p) => p.startsWith(IOS_CATALOG_DIR + "/") && p.endsWith(".xcstrings") && !p.slice(IOS_CATALOG_DIR.length + 1).includes("/"));
  const swift = files.filter((p) => p.endsWith(".swift") && !p.split("/").some((d) => /Tests$/.test(d)));
  const blobs = readBlobs(rev, [...catalogPaths, ...swift]);
  const keys = new Map(); // `${table}\u0000${key}` -> { table, key, entry, english }
  for (const p of catalogPaths) {
    const table = basename(p, ".xcstrings");
    const catalog = JSON.parse(blobs.get(p));
    for (const [key, entry] of Object.entries(catalog.strings ?? {})) keys.set(`${table}\u0000${key}`, { table, key, entry, english: iosEnglish(key, entry), file: p });
  }
  const literals = new Map(); // skeleton -> sites
  for (const p of swift) {
    for (const lit of swiftLiterals(blobs.get(p))) {
      // A keyed string's English default belongs to its key, not to a key spelled like it.
      if (lit.defaultValue) continue;
      const sk = norm(lit.value.replace(/\u0001/g, PH));
      if (!sk || sk.length > 600) continue;
      if (!literals.has(sk)) literals.set(sk, []);
      if (literals.get(sk).some((x) => x.file === p && x.line === lit.line)) continue;
      literals.get(sk).push({ file: p, line: lit.line, data: lit.data });
    }
  }
  return { keys, literals, blobs, swift };
}
const iosSkeleton = (key) => norm(skeleton(key));

// ---------------------------------------------------------------- Help (getting-started page)

function htmlBlocks(html) {
  if (!html) return [];
  const article = html.match(/<article class="guide">([\s\S]*?)<\/article>/)?.[1] ?? "";
  const head = [html.match(/<h1 id="page-title">([^<]+)<\/h1>/)?.[1], html.match(/<p class="lead">([^<]+)<\/p>/)?.[1]].filter(Boolean);
  const blocks = [...head];
  for (const m of article.matchAll(/<(h[1-6]|p|li|dt|dd|th|td|figcaption|summary|caption)\b[^>]*>([\s\S]*?)<\/\1>/g)) {
    const text = xmlDecode(m[2].replace(/<[^>]+>/g, " ")).replace(/\s+/g, " ").trim();
    if (text) blocks.push(text);
  }
  const starts = lineStarts(html);
  return blocks.map((text) => {
    const at = html.indexOf(text.slice(0, 30));
    return { text, line: at >= 0 ? lineAt(starts, at) : 1 };
  });
}

// ---------------------------------------------------------------- Search's phrase catalog and registry

const PHRASE_LISTS = ["periodPrefixes", "months", "monthsShort", "monthTemplates", "fillers"];
const phraseList = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === "string" && x.trim()) : []);
/** A catalog's rows: unit -> { list, complete }. Examples are complete with both kinds. */
function phraseUnits(cat) {
  const out = new Map();
  if (!cat || typeof cat !== "object") return out;
  const add = (unit, list, complete = list.length > 0) => out.set(unit, { list, complete });
  for (const [key, aliases] of Object.entries(cat.destinations ?? {})) add(`destinations.${key}`, phraseList(aliases));
  for (const [name, intent] of Object.entries(cat.intents ?? {})) {
    add(`intents.${name}.patterns`, phraseList(intent?.patterns));
    const positive = phraseList(intent?.examples?.positive);
    const ambiguous = phraseList(intent?.examples?.ambiguous);
    add(`intents.${name}.examples`, [...positive.map((x) => `positive: ${x}`), ...ambiguous.map((x) => `ambiguous: ${x}`)], positive.length > 0 && ambiguous.length > 0);
  }
  for (const [rule, phrases] of Object.entries(cat.periods ?? {})) add(`periods.${rule}`, phraseList(phrases));
  for (const name of PHRASE_LISTS) if (name in cat) add(name, phraseList(cat[name]), name.startsWith("months") ? phraseList(cat[name]).length === 12 : undefined);
  for (const [name, v] of Object.entries(cat.slots ?? {})) add(`slots.${name}`, phraseList(v));
  for (const [name, v] of Object.entries(cat.cues ?? {})) add(`cues.${name}`, phraseList(v));
  return out;
}
/** The line of a unit's key in a catalog file, found by walking its path. */
function jsonLine(text, unit) {
  const parts = unit.split(".");
  // destinations.<key> keeps the dots of its key.
  const path = parts[0] === "destinations" ? ["destinations", parts.slice(1).join(".")] : parts;
  let at = 0;
  for (const part of path) {
    const i = text.indexOf(`"${part}"`, at);
    if (i < 0) break;
    at = i;
  }
  return lineAt(lineStarts(text), at);
}
function phrasesSurface(rev) {
  const files = lsTree(rev, [PHRASE_DIR]).filter((p) => p.endsWith(".json"));
  const blobs = readBlobs(rev, files);
  const cats = {};
  for (const [file, text] of blobs) {
    let json;
    try {
      json = JSON.parse(text);
    } catch (err) {
      die(`${file} at ${rev.slice(0, 8)} is not JSON: ${err.message}`);
    }
    cats[basename(file, ".json")] = { file, text, json, units: phraseUnits(json) };
  }
  return { cats, en: cats.en ?? null };
}
/** Arguments of a call, split at its top-level commas (strings, brackets and parentheses kept whole). */
function splitTop(text) {
  const out = [];
  let cur = "";
  let depth = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '"') {
      const lit = rustLiteral(text, i + 1);
      const end = lit ? lit.end : text.length;
      cur += text.slice(i, end);
      i = end - 1;
      continue;
    }
    if (c === "(" || c === "[") depth++;
    if (c === ")" || c === "]") depth--;
    if (c === "," && depth === 0) {
      out.push(cur.trim());
      cur = "";
      continue;
    }
    cur += c;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}
const REGISTRY_PLATFORMS = { ALL: ["desktop", "ios", "android"], DESKTOP: ["desktop"], PHONES: ["ios", "android"], NOT_ANDROID: ["desktop", "ios"], ANDROID: ["android"] };
/** search/registry.rs SPECS: id -> { group, area, kind, platforms, capabilities, title, line }. */
function registrySurface(rev) {
  const text = readBlobs(rev, [REGISTRY_SOURCE]).get(REGISTRY_SOURCE);
  const specs = new Map();
  if (!text) return { specs };
  const from = text.indexOf("static SPECS");
  if (from < 0) return { specs };
  const to = text.indexOf("\n];", from);
  const starts = lineStarts(text);
  let i = from;
  for (;;) {
    const j = text.indexOf("spec(", i);
    if (j < 0 || (to > 0 && j > to)) break;
    let depth = 0;
    let k = j + 4;
    for (; k < text.length; k++) {
      const c = text[k];
      if (c === '"') {
        k = (rustLiteral(text, k + 1)?.end ?? text.length) - 1;
        continue;
      }
      if (c === "(") depth++;
      else if (c === ")" && --depth === 0) break;
    }
    i = k + 1;
    const args = splitTop(text.slice(j + 5, k));
    if (args.length < 9) continue;
    const str = (a) => (a.startsWith('"') ? rustLiteral(a, 1)?.value ?? null : null);
    const id = str(args[0]);
    const title = str(args[args.length - 1]);
    if (!id || title === null) continue;
    const platforms = REGISTRY_PLATFORMS[args[4]] ?? [...args[4].matchAll(/Platform::(\w+)/g)].map((m) => m[1].toLowerCase());
    const capabilities = args[5] === "NO_CAPS" ? [] : [...args[5].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    specs.set(id, { id, group: args[1].replace(/^G(?=[A-Z])/, ""), area: str(args[2]) ?? args[2], kind: args[3], platforms, capabilities, title, line: lineAt(starts, j) });
  }
  return { specs };
}

// ---------------------------------------------------------------- read both revisions

console.error(`consolidate: ${short(BASE)}..${short(HEAD)}`);
const S = { base: {}, head: {} };
for (const [which, rev] of [["base", BASE], ["head", HEAD]]) {
  S[which].rust = rustSurface(rev);
  S[which].desktop = desktopSurface(rev);
  S[which].android = androidSurface(rev);
  S[which].ios = iosSurface(rev);
  S[which].help = htmlBlocks(readBlobs(rev, [HELP_SOURCE]).get(HELP_SOURCE));
  S[which].phrases = phrasesSurface(rev);
  S[which].registry = registrySurface(rev);
}
const SEARCH_ONLY = new Set(["phrases", "registry"]);
// The destinations Android titles itself (App.kt's searchTitles); for the rest the engine shows the
// registry's English title (reports/android.md, "Registry titles").
const ANDROID_APP = "android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt";
const ANDROID_TITLED = (() => {
  const text = readBlobs(HEAD, [ANDROID_APP]).get(ANDROID_APP) ?? "";
  const at = text.indexOf("val searchTitles = mapOf(");
  if (at < 0) return null;
  const body = text.slice(at, text.indexOf("\n    )", at));
  return new Set([...body.matchAll(/"([\w.]+)" to stringResource/g)].map((m) => m[1]));
})();
const androidEnglish = (spec) => Boolean(ANDROID_TITLED) && spec.platforms.includes("android") && !ANDROID_TITLED.has(spec.id);

// ---------------------------------------------------------------- hunks, for pairing rewordings by call site

const HUNKS = new Map(); // newPath -> [{oldPath, oldStart, oldEnd, newStart, newEnd}]
const HUNKS_OLD = new Map(); // oldPath -> same objects
{
  const diff = git(["diff", "-M", "-U3", "--no-color", "--no-ext-diff", BASE, HEAD, "--", "crates", "desktop/src", "desktop/src-tauri/src", "ios", "android"]);
  let oldPath = null;
  let newPath = null;
  for (const line of diff.split("\n")) {
    if (line.startsWith("--- ")) oldPath = line === "--- /dev/null" ? null : line.slice(6);
    else if (line.startsWith("+++ ")) newPath = line === "+++ /dev/null" ? null : line.slice(6);
    else if (line.startsWith("@@ ")) {
      const m = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(line);
      if (!m) continue;
      const h = { oldPath, newPath, oldStart: +m[1], oldEnd: +m[1] + Math.max(0, (m[2] === undefined ? 1 : +m[2]) - 1), newStart: +m[3], newEnd: +m[3] + Math.max(0, (m[4] === undefined ? 1 : +m[4]) - 1) };
      if (newPath) {
        if (!HUNKS.has(newPath)) HUNKS.set(newPath, []);
        HUNKS.get(newPath).push(h);
      }
      if (oldPath) {
        if (!HUNKS_OLD.has(oldPath)) HUNKS_OLD.set(oldPath, []);
        HUNKS_OLD.get(oldPath).push(h);
      }
    }
  }
}
function sameHunk(oldSites, newSites) {
  for (const o of oldSites) {
    for (const h of HUNKS_OLD.get(o.file) ?? []) {
      if (o.line < h.oldStart || o.line > h.oldEnd) continue;
      if (newSites.some((n) => n.file === h.newPath && n.line >= h.newStart && n.line <= h.newEnd)) return true;
    }
  }
  return false;
}

// ---------------------------------------------------------------- entries

const entries = [];
function entry(e) {
  e.id = `${e.platform}:${e.table ? e.table + ":" : ""}${e.key}`;
  e.sites = e.sites ?? [];
  e.oldSites = e.oldSites ?? [];
  entries.push(e);
  return e;
}
const helpSite = (sites) => sites.length > 0 && sites.every((s) => s.file.startsWith(HELP_GUIDE_DIR));

// Rust
{
  const b = S.base.rust;
  const h = S.head.rust;
  const missingAtHead = (key) => LANGS.filter((l) => !h.catalogs[l].MESSAGES.has(key) && !h.catalogs[l].SERVER.has(key));
  for (const [key, sites] of h.keys) {
    if (b.keys.has(key)) continue;
    entry({ platform: helpSite(sites) ? "help" : "rust", key, action: "add", english: key, sites, plural: /\{\w+\|/.test(key), missing: missingAtHead(key) });
  }
  for (const [key, sites] of b.keys) {
    if (h.keys.has(key)) continue;
    const still = LANGS.filter((l) => h.catalogs[l].MESSAGES.has(key));
    entry({ platform: helpSite(sites) ? "help" : "rust", key, action: "remove", english: key, oldSites: sites, plural: /\{\w+\|/.test(key), catalogsStill: still });
  }
}
// Desktop
{
  const b = S.base.desktop;
  const h = S.head.desktop;
  const missingAtHead = (key) => LANGS.filter((l) => !h.catalogs[l].has(key));
  for (const [key, k] of h.keys) {
    const old = b.keys.get(key);
    const ones = [...k.ones];
    if (!old) {
      entry({ platform: "desktop", key, action: "add", english: key, ones, plural: k.plural, sites: k.sites, missing: missingAtHead(key) });
      continue;
    }
    const oldOnes = [...old.ones];
    if (old.plural !== k.plural || ones.sort().join("\u0000") !== oldOnes.sort().join("\u0000")) {
      const kindWrong = LANGS.filter((l) => h.catalogs[l].has(key) && (typeof h.catalogs[l].get(key) === "object") !== k.plural);
      entry({ platform: "desktop", key, action: "change", english: key, ones, oldOnes, plural: k.plural, oldPlural: old.plural, sites: k.sites, oldSites: old.sites, missing: missingAtHead(key), kindWrong, change: old.plural !== k.plural ? (k.plural ? "now a count (tn): needs plural forms" : "no longer a count") : "its one form changed" });
    }
  }
  for (const [key, k] of b.keys) {
    if (h.keys.has(key)) continue;
    const still = LANGS.filter((l) => h.catalogs[l].has(key));
    entry({ platform: "desktop", key, action: "remove", english: key, plural: k.plural, ones: [...k.ones], oldSites: k.sites, catalogsStill: still });
  }
}
// Android
{
  const b = S.base.android;
  const h = S.head.android;
  const missingAtHead = (name, s) => LANGS.filter((l) => {
    const t = h.translations[l].get(name);
    return s.fixed ? false : !t || t.kind !== s.kind;
  });
  const english = (s) => (s.kind === "plurals" ? Object.entries(s.forms).map(([q, v]) => `${q}: ${v}`).join("; ") : s.text);
  for (const [name, s] of h.strings) {
    const old = b.strings.get(name);
    const refs = h.refs.get(name) ?? [];
    const sites = [{ file: s.file, line: s.line }, ...refs];
    if (!old) {
      entry({ platform: "android", key: name, action: "add", english: english(s), other: s.text, plural: s.kind === "plurals", fixed: s.fixed, sites, block: s.block, note: s.note, missing: missingAtHead(name, s), unreferenced: !refs.length });
      continue;
    }
    if (english(old) !== english(s) || old.kind !== s.kind) {
      const updated = LANGS.filter((l) => {
        const t0 = b.translations[l].get(name);
        const t1 = h.translations[l].get(name);
        return t1 && JSON.stringify(t0?.forms ?? t0?.text) !== JSON.stringify(t1.forms ?? t1.text);
      });
      entry({ platform: "android", key: name, action: "change", english: english(s), oldEnglish: english(old), other: s.text, plural: s.kind === "plurals", oldPlural: old.kind === "plurals", fixed: s.fixed, sites, oldSites: [{ file: old.file, line: old.line }], block: s.block, note: s.note, missing: missingAtHead(name, s), updated });
      continue;
    }
    const oldRefs = b.refs.get(name) ?? [];
    if (oldRefs.length && !refs.length) {
      const still = LANGS.filter((l) => h.translations[l].has(name));
      entry({ platform: "android", key: name, action: "unused", english: english(s), other: s.text, plural: s.kind === "plurals", sites: [{ file: s.file, line: s.line }], oldSites: oldRefs, block: s.block, note: s.note, catalogsStill: still });
    }
  }
  for (const [name, s] of b.strings) {
    if (h.strings.has(name)) continue;
    const still = LANGS.filter((l) => h.translations[l].has(name));
    entry({ platform: "android", key: name, action: "remove", english: english(s), other: s.text, plural: s.kind === "plurals", oldSites: [{ file: s.file, line: s.line }, ...(b.refs.get(name) ?? [])], block: s.block, note: s.note, catalogsStill: still, refsNow: h.refs.get(name) ?? [] });
  }
}
// iOS
{
  const b = S.base.ios;
  const h = S.head.ios;
  // An App Intents summary ("${show} ${group}") comes from metadata, not a Swift literal.
  const sitesOf = (surface, key) => (key.includes("${") ? [] : surface.literals.get(iosSkeleton(key)) ?? []);
  for (const [id, k] of h.keys) {
    const old = b.keys.get(id);
    const problems = iosProblems(k.table, k.key, k.entry);
    const missing = Object.keys(problems);
    const sites = k.table === "Localizable" ? sitesOf(h, k.key) : [];
    const plural = iosIsPlural(k.english);
    if (!old) {
      entry({ platform: "ios", table: k.table, key: k.key, action: "add", english: iosEnglishText(k.english), other: iosOther(k.english), plural, sites, missing, problems, comment: k.entry.comment, note: k.entry.comment, stale: !sites.length && k.table === "Localizable" && !k.key.includes("${") });
      continue;
    }
    if (JSON.stringify(old.english) !== JSON.stringify(k.english)) {
      const updated = LANGS.filter((l) => JSON.stringify(old.entry.localizations?.[l]) !== JSON.stringify(k.entry.localizations?.[l]));
      entry({ platform: "ios", table: k.table, key: k.key, action: "change", english: iosEnglishText(k.english), oldEnglish: iosEnglishText(old.english), other: iosOther(k.english), plural, oldPlural: iosIsPlural(old.english), sites, missing, problems, updated, comment: k.entry.comment, note: k.entry.comment });
      continue;
    }
    if (k.table === "Localizable") {
      const before = sitesOf(b, k.key);
      if (before.length && !sites.length) {
        entry({ platform: "ios", table: k.table, key: k.key, action: "unused", english: iosEnglishText(k.english), other: iosOther(k.english), plural, oldSites: before, stale: k.entry.extractionState === "stale" });
      }
    }
  }
  for (const [id, k] of b.keys) {
    if (h.keys.has(id)) continue;
    entry({ platform: "ios", table: k.table, key: k.key, action: "remove", english: iosEnglishText(k.english), other: iosOther(k.english), plural: iosIsPlural(k.english), oldSites: k.table === "Localizable" ? sitesOf(b, k.key) : [] });
  }
}
// Help page
{
  const b = S.base.help;
  const h = S.head.help;
  const before = new Map(b.map((x) => [x.text, x]));
  const after = new Map(h.map((x) => [x.text, x]));
  for (const x of h) if (!before.has(x.text)) entry({ platform: "help", key: x.text, action: "add", english: x.text, sites: [{ file: HELP_SOURCE, line: x.line }], page: true, missing: [] });
  for (const x of b) if (!after.has(x.text)) entry({ platform: "help", key: x.text, action: "remove", english: x.text, oldSites: [{ file: HELP_SOURCE, line: x.line }], page: true });
}

// Search's phrase catalog: English rows, each language's file translated when it fills the row.
{
  const b = S.base.phrases.en;
  const h = S.head.phrases.en;
  const before = b?.units ?? new Map();
  const after = h?.units ?? new Map();
  const cats = S.head.phrases.cats;
  const missingAtHead = (unit) => LANGS.filter((l) => !cats[l]?.units.get(unit)?.complete);
  const join = (list) => list.join(" · ");
  for (const [unit, u] of after) {
    const old = before.get(unit);
    const sites = [{ file: h.file, line: jsonLine(h.text, unit) }];
    if (!old) {
      entry({ platform: "phrases", key: unit, action: "add", english: join(u.list), list: u.list, sites, missing: missingAtHead(unit) });
      continue;
    }
    if (join(old.list) !== join(u.list)) {
      const updated = LANGS.filter((l) => join(S.base.phrases.cats[l]?.units.get(unit)?.list ?? []) !== join(cats[l]?.units.get(unit)?.list ?? []));
      entry({ platform: "phrases", key: unit, action: "change", english: join(u.list), oldEnglish: join(old.list), list: u.list, sites, oldSites: [{ file: b.file, line: jsonLine(b.text, unit) }], missing: missingAtHead(unit), updated });
    }
  }
  for (const [unit, u] of before) {
    if (after.has(unit)) continue;
    entry({ platform: "phrases", key: unit, action: "remove", english: join(u.list), list: u.list, oldSites: [{ file: b.file, line: jsonLine(b.text, unit) }], catalogsStill: LANGS.filter((l) => cats[l]?.units.get(unit)?.list.length) });
  }
}
// Search's registry: fallback titles, never translated.
{
  const b = S.base.registry.specs;
  const h = S.head.registry.specs;
  for (const [id, spec] of h) {
    const old = b.get(id);
    const sites = [{ file: REGISTRY_SOURCE, line: spec.line }];
    if (!old) entry({ platform: "registry", key: id, action: "add", english: spec.title, spec, sites });
    else if (old.title !== spec.title) entry({ platform: "registry", key: id, action: "change", english: spec.title, oldEnglish: old.title, spec, sites, oldSites: [{ file: REGISTRY_SOURCE, line: old.line }] });
  }
  for (const [id, spec] of b) if (!h.has(id)) entry({ platform: "registry", key: id, action: "remove", english: spec.title, spec, oldSites: [{ file: REGISTRY_SOURCE, line: spec.line }] });
}

// Rewordings: a key removed (or no longer used) and a key added at the same call site.
{
  const pairable = (p) => (p === "help" ? "rust" : p);
  const gone = entries.filter((e) => (e.action === "remove" || e.action === "unused") && !SEARCH_ONLY.has(e.platform));
  const fresh = entries.filter((e) => e.action === "add" && !e.page && !SEARCH_ONLY.has(e.platform));
  const candidates = [];
  for (const g of gone) {
    for (const a of fresh) {
      if (pairable(g.platform) !== pairable(a.platform) || (g.table ?? "") !== (a.table ?? "")) continue;
      const score = similarity(g.platform === "android" ? g.english : g.key, a.platform === "android" ? a.english : a.key);
      if (g.platform === "android") {
        // A renamed resource: same English under a new name, or reworded in the same hunk.
        if (norm(g.english) === norm(a.english)) candidates.push({ g, a, score: 2, how: "renamed" });
        else if (g.action === "remove" && score >= 0.5 && sameHunk(g.oldSites.slice(0, 1), a.sites.slice(0, 1))) candidates.push({ g, a, score, how: "renamed and reworded" });
        continue;
      }
      if (score >= 0.4 && g.oldSites.length && a.sites.length && sameHunk(g.oldSites, a.sites)) candidates.push({ g, a, score, how: "reworded" });
    }
  }
  candidates.sort((x, y) => y.score - x.score);
  const used = new Set();
  for (const c of candidates) {
    if (used.has(c.g.id) || used.has(c.a.id)) continue;
    used.add(c.g.id);
    used.add(c.a.id);
    c.a.reword = { from: c.g.key, fromEnglish: c.g.english, how: c.how, score: Number(c.score.toFixed(2)) };
    c.g.rewordedTo = c.a.key;
  }
}

// ---------------------------------------------------------------- inventories

function splitRow(line) {
  const cells = [];
  let cur = "";
  let tick = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (c === "\\" && line[i + 1] === "|") {
      cur += "|";
      i++;
      continue;
    }
    if (c === "`") tick = !tick;
    if (c === "|" && !tick) {
      cells.push(cur);
      cur = "";
      continue;
    }
    cur += c;
  }
  cells.push(cur);
  return cells.slice(1, -1).map((c) => c.trim());
}
function platformsOf(text) {
  const p = new Set();
  if (/\bdesktop\b|desktop\/|\.tsx\b|\b(?:t|tn|msg|tc)\(|Tauri|`t`\/`tn`/i.test(text)) p.add("desktop");
  if (/\biOS\b|iPhone|iPad|\.swift\b|ios\/|xcstrings|WidgetKit|App Intent|\bSwift\b|Localizable|InfoPlist|AppShortcuts/.test(text)) p.add("ios");
  if (/Android|strings\.xml|\.kt\b|android\/|R\.string|R\.plurals|Glance/.test(text)) p.add("android");
  if (/crates\/|\bt!\(|`t!`|\btr\(|\bRust\b|\.rs\b|\bengine\b/i.test(text)) p.add("rust");
  return p;
}
const SAME = /^(?:same|same as above\.?|as above\.?|ditto|same\.)$/i;

function parseInventories(sources) {
  const rows = [];
  const notes = [];
  for (const source of sources) {
    for (const { rel, text } of source.files) {
      const lines = text.split("\n");
      let heading = "";
      let headingPlatforms = new Set();
      let header = null;
      let prev = null;
      let section = "";
      for (let n = 0; n < lines.length; n++) {
        const line = lines[n];
        const h = /^(#+)\s+(.*)$/.exec(line);
        if (h) {
          heading = h[2];
          section = heading;
          const p = platformsOf(heading);
          headingPlatforms = h[1].length === 1 ? new Set() : p;
          if (h[1].length === 1 && p.size === 1) headingPlatforms = p;
          header = null;
          prev = null;
          continue;
        }
        if (/^\s*[-*] /.test(line) && /English to look at|open|question/i.test(section)) {
          let text = line.replace(/^\s*[-*] /, "");
          while (n + 1 < lines.length && /^\s{2,}\S/.test(lines[n + 1]) && !/^\s*[-*] /.test(lines[n + 1])) text += " " + lines[++n].trim();
          notes.push({ file: rel, line: n + 1, section, text });
          continue;
        }
        if (!line.startsWith("|")) {
          if (line.trim() === "") continue;
          header = header && line.startsWith("|") ? header : header;
          continue;
        }
        const cells = splitRow(line);
        if (/^\|\s*-{3,}/.test(line)) continue;
        if (lines[n + 1] && /^\|\s*-{3,}/.test(lines[n + 1])) {
          header = cells.map((c) => c.toLowerCase());
          prev = null;
          continue;
        }
        if (!header) continue;
        const row = { file: rel, line: n + 1, heading, type: null };
        if (header[0] === "brief and surface") {
          row.type = "inventory";
          const [surface, source, action, meaning, subs, constraints] = cells;
          row.surface = SAME.test(surface) && prev ? prev.surface : surface;
          row.source = source ?? "";
          row.action = action ?? "";
          row.meaning = SAME.test(meaning ?? "") && prev ? prev.meaning : meaning ?? "";
          row.subs = SAME.test(subs ?? "") && prev ? prev.subs : subs ?? "";
          row.constraints = SAME.test(constraints ?? "") && prev ? prev.constraints : constraints ?? "";
          let p = platformsOf(row.source.replace(/^same\b.*$/i, ""));
          if (!p.size && /^same\b/i.test(row.source) && prev) p = new Set(prev.platforms);
          if (!p.size) p = platformsOf(row.surface);
          if (!p.size) p = new Set(headingPlatforms);
          if (!p.size && prev) p = new Set(prev.platforms);
          row.platforms = p;
          if (/guide\//.test(row.source)) row.platforms.add("help");
          if (row.platforms.has("rust")) row.platforms.add("help");
          row.hay = norm(`${row.source} ␞ ${row.action}`);
        } else if (header.includes("key")) {
          row.type = "keys";
          const col = (name) => cells[header.indexOf(name)] ?? "";
          let key = col("key").trim();
          const tick = /^`([\s\S]*)`$/.exec(key);
          if (tick) key = tick[1];
          const quoted = /^(['"])([\s\S]*)\1$/.exec(key);
          if (quoted) key = quoted[2];
          row.key = key;
          row.table = col("table") || (/InfoPlist/.test(heading) ? "InfoPlist" : /AppShortcuts/.test(heading) ? "AppShortcuts" : "Localizable");
          row.surface = "";
          row.source = `${row.table} \`${key}\``;
          row.action = col("change") || col("gap") || (/added/i.test(heading) ? "Add" : "");
          row.meaning = "";
          row.subs = col("english") && col("english") !== `\`${key}\`` ? col("english") : "";
          row.constraints = "";
          row.comment = col("comment");
          row.where = col("swift file") || col("where") || col("source");
          row.platforms = new Set(["ios"]);
          row.hay = norm(`\`${key}\``);
        } else continue;
        row.brief = briefOf(row);
        row.id = `${row.file}:${row.line}`;
        row.tokens = new Set([...`${row.source} ${row.action}`.matchAll(/[a-z][a-z0-9]*(?:_[a-z0-9]+)+|`([a-z][a-z0-9]*)`/g)].map((m) => m[1] ?? m[0]));
        rows.push(row);
        prev = row;
      }
    }
  }
  return { rows, notes };
}
function briefOf(row) {
  // Search's inventories are one per area: the file names it (desktop.md, engine.md, …).
  const f = basename(row.file, ".md");
  if (BRIEFS[f]) return f;
  if (/^help\b/i.test(row.surface || "")) return "help";
  return null;
}

const INV = parseInventories(INV_SOURCES);
const NOTES = NOTES_SOURCE ? JSON.parse(NOTES_SOURCE.text) : { meanings: {}, verdicts: {}, decisions: [], keys: {} };
NOTES.meanings ??= {};
NOTES.verdicts ??= {};
NOTES.decisions ??= [];
NOTES.intents ??= {};
NOTES.periods ??= {};
NOTES.lists ??= {};

// Head-wide keys, for rows that list strings this range didn't change.
const HEAD_KEYS = {
  rust: new Set(S.head.rust.keys.keys()),
  desktop: new Set(S.head.desktop.keys.keys()),
  android: new Set(S.head.android.strings.keys()),
  ios: new Set([...S.head.ios.keys.values()].map((k) => k.key)),
};
const BASE_KEYS = {
  rust: new Set(S.base.rust.keys.keys()),
  desktop: new Set(S.base.desktop.keys.keys()),
  android: new Set(S.base.android.strings.keys()),
  ios: new Set([...S.base.ios.keys.values()].map((k) => k.key)),
};

/** Where a key sits in a row's source and action cells, between quotes or backticks. */
function rowHas(row, key, platform) {
  if (platform === "android") return row.tokens.has(key);
  if (row.type === "keys") return row.key === key || norm(row.key) === norm(key);
  const needle = norm(key);
  if (!needle) return false;
  const hay = row.hay;
  let at = hay.indexOf(needle);
  const bound = (c) => c === undefined || c === '"' || c === "'" || c === "`";
  while (at >= 0) {
    if (bound(hay[at - 1]) && bound(hay[at + needle.length])) return "exact";
    at = hay.indexOf(needle, at + 1);
  }
  return false;
}
function rowHasSkeleton(row, key) {
  if (row.type === "keys") return norm(skeleton(row.key)) === norm(skeleton(key));
  const sk = norm(skeleton(key));
  if (stripped(key).split(" ").filter(Boolean).length < 2) return false;
  row.skHay ??= norm(skeleton(row.hay));
  const hay = row.skHay;
  let at = hay.indexOf(sk);
  const bound = (c) => c === undefined || c === '"' || c === "'" || c === "`";
  while (at >= 0) {
    if (bound(hay[at - 1]) && bound(hay[at + sk.length])) return true;
    at = hay.indexOf(sk, at + 1);
  }
  return false;
}
const compatible = (row, platform) => row.platforms.has(platform) || (platform === "help" && row.platforms.has("rust")) || row.platforms.size === 0;

function matchRows(key, platform) {
  const same = [];
  const other = [];
  for (const row of INV.rows) {
    const ok = compatible(row, platform);
    if (platform === "android") {
      if (ok && row.tokens.has(key)) same.push(row);
      continue;
    }
    if (row.type === "keys" && platform !== "ios") continue;
    if (rowHas(row, key, platform) || rowHasSkeleton(row, key)) (ok ? same : other).push(row);
  }
  return { same, other };
}

const GENERIC = /^(?:same|as above|as on the desktop|as desktop|as the desktop|—|-|none|)\.?$/i;
const DEFERS = /^(?:as |same |like |see )/i;
function bestRow(rows) {
  const score = (r) => (r.type === "inventory" ? 4 : 0) + (r.meaning && !GENERIC.test(r.meaning.trim()) ? 2 : 0) + (r.meaning && !DEFERS.test(r.meaning.trim()) ? 1 : 0) + (/^(add|change)/i.test(r.action) ? 1 : 0) + (/^reuse/i.test(r.action) ? -1 : 0);
  return [...rows].sort((a, b) => score(b) - score(a))[0];
}

/** The engine inventory's row for a part of the phrase catalog, or for the registry's titles. */
function searchRows(e) {
  const rows = INV.rows.filter((r) => r.type === "inventory" && basename(r.file, ".md") === "engine");
  const find = (re) => rows.filter((r) => re.test(r.source));
  if (e.platform === "registry") return find(/registry\.rs/);
  const k = e.key;
  if (k.startsWith("destinations.")) return find(/destinations\./);
  if (/^intents\.[^.]+\.patterns$/.test(k)) return find(/\.patterns/);
  if (/^intents\.[^.]+\.examples$/.test(k)) return find(/examples\.positive/);
  if (/^periods\.|^periodPrefixes$|^months|^monthTemplates$/.test(k)) return find(/periods\./);
  return find(/fillers|slots\.|cues\./);
}

// Each entry's rows, and each row's entries.
const ENGLISH_INDEX = new Map(); // stripped other-form -> entries (diff)
for (const e of entries) {
  if (SEARCH_ONLY.has(e.platform)) {
    e.rows = searchRows(e);
    e.otherRows = [];
    e.best = e.rows[0];
    continue;
  }
  const key = e.key;
  const { same, other } = matchRows(key, e.platform);
  if (e.reword) {
    const prior = matchRows(e.reword.from, e.platform);
    for (const r of prior.same) if (!same.includes(r)) same.push(r);
  }
  e.rows = same;
  e.otherRows = other;
  e.best = bestRow(same.filter((r) => r.type === "inventory")) ?? bestRow(same);
}
// Cross-platform rows for the same phrase lend a meaning to rows that have none.
const textOf = (e) => (e.platform === "android" ? e.other ?? e.english : e.platform === "ios" ? e.other ?? e.key : e.key);
const meaningful = (r) => r?.type === "inventory" && r.meaning && !GENERIC.test(r.meaning.trim());
const engineSide = (p) => p === "rust" || p === "help";
const byPhrase = new Map();
for (const e of entries) {
  const phrase = stripped(textOf(e));
  e.phrase = phrase;
  if (!byPhrase.has(phrase)) byPhrase.set(phrase, []);
  byPhrase.get(phrase).push(e);
}
for (const e of entries) {
  if (SEARCH_ONLY.has(e.platform) || (meaningful(e.best) && !DEFERS.test(e.best.meaning.trim()))) continue;
  const wordsIn = e.phrase.split(" ").filter(Boolean).length;
  const count = placeholderCount(textOf(e));
  const near = (p) => (engineSide(p) === engineSide(e.platform) ? 0 : 1);
  const shape = norm(skeleton(textOf(e))).replace(/[.!?:…]+$/, "");
  const siblings = wordsIn >= 1 ? (byPhrase.get(e.phrase) ?? []).filter((x) => x !== e && norm(skeleton(textOf(x))).replace(/[.!?:…]+$/, "") === shape) : [];
  const lenders = siblings.filter((x) => meaningful(x.best) && !DEFERS.test(x.best.meaning.trim())).sort((a, b) => near(a.platform) - near(b.platform));
  const rowNear = (r) => ([...r.platforms].some((p) => engineSide(p) === engineSide(e.platform)) ? 0 : 1);
  const fromOther = e.otherRows.filter((r) => meaningful(r) && !DEFERS.test(r.meaning.trim())).sort((a, b) => rowNear(a) - rowNear(b));
  const lender = lenders[0]?.best ?? fromOther[0];
  if (lender) e.borrowed = lender;
  if (!e.note) {
    const sib = siblings.find((x) => x.note);
    if (sib) e.borrowedNote = { text: sib.note, from: sib };
  }
}
for (const row of INV.rows) row.entries = [];
for (const e of entries) for (const r of e.rows) r.entries.push(e);

// ---------------------------------------------------------------- reconciliation

const live = (e) => e.action === "add" || e.action === "change";
const isTranslated = (e) => Array.isArray(e.missing) && e.missing.length === 0 && !e.page;

// (a) strings in the diff that no agent inventory lists (for their platform).
const bucketA = entries.filter((e) => live(e) && !e.rows.length && !e.fixed);
// (b) inventory rows that match no diff entry.
const bucketB = [];
for (const row of INV.rows) {
  if (row.entries.length) continue;
  // Does the row name a string that exists unchanged at head?
  let present = null;
  for (const p of ["android", "desktop", "rust", "ios"]) {
    if (!compatible(row, p) && !(p === "rust" && row.platforms.has("help"))) continue;
    if (p === "android") {
      const hit = [...row.tokens].find((t) => HEAD_KEYS.android.has(t));
      if (hit) present = { platform: p, key: hit };
    } else if (row.type === "keys") {
      if (HEAD_KEYS.ios.has(row.key)) present = { platform: "ios", key: row.key };
    } else {
      for (const k of HEAD_KEYS[p]) {
        if (k.length > 1 && rowHas(row, k, p) === "exact") {
          present = { platform: p, key: k };
          break;
        }
      }
    }
    if (present) break;
  }
  const unknownNames = row.platforms.has("android") ? [...row.tokens].filter((t) => t.includes("_") && !HEAD_KEYS.android.has(t) && !BASE_KEYS.android.has(t) && /^[a-z]+_[a-z0-9_]+$/.test(t)) : [];
  const reuse = /^(reuse|unchanged|no change|no new text|no text|none)/i.test(row.action.trim()) || /^(reuse|unchanged)/i.test(row.meaning ?? "");
  const noKey = /not a catalog|no catalog|^no new text|^no text|^no user-visible/i.test(row.action.trim()) || !(row.source.trim() || row.action.trim());
  const pluralCheck = row.type === "keys" && /no plural/i.test(row.action);
  const kind = present
    ? reuse
      ? "unchanged key, reused (expected)"
      : pluralCheck
        ? "checked for plural forms and left unchanged (expected)"
        : row.type === "keys"
          ? "listed key unchanged in this range"
          : "listed as new or changed, but unchanged in this range"
    : noKey
      ? "no key"
      : "no key found at head (stale or misspelled)";
  bucketB.push({ row, present, kind, unknownNames });
}
// Android rows whose resource names exist nowhere (misspellings), even if the row matched something else.
const misspelledNames = [];
for (const row of INV.rows) {
  if (!row.platforms.has("android")) continue;
  for (const t of row.tokens) {
    if (!t.includes("_") || HEAD_KEYS.android.has(t) || BASE_KEYS.android.has(t)) continue;
    if (!/^(?:[a-z]+_)+[a-z0-9]+$/.test(t)) continue;
    // Words that are Kotlin or Rust identifiers, not resources, are told apart by the code at head.
    const inCode = [...S.head.android.blobs.values()].some((text) => text.includes(t)) || [...S.head.rust.blobs.values()].some((text) => text.includes(t));
    misspelledNames.push({ row, name: t, inCode });
  }
}
// (c) English changed in place, and rewordings at the same call site.
const bucketC = entries.filter((e) => (e.action === "change") || (e.action === "add" && e.reword));
// (d) removed keys, and keys no longer used.
const CONSUMER_TEXT = {
  rust: [...S.head.rust.blobs].filter(([p]) => !p.startsWith(RUST_CATALOG_DIR + "/")),
  desktop: [...S.head.desktop.blobs].filter(([p]) => !p.split("/").includes("i18n")),
  ios: [...S.head.ios.blobs].filter(([p]) => p.endsWith(".swift")),
  android: [...S.head.android.blobs].filter(([p]) => S.head.android.code.includes(p)),
};
const TEST_PATH = /(^|\/)(test|tests|androidTest)\/|Tests?\/|\.test\.|_test\.rs$|\/tests\.rs$/;
for (const k of Object.keys(CONSUMER_TEXT)) CONSUMER_TEXT[k] = CONSUMER_TEXT[k].filter(([p]) => !TEST_PATH.test(p));
function grepLiteral(text, platforms = Object.keys(CONSUMER_TEXT)) {
  const hits = [];
  if (!text || text.length < 3) return hits;
  for (const group of platforms.map((p) => CONSUMER_TEXT[p])) {
    for (const [file, body] of group) {
      // The English as a whole string literal, in any of the languages' quotes.
      const quotes = file.endsWith(".swift") || file.endsWith(".rs") || file.endsWith(".kt") ? ['"'] : ['"', "'", "`"];
      const needle = quotes.map((qc) => qc + text + qc).find((n) => body.includes(n));
      if (!needle) continue;
      let at = body.indexOf(needle);
      while (at >= 0) {
        const start = body.lastIndexOf("\n", at) + 1;
        const end = body.indexOf("\n", at);
        hits.push({ file, line: body.slice(0, at).split("\n").length, text: body.slice(start, end < 0 ? undefined : end).trim().slice(0, 160) });
        at = body.indexOf(needle, at + needle.length);
        if (hits.length > 8) break;
      }
    }
  }
  return hits;
}
for (const e of entries) if (e.action === "add" && ((e.platform === "android" && e.unreferenced && !e.fixed) || (e.platform === "ios" && e.stale))) e.addedUnused = true;
const bucketD = entries.filter((e) => e.action === "remove" || e.action === "unused" || e.addedUnused);
for (const e of bucketD) {
  if (e.platform === "android") {
    const refs = (S.head.android.refs.get(e.key) ?? []).filter((r) => !TEST_PATH.test(r.file));
    const byString = CONSUMER_TEXT.android.filter(([, body]) => body.includes(`"${e.key}"`)).map(([file]) => ({ file, line: "?" }));
    e.consumers = [...refs, ...byString];
  } else if (e.platform === "ios") {
    const plain = !/%/.test(e.key) ? grepLiteral(e.key, ["ios"]) : [];
    e.consumers = plain;
  } else if (e.page) e.consumers = [];
  else if (e.platform === "desktop") e.consumers = grepLiteral(e.key, ["desktop", "rust"]);
  else e.consumers = grepLiteral(e.key);
}
// (e) the same English with different meanings.
const bucketE = [];
{
  const meaningOf = (r) => norm(r.meaning || "").toLowerCase();
  for (const e of entries.filter(live)) {
    if (e.platform === "android" || SEARCH_ONLY.has(e.platform)) continue;
    const rows = e.rows.filter((r) => r.type === "inventory" && r.meaning && !GENERIC.test(r.meaning.trim()) && !/^(as |same |as the |reuse)/i.test(r.meaning.trim()) && !/^reuse/i.test(r.action.trim()));
    const distinct = uniqBy(rows, meaningOf);
    const briefs = new Set(distinct.map((r) => r.brief));
    if (distinct.length >= 2 && (briefs.size >= 2 || new Set(distinct.map((r) => r.file)).size >= 2)) bucketE.push({ kind: "inventories give different meanings", entry: e, rows: distinct });
  }
  // Android names with one English: fine on Android, one shared key on desktop and iOS.
  const androidByText = new Map();
  for (const [name, s] of S.head.android.strings) {
    if (s.fixed) continue;
    const t = s.kind === "plurals" ? `plurals:${JSON.stringify(s.forms)}` : s.text;
    if (!androidByText.has(t)) androidByText.set(t, []);
    androidByText.get(t).push(name);
  }
  const fresh = new Set(entries.filter((e) => e.platform === "android" && live(e)).map((e) => e.key));
  for (const [text, names] of androidByText) {
    if (names.length < 2 || !names.some((n) => fresh.has(n)) || text.startsWith("plurals:")) continue;
    const shared = [...HEAD_KEYS.desktop].filter((k) => k === text).length + [...HEAD_KEYS.ios].filter((k) => k === text || norm(skeleton(k)) === norm(skeleton(text))).length;
    bucketE.push({ kind: shared ? "one English, several Android names; one key on desktop or iOS" : "one English, several Android names", english: text, names, shared: Boolean(shared) });
  }
}
// Keys that were already translated before this range, called from new places in it: their
// translations are reused there, which is right only when the new place means the same.
const ADDED = new Map(); // path -> [[first, last]] of lines this range added
{
  const diff = git(["diff", "-M", "-U0", "--no-color", "--no-ext-diff", BASE, HEAD, "--", "crates", "desktop/src", "desktop/src-tauri/src", "ios", "android"]);
  let path = null;
  for (const line of diff.split("\n")) {
    if (line.startsWith("+++ ")) path = line === "+++ /dev/null" ? null : line.slice(6);
    else if (line.startsWith("@@ ") && path) {
      const m = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(line);
      const count = m[2] === undefined ? 1 : +m[2];
      if (!count) continue;
      if (!ADDED.has(path)) ADDED.set(path, []);
      ADDED.get(path).push([+m[1], +m[1] + count - 1]);
    }
  }
}
const isAdded = (site) => (ADDED.get(site.file) ?? []).some(([a, b]) => site.line >= a && site.line <= b);
const bucketReuse = [];
{
  const perFile = (sites) => {
    const m = new Map();
    for (const x of sites) m.set(x.file, (m.get(x.file) ?? 0) + 1);
    return m;
  };
  // A file renamed in the range keeps its old name's count.
  const renamedFrom = new Map();
  for (const [path, hunks] of HUNKS) for (const h of hunks) if (h.oldPath && h.oldPath !== path) renamedFrom.set(path, h.oldPath);
  const consider = (platform, key, english, baseSites, headSites, translated) => {
    // Only text with words in it: a lone number or format is the same everywhere.
    if (!translated || !headSites.length || !/\p{L}{2}/u.test((typeof english === "string" ? english : key).replace(/%(?:\d\$)?(?:lld|ld|d|@|s)|\{\w+\}/g, ""))) return;
    const before = perFile(baseSites.filter((x) => !TEST_PATH.test(x.file)));
    const fresh = headSites.filter((x) => !TEST_PATH.test(x.file) && isAdded(x));
    const places = [...perFile(fresh).keys()].filter((file) => (perFile(headSites).get(file) ?? 0) > (before.get(file) ?? before.get(renamedFrom.get(file)) ?? 0) && !before.has(file) && !before.has(renamedFrom.get(file)));
    if (!places.length || !before.size) return;
    bucketReuse.push({ platform, key, english, before: [...before.keys()], sites: fresh.filter((x) => places.includes(x.file)) });
  };
  const baseDe = (platform, key) => {
    if (platform === "desktop") return Boolean(S.base.desktop.catalogs?.de?.has?.(key) ?? S.base.desktop.catalogs?.de?.[key]);
    return true;
  };
  for (const [key, sites] of S.head.rust.keys) {
    const was = S.base.rust.keys.get(key);
    const de = S.base.rust.catalogs.de;
    if (was) consider("rust", key, key, was, sites, de.MESSAGES.has(key) || de.SERVER.has(key));
  }
  for (const [key, k] of S.head.desktop.keys) {
    const was = S.base.desktop.keys.get(key);
    if (was) consider("desktop", key, key, was.sites, k.sites, baseDe("desktop", key));
  }
  for (const [id, k] of S.head.ios.keys) {
    if (k.table !== "Localizable" || !S.base.ios.keys.has(id)) continue;
    const sk = iosSkeleton(k.key);
    const shown = (sites) => sites.filter((x) => !x.data);
    consider("ios", k.key, k.english, shown(S.base.ios.literals.get(sk) ?? []), shown(S.head.ios.literals.get(sk) ?? []), Object.keys(S.base.ios.keys.get(id).entry.localizations ?? {}).some((l) => l !== "en"));
  }
  for (const [name, s] of S.head.android.strings) {
    const was = S.base.android.strings.get(name);
    if (!was || s.fixed || was.text !== s.text) continue;
    consider("android", name, s.text, S.base.android.refs.get(name) ?? [], S.head.android.refs.get(name) ?? [], true);
  }
}
for (const x of NOTES.extraE ?? []) bucketE.push({ kind: "lead-found", lead: x });

// (f) placeholder and plural mismatches between platforms for one phrase.
const bucketF = [];
{
  // Every head string of every platform, as (platform, text, placeholders, count-or-not).
  const all = [];
  for (const [key] of S.head.rust.keys) all.push({ platform: "engine", text: key, count: placeholderCount(key), plural: /\{\w+\|/.test(key), example: key });
  for (const [key, k] of S.head.desktop.keys) all.push({ platform: "desktop", text: key, count: placeholderCount(key), plural: k.plural, example: key });
  for (const [name, s] of S.head.android.strings) if (!s.fixed) all.push({ platform: "android", text: s.text, count: placeholderCount(s.text), plural: s.kind === "plurals", example: `${name}: ${s.text}` });
  for (const [, k] of S.head.ios.keys) all.push({ platform: "ios", text: iosOther(k.english), count: placeholderCount(k.key), plural: iosIsPlural(k.english), example: k.key });
  const clientLive = entries.filter((e) => live(e) && !SEARCH_ONLY.has(e.platform));
  const changed = new Set(clientLive.map((e) => stripped(textOf(e))));
  const changedShape = new Set(clientLive.map((e) => norm(skeleton(textOf(e))).toLowerCase().replace(/[.!?:…]+$/, "")));
  const group = (keyOf) => {
    const m = new Map();
    for (const x of all) {
      const k = keyOf(x);
      if (!k) continue;
      if (!m.has(k)) m.set(k, []);
      m.get(k).push(x);
    }
    return m;
  };
  const incomparable = (a, b) => [...a].some((x) => !b.has(x)) && [...b].some((x) => !a.has(x));
  const seen = new Set();
  // One shape (same words, same places for arguments): a count on one platform and not on another.
  for (const [shape, list] of group((x) => norm(skeleton(x.text)).toLowerCase().replace(/[.!?:…]+$/, ""))) {
    if (!changedShape.has(shape) || !shape.includes(PH)) continue;
    const by = new Map();
    for (const x of list) {
      if (!by.has(x.platform)) by.set(x.platform, new Set());
      by.get(x.platform).add(x.plural);
    }
    if (by.size < 2) continue;
    const plats = [...by];
    if (!plats.some(([, a]) => plats.some(([, b]) => incomparable(a, b)))) continue;
    seen.add(stripped(shape));
    bucketF.push({ phrase: shape, kind: `a count on ${plats.filter(([, v]) => v.has(true)).map(([p]) => p).join(", ")}, not on ${plats.filter(([, v]) => v.has(false) && !v.has(true)).map(([p]) => p).join(", ")}`, examples: list.map((x) => ({ platform: x.platform, placeholders: x.count, plural: x.plural, example: x.example })) });
  }
  // The same words with a different number of arguments, where neither platform has the other's form.
  for (const [phrase, list] of group((x) => stripped(x.text))) {
    if (!changed.has(phrase) || seen.has(phrase) || phrase.split(" ").length < 2) continue;
    const by = new Map();
    for (const x of list) {
      if (!by.has(x.platform)) by.set(x.platform, new Set());
      by.get(x.platform).add(x.count);
    }
    if (by.size < 2) continue;
    const plats = [...by];
    const pairs = [];
    for (let i = 0; i < plats.length; i++) for (let j = i + 1; j < plats.length; j++) if (incomparable(plats[i][1], plats[j][1])) pairs.push(`${plats[i][0]} ${[...plats[i][1]].join("/")} vs ${plats[j][0]} ${[...plats[j][1]].join("/")}`);
    if (!pairs.length) continue;
    bucketF.push({ phrase, kind: `arguments differ: ${pairs.join("; ")}`, examples: list.map((x) => ({ platform: x.platform, placeholders: x.count, plural: x.plural, example: x.example })) });
  }
}

// ---------------------------------------------------------------- the test suites' lists, replicated

const tests = {};
{
  const h = S.head.rust;
  const per = {};
  const union = new Set();
  for (const lang of LANGS) {
    const missing = h.occurrences.filter((o) => !h.catalogs[lang].MESSAGES.has(o.key) && !h.catalogs[lang].SERVER.has(o.key));
    const used = new Set(h.occurrences.map((o) => o.key));
    const unused = [...h.catalogs[lang].MESSAGES.keys()].filter((k) => !used.has(k));
    per[lang] = { missingLines: missing.length, missingKeys: new Set(missing.map((o) => o.key)).size, unused: unused.length, unusedKeys: unused };
    for (const o of missing) union.add(o.key);
  }
  const covered = new Set(entries.filter((e) => (e.platform === "rust" || e.platform === "help") && live(e)).map((e) => e.key));
  tests.rust = { name: "i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used", per, keys: [...union], notCovered: [...union].filter((k) => !covered.has(k)), unusedKeys: [...new Set(Object.values(per).flatMap((p) => p.unusedKeys))] };
}
{
  const h = S.head.desktop;
  const per = {};
  const union = new Set();
  for (const lang of LANGS) {
    const cat = h.catalogs[lang];
    const missing = h.uses.filter((u) => !cat.has(u.key));
    const used = new Set(h.uses.map((u) => u.key));
    const unused = [...cat.keys()].filter((k) => !used.has(k));
    const kind = h.uses.filter((u) => cat.has(u.key) && (typeof cat.get(u.key) === "object") !== u.plural);
    per[lang] = { missingLines: missing.length, missingKeys: new Set(missing.map((u) => u.key)).size, unused: unused.length, unusedKeys: unused, kindKeys: [...new Set(kind.map((u) => u.key))] };
    for (const u of missing) union.add(u.key);
  }
  const covered = new Set(entries.filter((e) => e.platform === "desktop" && live(e)).map((e) => e.key));
  tests.desktop = { name: "desktop src/i18n/catalog.test.ts", per, keys: [...union], notCovered: [...union].filter((k) => !covered.has(k)), unusedKeys: [...new Set(Object.values(per).flatMap((p) => p.unusedKeys))], kindKeys: [...new Set(Object.values(per).flatMap((p) => p.kindKeys))] };
}
{
  const h = S.head.android;
  const per = {};
  const union = new Set();
  for (const lang of LANGS) {
    const file = h.translations[lang];
    const missing = [...h.strings].filter(([n, s]) => (s.kind === "string" ? !s.fixed && !(file.get(n)?.kind === "string") : !(file.get(n)?.kind === "plurals"))).map(([n]) => n);
    const extra = [...file].filter(([n, s]) => {
      const en = h.strings.get(n);
      return !en || en.kind !== s.kind || en.fixed;
    }).map(([n]) => n);
    per[lang] = { missing: missing.length, extra: extra.length, extraNames: extra };
    for (const n of missing) union.add(n);
  }
  const covered = new Set(entries.filter((e) => e.platform === "android" && live(e)).map((e) => e.key));
  tests.android = { name: "Android StringResourcesTest.everyStringIsTranslated", per, keys: [...union], notCovered: [...union].filter((k) => !covered.has(k)), extraNames: [...new Set(Object.values(per).flatMap((p) => p.extraNames))] };
}
{
  const h = S.head.ios;
  let problems = 0;
  const keys = [];
  for (const [, k] of h.keys) {
    const p = iosProblems(k.table, k.key, k.entry);
    const n = Object.values(p).reduce((s, l) => s + l.length, 0);
    if (n) {
      problems += n;
      keys.push(`${k.table}\u0000${k.key}`);
    }
  }
  const covered = new Set(entries.filter((e) => e.platform === "ios" && live(e)).map((e) => `${e.table}\u0000${e.key}`));
  tests.ios = { name: "node ios/scripts/check-translations.mjs", problems, keys: keys.map((k) => k.replace("\u0000", ":")), notCovered: keys.filter((k) => !covered.has(k)).map((k) => k.replace("\u0000", ":")) };
}
{
  // search::intents::tests::every_locale_has_phrases_for_every_intent: every intent of en.json,
  // with patterns and both kinds of example, and periods and 12 months, in every language.
  const cats = S.head.phrases.cats;
  const intents = Object.keys(cats.en?.json?.intents ?? {});
  const keys = [];
  for (const lang of ["en", ...LANGS]) {
    const c = cats[lang]?.json;
    for (const name of intents) {
      const x = c?.intents?.[name];
      if (!x || !phraseList(x.patterns).length || !phraseList(x.examples?.positive).length || !phraseList(x.examples?.ambiguous).length) keys.push(`${lang}: ${name}`);
    }
    if (!c || !Object.keys(c.periods ?? {}).length || phraseList(c.months).length !== 12) keys.push(`${lang}: periods and months`);
  }
  const rows = entries.filter((e) => e.platform === "phrases" && live(e));
  const coveredBy = (k) => {
    const [lang, what] = k.split(": ");
    const units = what === "periods and months" ? rows.filter((e) => e.key.startsWith("periods.") || e.key === "months") : rows.filter((e) => e.key.startsWith(`intents.${what}.`));
    return units.some((e) => e.missing?.includes(lang));
  };
  tests.phrases = { name: "search::intents::tests::every_locale_has_phrases_for_every_intent", keys, notCovered: keys.filter((k) => !coveredBy(k)) };
}
// December's inventory: what the suites report that Search didn't add is December's, still waiting
// for its own pass. Its committed consolidated.json lists those keys (as rows, or as missing before
// its range); a key in neither inventory is a gap.
const DECEMBER = (() => {
  const revs = OPTS.december ?? [...new Set([OPTS.base, BASE, "lead/merge"])];
  const out = { revs: [], keys: { rust: new Set(), desktop: new Set(), android: new Set(), ios: new Set() } };
  for (const rev of revs) {
    const sha = spawnSync("git", ["rev-parse", "--verify", `${rev}^{commit}`], { cwd: REPO, encoding: "utf8" }).stdout.trim();
    const text = sha ? readBlobs(sha, [DECEMBER_INVENTORY]).get(DECEMBER_INVENTORY) : null;
    if (!text) {
      console.error(`consolidate: warning: no December inventory at ${rev}`);
      continue;
    }
    const j = JSON.parse(text);
    out.revs.push({ rev, sha, base: j.base?.sha ?? null, head: j.head?.sha ?? null });
    for (const e of j.entries ?? []) {
      if (e.action !== "add" && e.action !== "change") continue;
      const p = e.platform === "help" ? "rust" : e.platform;
      if (out.keys[p]) out.keys[p].add(p === "ios" ? `${e.table}:${e.key}` : e.key);
    }
    for (const p of Object.keys(out.keys)) for (const k of j.tests?.[p]?.notCovered ?? []) out.keys[p].add(k);
  }
  return out;
})();
for (const p of ["rust", "desktop", "android", "ios"]) {
  tests[p].byDecember = tests[p].notCovered.filter((k) => DECEMBER.keys[p].has(k));
  tests[p].uncovered = tests[p].notCovered.filter((k) => !DECEMBER.keys[p].has(k));
}
tests.phrases.byDecember = [];
tests.phrases.uncovered = tests.phrases.notCovered;

// ---------------------------------------------------------------- English decisions

const decisions = [];
for (const n of INV.notes) decisions.push({ source: `${n.file}:${n.line}`, text: n.text, site: null });
for (const row of INV.rows) {
  const text = `${row.meaning} ${row.subs} ${row.constraints}`;
  const m = /([^.;]*\b(?:Gemini may|may unify|the final English pass|English pass decides|to be decided)\b[^.;]*[.;]?)/i.exec(text);
  if (m) decisions.push({ source: `${row.file}:${row.line}`, text: `${norm(row.source)}: ${m[1].trim()}`, site: null });
}
for (const d of NOTES.decisions) decisions.push({ source: d.source ?? "lead", text: d.text, site: d.site ?? null });

// ---------------------------------------------------------------- output

function cell(s) {
  return String(s ?? "")
    .replace(/\r?\n/g, "<br>")
    .replace(/\|/g, "\\|")
    .trim();
}
function q(s) {
  return `“${s}”`;
}
function code(s) {
  const t = String(s);
  if (!t.includes("`")) return `\`${t}\``;
  return `\`\` ${t} \`\``;
}
function sitesText(list, max = 3) {
  const u = uniqBy(list, site);
  const shown = u.slice(0, max).map((s) => code(site(s)));
  return shown.join(", ") + (u.length > max ? ` (+${u.length - max})` : "");
}
function placeholdersOf(e) {
  const text = e.platform === "android" || SEARCH_ONLY.has(e.platform) ? e.english : e.key;
  const set = new Set();
  for (const m of text.matchAll(/\{(\w+)(?:\|[^{}]*)?\}|%(?:\d+\$)?(?:#@\w+@|ll[du]|l[du]|[@dsf])/g)) set.add(m[0].startsWith("{") ? `{${m[1]}}` : m[0]);
  return [...set];
}
function translationNote(e) {
  if (e.page) return "English only: the apps' guide page has no translations";
  if (e.platform === "registry") return e.action === "remove" ? "" : "not translated: a fallback title; every client sends its own";
  if (e.platform === "phrases" && e.action === "add") {
    if (!e.missing?.length) return "filled in all 13 catalogs";
    if (e.missing.length === 13) return "pending in all 13 catalogs (English phrases used until filled)";
    return `pending in ${e.missing.length}: ${e.missing.join(", ")}`;
  }
  if (e.fixed) return 'translatable="false"';
  if (e.action === "add") {
    if (!e.missing?.length) return "translated in all 13 in this range";
    if (e.missing.length === 13) return "missing in all 13";
    return `missing in ${e.missing.length}: ${e.missing.join(", ")}`;
  }
  if (e.action === "change") {
    if (e.platform === "desktop") return e.kindWrong?.length ? `${e.kindWrong.length} catalogs hold the wrong kind (string vs plural forms)` : e.missing?.length ? `missing in ${e.missing.length}` : "catalogs fit";
    const upd = e.updated ?? [];
    if (upd.length === 13) return "all 13 translations updated in this range";
    if (!upd.length) return "STALE: none of the 13 translations changed with the English";
    return `STALE in ${13 - upd.length}: only ${upd.join(", ")} updated`;
  }
  return "";
}
function actionText(e) {
  const note = translationNote(e);
  const tail = note ? ` · ${note}` : "";
  const eng = e.platform === "android" || e.platform === "ios" || SEARCH_ONLY.has(e.platform) ? e.english : e.key;
  if (e.platform === "registry" && e.action === "add") return `No translation: ${q(eng)}${tail}`;
  if (e.platform === "phrases" && e.action === "add") return `Add ${e.list.length} ${e.list.length === 1 ? "phrase" : "phrases"}: ${e.list.map(q).join(", ")}${tail}`;
  if (e.action === "add" && e.reword) {
    const from = e.reword.fromEnglish ?? e.reword.from;
    return `Change (${e.reword.how} at the same call site): ${q(from)} → ${q(eng)}${e.platform === "android" ? ` (was ${code(e.reword.from)})` : ""}${tail}`;
  }
  if (e.action === "add") return `Add ${q(eng)}${e.plural && e.platform === "desktop" ? ` (one: ${e.ones.map(q).join(" / ") || "—"})` : ""}${tail}`;
  if (e.action === "change") {
    if (e.platform === "desktop") return `Change: ${e.change}; one form ${e.oldOnes?.map(q).join(" / ") || "none"} → ${e.ones.map(q).join(" / ") || "none"}${tail}`;
    return `Change ${q(e.oldEnglish)} → ${q(e.english)}${tail}`;
  }
  if (e.action === "remove") return `Remove ${q(eng)}${e.rewordedTo ? ` (reworded to ${q(e.rewordedTo)})` : ""}`;
  if (e.action === "unused") return `No longer used: ${q(eng)}${e.rewordedTo ? ` (reworded to ${q(e.rewordedTo)})` : ""}`;
  return e.action;
}
function sourceText(e) {
  const sites = e.action === "remove" || e.action === "unused" ? e.oldSites : e.sites;
  if (e.platform === "phrases") return `${sitesText(sites, 1)} → ${code(e.key)} (${e.list.length} in English)`;
  if (e.platform === "registry") return `${sitesText(sites, 1)} ${code(`spec("${e.key}", …)`)}, its title`;
  if (e.platform === "android") {
    const def = sites[0];
    const refs = sites.slice(1);
    return `${code(e.key)}${e.plural ? " (plurals)" : ""} in ${code(def ? site(def) : "strings.xml")}${e.block ? ` · block ${q(e.block)}` : ""}${refs.length ? ` · used in ${sitesText(refs, 2)}` : e.action === "add" ? " · not referenced in code" : ""}`;
  }
  if (e.platform === "ios") return `${e.table} ${code(e.key)}${sites.length ? ` · ${sitesText(sites, 2)}` : e.table === "Localizable" && e.action === "add" ? " · Swift literal not found by the scan" : ""}${e.comment ? ` · comment ${q(e.comment)}` : ""}`;
  if (e.page) return `${code(HELP_SOURCE)} ${sites.length ? code(site(sites[0])) : ""}`;
  const fn = e.platform === "desktop" ? (e.plural ? "tn" : "t") : "t!";
  return `${sitesText(sites, 3)} ${fn}(${q(e.key)})`;
}
function rowRef(r) {
  return `${basename(r.file)}:${r.line}`;
}
// The lead's note for an entry: by its id, or "*:" and its English for the same text on every platform.
function noteFor(e) {
  return NOTES.meanings[e.id] ?? NOTES.meanings[`*:${typeof e.english === "string" ? e.english : e.key}`] ?? NOTES.meanings[`*:${e.key}`];
}
/** What one part of the phrase catalog, or one registry title, is for: from the registry's own spec. */
function searchMeaning(e) {
  const specs = S.head.registry.specs;
  const where = (spec) => `${spec.group === "GoTo" ? "Go to" : spec.group} · ${spec.area} · ${spec.kind}${spec.platforms.length < 3 ? `; ${spec.platforms.join(" and ")} only` : ""}${spec.capabilities.length ? `; needs ${spec.capabilities.join(", ")}` : ""}`;
  if (e.platform === "registry") {
    const spec = e.spec;
    const gap = androidEnglish(spec) ? " Android sends no title for it today, so Android shows this English in every language: a gap in the Android client (reports/android.md), not a string to translate here." : "";
    return { text: `The English name of the destination ${code(e.key)} (${where(spec)}), used where a client sends no title of its own for it; desktop and iPhone send their own.${gap}`, missing: false };
  }
  const k = e.key;
  let m;
  if ((m = /^destinations\.(.+)$/.exec(k))) {
    const spec = specs.get(m[1]);
    const lead = NOTES.lists[k];
    if (!spec) return { text: lead ?? `Words that find ${code(m[1])}, which the registry doesn't list.`, missing: !lead };
    return { text: `Words that find ${q(spec.title)} (${code(m[1])}: ${where(spec)}).${lead ? ` ${lead}` : ""}`, missing: false };
  }
  if ((m = /^intents\.([^.]+)\.(patterns|examples)$/.exec(k))) {
    const about = NOTES.intents[m[1]];
    if (!about) return { text: null, missing: true };
    return { text: m[2] === "patterns" ? `The question ${code(m[1])}: ${about}` : `Test sentences for ${code(m[1])} (${about.replace(/\.$/, "")}): each positive one must give that answer on the test fixture; each ambiguous one must not give one confident answer.`, missing: false };
  }
  if ((m = /^periods\.(.+)$/.exec(k))) {
    const about = NOTES.periods[m[1]];
    return about ? { text: `The period ${code(m[1])}: ${about}`, missing: false } : { text: null, missing: true };
  }
  const about = NOTES.lists[k];
  return about ? { text: about, missing: false } : { text: null, missing: true };
}
function meaningSource(e) {
  const note = noteFor(e);
  const r = e.best;
  if (SEARCH_ONLY.has(e.platform)) {
    const own = searchMeaning(e);
    if (own.missing && !meaningful(r)) return null;
    if (own.missing) return { text: r.meaning, from: rowRef(r) };
    return { text: `${own.text}${meaningful(r) ? ` ${r.meaning}` : ""}`, from: `${e.platform === "registry" ? "registry.rs" : e.key.startsWith("destinations.") ? "registry.rs" : "lead"}${r ? `, ${rowRef(r)}` : ""}` };
  }
  if (meaningful(r)) {
    if (DEFERS.test(r.meaning.trim()) && e.borrowed) return { text: `${r.meaning} (${[...e.borrowed.platforms].filter((p) => p !== "help").join("/")}: ${e.borrowed.meaning} [${rowRef(e.borrowed)}])`, from: rowRef(r) };
    return { text: r.meaning, from: rowRef(r) };
  }
  if (note?.meaning) return { text: note.meaning, from: "lead" };
  if (e.borrowed) return { text: e.borrowed.meaning, from: `${rowRef(e.borrowed)}, same phrase on ${[...e.borrowed.platforms].filter((p) => p !== "help").join("/")}` };
  if (e.note) return { text: e.note, from: e.platform === "android" ? "strings.xml comment" : "catalog comment" };
  if (e.borrowedNote) return { text: e.borrowedNote.text, from: `${e.borrowedNote.from.platform === "android" ? "strings.xml" : "catalog"} comment on ${e.borrowedNote.from.platform === "android" ? e.borrowedNote.from.key : "the same phrase"}` };
  if (r && r.type === "keys" && r.comment) return { text: r.comment, from: rowRef(r) };
  return null;
}
function meaningText(e) {
  const m = meaningSource(e);
  if (!m && (e.action === "remove" || e.action === "unused")) return e.action === "remove" ? "Removed from the code and its catalogs; nothing to translate." : "No longer used by the code; nothing new to translate.";
  if (!m) return `**TODO-meaning**${e.best ? ` (listed in ${rowRef(e.best)} without a meaning)` : ""}`;
  if (m.from === "lead") return `${e.rows.length ? "**lead:**" : "**lead-added:**"} ${m.text}`;
  return `${m.text} [${m.from}]`;
}
function surfaceText(e) {
  const r = e.best && e.best.type === "inventory" ? e.best : noteFor(e) ? null : e.borrowed;
  const tag = !e.rows.length && live(e) ? "**lead-added** · " : "";
  if (r && r.surface) return `${tag}${r.surface}`;
  if (e.rows.length) return `${tag}${(e.best?.brief && BRIEFS[e.best.brief]) || ""} (${rowRef(e.rows[0])})`;
  return `${tag}${featureOf(e).label}`;
}
function subsText(e) {
  const parts = [];
  const ph = placeholdersOf(e);
  if (ph.length) parts.push(ph.map(code).join(", "));
  if (e.plural) parts.push(e.platform === "desktop" ? "plural (tn)" : e.platform === "android" ? "plural (<plurals>)" : e.platform === "ios" ? "plural (catalog variations)" : "plural ({count|…})");
  if (e.platform === "android" && e.plural && e.english.includes(";")) parts.push(e.english);
  const r = e.best && e.best.type === "inventory" ? e.best : null;
  const foreign = (t) => !ph.length && /%@|%\d\$|%lld|\{\w+\}/.test(t);
  if (r && r.subs && !/^none\.?$/i.test(r.subs) && !foreign(r.subs)) parts.push(r.subs);
  else if (!r && !noteFor(e) && e.borrowed?.subs && !/^none\.?$/i.test(e.borrowed.subs)) parts.push(`${e.borrowed.subs} [${rowRef(e.borrowed)}]`);
  if (e.platform === "ios" && e.plural) parts.push(e.english);
  return parts.join(" · ") || "None";
}
function constraintsText(e) {
  const note = noteFor(e);
  const r = e.best && e.best.type === "inventory" ? e.best : null;
  const out = [];
  if (r?.constraints && !/^none\.?$|^—$/i.test(r.constraints)) out.push(r.constraints);
  else if (note?.constraints) out.push(note.constraints);
  else if (!r && e.borrowed?.constraints && !/^none\.?$|^—$/i.test(e.borrowed.constraints)) out.push(`${e.borrowed.constraints} [${rowRef(e.borrowed)}]`);
  if (e.rows.length > 1) out.push(`Also listed: ${uniqBy(e.rows.filter((x) => x !== e.best), rowRef).slice(0, 4).map(rowRef).join(", ")}${e.rows.length > 5 ? "…" : ""}`);
  return out.join(" · ");
}
const PHRASE_PARTS = [
  [/^destinations\./, "1", "Go to: destination aliases"],
  [/^intents\.[^.]+\.patterns$/, "2", "Questions: patterns"],
  [/^intents\.[^.]+\.examples$/, "3", "Questions: test sentences"],
  [/^periods\.|^periodPrefixes$|^months|^monthTemplates$/, "4", "Dates in questions"],
  [/./, "5", "Words to ignore, slots and cues"],
];
function featureOf(e) {
  if (e.platform === "phrases") {
    const [, sort, label] = PHRASE_PARTS.find(([re]) => re.test(e.key));
    return { sort: `0 ${sort}`, label };
  }
  if (e.platform === "registry") {
    const g = e.spec?.group ?? "";
    return { sort: `0 ${g}`, label: `Registry · ${g === "GoTo" ? "Go to" : g}` };
  }
  const note = noteFor(e);
  if (note?.brief && BRIEFS[note.brief]) return { sort: `0 ${note.brief}`, label: `${note.brief} · ${BRIEFS[note.brief]}` };
  // A phrase borrowed from another platform names that row's feature, which may not be this one's.
  const r = e.best && e.best.type === "inventory" ? e.best : note ? e.best : e.borrowed ?? e.best;
  if (r?.brief && BRIEFS[r.brief]) return { sort: `0 ${r.brief}`, label: `${r.brief === "help" || r.brief === "lead" || r.brief === "visual" || r.brief === "review" || r.brief === "l10n" ? "" : r.brief + " · "}${BRIEFS[r.brief]}` };
  const sites = e.action === "remove" || e.action === "unused" ? e.oldSites : e.sites;
  const s = e.platform === "android" ? sites.find((x) => !x.file.includes("/res/")) ?? sites[0] : sites[0];
  const brief = e.platform === "android" && /^Brief (\d{2}[ab]?)/.exec(e.block ?? "")?.[1];
  if (brief && BRIEFS[brief]) return { sort: `0 ${brief}`, label: `${brief} · ${BRIEFS[brief]}` };
  if (s) {
    const parts = s.file.split("/");
    const area = parts.slice(-2, -1)[0];
    return { sort: `1 ${area}/${parts.at(-1)}`, label: `Not in an inventory · ${area}/${parts.at(-1)}` };
  }
  return { sort: "2", label: "Not in an inventory" };
}

const ORDER = { add: 0, change: 1, unused: 2, remove: 3 };
const visible = entries.filter((e) => !(e.action === "remove" && e.rewordedTo) && !(e.action === "unused" && e.rewordedTo));
const counts = {};
for (const p of PLATFORMS) {
  const list = entries.filter((e) => e.platform === p);
  counts[p] = { rows: visible.filter((e) => e.platform === p).length, add: list.filter((e) => e.action === "add" && !e.reword).length, reworded: list.filter((e) => e.action === "add" && e.reword).length, change: list.filter((e) => e.action === "change").length, remove: list.filter((e) => e.action === "remove").length, unused: list.filter((e) => e.action === "unused").length };
}

const md = [];
const push = (...l) => md.push(...l);
const range = `${short(BASE)}..${short(HEAD)}`;
push(`# Consolidated English inventory · ${range}`, "");
push(`Search UrBudget (Request 57) · [Format](../../2026-12-17-implementation/gemini-localization.md#inventory) · [Handoff](../gemini-handoff.md) · generated by [consolidate.mjs](consolidate.mjs) (December's script with Search's phrase catalog and registry added) from \`git\` at base \`${short(BASE)}\` (${OPTS.mergeBase ? `where ${OPTS.head} left ${OPTS.base}` : OPTS.base}) and head \`${short(HEAD)}\` (${OPTS.head}), so it lists only what Search adds, with the Search agents' inventories in ${INV_SOURCES.map((x) => code(x.label)).join(", ")}${NOTES_SOURCE ? ` and the lead's notes ${code(basename(NOTES_SOURCE.path))}` : ""}. Do not edit by hand: change the notes or the inventories and run it again:`, "");
{
  const defaultInventories = INV_SOURCES.length === 1 && INV_SOURCES[0].dir === HERE;
  const args = [`--base ${OPTS.base}`, `--head ${OPTS.head}`, OPTS.mergeBase ? "" : "--no-merge-base", defaultInventories ? "" : `--inventories ${INV_SOURCES.map((x) => x.label).join(",")}`].filter(Boolean);
  push("```sh", `node ${relToRepo(HERE)}/consolidate.mjs ${args.join(" ")}`, "```", "");
}
push("English only. Every example is synthetic. **lead-added** marks a string no agent inventory lists for its platform; **TODO-meaning** marks one whose meaning nobody has written yet. A meaning in [brackets] names the inventory row it came from.", "");
push("## Reconciliation", "");
const aUntranslated = bucketA.filter((e) => !isTranslated(e));
push("| Bucket | Count | What it holds |", "| --- | --- | --- |");
push(`| (a) In the diff, in no agent inventory | ${bucketA.length} | ${aUntranslated.length} still need translation; ${bucketA.length - aUntranslated.length} came with all 13 translations in this range. By platform: ${PLATFORMS.map((p) => `${p} ${bucketA.filter((e) => e.platform === p).length}`).join(", ")}. Marked **lead-added** in the tables. |`);
const bStale = bucketB.filter((b) => /stale/.test(b.kind));
push(`| (b) Inventory rows with no diff entry | ${bucketB.length} | ${bStale.length} name no string found at head (stale or misspelled); ${bucketB.filter((b) => /listed as new/.test(b.kind)).length} call a string new or changed that this range left unchanged; ${bucketB.filter((b) => /listed key unchanged/.test(b.kind)).length} are key-list rows for keys this range left unchanged; ${bucketB.filter((b) => /plural forms/.test(b.kind)).length} are integer formats checked for plural forms and left as they were; ${bucketB.filter((b) => /reused/.test(b.kind)).length} reuse an unchanged key, as they say; ${bucketB.filter((b) => b.kind === "no key").length} have no key (no text, or not a catalog). Plus ${misspelledNames.filter((m) => !m.inCode).length} Android-looking names in rows that exist nowhere. |`);
push(`| (c) English changed under an unchanged key, or reworded at its call site | ${bucketC.length} | ${PLATFORMS.map((p) => `${p} ${bucketC.filter((e) => e.platform === p).length}`).join(", ")}. ${bucketC.filter((e) => /STALE/.test(translationNote(e))).length} leave existing translations stale. |`);
push(`| (d) Removed, or no longer used | ${bucketD.length} | ${bucketD.filter((e) => e.action === "remove").length} removed, ${bucketD.filter((e) => e.action === "unused").length} kept but no longer used, ${bucketD.filter((e) => e.addedUnused).length} added in this range but used by nothing. By platform: ${PLATFORMS.map((p) => `${p} ${bucketD.filter((e) => e.platform === p).length}`).join(", ")}. ${bucketD.filter((e) => e.consumers?.length).length} have a possible consumer in the code (see the list). |`);
push(`| (e) Same English, different meanings | ${bucketE.length} | ${bucketE.filter((x) => x.entry).length} where inventories describe one key two ways; ${bucketE.filter((x) => !x.entry && !x.lead).length} Android English shared by several names; ${bucketE.filter((x) => x.lead).length} found by the lead. Verdicts below. Also ${bucketReuse.length} keys translated before this range and now called from a new file (reuse check), ${bucketReuse.filter((x) => /^(doesn't fit|wrong|needs)/i.test(NOTES.verdicts["r:" + x.platform + ":" + x.key] ?? "")).length} of them marked as not fitting. |`);
push(`| (f) Placeholder or plural mismatches between platforms | ${bucketF.length} | One phrase with a different number of arguments, or a count on one platform and not another. |`);
push("");

// Per-platform totals.
push("### Rows per platform", "", "| Platform | Rows | Added | Reworded | Changed | No longer used | Removed |", "| --- | --- | --- | --- | --- | --- | --- |");
for (const p of PLATFORMS) push(`| ${PLATFORM_NAMES[p]} | ${counts[p].rows} | ${counts[p].add} | ${counts[p].reworded} | ${counts[p].change} | ${counts[p].unused} | ${counts[p].remove} |`);
push(`| **All** | ${visible.length} | ${PLATFORMS.reduce((s, p) => s + counts[p].add, 0)} | ${PLATFORMS.reduce((s, p) => s + counts[p].reworded, 0)} | ${PLATFORMS.reduce((s, p) => s + counts[p].change, 0)} | ${PLATFORMS.reduce((s, p) => s + counts[p].unused, 0)} | ${PLATFORMS.reduce((s, p) => s + counts[p].remove, 0)} |`, "");
push("A reworded key shows once, as a Change row; its old key is listed under (d).", "");
// Each inventory's rows: how many met a string here, and how many are in (b).
push("### Inventory files", "", "A row counts once, however many strings it names. Several rows can name one string (a key the inventories list twice), so rows matched can exceed the strings they cover.", "");
push("| Inventory | Rows | Matched a string here | In (b) |", "| --- | --- | --- | --- |");
for (const file of [...new Set(INV.rows.map((r) => r.file))]) {
  const rows = INV.rows.filter((r) => r.file === file);
  push(`| ${code(basename(file))} | ${rows.length} | ${rows.filter((r) => r.entries.length).length} | ${bucketB.filter((b) => b.row.file === file).length} |`);
}
push("");

// The suites.
push("### Against the test suites' missing-translation lists", "");
push("Each suite's rule, run on the head revision by this script (the same extraction, the same catalogs).", "");
push(`A key Search didn't add is December's, still waiting for December's own pass. It counts as covered when December's committed inventory (${code(DECEMBER_INVENTORY)}) lists it, as a row or as missing before its range, at ${DECEMBER.revs.map((x) => `${code(/^[0-9a-f]{40}$/.test(x.rev) ? short(x.rev) : x.rev)} (its head ${code(short(x.head ?? ""))})`).join(" or ") || "no revision found"}.`, "");
push("| Suite | What it reports at head | Covered by Search's rows here | Covered by December's inventory | Not covered by either |", "| --- | --- | --- | --- | --- |");
const rp = tests.rust.per;
const tail = (t, show) => `${t.keys.length - t.notCovered.length} | ${t.byDecember.length} | ${t.uncovered.length ? t.uncovered.map(show).join(", ") : "none"}`;
push(`| Rust ${code(tests.rust.name)} | ${tests.rust.keys.length} distinct keys missing (${LANGS.map((l) => `${l} ${rp[l].missingKeys}`).join(", ")}; ${rp.ar.missingLines} lines in Arabic, a key per call site); unused entries: ${tests.rust.unusedKeys.length} | ${tail(tests.rust, q)} |`);
const dp = tests.desktop.per;
push(`| Desktop ${code(tests.desktop.name)} | ${tests.desktop.keys.length} distinct keys missing (${LANGS.map((l) => `${l} ${dp[l].missingKeys}`).join(", ")}); unused entries: ${tests.desktop.unusedKeys.length}; wrong kind (plural vs string): ${tests.desktop.kindKeys.length} | ${tail(tests.desktop, q)} |`);
const ap = tests.android.per;
push(`| Android ${code(tests.android.name)} | ${tests.android.keys.length} names missing (${LANGS.map((l) => `${l} ${ap[l].missing}`).join(", ")}); extra (removed English still translated): ${tests.android.extraNames.length} | ${tail(tests.android, code)} |`);
push(`| iOS ${code(tests.ios.name)} | ${tests.ios.keys.length} keys with problems, ${tests.ios.problems} problems | ${tail(tests.ios, code)} |`);
push(`| Phrases ${code(tests.phrases.name)} | ${tests.phrases.keys.length} gaps (${["en", ...LANGS].map((l) => `${l} ${tests.phrases.keys.filter((k) => k.startsWith(l + ": ")).length}`).join(", ")}) | ${tail(tests.phrases, q)} |`, "");
{
  // How each suite's count relates to the rows: rows still missing translations are what it reports.
  const liveOf = (p) => entries.filter((e) => e.platform === p && live(e) && !e.fixed);
  const parts = (p) => {
    const all = liveOf(p);
    const missing = all.filter((e) => e.missing?.length).length;
    const complete = all.filter((e) => !e.missing?.length);
    const staleRows = complete.filter((e) => e.platform === "ios" && e.action === "change" && !e.updated?.length);
    return { all: all.length, missing, translated: complete.length - staleRows.length, stale: staleRows.length, staleRows };
  };
  const r = parts("rust"), h = parts("help"), d = parts("desktop"), a = parts("android"), i = parts("ios");
  const before = (t) => (t.notCovered.length ? ` + ${t.notCovered.length} from before Search's range (December's, not rows here)` : "");
  push(`How the counts meet the rows: Rust ${tests.rust.keys.length} = ${r.missing} engine rows + ${h.missing} Help rows${before(tests.rust)}. Desktop ${tests.desktop.keys.length} = ${d.all} added or reworded rows − ${d.translated} that came with all 13 translations${before(tests.desktop)}. Android ${tests.android.keys.length} = ${a.all} added or changed rows − ${a.translated} that came with their translations${before(tests.android)}. iOS ${tests.ios.keys.length} keys = ${i.all} added, reworded or changed rows − ${i.translated} that came with translations − ${i.stale} whose English changed while the translations didn't, and which the check passes${before(tests.ios)}.${i.stale ? ` \`check-translations.mjs\` reports a translation that lacks plural forms the English has gained, so the ${i.stale} it passes (bucket (c): ${i.staleRows.map((e) => q(e.key)).join(", ")}) already have their forms; confirm their words by hand.` : ""}`, "");
}
if (tests.rust.unusedKeys.length || tests.desktop.unusedKeys.length || tests.android.extraNames.length) push(`Unused or extra catalog entries the suites also report: Rust ${tests.rust.unusedKeys.map(q).join(", ") || "none"}; desktop ${tests.desktop.unusedKeys.map(q).join(", ") || "none"}; Android ${tests.android.extraNames.map(code).join(", ") || "none"}.`, "");
if (tests.desktop.kindKeys.length) push(`Desktop keys whose catalogs hold the wrong kind (the code now counts, or no longer does): ${tests.desktop.kindKeys.map(q).join(", ")}.`, "");

// (a)
push("### (a) In the diff, in no agent inventory", "");
push(`${bucketA.length} strings. Each is a row in the tables below marked **lead-added**. Its meaning is the lead's (${bucketA.filter((e) => meaningSource(e)?.from === "lead").length}), the same phrase's row on another platform (${bucketA.filter((e) => /same phrase/.test(meaningSource(e)?.from ?? "")).length}), or the source's own translator comment (${bucketA.filter((e) => /comment/.test(meaningSource(e)?.from ?? "")).length})${bucketA.filter((e) => !meaningSource(e)).length ? `; ${bucketA.filter((e) => !meaningSource(e)).length} are still **TODO-meaning**` : ""}.`, "");
{
  const by = new Map();
  for (const e of bucketA) {
    const k = `${e.platform} · ${featureOf(e).label.replace(/^Not in an inventory · /, "")}`;
    by.set(k, (by.get(k) ?? 0) + 1);
  }
  push("| Platform and where | Count |", "| --- | --- |");
  for (const [k, n] of [...by].sort()) push(`| ${cell(k)} | ${n} |`);
  push("");
}
// (b)
push("### (b) Inventory rows with no diff entry", "");
const bOrder = ["no key found at head (stale or misspelled)", "listed as new or changed, but unchanged in this range", "listed key unchanged in this range", "checked for plural forms and left unchanged (expected)", "unchanged key, reused (expected)", "no key"];
for (const kind of bOrder) {
  const list = bucketB.filter((b) => b.kind === kind);
  if (!list.length) continue;
  push(`**${kind[0].toUpperCase() + kind.slice(1)}** (${list.length})`, "");
  for (const b of list) {
    const verdict = NOTES.verdicts[`b:${rowRef(b.row)}`];
    push(`- ${rowRef(b.row)}: ${cell(norm(b.row.source).slice(0, 160))}${b.row.type === "inventory" ? ` · ${cell(norm(b.row.action).slice(0, 100))}` : ""}${b.present ? ` (found unchanged: ${b.present.platform} ${q(b.present.key.slice(0, 80))})` : ""}${verdict ? ` · **Lead:** ${verdict}` : ""}`);
  }
  push("");
}
const realMisspelled = misspelledNames.filter((m) => !m.inCode);
if (realMisspelled.length) {
  push(`**Android-looking names in inventory rows that exist in no strings.xml or code** (${realMisspelled.length})`, "");
  for (const m of realMisspelled) push(`- ${rowRef(m.row)}: ${code(m.name)}${NOTES.verdicts[`name:${m.name}`] ? ` · **Lead:** ${NOTES.verdicts[`name:${m.name}`]}` : ""}`);
  push("");
}
// (c)
push("### (c) English changed under an unchanged key, or reworded at its call site", "");
push("| Platform | Key | Before → after | Translations |", "| --- | --- | --- | --- |");
for (const e of bucketC) {
  const before = e.reword ? e.reword.fromEnglish ?? e.reword.from : e.oldEnglish ?? (e.platform === "desktop" ? `${e.oldPlural ? "tn" : "t"}, one ${e.oldOnes?.join(" / ") || "—"}` : "");
  const after = e.platform === "desktop" && !e.reword ? `${e.plural ? "tn" : "t"}, one ${e.ones?.join(" / ") || "—"}` : e.english;
  push(`| ${e.platform} | ${cell(e.platform === "android" ? code(e.key) : q(e.key))}${e.reword ? ` (${e.reword.how}${e.platform === "android" ? ` from ${code(e.reword.from)}` : ""})` : ""} | ${cell(q(before))} → ${cell(q(after))} | ${cell(translationNote(e) || (e.reword ? `new key: ${e.missing?.length ?? 0} missing` : ""))} |`);
}
push("");
// (d)
push("### (d) Removed, or no longer used", "");
push("Consumer check: the head revision's own code for that platform, tests left out, searched for the resource name (Android: R.string, R.plurals, @string, or the name in quotes) or the whole English literal (desktop in its own code and the engine's, iOS in its Swift; an engine message in every client too, since clients can compare engine text). The snippet shows what the hit is. Catalog entries left behind are what the suites report as unused or extra.", "");
push("| Platform | Key | What happened | Consumers at head | Translations left |", "| --- | --- | --- | --- | --- |");
for (const e of bucketD) {
  const what = e.addedUnused ? "added in this range, but nothing uses it" : e.action === "remove" ? (e.rewordedTo ? `removed; reworded to ${q(e.rewordedTo)}` : "removed") : e.rewordedTo ? `no longer used; reworded to ${q(e.rewordedTo)}` : "no longer used by the code";
  const cons = e.consumers?.length ? uniqBy(e.consumers, site).slice(0, 3).map((c) => `**${code(site(c))}**${c.text ? ` ${code(c.text.slice(0, 90))}` : ""}`).join("<br>") : "none";
  const left = e.addedUnused ? translationNote(e) : e.platform === "ios" ? (e.action === "remove" ? "removed from the catalog" : "entry kept in the catalog (Xcode marks it stale)") : e.page ? "—" : e.catalogsStill?.length ? `${e.catalogsStill.length} of 13` : "0";
  const verdict = NOTES.verdicts[`d:${e.id}`];
  push(`| ${e.platform} | ${cell(e.platform === "android" ? code(e.key) : q(e.key.slice(0, 140)))} | ${what}${verdict ? ` · **Lead:** ${cell(verdict)}` : ""} | ${cons} | ${left} |`);
}
push("");
// (e)
push("### (e) The same English with different meanings", "");
for (const x of bucketE) {
  if (x.lead) {
    push(`- ${x.lead.platform} ${q(x.lead.key)} (**lead-found**): ${x.lead.sites.map((y) => code(y)).join(", ")} · **Lead:** ${x.lead.text}`);
  } else if (x.entry) {
    const verdict = NOTES.verdicts[`e:${x.entry.id}`];
    push(`- ${x.entry.platform} ${q(x.entry.key)}: ${x.rows.map((r) => `${rowRef(r)} ${q(norm(r.meaning).slice(0, 120))}`).join("; ")}${verdict ? ` · **Lead:** ${verdict}` : " · **Lead verdict needed**"}`);
  } else {
    const verdict = NOTES.verdicts[`e:android:${x.english}`];
    push(`- Android ${q(x.english)}: ${x.names.map(code).join(", ")}${x.shared ? " (desktop or iOS has one key for it)" : ""}${verdict ? ` · **Lead:** ${verdict}` : " · **Lead verdict needed**"}`);
  }
}
push("");
push("#### Keys translated before this range, now also called from a new file", "");
push(`${bucketReuse.length} keys. Their existing translations now also show in the new place: fine when it means the same thing, wrong when not (a verb where a noun is wanted, a different subject's gender, a duration where a time of day was meant). A key is listed when a line added in this range calls it from a file that didn't call it before; Android names count the same way. Lead verdicts mark the ones that don't fit.`, "");
push("| Platform | Key | Called before from | New call sites | Lead |", "| --- | --- | --- | --- | --- |");
for (const x of [...bucketReuse].sort((a, b) => a.platform.localeCompare(b.platform) || a.key.localeCompare(b.key))) {
  const verdict = NOTES.verdicts[`r:${x.platform}:${x.key}`];
  push(`| ${x.platform} | ${x.platform === "android" ? `${code(x.key)} ${q(x.english)}` : q(x.key)} | ${x.before.slice(0, 3).map((f) => code(basename(f))).join(", ")}${x.before.length > 3 ? ` +${x.before.length - 3}` : ""} | ${sitesText(x.sites, 3)} | ${verdict ? `**${verdict}**` : ""} |`);
}
push("");
// (f)
push("### (f) Placeholder or plural mismatches between platforms", "");
push("Phrases with a string in this diff, compared across every platform's head strings: the same shape counted on one platform and not another, or the same words (two or more) where two platforms have different argument counts and neither has the other's form.", "");
for (const f of bucketF) {
  const verdict = NOTES.verdicts[`f:${f.phrase}`];
  push(`- ${q(f.phrase)} (${f.kind}): ${uniqBy(f.examples, (x) => x.platform + x.example).map((x) => `${x.platform} ${q(x.example.slice(0, 90))}${x.plural ? " (plural)" : ""}`).join("; ")}${verdict ? ` · **Lead:** ${verdict}` : " · **Lead verdict needed**"}`);
}
push("");

// Tables.
push("## Inventory", "");
push("Grouped by platform, then by feature. Removed keys appear at the end of each platform.", "");
const HEADER = ["| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |", "| --- | --- | --- | --- | --- | --- |"];
for (const p of PLATFORMS) {
  const list = visible.filter((e) => e.platform === p);
  push(`### ${PLATFORM_NAMES[p]} (${list.length} rows)`, "");
  if (!list.length) {
    push(p === "help" ? `No change. ${code(HELP_SOURCE)} (what ${code("web/scripts/app-guide.mjs")} reads) did not change in this range, and no engine guide/ message did.` : "No change in this range.", "");
    continue;
  }
  const groups = new Map();
  for (const e of list) {
    const f = e.action === "remove" || e.action === "unused" ? { sort: "9", label: "Removed or no longer used" } : featureOf(e);
    if (!groups.has(f.label)) groups.set(f.label, { sort: f.sort, list: [] });
    groups.get(f.label).list.push(e);
  }
  for (const [label, g] of [...groups].sort((a, b) => (a[1].sort < b[1].sort ? -1 : a[1].sort > b[1].sort ? 1 : 0))) {
    push(`#### ${label} (${g.list.length})`, "", ...HEADER);
    g.list.sort((a, b) => ORDER[a.action] - ORDER[b.action] || (a.best ? rowRef(a.best) : "~").localeCompare(b.best ? rowRef(b.best) : "~") || a.key.localeCompare(b.key));
    for (const e of g.list) push(`| ${cell(surfaceText(e))} | ${cell(sourceText(e))} | ${cell(actionText(e))} | ${cell(meaningText(e))} | ${cell(subsText(e))} | ${cell(constraintsText(e))} |`);
    push("");
  }
}
if (p_helpGuide()) push(p_helpGuide(), "");
function p_helpGuide() {
  const changed = git(["diff", "--stat", BASE, HEAD, "--", "crates/urbudget-services/src/assistant/guide.md"]).trim();
  return changed ? `The assistant's guide (${code("crates/urbudget-services/src/assistant/guide.md")}) also changed (${changed.split("\n").pop().trim()}). It is English only: the assistant reads it and answers in the person's language, so it has no catalog (help.md's last row).` : "";
}

push("## English decisions needing context", "");
push("One line each, with the call site. From the agents' “English to look at” lists and open questions, and the lead's own review of the buckets above.", "");
for (const d of decisions) push(`- ${cell(d.text)}${d.site ? ` (${d.site})` : ""} [${d.source}]`);
push("");

const json = {
  base: { rev: OPTS.base, sha: BASE },
  head: { rev: OPTS.head, sha: HEAD },
  inventories: INV_SOURCES.map((x) => x.label),
  notes: NOTES_SOURCE ? relToRepo(NOTES_SOURCE.path) : null,
  counts,
  buckets: {
    a: bucketA.map((e) => e.id),
    b: bucketB.map((b) => ({ row: rowRef(b.row), file: b.row.file, line: b.row.line, kind: b.kind, present: b.present })),
    bNames: realMisspelled.map((m) => ({ row: rowRef(m.row), name: m.name })),
    c: bucketC.map((e) => e.id),
    d: bucketD.map((e) => ({ id: e.id, action: e.addedUnused ? "added, unused" : e.action, rewordedTo: e.rewordedTo ?? null, consumers: e.consumers ?? [], catalogsStill: e.catalogsStill ?? null })),
    e: bucketE.map((x) => (x.lead ? { lead: x.lead } : x.entry ? { id: x.entry.id, rows: x.rows.map(rowRef) } : { android: x.names, english: x.english, shared: x.shared })),
    reuse: bucketReuse.map((x) => ({ platform: x.platform, key: x.key, english: x.english, before: x.before, sites: x.sites.map(site), verdict: NOTES.verdicts[`r:${x.platform}:${x.key}`] ?? null })),
    f: bucketF,
  },
  tests: {
    rust: { name: tests.rust.name, keys: tests.rust.keys, notCovered: tests.rust.notCovered, unused: tests.rust.unusedKeys, perLanguage: Object.fromEntries(LANGS.map((l) => [l, { missingKeys: rp[l].missingKeys, missingLines: rp[l].missingLines, unused: rp[l].unused }])) },
    desktop: { name: tests.desktop.name, keys: tests.desktop.keys, notCovered: tests.desktop.notCovered, unused: tests.desktop.unusedKeys, wrongKind: tests.desktop.kindKeys, perLanguage: Object.fromEntries(LANGS.map((l) => [l, { missingKeys: dp[l].missingKeys, missingLines: dp[l].missingLines, unused: dp[l].unused }])) },
    android: { name: tests.android.name, keys: tests.android.keys, notCovered: tests.android.notCovered, extra: tests.android.extraNames, perLanguage: Object.fromEntries(LANGS.map((l) => [l, { missing: ap[l].missing, extra: ap[l].extra }])) },
    ios: { name: tests.ios.name, problems: tests.ios.problems, keys: tests.ios.keys, notCovered: tests.ios.notCovered },
    phrases: { name: tests.phrases.name, keys: tests.phrases.keys, notCovered: tests.phrases.notCovered },
    december: { revisions: DECEMBER.revs, coveredByDecember: Object.fromEntries(["rust", "desktop", "android", "ios"].map((p) => [p, tests[p].byDecember.length])), notCoveredByEither: Object.fromEntries(["rust", "desktop", "android", "ios", "phrases"].map((p) => [p, tests[p].uncovered])) },
  },
  entries: entries.map((e) => ({
    id: e.id,
    platform: e.platform,
    table: e.table ?? null,
    key: e.key,
    action: e.action,
    reword: e.reword ?? null,
    rewordedTo: e.rewordedTo ?? null,
    english: e.english,
    oldEnglish: e.oldEnglish ?? null,
    plural: Boolean(e.plural),
    ones: e.ones ?? null,
    placeholders: placeholdersOf(e),
    sites: e.sites.map(site),
    oldSites: e.oldSites.map(site),
    block: e.block ?? null,
    missing: e.missing ?? null,
    updated: e.updated ?? null,
    translation: translationNote(e),
    feature: featureOf(e).label,
    leadAdded: live(e) && !e.rows.length && !e.fixed,
    rows: e.rows.map(rowRef),
    meaning: meaningText(e),
    meaningFrom: meaningSource(e)?.from ?? null,
    constraints: constraintsText(e),
    consumers: e.consumers?.map(site) ?? null,
  })),
  decisions,
};

mkdirSync(OPTS.out, { recursive: true });
// One line per entry, bucket item and decision, so a diff of two runs reads line by line.
function lines(value, depth = 0) {
  const pad = "  ".repeat(depth + 1);
  if (Array.isArray(value)) return value.length ? `[\n${value.map((v) => pad + JSON.stringify(v)).join(",\n")}\n${"  ".repeat(depth)}]` : "[]";
  return `{\n${Object.entries(value).map(([k, v]) => `${pad}${JSON.stringify(k)}: ${depth < 1 && v && typeof v === "object" ? lines(v, depth + 1) : JSON.stringify(v)}`).join(",\n")}\n${"  ".repeat(depth)}}`;
}
writeFileSync(join(OPTS.out, "consolidated.json"), lines(json) + "\n");
writeFileSync(join(OPTS.out, "consolidated.md"), md.join("\n").replace(/\n{3,}/g, "\n\n"));
console.error(`consolidate: ${visible.length} rows (${PLATFORMS.map((p) => `${p} ${counts[p].rows}`).join(", ")}); a ${bucketA.length}, b ${bucketB.length}, c ${bucketC.length}, d ${bucketD.length}, e ${bucketE.length}, f ${bucketF.length}; wrote ${join(OPTS.out, "consolidated.md")}`);
const cover = (t) => `${t.keys.length - t.notCovered.length} Search, ${t.byDecember.length} December, ${t.uncovered.length} not covered`;
console.error(`consolidate: suites at head: rust ${tests.rust.keys.length} keys (${cover(tests.rust)}), desktop ${tests.desktop.keys.length} (${cover(tests.desktop)}), android ${tests.android.keys.length} (${cover(tests.android)}), ios ${tests.ios.keys.length} keys / ${tests.ios.problems} problems (${cover(tests.ios)}), phrases ${tests.phrases.keys.length} gaps (${cover(tests.phrases)})`);
