#!/usr/bin/env python3
"""Mutation score gate (ADR-0025).

Reads the `mutants.out/outcomes.json` that `cargo mutants` writes, computes each package's score,
compares it with its threshold in `goals/budgets.toml` and exits non-zero if any package is below.

    python3 tools/mutation-score.py [OUT_DIR]          # OUT_DIR defaults to mutants.out

score = caught / (caught + missed + timeouts). Unviable mutants (they do not compile) are left out.
A timeout counts as missed: the tests did not stop that mutant. Equivalent mutants are not excluded;
they count as missed, and the threshold leaves room for them (ADR-0025).

Thresholds, in `goals/budgets.toml`:

    [testing]
    mutation_score_min_core = 0.70        # every package without its own entry
    [testing.mutation_score_min]
    ingest = 0.85                         # optional, per package

`cargo mutants` itself exits 2 when a mutant survives; the mise task accepts that and lets this
script decide. A package with no viable mutant tested fails: a gate that checks nothing is not a gate.
"""

import json
import os
import pathlib
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
BUDGETS = ROOT / "goals" / "budgets.toml"

CAUGHT = "CaughtMutant"
MISSED = ("MissedMutant", "Timeout")
UNVIABLE = "Unviable"


def tally(outcomes: dict) -> dict:
    """{package: {"caught", "missed", "unviable", "survivors": [names]}} from outcomes.json."""
    packages: dict = {}
    for outcome in outcomes.get("outcomes", []):
        mutant = outcome.get("scenario", {})
        if not isinstance(mutant, dict) or "Mutant" not in mutant:
            continue  # the unmutated baseline run
        info = mutant["Mutant"]
        entry = packages.setdefault(
            info["package"], {"caught": 0, "missed": 0, "unviable": 0, "survivors": []}
        )
        summary = outcome.get("summary")
        if summary == CAUGHT:
            entry["caught"] += 1
        elif summary in MISSED:
            entry["missed"] += 1
            entry["survivors"].append(info["name"])
        elif summary == UNVIABLE:
            entry["unviable"] += 1
    return packages


def score(entry: dict) -> float | None:
    tested = entry["caught"] + entry["missed"]
    return entry["caught"] / tested if tested else None


def threshold(budgets: dict, package: str) -> float:
    testing = budgets["testing"]
    return float(testing.get("mutation_score_min", {}).get(package, testing["mutation_score_min_core"]))


def report(packages: dict, budgets: dict) -> tuple[str, bool]:
    """A Markdown report and whether every package passes."""
    lines = [
        "| Package | Caught | Missed | Unviable | Score | Minimum | Result |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    ok = bool(packages)
    for name in sorted(packages):
        entry = packages[name]
        value = score(entry)
        minimum = threshold(budgets, name)
        passed = value is not None and value >= minimum
        ok = ok and passed
        shown = "none tested" if value is None else f"{value:.3f}"
        lines.append(
            f"| {name} | {entry['caught']} | {entry['missed']} | {entry['unviable']} | {shown} "
            f"| {minimum:.2f} | {'pass' if passed else 'FAIL'} |"
        )
    if not packages:
        lines.append("| (no mutants were tested) | | | | | | FAIL |")
    survivors = [(name, s) for name in sorted(packages) for s in packages[name]["survivors"]]
    if survivors:
        lines += ["", "Surviving mutants (read each: a real gap needs a test, an equivalent one needs nothing):", ""]
        lines += [f"- `{s}`" for _, s in survivors]
    return "\n".join(lines) + "\n", ok


def main(argv: list[str]) -> int:
    out_dir = pathlib.Path(argv[1] if len(argv) > 1 else "mutants.out")
    path = out_dir / "outcomes.json"
    if not path.is_file():
        print(f"{path} not found: did cargo mutants run?", file=sys.stderr)
        return 1
    budgets = tomllib.loads(BUDGETS.read_text(encoding="utf-8"))
    text, ok = report(tally(json.loads(path.read_text(encoding="utf-8"))), budgets)
    print(text)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as handle:
            handle.write("## Mutation score\n\n" + text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
