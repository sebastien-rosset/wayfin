#!/usr/bin/env python3
"""Pull request rules for CI.

- The description names a charter job and a spec (or explains why none applies).
- Changes to locked tests need the `tests-approved` label, set by a maintainer.

Environment: PR_BODY, PR_LABELS (JSON list of names), BASE_SHA, HEAD_SHA.
"""

import fnmatch
import json
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
JOBS = {"plan", "navigate", "anchor", "review", "monitor", "none"}


def main() -> int:
    errors = []
    body = os.environ.get("PR_BODY", "") or ""
    labels = set(json.loads(os.environ.get("PR_LABELS", "[]") or "[]"))

    job = re.search(r"^Charter job:\s*(\w+)", body, re.MULTILINE | re.IGNORECASE)
    if not job or job.group(1).lower() not in JOBS:
        errors.append("Description needs 'Charter job: Plan|Navigate|Anchor|Review|Monitor|None'.")
    spec = re.search(r"^Spec:\s*(\S.*)$", body, re.MULTILINE | re.IGNORECASE)
    if not spec:
        errors.append("Description needs 'Spec: specs/NNNN-...' (or 'Spec: none, <reason>').")

    base, head = os.environ.get("BASE_SHA"), os.environ.get("HEAD_SHA")
    if base and head:
        changed = subprocess.check_output(
            ["git", "diff", "--name-only", f"{base}...{head}"], cwd=ROOT, text=True
        ).split()
        lock = ROOT / ".claude" / "locked-tests.txt"
        patterns = [
            line.strip()
            for line in lock.read_text().splitlines()
            if line.strip() and not line.startswith("#")
        ]
        touched = [f for f in changed if any(fnmatch.fnmatch(f, p) for p in patterns)]
        if touched and "tests-approved" not in labels:
            errors.append(
                "Locked tests changed without the 'tests-approved' label: " + ", ".join(touched)
            )

    if errors:
        print("Pull request rules failed:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print("Pull request rules OK.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
