### Codebase and dependencies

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

### Build and package

| Metric | linux-electron | linux-tauri | linux-tauri-nocomp |
|---|---:|---:|---:|
| Clean dependency install | 4.4 s | n/a | n/a |
| Package build | 13.0 s | n/a | n/a |
| Installed app size (unpacked) | 290.4 MB | 6.9 MB | 6.9 MB |
| Files in installed app | 74 | 6 | 6 |
| Download (distributable) | AppImage 113.3 MB | deb 3.1 MB, AppImage 78.1 MB | deb 3.1 MB, AppImage 78.1 MB |
| Test suite wall time | 0.15 s | 0.46 s | 0.46 s |

### Startup (median, ms after process spawn)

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

### Memory (whole process tree)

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

### Idle CPU (% of one core, whole tree, 20 s window)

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

### Operation latency, ms: median (p95)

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

