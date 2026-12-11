#!/usr/bin/env node
/**
 * Captures real, live localized Desktop / Chromebook screenshots across all 13 languages
 * from the running UrBudget Tauri Desktop app via WebView2 CDP (`npm --prefix desktop run qa`).
 *
 * Prerequisites:
 *   Start the QA desktop app in another terminal:
 *     npm --prefix desktop run qa
 *   Then run:
 *     node scripts/screenshots/capture-desktop.mjs --langs all
 *
 * Switches languages in place via `lb:prefs` + `PREFS_EVENT`, toggles light/dark via CDP
 * `Emulation.setEmulatedMedia`, and captures crisp PNGs at 1440x900 (or custom --width/--height).
 */
import fs from 'node:fs';
import path from 'node:path';
import { LANGUAGES } from './captions.mjs';

const args = process.argv.slice(2);
const getArg = (flag, fallback) => {
  const i = args.indexOf(flag);
  return i >= 0 ? args[i + 1] : fallback;
};
const langsArg = getArg('--langs', 'all');
const outRoot = getArg('--out', 'scripts/screenshots/raw/android-chromebook');
const width = Number(getArg('--width', '1440'));
const height = Number(getArg('--height', '900'));
const port = Number(getArg('--port', process.env.CDP_PORT || '9222'));
const langs = langsArg === 'all' ? LANGUAGES : langsArg.split(',');

const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const page = pages.find((p) => p.type === 'page' && (p.url.includes('1420') || p.url.includes('tauri')));
if (!page) throw new Error(`No UrBudget page on CDP port ${port}. Start \`npm --prefix desktop run qa\` first.`);

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r, j) => ((ws.onopen = r), (ws.onerror = j)));

let next = 0;
const waiting = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) {
    waiting.get(m.id)(m);
    waiting.delete(m.id);
  }
};
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    const id = ++next;
    waiting.set(id, (m) => (m.error ? reject(new Error(JSON.stringify(m.error))) : resolve(m.result)));
    ws.send(JSON.stringify({ id, method, params }));
  });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

try {
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: false });
  for (const lang of langs) {
    const dir = path.join(outRoot, lang);
    fs.mkdirSync(dir, { recursive: true });
    await send('Runtime.evaluate', {
      expression: `(() => {
        const p = JSON.parse(localStorage.getItem('lb:prefs') || '{}');
        p.language = ${JSON.stringify(lang)};
        localStorage.setItem('lb:prefs', JSON.stringify(p));
        window.dispatchEvent(new CustomEvent('lb:prefs', { detail: { key: 'language', value: ${JSON.stringify(lang)} } }));
      })()`,
    });
    await sleep(600);

    for (const [slide, scheme] of [['1-budget', 'light'], ['6-accounts-dark', 'dark']]) {
      await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] });
      await sleep(350);
      const { data } = await send('Page.captureScreenshot', { format: 'png' });
      const outPath = path.resolve(dir, `${slide}.png`);
      fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
      console.log(`OK desktop ${lang}/${slide}.png`);
    }
  }
} finally {
  await send('Emulation.clearDeviceMetricsOverride').catch(() => {});
  ws.close();
}
