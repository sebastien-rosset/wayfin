#!/usr/bin/env python3
"""Plans a pull request's mutation run from `cargo mutants --list --json` (ADR-0025).

    python3 tools/mutation-plan.py mutants.json >> "$GITHUB_OUTPUT"

Writes `any` (whether there is a mutant to test), `shards` (the indexes, as JSON), `total` (how many
shards) and `packages` (the `--package` arguments of the unmutated run).
"""

import json
import math
import pathlib
import sys

# A shard builds the tree once (about 7 minutes) and then takes up to about 100 seconds a mutant of
# `engine` that builds, so 15 leaves room within the 30-minute limit.
PER_SHARD = 15
# More shards than this would hold every runner of the account for one pull request.
MOST_SHARDS = 36


def plan(mutants: list[dict]) -> dict[str, str]:
    total = min(MOST_SHARDS, math.ceil(len(mutants) / PER_SHARD))
    packages = sorted({mutant["package"] for mutant in mutants})
    return {
        "any": "true" if mutants else "false",
        "shards": json.dumps(list(range(total))),
        "total": str(total),
        "packages": " ".join(f"--package {name}" for name in packages),
    }


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: mutation-plan.py mutants.json", file=sys.stderr)
        return 2
    # cargo-mutants writes nothing at all for a diff that touches no source file.
    text = pathlib.Path(argv[1]).read_text(encoding="utf-8").strip()
    for key, value in plan(json.loads(text or "[]")).items():
        print(f"{key}={value}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
