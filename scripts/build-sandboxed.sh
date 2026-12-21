#!/bin/sh
# Builds a macOS app with the App Store sandbox enabled for local testing.
# It is signed ad hoc, so no certificate is needed and it only runs on this Mac.
set -eu
cd "$(dirname "$0")/.."

export APP_VARIANT=mas
npm run tauri build -- --debug --bundles app --no-sign
app=$(ls -d target/debug/bundle/macos/*.app)
codesign --force --sign - --options runtime \
  --entitlements src-tauri/entitlements.mas.plist "$app"
codesign --display --entitlements - "$app"
node scripts/check-variant.mjs mas target/debug/hizz
echo "Ready: $app"
