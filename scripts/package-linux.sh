#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$GITHUB_ACTIONS" == true && "$RUNNER_ENVIRONMENT" == github-hosted ]] || exit 1

version=$(cargo metadata --no-deps --locked --format-version 1 | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="rongpin"))')
work=$(mktemp -d "$RUNNER_TEMP/rongpin-deb.XXXXXX")
root="$work/package"
app="$root/usr/lib/rongpin"
doc="$root/usr/share/doc/rongpin"
deb="$PWD/target/RongPin-$version-linux-amd64.deb"

install -Dm755 target/release/RongPin "$app/RongPin"
for file in libonnxruntime.so libonnxruntime_providers_shared.so; do
  cmp "target/release/runtime/linux-x64/$file" "runtime/linux-x64/$file"
  install -Dm644 "runtime/linux-x64/$file" "$app/runtime/linux-x64/$file"
done
mkdir -p "$root/usr/bin" "$doc/assets" "$root/usr/share/applications" "$root/DEBIAN"
ln -s ../lib/rongpin/RongPin "$root/usr/bin/rongpin"
cp README.md "$doc/"
cp assets/banner.svg assets/features.svg assets/workflow.svg "$doc/assets/"
cp -R licenses "$doc/"
icons="$root/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$icons"
convert 'assets/rongpin.ico[6]' -strip -resize 256x256 "$icons/rongpin.png"

desktop="$root/usr/share/applications/rongpin.desktop"
cat > "$desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=RongPin
Comment=Capture, pin and recognize text on your screen
Comment[zh_CN]=截图、贴图与本地文字识别
Exec=/usr/bin/rongpin
Icon=rongpin
Terminal=false
Categories=Graphics;Utility;
StartupNotify=false
DESKTOP
desktop-file-validate "$desktop"

# Discover ELF dependencies and add desktop components loaded at runtime.
mkdir -p "$work/debian"
cat > "$work/debian/control" <<'CONTROL'
Source: rongpin
Maintainer: RongPin <noreply@users.noreply.github.com>

Package: rongpin
Architecture: amd64
Description: RongPin screenshot utility
CONTROL
deps=$(cd "$work" && dpkg-shlibdeps -O -e"$app/RongPin" -e"$app/runtime/linux-x64/libonnxruntime.so")
deps=${deps#shlibs:Depends=}
test -n "$deps"
cat > "$root/DEBIAN/control" <<CONTROL
Package: rongpin
Version: $version
Architecture: amd64
Section: graphics
Priority: optional
Maintainer: RongPin <noreply@users.noreply.github.com>
Homepage: https://github.com/Argrule/RongPin
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $deps, libayatana-appindicator3-1, fonts-noto-cjk
Suggests: ffmpeg
Description: Native desktop screenshots, pinned images and offline OCR
 Includes the PaddleOCR detection and recognition models and ONNX Runtime.
CONTROL
dpkg-deb --root-owner-group --build "$root" "$deb"
dpkg-deb --info "$deb"
sudo apt-get install -y "$deb"
test "$(dpkg-query -W -f='${Version}' rongpin)" = "$version"
cmp "$app/RongPin" /usr/lib/rongpin/RongPin
for file in libonnxruntime.so libonnxruntime_providers_shared.so; do
  cmp "runtime/linux-x64/$file" "/usr/lib/rongpin/runtime/linux-x64/$file"
done
(cd "$work" && /usr/bin/rongpin --check-ocr)
sha256sum "$deb"
