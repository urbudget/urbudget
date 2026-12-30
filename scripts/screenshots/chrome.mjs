/**
 * One headless Chrome for a whole run, driven over the DevTools protocol, with a few tabs working
 * side by side: text shaping and fonts are the browser's, and a page costs milliseconds, not a launch.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';

export function findBrowser() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
  ].filter(Boolean);
  const found = candidates.find((p) => fs.existsSync(p));
  if (!found) throw new Error('Could not find Chrome or Edge. Set CHROME_PATH.');
  return found;
}

export async function launchChrome({ args = [] } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-chrome-'));
  const child = spawn(findBrowser(), [
    '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${path.join(dir, 'profile')}`,
    '--hide-scrollbars', '--no-first-run', '--no-default-browser-check', '--disable-crash-reporter',
    '--disable-background-networking', '--allow-file-access-from-files', '--force-color-profile=srgb',
    ...args, 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  const endpoint = await new Promise((resolve, reject) => {
    let text = '';
    const timer = setTimeout(() => reject(new Error(`Chrome did not start:\n${text}`)), 20_000);
    child.stderr.on('data', (chunk) => {
      text += chunk;
      const m = text.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) { clearTimeout(timer); resolve(m[1]); }
    });
    child.on('exit', () => reject(new Error(`Chrome stopped:\n${text}`)));
  });
  const ws = new WebSocket(endpoint);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let next = 0;
  const waiting = new Map();
  const listeners = new Set();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id) {
      const w = waiting.get(m.id);
      waiting.delete(m.id);
      if (w) (m.error ? w.reject(new Error(m.error.message)) : w.resolve(m.result));
    } else for (const l of listeners) l(m);
  };
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++next;
    waiting.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });

  async function newTab() {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const call = (method, params) => send(method, params, sessionId);
    const once = (method) => new Promise((resolve) => {
      const l = (m) => { if (m.sessionId === sessionId && m.method === method) { listeners.delete(l); resolve(m.params); } };
      listeners.add(l);
    });
    await call('Page.enable');
    const evaluate = async (expression) => {
      const r = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    };
    return {
      call,
      evaluate,
      size: (width, height, deviceScaleFactor = 1) => call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false }),
      async open(url) {
        const loaded = once('Page.loadEventFired');
        await call('Page.navigate', { url });
        await loaded;
        await evaluate('document.fonts.ready.then(() => true)');
      },
      shot: async () => Buffer.from((await call('Page.captureScreenshot', { format: 'png' })).data, 'base64'),
    };
  }
  return {
    newTab,
    async close() {
      await send('Browser.close').catch(() => {});
      ws.close();
      if (child.exitCode === null) await Promise.race([new Promise((r) => child.on('exit', r)), new Promise((r) => setTimeout(r, 3000))]);
      child.kill('SIGKILL');
      fs.rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    },
  };
}
