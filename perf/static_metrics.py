"""Static metrics for InkDrift: code size, dependencies, build, package, tests.

    python3 perf/static_metrics.py --impl electron --label linux-electron [--build]

--build runs a clean install and a packaged build (slow) and measures the
output; without it only source/dependency metrics are collected.
"""
import argparse
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
MB = 1024 * 1024

# What counts as "the app" (vs tests, tooling and docs).
APP_SOURCES = {
    "electron": ["main.js", "preload.js", "app.js", "index.html", "styles.css", "lib"],
}
TEST_SOURCES = {"electron": ["test"]}


def run(cmd, cwd=REPO, env=None):
    t0 = time.perf_counter()
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, env=env)
    return p, time.perf_counter() - t0


def dir_size(path):
    """(apparent bytes, file count); symlinks are not followed."""
    total, files = 0, 0
    for root, _, names in os.walk(path):
        for n in names:
            fp = os.path.join(root, n)
            if not os.path.islink(fp):
                total += os.path.getsize(fp)
                files += 1
    return total, files


def loc(paths):
    """Per-language line counts via tokei, with a plain line-count fallback."""
    existing = [str(REPO / p) for p in paths if (REPO / p).exists()]
    if shutil.which("tokei"):
        p, _ = run(["tokei", "--output", "json", *existing])
        data = json.loads(p.stdout)
        langs = {k: {"code": v["code"], "comments": v["comments"], "blanks": v["blanks"],
                     "files": len(v["reports"])}
                 for k, v in data.items() if k != "Total" and v["reports"]}
        return {"tool": "tokei", "languages": langs,
                "total_code": sum(v["code"] for v in langs.values()),
                "total_lines": sum(v["code"] + v["comments"] + v["blanks"] for v in langs.values())}
    langs = {}
    for p in existing:
        files = [Path(p)] if os.path.isfile(p) else [f for f in Path(p).rglob("*") if f.is_file()]
        for f in files:
            ext = f.suffix.lstrip(".") or f.name
            entry = langs.setdefault(ext, {"lines": 0, "files": 0})
            entry["lines"] += sum(1 for _ in open(f, errors="ignore"))
            entry["files"] += 1
    return {"tool": "wc (tokei not installed; comments/blanks not separated)", "languages": langs,
            "total_lines": sum(v["lines"] for v in langs.values())}


def npm_deps():
    lock = json.loads((REPO / "package-lock.json").read_text())
    pkg = json.loads((REPO / "package.json").read_text())
    entries = {k: v for k, v in lock["packages"].items() if k}
    prod = [k for k, v in entries.items() if not v.get("dev")]
    out = {
        "direct_prod": len(pkg.get("dependencies", {})),
        "direct_dev": len(pkg.get("devDependencies", {})),
        "transitive_prod_packages": len(prod),
        "transitive_all_packages": len(entries),
        "direct_prod_names": sorted(pkg.get("dependencies", {})),
    }
    nm = REPO / "node_modules"
    if nm.exists():
        size, files = dir_size(nm)
        out["node_modules_mb"] = size / MB
        out["node_modules_files"] = files
    return out


def biggest_files(path, n=12):
    rows = []
    for root, _, names in os.walk(path):
        for name in names:
            fp = os.path.join(root, name)
            if not os.path.islink(fp):
                rows.append((os.path.getsize(fp), os.path.relpath(fp, path)))
    rows.sort(reverse=True)
    return [{"file": f, "mb": round(s / MB, 2)} for s, f in rows[:n]]


def electron_build():
    out = {}
    shutil.rmtree(REPO / "node_modules", ignore_errors=True)
    p, dt = run(["npm", "ci", "--no-audit", "--no-fund"])
    out["npm_ci_seconds"] = dt
    out["npm_ci_ok"] = p.returncode == 0
    shutil.rmtree(REPO / "dist", ignore_errors=True)
    if sys.platform == "darwin":
        # icon.icns is gitignored (local only); build without it if missing.
        extra = [] if (REPO / "icon.icns").exists() else ["-c.mac.icon=null"]
        target = ["--mac", "dmg", *extra]
    else:
        target = ["--linux", "AppImage"]
    p, dt = run(["npx", "electron-builder", *target, "--publish", "never"])
    out["package_seconds"] = dt
    out["package_ok"] = p.returncode == 0
    if p.returncode:
        out["package_log_tail"] = (p.stdout + p.stderr)[-3000:]
    dist = REPO / "dist"
    unpacked = next((d for d in dist.glob("*") if d.is_dir() and
                     (d.name.endswith("-unpacked") or d.name.startswith("mac"))), None) if dist.exists() else None
    if unpacked:
        size, files = dir_size(unpacked)
        out["unpacked_dir"] = unpacked.name
        out["unpacked_mb"] = size / MB
        out["unpacked_files"] = files
        out["unpacked_biggest_files"] = biggest_files(unpacked)
        asar = next(unpacked.rglob("app.asar"), None)
        if asar:
            out["app_asar_mb"] = asar.stat().st_size / MB
    artifacts = [f for f in dist.glob("*") if f.suffix in (".AppImage", ".dmg", ".deb", ".zip")] if dist.exists() else []
    out["artifacts"] = [{"file": f.name, "mb": f.stat().st_size / MB} for f in artifacts]
    return out


def tests(cmd, runs=5):
    times, last = [], None
    for _ in range(runs):
        last, dt = run(cmd)
        times.append(dt)
    text = last.stdout + last.stderr
    count = re.search(r"#\s*tests\s+(\d+)", text)
    return {"command": " ".join(cmd), "ok": last.returncode == 0,
            "tests": int(count.group(1)) if count else None,
            "wall_seconds_median": statistics.median(times), "runs": len(times)}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--impl", required=True, choices=sorted(APP_SOURCES))
    ap.add_argument("--label", required=True)
    ap.add_argument("--build", action="store_true", help="clean install + packaged build (slow)")
    args = ap.parse_args()

    out = {"impl": args.impl, "label": args.label,
           "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
           "machine": {"platform": sys.platform, "os": platform.platform(), "machine": platform.machine()}}
    p, _ = run(["git", "rev-parse", "--short", "HEAD"])
    out["git_commit"] = p.stdout.strip()

    out["loc_app"] = loc(APP_SOURCES[args.impl])
    out["loc_tests"] = loc(TEST_SOURCES[args.impl])
    if args.impl == "electron":
        out["toolchain"] = {"node": run(["node", "-v"])[0].stdout.strip(),
                            "npm": run(["npm", "-v"])[0].stdout.strip()}
        if args.build:
            out["build"] = electron_build()
        out["dependencies"] = npm_deps()  # after build so node_modules is fresh
        out["tests"] = tests(["npm", "test"])

    dest = HERE / "results" / f"{args.label}-static.json"
    dest.write_text(json.dumps(out, indent=2))
    print(f"wrote {dest.relative_to(REPO)}")


if __name__ == "__main__":
    main()
