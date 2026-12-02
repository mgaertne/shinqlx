#!/usr/bin/env bash
# Builds "QL Deck.app" as a universal program from the release builds for both Mac targets, zipped into OUT.
# Usage: ql_deck/macos/bundle.sh VERSION OUT
set -euo pipefail

version=${1%%-*}
out=$2
here=$(cd "$(dirname "$0")" && pwd)
target=$(cd "$here/../.." && pwd)/target
app="$out/QL Deck.app"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

lipo -create -output "$app/Contents/MacOS/ql_deck" \
	"$target/aarch64-apple-darwin/release/ql_deck" \
	"$target/x86_64-apple-darwin/release/ql_deck"
lipo "$app/Contents/MacOS/ql_deck" -verify_arch arm64 x86_64

plist=$(<"$here/Info.plist")
printf '%s\n' "${plist//@VERSION@/$version}" >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

iconset="$work/ql_deck.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
	sips -z "$size" "$size" "$here/ql_deck-1024.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
	double=$((size * 2))
	sips -z "$double" "$double" "$here/ql_deck-1024.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/ql_deck.icns"

# Apple Silicon refuses to run code without a signature; an ad-hoc one is enough there.
codesign --force --sign - "$app"
codesign --verify --strict "$app"

ditto -c -k --keepParent "$app" "$out/QL Deck.zip"
