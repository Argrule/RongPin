"""Build-time helper for optional non-Windows targets. Never run by RongPin."""
import argparse
import hashlib
import json
import platform
import urllib.request
import zipfile
from pathlib import Path
from io import BytesIO

ROOT = Path(__file__).resolve().parents[1]
# Official ONNX Runtime 1.22 CPU distributions. Only extract native libraries.
ARCHIVES = {
    "linux-x64": ("manylinux_2_27_x86_64.manylinux_2_28_x86_64", "6964a975731afc19dc3418fad8d4e08c48920144ff590149429a5ebe0d15fb3c"),
    "linux-arm64": ("manylinux_2_27_aarch64.manylinux_2_28_aarch64", "c8601128eaef79b636152aea76ae6981b7c9fc81a618f584c15d78d42b310f1c"),
    "macos": ("macosx_13_0_universal2", "f3c0380f53c1e72a41b3f4d6af2ccc01df2c17844072233442c3a7e74851ab97"),
    "win-x64": ("win_amd64", "c0d534a43d1264d1273c2d4f00a5a588fa98d21117a3345b7104fa0bbcaadb9a"),
}

def prepare(target, output):
    tag, digest = ARCHIVES["macos" if target.startswith("macos") else target]
    name = f"onnxruntime-1.22.0-cp312-cp312-{tag}.whl"
    cache = ROOT / "target" / "fetch" / name
    if cache.exists():
        data = cache.read_bytes()
    else:
        with urllib.request.urlopen("https://pypi.org/pypi/onnxruntime/1.22.0/json", timeout=60) as r:
            url = next(row["url"] for row in json.load(r)["urls"] if row["filename"] == name)
        with urllib.request.urlopen(url, timeout=180) as r:
            data = r.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Checksum failed for {name}")
    if target.startswith("macos"):
        names = {"libonnxruntime.1.22.0.dylib": "libonnxruntime.dylib"}
    elif target.startswith("linux"):
        names = {"libonnxruntime.so.1.22.0":"libonnxruntime.so", "libonnxruntime_providers_shared.so":"libonnxruntime_providers_shared.so"}
    else:
        names = {s:s for s in ["onnxruntime.dll","onnxruntime_providers_shared.dll"]}
    dest = output / target
    dest.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(BytesIO(data)) as z:
        for source, basename in names.items():
            lib = dest / basename
            blob = z.read("onnxruntime/capi/" + source)
            if not lib.is_file() or lib.read_bytes() != blob:
                lib.write_bytes(blob)
            print(lib)

if __name__ == "__main__":
    osname = {"Darwin": "macos", "Linux": "linux", "Windows": "win"}[platform.system()]
    arch = {"amd64": "x64", "x86_64": "x64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine().lower()]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?", default=f"{osname}-{arch}", choices=["linux-x64","linux-arm64","macos-arm64","macos-x64","win-x64"])
    parser.add_argument("--output", type=Path, default=ROOT / "runtime")
    args = parser.parse_args()
    prepare(args.target, args.output)
