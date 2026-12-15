# InkDrift: Electron to Rust migration

A documented, measured migration of InkDrift from Electron (Node.js + Chromium) to Rust with [Tauri v2](https://v2.tauri.app/). Every claim in these docs comes from a reproducible run of the harness in [`perf/`](../../perf/README.md), and the raw results are committed in [`perf/results/`](../../perf/results/).

## Status

| Phase | Scope | Status |
|---|---|---|
| **0. Baseline** | Measurement harness, Electron baseline on Linux and macOS, decision records | Linux done, macOS pending |
| **1. Tauri backend** | Rust backend behind the unchanged HTML/CSS/JS UI; Electron removed at the end | Ported and measured on Linux; macOS key import and measurements pending |
| **2. Rust UI** | Move the UI to Leptos one view at a time, measuring each step (go/no-go decided from Phase 1 data) | Not started |
| **3. Fix findings** | Fix the baseline issues deliberately carried through the port | Not started |

## Documents

| Document | What it covers |
|---|---|
| [00-baseline.md](00-baseline.md) | The app before the migration: inventory, size, startup, memory, CPU, latency |
| [findings.md](findings.md) | Problems found while measuring, and what happens to each |
| [ADR 0001: Target architecture](adr/0001-target-architecture.md) | Why Tauri v2, why in two phases, and the strict-port rule |
| [ADR 0002: Measurement methodology](adr/0002-measurement-methodology.md) | How every number is produced, and its limits |
| [ADR 0003: User data and key migration](adr/0003-user-data-and-key-migration.md) | How existing tasks and encrypted API keys carry over |
| [Phase 1: Tauri backend](phases/1-tauri-backend.md) | How the backend was ported, how parity was proven, and what was surprising |
| [Phase 1: Results](phases/1-results.md) | Electron vs Tauri, measured: size, memory, startup, CPU, latency, build |

## Phase 1 plan: Tauri backend, same UI

Each step leaves the app working, and its write-up lands in `phases/` when it's done.

| Step | Work | Proves |
|---|---|---|
| 1a | Scaffold `src-tauri/`, serve the existing frontend, add a JS shim that exposes `window.electronAPI` on top of Tauri `invoke`, port the perf hook | Same UI boots in WebKit; the harness measures both apps |
| 1b | Storage commands (`load_todos`, `save_todos`, settings) with `serde`; port `lib/validate-todos.js` to Rust with the existing tests as fixtures | Data is byte-compatible with the Electron app |
| 1c | Native dialogs: import, export, save brainstorm file | |
| 1d | AI providers: Ollama and the Anthropic Messages API over `reqwest`, timeouts, rate limiter | Same prompts and outputs; error messages match |
| 1e | API key storage in the OS keychain (`keyring`), plus the one-time legacy import from ADR 0003 | Existing users keep their key |
| 1f | Security parity: CSP, Tauri capabilities (least privilege), navigation and external-link rules; packaging (DMG) and CI | Nothing loosened compared with the Electron setup |
| 1g | Full measurement on Linux and macOS, results write-up, remove Electron, tag `electron-final` | The headline before/after numbers |

## Reproducing

```bash
perf/run_linux.sh      # Linux, headless
perf/run_macos.sh      # macOS
python3 perf/report.py linux-electron   # render tables from committed results
```
