#!/usr/bin/env bash
# Full InkDrift measurement run on macOS.
#
#   perf/run_macos.sh electron    -> perf/results/macos-electron*
#   perf/run_macos.sh tauri       -> perf/results/macos-tauri*   (needs Rust: https://rustup.rs)
#   perf/run_macos.sh both        -> both, Electron first
#
# Each run takes 10 to 15 minutes (Tauri adds a ~4 minute clean Rust build).
# The app window opens and closes ~20 times: leave the machine alone, plugged
# in, with other apps closed, so the numbers are clean.
set -euo pipefail
cd "$(dirname "$0")/.."
IMPL="${1:-electron}"

if [ "$IMPL" = both ]; then
    "$0" electron
    exec "$0" tauri
fi
case "$IMPL" in electron|tauri) ;; *) echo "usage: $0 electron|tauri|both" >&2; exit 2 ;; esac
LABEL="macos-$IMPL"

[ -d .perf-venv ] || python3 -m venv .perf-venv
.perf-venv/bin/pip install --quiet psutil
command -v tokei >/dev/null || echo "note: 'brew install tokei' gives a per-language LOC breakdown"
[ -d node_modules ] || npm ci

# Cold-start runs call 'sudo -n purge'. Cache sudo now (or skip: cold runs are then omitted).
sudo -v || echo "no sudo: cold-start runs will be skipped"

if [ "$IMPL" = electron ]; then
    export CSC_IDENTITY_AUTO_DISCOVERY=false   # local, unsigned build is fine for measuring
    .perf-venv/bin/python perf/static_metrics.py --impl electron --label "$LABEL" --build
    APP="$(ls -d dist/mac*/InkDrift.app | head -1)"
else
    command -v cargo >/dev/null || { echo "Rust is not installed: see https://rustup.rs" >&2; exit 1; }
    .perf-venv/bin/python perf/static_metrics.py --impl tauri --label "$LABEL" --build
    APP="$(ls -d src-tauri/target/release/bundle/macos/*.app | head -1)"
fi
EXE="$(ls "$APP"/Contents/MacOS/* | head -1)"
.perf-venv/bin/python perf/harness.py --impl "$IMPL" --label "$LABEL" --cmd "$EXE"
.perf-venv/bin/python perf/report.py "$LABEL" > "perf/results/$LABEL.md"
echo "Done. Commit perf/results/$LABEL*, or send them over."
