#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Build an opt-in Mac file host without registering a second desktop app.
set -euo pipefail
cd "$(dirname "$0")"
out=${1:-../target/apple}
mkdir -p "$out"
stage=$(mktemp -d "${TMPDIR:-/tmp}/DeepCutHome.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/DeepCut Home.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp ../src-tauri/icons/icon.icns "$app/Contents/Resources/AppIcon.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>DeepCutHome</string>
<key>CFBundleIdentifier</key><string>local.deepcut.home</string>
<key>CFBundleDisplayName</key><string>DeepCut Home</string>
<key>CFBundleName</key><string>DeepCut Home</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSLocalNetworkUsageDescription</key><string>Stream the videos you choose to your paired DeepCut devices.</string>
<key>NSBonjourServices</key><array><string>_deepcut._tcp</string></array>
</dict></plist>
PLIST
swiftc -swift-version 5 -parse-as-library -O -target "$(uname -m)-apple-macos14.0" \
  -sdk "${SDKROOT:-$(xcrun --show-sdk-path)}" -module-cache-path "$stage/modules" \
  Shared/Home.swift Host/*.swift -o "$app/Contents/MacOS/DeepCutHome"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$out/DeepCut-Home-$(uname -m).zip"
