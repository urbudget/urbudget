#!/usr/bin/env node
/**
 * Captures the desktop app's window in every language for the Microsoft Store.
 *
 * The page is the app's own production build, run in headless Chrome with a Windows user agent (so it
 * draws the Windows title bar) and the real engine behind it: `page_host` answers its calls. No
 * Windows machine and no signed-in app is involved, and each language gets a library of its own.
 *
 *   cargo build --manifest-path crates/Cargo.toml -p urbudget-services --example page_host
 *   node scripts/screenshots/capture-desktop.mjs --langs all [--out <dir>] [--only 1-budget] [--tabs 3]
 *
 * Writes raw/microsoft-store/<lang>/<slide>.png; compose.mjs puts them on the store's canvas.
 */
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { LANGUAGES } from './captions.mjs';
import { launchChrome } from './chrome.mjs';
import { buildLocalizedIosSeed } from './seed-ios.mjs';
import { SHOWCASE } from './showcase-data.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const args = process.argv.slice(2);
const getArg = (flag, fallback) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : fallback);
const langs = getArg('--langs', 'all') === 'all' ? [...LANGUAGES] : getArg('--langs').split(',');
const outRoot = path.resolve(getArg('--out', path.join(REPO, 'scripts/screenshots/raw/microsoft-store')));
const hostBinary = path.resolve(getArg('--host', path.join(REPO, 'crates/target/debug/examples/page_host')));
const only = getArg('--only') ? new Set(getArg('--only').split(',')) : null;
const VIEW = { width: 1480, height: 832, scale: 2.25 };
const WINDOWS = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0';
if (!fs.existsSync(hostBinary)) throw new Error(`No engine host at ${hostBinary}: build the page_host example first.`);

// ---------- The page ----------

/** What Tauri gives the page: its one engine command, and quiet answers for the window's own. */
const SHIM = `
globalThis.isTauri = true;
let next = 1; const callbacks = {};
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
window.__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
  transformCallback(f) { const id = next++; callbacks[id] = f; return id; },
  unregisterCallback(id) { delete callbacks[id]; },
  runCallback(id, value) { callbacks[id]?.(value); },
  async invoke(command, args = {}) {
    if (command === "engine_call") return (await fetch("/__engine", { method: "POST", body: JSON.stringify(args) })).json();
    if (command === "plugin:app|version") return "1.0.0";
    if (command === "plugin:event|listen") return 1;
    if (command === "secret_store") return "Credential Manager";
    if (command === "update_channel") return "store";
    return null;
  },
};`;
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-desktop-'));
const site = path.resolve(getArg('--site', path.join(work, 'site')));
if (!args.includes('--site')) {
  const desktop = path.join(REPO, 'desktop');
  const vite = await import(pathToFileURL(createRequire(path.join(desktop, 'package.json')).resolve('vite')).href);
  await vite.build({
    root: desktop,
    logLevel: 'error',
    // In a worktree inside the repository, the main folder's packages are in reach too: one React only.
    resolve: { dedupe: ['react', 'react-dom', 'scheduler'] },
    build: { outDir: site, emptyOutDir: true, chunkSizeWarningLimit: 1e6 },
    plugins: [{ name: 'capture-shim', transformIndexHtml: () => [{ tag: 'script', children: SHIM, injectTo: 'head-prepend' }] }],
  });
}
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.json': 'application/json', '.wasm': 'application/wasm' };

/** One language's site: the built page, and its engine calls passed to that language's host. */
async function serve(enginePort) {
  const server = http.createServer((req, res) => {
    if (req.url === '/__engine') {
      const up = http.request({ host: '127.0.0.1', port: enginePort, method: 'POST', headers: req.headers, agent: false }, (r) => { res.writeHead(r.statusCode, r.headers); r.pipe(res); });
      up.on('error', () => { res.writeHead(502); res.end(); });
      req.pipe(up);
      return;
    }
    const file = path.join(site, req.url === '/' ? 'index.html' : decodeURIComponent(req.url.split('?')[0]));
    if (!file.startsWith(site) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' });
    fs.createReadStream(file).pipe(res);
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  return server;
}
const freePort = () => new Promise((resolve) => { const s = http.createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => resolve(port)); }); });

// ---------- What each slide does ----------

const strings = (lang) => JSON.parse(fs.readFileSync(path.join(REPO, `shared/strings/${lang}.json`), 'utf8'));
const english = strings('en');

/** Helpers in the page: controls are found by the words on them, in the page's language. */
const HELPERS = `
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const seen = (e) => e.getClientRects().length > 0;
const until = async (what, find, ms = 15000) => { for (const end = Date.now() + ms; Date.now() < end; await wait(120)) { const v = find(); if (v) return v; } throw new Error("never came: " + what); };
const words = (e) => (e.innerText || "").trim();
const control = (texts, root = document) => [...root.querySelectorAll("button, a, [role=button], [role=tab], [role=menuitem]")].filter(seen)
  .find((e) => texts.includes(words(e)) || texts.includes(words(e).split("\\n")[0]) || texts.includes(e.getAttribute("aria-label")) || texts.includes(e.getAttribute("title")));
const press = async (texts, root) => { const e = await until("button " + texts, () => control(texts, root && document.querySelector(root))); e.click(); await wait(500); };
const pressText = async (text, root = "main") => { const e = await until("text " + text, () => [...document.querySelector(root).querySelectorAll("*")].filter((n) => seen(n) && !n.children.length && n.textContent.trim() === text)[0]); (e.closest("button, [role=row], tr") || e).click(); await wait(500); };
const dropFile = async (name, text) => { const input = await until("file input", () => document.querySelector("input[type=file]")); const d = new DataTransfer(); d.items.add(new File([text], name, { type: "text/csv" })); input.files = d.files; input.dispatchEvent(new Event("change", { bubbles: true })); };
`;

/** Every wording the catalog has for an English text, in this language. */
function wording(lang) {
  const here = strings(lang);
  return (text) => JSON.stringify([...new Set(Object.keys(english).filter((k) => english[k].desktop === text).map((k) => (lang === 'en' ? text : here[k])))]);
}

const SLIDES = [
  { name: '1-budget', steps: (w, s) => [`await pressText(${JSON.stringify(s.categories.coffee)})`] },
  { name: '3-track-spending', steps: (w, s) => [`await press([${JSON.stringify(s.accounts.card)}], "aside, .sidebar")`] },
  { name: '2-bank-import', steps: (w, s, csv) => [`await press([${JSON.stringify(s.accounts.checking)}], "aside, .sidebar")`, `await press(${w('Bring in a file your bank exported')})`, `await dropFile("statement.csv", ${JSON.stringify(csv)}); await wait(2500)`] },
  { name: '5-reports', steps: (w) => [`await press(${w('Reports')}, "aside, .sidebar")`, 'await wait(1200)'] },
  { name: '6-scheduled', steps: (w) => [`await press(${w('Budget')}, "aside, .sidebar")`, `await press(${w('Calendar')})`, 'await wait(1200)'] },
  { name: '4-accounts-dark', dark: true, steps: (w) => [`await press(${w('Reports')}, "aside, .sidebar")`, `await press(${w('Net Worth')}, "main")`, 'await wait(1200)'] },
];

// The title bar's glyphs come with Windows' icon font; here they are drawn as it draws them.
const GLYPHS = `(() => { const style = document.createElement("style"); style.textContent = ".window-controls span{visibility:hidden} .window-controls button{background:var(--g) center/10px no-repeat}"; document.head.append(style);
  const ink = getComputedStyle(document.body).color; const svg = (d) => 'url("data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="' + ink + '"><path d="' + d + '"/></svg>') + '")';
  const marks = ["M0 5h10", "M.5 .5h9v9h-9z", "M.3 .3l9.4 9.4M9.7 .3l-9.4 9.4"]; document.querySelectorAll(".window-controls button").forEach((b, i) => b.style.setProperty("--g", svg(marks[i]))); })()`;

async function captureLanguage(tab, lang) {
  const folder = path.join(work, `library-${lang}`);
  const enginePort = await freePort();
  const host = spawn(hostBinary, [folder, String(enginePort)], { stdio: ['ignore', 'pipe', 'inherit'] });
  await new Promise((resolve, reject) => { host.stdout.once('data', resolve); host.once('exit', () => reject(new Error('the engine host stopped'))); });
  const server = await serve(enginePort);
  const origin = `http://127.0.0.1:${server.address().port}`;
  try {
    const { budget, csv } = buildLocalizedIosSeed(lang);
    const engine = async (method, params) => {
      const reply = await (await fetch(`${origin}/__engine`, { method: 'POST', body: JSON.stringify({ method, params }) })).json();
      if (reply.error) throw new Error(`${method}: ${reply.error.message}`);
      return reply.ok;
    };
    await engine('library_open', { id: await engine('create_budget', { budget, localOnly: true }) });
    await tab.size(VIEW.width, VIEW.height, VIEW.scale);
    await tab.call('Emulation.setUserAgentOverride', { userAgent: WINDOWS, platform: 'Win32' });
    const w = wording(lang);
    fs.mkdirSync(path.join(outRoot, lang), { recursive: true });
    for (const slide of SLIDES) {
      if (only && !only.has(slide.name)) continue;
      const scheme = slide.dark ? 'dark' : 'light';
      await tab.call('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] });
      await tab.open(`${origin}/`);
      await tab.evaluate(`localStorage.clear(); localStorage.setItem("lb:theme", "${scheme}"); localStorage.setItem("lb:prefs", ${JSON.stringify(JSON.stringify({ language: lang, usageCounts: false, tips: false, autoUpdate: false, showUpcoming: false, enterDue: false }))}); localStorage.setItem("lb:guide:journeyHidden", "true")`);
      await tab.open(`${origin}/`);
      try {
        await tab.evaluate(`(async () => { ${HELPERS} await until("the budget", () => document.querySelector("main") && document.querySelector("main [role=row], main tr"), 9000); await wait(900); ${slide.steps(w, SHOWCASE[lang], csv).join('; ')}; document.activeElement?.blur?.(); await wait(700); })()`);
      } catch (error) { console.warn(`  [warn] ${lang} ${slide.name}: ${error.message.split('\n')[0]}\n    ${(await tab.evaluate('document.body.innerText + " " + [...document.querySelectorAll("details")].map((d) => d.textContent).join(" ")')).replace(/\s+/g, ' ').slice(0, 300)}`); }
      await tab.evaluate(GLYPHS);
      fs.writeFileSync(path.join(outRoot, lang, `${slide.name}.png`), await tab.shot());
    }
    console.log(`OK desktop ${lang}`);
  } finally {
    server.closeAllConnections();
    server.close();
    host.kill();
  }
}

const chrome = await launchChrome();
try {
  await Promise.all(Array.from({ length: Math.min(Number(getArg('--tabs', '3')), langs.length) }, async () => {
    const tab = await chrome.newTab();
    for (let lang = langs.shift(); lang; lang = langs.shift()) await captureLanguage(tab, lang);
  }));
} finally {
  await chrome.close();
  fs.rmSync(work, { recursive: true, force: true });
}
