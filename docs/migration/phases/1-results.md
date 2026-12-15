# Phase 1 results: Electron vs Tauri on Linux

Same UI code, same data, same harness. The only difference is the runtime and the backend. Raw data: [`perf/results/`](../../../perf/results/); method and limits: [ADR 0002](../adr/0002-measurement-methodology.md). macOS results are pending and will be added as a second set of columns.

Columns:
- **linux-electron:** the packaged Electron 39 app.
- **linux-tauri:** the packaged Tauri 2 app as shipped.
- **linux-tauri-nocomp:** the same binary with `WEBKIT_DISABLE_COMPOSITING_MODE=1`. This is a diagnostic, not a shipping configuration: it shows how much of WebKitGTK's cost on this GPU-less VM comes from compositing through software OpenGL.

## Summary

**The Rust backend is a clear win. On Linux, the webview is not.**

| | Electron | Tauri | Change |
|---|---:|---:|---:|
| Installed size | 290 MB | **6.9 MB** | **-98%** |
| Download | 113 MB (AppImage) | **3.1 MB** (.deb) | **-97%** |
| Processes per window | 6 | 3 | -50% |
| Backend process ready (warm) | 225 ms | **74 ms** | **-67%** |
| Backend process memory, idle (PSS) | 130 MB | **84 MB** | **-35%** |
| Peak memory, 10,000 tasks (PSS) | 2,335 MB | **1,250 MB** | **-46%** |
| AI request overhead, p95 (1,000 tasks) | 10.3 ms | **2.5 ms** | -76% |
| First frame with content (warm) | **394 ms** | 1,059 ms | +169% |
| Idle memory, whole app, no tasks (PSS) | **318 MB** | 397 MB | +25% |
| Render list view, 10,000 tasks | **678 ms** | 2,329 ms | +243% |
| Idle CPU as shipped (CSS animations, F-01) | **138%** | 240% | +74% |

Everything Rust controls got smaller or faster. Everything WebKitGTK controls (painting, layout, startup of the web process) got slower on this machine. That split is the main finding of Phase 1, and it is why the macOS run matters: macOS uses WKWebView, a different and much more heavily optimized port of WebKit that ships with the OS.

## Where the memory goes (idle, no tasks, PSS)

| | Electron | Tauri | Tauri, compositing off |
|---|---:|---:|---:|
| Backend (main process) | 130 MB | **84 MB** | 82 MB |
| Web engine (all other processes) | **193 MB** (5 processes) | 313 MB (2 processes) | **128 MB** (2 processes) |
| **Total** | **318 MB** | 397 MB | **211 MB** |

The Rust backend holds no JavaScript engine, so it is a third smaller even though it carries the full GTK/WebKit client libraries. The web engine is where Tauri loses on this VM, and two thirds of that loss is software-OpenGL compositing: turning compositing off takes WebKit from 313 MB to 128 MB, below Chromium's 193 MB.

## Hypotheses from the baseline, checked

From [00-baseline.md](../00-baseline.md#what-phase-1-is-expected-to-change), written before the port:

| Expectation | Result on Linux | Verdict |
|---|---|---|
| Installed size down sharply | 290 MB to 6.9 MB | Confirmed |
| Idle memory down substantially | Up 25% as shipped; down 34% with compositing off | Not on this VM; depends on the GPU (macOS pending) |
| Peak memory with large data down | 2,335 MB to 1,250 MB at 10,000 tasks | Confirmed |
| Warm start down | Backend ready 3x faster, but first frame 2.7x **slower** | Refuted for time-to-content on Linux; WebKitGTK's web process startup dominates |
| Load and save faster | Load about the same (241 vs 264 ms at 10,000 tasks); save 36% **slower** at 5,000 | Refuted (see below) |
| Render about the same | 1.8x to 3.4x slower, the same with compositing off | Refuted: WebKitGTK's DOM and layout are slower than Blink for this UI |
| Idle CPU as shipped still high | 240% (Electron 138%); 0.1% with animations paused | Confirmed, and worse |
| Build time up | Clean build 13 s to 199 s; incremental 79 s | Confirmed |

### Why saving got slower

A separate benchmark of the Rust steps alone ([`examples/bench_storage.rs`](../../../src-tauri/examples/bench_storage.rs)) shows where the 178 ms goes at 5,000 tasks (7.6 MB):

| Step | Rust (`serde_json::Value`) | Node.js (V8) |
|---|---:|---:|
| Parse JSON | 24.1 ms | 9.1 ms |
| Validate | 6.5 ms | 1.5 ms |
| Serialize (2-space, JS number format) | 11.8 ms | 16.0 ms |
| Write file | 3.1 ms | |
| **Backend total** | **45.5 ms** | |

So about 46 ms is Rust and about 130 ms is the webview side: the bridge's `JSON.stringify` for the 10 MB check, serializing the request, and moving 7.6 MB through WebKit's IPC.

Two lessons:
1. **Rust is not automatically faster at JSON.** V8's `JSON.parse` is extremely optimized. Parsing into a generic, order-preserving `Value` (needed to keep JavaScript's exact validation semantics and byte-identical output) costs 2.6x more.
2. **The Rust validator is 4x slower than the JS one** because it counts UTF-16 code units for every string to match JavaScript's `length`. Since a UTF-16 count is never larger than the UTF-8 byte count, the count can be skipped whenever the byte length is already under the limit. That is a pure speed-up with no behavior change, listed for Phase 3 together with typed deserialization after validation.

### Compositing off: why its latencies look broken

With compositing disabled, IPC and AI latencies jump to 20 to 140 ms. During the workload the app's infinite CSS animations ([F-01](../findings.md#f-01-infinite-css-animations-keep-the-cpu-busy-while-idle)) keep running, and without a compositor every animation frame is painted on the web process's main thread, the same thread that delivers IPC replies. This configuration is useful for memory and CPU diagnosis only.

## Codebase, dependencies and build

- **App code:** the Rust backend is 1,412 code lines plus 521 lines of inline tests. It replaces 892 code lines of JavaScript (`main.js`, `preload.js` and the validator, counted by tokei without comments or blanks); 150 of those come back as the bridge and staging script. See the [module map](1-tauri-backend.md#module-map).
- **Dependencies:** 333 Rust crates vs 46 npm runtime packages. The comparison flatters Electron: npm counts packages, but Electron itself (Chromium and Node.js, tens of millions of lines of C++) arrives as a single prebuilt binary. On Linux, most of the crate count is the GTK and WebKitGTK bindings.
- **Build:** a clean release build takes 199 s, mostly compiling 333 crates once (cached afterwards). The 79 s incremental release build comes from full LTO with one codegen unit, chosen for binary size; debug builds rebuild in seconds.
- **Download:** the 78 MB AppImage is large because an AppImage must bundle WebKitGTK itself; the 3.1 MB `.deb` uses the system's copy. On macOS, WKWebView is part of the OS, so the `.dmg` should be small.

## All measurements

#### Codebase and dependencies

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| App code, CSS (lines) | 2,543 | 2,543 | 2,543 |
| App code, HTML (lines) | 361 | 361 | 361 |
| App code, JavaScript (lines) | 2,824 | 1,932 | 1,932 |
| App code, Rust (lines) | n/a | 1,933 | 1,933 |
| App code, total (lines) | 5,728 | 6,769 | 6,769 |
| Test code (lines) | 102 | 333 | 333 |
| Unit tests | 22 | 44 | 44 |
| Direct runtime dependencies | 4 | 15 | 15 |
| Transitive runtime packages | 46 | 333 | 333 |
| All packages incl. dev/build | 342 | 354 | 354 |
| Dependency dir on disk | 365 MB | n/a | n/a |

#### Build and package

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| Clean dependency install | 4.4 s | n/a | n/a |
| Package build | 13.0 s | n/a | n/a |
| Installed app size (unpacked) | 290.4 MB | 6.9 MB | 6.9 MB |
| Files in installed app | 74 | 6 | 6 |
| Download (distributable) | AppImage 113.3 MB | deb 3.1 MB, AppImage 78.1 MB | deb 3.1 MB, AppImage 78.1 MB |
| Test suite wall time | 0.15 s | 0.46 s | 0.46 s |

#### Startup (median, ms after process spawn)

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| Cold: main process ready | 387 ms | 115 ms | 104 ms |
| Cold: page loaded | 581 ms | 842 ms | 771 ms |
| Cold: app initialised (tasks loaded + rendered) | 584 ms | 904 ms | 818 ms |
| Cold: first frame with content | 621 ms | 1,134 ms | 858 ms |
| Warm: main process ready | 225 ms | 74 ms | 71 ms |
| Warm: page loaded | 362 ms | 768 ms | 709 ms |
| Warm: app initialised (tasks loaded + rendered) | 364 ms | 825 ms | 762 ms |
| Warm: first frame with content | 394 ms | 1,059 ms | 805 ms |

#### Memory (whole process tree)

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| Processes | 6 | 3 | 3 |
| 0 tasks: idle PSS | 318 MB | 397 MB | 211 MB |
| 0 tasks: idle USS | 164 MB | 314 MB | 138 MB |
| 0 tasks: idle RSS | 615 MB | 548 MB | 350 MB |
| 0 tasks: peak PSS under workload | 334 MB | 417 MB | 216 MB |
| 1,000 tasks: idle PSS | 363 MB | 486 MB | 240 MB |
| 1,000 tasks: idle USS | 201 MB | 403 MB | 167 MB |
| 1,000 tasks: idle RSS | 670 MB | 637 MB | 379 MB |
| 1,000 tasks: peak PSS under workload | 585 MB | 660 MB | 423 MB |
| 5,000 tasks: idle PSS | 470 MB | 673 MB | 358 MB |
| 5,000 tasks: idle USS | 307 MB | 589 MB | 286 MB |
| 5,000 tasks: idle RSS | 779 MB | 824 MB | 498 MB |
| 5,000 tasks: peak PSS under workload | 1,337 MB | 953 MB | 569 MB |
| 10,000 tasks: idle PSS | 621 MB | 918 MB | 510 MB |
| 10,000 tasks: idle USS | 453 MB | 834 MB | 437 MB |
| 10,000 tasks: idle RSS | 936 MB | 1,069 MB | 650 MB |
| 10,000 tasks: peak PSS under workload | 2,335 MB | 1,250 MB | 1,121 MB |

#### Idle CPU (% of one core, whole tree, 20 s window)

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| 0 tasks: idle, as shipped | 137.9% | 239.5% | 102.7% |
| 0 tasks: idle, CSS animations paused | 0.2% | 0.1% | 0.0% |
| 1,000 tasks: idle, as shipped | 140.0% | 256.0% | 103.3% |
| 1,000 tasks: idle, CSS animations paused | 0.3% | 0.0% | 0.0% |
| 5,000 tasks: idle, as shipped | 152.7% | 226.9% | 103.7% |
| 5,000 tasks: idle, CSS animations paused | 1.9% | 0.1% | 0.0% |
| 10,000 tasks: idle, as shipped | 185.3% | 198.9% | 103.2% |
| 10,000 tasks: idle, CSS animations paused | 0.1% | 0.1% | 0.0% |

#### Operation latency, ms: median (p95)

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| 0 tasks: IPC round trip (no-op) | 0.2 (0.3) | 0.6 (0.8) | 23.0 (25.0) |
| 0 tasks: Load all tasks | 0.2 (0.4) | 0.6 (1.1) | 23.0 (30.0) |
| 0 tasks: Save all tasks | 0.5 (1.2) | 1.1 (1.4) | 20.0 (25.0) |
| 0 tasks: Render list view | 0.0 (0.1) | 0.1 (0.4) | 0.0 (0.0) |
| 0 tasks: AI request overhead (mock server) | 1.6 (5.2) | 1.2 (2.2) | 22.0 (23.0) |
| 1,000 tasks: IPC round trip (no-op) | 0.1 (0.5) | 0.7 (1.3) | 48.0 (92.0) |
| 1,000 tasks: Load all tasks | 20.8 (27.6) | 20.0 (26.0) | 98.0 (107.0) |
| 1,000 tasks: Save all tasks | 23.7 (29.8) | 27.0 (29.0) | 99.0 (111.0) |
| 1,000 tasks: Render list view | 64.0 (85.3) | 113.0 (126.0) | 123.0 (135.0) |
| 1,000 tasks: AI request overhead (mock server) | 1.5 (10.3) | 1.5 (2.5) | 43.0 (88.0) |
| 5,000 tasks: IPC round trip (no-op) | 0.3 (1.2) | 1.0 (2.0) | 108.0 (115.0) |
| 5,000 tasks: Load all tasks | 116.2 (148.4) | 125.0 (162.0) | 162.0 (184.0) |
| 5,000 tasks: Save all tasks | 130.7 (139.6) | 178.0 (187.0) | 212.0 (234.0) |
| 5,000 tasks: Render list view | 318.8 (432.1) | 770.0 (828.0) | 763.0 (789.0) |
| 5,000 tasks: AI request overhead (mock server) | 2.0 (10.5) | 1.0 (3.0) | 109.0 (121.0) |
| 10,000 tasks: IPC round trip (no-op) | 0.2 (0.4) | 1.0 (2.0) | 136.0 (143.0) |
| 10,000 tasks: Load all tasks | 240.8 (305.9) | 264.0 (316.0) | 284.0 (324.0) |
| 10,000 tasks: Save all tasks | fails: Todos data too large (max 10MB) | fails: Todos data too large (max 10MB) | fails: Todos data too large (max 10MB) |
| 10,000 tasks: Render list view | 677.7 (803.8) | 2329.0 (2531.0) | 2310.0 (2500.0) |
| 10,000 tasks: AI request overhead (mock server) | 5.3 (13.5) | 1.0 (2.0) | 141.0 (151.0) |

