#!/usr/bin/env node
/**
 * Store graphics for every language, from the captures in raw/ (see README.md).
 *
 *   - App Store: iPhone 6.9", iPhone Duo (outer, inner landscape, inner portrait), iPad 13" (portrait
 *     and landscape), and the event and promotion banners
 *   - Google Play: phone, 7-inch and 10-inch tablet, foldable, Chromebook, and the feature graphic
 *   - Microsoft Store: the desktop window, without words (its rules keep those in the caption field)
 *
 * A set is one picture cut into slides: a ribbon runs behind the devices from one slide to the next,
 * and the tone goes violet, light, light, dark, light, violet. Inside a set the headline keeps one
 * size and one place, the largest at which every headline of that language fits its line, so nothing
 * jumps as the store scrolls. Devices run off the bottom edge just above the app's floating button.
 *
 *   node scripts/screenshots/compose.mjs --device ios-iphone-69 --langs en,ar
 *   node scripts/screenshots/compose.mjs --device all --langs all [--raw <dir>] [--out <dir>] [--tabs 4]
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { CAPTIONS, LANGUAGES } from './captions.mjs';
import { launchChrome } from './chrome.mjs';
import { deviceSvg } from './frames.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '../..');
const sharp = createRequire(import.meta.url)(path.join(REPO, 'desktop/node_modules/sharp'));

// ---------- What each store takes ----------

const APPLE = ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'];
const PLAY = ['1-bank-messages', '2-budget', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'];

// Sizes in points of each device's own screen; `points` is that screen's width.
const IPHONE = { points: 440, radius: 62, border: 7.5, rim: 6, island: { w: 125, h: 37, y: 14 }, buttons: [{ side: 'left', from: 168, size: 34 }, { side: 'left', from: 236, size: 64 }, { side: 'left', from: 314, size: 64 }, { side: 'right', from: 262, size: 102 }] };
const DUO_OUTER = { points: 466, radius: [8, 59, 59, 8], border: 7, rim: 6 };
const DUO_INNER = { points: 951, radius: 55, border: 8, rim: 6 };
const DUO_INNER_TALL = { ...DUO_INNER, points: 669 };
const IPAD = { points: 1032, radius: 30, border: 23, rim: 6 };
const IPAD_WIDE = { ...IPAD, points: 1376 };
const slab = (points, radius) => ({ points, radius, border: 6, rim: 3.5, metal: 'graphite' });

/**
 * `top` is where the device's screen starts and `screen` how wide it is, both in canvas pixels; what
 * doesn't fit runs off the bottom. `status` is the height of an Android status bar in raw pixels,
 * which is drawn again (the simulator's shows a debug icon and "3G").
 */
export const DEVICES = {
  'ios-iphone-69': { width: 1320, height: 2868, top: 742, screen: 1168, sub: 47, frame: IPHONE, slides: APPLE },
  'ios-iphone-63': { width: 1206, height: 2622, top: 678, screen: 1067, sub: 43, frame: IPHONE, raw: 'ios-iphone-69', slides: APPLE },
  'ios-iphone-duo-outer': { width: 1398, height: 2034, top: 552, screen: 1214, sub: 44, frame: DUO_OUTER, slides: APPLE },
  'ios-iphone-duo-inner': { width: 2007, height: 2853, top: 700, screen: 1790, sub: 56, frame: DUO_INNER_TALL, slides: APPLE },
  'ios-iphone-duo-inner-landscape': { width: 2853, height: 2007, top: 506, screen: 2540, sub: 48, frame: DUO_INNER, slides: APPLE },
  'ios-ipad-13': { width: 2064, height: 2752, top: 712, screen: 1740, sub: 58, frame: IPAD, slides: APPLE },
  'ios-ipad-13-landscape': { width: 2752, height: 2064, top: 536, screen: 2320, sub: 48, frame: IPAD_WIDE, slides: APPLE },
  'android-phone': { width: 1440, height: 2560, top: 524, screen: 1206, sub: 41, frame: slab(411, 34), status: 112, slides: PLAY },
  'android-tablet-7': { width: 1440, height: 2560, top: 524, screen: 1190, sub: 41, frame: slab(800, 24), status: 84, slides: PLAY },
  'android-tablet-10': { width: 2560, height: 1440, top: 306, screen: 1890, sub: 32, frame: slab(1280, 24), status: 88, slides: PLAY },
  'android-fold': { width: 1812, height: 2176, top: 470, screen: 1500, sub: 42, frame: slab(775, 34), status: 104, slides: PLAY },
  'android-chromebook': { width: 2560, height: 1440, top: 306, screen: 1890, sub: 32, frame: slab(1280, 24), status: 88, raw: 'android-tablet-10', slides: PLAY },
  'microsoft-store': { width: 3840, height: 2160, kind: 'window', slides: APPLE },
  'play-feature': { width: 1024, height: 500, kind: 'banner', words: 'feature', phone: 'android-phone', shots: ['2-budget', '4-accounts-dark'], slides: ['feature-graphic-1024x500'] },
  'appstore-event-card': { width: 1920, height: 1080, kind: 'banner', words: 'appStoreEvent', phone: 'ios-iphone-69', shots: ['1-budget', '4-accounts-dark'], slides: ['event-card-1920x1080'] },
  'appstore-event-detail': { width: 1080, height: 1920, kind: 'banner', words: 'appStoreEvent', phone: 'ios-iphone-69', shots: ['1-budget'], slides: ['event-detail-1080x1920'] },
  'appstore-promo-wide': { width: 2400, height: 1200, kind: 'banner', words: 'appStoreEvent', phone: 'ios-iphone-69', shots: ['1-budget', '4-accounts-dark'], slides: ['promo-wide-2400x1200'] },
};

// ---------- Tones, type and the ribbon ----------

// Violet, amber and ink are the logo's and the website's (web/public/styles.css).
const TONES = {
  violet: {
    base: ['#7d5cf2', '#6440de', '#4a29b8'], glow: 'rgba(190,168,255,.55)', title: '#ffffff', accent: '#ffcb45', sub: 'rgba(255,255,255,.86)',
    ribbon: ['#8f71fa', '#6f4be8'], ribbon2: ['#5a34cf', '#4322ad'], shadow: 'rgba(24,8,82,.55)',
  },
  light: {
    base: ['#f6f2ff', '#ebe4ff', '#dcd1fd'], glow: 'rgba(255,255,255,.80)', title: '#1b1730', accent: '#5b38d6', sub: '#544e6c',
    ribbon: ['#e7deff', '#d6cafd'], ribbon2: ['#d9cdfe', '#c9b9fb'], shadow: 'rgba(50,28,130,.34)',
  },
  dark: {
    base: ['#1d1838', '#130f26', '#0d0a1b'], glow: 'rgba(124,92,240,.34)', title: '#ffffff', accent: '#b7a6ff', sub: 'rgba(231,226,252,.80)',
    ribbon: ['#32276b', '#1f1846'], ribbon2: ['#251d50', '#151030'], shadow: 'rgba(0,0,0,.70)',
  },
};
const toneOf = (index, dark) => (dark ? 'dark' : index === 0 || index === 5 ? 'violet' : 'light');

const FRAUNCES = pathToFileURL(path.join(REPO, 'web/public/fonts/fraunces.woff2')).href;
/** Fraunces is the website's headline face; it has no Polish, Turkish or Cyrillic letters. */
function typeFor(lang) {
  const sans = '"Avenir Next", "Segoe UI", system-ui, sans-serif';
  switch (lang) {
    case 'ar': return { head: 'system-ui, "Segoe UI", "Geeza Pro", sans-serif', body: 'system-ui, "Segoe UI", "Geeza Pro", sans-serif', weight: 700, line: 1.32, track: '0', scale: 0.96 };
    case 'ja': return { head: '"Hiragino Sans", "Yu Gothic UI", sans-serif', body: '"Hiragino Sans", "Yu Gothic UI", sans-serif', weight: 700, line: 1.28, track: '0', scale: 0.88 };
    case 'ko': return { head: '"Apple SD Gothic Neo", "Malgun Gothic", sans-serif', body: '"Apple SD Gothic Neo", "Malgun Gothic", sans-serif', weight: 800, line: 1.24, track: '-.02em', scale: 0.95 };
    case 'zh-Hant': return { head: '"PingFang TC", "Microsoft JhengHei", sans-serif', body: '"PingFang TC", "Microsoft JhengHei", sans-serif', weight: 600, line: 1.26, track: '0', scale: 0.92 };
    case 'zh-Hans': return { head: '"PingFang SC", "Microsoft YaHei", sans-serif', body: '"PingFang SC", "Microsoft YaHei", sans-serif', weight: 600, line: 1.26, track: '0', scale: 0.92 };
    case 'pl': case 'tr': case 'ru': return { head: '"PT Serif", Georgia, serif', body: sans, weight: 700, line: 1.13, track: '-.012em', scale: 0.96 };
    default: return { head: 'Fraunces, Georgia, serif', body: sans, weight: 640, line: 1.08, track: '-.014em', scale: 1.05 };
  }
}

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const headline = (raw) => raw.split('\n').map((l) => `<span class="line">${esc(l).replace(/\[\[(.+?)\]\]/g, '<em>$1</em>')}</span>`).join('');

/** The ribbon behind a set, `count` slides wide; `index` picks the part this slide shows. */
function backdrop({ width: W, height: H, index, count, tone, rtl, id = 'bg' }) {
  const t = TONES[tone];
  const wide = W > H;
  // Heights where the ribbons cross from one slide to the next, as parts of the canvas.
  const a = [0.36, 0.12, 0.40, 0.14, 0.38, 0.12, 0.36];
  const b = [0.88, 0.62, 0.92, 0.64, 0.90, 0.62, 0.88];
  const path = (ys) => {
    let d = `M ${-W} ${ys[0] * H}`;
    const at = (i) => ys[((i % ys.length) + ys.length) % ys.length] * H;
    for (let i = -1; i <= count; i++) d += ` C ${(i + 0.5) * W} ${at(i)} ${(i + 0.5) * W} ${at(i + 1)} ${(i + 1) * W} ${at(i + 1)}`;
    return d;
  };
  const thick = (wide ? 0.42 : 0.22) * H;
  const flip = rtl ? `translate(${W} 0) scale(-1 1)` : '';
  return `<svg class="bg" xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">
    <defs>
      <linearGradient id="${id}-base" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${t.base[0]}"/><stop offset=".5" stop-color="${t.base[1]}"/><stop offset="1" stop-color="${t.base[2]}"/></linearGradient>
      <linearGradient id="${id}-r1" gradientUnits="userSpaceOnUse" x1="0" y1="${0.2 * H}" x2="0" y2="${H}"><stop offset="0" stop-color="${t.ribbon[0]}"/><stop offset="1" stop-color="${t.ribbon[1]}"/></linearGradient>
      <linearGradient id="${id}-r2" gradientUnits="userSpaceOnUse" x1="0" y1="${0.4 * H}" x2="0" y2="${H}"><stop offset="0" stop-color="${t.ribbon2[0]}"/><stop offset="1" stop-color="${t.ribbon2[1]}"/></linearGradient>
      <radialGradient id="${id}-glow" cx=".5" cy="0" r=".9" gradientTransform="translate(0 0) scale(1 ${wide ? 0.9 : 0.5})"><stop offset="0" stop-color="${t.glow}"/><stop offset="1" stop-color="${t.glow}" stop-opacity="0"/></radialGradient>
    </defs>
    <rect width="${W}" height="${H}" fill="url(#${id}-base)"/>
    <g transform="${flip}"><g transform="translate(${-index * W} 0)" fill="none" stroke-width="${thick}">
      <path d="${path(b)}" stroke="url(#${id}-r2)"/>
      <path d="${path(a)}" stroke="url(#${id}-r1)"/>
    </g></g>
    <rect width="${W}" height="${H}" fill="url(#${id}-glow)"/>
  </svg>`;
}

const css = ({ W, H, type, tone }) => `
  @font-face { font-family: Fraunces; src: url(${FRAUNCES}); font-weight: 100 900; }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body { width: ${W}px; height: ${H}px; overflow: hidden; -webkit-font-smoothing: antialiased; }
  .bg, .device { position: absolute; inset: 0; display: block; }
  .copy { position: absolute; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; }
  h1 { font-family: ${type.head}; font-weight: ${type.weight}; line-height: ${type.line}; letter-spacing: ${type.track};
       font-variation-settings: ${type.head.startsWith('Fraunces') ? '"opsz" 144, "SOFT" 0, "WONK" 0' : 'normal'}; color: ${TONES[tone].title}; }
  h1 .line { display: block; white-space: nowrap; }
  h1 em { font-style: normal; color: ${TONES[tone].accent}; }
  p { font-family: ${type.body}; font-weight: 500; line-height: 1.38; text-wrap: balance; color: ${TONES[tone].sub}; }
  .device { filter: drop-shadow(0 ${W * 0.004}px ${W * 0.008}px ${TONES[tone].shadow}) drop-shadow(0 ${W * 0.024}px ${W * 0.045}px ${TONES[tone].shadow}); }`;

const page = ({ W, H, lang, type, tone, body, extra = '' }) => `<!doctype html><html lang="${lang}" dir="${CAPTIONS[lang].dir}"><head><meta charset="utf-8"><style>${css({ W, H, type, tone })}${extra}</style></head><body>${body}</body></html>`;

// ---------- Captures ----------

/** Android's status bar, drawn the way a phone on a desk shows it: the time, Wi-Fi, signal and battery. */
function androidStatus({ x, y, w, k, rtl, dark, inset }) {
  const ink = dark ? '#ffffff' : '#1b1b1f';
  const s = k; // canvas pixels per point
  const mid = y + 25 * s;
  const at = (fromEnd) => (rtl ? x + inset * s + fromEnd * s : x + w - inset * s - fromEnd * s);
  const g = (cx, body) => `<g transform="translate(${cx} ${mid}) scale(${s})">${body}</g>`;
  return `<text x="${rtl ? x + w - inset * s : x + inset * s}" y="${mid + 5 * s}" text-anchor="${rtl ? 'end' : 'start'}" direction="ltr" font-family="Roboto, 'Helvetica Neue', Arial, sans-serif" font-weight="600" font-size="${14.5 * s}" fill="${ink}">9:41</text>`
    + g(at(5), `<rect x="-5" y="-6.4" width="9" height="13.4" rx="1.8" fill="${ink}"/><rect x="-2.6" y="-8" width="4.2" height="2.4" rx="1" fill="${ink}"/>`)
    + g(at(22), `<path d="M -7 7 L 7 7 L 7 -7 Z" fill="${ink}" stroke="${ink}" stroke-width="1" stroke-linejoin="round"/>`)
    + g(at(42), `<path d="M 0 7 L 9.4 -4.2 A 14.6 14.6 0 0 0 -9.4 -4.2 Z" fill="${ink}" stroke="${ink}" stroke-width="1" stroke-linejoin="round"/>`);
}

/** The capture at the exact size it is shown, so the browser never scales it. */
async function sized(file, width, { status } = {}) {
  const meta = await sharp(file).metadata();
  const height = Math.round((meta.height * width) / meta.width);
  let image = sharp(file).removeAlpha();
  let ground = null;
  if (status) {
    // The colour just below the status bar, at the corner: the page's own background.
    const { data } = await sharp(file).removeAlpha().extract({ left: 4, top: status + 4, width: 1, height: 1 }).raw().toBuffer({ resolveWithObject: true });
    ground = { r: data[0], g: data[1], b: data[2] };
    image = image.composite([{ input: { create: { width: meta.width, height: status, channels: 3, background: ground } }, left: 0, top: 0 }]);
    image = sharp(await image.png().toBuffer());
  }
  const png = await image.resize(width, height, { kernel: 'lanczos3', fit: 'fill' }).png({ compressionLevel: 3 }).toBuffer();
  return { uri: `data:image/png;base64,${png.toString('base64')}`, height, raw: meta, dark: ground ? ground.r < 90 : false };
}

// ---------- Slides ----------

/** The largest headline every slide of this language fits, and how many lines the subtitle takes. */
async function measure(tab, { lang, slides, room, bandHeight, cap, sub }) {
  const type = typeFor(lang);
  const html = page({ W: 4000, H: 4000, lang, type, tone: 'light', body: slides.map((s) => `<h1 style="font-size:100px;width:max-content">${headline(s.headline)}</h1><p style="font-size:${sub}px;width:${room}px">${esc(s.subtitle)}</p>`).join('') });
  await tab.size(4000, 4000);
  await openHtml(tab, html);
  const m = await tab.evaluate(`({ widest: Math.max(...[...document.querySelectorAll('h1')].map((e) => e.getBoundingClientRect().width)), tall: Math.max(...[...document.querySelectorAll('p')].map((e) => e.getBoundingClientRect().height)) })`);
  const lines = Math.max(...slides.map((s) => s.headline.split('\n').length));
  const gap = sub * 0.62;
  const byHeight = (bandHeight - m.tall - gap) / (lines * type.line);
  return { size: Math.floor(Math.min(cap * type.scale, (room / m.widest) * 100, byHeight)), gap, subHeight: m.tall, lines };
}

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-compose-'));
let pageNumber = 0;
async function openHtml(tab, html) {
  const file = path.join(work, `${++pageNumber}.html`);
  fs.writeFileSync(file, html);
  await tab.open(pathToFileURL(file).href);
  fs.rmSync(file);
}

async function shoot(tab, { W, H, html, out }) {
  await tab.size(W, H);
  await openHtml(tab, html);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  // 24-bit, no alpha: both Apple and Google refuse a transparent channel.
  await sharp(await tab.shot()).flatten({ background: '#ffffff' }).removeAlpha().png({ compressionLevel: 9 }).toFile(out);
}

async function deviceSet(tab, { device, spec, lang, rawRoot, outRoot, only }) {
  const cap = CAPTIONS[lang];
  const rtl = cap.dir === 'rtl';
  const type = typeFor(lang);
  const { width: W, height: H, top, screen, sub, frame } = spec;
  const k = screen / frame.points;
  const wide = W > H;
  const edge = top - (frame.border + frame.rim) * k; // where the device begins
  const room = Math.round(W * (wide ? 0.8 : 0.9));
  const fit = await measure(tab, { lang, slides: spec.slides.map((s) => cap.slides[s]), room, bandHeight: edge * 0.78, cap: wide ? W * 0.044 : W * 0.098, sub });
  const done = [];
  for (const [index, slide] of spec.slides.entries()) {
    if (only && !only.has(slide)) continue;
    const rawPath = path.join(rawRoot, spec.raw ?? device, lang, `${slide}.png`);
    if (!fs.existsSync(rawPath)) { console.log(`-- no capture: ${rawPath}`); continue; }
    const caption = cap.slides[slide];
    const tone = toneOf(index, caption.dark);
    const shot = await sized(rawPath, screen, { status: spec.status });
    const box = { x: Math.round((W - screen) / 2), y: top, w: screen, h: shot.height };
    const overlay = spec.status ? androidStatus({ ...box, k, rtl, dark: shot.dark, inset: Math.max(20, frame.radius * 0.62) }) : '';
    const html = page({
      W, H, lang, type, tone,
      extra: `.copy{left:${(W - room) / 2}px;width:${room}px;top:0;height:${edge}px;padding-top:${edge * 0.045}px} h1{font-size:${fit.size}px} p{font-size:${sub}px;margin-top:${fit.gap}px;height:${fit.subHeight}px}`,
      body: backdrop({ width: W, height: H, index, count: spec.slides.length, tone, rtl })
        + deviceSvg({ canvas: spec, screen: box, px: k, frame, image: shot.uri, overlay })
        + `<div class="copy"><h1>${headline(caption.headline)}</h1><p>${esc(caption.subtitle)}</p></div>`,
    });
    const out = path.join(outRoot, device, lang, `${slide}.png`);
    await shoot(tab, { W, H, html, out });
    done.push(out);
  }
  return done;
}

/**
 * The desktop window on the brand's backdrop. The Microsoft Store wants no words on its pictures and
 * has a caption field of its own (200 characters) for each: captions.txt holds what to paste.
 */
async function windowSet(tab, { device, spec, lang, rawRoot, outRoot, only }) {
  const { width: W, height: H } = spec;
  const done = [];
  for (const [index, slide] of spec.slides.entries()) {
    if (only && !only.has(slide)) continue;
    const rawPath = path.join(rawRoot, device, lang, `${slide}.png`);
    if (!fs.existsSync(rawPath)) { console.log(`-- no capture: ${rawPath}`); continue; }
    const tone = toneOf(index, slide.endsWith('-dark'));
    const { width, height } = await sharp(rawPath).metadata();
    const uri = `data:image/png;base64,${fs.readFileSync(rawPath).toString('base64')}`;
    const html = page({
      W, H, lang, type: typeFor(lang), tone,
      // Windows 11 rounds a window by 8 px and outlines it in a hairline; the capture is at 225%.
      extra: `.window{position:absolute;left:${(W - width) / 2}px;top:${(H - height) / 2}px;width:${width}px;height:${height}px;border-radius:18px;background:url(${uri}) 0 0/100% 100%;`
        + `box-shadow:0 0 0 2px ${tone === 'dark' ? 'rgba(255,255,255,.16)' : 'rgba(30,18,80,.20)'},0 14px 34px ${TONES[tone].shadow},0 70px 150px ${TONES[tone].shadow}}`,
      body: `${backdrop({ width: W, height: H, index, count: spec.slides.length, tone, rtl: CAPTIONS[lang].dir === 'rtl' })}<div class="window"></div>`,
    });
    const out = path.join(outRoot, device, lang, `${slide}.png`);
    await shoot(tab, { W, H, html, out });
    done.push(out);
  }
  const between = /^(ja|zh)/.test(lang) ? '' : ' ';
  const words = spec.slides.map((slide) => {
    const { headline: lines, subtitle } = CAPTIONS[lang].slides[slide];
    return `${slide}.png\n${lines.replace(/\[\[|\]\]/g, '').split('\n').join(between)}\n${subtitle}\n`;
  });
  fs.writeFileSync(path.join(outRoot, device, lang, 'captions.txt'), words.join('\n'));
  return done;
}

/** A banner: the words on the reading side and one or two phones running off the bottom edge. */
async function banner(tab, { device, spec, lang, rawRoot, outRoot }) {
  const { width: W, height: H } = spec;
  const words = CAPTIONS[lang][spec.words];
  const rtl = CAPTIONS[lang].dir === 'rtl';
  const type = typeFor(lang);
  const tall = H > W;
  const phone = DEVICES[spec.phone];
  const margin = Math.round(W * (tall ? 0.075 : 0.06));
  const screen = Math.round(tall ? W * 0.80 : W * 0.185);
  const k = screen / phone.frame.points;
  const edge = (phone.frame.border + phone.frame.rim) * k;
  const gap = Math.round(W * 0.018);
  const tops = tall ? [H * 0.36] : [H * 0.20, H * 0.10];
  const phones = [];
  for (const [i, shot] of spec.shots.entries()) {
    const rawPath = path.join(rawRoot, spec.phone, lang, `${shot}.png`);
    if (!fs.existsSync(rawPath)) { console.log(`-- no capture: ${rawPath}`); return []; }
    const image = await sized(rawPath, screen, { status: phone.status });
    // Counted from the far side: the last phone stands at the margin.
    const back = spec.shots.length - 1 - i;
    const fromEnd = margin + edge + back * (screen + 2 * edge + gap);
    const x = Math.round(tall ? (W - screen) / 2 : rtl ? fromEnd : W - fromEnd - screen);
    const box = { x, y: Math.round(tops[i]), w: screen, h: image.height };
    const overlay = phone.status ? androidStatus({ ...box, k, rtl, dark: image.dark, inset: Math.max(20, phone.frame.radius * 0.62) }) : '';
    phones.push(deviceSvg({ canvas: spec, screen: box, px: k, frame: phone.frame, image: image.uri, overlay, id: `p${i}` }));
  }
  const taken = tall ? 0 : margin + spec.shots.length * (screen + 2 * edge) + (spec.shots.length - 1) * gap;
  const room = Math.round(tall ? W - 2 * margin : W - taken - margin - W * 0.05);
  const sub = Math.round(tall ? W * 0.036 : W * 0.0205);
  const badge = words.badge ? `<span class="badge">${esc(words.badge)}</span>` : '';
  const fit = await measure(tab, { lang, slides: [words], room, bandHeight: tall ? H * 0.24 : H * 0.6, cap: tall ? W * 0.094 : W * 0.064, sub });
  const out = path.join(outRoot, device, lang, `${spec.slides[0]}.png`);
  await shoot(tab, {
    W, H, out,
    html: page({
      W, H, lang, type, tone: 'violet',
      extra: `.copy{${tall ? `left:${margin}px;top:0;height:${tops[0] - edge}px` : `inset-inline-start:${margin}px;top:0;height:${H}px;align-items:flex-start;text-align:start`};width:${room}px}`
        + ` h1{font-size:${fit.size}px} p{font-size:${sub}px;margin-top:${fit.gap}px}`
        + ` .badge{font-family:${type.body};font-weight:700;font-size:${sub * 0.72}px;letter-spacing:${['ar', 'ja', 'ko', 'zh-Hant', 'zh-Hans'].includes(lang) ? '.02em' : '.1em'};color:#fff;background:rgba(255,255,255,.16);border-radius:99px;padding:${sub * 0.36}px ${sub * 0.8}px;margin-bottom:${sub * 0.9}px}`,
      body: `${backdrop({ width: W, height: H, index: 0, count: 1, tone: 'violet', rtl })}${phones.join('')}<div class="copy">${badge}<h1>${headline(words.headline)}</h1><p>${esc(words.subtitle)}</p></div>`,
    }),
  });
  return [out];
}

export async function renderSet(tab, options) {
  const spec = DEVICES[options.device];
  if (!spec) throw new Error(`Unknown device: ${options.device}. Available: ${Object.keys(DEVICES).join(', ')}`);
  const draw = { window: windowSet, banner }[spec.kind] ?? deviceSet;
  return draw(tab, { ...options, spec });
}

// ---------- Command line ----------

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const getArg = (flag, fallback) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : fallback);
  const devices = getArg('--device', 'all') === 'all' ? Object.keys(DEVICES) : getArg('--device').split(',');
  const langs = getArg('--langs', 'all') === 'all' ? LANGUAGES : getArg('--langs').split(',');
  const rawRoot = path.resolve(getArg('--raw', path.join(HERE, 'raw')));
  const outRoot = path.resolve(getArg('--out', path.join(REPO, 'docs/store-graphics')));
  const only = getArg('--only') ? new Set(getArg('--only').split(',')) : null;
  const jobs = devices.flatMap((device) => langs.map((lang) => ({ device, lang, rawRoot, outRoot, only })));
  const chrome = await launchChrome();
  let rendered = 0;
  try {
    await Promise.all(Array.from({ length: Math.min(Number(getArg('--tabs', '4')), jobs.length) }, async () => {
      const tab = await chrome.newTab();
      for (let job = jobs.shift(); job; job = jobs.shift()) {
        const files = await renderSet(tab, job);
        rendered += files.length;
        console.log(`OK ${job.device} ${job.lang}: ${files.length}`);
      }
    }));
  } finally {
    await chrome.close();
    fs.rmSync(work, { recursive: true, force: true });
  }
  console.log(`Rendered ${rendered} graphics.`);
}
