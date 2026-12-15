#!/usr/bin/env bash
# Full InkDrift measurement run on Linux (headless via Xvfb). Usage: perf/run_linux.sh [label]
set -euo pipefail
cd "$(dirname "$0")/.."
LABEL="${1:-linux-electron}"
python3 -c "import psutil" 2>/dev/null || pip install --quiet psutil

python3 perf/static_metrics.py --impl electron --label "$LABEL" --build

# Chromium refuses to run as root without --no-sandbox.
EXTRA=()
[ "$(id -u)" = 0 ] && EXTRA+=(--arg=--no-sandbox)
xvfb-run -a -s "-screen 0 1280x800x24" \
    python3 perf/harness.py --impl electron --label "$LABEL" --cmd dist/linux-unpacked/inkdrift "${EXTRA[@]}"
python3 perf/report.py "$LABEL" > "perf/results/$LABEL.md"
