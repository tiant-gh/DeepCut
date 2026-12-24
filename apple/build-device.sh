#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Build unsigned device bundles; use Xcode's Run command for a signed install.
set -euo pipefail
cd "$(dirname "$0")/.."
scheme=${1:-DeepCut}
case "$scheme" in
  DeepCutTV) platform=tvOS; sdk=appletvos ;;
  DeepCut|DeepCutPersonal) platform=iOS; sdk=iphoneos ;;
  *) echo 'Expected DeepCut, DeepCutTV or DeepCutPersonal.' >&2; exit 2 ;;
esac
dest="$PWD/target/apple"
derived="$PWD/target/AppleDerived"
mkdir -p "$dest"
xcodebuild -quiet -project apple/DeepCut.xcodeproj -scheme "$scheme" -configuration Release \
  -derivedDataPath "$derived" -destination "generic/platform=$platform" CODE_SIGNING_ALLOWED=NO build
bundle="$derived/Build/Products/Release-$sdk/$scheme.app"
test -x "$bundle/$scheme"
plutil -lint "$bundle/Info.plist"
stage=$(mktemp -d "${TMPDIR:-/tmp}/DeepCutDevice.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/Payload"
ditto "$bundle" "$stage/Payload/$scheme.app"
ditto -c -k --norsrc --keepParent "$stage/Payload" "$dest/$scheme-unsigned.ipa"
