#!/bin/sh
# Builds the shared Rust engine and services (crates/urbudget-ios) for the platform and
# architectures Xcode is building, as the static library the app links (-lurbudget_ios).
# Xcode runs this before compiling Swift; it can also run by hand with the variables below.
set -eu

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PLATFORM="${PLATFORM_NAME:-iphonesimulator}"
OUT="${BUILT_PRODUCTS_DIR:-$ROOT/crates/target/ios}/rust"

# RUST_PROFILE=release links the optimized engine into a Debug build too (profiling the debug
# copy, `xcodebuild … RUST_PROFILE=release`), so its timings match the App Store build's.
case "${RUST_PROFILE:-${CONFIGURATION:-Debug}}" in
  Release|release) PROFILE=release; FLAG=--release ;;
  *) PROFILE=debug; FLAG= ;;
esac

# A test copy's own server (cloud::site). The App Store build always uses urbudget.app.
if [ -n "${URBUDGET_SITE:-}" ] && [ "${CONFIGURATION:-Debug}" = Release ]; then
  echo "error: URBUDGET_SITE is only for test copies"; exit 1
fi

LIBS=""
for ARCH in ${ARCHS:-arm64}; do
  case "$PLATFORM:$ARCH" in
    iphoneos:arm64) TARGET=aarch64-apple-ios ;;
    iphonesimulator:arm64) TARGET=aarch64-apple-ios-sim ;;
    iphonesimulator:x86_64) TARGET=x86_64-apple-ios ;;
    *) echo "error: UrBudget's engine has no Rust target for $PLATFORM/$ARCH"; exit 1 ;;
  esac
  if ! rustup target list --installed | grep -qx "$TARGET"; then rustup target add "$TARGET"; fi
  # Xcode's SDKROOT names the app's SDK. Build scripts run on the Mac, so cargo and the cc
  # crate pick each compilation's own SDK instead.
  env -u SDKROOT -u MACOSX_DEPLOYMENT_TARGET \
    IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}" \
    cargo build --locked --manifest-path "$ROOT/crates/Cargo.toml" -p urbudget-ios --features compatibility-release --target "$TARGET" $FLAG
  LIBS="$LIBS $ROOT/crates/target/$TARGET/$PROFILE/liburbudget_ios.a"
done

mkdir -p "$OUT"
# shellcheck disable=SC2086
if [ "$(echo $LIBS | wc -w)" -gt 1 ]; then
  lipo -create $LIBS -output "$OUT/liburbudget_ios.a"
else
  cp -f $LIBS "$OUT/liburbudget_ios.a"
fi
