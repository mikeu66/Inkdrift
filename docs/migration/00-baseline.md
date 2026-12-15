# Phase 0: Electron baseline

What InkDrift looks like before the migration: how big it is, what it is made of, and how it performs. The numbers come from [`perf/`](../../perf/README.md); definitions and limits are in [ADR 0002](adr/0002-measurement-methodology.md). Raw data: [`perf/results/`](../../perf/results/).

- **App version:** 1.0.0, Electron 39.8.10 (Chromium + Node.js 22)
- **Measured at commit:** `8c0bdb3` on branch `rust-rewrite`
- **Linux run:** 2026-12-15T01:10:11Z, Intel(R) Xeon(R) Processor @ 2.30GHz, 4 vCPU, 16 GB RAM, Xvfb, no GPU
- **macOS run:** pending (`perf/run_macos.sh`)

## Headline numbers (Linux)

| | |
|---|---|
| Installed size | **290 MB** (74 files); download 113 MB (AppImage) |
| Processes per window | **6** |
| Memory, idle, no tasks | **336 MB** PSS (616 MB RSS) |
| Memory, peak with 10,000 tasks | **2.36 GB** PSS |
| Warm start to first frame | **411 ms** (cold: 601 ms) |
| Idle CPU | **141%** of one core as shipped; 0.1% with CSS animations paused ([F-01](findings.md#f-01-infinite-css-animations-keep-the-cpu-busy-while-idle)) |
| Runtime dependencies | 4 direct, **46** transitive; 342 packages including build tools |

## Codebase inventory

| Part | File | Lines (code) | Role |
|---|---|---:|---|
| Main process | `main.js` | 779 | Storage, settings, API keys (`safeStorage`), Claude and Ollama calls, dialogs, 14 IPC handlers, window and navigation security |
| Bridge | `preload.js` | 82 | `contextBridge` API: 14 methods, input checks on each |
| Renderer | `app.js` | 1,770 | All UI: 6 views (list, detail, completed, trash, brainstorm, settings), state, about 140 functions |
| Shared logic | `lib/` (3 files) | 161 | Todo validation, stage list, JSON-array parsing of AI output |
| Markup and styles | `index.html`, `styles.css` | 361 + 2,543 | Dark and light themes, about 390 CSS rule blocks |
| Tests | `test/` (2 files) | 102 | 22 `node:test` unit tests covering `lib/` only; no UI or IPC tests |

Counts are for the original code, before the 37-line perf hook was added. Developed from January to July 2026 (68 commits on `main`).

### IPC surface (what the Rust backend must provide)

| Method | Channel | What it does |
|---|---|---|
| `loadTodos` / `saveTodos` | `load-todos`, `save-todos` | Read and write `todos.json`, validated on both sides |
| `exportTodos` / `importTodos` | `export-todos`, `import-todos` | Native save and open dialogs, JSON file I/O |
| `saveBrainstormFile` | `save-brainstorm-file` | Save dialog for a generated Markdown plan |
| `callClaude` | `call-claude` | AI request routed to Anthropic or Ollama; rate-limited for Anthropic |
| `checkClaudeAvailable` | `check-claude-available` | Is an AI provider ready (key present, or Ollama reachable) |
| `getSettings` / `saveAiSettings` | `get-settings`, `save-ai-settings` | Provider choice, Ollama URL and model |
| `saveApiKey` / `testApiKey` | `save-api-key`, `test-api-key` | Store the key encrypted; check it against the API |
| `listOllamaModels` / `testOllamaConnection` | `list-ollama-models`, `test-ollama-connection` | Ollama discovery |
| `getAppVersion` | `get-app-version` | Version string |

### Runtime dependencies

| Package | Used for | Rust replacement (planned) |
|---|---|---|
| `@anthropic-ai/sdk` | Claude Messages API | `reqwest` + `serde` (no official Rust SDK) |
| `marked` | Markdown rendering in the UI | Unchanged in Phase 1 (frontend); `pulldown-cmark` in Phase 2 |
| `dompurify` | Sanitizing rendered Markdown | Unchanged in Phase 1; `ammonia` in Phase 2 |
| `dotenv` | `ANTHROPIC_API_KEY` from `.env` in development | `std::env` (`dotenvy` if needed) |
| Electron `safeStorage` | Encrypting the API key | `keyring` (OS keychain), see [ADR 0003](adr/0003-user-data-and-key-migration.md) |

## Measurements (Linux)

#### Codebase and dependencies

| Metric | linux-electron |
|---|---:|
| App code, CSS (lines) | 2,543 |
| App code, HTML (lines) | 361 |
| App code, JavaScript (lines) | 2,824 |
| App code, total (lines) | 5,728 |
| Test code (lines) | 102 |
| Unit tests | 22 |
| Direct runtime dependencies | 4 |
| Transitive runtime packages | 46 |
| All packages incl. dev/build | 342 |
| Dependency dir on disk | 365 MB |

#### Build and package

| Metric | linux-electron |
|---|---:|
| Clean dependency install | 4.4 s |
| Package build | 13.0 s |
| Installed app size (unpacked) | 290.4 MB |
| Files in installed app | 74 |
| Download (distributable) | AppImage 113.3 MB |
| Test suite wall time | 0.15 s |

#### Startup (median, ms after process spawn)

| Metric | linux-electron |
|---|---:|
| Cold: main process ready | 381 ms |
| Cold: page loaded | 540 ms |
| Cold: app initialised (tasks loaded + rendered) | 560 ms |
| Cold: first frame with content | 601 ms |
| Warm: main process ready | 236 ms |
| Warm: page loaded | 379 ms |
| Warm: app initialised (tasks loaded + rendered) | 381 ms |
| Warm: first frame with content | 411 ms |

#### Memory (whole process tree)

| Metric | linux-electron |
|---|---:|
| Processes | 6 |
| 0 tasks: idle PSS | 336 MB |
| 0 tasks: idle USS | 201 MB |
| 0 tasks: idle RSS | 616 MB |
| 0 tasks: peak PSS under workload | 331 MB |
| 1,000 tasks: idle PSS | 381 MB |
| 1,000 tasks: idle USS | 237 MB |
| 1,000 tasks: idle RSS | 669 MB |
| 1,000 tasks: peak PSS under workload | 639 MB |
| 5,000 tasks: idle PSS | 488 MB |
| 5,000 tasks: idle USS | 343 MB |
| 5,000 tasks: idle RSS | 779 MB |
| 5,000 tasks: peak PSS under workload | 1,349 MB |
| 10,000 tasks: idle PSS | 640 MB |
| 10,000 tasks: idle USS | 491 MB |
| 10,000 tasks: idle RSS | 933 MB |
| 10,000 tasks: peak PSS under workload | 2,364 MB |

#### Idle CPU (% of one core, whole tree, 20 s window)

| Metric | linux-electron |
|---|---:|
| 0 tasks: idle, as shipped | 141.5% |
| 0 tasks: idle, CSS animations paused | 0.1% |
| 1,000 tasks: idle, as shipped | 139.8% |
| 1,000 tasks: idle, CSS animations paused | 0.6% |
| 5,000 tasks: idle, as shipped | 149.8% |
| 5,000 tasks: idle, CSS animations paused | 1.9% |
| 10,000 tasks: idle, as shipped | 190.2% |
| 10,000 tasks: idle, CSS animations paused | 0.1% |

#### Operation latency, ms: median (p95)

| Metric | linux-electron |
|---|---:|
| 0 tasks: IPC round trip (no-op) | 0.1 (0.3) |
| 0 tasks: Load all tasks | 0.1 (0.5) |
| 0 tasks: Save all tasks | 0.4 (4.0) |
| 0 tasks: Render list view | 0.0 (0.2) |
| 0 tasks: AI request overhead (mock server) | 2.0 (5.6) |
| 1,000 tasks: IPC round trip (no-op) | 0.1 (0.3) |
| 1,000 tasks: Load all tasks | 20.0 (28.9) |
| 1,000 tasks: Save all tasks | 22.3 (30.8) |
| 1,000 tasks: Render list view | 60.8 (87.1) |
| 1,000 tasks: AI request overhead (mock server) | 2.1 (5.7) |
| 5,000 tasks: IPC round trip (no-op) | 0.1 (0.3) |
| 5,000 tasks: Load all tasks | 117.3 (138.8) |
| 5,000 tasks: Save all tasks | 130.7 (144.4) |
| 5,000 tasks: Render list view | 324.6 (409.2) |
| 5,000 tasks: AI request overhead (mock server) | 1.6 (10.5) |
| 10,000 tasks: IPC round trip (no-op) | 0.1 (0.4) |
| 10,000 tasks: Load all tasks | 242.5 (310.8) |
| 10,000 tasks: Save all tasks | fails: Todos data too large (max 10MB) |
| 10,000 tasks: Render list view | 667.7 (793.6) |
| 10,000 tasks: AI request overhead (mock server) | 5.3 (22.8) |


### Where the memory goes (idle, no tasks)

Electron runs a full Chromium plus Node.js. One window means six processes:

| Process | RSS (MB) | PSS (MB) | USS (MB) |
|---|---:|---:|---:|
| main (inkdrift) | 208 | 147 | 118 |
| renderer | 139 | 84 | 47 |
| gpu / utility | 95 | 48 | 20 |
| utility:mojom | 70 | 27 | 12 |
| zygote (unsandboxed) | 52 | 14 | 1 |
| zygote | 52 | 14 | 1 |

The main process is the largest: it holds Node.js, V8 and the Anthropic SDK even when AI is never used. On Linux, Chromium forks its helpers from "zygote" processes, and the harness labels them by their parent. RSS adds up to roughly twice the PSS because shared libraries are counted once per process.

### Reading the results

- **Startup is dominated by the runtime, not the app.** Of the 411 ms warm start, 236 ms pass before the main process is even ready, and 143 ms go to creating the window and loading the page. The app's own init (loading tasks, first render) takes about 2 ms with no tasks.
- **IPC is not a bottleneck.** A no-op round trip takes 0.1 ms. Load and save time is serialization, validation and disk I/O, and it grows linearly: about 22 ms per 1,000 tasks.
- **Rendering is the slowest operation** at every data size ([F-03](findings.md#f-03-full-re-render-on-every-change)). Phase 1 should leave it unchanged, since it is the same JS.
- **AI overhead is about 2 ms** against a local mock, so the app adds almost nothing to a real model call (1 to 16 s in [benchmark/RESULTS.md](../../benchmark/RESULTS.md)).

## What Phase 1 is expected to change

Hypotheses, written down before the port so the results can confirm or refute them:

| Metric | Expectation | Why |
|---|---|---|
| Installed size | Down sharply (tens of MB instead of 290 MB) | No bundled Chromium or Node; the OS webview is used |
| Idle memory | Down substantially | No Node process; WebKit's process model is lighter |
| Peak memory with large data | Down | `serde_json` and no structured-clone copies in the backend |
| Warm start | Down | No Node bootstrap; native binary |
| Load and save | Faster | Rust JSON and validation |
| Render | About the same | Same JS, but a different engine (WebKit vs Blink) |
| Idle CPU, as shipped | Still high | Same CSS (F-01); WebKit's cost may differ |
| Build time | Up | Compiling Rust is slower than `npm ci` |
