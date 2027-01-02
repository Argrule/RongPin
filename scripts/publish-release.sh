#!/usr/bin/env bash
set -euo pipefail

version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid release version: $version" >&2; exit 1; }
tag="v$version"
if [[ $GITHUB_REF != refs/heads/main && $GITHUB_REF != "refs/tags/$tag" ]]; then
  echo "Expected refs/tags/$tag, got $GITHUB_REF" >&2
  exit 1
fi

target=(--target "$GITHUB_SHA")
if git show-ref --verify --quiet "refs/tags/$tag"; then
  if [[ $(git rev-parse "refs/tags/$tag^{commit}") != "$GITHUB_SHA" ]]; then
    echo "$tag already points to a different commit. Bump the version first." >&2
    exit 1
  fi
  target=(--verify-tag)
fi
if gh release view "$tag" --json url; then
  echo "Release $tag already exists. Leaving it unchanged."
  exit 0
fi

cd dist
files=(
  "RongPin-$version-windows-x64-setup.exe"
  "RongPin-$version-windows-x64.zip"
  "RongPin-$version-macos-arm64.dmg"
  "RongPin-$version-macos-x64.dmg"
  "RongPin-$version-linux-amd64.deb"
)
for file in "${files[@]}"; do
  [[ -s $file ]] || { echo "Missing or empty package: $file" >&2; exit 1; }
done
sha256sum "${files[@]}" > SHA256SUMS.txt

changes="../docs/releases/$tag.md"
: > notes.md
if [[ -s $changes ]]; then
  cat "$changes" >> notes.md
  printf '\n## 安装与使用\n\n' >> notes.md
fi
cat >> notes.md <<'EOF'
按 **F1** 框选截图，再按 **Ctrl + T** 贴到屏幕上。直接拖选贴图中的文字，按 **Ctrl + C** 复制。所有安装包均内置 PaddleOCR 模型和 ONNX Runtime，支持离线识别。

| 系统 | 选择文件 | 使用方法 |
| --- | --- | --- |
| Windows x64 | `-setup.exe` | 退出旧版后安装，从开始菜单启动 |
| Windows x64 便携版 | `-windows-x64.zip` | 完整解压，运行 RongPin.exe |
| macOS 13+，Apple Silicon（M 系列） | `-macos-arm64.dmg` | 拖入“应用程序”，按提示授予屏幕录制权限 |
| macOS 13+，Intel | `-macos-x64.dmg` | 拖入“应用程序”，按提示授予屏幕录制权限 |
| Ubuntu 24.04 x64 | `.deb` | 使用 apt 安装，建议使用支持托盘的 X11 桌面 |

Mac 用户可在苹果菜单的“关于本机”查看芯片。单击顶部菜单栏的 RongPin 可截图或退出，也可点 Dock 图标后按 ⌘Q 退出。

目前仅保证 Windows x64 上的功能和使用体验。macOS 版使用临时签名，未经 Apple 公证，首次启动可能受限。Linux 安装时可能需要联网补齐系统依赖。

可使用 `SHA256SUMS.txt` 核对下载文件。
EOF

gh release create "$tag" "${target[@]}" --title "RongPin $tag" --latest \
  --notes-file notes.md "${files[@]}" SHA256SUMS.txt
gh release view "$tag" --json url,isDraft,assets > published.json
python3 - "${files[@]}" SHA256SUMS.txt <<'PY'
import hashlib
import json
import pathlib
import sys

release = json.loads(pathlib.Path("published.json").read_text())
if release["isDraft"]:
    raise SystemExit("The release is still a draft")
assets = {item["name"]: item for item in release["assets"]}
for name in sys.argv[1:]:
    path = pathlib.Path(name)
    item = assets[name]
    if item["state"] != "uploaded" or item["size"] != path.stat().st_size:
        raise SystemExit(f"Incomplete release asset: {name}")
    if item.get("digest"):
        with path.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        if item["digest"] != "sha256:" + digest:
            raise SystemExit(f"Checksum mismatch: {name}")
print(release["url"])
PY
