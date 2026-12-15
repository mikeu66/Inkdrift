### Codebase and dependencies

| Metric | linux-tauri |
|---|---:|
| App code, CSS (lines) | 2,543 |
| App code, HTML (lines) | 361 |
| App code, JavaScript (lines) | 1,932 |
| App code, Rust (lines) | 1,933 |
| App code, total (lines) | 6,769 |
| Test code (lines) | 333 |
| Unit tests | 44 |
| Direct runtime dependencies | 15 |
| Transitive runtime packages | 333 |
| All packages incl. dev/build | 354 |
| Dependency dir on disk | n/a |

### Build and package

| Metric | linux-tauri |
|---|---:|
| Clean dependency install | n/a |
| Package build | n/a |
| Installed app size (unpacked) | 6.9 MB |
| Files in installed app | 6 |
| Download (distributable) | deb 3.1 MB, AppImage 78.1 MB |
| Test suite wall time | 0.46 s |

### Startup (median, ms after process spawn)

| Metric | linux-tauri |
|---|---:|
| Cold: main process ready | 115 ms |
| Cold: page loaded | 842 ms |
| Cold: app initialised (tasks loaded + rendered) | 904 ms |
| Cold: first frame with content | 1,134 ms |
| Warm: main process ready | 74 ms |
| Warm: page loaded | 768 ms |
| Warm: app initialised (tasks loaded + rendered) | 825 ms |
| Warm: first frame with content | 1,059 ms |

### Memory (whole process tree)

| Metric | linux-tauri |
|---|---:|
| Processes | 3 |
| 0 tasks: idle PSS | 397 MB |
| 0 tasks: idle USS | 314 MB |
| 0 tasks: idle RSS | 548 MB |
| 0 tasks: peak PSS under workload | 417 MB |
| 1,000 tasks: idle PSS | 486 MB |
| 1,000 tasks: idle USS | 403 MB |
| 1,000 tasks: idle RSS | 637 MB |
| 1,000 tasks: peak PSS under workload | 660 MB |
| 5,000 tasks: idle PSS | 673 MB |
| 5,000 tasks: idle USS | 589 MB |
| 5,000 tasks: idle RSS | 824 MB |
| 5,000 tasks: peak PSS under workload | 953 MB |
| 10,000 tasks: idle PSS | 918 MB |
| 10,000 tasks: idle USS | 834 MB |
| 10,000 tasks: idle RSS | 1,069 MB |
| 10,000 tasks: peak PSS under workload | 1,250 MB |

### Idle CPU (% of one core, whole tree, 20 s window)

| Metric | linux-tauri |
|---|---:|
| 0 tasks: idle, as shipped | 239.5% |
| 0 tasks: idle, CSS animations paused | 0.1% |
| 1,000 tasks: idle, as shipped | 256.0% |
| 1,000 tasks: idle, CSS animations paused | 0.0% |
| 5,000 tasks: idle, as shipped | 226.9% |
| 5,000 tasks: idle, CSS animations paused | 0.1% |
| 10,000 tasks: idle, as shipped | 198.9% |
| 10,000 tasks: idle, CSS animations paused | 0.1% |

### Operation latency, ms: median (p95)

| Metric | linux-tauri |
|---|---:|
| 0 tasks: IPC round trip (no-op) | 0.6 (0.8) |
| 0 tasks: Load all tasks | 0.6 (1.1) |
| 0 tasks: Save all tasks | 1.1 (1.4) |
| 0 tasks: Render list view | 0.1 (0.4) |
| 0 tasks: AI request overhead (mock server) | 1.2 (2.2) |
| 1,000 tasks: IPC round trip (no-op) | 0.7 (1.3) |
| 1,000 tasks: Load all tasks | 20.0 (26.0) |
| 1,000 tasks: Save all tasks | 27.0 (29.0) |
| 1,000 tasks: Render list view | 113.0 (126.0) |
| 1,000 tasks: AI request overhead (mock server) | 1.5 (2.5) |
| 5,000 tasks: IPC round trip (no-op) | 1.0 (2.0) |
| 5,000 tasks: Load all tasks | 125.0 (162.0) |
| 5,000 tasks: Save all tasks | 178.0 (187.0) |
| 5,000 tasks: Render list view | 770.0 (828.0) |
| 5,000 tasks: AI request overhead (mock server) | 1.0 (3.0) |
| 10,000 tasks: IPC round trip (no-op) | 1.0 (2.0) |
| 10,000 tasks: Load all tasks | 264.0 (316.0) |
| 10,000 tasks: Save all tasks | fails: Todos data too large (max 10MB) |
| 10,000 tasks: Render list view | 2329.0 (2531.0) |
| 10,000 tasks: AI request overhead (mock server) | 1.0 (2.0) |

