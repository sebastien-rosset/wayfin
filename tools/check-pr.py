#!/usr/bin/env python3
"""Pull request rules for CI.

- The description names a charter job and a spec (or explains why none applies).
- The description names the issues it finishes (`Closes #N`) or advances (`Part of #N`), or says
  `Issues: none`. Text in HTML comments, such as the template's hints, does not count.
- Existing test files (patterns in `.claude/test-paths.txt`) that the pull request modifies or deletes
  are listed as a notice for the reviewer. Tests change with the code; this never fails the check.
- Every commit carries a `Signed-off-by: Name <email>` line (DCO, CONTRIBUTING.md) whose email is
  the author's or the committer's. Merge commits and commits by GitHub bots (Dependabot,
  github-actions) are exempt; the bots cannot sign.

Environment: PR_BODY, BASE_SHA, HEAD_SHA.
"""

import fnmatch
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
JOBS = {"plan", "navigate", "anchor", "review", "monitor", "none"}
ISSUES = re.compile(
    r"^(?:Issues:[ \t]*(?:none\b|.*#\d+)|(?:[-*][ \t]+)?(?:Closes|Part of)[ \t]+#\d+)",
    re.MULTILINE | re.IGNORECASE,
)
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


def changed_existing_tests(base: str, head: str, cwd=ROOT) -> list[str]:
    """Test files that exist on base and are modified or deleted in base...head.

    Test files are the glob patterns in `.claude/test-paths.txt`. Files the pull request adds are
    not listed. A rename counts as a deletion of the old path.
    """
    out = subprocess.check_output(
        ["git", "diff", "--name-status", "--no-renames", f"{base}...{head}"], cwd=cwd, text=True
    )
    patterns = [
        line.strip()
        for line in (cwd / ".claude" / "test-paths.txt").read_text().splitlines()
        if line.strip() and not line.startswith("#")
    ]
    touched = []
    for line in out.splitlines():
        status, _, path = line.partition("\t")
        if status[:1] in ("M", "D", "T") and any(fnmatch.fnmatch(path, p) for p in patterns):
            touched.append(path)
    return touched


def main() -> int:
    errors = []
    body = re.sub(r"<!--.*?-->", "", os.environ.get("PR_BODY", "") or "", flags=re.DOTALL)

    job = re.search(r"^Charter job:[ \t]*(\w+)", body, re.MULTILINE | re.IGNORECASE)
    if not job or job.group(1).lower() not in JOBS:
        errors.append("Description needs 'Charter job: Plan|Navigate|Anchor|Review|Monitor|None'.")
    spec = re.search(r"^Spec:[ \t]*(\S.*)$", body, re.MULTILINE | re.IGNORECASE)
    if not spec:
        errors.append("Description needs 'Spec: specs/NNNN-...' (or 'Spec: none, <reason>').")

    if not ISSUES.search(body):
        errors.append(
            "Description needs 'Closes #N' or 'Part of #N' for each issue it touches, or 'Issues: none'."
        )

    base, head = os.environ.get("BASE_SHA"), os.environ.get("HEAD_SHA")
    if base and head:
        touched = changed_existing_tests(base, head)
        for commit in unsigned_commits(base, head):
            errors.append(
                f"Commit without a matching 'Signed-off-by:' line (use `git commit -s`; "
                f"to fix an existing commit, `git rebase --signoff`): {commit}"
            )
        if touched:
            # A notice for the reviewer, not an error.
            print("::notice title=Existing tests changed::" + ", ".join(touched))
            print("Existing tests changed (the description should say why): " + ", ".join(touched))

    if errors:
        print("Pull request rules failed:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print("Pull request rules OK.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
