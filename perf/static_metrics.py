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
    # Phase 1: Rust backend + the unchanged frontend (validate-todos.js is now Rust).
    "tauri": ["src-tauri/src", "src-tauri/bridge", "scripts/stage-ui.js", "app.js", "index.html", "styles.css",
              "lib/parse-json-array.js", "lib/stages.js"],
}
TEST_SOURCES = {"electron": ["test"], "tauri": ["scripts/parity", "test/parse-json-array.test.js"]}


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


def rust_inline_test_lines():
    """Lines inside `#[cfg(test)]` modules, which tokei counts as app code."""
    total = 0
    for f in (REPO / "src-tauri" / "src").rglob("*.rs"):
        lines = f.read_text().splitlines()
        start = next((i for i, l in enumerate(lines) if l.strip() == "#[cfg(test)]"), None)
        if start is not None:
            total += sum(1 for l in lines[start:] if l.strip() and not l.strip().startswith("//"))
    return total


def cargo_deps():
    cwd = REPO / "src-tauri"
    def unique(edges):
        p, _ = run(["cargo", "tree", "-e", edges, "--prefix", "none", "--no-dedupe"], cwd=cwd)
        return len({l.split(" (")[0].strip() for l in p.stdout.splitlines() if l.strip()}) - 1  # minus the app itself
    manifest = (cwd / "Cargo.toml").read_text()
    section = manifest.split("[dependencies]", 1)[1].split("\n[", 1)[0]
    direct = [l.split("=")[0].strip() for l in section.splitlines() if "=" in l and not l.strip().startswith("#")]
    out = {"direct_prod": len(direct), "direct_prod_names": direct,
           "transitive_prod_packages": unique("normal"),
           "transitive_all_packages": unique("normal,build,dev")}
    return out


def tauri_build():
    out = {}
    cwd = REPO / "src-tauri"
    run(["cargo", "clean"], cwd=cwd)
    env = dict(os.environ, CI="true")  # non-interactive bundlers
    p, dt = run(["npx", "tauri", "build"], env=env)
    out["clean_build_seconds"] = dt
    out["package_ok"] = p.returncode == 0
    if p.returncode:
        out["package_log_tail"] = (p.stdout + p.stderr)[-3000:]
    # Incremental: touch one source file and rebuild the binary only. Through
    # the CLI, which builds with `tauri/custom-protocol`; a plain cargo build
    # would overwrite the measured binary with a differently configured one.
    (cwd / "src" / "lib.rs").touch()
    _, out["incremental_build_seconds"] = run(["npx", "tauri", "build", "--no-bundle"], env=env)
    release = cwd / "target" / "release"
    exe = release / ("inkdrift.exe" if sys.platform == "win32" else "inkdrift")
    out["binary_mb"] = exe.stat().st_size / MB
    target_size, _ = dir_size(cwd / "target")
    out["target_dir_mb"] = target_size / MB
    bundle = release / "bundle"
    app = next(bundle.rglob("*.app"), None) if sys.platform == "darwin" else None
    if app:
        size, files = dir_size(app)
        out.update(unpacked_dir=app.name, unpacked_mb=size / MB, unpacked_files=files, unpacked_biggest_files=biggest_files(app))
    else:
        deb = next(bundle.rglob("*.deb"), None)
        if deb:
            # Installed size = the files the .deb puts on disk.
            listing = subprocess.run(["dpkg-deb", "-c", str(deb)], capture_output=True, text=True).stdout
            sizes = [int(l.split()[2]) for l in listing.splitlines() if l.startswith("-")]
            out.update(unpacked_dir="deb contents", unpacked_mb=sum(sizes) / MB, unpacked_files=len(sizes))
    out["artifacts"] = [{"file": f.name, "mb": f.stat().st_size / MB}
                        for f in bundle.rglob("*") if f.suffix in (".AppImage", ".dmg", ".deb", ".rpm")
                        and not f.name.startswith("linuxdeploy")]  # Tauri's cached bundling tools
    return out


def tests(cmd, runs=5, cwd=REPO):
    times, last = [], None
    for _ in range(runs):
        last, dt = run(cmd, cwd=cwd)
        times.append(dt)
    text = last.stdout + last.stderr
    node = re.search(r"#\s*tests\s+(\d+)", text)
    cargo = [int(n) for n in re.findall(r"test result: \w+\. (\d+) passed", text)]
    count = int(node.group(1)) if node else (sum(cargo) if cargo else None)
    return {"command": " ".join(cmd), "ok": last.returncode == 0,
            "tests": count,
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
    elif args.impl == "tauri":
        out["toolchain"] = {"rustc": run(["rustc", "--version"])[0].stdout.strip(),
                            "cargo": run(["cargo", "--version"])[0].stdout.strip(),
                            "tauri": run(["npx", "tauri", "--version"])[0].stdout.strip()}
        out["loc_app"]["rust_inline_test_lines"] = rust_inline_test_lines()
        if args.build:
            out["build"] = tauri_build()
        out["dependencies"] = cargo_deps()
        run(["cargo", "test", "--release", "--no-run"], cwd=REPO / "src-tauri")
        out["tests"] = tests(["cargo", "test", "--release"], cwd=REPO / "src-tauri")

    dest = HERE / "results" / f"{args.label}-static.json"
    dest.write_text(json.dumps(out, indent=2))
    print(f"wrote {dest.relative_to(REPO)}")


if __name__ == "__main__":
    main()
