"""Render perf results as Markdown tables, one column per result label.

    python3 perf/report.py linux-electron                 # baseline
    python3 perf/report.py linux-electron linux-tauri     # before / after

Reads perf/results/<label>.json (runtime) and <label>-static.json (static).
Missing values print as "n/a" so platforms with partial data still render.
"""
import json
import sys
from pathlib import Path

RESULTS = Path(__file__).resolve().parent / "results"


def load(label, suffix=""):
    p = RESULTS / f"{label}{suffix}.json"
    return json.loads(p.read_text()) if p.exists() else {}


def dig(d, *path):
    for key in path:
        if not isinstance(d, dict) or key not in d:
            return None
        d = d[key]
    return d


def fmt(v, unit="", digits=0):
    if v is None:
        return "n/a"
    if isinstance(v, str):
        return v
    return f"{v:,.{digits}f}{unit}"


def table(title, labels, rows):
    out = [f"### {title}", "", "| Metric | " + " | ".join(labels) + " |",
           "|---|" + "---:|" * len(labels)]
    for name, cells in rows:
        out.append(f"| {name} | " + " | ".join(cells) + " |")
    return "\n".join(out) + "\n"


def bench_cell(b):
    if b is None:
        return "n/a"
    if b.get("failed"):
        return f"fails: {b['error']}"
    return f"{b['median']:.1f} ({b['p95']:.1f})"


def main(labels):
    rt = {l: load(l) for l in labels}
    st = {l: load(l, "-static") for l in labels}
    parts = []

    # Code and dependencies
    rows = []
    langs = sorted({lang for l in labels for lang in (dig(st[l], "loc_app", "languages") or {})})
    for lang in langs:
        rows.append((f"App code, {lang} (lines)", [fmt(dig(st[l], "loc_app", "languages", lang, "code")) for l in labels]))
    rows += [
        ("App code, total (lines)", [fmt(dig(st[l], "loc_app", "total_code")) for l in labels]),
        ("Test code (lines)", [fmt(dig(st[l], "loc_tests", "total_code")) for l in labels]),
        ("Unit tests", [fmt(dig(st[l], "tests", "tests")) for l in labels]),
        ("Direct runtime dependencies", [fmt(dig(st[l], "dependencies", "direct_prod")) for l in labels]),
        ("Transitive runtime packages", [fmt(dig(st[l], "dependencies", "transitive_prod_packages")) for l in labels]),
        ("All packages incl. dev/build", [fmt(dig(st[l], "dependencies", "transitive_all_packages")) for l in labels]),
        ("Dependency dir on disk", [fmt(dig(st[l], "dependencies", "node_modules_mb"), " MB") for l in labels]),
    ]
    parts.append(table("Codebase and dependencies", labels, rows))

    # Build and package
    def artifact(l):
        a = dig(st[l], "build", "artifacts") or []
        return ", ".join(f"{x['file'].rsplit('.', 1)[-1]} {x['mb']:.1f} MB" for x in a) or "n/a"
    rows = [
        ("Clean dependency install", [fmt(dig(st[l], "build", "npm_ci_seconds"), " s", 1) for l in labels]),
        ("Package build", [fmt(dig(st[l], "build", "package_seconds"), " s", 1) for l in labels]),
        ("Installed app size (unpacked)", [fmt(dig(st[l], "build", "unpacked_mb"), " MB", 1) for l in labels]),
        ("Files in installed app", [fmt(dig(st[l], "build", "unpacked_files")) for l in labels]),
        ("Download (distributable)", [artifact(l) for l in labels]),
        ("Test suite wall time", [fmt(dig(st[l], "tests", "wall_seconds_median"), " s", 2) for l in labels]),
    ]
    parts.append(table("Build and package", labels, rows))

    # Startup
    rows = []
    for kind, key in (("Cold", "cold_start"), ("Warm", "warm_start")):
        for metric, name in (("spawn_to_main_ready", "main process ready"),
                             ("spawn_to_page_loaded", "page loaded"),
                             ("spawn_to_app_ready", "app initialised (tasks loaded + rendered)"),
                             ("spawn_to_first_frame", "first frame with content")):
            rows.append((f"{kind}: {name}", [fmt(dig(rt[l], key, "summary", metric, "median"), " ms") for l in labels]))
    parts.append(table("Startup (median, ms after process spawn)", labels, rows))

    # Memory and CPU per scenario
    sizes = sorted({int(n) for l in labels for n in (rt[l].get("scenarios") or {})})
    has_pss = any(dig(rt[l], "scenarios", str(n), "memory_idle_median", "pss_mb") for l in labels for n in sizes)
    rows = [("Processes", [fmt(dig(rt[l], "scenarios", "0", "memory_idle", "procs")) for l in labels])]
    for n in sizes:
        s = str(n)
        if has_pss:
            rows.append((f"{n:,} tasks: idle PSS", [fmt(dig(rt[l], "scenarios", s, "memory_idle_median", "pss_mb"), " MB") for l in labels]))
        rows.append((f"{n:,} tasks: idle USS", [fmt(dig(rt[l], "scenarios", s, "memory_idle_median", "uss_mb"), " MB") for l in labels]))
        rows.append((f"{n:,} tasks: idle RSS", [fmt(dig(rt[l], "scenarios", s, "memory_idle_median", "rss_mb"), " MB") for l in labels]))
        if any(dig(rt[l], "scenarios", s, "memory_idle", "footprint_mb") for l in labels):
            rows.append((f"{n:,} tasks: idle footprint (Activity Monitor)",
                         [fmt(dig(rt[l], "scenarios", s, "memory_idle", "footprint_mb"), " MB") for l in labels]))
        peak = "pss_mb" if has_pss else "uss_mb"
        rows.append((f"{n:,} tasks: peak {peak[:3].upper()} under workload",
                     [fmt(dig(rt[l], "scenarios", s, "memory_workload_peak", peak), " MB") for l in labels]))
    parts.append(table("Memory (whole process tree)", labels, rows))

    rows = []
    for n in sizes:
        s = str(n)
        rows.append((f"{n:,} tasks: idle, as shipped", [fmt(dig(rt[l], "scenarios", s, "idle_cpu", "pct_of_one_core"), "%", 1) for l in labels]))
        rows.append((f"{n:,} tasks: idle, CSS animations paused",
                     [fmt(dig(rt[l], "scenarios", s, "idle_cpu_animations_paused", "pct_of_one_core"), "%", 1) for l in labels]))
    parts.append(table("Idle CPU (% of one core, whole tree, 20 s window)", labels, rows))

    # Latency
    names = [("ipc_roundtrip", "IPC round trip (no-op)"), ("load_todos", "Load all tasks"),
             ("save_todos", "Save all tasks"), ("render_list", "Render list view"),
             ("ai_call_mock", "AI request overhead (mock server)")]
    rows = []
    for n in sizes:
        for key, name in names:
            rows.append((f"{n:,} tasks: {name}", [bench_cell(dig(rt[l], "scenarios", str(n), "bench", key)) for l in labels]))
    parts.append(table("Operation latency, ms: median (p95)", labels, rows))

    print("\n".join(parts))


if __name__ == "__main__":
    main(sys.argv[1:] or ["linux-electron"])
