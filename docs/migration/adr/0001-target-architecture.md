# ADR 0001: Target architecture is Tauri v2, in two phases

- **Status:** Accepted
- **Date:** 2026-12-15

## Context

InkDrift is an Electron 39 desktop app: a Node.js main process (`main.js`, about 1,000 lines) handles storage, settings, API keys and AI calls. A sandboxed Chromium renderer (`app.js`, about 2,300 lines of DOM code, plus `index.html` and `styles.css`) draws the UI. The two talk over 14 IPC channels exposed by `preload.js`.

The goal is a Rust rewrite that is measurably better, keeps every feature, and is documented well enough to serve as a portfolio case study. "Measurably" matters: every claim in the final write-up has to trace back to a reproducible benchmark (see [ADR 0002](0002-measurement-methodology.md)).

## Options considered

| | A. Tauri v2, keep the JS UI | B. Tauri v2 plus a Rust UI (Leptos or Dioxus, compiled to WebAssembly) | C. Native Rust UI (egui, iced, Slint) |
|---|---|---|---|
| What is rewritten | `main.js` and `preload.js` become Rust commands; `app.js` only has its IPC calls rewired | All of A, plus `app.js` and `index.html` as reactive Rust components | Everything, with the look rebuilt without CSS |
| Relative effort | 1x | about 2.5 to 3x | about 3 to 4x |
| Expected size and memory win | Large: Chromium and Node are no longer bundled; the OS webview is used instead | About the same as A (same webview); a WebAssembly bundle is often bigger and slower to start than plain JS | Largest: no webview at all |
| UI stays identical | Yes | Mostly (`styles.css` can be reused) | No |
| Rust depth shown | Backend only | Frontend and backend, shared types | Everything |
| Main risk | Webview differences (WebKit on macOS and Linux vs Chromium) | Rewriting about 2,300 lines of untested UI code | Visual redesign and accessibility from scratch |

## Decision

Use **Tauri v2**, delivered in two phases:

1. **Phase 1, option A.** Port the backend to Rust and keep the existing HTML/CSS/JS frontend. This gives a like-for-like comparison: the UI code is the same, so differences in the numbers come from the runtime and backend alone. Phase 1 is a complete, shippable result on its own.
2. **Phase 2, toward option B.** Move the UI to Leptos one view at a time, behind the same Tauri commands, measuring after each step. Whether to finish Phase 2 is decided from Phase 1 data and recorded in a later ADR.

Option C is rejected: it changes the product (look and feel), so its numbers could not be cleanly attributed to the language and runtime change.

## Rules that follow from this decision

- **Strict port.** No new features and no behavior changes during the migration, including known bugs and limits. They are logged in [findings](../findings.md) and fixed afterwards, so the before/after numbers measure the migration and nothing else.
- **The app works at every commit on `rust-rewrite`.** The Electron app stays runnable until the Tauri app reaches feature parity.
- **`electron-final` tag.** The last Electron commit is tagged so the baseline can always be rebuilt and re-measured.

## Consequences

- The frontend moves from Chromium to WKWebView (macOS) and WebKitGTK (Linux). CSS and JS differences between the engines must be tested, and the harness's `userAgent` field records which engine ran.
- There is no official Anthropic Rust SDK. The Messages API is called directly over HTTPS (`reqwest`), so request building, errors and retries become app code and need tests.
- `safeStorage` has no Tauri equivalent. Keys move to the OS keychain through the `keyring` crate, with a one-time import ([ADR 0003](0003-user-data-and-key-migration.md)).
