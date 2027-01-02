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
# Official CPU distributions. Only extract native libraries.
# On macOS, 1.22 can abort during static teardown after successful inference
# (microsoft/onnxruntime#25038). 1.23 ships separate Intel and ARM64 wheels.
ARCHIVES = {
    "linux-x64": ("manylinux_2_27_x86_64.manylinux_2_28_x86_64", "6964a975731afc19dc3418fad8d4e08c48920144ff590149429a5ebe0d15fb3c"),
    "linux-arm64": ("manylinux_2_27_aarch64.manylinux_2_28_aarch64", "c8601128eaef79b636152aea76ae6981b7c9fc81a618f584c15d78d42b310f1c"),
    "macos-x64": ("macosx_13_0_x86_64", "218295a8acae83905f6f1aed8cacb8e3eb3bd7513a13fe4ba3b2664a19fc4a6b"),
    "macos-arm64": ("macosx_13_0_arm64", "b8f029a6b98d3cf5be564d52802bb50a8489ab73409fa9db0bf583eabb7c2321"),
    "win-x64": ("win_amd64", "c0d534a43d1264d1273c2d4f00a5a588fa98d21117a3345b7104fa0bbcaadb9a"),
}

def prepare(target, output, notices=None):
    tag, digest = ARCHIVES[target]
    version = "1.23.2" if target.startswith("macos") else "1.22.0"
    name = f"onnxruntime-{version}-cp312-cp312-{tag}.whl"
    cache = ROOT / "target" / "fetch" / name
    if cache.exists():
        data = cache.read_bytes()
    else:
        with urllib.request.urlopen(f"https://pypi.org/pypi/onnxruntime/{version}/json", timeout=60) as r:
            url = next(row["url"] for row in json.load(r)["urls"] if row["filename"] == name)
        with urllib.request.urlopen(url, timeout=180) as r:
            data = r.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Checksum failed for {name}")
    if target.startswith("macos"):
        names = {f"libonnxruntime.{version}.dylib": "libonnxruntime.dylib"}
    elif target.startswith("linux"):
        names = {f"libonnxruntime.so.{version}":"libonnxruntime.so", "libonnxruntime_providers_shared.so":"libonnxruntime_providers_shared.so"}
    else:
        names = {s:s for s in ["onnxruntime.dll","onnxruntime_providers_shared.dll"]}
    dest = output / target
    dest.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(BytesIO(data)) as z:
        if notices:
            notices.mkdir(parents=True, exist_ok=True)
            for notice in ("LICENSE", "ThirdPartyNotices.txt"):
                (notices / ("onnxruntime-" + notice)).write_bytes(z.read("onnxruntime/" + notice))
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
    parser.add_argument("--notices", type=Path, help="Also extract the runtime's license and notices")
    args = parser.parse_args()
    prepare(args.target, args.output, args.notices)
