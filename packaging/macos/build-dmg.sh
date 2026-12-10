#!/usr/bin/env bash
# Builds the macOS disk image of Kybos: one app bundle for Apple Silicon and Intel Macs, signed ad hoc, next to a link to /Applications.
#
# Usage: build-dmg.sh <x86-64 executable> <arm64 executable> <version> <icons dir> <output .dmg>
#
# The icons dir is the output of `cargo run -p kybos-pack -- icons <dir>`. Runs on macOS.
set -euo pipefail

if [ $# -ne 5 ]; then
  echo "usage: $0 <x86-64 executable> <arm64 executable> <version> <icons dir> <output .dmg>" >&2
  exit 2
fi
x86=$1
arm=$2
version=$3
icons=$4
out=$5
here=$(cd "$(dirname "$0")" && pwd)

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/Kybos.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

lipo -create -output "$app/Contents/MacOS/kybos" "$x86" "$arm"
chmod 755 "$app/Contents/MacOS/kybos"
lipo -info "$app/Contents/MacOS/kybos"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp "$icons/kybos.icns" "$app/Contents/Resources/kybos.icns"
printf 'APPL????' > "$app/Contents/PkgInfo"

# Apple Silicon runs only signed code. The ad hoc signature covers both architectures and seals Info.plist and the resources.
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"

ln -s /Applications "$stage/Applications"
mkdir -p "$(dirname "$out")"
# hdiutil sometimes fails on CI machines while the system still holds the new volume, so it gets a few tries.
for attempt in 1 2 3; do
  if hdiutil create -volname Kybos -srcfolder "$stage" -ov -format UDZO "$out"; then
    exit 0
  fi
  echo "hdiutil failed (attempt $attempt)" >&2
  sleep 5
done
exit 1
