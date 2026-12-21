#!/usr/bin/env python3
"""Pull request rules for CI.

- The description names a charter job and a spec (or explains why none applies).
- Changes to locked tests need the `tests-approved` label, set by a maintainer.
- Every commit carries a `Signed-off-by: Name <email>` line (DCO, CONTRIBUTING.md) whose email is
  the author's or the committer's. Merge commits and commits by GitHub bots (Dependabot,
  github-actions) are exempt; the bots cannot sign.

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
SIGNOFF = re.compile(r"^Signed-off-by:\s*\S.*<([^<>\s]+)>\s*$", re.MULTILINE | re.IGNORECASE)


def unsigned_commits(base: str, head: str, cwd=ROOT) -> list[str]:
    """Commits in base..head (no merges, no GitHub bots) without a matching Signed-off-by line."""
    out = subprocess.check_output(
        ["git", "log", "--no-merges", "--format=%H%x1f%ae%x1f%ce%x1f%s%x1f%B%x1e", f"{base}..{head}"],
        cwd=cwd, text=True,
    )
    bad = []
    for entry in filter(str.strip, out.split("\x1e")):
        sha, author, committer, subject, message = entry.strip("\n").split("\x1f", 4)
        if author.endswith("[bot]@users.noreply.github.com"):
            continue
        emails = {e.lower() for e in SIGNOFF.findall(message)}
        if not emails & {author.lower(), committer.lower()}:
            bad.append(f"{sha[:8]} {subject}")
    return bad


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
        for commit in unsigned_commits(base, head):
            errors.append(
                f"Commit without a matching 'Signed-off-by:' line (use `git commit -s`; "
                f"to fix an existing commit, `git rebase --signoff`): {commit}"
            )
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
