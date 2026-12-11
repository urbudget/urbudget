#!/usr/bin/env node
/**
 * Multi-device localized marketing screenshot compositor for UrBudget.
 *
 * Renders store-ready, symmetrical, opaque 24-bit RGB graphics across:
 *   - Google Play Phone (1440x2560)
 *   - Google Play 7-inch Tablet (1200x1920)
 *   - Google Play 10-inch Tablet (2560x1600 landscape)
 *   - Google Play Foldable / Galaxy Z Fold / Pixel Fold (1812x2176)
 *   - Google Play Chromebook / Desktop (1920x1080)
 *   - Google Play Feature Graphic (1024x500)
 *   - Apple App Store iPhone 6.9" (1320x2868)
 *   - Apple App Store iPhone Duo Outer (1398x2034) & Inner (2007x2853 / 2853x2007)
 *   - Apple App Store iPad Pro 13" (2064x2752 portrait or 2752x2064 landscape)
 *
 * Uses local Chrome/Edge headless for pixel-accurate font shaping across all 13 scripts
 * (Latin, Arabic RTL, Japanese, Korean, Traditional Chinese, Cyrillic, Polish, Turkish).
 *
 * Usage:
 *   node scripts/screenshots/compose.mjs --device android-phone --langs en,ar,es
 *   node scripts/screenshots/compose.mjs --device play-feature --langs all
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { CAPTIONS, LANGUAGES } from './captions.mjs';

// Exact app canvas colors from android/.../ui/Theme.kt (LightUr.bg / DarkUr.bg)
const APP_BG_LIGHT = { r: 242, g: 242, b: 247, alpha: 1 }; // #F2F2F7
const APP_BG_DARK = { r: 12, g: 14, b: 24, alpha: 1 };     // #0C0E18

export const DEVICES = {
  'android-phone': {
    label: 'Google Play Phone',
    width: 1440,
    height: 2560,
    layout: 'portrait',
    radius: 78,
    bezel: 18,
    // Status bar icons occupy y=14..47; header buttons begin at y=92.
    // Cropping 64 and restoring 64 of exact app background erases the status bar cleanly
    // while keeping 100% of every top circular icon button intact and symmetrical.
    cropTop: 64,
    padTop: 64,
    slides: ['1-bank-messages', '2-budget', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'android-tablet-7': {
    label: 'Google Play 7-inch Tablet',
    width: 1200,
    height: 1920,
    layout: 'portrait',
    radius: 56,
    bezel: 18,
    // Status bar icons occupy y=7..26; header buttons begin at y=53.
    cropTop: 36,
    padTop: 36,
    slides: ['1-bank-messages', '2-budget', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'android-tablet-10': {
    label: 'Google Play 10-inch Tablet',
    width: 2560,
    height: 1600,
    layout: 'landscape',
    radius: 54,
    bezel: 22,
    // Status bar icons occupy y=11..36; header buttons begin at y=70.
    cropTop: 48,
    padTop: 48,
    slides: ['1-bank-messages', '2-budget', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'android-fold': {
    label: 'Google Play Foldable (Z Fold / Pixel Fold)',
    width: 1812,
    height: 2176,
    layout: 'square-fold',
    radius: 62,
    bezel: 20,
    // Status bar icons occupy y=12..41; header buttons begin at y=82.
    cropTop: 54,
    padTop: 54,
    slides: ['1-bank-messages', '2-budget', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'android-chromebook': {
    label: 'Google Play Chromebook / Desktop',
    width: 1920,
    height: 1080,
    layout: 'landscape',
    radius: 26,
    bezel: 14,
    cropTop: 0,
    padTop: 0,
    slides: ['2-budget', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'play-feature': {
    label: 'Google Play Feature Graphic',
    width: 1024,
    height: 500,
    layout: 'feature',
    radius: 38,
    bezel: 9,
    cropTop: 64,
    padTop: 48,
    slides: ['feature-graphic-1024x500'],
  },
  'ios-iphone-69': {
    label: 'App Store iPhone 6.9"',
    width: 1320,
    height: 2868,
    layout: 'portrait',
    radius: 90,
    bezel: 18,
    cropTop: 0,
    padTop: 0,
    slides: ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'ios-iphone-duo-outer': {
    label: 'App Store iPhone Duo (Outer Display)',
    width: 1398,
    height: 2034,
    layout: 'square-fold',
    radius: 74,
    bezel: 16,
    cropTop: 0,
    padTop: 0,
    slides: ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'ios-iphone-duo-inner': {
    label: 'App Store iPhone Duo (Inner Unfolded Portrait)',
    width: 2007,
    height: 2853,
    layout: 'square-fold',
    radius: 70,
    bezel: 20,
    cropTop: 0,
    padTop: 0,
    slides: ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'ios-iphone-duo-inner-landscape': {
    label: 'App Store iPhone Duo (Inner Unfolded Landscape)',
    width: 2853,
    height: 2007,
    layout: 'landscape',
    radius: 62,
    bezel: 20,
    cropTop: 0,
    padTop: 0,
    slides: ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'ios-ipad-13': {
    label: 'App Store iPad Pro 13"',
    width: 2064,
    height: 2752,
    layout: 'portrait',
    radius: 60,
    bezel: 22,
    cropTop: 0,
    padTop: 0,
    slides: ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'ios-ipad-13-landscape': {
    label: 'App Store iPad Pro 13" (Landscape)',
    width: 2752,
    height: 2064,
    layout: 'landscape',
    radius: 56,
    bezel: 22,
    cropTop: 0,
    padTop: 0,
    slides: ['1-budget', '2-bank-import', '3-track-spending', '4-accounts-dark', '5-reports', '6-scheduled'],
  },
  'appstore-event-card': {
    label: 'App Store In-App Event Card (16:9)',
    width: 1920,
    height: 1080,
    layout: 'banner-dual',
    radius: 54,
    bezel: 13,
    cropTop: 0,
    padTop: 0,
    slides: ['event-card-1920x1080'],
  },
  'appstore-event-detail': {
    label: 'App Store In-App Event Details Banner (9:16)',
    width: 1080,
    height: 1920,
    layout: 'banner-portrait',
    radius: 62,
    bezel: 15,
    cropTop: 0,
    padTop: 0,
    slides: ['event-detail-1080x1920'],
  },
  'appstore-promo-wide': {
    label: 'App Store Featuring & Promo Banner (2:1)',
    width: 2400,
    height: 1200,
    layout: 'banner-dual',
    radius: 58,
    bezel: 14,
    cropTop: 0,
    padTop: 0,
    slides: ['promo-wide-2400x1200'],
  },
};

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
  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error('Could not find Chrome or Edge. Set CHROME_PATH.');
}

function fontStackFor(lang) {
  switch (lang) {
    case 'ar':
      return {
        headline: '"Segoe UI", "Tahoma", "Noto Sans Arabic", "Geeza Pro", sans-serif',
        body: '"Segoe UI", "Tahoma", "Noto Sans Arabic", sans-serif',
      };
    case 'ja':
      return {
        headline: '"Yu Mincho", "Hiragino Mincho ProN", "Yu Gothic UI", "Meiryo", serif',
        body: '"Yu Gothic UI", "Hiragino Sans", "Meiryo", sans-serif',
      };
    case 'ko':
      return {
        headline: '"Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans KR", sans-serif',
        body: '"Malgun Gothic", "Apple SD Gothic Neo", sans-serif',
      };
    case 'zh-Hant':
      return {
        headline: '"Microsoft JhengHei", "PingFang TC", "Noto Sans TC", sans-serif',
        body: '"Microsoft JhengHei", "PingFang TC", sans-serif',
      };
    case 'zh-Hans':
      return {
        headline: '"Microsoft YaHei", "PingFang SC", "Noto Sans SC", sans-serif',
        body: '"Microsoft YaHei", "PingFang SC", sans-serif',
      };
    default:
      return {
        headline: 'Georgia, "Times New Roman", "Noto Serif", serif',
        body: '"Segoe UI", -apple-system, BlinkMacSystemFont, "Helvetica Neue", Arial, sans-serif',
      };
  }
}

function formatHeadline(raw) {
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return raw
    .split('\n')
    .map((line) =>
      esc(line).replace(/\[\[(.+?)\]\]/g, '<span class="accent">$1</span>')
    )
    .join('<br>');
}

function buildHtml({ lang, device, slideId, rawDataUri, secondaryDataUri = null }) {
  const cap = CAPTIONS[lang] ?? CAPTIONS.en;
  const spec = DEVICES[device];
  const isFeature = spec.layout === 'feature';
  const isBannerDual = spec.layout === 'banner-dual';
  const isBannerPortrait = spec.layout === 'banner-portrait';
  const slideMeta = isFeature
    ? cap.feature
    : (isBannerDual || isBannerPortrait)
      ? cap.appStoreEvent ?? cap.feature
      : cap.slides[slideId] ?? cap.slides['1-budget'];
  const dark = Boolean(slideMeta.dark);
  const fonts = fontStackFor(lang);
  const dir = cap.dir;
  const { width, height, radius, layout, bezel = 18 } = spec;

  const rimWidth = Math.max(2, Math.round(bezel * 0.18));
  const bezelPad = bezel - rimWidth;
  const bezelRadius = radius - rimWidth;
  const innerRadius = Math.max(12, radius - bezel);

  // Calm, perfectly symmetrical background glow + architectural grid (no tilted gimmicks)
  const bgCss = dark
    ? `background:
        radial-gradient(ellipse 72% 48% at 50% 18%, rgba(128, 94, 240, 0.30), transparent 68%),
        radial-gradient(ellipse 84% 52% at 50% 88%, rgba(86, 58, 196, 0.24), transparent 70%),
        linear-gradient(180deg, #0d0d1c 0%, #15142b 50%, #1b1838 100%);`
    : `background:
        radial-gradient(ellipse 76% 46% at 50% 16%, rgba(164, 134, 248, 0.28), transparent 68%),
        radial-gradient(ellipse 84% 50% at 50% 88%, rgba(176, 152, 248, 0.24), transparent 70%),
        linear-gradient(180deg, #fbfaff 0%, #f2edff 52%, #e9e2ff 100%);`;

  const gridColor = dark ? 'rgba(255,255,255,0.032)' : 'rgba(95,70,180,0.038)';
  const titleColor = dark ? '#ffffff' : '#161229';
  const accentColor = dark ? '#bea6ff' : '#5b36d6';
  const subColor = dark ? 'rgba(235, 232, 252, 0.88)' : '#484260';

  // Symmetrical precision chassis (uniform top-to-bottom subtle metallic sheen, zero lopsided chrome)
  const chassisGrad = dark
    ? 'linear-gradient(180deg, #4f5164 0%, #343645 50%, #262835 100%)'
    : 'linear-gradient(180deg, #3c3e4c 0%, #23252f 50%, #16171f 100%)';
  const shadow = dark
    ? '0 44px 110px rgba(0,0,0,0.78), 0 14px 36px rgba(0,0,0,0.52), 0 0 0 1px rgba(255,255,255,0.12)'
    : '0 44px 100px rgba(42, 26, 102, 0.24), 0 14px 32px rgba(42, 26, 102, 0.14), 0 0 0 1px rgba(255,255,255,0.50)';

  const isPortrait = layout === 'portrait' || layout === 'square-fold' || isBannerPortrait;
  const headlineSize = isFeature
    ? Math.round(height * 0.152)
    : isBannerDual
      ? Math.round(height * 0.074)
      : isBannerPortrait
        ? Math.round(width * 0.076)
        : layout === 'landscape'
          ? Math.round(height * 0.068)
          : Math.round(width * 0.078);
  const subSize = isFeature
    ? Math.round(height * 0.052)
    : isBannerDual
      ? Math.round(height * 0.036)
      : isBannerPortrait
        ? Math.round(width * 0.034)
        : layout === 'landscape'
          ? Math.round(height * 0.029)
          : Math.round(width * 0.031);
  const badgeSize = isBannerDual ? Math.round(height * 0.022) : Math.round(width * 0.024);
  const badgeHtml = (isBannerDual || isBannerPortrait) && slideMeta.badge
    ? `<div class="badge">${slideMeta.badge.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</div>`
    : '';

  const dualDevicesHtml = isBannerDual && secondaryDataUri
    ? `<div class="dual-wrap">
        <div class="chassis dual-phone">
          <div class="bezel">
            <div class="frame"><img src="${rawDataUri}" alt=""></div>
          </div>
        </div>
        <div class="chassis dual-phone dark-phone">
          <div class="bezel">
            <div class="frame dark-frame"><img src="${secondaryDataUri}" alt=""></div>
          </div>
        </div>
      </div>`
    : `<div class="device-wrap">
        <div class="chassis">
          <div class="bezel">
            <div class="frame">
              <img src="${rawDataUri}" alt="">
            </div>
          </div>
        </div>
      </div>`;

  return `<!doctype html>
<html lang="${lang}" dir="${dir}">
<head>
<meta charset="utf-8">
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${width}px;
    height: ${height}px;
    overflow: hidden;
    ${bgCss}
    position: relative;
    -webkit-font-smoothing: antialiased;
  }
  .grid {
    position: absolute;
    inset: 0;
    background-image:
      linear-gradient(to right, ${gridColor} 1px, transparent 1px),
      linear-gradient(to bottom, ${gridColor} 1px, transparent 1px);
    background-size: ${Math.round(Math.min(width, height) / 14)}px ${Math.round(Math.min(width, height) / 14)}px;
    background-position: center top;
  }
  .stage {
    position: relative;
    z-index: 2;
    width: 100%;
    height: 100%;
    display: flex;
    ${isFeature
      ? `flex-direction: row; align-items: center; justify-content: space-between; padding: 0 ${Math.round(width * 0.06)}px;`
      : isBannerDual
        ? `flex-direction: row; align-items: center; justify-content: space-between; padding: 0 ${Math.round(width * 0.055)}px; gap: ${Math.round(width * 0.04)}px;`
        : isPortrait
          ? `flex-direction: column; align-items: center; padding: ${Math.round(height * 0.048)}px ${Math.round(width * 0.065)}px ${Math.round(height * 0.036)}px;`
          : `flex-direction: column; align-items: center; padding: ${Math.round(height * 0.048)}px ${Math.round(width * 0.055)}px ${Math.round(height * 0.042)}px;`}
  }
  .copy {
    ${isFeature
      ? `width: 54%; text-align: ${dir === 'rtl' ? 'right' : 'left'};`
      : isBannerDual
        ? `width: 46%; text-align: ${dir === 'rtl' ? 'right' : 'left'};`
        : `width: 100%; text-align: center; margin-bottom: ${Math.round(height * 0.032)}px;`}
  }
  .badge {
    display: inline-block;
    margin-bottom: ${Math.round(badgeSize * 0.9)}px;
    padding: ${Math.round(badgeSize * 0.42)}px ${Math.round(badgeSize * 0.95)}px;
    border-radius: 999px;
    background: rgba(91, 54, 214, 0.11);
    border: 1px solid rgba(91, 54, 214, 0.22);
    color: ${accentColor};
    font-family: ${fonts.body};
    font-size: ${badgeSize}px;
    font-weight: 700;
    letter-spacing: ${lang === 'ar' || lang === 'ja' || lang === 'ko' || lang === 'zh-Hant' || lang === 'zh-Hans' ? '0.02em' : '0.1em'};
  }
  h1 {
    font-family: ${fonts.headline};
    font-size: ${headlineSize}px;
    font-weight: 800;
    line-height: ${lang === 'ar' ? 1.24 : lang === 'ja' || lang === 'ko' || lang === 'zh-Hant' || lang === 'zh-Hans' ? 1.22 : 1.08};
    letter-spacing: ${lang === 'ar' ? '0' : '-0.02em'};
    word-break: ${lang === 'ko' ? 'keep-all' : 'normal'};
    color: ${titleColor};
  }
  h1 .accent { color: ${accentColor}; }
  p.sub {
    margin-top: ${Math.round(subSize * 0.65)}px;
    font-family: ${fonts.body};
    font-size: ${subSize}px;
    font-weight: 400;
    line-height: 1.4;
    color: ${subColor};
  }
  .device-wrap {
    position: relative;
    ${isFeature
      ? `width: 40%; height: 92%; align-self: flex-end; transform: translateY(7%);`
      : `flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; width: 100%;`}
  }
  .dual-wrap {
    width: 50%;
    height: 86%;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: center;
    gap: ${Math.round(width * 0.022)}px;
  }
  .chassis {
    position: relative;
    ${isFeature
      ? `width: 100%; height: 100%; border-radius: ${radius}px ${radius}px 0 0; padding: ${rimWidth}px ${rimWidth}px 0 ${rimWidth}px;`
      : `max-width: 100%; max-height: 100%; height: 100%; border-radius: ${radius}px; padding: ${rimWidth}px; display: flex;`}
    background: ${chassisGrad};
    box-shadow: ${shadow};
  }
  .chassis.dual-phone {
    height: 100%;
    width: auto;
    border-radius: ${radius}px;
    padding: ${rimWidth}px;
    display: flex;
  }
  .chassis.dark-phone {
    background: linear-gradient(180deg, #4f5164 0%, #343645 50%, #262835 100%);
  }
  .bezel {
    position: relative;
    ${isFeature
      ? `width: 100%; height: 100%; border-radius: ${bezelRadius}px ${bezelRadius}px 0 0; padding: ${bezelPad}px ${bezelPad}px 0 ${bezelPad}px;`
      : `width: 100%; height: 100%; border-radius: ${bezelRadius}px; padding: ${bezelPad}px; display: flex;`}
    background: #0d0e14;
    box-shadow: inset 0 0 0 1px rgba(255,255,255,0.09);
  }
  .frame {
    position: relative;
    ${isFeature
      ? `width: 100%; height: 100%; border-radius: ${innerRadius}px ${innerRadius}px 0 0; overflow: hidden;`
      : `max-width: 100%; max-height: 100%; height: 100%; border-radius: ${innerRadius}px; overflow: hidden; display: flex;`}
    background: ${dark ? '#0c0e18' : '#f2f2f7'};
  }
  .frame.dark-frame { background: #0c0e18; }
  .frame img {
    display: block;
    ${isFeature
      ? `width: 100%; height: auto; object-fit: cover; object-position: top;`
      : `max-width: 100%; max-height: 100%; width: auto; height: 100%; object-fit: contain;`}
  }
</style>
</head>
<body>
  <div class="grid"></div>
  <div class="stage">
    <div class="copy">
      ${badgeHtml}
      <h1>${formatHeadline(slideMeta.headline)}</h1>
      <p class="sub">${slideMeta.subtitle.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</p>
    </div>
    ${dualDevicesHtml}
  </div>
</body>
</html>`;
}

let sharpModule = null;
let sharpChecked = false;
async function getSharp() {
  if (!sharpChecked) {
    sharpChecked = true;
    const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
    const pkgPath = path.resolve(here, '../../desktop/node_modules/sharp/package.json');
    if (fs.existsSync(pkgPath)) {
      try {
        const req = createRequire(import.meta.url);
        sharpModule = req(path.dirname(pkgPath));
      } catch {
        // ignore if unavailable
      }
    }
  }
  return sharpModule;
}

async function prepareRawDataUri(sharp, rawPath, { cropTop = 0, padTop = 0, dark = false }) {
  let rawBuf = fs.readFileSync(rawPath);
  let ext = path.extname(rawPath).toLowerCase() === '.webp' ? 'image/webp' : 'image/png';
  if (sharp && (cropTop > 0 || padTop > 0)) {
    const meta = await sharp(rawBuf).metadata();
    if (meta.width && meta.height && meta.height > cropTop + 200) {
      const cropped =
        cropTop > 0
          ? await sharp(rawBuf)
              .extract({ left: 0, top: cropTop, width: meta.width, height: meta.height - cropTop })
              .toBuffer()
          : rawBuf;
      if (padTop > 0) {
        rawBuf = await sharp(cropped)
          .extend({ top: padTop, bottom: 0, left: 0, right: 0, background: dark ? APP_BG_DARK : APP_BG_LIGHT })
          .png()
          .toBuffer();
      } else {
        rawBuf = await sharp(cropped).png().toBuffer();
      }
      ext = 'image/png';
    }
  }
  return `data:${ext};base64,${rawBuf.toString('base64')}`;
}

export async function renderFrame({ browser, lang, device, slideId, rawPath, secondaryPath = null, outPath }) {
  const spec = DEVICES[device];
  const cap = CAPTIONS[lang] ?? CAPTIONS.en;
  const isFeature = spec.layout === 'feature';
  const isBanner = spec.layout === 'banner-dual' || spec.layout === 'banner-portrait';
  const slideMeta = isFeature ? cap.feature : isBanner ? cap.appStoreEvent ?? cap.feature : cap.slides[slideId] ?? cap.slides['1-budget'];
  const dark = Boolean(slideMeta.dark);

  const sharp = await getSharp();
  // If a banner uses an Android raw fallback, cleanly erase Android status bar icons too
  const primaryIsAndroid = rawPath.includes('android-phone');
  const rawDataUri = await prepareRawDataUri(sharp, rawPath, {
    cropTop: spec.cropTop || (isBanner && primaryIsAndroid ? 64 : 0),
    padTop: spec.padTop || (isBanner && primaryIsAndroid ? 64 : 0),
    dark,
  });
  let secondaryDataUri = null;
  if (secondaryPath && fs.existsSync(secondaryPath)) {
    const secIsAndroid = secondaryPath.includes('android-phone');
    secondaryDataUri = await prepareRawDataUri(sharp, secondaryPath, {
      cropTop: secIsAndroid ? 64 : 0,
      padTop: secIsAndroid ? 64 : 0,
      dark: true,
    });
  }
  const html = buildHtml({ lang, device, slideId, rawDataUri, secondaryDataUri });

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'urbudget-shot-'));
  const htmlPath = path.join(tmpDir, 'slide.html');
  const profileDir = path.join(tmpDir, 'profile');
  fs.writeFileSync(htmlPath, html, 'utf8');
  fs.mkdirSync(path.dirname(outPath), { recursive: true });

  const fileUrl = `file:///${htmlPath.replace(/\\/g, '/')}`;
  try {
    execFileSync(
      browser,
      [
        '--headless=new',
        '--no-sandbox',
        '--disable-gpu',
        '--disable-crash-reporter',
        `--user-data-dir=${profileDir}`,
        '--hide-scrollbars',
        '--force-device-scale-factor=1',
        `--window-size=${spec.width},${spec.height}`,
        `--screenshot=${path.resolve(outPath)}`,
        fileUrl,
      ],
      { stdio: 'pipe', timeout: 30_000 }
    );
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
  if (!fs.existsSync(outPath) || fs.statSync(outPath).size === 0) {
    throw new Error(`Browser did not produce graphic at ${outPath}`);
  }
  // Flatten to opaque 24-bit RGB PNG (required by Apple App Store Connect / iPhone Duo and smaller for Play Store)
  if (sharp) {
    const bg = dark ? '#15142b' : '#f2edff';
    const buf = fs.readFileSync(outPath);
    const opaque = await sharp(buf).flatten({ background: bg }).png({ compressionLevel: 9 }).toBuffer();
    fs.writeFileSync(outPath, opaque);
  }
}

// CLI entrypoint
if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'))) {
  const args = process.argv.slice(2);
  const getArg = (flag, fallback) => {
    const i = args.indexOf(flag);
    return i >= 0 ? args[i + 1] : fallback;
  };
  const deviceArg = getArg('--device', 'play-feature');
  const langsArg = getArg('--langs', 'all');
  const rawRoot = getArg('--raw', 'scripts/screenshots/raw');
  const outRoot = getArg('--out', 'docs/store-graphics');
  const fallbackRaw = getArg('--fallback-raw', '');

  const devices = deviceArg === 'all' ? Object.keys(DEVICES) : deviceArg.split(',');
  const langs = langsArg === 'all' ? LANGUAGES : langsArg.split(',');
  const browser = findBrowser();

  let rendered = 0;
  for (const device of devices) {
    const spec = DEVICES[device];
    if (!spec) throw new Error(`Unknown device: ${device}. Available: ${Object.keys(DEVICES).join(', ')}`);
    for (const lang of langs) {
      for (const slideId of spec.slides) {
        const isAppStoreBanner = spec.layout === 'banner-dual' || spec.layout === 'banner-portrait';
        const candidates =
          device === 'play-feature'
            ? [
                path.join(rawRoot, 'android-phone', lang, '2-budget.png'),
                path.join(rawRoot, 'android-phone', lang, '1-budget.png'),
                path.join(rawRoot, device, lang, `${slideId}.png`),
                fallbackRaw || null,
              ].filter(Boolean)
            : isAppStoreBanner
              ? [
                  path.join(rawRoot, 'ios-iphone-69', lang, '1-budget.png'),
                  path.join(rawRoot, 'android-phone', lang, '2-budget.png'),
                  fallbackRaw || null,
                ].filter(Boolean)
              : [
                  path.join(rawRoot, device, lang, `${slideId}.png`),
                  fallbackRaw || null,
                ].filter(Boolean);
        const rawPath = candidates.find((p) => fs.existsSync(p));
        if (!rawPath) {
          continue;
        }
        const secondaryPath =
          spec.layout === 'banner-dual'
            ? [
                path.join(rawRoot, 'ios-iphone-69', lang, '4-accounts-dark.png'),
                path.join(rawRoot, 'android-phone', lang, '4-accounts-dark.png'),
              ].find((p) => fs.existsSync(p)) || null
            : null;
        const outPath = path.join(outRoot, device, lang, `${slideId}.png`);
        await renderFrame({ browser, lang, device, slideId, rawPath, secondaryPath, outPath });
        rendered++;
        console.log(`OK ${outPath}`);
      }
    }
  }
  console.log(`Rendered ${rendered} localized graphics.`);
}
