# Store screenshots

Captures the real apps with one localized sample budget and draws every picture for the App Store, Google Play
and the Microsoft Store in all **14 languages** (`en`, `ar`, `es`, `de`, `fr`, `pt-BR`, `ja`, `ko`, `it`, `tr`,
`pl`, `ru`, `zh-Hant`, `zh-Hans`). Outputs are opaque 24-bit PNGs in `docs/store-graphics/<target>/<lang>/`
(not in git).

| Store | Target | Size | What it is |
| :--- | :--- | :--- | :--- |
| App Store | `ios-iphone-69` | 1320×2868 | iPhone 6.9" (6 slides) |
| App Store | `ios-iphone-63` | 1206×2622 | iPhone 6.3", from the 6.9" captures (6) |
| App Store | `ios-iphone-duo-outer` | 1398×2034 | iPhone Duo, folded (6) |
| App Store | `ios-iphone-duo-inner-landscape` | 2853×2007 | iPhone Duo, open (6) |
| App Store | `ios-iphone-duo-inner` | 2007×2853 | iPhone Duo, open and upright (6) |
| App Store | `ios-ipad-13` | 2064×2752 | iPad 13" (6) |
| App Store | `ios-ipad-13-landscape` | 2752×2064 | iPad 13" on its side (6) |
| App Store | `appstore-event-card`, `appstore-event-detail`, `appstore-promo-wide` | 1920×1080, 1080×1920, 2400×1200 | In-app event and featuring banners |
| Google Play | `android-phone` | 1440×2560 | Phone (6) |
| Google Play | `android-tablet-7` | 1440×2560 | 7-inch tablet (6) |
| Google Play | `android-tablet-10` | 2560×1440 | 10-inch tablet (6) |
| Google Play | `android-chromebook` | 2560×1440 | Chromebook, from the 10-inch captures (6) |
| Google Play | `android-fold` | 1812×2176 | Foldable; Play has no slot of its own for it |
| Google Play | `play-feature` | 1024×500 | Feature graphic |
| Microsoft Store | `microsoft-store` | 3840×2160 | The Windows window (6), with `captions.txt` |

## How they look

`compose.mjs` holds the whole design, one place for every store:

- **A set reads as one piece.** Two ribbons run from slide to slide (mirrored in Arabic). The first and last
  slides are violet, the dark-theme slide is dark and the others are light, so the row has a rhythm.
- **Real frames.** `frames.mjs` draws the metal rim, the black border, the buttons and the iPhone's Dynamic
  Island around the capture. Android frames look like no particular phone, as Google asks, and their status bar
  is redrawn clean: the time, signal, Wi-Fi and battery.
- **Type.** Headlines are Fraunces where it has the letters, PT Serif for Turkish, Polish and Russian, and the
  system's own faces for Arabic, Japanese, Korean and Chinese. One headline size fits a whole set: `measure()`
  finds the largest that every slide's words fit in.
- **The Microsoft Store wants no words or logos on screenshots**, so those show the window alone. Its caption
  field (200 characters) takes the lines in each language's `captions.txt`.

The words are in [captions.mjs](captions.mjs): `[[…]]` marks the coloured part of a headline.

## Slide order and the sample budget

Every app shows the same localized dataset ([showcase-data.mjs](showcase-data.mjs)): local currencies, native date/number formatting, realistic `$1,450`-scaled Unassigned balance, one warm amber underfunded `Coffee & Cafés` envelope, a localized `Guilt-Free Fun` envelope, collapsed `Scheduled · 6` atop Transactions with tasteful relatable memos, 7 dark-mode accounts, and a 6-month downward spending curve.

- **Android (Google Play):** `1-bank-messages` (top raw bank SMS expanded) → `2-budget` → `3-track-spending` → `4-accounts-dark` → `5-reports` → `6-scheduled`
- **iOS (App Store):** `1-budget` (the amber `Coffee & Cafés` opens beside it on iPad) → `2-bank-import` (live auto-categorized CSV statement review) → `3-track-spending` → `4-accounts-dark` → `5-reports` → `6-scheduled`
- **Microsoft Store:** the App Store's order, on the desktop app's pages (the last is its budget calendar)

## Capture

### 1. iPhone and iPad
Prerequisites: **Xcode** (with iPhone Pro Max, iPhone Duo, and iPad Pro 13" Simulators), **Node 22+**, **Google Chrome**, and `npm --prefix desktop install` (for `sharp`).

```bash
npm --prefix desktop install
bash ios/scripts/capture-screenshots.sh
```

To test a subset first (e.g., English & Arabic on iPhone 6.9"):
```bash
node scripts/screenshots/capture-ios.mjs --device ios-iphone-69 --langs en,ar
node scripts/screenshots/compose.mjs --device ios-iphone-69,ios-iphone-63,appstore-event-card,appstore-event-detail,appstore-promo-wide --langs en,ar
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
| `ios-ipad-13-landscape` | iPad rotated a quarter turn to the left |

```bash
node scripts/screenshots/capture-ios.mjs --device ios-iphone-duo-outer --langs all --skip-build --keep-posture
```

iPads and the open Duo show a transaction beside its list: pass the tap helper with
`--driver <VisualDriver….xctestrun>` (build it from [ios-driver](ios-driver/), as `visual-ios.mjs` says). Without
it that half of the screen says "No transaction open".

`--slides 4-accounts-dark` takes one slide again. Each picture waits until two in a row are the same, so nothing
is caught loading or sliding. Different simulators run side by side, so the iPhone, iPad and Duo can be captured
at once. A Debug build's bundle ID is `app.urbudget.native`; the script reads it from the built app.

### 2. Android

```bash
node scripts/screenshots/capture-android.mjs --serial emulator-5554 --pkg <app id> --langs all --device android-phone,android-tablet-7,android-tablet-10
```

Use an emulator with nothing of yours on it: the script replaces the app's budget, and stops if another app comes
to the front. Set its clock to the sample's day, 11 December 2026, first (`adb root`, then `adb shell date`). The
phone is 480 dp wide, so long Russian, Polish and Turkish words fit. Buttons are found by the app's own words in
`shared/strings`. Two emulators can share the languages.

### 3. Windows

```bash
cargo build --manifest-path crates/Cargo.toml -p urbudget-services --example page_host
node scripts/screenshots/capture-desktop.mjs --langs all
```

No Windows machine is needed: it builds the app's real page and runs it in headless Chrome as Windows does, with
the real engine behind it ([page_host](../../crates/urbudget-services/examples/page_host.rs)) and a library of its
own for each language. Windows' font isn't on a Mac, so the text is in the system's.

## Draw

```bash
node scripts/screenshots/compose.mjs --device all --langs all
node scripts/screenshots/compose.mjs --device android-phone,play-feature --langs en,ar --only 1-bank-messages
```

It takes Google Chrome and `sharp` (`npm --prefix desktop install`). `--raw` and `--out` choose other folders.
Look at every language before uploading: a longer word or a new screen can change what fits.
