#!/usr/bin/env node
/**
 * The release's visual captures on the desktop app (docs/plans/2026-12-17-implementation/visual/).
 *
 * Needs Vite with a QA hook and the debug binary on a scratch data folder, so nothing syncs:
 *   cd desktop && npx vite --config node_modules/.qa/vite.qa.config.ts --port 1420 --strictPort --host 127.0.0.1
 *   LOCAL_BUDGET_DATA_DIR=<scratch> URBUDGET_API=http://127.0.0.1:9 desktop/src-tauri/target/debug/urbudget
 * (`--write-qa-config` writes that Vite config: the app's own plus POST /__qa, which runs JS in
 * the window.) Each scene sets the theme, language, hidden amounts and zoom, opens its seed's
 * budget (imported once, from release-seed.mjs's JSON), runs its steps in the page and captures the
 * window with `screencapture -l` (the window is brought to the front first: a window in the
 * background is throttled and its page stops answering).
 *
 *   node scripts/screenshots/visual-desktop.mjs --seeds <dir> --out <dir> [--only a,b]
 *     [--set reference|release] [--conditions light,dark,ar,large,hidden,wide]
 *
 * Conditions: wide is the maximized window. large is a narrow-window proxy for macOS Larger Text:
 * the app's sizes are px, so what a person with larger text sees is the same layout in a smaller
 * logical window. It runs only against a build whose window opens at that size (this Mac's largest
 * scaled setting is 1168x755; the app's minimum content height, 680, still applies), made with no
 * code change by Tauri's build-time config merge:
 *   TAURI_CONFIG='{"app":{"windows":[{"title":"UrBudget","width":1168,"height":680,"minWidth":1000,
 *     "minHeight":680,"backgroundColor":"#f5f6f8","dragDropEnabled":false}]}}' cargo build
 * No page zoom: CSS zoom misplaced popovers and wasn't representative. The window can't be resized
 * from here (no window-size permission).
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import http from 'node:http';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '../..');
const args = process.argv.slice(2);
const arg = (flag, fallback) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : fallback);
const URL_QA = arg('--qa', 'http://127.0.0.1:1420/__qa');
const sleep = (s) => execFileSync('sleep', [String(s)]);

if (args.includes('--write-qa-config')) {
  const dir = path.join(REPO, 'desktop/node_modules/.qa');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'vite.qa.config.ts'), `import { defineConfig, mergeConfig } from "vite";
import base from "../../vite.config";
const pending = new Map<number, (v: unknown) => void>();
let next = 1;
const qa = {
  name: "qa-hook",
  configureServer(server: any) {
    server.ws.on("qa:result", (data: any) => { pending.get(data.id)?.(data); pending.delete(data.id); });
    server.middlewares.use("/__qa", (req: any, res: any) => {
      let body = "";
      req.on("data", (c: any) => (body += c));
      req.on("end", () => {
        const id = next++;
        const timer = setTimeout(() => { pending.delete(id); res.end(JSON.stringify({ error: "timeout" })); }, 120000);
        pending.set(id, (v) => { clearTimeout(timer); res.setHeader("content-type", "application/json"); res.end(JSON.stringify(v)); });
        server.ws.send({ type: "custom", event: "qa:run", data: { id, js: body } });
      });
    });
  },
  resolveId(id: string) { if (id === "/qa-hook.js") return "\\0qa-hook"; },
  load(id: string) {
    if (id === "\\0qa-hook")
      return \`if (import.meta.hot) import.meta.hot.on("qa:run", async ({ id, js }) => {
  if (!window.__TAURI_INTERNALS__) return;
  try { const result = await (0, eval)("(async () => {" + js + "})()"); import.meta.hot.send("qa:result", { id, result }); }
  catch (e) { import.meta.hot.send("qa:result", { id, error: String((e && e.stack) || e) }); }
});
import.meta.hot?.accept();\`;
  },
  transformIndexHtml() { return [{ tag: "script", attrs: { type: "module", src: "/qa-hook.js" }, injectTo: "head" }]; },
};
export default mergeConfig(base, defineConfig({ plugins: [qa] }));
`);
  console.log(`wrote ${path.join(dir, 'vite.qa.config.ts')}`);
  process.exit(0);
}

// Helpers every step can use. Texts and labels go through the app's own catalog (tr), so a step
// written in English finds its control in Arabic too; seed names are swapped before sending.
const PRELUDE = `
const __i18n = await import("/src/i18n/index.ts");
const tr = (s) => { const v = __i18n.t(s); return typeof v === "string" ? v : s; };
const trf = (key, values) => { const v = __i18n.t(key, values); return typeof v === "string" ? v : key; };
const vis = (e) => e.offsetParent !== null || e.getClientRects().length > 0;
const leaves = (match, root = document) => { const all = [...root.querySelectorAll("*")].filter((e) => vis(e) && match((e.textContent || "").trim())); return all.filter((e) => !all.some((o) => o !== e && e.contains(o))); };
const find = (text, root) => { const x = tr(text); return leaves((t) => t === x, root); };
const findC = (text, root) => { const x = tr(text); return leaves((t) => t.includes(x), root); };
const target = (e) => e.closest("button, a, [role=button], [role=tab], [role=menuitem], [role=menuitemcheckbox], [role=option], [role=switch], summary, label, tr, [role=row]") || e;
const hit = (e, what) => { if (!e) throw new Error("NOTFOUND " + what); const t = target(e); t.scrollIntoView({ block: "center" }); t.click(); return "clicked " + what; };
const click = (text, i = 0, root) => hit(find(text, root)[i] || (root ? undefined : byLabel(text)[i]), text);
const clickC = (text, i = 0, root) => hit(findC(text, root)[i], text);
const byLabel = (label) => { const x = tr(label); return [...document.querySelectorAll('[aria-label], [title]')].filter((e) => vis(e) && (e.getAttribute("aria-label") === x || e.getAttribute("title") === x)); };
const byLabelC = (label) => { const x = tr(label); return [...document.querySelectorAll('[aria-label], [title]')].filter((e) => vis(e) && ((e.getAttribute("aria-label") || "") + "|" + (e.getAttribute("title") || "")).includes(x)); };
const clickLabel = (label, i = 0) => { const e = byLabel(label)[i]; if (!e) throw new Error("NOTFOUND label " + label); e.scrollIntoView({ block: "center" }); e.click(); return "clicked " + label; };
const clickLabelC = (label, i = 0) => { const e = byLabelC(label)[i]; if (!e) throw new Error("NOTFOUND label " + label); e.scrollIntoView({ block: "center" }); e.click(); return "clicked " + label; };
const context = (text, i = 0, contains = false) => { const e = (contains ? findC(text) : find(text))[i]; if (!e) throw new Error("NOTFOUND " + text); e.scrollIntoView({ block: "center" }); const r = e.getBoundingClientRect(); e.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.x + 5, clientY: r.y + 5, button: 2 })); return "context " + text; };
const key = (k, opts = {}) => { (document.activeElement || document.body).dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, ...opts })); return "key " + k; };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (fn, ms = 8000) => { const end = Date.now() + ms; while (Date.now() < end) { try { const v = fn(); if (v) return v; } catch {} await wait(200); } throw new Error("timed out: " + fn); };
const nav = (text) => { const side = document.querySelector("nav, aside, .sidebar") || document; return click(text, 0, side); };
const setValue = (el, value) => { const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value); el.dispatchEvent(new Event("input", { bubbles: true })); el.dispatchEvent(new Event("change", { bubbles: true })); return "set " + value; };
const scrollTo = (text) => { const e = findC(text)[0]; if (!e) throw new Error("NOTFOUND " + text); e.scrollIntoView({ block: "center" }); return "scrolled " + text; };
// A control: its label (aria-label or title) or else its text.
const press = (text, i = 0) => { const e = byLabel(text)[i] || find(text)[i]; return hit(e, text); };
// A category's row on Budget, its activity button and its actions menu.
const rowOf = (name) => { const e = find(name).map((x) => x.closest('[role=row]')).find(Boolean); if (!e) throw new Error("NOTFOUND row " + name); return e; };
const activity = (name) => { const b = rowOf(name).querySelector(".activity-button"); if (!b) throw new Error("NOTFOUND activity " + name); b.scrollIntoView({ block: "center" }); b.click(); return "activity " + name; };
const actions = (name) => { const e = byLabel(trf("Actions for {name}", { name: tr(name) }))[0]; if (!e) throw new Error("NOTFOUND actions " + name); e.scrollIntoView({ block: "center" }); e.click(); return "actions " + name; };
// A register row by transaction id (rows are id="reg-<id>"): open its editor (a second click on the
// only selected row edits it) or its context menu.
const txRow = async (id) => { const r = await until(() => document.getElementById("reg-" + id), 6000).catch(() => null); if (!r) throw new Error("NOTFOUND row " + id); r.scrollIntoView({ block: "center" }); return r; };
const editTx = async (id) => { const r = await txRow(id); const cell = r.querySelector('[role=cell]:nth-child(3)') || r; cell.click(); await wait(500); cell.click(); await wait(600); return "editing " + id; };
const selectTx = async (id) => { const r = await txRow(id); const box = r.querySelector('.select-cell input, .select-cell') || r; box.click(); await wait(300); return "selected " + id; };
const contextTx = async (id) => { const r = await txRow(id); const b = r.getBoundingClientRect(); r.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: b.x + b.width / 3, clientY: b.y + b.height / 2, button: 2 })); await wait(400); return "context " + id; };
const dropFile = async (name, text, type = "text/csv") => { const file = new File([text], name, { type }); const input = [...document.querySelectorAll('input[type=file]')][0]; if (!input) throw new Error("no file input"); const dt = new DataTransfer(); dt.items.add(file); input.files = dt.files; input.dispatchEvent(new Event("change", { bubbles: true })); return "file " + name; };
`;

// One request per connection (Vite closes idle keep-alive sockets, which fails the next fetch).
// WebKit's error stack leaves out the message, so the snippet reports its own errors.
function post(body) {
  return new Promise((resolve, reject) => {
    const req = http.request(URL_QA, { method: 'POST', agent: false }, (res) => {
      let data = '';
      res.on('data', (c) => (data += c));
      res.on('end', () => { try { resolve(JSON.parse(data)); } catch (e) { reject(new Error(`bad reply: ${data.slice(0, 200)}`)); } });
    });
    req.on('error', reject);
    req.end(body);
  });
}
async function qa(js, { front = true } = {}) {
  if (front) toFront();
  const body = await post(`try {\n${PRELUDE}\n${js}\n} catch (e) { return { __error: String((e && e.message) || e) }; }`);
  if (body.error) throw new Error(String(body.error).split('\n')[0]);
  if (body.result && body.result.__error) throw new Error(body.result.__error);
  return body.result;
}

// ---------- The window ----------

const helper = path.join(REPO, 'build/visual-window-id');
if (!fs.existsSync(helper)) {
  fs.mkdirSync(path.dirname(helper), { recursive: true });
  execFileSync('swiftc', ['-O', '-o', helper, path.join(HERE, 'window-id.swift')]);
}
function windowInfo() {
  const lines = execFileSync(helper, { encoding: 'utf8' }).trim().split('\n').filter(Boolean).map((l) => l.split(' ').map(Number));
  // The main window: the largest on layer 0.
  const main = lines.filter((l) => l[4] === 0).sort((a, b) => b[2] * b[3] - a[2] * a[3])[0];
  if (!main) throw new Error('no urbudget window on screen');
  return { id: main[0], pid: main[1], w: main[2], h: main[3] };
}
function toFront() {
  const { pid } = windowInfo();
  execFileSync('osascript', ['-e', `tell application "System Events" to set frontmost of (first process whose unix id is ${pid}) to true`]);
}
function capture(file) {
  toFront();
  sleep(0.6);
  execFileSync('screencapture', ['-x', '-o', '-l', String(windowInfo().id), file]);
}

if (args.includes('--eval')) {
  // One snippet in the page, with the helpers: for working out a scene's steps.
  console.log(JSON.stringify(await qa(arg('--eval')), null, 1));
  process.exit(0);
}

// ---------- Budgets ----------

const seeds = path.resolve(arg('--seeds', '.'));
const out = path.resolve(arg('--out', '.'));
fs.mkdirSync(out, { recursive: true });
const idsFile = path.join(out, '.budgets.json');
const ids = fs.existsSync(idsFile) ? JSON.parse(fs.readFileSync(idsFile, 'utf8')) : {};
async function budgetFor(name, { fresh = false } = {}) {
  if (ids[name] && !fresh) return ids[name];
  const b = JSON.parse(fs.readFileSync(path.join(seeds, `${name.replace(/#.*/, '')}.json`), 'utf8'));
  const id = await qa(`const { api } = await import("/src/bridge.ts"); return await api.createBudget(${JSON.stringify(b)}, undefined, true);`);
  ids[name] = id;
  fs.writeFileSync(idsFile, JSON.stringify(ids, null, 1));
  return id;
}

const CONDITION = {
  light: { suffix: '', lang: 'en', theme: 'light' },
  dark: { suffix: '-dark', lang: 'en', theme: 'dark' },
  ar: { suffix: '-ar', lang: 'ar', theme: 'light' },
  large: { suffix: '-large', lang: 'en', theme: 'light', narrow: 1168 },
  hidden: { suffix: '-hidden', lang: 'en', theme: 'light', hidden: true },
  wide: { suffix: '-wide', lang: 'en', theme: 'light', wide: true },
};

// English seed names → the Arabic seed's, matched by record id.
const nameMaps = {};
function arabicNames(seed) {
  if (nameMaps[seed]) return nameMaps[seed];
  const read = (lang) => JSON.parse(fs.readFileSync(path.join(seeds, `${seed}-${lang}.json`), 'utf8'));
  const en = read('en'), ar = read('ar');
  const pairs = new Map();
  const walk = (a, b) => {
    if (Array.isArray(a) && Array.isArray(b)) a.forEach((x, i) => walk(x, b[i]));
    else if (a && b && typeof a === 'object') {
      for (const k of ['name', 'payee', 'group']) if (typeof a[k] === 'string' && typeof b[k] === 'string' && a[k] !== b[k] && a[k].length > 2) pairs.set(a[k], b[k]);
      for (const k of Object.keys(a)) if (typeof a[k] === 'object') walk(a[k], b[k]);
    }
  };
  walk(en, ar);
  return (nameMaps[seed] = [...pairs].sort((x, y) => y[0].length - x[0].length));
}
const swapNames = (js, seed) => {
  for (const [en, ar] of arabicNames(seed)) js = js.split(JSON.stringify(en)).join(JSON.stringify(ar));
  return js;
};

async function prepare(c, budgetId) {
  await qa(`
    localStorage.setItem("lb:theme", ${JSON.stringify(c.theme)});
    const { setPref } = await import("/src/prefs.ts");
    setPref("language", ${JSON.stringify(c.lang)});
    setPref("hideAmounts", ${c.hidden ? 'true' : 'false'});
    setPref("usageCounts", false);
    const { api } = await import("/src/bridge.ts");
    // A scene can leave the window's draft unsaved (a declined review, an open editor): load the
    // saved budget first, which drops it, or opening another budget is refused.
    try { await api.load(); } catch {}
    await api.openBudget(${JSON.stringify(budgetId)});
    setTimeout(() => location.reload(), 100);
    return "ok";`);
  sleep(3);
  await qa(`await until(() => document.querySelector("nav, aside") && document.body.innerText.length > 200, 20000);
    // A draft dropped by an earlier scene can come back as "Restore unsaved changes?": keep the saved budget.
    for (let i = 0; i < 8; i++) { if (find("Keep saved budget").length) { click("Keep saved budget"); await wait(800); break; } await wait(400); }
    document.documentElement.style.zoom = "";
    return "ready";`);
  // -large needs the narrow-window build; any other condition needs the ordinary one.
  const width = await qa('return window.innerWidth;');
  if (!!c.narrow !== (Math.abs(width - 1168) <= 2)) throw new Error(`the window is ${width} px wide: ${c.narrow ? 'large needs the 1168 px proxy build' : 'run the ordinary build for this condition'}`);
  const win = (cmd) => `return await window.__TAURI_INTERNALS__.invoke("plugin:window|${cmd}", { label: "main" });`;
  const maximized = await qa(win('is_maximized'));
  if (!!maximized !== !!c.wide) await qa(win('toggle_maximize'));
  sleep(c.wide || maximized ? 1.5 : 0.5);
}

// ---------- Run ----------

const { scenes } = await import(path.resolve(HERE, arg('--scenes', 'visual-scenes-desktop.mjs')));
const only = arg('--only') ? new Set(arg('--only').split(',')) : null;
const set = arg('--set');
const conditions = arg('--conditions', 'light').split(',');
const chosen = scenes.filter((s) => (!only || only.has(s.name)) && (!set || (s.seed ?? 'release') === set));
let ok = 0;
const failed = [];
const log = (line) => { fs.appendFileSync(path.join(out, '.desktop.log'), `${new Date().toISOString()} ${line}\n`); console.log(line); };
for (const condition of conditions) {
  const c = CONDITION[condition];
  for (const s of chosen) {
    const wanted = s.conditions ?? (s.stable === false ? ['light'] : ['light', 'dark', 'ar', 'large', 'hidden']);
    if (!wanted.includes(condition)) continue;
    const name = `${s.file ?? s.name}${c.suffix}`;
    try {
      const seedName = `${s.seed ?? 'release'}-${c.lang}${s.budget ? `#${s.budget}` : ''}`;
      const id = await budgetFor(seedName, { fresh: !!s.fresh });
      await prepare(c, id);
      // `narrowSteps`: what the narrow window needs instead (its inspector shows only for a selection).
      for (const step of (c.narrow && s.narrowSteps) || s.steps || []) {
        const csv = (f) => JSON.stringify(fs.existsSync(path.join(seeds, f)) ? fs.readFileSync(path.join(seeds, f), 'utf8') : '');
        const js = (typeof step === 'string' ? step : step.js)
          .replaceAll('__CSV_RELEASE__', csv(`statement-release-${c.lang}.csv`))
          .replaceAll('__CSV_LOAN__', csv(`loan-statement-${c.lang}.csv`))
          .replaceAll('__CSV__', csv(`statement-reference-${c.lang}.csv`));
        const run = c.lang === 'ar' ? swapNames(js, s.seed ?? 'release') : js;
        try {
          // The restore prompt can also arrive after the budget has opened: keep the saved budget.
          await qa('if (find("Keep saved budget").length) { click("Keep saved budget"); await wait(800); } return "checked";');
          await qa(run.includes('return') ? run : `return await (${run});`);
        } catch (e) {
          if (!step.optional) throw e;
        }
        sleep(step.after ?? 0.8);
      }
      sleep(s.settle ?? 0.6);
      capture(path.join(out, `${name}.png`));
      ok++;
      log(`ok ${name}`);
    } catch (e) {
      failed.push(`${name}: ${e.message}`);
      log(`FAIL ${name}: ${e.message}`);
      try { fs.writeFileSync(path.join(out, `.fail-${name}.txt`), String(await qa('return document.body.innerText.slice(0, 3000);'))); } catch {}
    }
  }
}
try { await qa('localStorage.setItem("lb:theme", "light"); const { setPref } = await import("/src/prefs.ts"); setPref("language", "en"); setPref("hideAmounts", false); document.documentElement.style.zoom = ""; return "reset";'); } catch {}
console.log(`${ok} ok, ${failed.length} failed`);
for (const f of failed) console.log(f);
