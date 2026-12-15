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
| Cold: main process ready | 387 ms |
| Cold: page loaded | 581 ms |
| Cold: app initialised (tasks loaded + rendered) | 584 ms |
| Cold: first frame with content | 621 ms |
| Warm: main process ready | 225 ms |
| Warm: page loaded | 362 ms |
| Warm: app initialised (tasks loaded + rendered) | 364 ms |
| Warm: first frame with content | 394 ms |

### Memory (whole process tree)

| Metric | linux-electron |
|---|---:|
| Processes | 6 |
| 0 tasks: idle PSS | 318 MB |
| 0 tasks: idle USS | 164 MB |
| 0 tasks: idle RSS | 615 MB |
| 0 tasks: peak PSS under workload | 334 MB |
| 1,000 tasks: idle PSS | 363 MB |
| 1,000 tasks: idle USS | 201 MB |
| 1,000 tasks: idle RSS | 670 MB |
| 1,000 tasks: peak PSS under workload | 585 MB |
| 5,000 tasks: idle PSS | 470 MB |
| 5,000 tasks: idle USS | 307 MB |
| 5,000 tasks: idle RSS | 779 MB |
| 5,000 tasks: peak PSS under workload | 1,337 MB |
| 10,000 tasks: idle PSS | 621 MB |
| 10,000 tasks: idle USS | 453 MB |
| 10,000 tasks: idle RSS | 936 MB |
| 10,000 tasks: peak PSS under workload | 2,335 MB |

### Idle CPU (% of one core, whole tree, 20 s window)

| Metric | linux-electron |
|---|---:|
| 0 tasks: idle, as shipped | 137.9% |
| 0 tasks: idle, CSS animations paused | 0.2% |
| 1,000 tasks: idle, as shipped | 140.0% |
| 1,000 tasks: idle, CSS animations paused | 0.3% |
| 5,000 tasks: idle, as shipped | 152.7% |
| 5,000 tasks: idle, CSS animations paused | 1.9% |
| 10,000 tasks: idle, as shipped | 185.3% |
| 10,000 tasks: idle, CSS animations paused | 0.1% |

### Operation latency, ms: median (p95)

| Metric | linux-electron |
|---|---:|
| 0 tasks: IPC round trip (no-op) | 0.2 (0.3) |
| 0 tasks: Load all tasks | 0.2 (0.4) |
| 0 tasks: Save all tasks | 0.5 (1.2) |
| 0 tasks: Render list view | 0.0 (0.1) |
| 0 tasks: AI request overhead (mock server) | 1.6 (5.2) |
| 1,000 tasks: IPC round trip (no-op) | 0.1 (0.5) |
| 1,000 tasks: Load all tasks | 20.8 (27.6) |
| 1,000 tasks: Save all tasks | 23.7 (29.8) |
| 1,000 tasks: Render list view | 64.0 (85.3) |
| 1,000 tasks: AI request overhead (mock server) | 1.5 (10.3) |
| 5,000 tasks: IPC round trip (no-op) | 0.3 (1.2) |
| 5,000 tasks: Load all tasks | 116.2 (148.4) |
| 5,000 tasks: Save all tasks | 130.7 (139.6) |
| 5,000 tasks: Render list view | 318.8 (432.1) |
| 5,000 tasks: AI request overhead (mock server) | 2.0 (10.5) |
| 10,000 tasks: IPC round trip (no-op) | 0.2 (0.4) |
| 10,000 tasks: Load all tasks | 240.8 (305.9) |
| 10,000 tasks: Save all tasks | fails: Todos data too large (max 10MB) |
| 10,000 tasks: Render list view | 677.7 (803.8) |
| 10,000 tasks: AI request overhead (mock server) | 5.3 (13.5) |

