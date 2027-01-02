"""Find a complete, tested main build for a release. Never mix different runs."""
import json
import os
import re
import subprocess
import sys
import time
import tomllib
from datetime import datetime, timezone
from urllib.parse import urlencode


def packages(version):
    return [f"RongPin-{version}-{suffix}" for suffix in (
        "windows-x64-setup.exe", "windows-x64.zip", "macos-arm64.dmg",
        "macos-x64.dmg", "linux-amd64.deb",
    )]


def pages(url, key):
    # API failures must not be treated as a cache miss.
    for delay in (0, 5, 15):
        if delay:
            time.sleep(delay)
        result = subprocess.run(["gh", "api", "--paginate", "--slurp", url],
                                stdout=subprocess.PIPE, timeout=90)
        if result.returncode == 0:
            return [row for page in json.loads(result.stdout) for row in page[key]]
    result.check_returncode()


def complete(artifacts, version, now):
    valid = [a["name"] for a in artifacts
             if not a["expired"] and a["size_in_bytes"] > 0
             and datetime.fromisoformat(a["expires_at"]) > now
             and re.fullmatch(r"sha256:[0-9a-f]{64}", a.get("digest") or "")]
    return sorted(valid) == sorted(packages(version))


def find_build(repo, sha, current, version, fetch=pages, sleep=time.sleep):
    base = f"repos/{repo}/actions"
    query = urlencode({"branch": "main", "head_sha": sha, "per_page": 100})
    # A tag and main can arrive together, before main appears in the API.
    for poll in range(241):
        runs = fetch(f"{base}/workflows/windows.yml/runs?{query}", "workflow_runs")
        candidates = [r for r in runs
                      if r["head_sha"] == sha and r["head_branch"] == "main"
                      and r["id"] != current and r["path"] == ".github/workflows/windows.yml"
                      and (r.get("head_repository") or {}).get("full_name") == repo
                      and (r["event"] == "push" or
                           (r["event"] == "workflow_dispatch"
                            and r["display_title"] == "Manual desktop build"))]
        running = [r["id"] for r in candidates if r["status"] != "completed"]
        if running:
            print(f"Waiting for main build {running}", flush=True)
        elif not candidates and poll < 2:
            print("Checking for a concurrent main push...", flush=True)
        else:
            for run in candidates:
                if run["conclusion"] != "success":
                    continue
                run_id = run["id"]
                files = fetch(f"{base}/runs/{run_id}/artifacts?per_page=100", "artifacts")
                if complete(files, version, datetime.now(timezone.utc)):
                    print(f"Reusing https://github.com/{repo}/actions/runs/{run_id}")
                    return run_id
            print("No complete unexpired main build. Building all packages.")
            return None
        sleep(15)
    raise TimeoutError("Main is still running after one hour. Retry the release when it finishes.")


if __name__ == "__main__":
    with open("Cargo.toml", "rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        sys.exit(f"Invalid release version: {version}")
    if sys.argv[1:] == ["--list"]:
        print(*packages(version), sep="\n")
    else:
        if os.environ["GITHUB_REF"] not in ("refs/heads/main", f"refs/tags/v{version}"):
            sys.exit(f"Expected main or v{version}")
        source = find_build(os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_SHA"],
                            int(os.environ["GITHUB_RUN_ID"]), version)
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            print(f"run_id={source or ''}", file=output)
