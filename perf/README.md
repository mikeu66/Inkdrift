# perf/: InkDrift measurement harness

Reproducible size, memory, CPU, startup and latency measurements for the Electron to Rust (Tauri) migration. Methodology and metric definitions: [ADR 0002](../docs/migration/adr/0002-measurement-methodology.md). Results write-ups: [docs/migration](../docs/migration/README.md).

## Run it

```bash
perf/run_macos.sh both       # on a Mac: build, measure, write perf/results/macos-{electron,tauri}.*
perf/run_linux.sh            # on Linux (needs xvfb-run): perf/results/linux-electron.*
```

Each script builds the packaged app, then runs:

| Script | Measures | Output |
|---|---|---|
| `static_metrics.py` | Lines of code, dependencies, clean install time, package build time, installed and download size, test runtime | `results/<label>-static.json` |
| `harness.py` | Cold and warm startup, memory (RSS/PSS/USS/footprint) and idle CPU for the whole process tree, operation latency at 0, 1k, 5k and 10k tasks | `results/<label>.json` |
| `report.py` | Markdown tables from the JSON, one column per label | stdout / `results/<label>.md` |

Compare runs side by side:

```bash
python3 perf/report.py linux-electron linux-tauri
```

Check the harness works in about 30 s (fewer runs, shorter windows; numbers not meaningful):

```bash
xvfb-run -a python3 perf/harness.py --impl electron --label smoke \
    --cmd dist/linux-unpacked/inkdrift --arg=--no-sandbox --quick
```

## How it works

```
harness.py ──spawn──▶ app (INKDRIFT_PERF_SCRIPT, INKDRIFT_USER_DATA=tmp, INKDRIFT_PERF_CONFIG)
    │                   │ host injects selfbench.js into the UI after page load
    │                   ▼
    │               selfbench.js: wait for app init → idle window → idle window
    │               with animations paused → workload (IPC, load, save, render, AI)
    │                   │ console "INKDRIFT_PERF {json}" → host → stdout
    ◀──────────────────┘
    samples psutil over the process tree every 250 ms; snapshots on each event
```

- **Black box.** The harness only needs a command that starts the app and supports the three environment variables. The Tauri build implements the same hook, so the same harness and the same `selfbench.js` measure both apps.
- **Isolated data.** Every launch gets a fresh temp `userData` directory with a generated `todos.json` (`fixtures.py`, seed 42). Real user data is never touched.
- **No real AI calls.** `mock_ollama.py` answers instantly on `127.0.0.1:11435`, so the AI number is the app's own overhead.

## Files

| File | Purpose |
|---|---|
| `harness.py` | Runtime measurement driver |
| `selfbench.js` | Workload that runs inside the app's UI |
| `static_metrics.py` | Size, dependency, build and test metrics |
| `fixtures.py` | Deterministic task data generator |
| `mock_ollama.py` | Zero-latency stand-in for the Ollama HTTP API |
| `report.py` | JSON to Markdown tables |
| `run_linux.sh`, `run_macos.sh` | One-command full runs |
| `results/` | Committed raw results (JSON) and rendered tables |
