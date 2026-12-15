"""Differential test: lib/validate-todos.js vs the Rust port.

Generates N task lists by randomly mutating realistic fixtures (wrong types,
nulls, boundary lengths in UTF-16 units, Unicode whitespace, unknown keys,
nested action-item damage), runs every case through both implementations and
requires the same verdict, the same error message, and for valid input
byte-identical saved JSON.

    python3 scripts/parity/differential.py [N] [seed]
"""
import json
import random
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "perf"))
import fixtures  # noqa: E402

N = int(sys.argv[1]) if len(sys.argv) > 1 else 5000
rng = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)

FIELDS = ["id", "text", "completed", "notes", "priority", "inProgress", "createdAt", "subtasks", "stage",
          "deletedAt", "order", "brainstormResult", "actionItems", "manualActionItems"]
WEIRD = [None, 0, -1, 1.5, -0.0, 2.0, 1e21, 1e300, 1.5e-7, 123456.789, "", " ", "　﻿\n\t", "😀" * 5000, "😀" * 5000 + "x",
         "x" * 10000, "x" * 10001, "x" * 50001, "x" * 100001, True, False, [], {}, [1, 2], {"a": 1},
         "high", "medium", "urgent", "planning", "shipping", "2026-01-01T00:00:00.000Z", "constructor",
         "\u0000", "Ünïcode ✓ \"q\"\\"]


def mutate_item(item):
    item = dict(item) if isinstance(item, dict) else item
    roll = rng.random()
    if not isinstance(item, dict) or roll < 0.3:
        return rng.choice(WEIRD + [None, {"text": "ok"}, [], [{"text": "x"}]])
    if roll < 0.6:
        item["children"] = rng.choice([None, "x", 5, [], [{"text": "c"}] * rng.choice([1, 50, 51]),
                                       [rng.choice(WEIRD)], [{"text": rng.choice(WEIRD)}]])
    return item


def mutate(todo):
    todo = dict(todo)
    for _ in range(rng.choice([0, 1, 1, 1, 2, 3])):
        op = rng.random()
        if op < 0.45:
            todo[rng.choice(FIELDS)] = rng.choice(WEIRD)
        elif op < 0.6:
            todo.pop(rng.choice(FIELDS), None)
        elif op < 0.7:
            todo[rng.choice(["evil", "__proto__", "constructor", "Text", "x"])] = 1
        elif op < 0.85 and isinstance(todo.get("actionItems"), list) and todo["actionItems"]:
            items = list(todo["actionItems"])
            i = rng.randrange(len(items))
            items[i] = mutate_item(items[i])
            todo["actionItems"] = items
        else:
            todo["subtasks"] = rng.choice([[], [{}] * 1001, [{}] * 1000, "x"])
    return todo


def make_case():
    base = fixtures.generate(rng.choice([1, 2, 3, 5]), seed=rng.randrange(1 << 30))
    roll = rng.random()
    if roll < 0.02:
        return rng.choice(WEIRD)  # not even an array
    if roll < 0.03:
        return [base[0]] * 10001
    todos = [mutate(t) if rng.random() < 0.6 else t for t in base]
    if rng.random() < 0.02:
        todos[rng.randrange(len(todos))] = rng.choice([[], [1], "x", 5, None])
    return todos


def is_known_deviation(js, rust):
    """Documented in validate.rs: for a null action item the JS validator
    crashes with a TypeError; the port rejects it with a normal message.
    Both reject the data, so nothing invalid is ever written."""
    return (not js["ok"] and not rust["ok"]
            and js["error"].startswith("Cannot read properties of null")
            and rust["error"].endswith("must be an object"))


def run(cmd, lines):
    p = subprocess.run(cmd, input="\n".join(lines) + "\n", capture_output=True, text=True, cwd=ROOT, check=True)
    return [json.loads(l) for l in p.stdout.splitlines()]


def main():
    subprocess.run(["cargo", "build", "--quiet", "--example", "validate_stdin"], cwd=ROOT / "src-tauri", check=True)
    mismatches, known, valid, batch = [], 0, 0, 500
    for start in range(0, N, batch):  # batches keep memory flat
        lines = [json.dumps(make_case(), ensure_ascii=False) for _ in range(min(batch, N - start))]
        js = run(["node", "scripts/parity/validate_stdin.js"], lines)
        rs = run([str(ROOT / "src-tauri/target/debug/examples/validate_stdin")], lines)
        assert len(js) == len(rs) == len(lines)
        for i, (a, b) in enumerate(zip(js, rs), start):
            valid += a["ok"]
            if a == b:
                continue
            if is_known_deviation(a, b):
                known += 1
            else:
                mismatches.append((i, a, b))
    print(f"{N} cases: {valid} valid, {N - valid} rejected; "
          f"{known} known deviation (JS crash on a null action item, Rust rejects cleanly); "
          f"{len(mismatches)} mismatches")
    for i, a, b in mismatches[:5]:
        print(f"case {i}:\n  js:   {json.dumps(a)[:300]}\n  rust: {json.dumps(b)[:300]}")
    sys.exit(1 if mismatches else 0)


if __name__ == "__main__":
    main()
