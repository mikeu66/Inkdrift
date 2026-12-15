# ADR 0002: Measurement methodology

- **Status:** Accepted
- **Date:** 2026-12-15

## Context

Before/after numbers are the core of this case study, so they have to be reproducible, comparable across two very different runtimes, and honest about their limits.

## Decision

### 1. Measure the app from outside, through one shared script

- `perf/harness.py` (Python with `psutil`) launches the app, watches its whole process tree, and records memory, CPU and timing. It treats the app as a black box: it only needs a command to start it.
- `perf/selfbench.js` runs **inside** the app's UI and calls the same `window.electronAPI` functions the UI uses. In Phase 1 the frontend is unchanged, so **the identical file** benchmarks both Electron and Tauri.
- The app takes part through a small hook that only runs when `INKDRIFT_PERF_SCRIPT` is set:
  - `INKDRIFT_USER_DATA` points storage at a throwaway temp directory, so real data is never touched.
  - The host injects `selfbench.js` once the page has loaded.
  - The host forwards `INKDRIFT_PERF {json}` lines to stdout, where the harness reads them.
  - `app.js` sets `window.__inkdriftReady` right after its first render. That one line is the only change to the UI code.
- The perf hook adds no IPC channels and ships no extra files (`perf/` is excluded from the package). With the variable unset, the app behaves exactly as before. It adds no new attack surface either: anyone who can set environment variables for the app can already run code in it (for example through `NODE_OPTIONS`).

### 2. Measure the packaged app, not the dev server

Runtime numbers come from the packaged build (`dist/linux-unpacked/inkdrift`, `InkDrift.app`), the way users run it.

### 3. Metric definitions

| Metric | Definition |
|---|---|
| **RSS** | Resident memory, summed over every process in the tree. Over-counts shared libraries, because each process counts them in full. Reported because it is what most tools show. |
| **PSS** (Linux) | Proportional set size: shared pages are split between the processes that share them. **The headline memory number on Linux**, because it adds up correctly across a process tree. |
| **USS** | Memory unique to each process, freed when it exits. A lower bound. |
| **Footprint** (macOS) | `phys_footprint` from `vmmap --summary`, summed over the tree. This is what Activity Monitor's Memory column shows, so it is **the headline number on macOS**. |
| **Startup** | Wall-clock time from `spawn()` to four marks: main process ready, page loaded, app initialised (tasks loaded and first render done), and first frame with content (two `requestAnimationFrame`s after init). Browser paint-timing entries were not usable under Xvfb, so the frame mark is used instead. |
| **Cold start** | The first launch after the OS file cache is dropped (`/proc/sys/vm/drop_caches` on Linux, `sudo purge` on macOS). 3 runs. |
| **Warm start** | 10 launches after one discarded warm-up. Median reported, with min and max in the JSON. |
| **Idle CPU** | CPU seconds used by the whole tree during a 20 s idle window, as a percentage of one core. Measured twice: as shipped, and with CSS animations paused (see [findings](../findings.md), F-01). The paused number isolates the runtime's own idle cost. |
| **Latency** | Measured inside the UI with `performance.now()`. Each sample times a **batch** of calls and divides by the batch size; the batch is sized from the warm-up so one batch takes at least about 10 ms (recorded as `batch` in the JSON). WebKit rounds `performance.now()` to 1 ms (Chromium: 0.1 ms), so timing a fast call on its own would read as 0 or 1 ms. 50 samples for the IPC no-op (20 warm-up calls), 20 for each other operation. Median and p95 of the per-call times reported. |
| **AI overhead** | A request through the app to `perf/mock_ollama.py`, a zero-latency local stand-in for Ollama. Measures the app's own cost (IPC, validation, HTTP, JSON) with model time removed. Nagle's algorithm is disabled in the mock; otherwise a 40 ms delayed-ACK stall dominates the number. |

### 4. Workload fixtures

`perf/fixtures.py` deterministically generates (seed 42) realistic task lists that pass the app's own validator, at **0, 1,000, 5,000 and 10,000 tasks** (10,000 is the app's hard limit). The mix: 25% completed, 40% with notes, 30% with subtasks, 20% with an AI plan and 5 to 10 action items, and 5% in the trash. 1,000 tasks come to about 1.1 MB of JSON; 10,000 come to about 11.7 MB.

### 5. Environments

| | Linux (automated) | macOS (headline) |
|---|---|---|
| Where | Claude Code cloud VM: 4 vCPU, 16 GB RAM | The author's Mac |
| Display | Xvfb 1280x800x24, no GPU | Real display and GPU |
| Purpose | Reproducible, scriptable, CI-able numbers | What users actually experience |
| Run with | `perf/run_linux.sh` | `perf/run_macos.sh` |

## Changes to this method

| Date | Change | Why |
|---|---|---|
| 2026-12-15 | Batch timing for latency (see above). Electron baseline re-measured with it. | WebKit's 1 ms timer resolution, found when the Tauri build was first measured |
| 2026-12-15 | Linux Tauri measured twice: as shipped, and with `WEBKIT_DISABLE_COMPOSITING_MODE=1` (recorded under `machine.env_overrides`) | Without a GPU, WebKitGTK composites through Mesa's software OpenGL, which is far costlier than Chromium's software fallback. Reporting both separates the VM's missing GPU from the runtime itself |

## Known limitations

- **Linux runs are a lab setting.** Chromium's GPU process fails to start without a GPU and falls back to software rendering. That inflates CPU and memory compared with real hardware. Both runtimes are measured under the same conditions, so the comparison stays fair, but absolute Linux numbers should not be quoted as real-world figures.
- **WebKit helpers on macOS are not children of the app.** WKWebView runs its web content, networking and GPU processes as XPC services started by `launchd`, so walking the app's process tree would miss most of Tauri's memory. On macOS the harness also counts every `com.apple.WebKit.*` process that starts after the app and was not running before it. Safari and other WebKit apps must be closed during a run, or their new helpers could be counted too.
- **`--no-sandbox` on Linux.** The VM runs as root and Chromium refuses to start as root with its sandbox on. Turning the sandbox off changes the process layout slightly. Not needed on macOS.
- **The container blocks unknown hosts.** Electron's attempts to download spell-check dictionaries (`redirector.gvt1.com`) fail here, but would succeed on a user's machine.
- **CPU frequency scaling and background load** on a shared VM add noise. This is why medians are used and min/max are kept.
- **Not measured:** battery and energy use (needs real hardware: `powermetrics` on macOS could be added later), GPU memory, and accessibility.
