#!/usr/bin/env python3
"""Line coverage per crate (ADR-0025).

Reads the JSON that `cargo llvm-cov --json --summary-only` writes, adds up the lines of each
`crates/<crate>/src` file, prints a table and, if `goals/budgets.toml` gives a crate a floor, exits
non-zero when its coverage is below it. Without a floor it only reports.

    python3 tools/coverage-report.py [coverage.json]       # default target/coverage.json

Thresholds, in `goals/budgets.toml` (both optional):

    [testing]
    line_coverage_goal_core = 0.90         # shown as a goal; never fails a run (default 0.90)
    [testing.line_coverage_min]
    ingest = 0.93                          # a floor per crate: set from the first report, only rises

Line coverage says which code the tests run, not whether they check it: the mutation score is the
gate for quality (tools/mutation-score.py).
"""

import json
import os
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
BUDGETS = ROOT / "goals" / "budgets.toml"
DEFAULT_GOAL = 0.90
CRATE_SOURCE = re.compile(r"(?:^|/)crates/([^/]+)/src/")


def per_crate(coverage: dict) -> dict:
    """{crate: {"count": lines, "covered": lines run}} from llvm-cov's JSON export."""
    crates: dict = {}
    for export in coverage.get("data", []):
        for file in export.get("files", []):
            found = CRATE_SOURCE.search(file["filename"].replace("\\", "/"))
            if not found:
                continue
            lines = file["summary"]["lines"]
            entry = crates.setdefault(found.group(1), {"count": 0, "covered": 0})
            entry["count"] += lines["count"]
            entry["covered"] += lines["covered"]
    return crates


def ratio(entry: dict) -> float | None:
    return entry["covered"] / entry["count"] if entry["count"] else None


def report(crates: dict, budgets: dict) -> tuple[str, bool]:
    """A Markdown report and whether every crate with a floor is at or above it."""
    testing = budgets.get("testing", {})
    goal = float(testing.get("line_coverage_goal_core", DEFAULT_GOAL))
    floors = testing.get("line_coverage_min", {})
    lines = [
        "| Crate | Lines | Covered | Coverage | Goal | Floor | Result |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    ok = True
    for name in sorted(crates):
        entry = crates[name]
        value = ratio(entry)
        floor = floors.get(name)
        if floor is not None and (value is None or value < float(floor)):
            result, ok = "FAIL", False
        elif floor is not None:
            result = "pass"
        else:
            result = "reported"
        shown = "no code" if value is None else f"{value:.1%}"
        below = "" if value is None or value >= goal else " (below goal)"
        floor_shown = "none" if floor is None else f"{float(floor):.1%}"
        lines.append(
            f"| {name} | {entry['count']} | {entry['covered']} | {shown}{below} | {goal:.0%} "
            f"| {floor_shown} | {result} |"
        )
    if not crates:
        lines.append("| (no crate sources in the report) | | | | | | |")
    return "\n".join(lines) + "\n", ok


def main(argv: list[str]) -> int:
    path = pathlib.Path(argv[1] if len(argv) > 1 else "target/coverage.json")
    if not path.is_file():
        print(f"{path} not found: did cargo llvm-cov run?", file=sys.stderr)
        return 1
    budgets = tomllib.loads(BUDGETS.read_text(encoding="utf-8"))
    text, ok = report(per_crate(json.loads(path.read_text(encoding="utf-8"))), budgets)
    print(text)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as handle:
            handle.write("## Line coverage\n\n" + text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
