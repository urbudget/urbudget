# Multi-Device Localized Screenshot & Banner Pipeline

Generates store-ready, symmetrical, opaque 24-bit RGB screenshots and promotional banners across all **14 languages**
(`en`, `ar`, `es`, `de`, `fr`, `pt-BR`, `ja`, `ko`, `it`, `tr`, `pl`, `ru`, `zh-Hant`, `zh-Hans`) and every Google Play & Apple App Store form factor:

| Store | Target ID | Resolution | Asset / Form Factor |
| :--- | :--- | :--- | :--- |
| Google Play | `android-phone` | 1440×2560 | Android Phone (6 slides, SMS-first order) |
| Google Play | `android-tablet-7` | 1200×1920 | 7-inch Android Tablet (6 slides) |
| Google Play | `android-tablet-10` | 2560×1600 | 10-inch Android Tablet landscape (6 slides) |
| Google Play | `android-fold` | 1812×2176 | Foldable — Galaxy Z Fold / Pixel Fold (6 slides) |
| Google Play | `android-chromebook` | 1920×1080 | Chromebook / Desktop 16:9 (5 slides) |
| Google Play | `play-feature` | 1024×500 | Localized Play Store Feature Graphic |
| App Store | `ios-iphone-69` | 1320×2868 | iPhone 6.9" — iPhone 16/17 Pro Max (6 slides) |
| App Store | `ios-iphone-duo-outer` | 1398×2034 | iPhone Duo — Folded Outer Cover Display (6 slides) |
| App Store | `ios-iphone-duo-inner` | 2007×2853 | iPhone Duo — Unfolded Inner Portrait, dual-pane Budget (6 slides) |
| App Store | `ios-iphone-duo-inner-landscape` | 2853×2007 | iPhone Duo — Unfolded Inner Landscape, dual-pane Budget (6 slides) |
| App Store | `ios-ipad-13` | 2064×2752 | iPad Pro 13" Portrait (6 slides) |
| App Store | `ios-ipad-13-landscape` | 2752×2064 | iPad Pro 13" Landscape, dual-pane Budget (6 slides) |
| App Store | `appstore-event-card` | 1920×1080 | App Store In-App Event Card (16:9 dual Light + Dark) |
| App Store | `appstore-event-detail` | 1080×1920 | App Store In-App Event Details Banner (9:16 portrait) |
| App Store | `appstore-promo-wide` | 2400×1200 | App Store Featuring / Custom Product Page / Social Promo (2:1) |

## Slide Order & Shared Showcase Story

Both Android and iOS draw from the exact same localized dataset ([showcase-data.mjs](showcase-data.mjs)): local currencies, native date/number formatting, realistic `$1,450`-scaled Unassigned balance, one warm amber underfunded `Coffee & Cafés` envelope, a localized `Guilt-Free Fun` envelope, collapsed `Scheduled · 6` atop Transactions with tasteful relatable memos, 7 dark-mode accounts, and a 6-month downward spending curve.

- **Android (Google Play):** `1-bank-messages` (top raw bank SMS expanded) → `2-budget` → `3-track-spending` → `4-accounts-dark` → `5-reports` → `6-scheduled`
- **iOS (App Store):** `1-budget` (dual-pane with amber `Coffee & Cafés` on Duo Inner & iPad Landscape) → `2-bank-import` (live auto-categorized CSV statement review) → `3-track-spending` → `4-accounts-dark` → `5-reports` → `6-scheduled`

## Quick Commands

### 1. macOS — Capture & Frame All iOS Screenshots + App Store Banners (One Command)
Prerequisites: **Xcode** (with iPhone Pro Max, iPhone Duo, and iPad Pro 13" Simulators), **Node 22+**, **Google Chrome**, and `npm --prefix desktop install` (for `sharp`).

```bash
npm --prefix desktop install
bash ios/scripts/capture-screenshots.sh
```

To test a subset first (e.g., English & Arabic on iPhone 6.9"):
```bash
node scripts/screenshots/capture-ios.mjs --device ios-iphone-69 --langs en,ar
node scripts/screenshots/compose.mjs --device ios-iphone-69,appstore-event-card,appstore-event-detail,appstore-promo-wide --langs en,ar
```

Custom simulator names can be passed via `--sim-iphone`, `--sim-duo`, `--sim-ipad`, and `--skip-build` reuses the last Debug build.

`simctl` can't fold the iPhone Duo or rotate a simulator, and the script's AppleScript fallback needs
Simulator in front and Accessibility access. What worked on 11 December 2026 (Xcode 27.1, iPhone 18 Pro Max,
iPhone Duo, iPad Pro 13-inch (M5)): set the posture or rotation yourself (Simulator's Device menu, or
Claude Code's simulator tool), then run one target at a time with `--keep-posture`, which leaves them alone:

| Target | Simulator state |
| --- | --- |
| `ios-iphone-69`, `ios-ipad-13` | Portrait |
| `ios-iphone-duo-outer` | Duo closed. The outer screen is a display of its own; the script finds and captures it |
| `ios-iphone-duo-inner-landscape` | Duo open: the inner screen lights in landscape |
| `ios-iphone-duo-inner` | Duo open, then rotated a quarter turn to portrait |
| `ios-ipad-13-landscape` | iPad rotated a quarter turn |

```bash
node scripts/screenshots/capture-ios.mjs --device ios-iphone-duo-outer --langs all --skip-build --keep-posture
```

Different simulators run side by side, so the iPhone, iPad and Duo can be captured at once. A Debug
build's bundle ID is `app.urbudget.native`; the script reads it from the built app.

### 2. Android — Capture All 4 Form Factors (Phone, 7" Tablet, 10" Tablet, Fold)
```bash
node scripts/screenshots/capture-android.mjs --serial emulator-5554 --device all --langs all
```

### 3. Desktop / Chromebook
```bash
npm --prefix desktop run build
node scripts/screenshots/capture-desktop.mjs --langs all
```

### 4. Frame Captured Screenshots & Promotional Banners
```bash
# Google Play Feature Graphics (1024x500)
node scripts/screenshots/compose.mjs --device play-feature --langs all

# Apple App Store Promotional & In-App Event Banners
node scripts/screenshots/compose.mjs --device appstore-event-card,appstore-event-detail,appstore-promo-wide --langs all

# All Android & iOS targets across all 14 languages
node scripts/screenshots/compose.mjs --device all --langs all
```

Captions live in [captions.mjs](captions.mjs). Rendered opaque 24-bit RGB outputs go to `docs/store-graphics/<device>/<lang>/`.
