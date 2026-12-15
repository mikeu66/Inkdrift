"""Run the end-to-end UI checks (scripts/parity/e2e_ui.js) against a build.

    xvfb-run -a python3 scripts/parity/e2e.py --cmd dist/linux-unpacked/inkdrift --arg=--no-sandbox
    xvfb-run -a python3 scripts/parity/e2e.py --cmd src-tauri/target/release/inkdrift

Seeds an isolated data directory, launches the app with the e2e script
injected (same hook as the perf harness), prints one line per check, then
verifies the files left on disk with the original JS validator.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "perf"))
import mock_ollama  # noqa: E402

PORT = 11436
MOCK_REPLY = "What is the single most important goal for this project?"
NOW = int(time.time() * 1000)
TODOS = [
    {"id": "t1", "text": "Family recipe box", "completed": False, "priority": "high", "stage": "planning",
     "order": 0, "createdAt": NOW, "brainstormResult": "## Goal\nA recipe app for the family.\n"},
    {"id": "t2", "text": "Plant tomatoes", "completed": False, "priority": "medium", "order": 1, "createdAt": NOW},
    {"id": "t3", "text": "Old finished thing", "completed": True, "order": 2, "createdAt": NOW},
]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cmd", required=True)
    ap.add_argument("--arg", action="append", default=[])
    args = ap.parse_args()

    threading.Thread(target=mock_ollama.serve, args=(PORT,), daemon=True).start()
    data = Path(tempfile.mkdtemp(prefix="inkdrift-e2e-"))
    (data / "todos.json").write_text(json.dumps(TODOS, indent=2))
    mock_url = f"http://127.0.0.1:{PORT}"
    (data / "settings.json").write_text(json.dumps(
        {"aiProvider": "ollama", "ollamaBaseUrl": mock_url, "ollamaModel": "mock:latest"}))
    config = {"expectActive": ["Family recipe box", "Plant tomatoes"], "planTask": "Family recipe box",
              "mockReply": MOCK_REPLY, "mockUrl": mock_url}
    env = dict(os.environ, INKDRIFT_PERF_SCRIPT=str(ROOT / "scripts/parity/e2e_ui.js"),
               INKDRIFT_USER_DATA=str(data), INKDRIFT_PERF_CONFIG=json.dumps(config))

    proc = subprocess.Popen([args.cmd, *args.arg], env=env, stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, text=True)
    results = []
    try:
        for line in proc.stdout:
            if not line.startswith("INKDRIFT_PERF "):
                continue
            ev = json.loads(line[len("INKDRIFT_PERF "):])
            if ev["event"] == "check":
                results.append(ev)
                mark = "PASS" if ev["ok"] else "FAIL"
                print(f"  {mark}  {ev['name']}" + ("" if ev["ok"] else f"\n        {ev['error']}"), flush=True)
            elif ev["event"] == "done":
                break
    finally:
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()

    # Files on disk must still be valid for the original JS validator.
    check = subprocess.run(
        ["node", "-e", "require('./lib/validate-todos').validateTodos(JSON.parse(require('fs').readFileSync(process.argv[1],'utf8')))",
         str(data / "todos.json")], cwd=ROOT, capture_output=True, text=True)
    disk_ok = check.returncode == 0
    print(f"  {'PASS' if disk_ok else 'FAIL'}  todos.json on disk passes lib/validate-todos.js")
    settings = json.loads((data / "settings.json").read_text())
    settings_ok = settings.get("ollamaModel") == "mock:latest" and "anthropicApiKey" not in settings
    print(f"  {'PASS' if settings_ok else 'FAIL'}  settings.json on disk is as saved")
    shutil.rmtree(data, ignore_errors=True)

    passed = sum(r["ok"] for r in results) + disk_ok + settings_ok
    total = len(results) + 2
    print(f"{passed}/{total} checks passed")
    sys.exit(0 if passed == total and len(results) == 9 else 1)


if __name__ == "__main__":
    main()
