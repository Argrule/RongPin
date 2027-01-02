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
case "$(uname -m)" in
  arm64) arch=arm64 ;;
  x86_64) arch=x64 ;;
  *) echo "Unsupported Mac CPU" >&2; exit 1 ;;
esac
dmg="$PWD/target/RongPin-$version-macos-$arch.dmg"
mkdir -p "$contents/MacOS" "$contents/Frameworks" "$resources/assets"
ln -s /Applications "$volume/Applications"
cp README.md "$resources/"
cp assets/banner.svg assets/features.svg assets/workflow.svg "$resources/assets/"
cp -R licenses "$resources/"
cp target/mac-notices/* "$resources/licenses/"

runtime="runtime/macos-$arch/libonnxruntime.dylib"
cmp "$runtime" "target/release/$runtime"
install -m 755 target/release/RongPin "$contents/MacOS/RongPin"
cp "$runtime" "$contents/Frameworks/libonnxruntime.dylib"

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

# Sign the embedded runtime before the application bundle.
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
for binary in "$mounted/Contents/MacOS/RongPin" "$mounted/Contents/Frameworks/libonnxruntime.dylib"; do
  [[ $(lipo -archs "$binary") == "$(uname -m)" ]] || { echo "Wrong architecture: $binary" >&2; exit 1; }
done
(cd "$work" && "$mounted/Contents/MacOS/RongPin" --check-ocr)
for check in --check-macos-ui --check-macos-overlay; do
python3 - "$mounted/Contents/MacOS/RongPin" "$check" <<'PYTHON'
import subprocess, sys
with subprocess.Popen(sys.argv[1:]) as app:
    try:
        code = app.wait(timeout=30)
    except subprocess.TimeoutExpired:
        try:
            trace = subprocess.run(["sample", str(app.pid), "1", "10"], timeout=12,
                                   stdout=subprocess.PIPE, text=True).stdout
            frames = trace.partition("Call graph:")[2].splitlines()[2:32]
            print("::error::" + sys.argv[2] + " timeout: " + " | ".join(line.strip()[:105] for line in frames))
        finally:
            app.kill()
        raise
    if code:
        sys.exit(f"{sys.argv[2]} exited with status {code}")
PYTHON
done
shasum -a 256 "$dmg"
