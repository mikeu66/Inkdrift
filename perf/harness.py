"""Runtime performance harness for InkDrift (Electron today, Tauri later).

Launches the app with an isolated userData directory, injects
perf/selfbench.js into the renderer, and measures from the outside:

* startup: spawn -> main ready -> page loaded -> first paint -> app ready
* memory: RSS / PSS / USS summed over the whole process tree (plus a
  per-process breakdown), idle and during a workload, for 0 / 1k / 10k tasks
* idle CPU: share of one core used by the whole tree over an idle window
* in-app latencies reported by selfbench.js (IPC, load, save, render, AI)

The app is a black box: the harness only needs a command that starts it and
honours INKDRIFT_PERF_SCRIPT / INKDRIFT_USER_DATA / INKDRIFT_PERF_CONFIG.

    python3 perf/harness.py --impl electron --label linux-electron \\
        --cmd dist/linux-unpacked/inkdrift --arg=--no-sandbox
"""
import argparse
import json
import os
import platform
import queue
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
sys.path.insert(0, str(HERE))
import fixtures  # noqa: E402
import mock_ollama  # noqa: E402

MOCK_PORT = 11435
MB = 1024 * 1024


# ---------------------------------------------------------------- processes

def classify(proc):
    """Human label for a process in the app's tree."""
    try:
        cmd = proc.cmdline()
        name = proc.name()
    except (psutil.NoSuchProcess, psutil.AccessDenied):
        return "gone"
    for arg in cmd:
        if arg.startswith("--type="):
            kind = arg.split("=", 1)[1]
            if kind == "zygote" and sys.platform.startswith("linux"):
                # Chromium on Linux forks helpers from two zygotes and they keep
                # the zygote's command line, so label them by their parent.
                try:
                    parent = proc.parent()
                    pcmd = parent.cmdline() if parent else []
                except (psutil.NoSuchProcess, psutil.AccessDenied):
                    pcmd = []
                if "--type=zygote" not in pcmd:
                    return "zygote" + (" (unsandboxed)" if "--no-zygote-sandbox" in cmd else "")
                return "gpu / utility" if "--no-zygote-sandbox" in pcmd else "renderer"
            if kind == "utility":
                sub = next((a.split("=", 1)[1] for a in cmd if a.startswith("--utility-sub-type=")), "")
                return f"utility:{sub.split('.')[-2] if '.' in sub else sub}"
            return kind
    for webkit in ("WebKitWebProcess", "WebKitNetworkProcess", "WebKitGPUProcess", "WebContent", "Networking"):
        if webkit in name or any(webkit in a for a in cmd[:1]):
            return webkit
    return f"main ({name})" if proc.pid == classify.root else name


classify.root = None


def tree(root_pid):
    try:
        root = psutil.Process(root_pid)
        procs = [root] + root.children(recursive=True)
    except psutil.NoSuchProcess:
        return []
    return procs + webkit_xpc_processes(root)


def webkit_xpc_processes(root):
    """macOS only: WKWebView's helpers are XPC services started by launchd, not
    children of the app, so a process-tree walk misses them. Count every
    com.apple.WebKit.* process that started after the app did and was not
    already running (close Safari and other WebKit apps for a clean run)."""
    if sys.platform != "darwin":
        return []
    try:
        started = root.create_time()
    except psutil.NoSuchProcess:
        return []
    found = []
    for p in psutil.process_iter(["name", "create_time"]):
        name = p.info["name"] or ""
        if (name.startswith("com.apple.WebKit.") and p.pid not in webkit_xpc_processes.preexisting
                and (p.info["create_time"] or 0) >= started - 0.5):
            found.append(p)
    return found


webkit_xpc_processes.preexisting = set()


def snapshot_preexisting_webkit():
    if sys.platform == "darwin":
        webkit_xpc_processes.preexisting = {
            p.pid for p in psutil.process_iter(["name"]) if (p.info["name"] or "").startswith("com.apple.WebKit.")}


def footprint_mb(pid):
    """macOS only: phys_footprint, the number Activity Monitor shows."""
    try:
        out = subprocess.run(["vmmap", "--summary", str(pid)], capture_output=True, text=True, timeout=20).stdout
        m = re.search(r"Physical footprint:\s+([\d.]+)([KMG])", out)
        if m:
            return float(m.group(1)) * {"K": 1 / 1024, "M": 1, "G": 1024}[m.group(2)]
    except Exception:
        pass
    return None


def memory_snapshot(root_pid, detailed=False):
    """Sum memory over the tree. detailed=True adds a per-process breakdown."""
    totals = {"rss": 0, "uss": 0, "pss": 0, "procs": 0}
    breakdown = []
    for p in tree(root_pid):
        try:
            full = p.memory_full_info()
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            continue
        totals["procs"] += 1
        totals["rss"] += full.rss
        totals["uss"] += getattr(full, "uss", 0)
        totals["pss"] += getattr(full, "pss", 0)
        if detailed:
            row = {"pid": p.pid, "kind": classify(p), "rss_mb": full.rss / MB,
                   "uss_mb": getattr(full, "uss", 0) / MB, "pss_mb": getattr(full, "pss", 0) / MB}
            if sys.platform == "darwin":
                row["footprint_mb"] = footprint_mb(p.pid)
            breakdown.append(row)
    snap = {k + "_mb": v / MB for k, v in totals.items() if k != "procs"}
    snap["procs"] = totals["procs"]
    if not hasattr(psutil.Process().memory_full_info(), "pss"):
        snap.pop("pss_mb")
    if detailed:
        snap["breakdown"] = sorted(breakdown, key=lambda r: -r["rss_mb"])
        if sys.platform == "darwin":
            fps = [r["footprint_mb"] for r in breakdown if r.get("footprint_mb") is not None]
            snap["footprint_mb"] = sum(fps) if fps else None
    return snap


def cpu_seconds(root_pid):
    out = {}
    for p in tree(root_pid):
        try:
            t = p.cpu_times()
            out[p.pid] = (t.user + t.system, classify(p))
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            pass
    return out


def cpu_window(start, root_pid):
    """CPU used by the tree since `start`, as % of one core, total and per process."""
    t0, c0 = start
    c1, dt = cpu_seconds(root_pid), time.time() - t0
    per = {}
    for pid, (secs, kind) in c1.items():
        if pid in c0:
            per[f"{kind} [{pid}]"] = round(100 * (secs - c0[pid][0]) / dt, 2)
    return {"pct_of_one_core": round(sum(per.values()), 2), "seconds": round(dt, 2),
            "per_process": dict(sorted(per.items(), key=lambda kv: -kv[1]))}


class Sampler(threading.Thread):
    """Background memory sampler; records the tree total every interval."""

    def __init__(self, root_pid, interval=0.25):
        super().__init__(daemon=True)
        self.root_pid, self.interval = root_pid, interval
        self.samples, self.stop = [], threading.Event()

    def run(self):
        while not self.stop.is_set():
            snap = memory_snapshot(self.root_pid)
            snap["t"] = time.time() * 1000
            if snap["procs"]:
                self.samples.append(snap)
            self.stop.wait(self.interval)

    def window(self, t0, t1):
        return [s for s in self.samples if t0 <= s["t"] <= t1]


# ---------------------------------------------------------------- one launch

def launch(args, n_todos, config, ai):
    """Start the app once, follow its event stream, return everything measured."""
    user_data = Path(tempfile.mkdtemp(prefix="inkdrift-perf-"))
    if n_todos:
        (user_data / "todos.json").write_text(json.dumps(fixtures.generate(n_todos), indent=2))
    if ai:
        (user_data / "settings.json").write_text(json.dumps({
            "aiProvider": "ollama", "ollamaBaseUrl": f"http://127.0.0.1:{MOCK_PORT}", "ollamaModel": "mock:latest"}))

    env = dict(os.environ,
               INKDRIFT_PERF_SCRIPT=str(HERE / "selfbench.js"),
               INKDRIFT_USER_DATA=str(user_data),
               INKDRIFT_PERF_CONFIG=json.dumps(config))
    env.pop("ANTHROPIC_API_KEY", None)

    snapshot_preexisting_webkit()
    t_spawn = time.time() * 1000
    proc = subprocess.Popen([args.cmd, *args.arg], env=env, stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, text=True, start_new_session=True)
    classify.root = proc.pid
    events = queue.Queue()

    def reader():
        for line in proc.stdout:
            if line.startswith("INKDRIFT_PERF "):
                try:
                    events.put(json.loads(line[len("INKDRIFT_PERF "):]))
                except json.JSONDecodeError:
                    pass
        events.put({"event": "eof"})

    threading.Thread(target=reader, daemon=True).start()
    sampler = Sampler(proc.pid)
    sampler.start()

    result = {"n_todos": n_todos, "events": {}, "bench": {}, "errors": []}
    cpu_marks = {}
    deadline = time.time() + args.timeout
    try:
        while time.time() < deadline:
            try:
                ev = events.get(timeout=1)
            except queue.Empty:
                if proc.poll() is not None:
                    result["errors"].append(f"app exited early with code {proc.returncode}")
                    break
                continue
            name = ev["event"]
            if name == "eof":
                break
            if name == "bench":
                result["bench"][ev["name"]] = {k: v for k, v in ev.items() if k not in ("event", "t", "name")}
            elif name == "error":
                result["errors"].append(ev["message"])
            elif name == "info":
                result["info"] = {k: v for k, v in ev.items() if k not in ("event", "t")}
            else:
                result["events"][name] = ev
            if name == "ready":
                result["memory_at_ready"] = memory_snapshot(proc.pid, detailed=True)
            elif name in ("idle_start", "idle_paused_start"):
                cpu_marks[name] = (time.time(), cpu_seconds(proc.pid))
            elif name == "idle_end" and "idle_start" in cpu_marks:
                result["idle_cpu"] = cpu_window(cpu_marks["idle_start"], proc.pid)
                result["memory_idle"] = memory_snapshot(proc.pid, detailed=True)
            elif name == "idle_paused_end" and "idle_paused_start" in cpu_marks:
                result["idle_cpu_animations_paused"] = cpu_window(cpu_marks["idle_paused_start"], proc.pid)
            elif name == "workload_end":
                result["memory_post_workload"] = memory_snapshot(proc.pid, detailed=True)
            elif name == "done":
                break
        else:
            result["errors"].append("timeout")
    finally:
        sampler.stop.set()
        sampler.join()
        try:
            proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            pass
        if proc.poll() is None:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait()
        shutil.rmtree(user_data, ignore_errors=True)

    ev = result["events"]
    if "ready" in ev:
        r = ev["ready"]
        result["startup_ms"] = {
            "spawn_to_main_ready": ev["app_ready"]["t"] - t_spawn if "app_ready" in ev else None,
            "spawn_to_page_loaded": ev["did_finish_load"]["t"] - t_spawn if "did_finish_load" in ev else None,
            "spawn_to_first_contentful_paint": r["firstContentfulPaint"] - t_spawn if r.get("firstContentfulPaint") else None,
            "spawn_to_app_ready": r["readyAt"] - t_spawn,
            "spawn_to_first_frame": r["firstFrame"] - t_spawn if r.get("firstFrame") else None,
        }
        result["user_agent"] = r.get("userAgent")
    if "idle_start" in ev and "idle_end" in ev:
        idle = sampler.window(ev["idle_start"]["t"], ev["idle_end"]["t"])
        if idle:
            result["memory_idle_median"] = {k: statistics.median(s[k] for s in idle)
                                            for k in idle[0] if k.endswith("_mb")}
    if "workload_start" in ev and "workload_end" in ev:
        work = sampler.window(ev["workload_start"]["t"], ev["workload_end"]["t"] + 1000)
        if work:
            result["memory_workload_peak"] = {k: max(s[k] for s in work) for k in work[0] if k.endswith("_mb")}
    result["memory_timeline"] = [{k: round(v, 1) for k, v in s.items()} for s in sampler.samples]
    return result


# ---------------------------------------------------------------- reporting

def summarize_startup(runs):
    keys = runs[0]["startup_ms"].keys() if runs and "startup_ms" in runs[0] else []
    out = {}
    for k in keys:
        vals = [r["startup_ms"][k] for r in runs if r.get("startup_ms", {}).get(k) is not None]
        if vals:
            out[k] = {"median": statistics.median(vals), "min": min(vals), "max": max(vals), "n": len(vals)}
    mem = [r["memory_at_ready"] for r in runs if "memory_at_ready" in r]
    if mem:
        out["memory_at_ready_median"] = {k: statistics.median(m[k] for m in mem)
                                         for k in mem[0] if k.endswith("_mb") and mem[0][k] is not None}
    return out


def machine_info():
    info = {
        "platform": sys.platform,
        "os": platform.platform(),
        "machine": platform.machine(),
        "cpu_count_logical": psutil.cpu_count(),
        "ram_gb": round(psutil.virtual_memory().total / 1024 ** 3, 1),
        "python": platform.python_version(),
        "psutil": psutil.__version__,
    }
    try:
        if sys.platform == "darwin":
            info["cpu"] = subprocess.run(["sysctl", "-n", "machdep.cpu.brand_string"],
                                         capture_output=True, text=True).stdout.strip()
            info["os_version"] = subprocess.run(["sw_vers", "-productVersion"],
                                                capture_output=True, text=True).stdout.strip()
        else:
            info["cpu"] = next(line.split(":", 1)[1].strip() for line in open("/proc/cpuinfo")
                               if line.startswith("model name"))
    except Exception:
        pass
    try:
        info["git_commit"] = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=REPO,
                                            capture_output=True, text=True).stdout.strip()
    except Exception:
        pass
    info["display"] = os.environ.get("DISPLAY")
    # Runtime switches that change rendering (e.g. WEBKIT_DISABLE_COMPOSITING_MODE).
    info["env_overrides"] = {k: v for k, v in os.environ.items() if k.startswith(("WEBKIT_", "GDK_", "LIBGL_"))}
    return info


def drop_caches():
    """Best effort; cold-start runs are skipped if the OS refuses."""
    try:
        if sys.platform == "darwin":
            return subprocess.run(["sudo", "-n", "purge"], capture_output=True).returncode == 0
        subprocess.run(["sync"])
        with open("/proc/sys/vm/drop_caches", "w") as f:
            f.write("3\n")
        return True
    except Exception:
        return False


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--impl", required=True, help="electron | tauri | ... (recorded in the output)")
    ap.add_argument("--label", required=True, help="output name, e.g. linux-electron")
    ap.add_argument("--cmd", required=True, help="app executable")
    ap.add_argument("--arg", action="append", default=[], help="extra argument for the app (repeatable)")
    ap.add_argument("--startup-runs", type=int, default=10)
    ap.add_argument("--cold-runs", type=int, default=3)
    ap.add_argument("--sizes", default="0,1000,5000,10000")
    ap.add_argument("--idle-seconds", type=float, default=20)
    ap.add_argument("--timeout", type=float, default=300)
    ap.add_argument("--quick", action="store_true", help="tiny run to check the harness works")
    args = ap.parse_args()
    if args.quick:
        args.startup_runs, args.cold_runs, args.sizes, args.idle_seconds = 2, 0, "0,1000", 2
    args.sizes = [int(x) for x in args.sizes.split(",")]

    threading.Thread(target=mock_ollama.serve, args=(MOCK_PORT,), daemon=True).start()
    out = {"impl": args.impl, "label": args.label, "cmd": [args.cmd, *args.arg],
           "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "machine": machine_info()}

    startup_cfg = {"settleMs": 0, "idleMs": 0, "idlePausedMs": 0, "postSettleMs": 0, "ipcIterations": 1, "ioIterations": 1,
                   "renderIterations": 1, "aiIterations": 1, "runAi": False}

    # Cold starts: first launch after the OS page cache is dropped.
    cold = []
    for i in range(args.cold_runs):
        if not drop_caches():
            out["cold_start_note"] = "page cache could not be dropped (needs root / sudo purge); skipped"
            break
        print(f"[cold {i + 1}/{args.cold_runs}]", flush=True)
        cold.append(launch(args, 0, startup_cfg, ai=False))
    if cold:
        out["cold_start"] = {"summary": summarize_startup(cold), "runs": [strip(r) for r in cold]}

    # Warm starts: repeated launches, empty data, default (Anthropic) settings.
    launch(args, 0, startup_cfg, ai=False)  # discard one to warm caches
    warm = []
    for i in range(args.startup_runs):
        print(f"[warm {i + 1}/{args.startup_runs}]", flush=True)
        warm.append(launch(args, 0, startup_cfg, ai=False))
    out["warm_start"] = {"summary": summarize_startup(warm), "runs": [strip(r) for r in warm]}

    # Full scenarios: idle window + workload at each data size.
    out["scenarios"] = {}
    for n in args.sizes:
        print(f"[scenario {n} todos]", flush=True)
        idle_ms = int(args.idle_seconds * 1000)
        cfg = {"idleMs": idle_ms, "idlePausedMs": idle_ms, "runAi": True}
        if args.quick:
            cfg.update(settleMs=500, ipcIterations=20, ioIterations=3, renderIterations=3, aiIterations=3)
        out["scenarios"][str(n)] = launch(args, n, cfg, ai=True)

    errors = [e for s in out["scenarios"].values() for e in s["errors"]] + \
             [e for r in warm + cold for e in r["errors"]]
    out["errors"] = errors
    dest = HERE / "results" / f"{args.label}.json"
    dest.write_text(json.dumps(out, indent=2))
    print(f"wrote {dest.relative_to(REPO)}" + (f" ({len(errors)} errors)" if errors else ""))
    return 1 if errors else 0


def strip(run):
    """Startup runs don't need timelines or per-process tables."""
    return {k: v for k, v in run.items() if k not in ("memory_timeline", "events", "bench")}


if __name__ == "__main__":
    sys.exit(main())
