# Phase 1: Rust backend behind the unchanged UI

**Goal:** replace Electron's Node.js main process with a Rust (Tauri v2) backend, without changing a single line of the UI code, and prove the two backends behave the same.

**Result:** the Tauri build passes the same end-to-end checks as the Electron build, the Rust validator agrees with the JS original on 40,000 randomized inputs, and the measured before/after numbers are in [Phase 1 results](1-results.md).

## Architecture

```
Electron                                   Tauri
─────────────────────────────────          ─────────────────────────────────
main.js       Node.js main process   ──▶   src-tauri/src/*.rs   Rust commands
preload.js    contextBridge API      ──▶   bridge/tauri-bridge.js (same API,
                                             on top of invoke())
app.js, index.html, styles.css       ══    unchanged (staged by scripts/stage-ui.js)
Chromium renderer + Node runtime     ──▶   OS webview: WKWebView (macOS),
                                             WebKitGTK (Linux), WebView2 (Windows)
```

`app.js` keeps calling `window.electronAPI.saveTodos(...)`. In the Tauri build that object comes from `tauri-bridge.js`, which applies the same input checks as `preload.js` and forwards to a Rust command returning the same JSON shape. The UI cannot tell which backend it is talking to, and that is what makes the before/after comparison like for like.

## Module map

| Electron (JavaScript) | Lines | Tauri (Rust) | Lines (code + inline tests) |
|---|---:|---|---:|
| `lib/validate-todos.js` | 115 | `validate.rs` | 188 + 211 |
| `main.js` storage and settings | ~120 | `storage.rs` (includes the JS-compatible JSON writer) | 167 + 81 |
| `main.js` Claude and Ollama | ~300 | `ai.rs` | 352 + 73 |
| `main.js` `safeStorage` key handling | ~170 | `keys.rs` + `oscrypt.rs` (adds the legacy key import) | 153 + 113 |
| `main.js` IPC handlers, window, security | ~190 | `lib.rs` | 513 + 43 |
| `main.js` perf hook | 37 | `perf.rs` | 43 |
| `preload.js` | 82 | `bridge/tauri-bridge.js` | 79 |
| | | `scripts/stage-ui.js` (build step) | 36 |

The Rust is longer: explicit types, explicit error paths, and two things the JS never needed (decrypting Electron's key format, and reproducing `JSON.stringify` byte for byte).

## How parity was proven

Three layers, each run in CI ([`.github/workflows/rust.yml`](../../../.github/workflows/rust.yml)):

1. **Unit tests (44).** The 12 JS validator tests ported 1:1, plus tests that pin JavaScript semantics, storage round trips, AI defaults and error formats, the rate limiter, import formats, the navigation guard and key decryption.
2. **Differential testing** ([`scripts/parity/differential.py`](../../../scripts/parity/differential.py)). Generates thousands of task lists by mutating realistic fixtures (wrong types, `null`s, lengths at the UTF-16 boundary, Unicode whitespace, unknown keys, damaged nested items) and runs each through **both** the original `lib/validate-todos.js` and the Rust port. It requires the same verdict, the same error message, and byte-identical saved JSON. Result: **0 mismatches in 40,000 cases** (two seeds of 20,000).
3. **End-to-end UI checks** ([`scripts/parity/e2e_ui.js`](../../../scripts/parity/e2e_ui.js)). Injected into the running app through the perf hook, so the **identical script** drives both builds: load tasks from disk, add, complete, notes autosave, AI action items (JSON path), brainstorm chat, Ollama settings, backend rejection of invalid data, and the files left on disk. **Electron 11/11, Tauri 11/11.**

### Bugs the differential test caught in the port

Both would have slipped past hand-written tests:

- **`-0` and number formatting.** `serde_json` writes `-0.0`, `2.0` and `1e300`; `JSON.stringify` writes `0`, `2` and `1e+300`. Saved files would have differed from Electron's. Fixed with a custom `serde_json` formatter that implements JavaScript's `Number.prototype.toString` (`storage.rs`, `js_number`), checked against Node's output.
- **`typeof [] === 'object'`.** In JS an array passes the "must be an object" check and then fails on "text must be a string". The first port rejected it with "must be an object". Both reject, but with a different message, and the differential test requires identical messages.

## Things that were not obvious

| Problem | What happened | Fix |
|---|---|---|
| Tauri refuses a frontend folder containing `node_modules/` | The UI loads `marked` and `DOMPurify` from `node_modules/` | `stage-ui.js` copies exactly the 6 files the page loads into `ui-dist/` and rewrites the two vendor paths |
| The CSP silently slows IPC | The page's `default-src 'self'` blocks Tauri's custom-protocol IPC (`ipc:`), and Tauri quietly falls back to slower `postMessage` IPC | Add `connect-src 'self' ipc: http://ipc.localhost` to the staged page only |
| WebKit's coarse timer | WebKit rounds `performance.now()` to 1 ms (Chromium: 0.1 ms), so sub-millisecond calls read as 0 or 1 ms | The benchmark times batches of calls (sized to take at least about 10 ms) and divides; Electron was re-measured with the same method |
| Electron's Linux `safeStorage` needs an opt-in | Electron 39 refuses its `basic_text` backend unless `setUsePlainTextEncryption(true)` is called. So on Linux without a keyring, the old app always stored the API key as base64 (`key-fallback.dat`) | The Rust app reads that file, and the test vector was generated with the opt-in |
| `cargo build` is not `tauri build` | The CLI adds the `tauri/custom-protocol` feature; a plain cargo build produces a differently configured binary | All builds and measurements go through the CLI |
| WebKitGTK without a GPU | With no GPU, WebKitGTK composites through Mesa's software OpenGL, which costs far more CPU and memory than Chromium's software fallback | Linux is measured both as shipped and with `WEBKIT_DISABLE_COMPOSITING_MODE=1` (see results) |

## Deliberate differences from the Electron backend

The strict-port rule ([ADR 0001](../adr/0001-target-architecture.md)) means bugs and limits are copied, not fixed. These are the only intentional differences:

| Case | Electron | Tauri | Why |
|---|---|---|---|
| An action item that is `null` | Validator crashes with a `TypeError` (data still rejected) | Rejected with a normal validation message | Copying a crash is not useful; both reject |
| Integers above 2^53 in `todos.json` | Rounded by `JSON.parse` | Preserved exactly | Not reachable from the UI, which only writes JS numbers |
| A string with a lone UTF-16 surrogate | Saved | Rejected by `serde_json` at the IPC boundary | Rust strings must be valid Unicode; not reachable by typing |
| `.env` file loading (`dotenv`) | Loads `ANTHROPIC_API_KEY` from `.env` in the working directory | Reads the environment variable only | Development convenience only; packaged apps never had a `.env` |
| Error text for malformed JSON on import | V8's message | `serde_json`'s message | The error type (`INVALID_JSON`) is the same, and the UI shows it as is |

## Security: same guarantees, different mechanisms

| Electron setting | Tauri equivalent |
|---|---|
| `nodeIntegration: false`, `contextIsolation: true`, `sandbox: true` | The webview has no Node.js at all. JS can only call the app's registered commands. The capability file grants `core:default` only: no filesystem, shell, HTTP or dialog APIs are exposed to JS |
| `preload.js` input checks | Same checks in the bridge, **and** every command re-validates in Rust (the backend now also enforces the 10 MB save limit, which Electron only checked in the preload) |
| CSP `<meta>` tag | Same CSP (plus the IPC `connect-src`), also sent as a header by Tauri, with `freezePrototype` on |
| `setWindowOpenHandler` (http/https/mailto open externally, everything else denied) | `window.open` is routed to the `open_external` command with the same allowlist |
| `will-navigate` guard | `on_navigation` allows only the app's own origin |
| `safeStorage` (OS-encrypted file) | The OS keychain itself via the `keyring` crate; tests use a separate keychain entry so they can never touch a real key |
| DevTools only when `NODE_ENV=development` | Release builds ship without DevTools |
| Claude rate limiter (10/min, 60/h) | Same limits |

A possible later hardening step is Tauri's isolation pattern, which validates IPC messages in a sandboxed iframe before they reach Rust.

## Open items

- **Confirm the Keychain names on a real Mac** for the legacy key import (ADR 0003). The code tries the likely `inkdrift` and `InkDrift` variants.
- **macOS measurements** for both builds; these decide the headline numbers.
- **Remove Electron and tag `electron-final`** once the macOS run confirms the results.
