#!/usr/bin/env bash
# Captures all 6 localized App Store screenshots across all 14 languages on macOS Xcode Simulator
# (iPhone 6.9", iPhone Duo Outer & Inner portrait/landscape, and iPad Pro 13" portrait/landscape),
# then frames them plus all 3 Apple App Store Connect promotional banners into opaque 24-bit PNGs.
#
# Run from the repository root on macOS:
#   bash ios/scripts/capture-screenshots.sh
#
# Optional arguments are forwarded to capture-ios.mjs (e.g. --langs en,ar --device ios-iphone-69 --skip-build):
#   bash ios/scripts/capture-screenshots.sh --langs en,ar --device ios-iphone-69
set -euo pipefail

node scripts/screenshots/capture-ios.mjs --device all --langs all "$@"

node scripts/screenshots/compose.mjs \
  --device ios-iphone-69,ios-iphone-63,ios-iphone-duo-outer,ios-iphone-duo-inner,ios-iphone-duo-inner-landscape,ios-ipad-13,ios-ipad-13-landscape,appstore-event-card,appstore-event-detail,appstore-promo-wide \
  --langs all
