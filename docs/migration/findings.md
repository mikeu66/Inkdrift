# Findings

Numbers are from the committed results in [`perf/results/`](../../perf/results/).

Problems found while measuring the Electron baseline. Under the strict-port rule ([ADR 0001](adr/0001-target-architecture.md)), bugs and limits are **carried through the port on purpose** and fixed in Phase 3. That way the before/after comparison measures the migration only, and each fix gets its own measured result.

| ID | Finding | Severity | Plan |
|---|---|---|---|
| F-01 | Infinite CSS animations keep the CPU busy while idle | High (battery, heat) | Phase 3 |
| F-02 | Saving fails once task data passes 10 MB; edits are silently lost on quit | High (data loss) | Phase 3 |
| F-03 | Every change re-renders the whole list; cost grows linearly with task count | Medium | Phase 2 / 3 |
| F-04 | Packaged app ships docs, tests, benchmarks and images to every user | Low (size) | Fixed by Phase 1 |
| F-05 | Memory peaks at 2.3 GB PSS when working with 10,000 tasks | Medium | Measure in Phase 1 |
| F-06 | Electron fetches spell-check dictionaries from Google at startup on Linux and Windows | Low (privacy) | Fixed by Phase 1 |
| F-07 | Saving an API key reports success even when it was not saved | Medium | Phase 3 |
| F-08 | Docs say Ollama URLs are limited to localhost; the code accepts any http(s) host | Low | Phase 3 |
| F-09 | On Linux without a keyring the API key is stored base64-encoded, and Settings then shows "no key" | Low | Phase 3 |

F-01 to F-06 were found while measuring the baseline (Phase 0); F-07 to F-09 while porting each line of `main.js` (Phase 1).

---

## F-01: Infinite CSS animations keep the CPU busy while idle

**Evidence.** With the app idle and no tasks, the process tree uses **138% of one core** on Linux. Pausing CSS animations through the harness drops that to **0.2%**. Per-process numbers show where it goes: the GPU/compositor process uses about 96% and the renderer about 42%.

**Cause.** `styles.css` runs five infinite `gradientShift` animations: on `body`, `h1`, `.nav-btn.active`, `.in-progress-header` and `.in-progress-section`. They animate `background-position`, which the compositor can't move on its own, so the page repaints every frame, forever. The `body` one covers the whole window.

**Caveat.** The Linux VM has no GPU, so Chromium paints in software and this is a worst case. The macOS run will show the real-hardware cost, which should be smaller but still well above zero.

**Plan.** Keep it through Phase 1 (the same CSS runs in both apps, so the comparison stays fair). Phase 3 options: animate `transform` or `opacity` on a pseudo-element (compositor only), pause when the window is hidden or blurred, and respect `prefers-reduced-motion`.

## F-02: Saving fails above 10 MB, so edits are lost

**Evidence.** At 10,000 realistic tasks (11.7 MB of JSON), the save benchmark fails with `Todos data too large (max 10MB)`.

**Cause.** Two limits disagree:
- `lib/validate-todos.js` allows up to 10,000 tasks, with notes up to 50k characters and plans up to 100k characters each.
- `preload.js` rejects any save whose JSON is over 10 MB.

A heavy user can therefore load their data fine and then be unable to save. `saveTodos()` in `app.js` catches the error and shows a "Failed to save tasks" message, but the app keeps running on in-memory state, so **every change after that point is lost on quit**. Import has the same 10 MB cap.

**Plan.** Port the limit exactly in Phase 1 (a test will pin the behavior). In Phase 3, make the two limits agree (for example, size-based only) and add a test at the boundary.

## F-03: Full re-render on every change

**Evidence.** Rendering the list view takes a median **64 ms at 1,000 tasks, 319 ms at 5,000 and 678 ms at 10,000**, which is linear. Every mutation (checking a box, renaming, reordering) calls `render()` and `saveTodos()`. At 5,000 tasks a single checkbox click costs about 319 ms of rendering plus 131 ms of saving, which is clearly noticeable lag.

**Cause.** `renderListView()` clears `innerHTML` and rebuilds every row and its event listeners. Saving serializes, validates and rewrites the entire file.

**Plan.** Phase 1 keeps the JS UI, so render time should not change (a useful control: if it does, the webview is the cause). Phase 2's fine-grained reactivity in Leptos addresses it directly. Incremental or debounced saves belong in Phase 3.

## F-04: Packaged app ships non-app files

**Evidence.** `app.asar` is 7.2 MB for about 300 KB of app source. Extracting it shows `docs/` (1.7 MB, including the README's `demo.gif` and screenshot), `logo.png` (0.7 MB), `benchmark/`, `test/` and `CLAUDE.MD`. The rest is mostly `node_modules` (the Anthropic SDK and its polyfills).

**Cause.** `package.json` has no `build.files` list, so electron-builder packs everything in the repo except dev dependencies.

**Plan.** None needed: Tauri bundles only the frontend directory it is given. (The perf harness itself is excluded from the Electron build, so it doesn't inflate the baseline.)

## F-05: Memory peaks at 2.3 GB with 10,000 tasks

**Evidence.** Idle PSS grows from 318 MB (no tasks) to 621 MB (10,000 tasks). Under the workload, PSS peaks at **585 MB at 1,000 tasks, 1.34 GB at 5,000 and 2.34 GB at 10,000**.

**Cause (likely).** Each load or save copies the whole task list several times: as a JS object graph, through structured clone over IPC, as a JSON string, and in Node's heap. Garbage collection lags behind repeated calls.

**Plan.** Phase 1 measures the same workload with `serde_json` on the Rust side; this is where the biggest backend win is expected.

## F-06: Startup network call to Google (Linux and Windows)

**Evidence.** Each launch in the Linux VM tried to reach `redirector.gvt1.com` (blocked by the VM's network policy).

**Cause.** Electron's built-in spellchecker downloads Hunspell dictionaries from Google's CDN on Linux and Windows. macOS uses the system spellchecker, so it does not happen there.

**Plan.** None needed: Tauri uses the OS webview's own spellchecker.

## F-07: A failed API key save is reported as success

**Evidence.** In `main.js`, `save-api-key` does `const saved = saveApiKeySecure(key); if (!saved) throw ...`. But `saveApiKeySecure` returns an object (`{ saved, encrypted }`), and an object is always truthy, so the check can never fire. If writing the key fails, the UI still says it was saved.

**Plan.** Ported as is (with a comment in `lib.rs`); Phase 3 checks `result.saved` and shows the error.

## F-08: Ollama URL check is looser than documented

**Evidence.** `docs/ARCHITECTURE.md` says the Ollama base URL is "validated (localhost-style URLs only)". `validateOllamaBaseUrl` only checks that it is a valid http or https URL, so any remote host is accepted, and prompts (including task notes) are sent there.

**Plan.** Phase 3 decides between restricting to loopback and private addresses, or correcting the docs. Either way the user chooses the URL, so this is documentation drift rather than a vulnerability.

## F-09: Linux without a keyring stores the key base64-encoded

**Evidence.** Electron 39 refuses its `basic_text` encryption backend unless the app opts in with `safeStorage.setUsePlainTextEncryption(true)`, which InkDrift does not. So `isEncryptionAvailable()` is false, and the key goes to `key-fallback.dat` as base64. The Settings screen then reports no key, because `hasSecureKeyFile()` only looks for `secure-key.bin`, even though AI features work. Found while generating the OSCrypt test vector for Phase 1.

**Plan.** Ported as is (the Rust app falls back the same way when no keychain is available). Linux is not a release target, so this is low priority for Phase 3.
