#!/usr/bin/env bash
# Full InkDrift measurement run on macOS. Usage: perf/run_macos.sh [label]
#
# Takes ~10 minutes. The app window will open and close ~20 times: leave the
# machine alone, plugged in, with other apps closed, so the numbers are clean.
set -euo pipefail
cd "$(dirname "$0")/.."
LABEL="${1:-macos-electron}"

python3 -m venv .perf-venv
.perf-venv/bin/pip install --quiet psutil
command -v tokei >/dev/null || echo "note: 'brew install tokei' gives a per-language LOC breakdown"

# Cold-start runs call 'sudo -n purge'. Cache sudo now (or skip: cold runs are then omitted).
sudo -v || echo "no sudo: cold-start runs will be skipped"

# Local, unsigned build is fine for measuring.
export CSC_IDENTITY_AUTO_DISCOVERY=false
.perf-venv/bin/python perf/static_metrics.py --impl electron --label "$LABEL" --build

APP="$(ls -d dist/mac*/InkDrift.app | head -1)"
.perf-venv/bin/python perf/harness.py --impl electron --label "$LABEL" --cmd "$APP/Contents/MacOS/InkDrift"
.perf-venv/bin/python perf/report.py "$LABEL" > "perf/results/$LABEL.md"
echo "Done. Commit perf/results/$LABEL*.json and $LABEL.md, or send them over."
