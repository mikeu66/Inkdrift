### Codebase and dependencies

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

### Build and package

| Metric | linux-electron |
|---|---:|
| Clean dependency install | 4.4 s |
| Package build | 13.0 s |
| Installed app size (unpacked) | 290.4 MB |
| Files in installed app | 74 |
| Download (distributable) | AppImage 113.3 MB |
| Test suite wall time | 0.15 s |

### Startup (median, ms after process spawn)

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

### Memory (whole process tree)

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

### Idle CPU (% of one core, whole tree, 20 s window)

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

### Operation latency, ms: median (p95)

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

