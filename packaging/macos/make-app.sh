#!/usr/bin/env bash
# Builds Browser.app around a release binary, signs it ad hoc and puts it in a DMG with a link to
# /Applications. Runs on macOS.
#
# Usage: packaging/macos/make-app.sh <browser binary> <version> <output folder>
# Leaves <output folder>/Browser.app and <output folder>/Browser-<version>-arm64.dmg.
set -euo pipefail

binary="$1"
version="$2"
output="$3"
repository="$(cd "$(dirname "$0")/../.." && pwd)"
icon_svg="$repository/packaging/io.github.SchotjeChrisman.Browser.svg"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# CFBundleShortVersionString takes up to three numbers; 0.1.0-dev+abc1234 becomes 0.1.0.
short_version="${version%%[-+]*}"
app="$output/Browser.app"
dmg="$output/Browser-$version-arm64.dmg"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/browser"
sed "s/@SHORT_VERSION@/$short_version/g" "$repository/packaging/macos/Info.plist" \
  > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# Quick Look draws the SVG at 1024 points, sips makes the other sizes, iconutil the .icns.
qlmanage -t -s 1024 -o "$work" "$icon_svg" >/dev/null
icon_png="$work/$(basename "$icon_svg").png"
test -s "$icon_png" || { echo "make-app: Quick Look drew no icon" >&2; exit 1; }
iconset="$work/Browser.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$icon_png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$icon_png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil --convert icns --output "$app/Contents/Resources/Browser.icns" "$iconset"

# Apple Silicon runs nothing unsigned; an ad-hoc signature is no Developer ID, so macOS still
# asks before the first launch.
codesign --force --sign - "$app"
codesign --verify --strict "$app"

stage="$work/dmg"
mkdir "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
rm -f "$dmg"
# hdiutil fails now and then on CI runners with "Resource busy"; a later try works.
for attempt in 1 2 3; do
  if hdiutil create -volname Browser -srcfolder "$stage" -format UDZO "$dmg"; then
    break
  fi
  echo "make-app: hdiutil failed (attempt $attempt)" >&2
  sleep 10
done
test -s "$dmg" || { echo "make-app: no DMG made" >&2; exit 1; }
echo "make-app: $dmg"
