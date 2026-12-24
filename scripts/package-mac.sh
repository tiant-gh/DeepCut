#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Create a single drag-to-Applications disk image for Apple Silicon and Intel Macs.
set -euo pipefail
version=$(node -p 'require("./ui/package.json").version')
app=target/release/bundle/macos/DeepCut.app
out=release-assets
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/DeepCut.app"
bundle="$stage/DeepCut.app"
bin="$bundle/Contents/MacOS"
lipo -create "$app/Contents/MacOS/DeepCut" target/x86_64-apple-darwin/release/bundle/macos/DeepCut.app/Contents/MacOS/DeepCut -output "$bin/DeepCut"
lipo -create src-tauri/binaries/torrentplayer-ffmpeg-{aarch64,x86_64}-apple-darwin -output "$bin/torrentplayer-ffmpeg"
for binary in "$bin/DeepCut" "$bin/torrentplayer-ffmpeg"; do
  archs=$(lipo -archs "$binary")
  [[ " $archs " == *" arm64 "* && " $archs " == *" x86_64 "* ]] || { echo "Unexpected architectures: $archs" >&2; exit 1; }
done
codesign -f -s - --timestamp=none "$bin/torrentplayer-ffmpeg"
codesign -f -s - --timestamp=none "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle"
"$bin/torrentplayer-ffmpeg" -version
COPYFILE_DISABLE=1 tar -czf "$out/DeepCut-$version-macOS-universal.app.tar.gz" -C "$stage" DeepCut.app
ln -s /Applications "$stage/Applications"
image="$out/DeepCut-$version-macOS-universal.dmg"
hdiutil create -ov -fs HFS+ -volname DeepCut -srcfolder "$stage" -format UDZO "$image"
hdiutil verify "$image"
