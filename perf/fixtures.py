"""Deterministic task fixtures for the perf harness.

Generates a todos.json that passes lib/validate-todos.js and resembles a
long-lived real user's data: mostly short tasks, some with notes, a fifth
with an AI plan (markdown) and generated action items.

    python3 perf/fixtures.py 1000 out/todos.json
"""
import json
import random
import sys
import time
import uuid

STAGES = ["brainstorm", "planning", "development", "refinement", "testing", "done"]
PRIORITIES = ["high", "medium", "low"]
WORDS = (
    "refactor update write design review plan ship test fix deploy migrate "
    "draft invoice garden recipe budget email client server database schema "
    "onboarding dashboard newsletter backup photos taxes report meeting notes "
    "kitchen garage bike portfolio resume interview research prototype launch"
).split()

PLAN_TEMPLATE = """## Goal
{goal}

## Scope
- MVP: {a}
- Later: {b}

## Tech Stack
- {c}

## Phases
1. {d}
2. {e}
3. {f}

## Risks
- {g}
"""


def sentence(rng, lo, hi):
    words = [rng.choice(WORDS) for _ in range(rng.randint(lo, hi))]
    return " ".join(words).capitalize()


def make_todo(rng, i, base_ms):
    created = base_ms - rng.randint(0, 90) * 86_400_000
    todo = {
        "id": str(uuid.UUID(int=rng.getrandbits(128))),
        "text": sentence(rng, 3, 12),
        "completed": rng.random() < 0.25,
        "priority": rng.choice(PRIORITIES),
        "inProgress": rng.random() < 0.1,
        "stage": rng.choice(STAGES),
        "order": i,
        "createdAt": created,
    }
    if rng.random() < 0.4:
        todo["notes"] = " ".join(sentence(rng, 5, 20) + "." for _ in range(rng.randint(1, 8)))
    if rng.random() < 0.05:
        # Soft-deleted within the last week, so the app's 30-day trash cleanup keeps it.
        todo["deletedAt"] = time.strftime(
            "%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(base_ms / 1000 - rng.randint(0, 7) * 86400)
        )
    if rng.random() < 0.3:
        todo["subtasks"] = [
            {"id": str(uuid.UUID(int=rng.getrandbits(128))), "text": sentence(rng, 2, 6),
             "completed": rng.random() < 0.5, "createdAt": created}
            for _ in range(rng.randint(1, 5))
        ]
    if rng.random() < 0.2:
        todo["brainstormResult"] = PLAN_TEMPLATE.format(
            **{k: sentence(rng, 6, 18) for k in "goal a b c d e f g".split()}
        )
        todo["actionItems"] = [
            {"id": str(uuid.UUID(int=rng.getrandbits(128))), "text": sentence(rng, 4, 10),
             "hoursNeeded": rng.randint(1, 8), "completed": rng.random() < 0.3, "order": j,
             "children": [{"id": str(uuid.UUID(int=rng.getrandbits(128))), "text": sentence(rng, 3, 8),
                           "completed": False} for _ in range(rng.randint(0, 3))]}
            for j in range(rng.randint(5, 10))
        ]
    return todo


def generate(n, seed=42, base_ms=None):
    rng = random.Random(seed)
    # Fixed base timestamp keeps fixtures byte-identical across runs, but it
    # must be recent enough that trash items are not auto-purged.
    base_ms = base_ms or int(time.time() // 86400 * 86400 * 1000)
    return [make_todo(rng, i, base_ms) for i in range(n)]


if __name__ == "__main__":
    n, out = int(sys.argv[1]), sys.argv[2]
    with open(out, "w") as f:
        json.dump(generate(n), f, indent=2)
