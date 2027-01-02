#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$GITHUB_ACTIONS" == true && "$RUNNER_ENVIRONMENT" == github-hosted ]] || exit 1

version=$(cargo metadata --no-deps --locked --format-version 1 | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="rongpin"))')
work=$(mktemp -d "$RUNNER_TEMP/rongpin-mac.XXXXXX")
volume="$work/volume"
app="$volume/RongPin.app"
contents="$app/Contents"
resources="$contents/Resources"
dmg="$PWD/target/RongPin-$version-macos-universal.dmg"
mkdir -p "$contents/MacOS" "$contents/Frameworks" "$resources/assets"
ln -s /Applications "$volume/Applications"
cp README.md "$resources/"
cp assets/banner.svg assets/features.svg assets/workflow.svg "$resources/assets/"
cp -R licenses "$resources/"
cp target/mac-notices/* "$resources/licenses/"

for arch in x64 arm64; do
  file="runtime/macos-$arch/libonnxruntime.dylib"
  if [[ "$arch" == x64 ]]; then
    cmp "$file" "target/release/$file"
  else
    cmp "$file" "target/aarch64-apple-darwin/release/$file"
  fi
done
lipo -create target/release/RongPin target/aarch64-apple-darwin/release/RongPin \
  -output "$contents/MacOS/RongPin"
chmod 755 "$contents/MacOS/RongPin"
lipo -create runtime/macos-{x64,arm64}/libonnxruntime.dylib \
  -output "$contents/Frameworks/libonnxruntime.dylib"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>RongPin</string>
  <key>CFBundleIconFile</key><string>RongPin.icns</string>
  <key>CFBundleIdentifier</key><string>com.github.argrule.rongpin</string>
  <key>CFBundleName</key><string>RongPin</string>
  <key>CFBundleDisplayName</key><string>RongPin</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$contents/Info.plist"

icons="$work/RongPin.iconset"
mkdir "$icons"
sips -s format png assets/rongpin.ico --out "$work/icon.png" >/dev/null
for n in 16 32 128 256 512; do
  sips -z "$n" "$n" "$work/icon.png" --out "$icons/icon_${n}x${n}.png" >/dev/null
  sips -z "$((n * 2))" "$((n * 2))" "$work/icon.png" --out "$icons/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$resources/RongPin.icns"

# Ad-hoc signatures keep the merged ARM64 code valid; no developer identity is used.
codesign --force --sign - --timestamp=none "$contents/Frameworks/libonnxruntime.dylib"
codesign --force --sign - --timestamp=none "$app"
hdiutil create -volname RongPin -srcfolder "$volume" -format UDZO -fs HFS+ -ov "$dmg"
hdiutil verify "$dmg"
mount="$work/mounted"
mkdir "$mount"
# A background process can briefly hold the test volume after OCR exits.
# Only the read-only mount created by this job is eligible for forced detach.
detach_test_dmg() {
  local delay rc
  for delay in 0 1 2 4; do
    if (( delay )); then
      echo "DMG still busy, retrying detach in ${delay}s"
      sleep "$delay"
    fi
    if hdiutil detach "$mount"; then
      return 0
    else
      rc=$?
    fi
    # macOS EBUSY. Do not force-detach on unrelated errors.
    if (( rc != 16 )); then return "$rc"; fi
  done
  echo "DMG still busy after retries, forcing detach of the read-only test volume"
  hdiutil detach "$mount" -force
}

cleanup_test_dmg() {
  local result=$1
  detach_test_dmg || echo "::warning::Could not detach temporary DMG (exit $?). Original build status: $result"
  exit "$result"
}

hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$dmg"
trap 'cleanup_test_dmg "$?"' EXIT
mounted="$mount/RongPin.app"
codesign --verify --deep --strict --all-architectures --verbose=2 "$mounted"
lipo "$mounted/Contents/MacOS/RongPin" -verify_arch x86_64 arm64
lipo "$mounted/Contents/Frameworks/libonnxruntime.dylib" -verify_arch x86_64 arm64
(cd "$work" && "$mounted/Contents/MacOS/RongPin" --check-ocr)
shasum -a 256 "$dmg"
