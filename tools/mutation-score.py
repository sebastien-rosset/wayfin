#!/usr/bin/env python3
"""Mutation score gate (ADR-0025).

Reads the `mutants.out/outcomes.json` that `cargo mutants` writes, computes each package's score,
compares it with its threshold in `goals/budgets.toml` and exits non-zero if any package is below.

    python3 tools/mutation-score.py [OUT_DIR ...] [--allow-empty] [--min-tested N]
                                                         # OUT_DIR defaults to mutants.out

`--allow-empty`: nothing to test (no output, or no viable mutant) passes with a note. A pull request
that changes no mutable code has no mutants. `--min-tested N`: a package with fewer than N tested
mutants is reported but not failed, since one survivor in three says little. Both are for the
pull-request run on changed lines; the nightly run uses neither.

Several folders are one run split over shards (`cargo mutants --shard k/n`): their outcomes are merged
and judged once, so `--min-tested` counts the mutants of every shard. A folder without outcomes is a
shard that had nothing to test: skipped with `--allow-empty`, an error without it.

score = caught / (caught + missed + timeouts). Unviable mutants (they do not compile) are left out.
A timeout counts as missed: the tests did not stop that mutant. Equivalent mutants are not excluded;
they count as missed, and the threshold leaves room for them (ADR-0025).

Thresholds, in `goals/budgets.toml`:

    [testing.mutation_score_min]
    default = 0.70                        # every package without its own entry, new ones included
    ingest = 0.85                         # optional, per package

A new package needs no edit there: it gets `default`. An entry is added only to raise or lower one.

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


def merge(runs: list[dict]) -> dict:
    """One outcomes dictionary from those of several shards."""
    return {"outcomes": [row for run in runs for row in run.get("outcomes", [])]}


def score(entry: dict) -> float | None:
    tested = entry["caught"] + entry["missed"]
    return entry["caught"] / tested if tested else None


def threshold(budgets: dict, package: str) -> float:
    """The package's own minimum, else `default`. A budgets file with no `default` is an error."""
    table = budgets.get("testing", {}).get("mutation_score_min", {})
    if package in table:
        return float(table[package])
    if "default" not in table:
        raise ValueError("goals/budgets.toml has no [testing.mutation_score_min] default")
    return float(table["default"])


def report(packages: dict, budgets: dict, allow_empty: bool = False, min_tested: int = 0) -> tuple[str, bool]:
    """A Markdown report and whether every package passes."""
    lines = [
        "| Package | Caught | Missed | Unviable | Score | Minimum | Result |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    ok = bool(packages) or allow_empty
    for name in sorted(packages):
        entry = packages[name]
        value = score(entry)
        minimum = threshold(budgets, name)
        tested = entry["caught"] + entry["missed"]
        if value is None and allow_empty:
            result, passed = "nothing to test", True
        elif tested < min_tested:
            result, passed = f"reported (under {min_tested} tested)", True
        elif value is not None and value >= minimum:
            result, passed = "pass", True
        else:
            result, passed = "FAIL", False
        ok = ok and passed
        shown = "none tested" if value is None else f"{value:.3f}"
        lines.append(
            f"| {name} | {entry['caught']} | {entry['missed']} | {entry['unviable']} | {shown} "
            f"| {minimum:.2f} | {result} |"
        )
    if not packages:
        lines.append(f"| (no mutants were tested) | | | | | | {'nothing to test' if allow_empty else 'FAIL'} |")
    survivors = [(name, s) for name in sorted(packages) for s in packages[name]["survivors"]]
    if survivors:
        lines += ["", "Surviving mutants (read each: a real gap needs a test, an equivalent one needs nothing):", ""]
        lines += [f"- `{s}`" for _, s in survivors]
    return "\n".join(lines) + "\n", ok


def main(argv: list[str]) -> int:
    args = argv[1:]
    allow_empty = "--allow-empty" in args
    args = [a for a in args if a != "--allow-empty"]
    min_tested = 0
    if "--min-tested" in args:
        index = args.index("--min-tested")
        try:
            min_tested = int(args[index + 1])
        except (IndexError, ValueError):
            print("--min-tested needs a whole number", file=sys.stderr)
            return 2
        del args[index : index + 2]
    out_dirs = [pathlib.Path(a) for a in args] or [pathlib.Path("mutants.out")]
    runs = []
    for out_dir in out_dirs:
        path = out_dir / "outcomes.json"
        if path.is_file():
            runs.append(json.loads(path.read_text(encoding="utf-8")))
        elif allow_empty:
            print(f"{path} not found: no mutants were generated, nothing to test.")
        else:
            print(f"{path} not found: did cargo mutants run?", file=sys.stderr)
            return 1
    budgets = tomllib.loads(BUDGETS.read_text(encoding="utf-8"))
    try:
        threshold(budgets, "")  # fail early, and clearly, if there is no default
    except ValueError as error:
        print(error, file=sys.stderr)
        return 2
    text, ok = report(tally(merge(runs)), budgets, allow_empty, min_tested)
    print(text)
    if not ok:  # temporary: the job log cannot be read from here, annotations can
        print("::error::" + text[:60000].replace("%", "%25").replace("\n", "%0A"))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as handle:
            handle.write("## Mutation score\n\n" + text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
